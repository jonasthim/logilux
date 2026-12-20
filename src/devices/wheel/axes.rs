mod buttons;
pub use buttons::Button;

use super::{BoundWheel, Connections, Device, PedalMode, attribute, bound_wheels, decimal};
use crate::{
    devices::observation::Directory,
    error::{Error, Result},
};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::fs::{self, File, OpenOptions};
use std::io;
use std::os::unix::fs::{FileTypeExt, MetadataExt, OpenOptionsExt};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Axis {
    Steering,
    Accelerator,
    Brake,
    Clutch,
}

impl Axis {
    pub fn label(self) -> &'static str {
        match self {
            Self::Steering => "Steering",
            Self::Accelerator => "Accelerator",
            Self::Brake => "Brake",
            Self::Clutch => "Clutch",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Reading {
    pub axis: Axis,
    pub percent: u8,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Pedals {
    Separate,
    Combined,
    UnknownMode,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Sample {
    pub axes: Vec<Reading>,
    pub pedals: Pedals,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub buttons: Option<Vec<Button>>,
}

const ABS_X: u8 = 0;
const ABS_Y: u8 = 1;
const ABS_Z: u8 = 2;
const ABS_RX: u8 = 3;
const ABS_RY: u8 = 4;
const ABS_RZ: u8 = 5;

#[repr(C)]
struct AbsInfo {
    value: i32,
    minimum: i32,
    maximum: i32,
    fuzz: i32,
    flat: i32,
    resolution: i32,
}

impl AbsInfo {
    fn percent(&self, inverted: bool) -> Option<u8> {
        let span = i64::from(self.maximum) - i64::from(self.minimum);
        if span <= 0 {
            return None;
        }
        let offset =
            i64::from(self.value.clamp(self.minimum, self.maximum)) - i64::from(self.minimum);
        let travel = if inverted { span - offset } else { offset };
        Some(((travel * 100 + span / 2) / span) as u8)
    }
}

fn read_axis(device: &File, code: u8) -> io::Result<Option<AbsInfo>> {
    use std::os::fd::AsRawFd;
    let request = rustix::ioctl::opcode::read::<AbsInfo>(b'E', 0x40 + code);
    let mut reading = std::mem::MaybeUninit::<AbsInfo>::uninit();
    // EVIOCGABS writes one complete input_absinfo on success. We only pass
    // fixed absolute-axis codes and never consume the input event queue.
    let result = unsafe { libc::ioctl(device.as_raw_fd(), request as _, reading.as_mut_ptr()) };
    if result >= 0 {
        return Ok(Some(unsafe { reading.assume_init() }));
    }
    let error = io::Error::last_os_error();
    if error.raw_os_error() == Some(libc::EINVAL) {
        Ok(None)
    } else {
        Err(error)
    }
}

struct InputState {
    axes: Vec<Option<AbsInfo>>,
    buttons: Option<Vec<Button>>,
}

#[derive(Clone, PartialEq, Eq)]
struct Endpoint {
    class: PathBuf,
    directory: Directory,
    name: String,
    major_minor: (u32, u32),
}

impl Endpoint {
    fn find(class: PathBuf, wheel: &BoundWheel<'_>) -> Option<Self> {
        let name = class.file_name()?.to_str()?.to_owned();
        let ordinal = name.strip_prefix("event")?;
        if ordinal.is_empty() || !ordinal.bytes().all(|byte| byte.is_ascii_digit()) {
            return None;
        }
        let path = class.canonicalize().ok()?;
        let relative = path
            .strip_prefix(wheel.observed.path().join("input"))
            .ok()?;
        if relative.components().count() != 2 || path.file_name()? != name.as_str() {
            return None;
        }
        let directory = Directory::read(path)?;
        let major_minor = Self::number(&directory)?;
        Some(Self {
            class,
            directory,
            name,
            major_minor,
        })
    }

    fn number(directory: &Directory) -> Option<(u32, u32)> {
        let dev = fs::read_to_string(directory.path().join("dev")).ok()?;
        let (major, minor) = dev.trim().split_once(':')?;
        Some((major.parse().ok()?, minor.parse().ok()?))
    }

    fn current(&self) -> bool {
        self.class.canonicalize().ok().as_deref() == Some(self.directory.path())
            && Directory::read(self.directory.path().to_owned()).as_ref() == Some(&self.directory)
            && Self::number(&self.directory) == Some(self.major_minor)
    }

    fn sample(&self, cached: Option<File>, codes: &[u8]) -> io::Result<(InputState, File)> {
        let path = Path::new("/dev/input").join(&self.name);
        let matches = |metadata: &fs::Metadata| {
            let device = metadata.rdev();
            metadata.file_type().is_char_device()
                && (libc::major(device), libc::minor(device)) == self.major_minor
        };
        if !matches(&fs::symlink_metadata(&path)?) || !self.current() {
            return Err(io::Error::from_raw_os_error(libc::ENODEV));
        }
        let file = match cached {
            Some(file) => {
                // An open descriptor survives an active-seat ACL change.
                rustix::fs::accessat(
                    rustix::fs::CWD,
                    &path,
                    rustix::fs::Access::READ_OK,
                    rustix::fs::AtFlags::EACCESS,
                )?;
                file
            }
            None => OpenOptions::new()
                .read(true)
                .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK | libc::O_CLOEXEC)
                .open(&path)?,
        };
        if !matches(&file.metadata()?) || !self.current() {
            return Err(io::Error::from_raw_os_error(libc::ENODEV));
        }
        let axes: Vec<_> = codes
            .iter()
            .map(|&code| read_axis(&file, code))
            .collect::<io::Result<_>>()?;
        let buttons = axes
            .first()
            .and_then(Option::as_ref)
            .filter(|axis| axis.minimum < axis.maximum)
            .and_then(|_| buttons::read(&file));
        Ok((InputState { axes, buttons }, file))
    }
}

struct Layout {
    pedals: [u8; 3],
    inverted: bool,
}

impl Layout {
    fn for_device(device: &Device) -> Option<Self> {
        let (pedals, inverted) = match device.usb_id.as_str() {
            "046d:c24f" | "046d:c266" => ([ABS_Z, ABS_RZ, ABS_Y], true),
            "046d:c262" | "046d:c26e" => ([ABS_Y, ABS_Z, ABS_RZ], true),
            "046d:c268" | "046d:c272" | "046d:c276" => ([ABS_RX, ABS_RY, ABS_RZ], false),
            _ => return None,
        };
        Some(Self { pedals, inverted })
    }
}

fn pedal_state(
    wheel: &BoundWheel<'_>,
    profile: Option<super::WheelProfile>,
    combined: Option<super::CombinedPedals>,
) -> Pedals {
    if wheel.driver.requires_desktop {
        if profile.is_some_and(|profile| profile.slot > 0) {
            return Pedals::UnknownMode;
        }
        if let Some(state) =
            combined.filter(|state| wheel.combined_pedal_access(profile) == Some(state.connection))
        {
            return match state.mode {
                PedalMode::Separate => Pedals::Separate,
                PedalMode::AcceleratorBrake => Pedals::Combined,
                PedalMode::AcceleratorClutch => Pedals::UnknownMode,
            };
        }
        // A direct-drive wheel can combine accelerator and brake in firmware.
        // Without a current driver reading, the axes cannot be identified as
        // independent pedals, including on an older driver with no mode API.
        return Pedals::UnknownMode;
    }
    if !wheel.driver.pedal_modes {
        return Pedals::Separate;
    }
    let mode = attribute(&wheel.observed.path().join(super::PEDAL_ATTRIBUTE), false)
        .ok()
        .and_then(|file| decimal(&file))
        .and_then(PedalMode::from_driver);
    match mode {
        Some(PedalMode::Separate) => Pedals::Separate,
        Some(_) => Pedals::Combined,
        None => Pedals::UnknownMode,
    }
}

const INPUT_IDLE_TIMEOUT: Duration = Duration::from_secs(1);
const COMBINED_MODE_LIFETIME: Duration = Duration::from_secs(3);

struct OpenInput {
    endpoint: Endpoint,
    file: File,
    expires: Instant,
}

#[derive(Default)]
pub(crate) struct Inputs {
    open: BTreeMap<String, OpenInput>,
    combined_modes: BTreeMap<String, (super::CombinedPedals, Instant)>,
}

impl Inputs {
    pub(crate) fn expire(&mut self, now: Instant) {
        self.open.retain(|_, reader| reader.expires > now);
        self.combined_modes.retain(|_, (_, expiry)| *expiry > now);
    }

    pub(crate) fn clear_combined_pedals(&mut self, device_id: &str) {
        self.combined_modes.remove(device_id);
    }

    pub(crate) fn remember_combined_pedals(
        &mut self,
        device_id: &str,
        state: super::CombinedPedals,
    ) {
        self.combined_modes.insert(
            device_id.to_owned(),
            (state, Instant::now() + COMBINED_MODE_LIFETIME),
        );
    }

    pub(crate) fn read(
        &mut self,
        sysfs: &Path,
        devices: &[Device],
        connections: &Connections,
        id: &str,
    ) -> Result<Sample> {
        self.read_with_sampler(sysfs, devices, connections, id, Endpoint::sample)
    }

    fn read_with_sampler(
        &mut self,
        sysfs: &Path,
        devices: &[Device],
        connections: &Connections,
        id: &str,
        mut read_input: impl FnMut(&Endpoint, Option<File>, &[u8]) -> io::Result<(InputState, File)>,
    ) -> Result<Sample> {
        let mut previous = self.open.remove(id);
        let device = devices
            .iter()
            .find(|device| device.id == id)
            .ok_or_else(changed)?;

        // The USB HID driver may only collect reports while evdev is open.
        // Retain the verified input across polls while the panel is sampling.
        let mut selected = None;
        let combined = self
            .combined_modes
            .get(id)
            .filter(|(_, expiry)| *expiry > Instant::now())
            .map(|(state, _)| *state);
        let sample = read_with(sysfs, device, connections, combined, |endpoint, codes| {
            let cached = previous
                .take_if(|input| &input.endpoint == endpoint)
                .map(|input| input.file);
            let (reading, file) = read_input(endpoint, cached, codes)?;
            if reading
                .axes
                .first()
                .and_then(Option::as_ref)
                .is_some_and(|axis| axis.minimum < axis.maximum)
            {
                selected = Some(OpenInput {
                    endpoint: endpoint.clone(),
                    file,
                    expires: Instant::now() + INPUT_IDLE_TIMEOUT,
                });
            }
            Ok(reading)
        });
        if sample.as_ref().is_err()
            || sample
                .as_ref()
                .is_ok_and(|sample| sample.pedals == Pedals::UnknownMode)
        {
            self.combined_modes.remove(id);
        }
        let sample = sample?;
        if let Some(selected) = selected {
            self.open.insert(id.to_owned(), selected);
        }
        Ok(sample)
    }
}

fn read_with(
    sysfs: &Path,
    device: &Device,
    connections: &Connections,
    combined: Option<super::CombinedPedals>,
    mut sample: impl FnMut(&Endpoint, &[u8]) -> io::Result<InputState>,
) -> Result<Sample> {
    let layout = Layout::for_device(device).ok_or_else(unavailable)?;
    let inputs = sysfs.join("class/input");
    let mut chosen = None;
    let mut denied = false;
    let mut observed_interfaces = BTreeSet::new();
    let wheels: Vec<_> = bound_wheels(sysfs, device, connections)
        .filter_map(|wheel| {
            let profile = wheel.profile();
            (wheel.current()
                && (wheel.desktop_allowed(profile)
                    || profile.is_some_and(|profile| profile.slot > 0)))
            .then_some((wheel, profile))
        })
        // One HID interface can match more than one supported driver layout.
        // Its absolute axes come from the same input endpoint in either case.
        .filter(|(wheel, _)| observed_interfaces.insert(wheel.observed.path()))
        .collect();
    for (wheel, profile) in &wheels {
        let pedals = pedal_state(wheel, *profile, combined);
        let all_codes = [ABS_X, layout.pedals[0], layout.pedals[1], layout.pedals[2]];
        let codes = if pedals == Pedals::Separate {
            &all_codes[..]
        } else {
            &all_codes[..1]
        };
        let Ok(entries) = fs::read_dir(&inputs) else {
            continue;
        };
        for endpoint in entries
            .flatten()
            .filter_map(|entry| Endpoint::find(entry.path(), wheel))
        {
            let InputState {
                axes: values,
                buttons,
            } = match sample(&endpoint, codes) {
                Ok(values) => values,
                Err(error) => {
                    denied |= error.kind() == io::ErrorKind::PermissionDenied;
                    continue;
                }
            };
            let axes: Vec<_> = [Axis::Steering, Axis::Accelerator, Axis::Brake, Axis::Clutch]
                .into_iter()
                .zip(values)
                .filter_map(|(axis, value)| {
                    Some(Reading {
                        axis,
                        percent: value?.percent(axis != Axis::Steering && layout.inverted)?,
                    })
                })
                .collect();
            if axes
                .first()
                .is_none_or(|reading| reading.axis != Axis::Steering)
            {
                continue;
            }
            if !wheel.current()
                || !endpoint.current()
                || wheel.profile() != *profile
                || pedal_state(wheel, *profile, combined) != pedals
            {
                return Err(changed());
            }
            if chosen
                .replace((
                    wheel,
                    *profile,
                    endpoint,
                    Sample {
                        axes,
                        pedals,
                        buttons,
                    },
                ))
                .is_some()
            {
                return Err(Error::Unavailable(
                    "More than one wheel input matches this connection.".into(),
                ));
            }
        }
    }
    let Some((wheel, profile, endpoint, sample)) = chosen else {
        return Err(if denied {
            Error::Unavailable(
                "This desktop session lacks permission to read the wheel input.".into(),
            )
        } else {
            unavailable()
        });
    };
    if !endpoint.current()
        || !wheel.current()
        || wheel.profile() != profile
        || (profile.is_none() && !wheel.desktop_allowed(profile))
        || pedal_state(wheel, profile, combined) != sample.pedals
    {
        return Err(changed());
    }
    Ok(sample)
}

fn changed() -> Error {
    Error::HidDeviceChanged(
        "The wheel input changed while reading. Waiting for the current connection.",
    )
}

fn unavailable() -> Error {
    Error::Unavailable("Live wheel inputs are unavailable from the Linux driver.".into())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::symlink;

    fn axes_only(axes: Vec<Option<AbsInfo>>) -> io::Result<InputState> {
        Ok(InputState {
            axes,
            buttons: None,
        })
    }

    fn endpoint(sysfs: &Path, parent: &Path, name: &str) -> PathBuf {
        let path = parent.join("input/input0").join(name);
        fs::create_dir_all(&path).unwrap();
        fs::write(path.join("dev"), "13:64\n").unwrap();
        let class = sysfs.join("class/input");
        fs::create_dir_all(&class).unwrap();
        symlink(&path, class.join(name)).unwrap();
        path
    }

    fn reading(value: i32, minimum: i32, maximum: i32) -> AbsInfo {
        AbsInfo {
            value,
            minimum,
            maximum,
            fuzz: 0,
            flat: 0,
            resolution: 0,
        }
    }

    fn steering_sample(file: File) -> io::Result<(InputState, File)> {
        Ok((axes_only(vec![Some(reading(0, -100, 100))])?, file))
    }

    #[test]
    fn holds_two_wheel_readers_independently_until_their_idle_deadlines() {
        let root = tempfile::tempdir().unwrap();
        let sysfs = root.path();
        let first = super::super::tests::interface(sysfs, "hidraw1", "1-1", "C24F", "logitech");
        let second = super::super::tests::interface(sysfs, "hidraw2", "1-2", "C24F", "logitech");
        endpoint(sysfs, &first, "event1");
        endpoint(sysfs, &second, "event2");
        let (devices, connections) = crate::devices::discover_with_connections(sysfs);
        let first = &devices.iter().find(|d| d.id.ends_with("/1-1")).unwrap().id;
        let second = &devices.iter().find(|d| d.id.ends_with("/1-2")).unwrap().id;
        let mut inputs = Inputs::default();

        for id in [first, second] {
            inputs
                .read_with_sampler(sysfs, &devices, &connections, id, |_, cached, _| {
                    assert!(cached.is_none());
                    steering_sample(tempfile::tempfile().unwrap())
                })
                .unwrap();
        }
        let first_inode = inputs.open[first].file.metadata().unwrap().ino();
        let second_inode = inputs.open[second].file.metadata().unwrap().ino();
        assert_ne!(first_inode, second_inode);
        for (id, inode) in [(first, first_inode), (second, second_inode)] {
            inputs
                .read_with_sampler(sysfs, &devices, &connections, id, |_, cached, _| {
                    let file = cached.expect("poll should keep the selected device's reader");
                    assert_eq!(file.metadata().unwrap().ino(), inode);
                    steering_sample(file)
                })
                .unwrap();
        }

        let first_deadline = inputs.open[first].expires;
        let second_deadline = first_deadline + INPUT_IDLE_TIMEOUT;
        inputs.open.get_mut(second).unwrap().expires = second_deadline;
        inputs.expire(first_deadline - Duration::from_nanos(1));
        assert_eq!(inputs.open.len(), 2);
        inputs.expire(first_deadline);
        assert!(!inputs.open.contains_key(first));
        assert!(inputs.open.contains_key(second));
        inputs.expire(second_deadline);
        assert!(inputs.open.is_empty());
    }

    #[test]
    fn closes_denied_readers_and_never_reuses_a_replaced_endpoint() {
        let root = tempfile::tempdir().unwrap();
        let sysfs = root.path();
        let wheel = super::super::tests::interface(sysfs, "hidraw1", "1-1", "C24F", "logitech");
        let current = endpoint(sysfs, &wheel, "event1");
        let (devices, connections) = crate::devices::discover_with_connections(sysfs);
        let id = &devices[0].id;
        let mut inputs = Inputs::default();
        let new_reader = |_: &Endpoint, cached: Option<File>, _: &[u8]| {
            assert!(cached.is_none());
            steering_sample(tempfile::tempfile().unwrap())
        };

        inputs
            .read_with_sampler(sysfs, &devices, &connections, id, new_reader)
            .unwrap();
        let denied = inputs.read_with_sampler(sysfs, &devices, &connections, id, |_, cached, _| {
            assert!(cached.is_some());
            Err(io::Error::from(io::ErrorKind::PermissionDenied))
        });
        assert!(denied.unwrap_err().to_string().contains("permission"));
        assert!(inputs.open.is_empty());

        inputs
            .read_with_sampler(sysfs, &devices, &connections, id, new_reader)
            .unwrap();
        fs::rename(&current, current.with_file_name("retired-event1")).unwrap();
        fs::create_dir(&current).unwrap();
        fs::write(current.join("dev"), "13:64\n").unwrap();
        inputs
            .read_with_sampler(sysfs, &devices, &connections, id, new_reader)
            .unwrap();
        assert!(inputs.open.contains_key(id));

        let disconnected = inputs.read_with_sampler(sysfs, &[], &connections, id, new_reader);
        assert!(matches!(disconnected, Err(Error::HidDeviceChanged(_))));
        assert!(inputs.open.is_empty());
    }

    #[test]
    fn reads_only_the_selected_wheel_and_honors_the_current_pedal_mode() {
        let root = tempfile::tempdir().unwrap();
        let sysfs = root.path();
        let wheel = super::super::tests::interface(sysfs, "hidraw1", "1-1", "C24F", "logitech");
        let identical = super::super::tests::interface(sysfs, "hidraw2", "1-2", "C24F", "logitech");
        endpoint(sysfs, &identical, "event1");
        endpoint(sysfs, &wheel, "event2");
        endpoint(sysfs, &sysfs.join("devices/other"), "event3");
        let (devices, connections) = crate::devices::discover_with_connections(sysfs);
        let selected = devices
            .iter()
            .find(|device| device.id.ends_with("/1-1"))
            .unwrap();

        fs::write(wheel.join(super::super::PEDAL_ATTRIBUTE), "0\n").unwrap();
        let separate = read_with(sysfs, selected, &connections, None, |endpoint, codes| {
            assert_eq!(endpoint.name, "event2");
            assert_eq!(codes, [ABS_X, ABS_Z, ABS_RZ, ABS_Y]);
            axes_only(vec![
                Some(reading(0, -100, 100)),
                Some(reading(255, 0, 255)),
                Some(reading(0, 0, 255)),
                Some(reading(128, 0, 255)),
            ])
        })
        .unwrap();
        assert_eq!(separate.pedals, Pedals::Separate);
        assert_eq!(
            separate.axes,
            [
                Reading {
                    axis: Axis::Steering,
                    percent: 50
                },
                Reading {
                    axis: Axis::Accelerator,
                    percent: 0
                },
                Reading {
                    axis: Axis::Brake,
                    percent: 100
                },
                Reading {
                    axis: Axis::Clutch,
                    percent: 50
                },
            ]
        );

        fs::write(wheel.join(super::super::PEDAL_ATTRIBUTE), "2\n").unwrap();
        let combined = read_with(sysfs, selected, &connections, None, |endpoint, codes| {
            assert_eq!(endpoint.name, "event2");
            assert_eq!(codes, [ABS_X]);
            axes_only(vec![Some(reading(75, 0, 100))])
        })
        .unwrap();
        assert_eq!(
            combined,
            Sample {
                axes: vec![Reading {
                    axis: Axis::Steering,
                    percent: 75
                }],
                pedals: Pedals::Combined,
                buttons: None,
            }
        );
    }

    #[test]
    fn direct_drive_inputs_require_an_unexpired_observed_combined_pedal_mode() {
        let root = tempfile::tempdir().unwrap();
        let sysfs = root.path();
        let wheel = super::super::tests::interface(sysfs, "hidraw1", "1-1", "C276", "logitech-dd");
        fs::write(
            wheel.parent().unwrap().join("product"),
            "RS50 Base for PlayStation/PC",
        )
        .unwrap();
        endpoint(sysfs, &wheel, "event2");
        fs::write(wheel.join("wheel_profile"), "0\n").unwrap();
        fs::write(wheel.join("wheel_mode"), "desktop\n").unwrap();
        fs::write(wheel.join("wheel_range"), "540\n").unwrap();
        let attribute = wheel.join(super::super::COMBINED_PEDAL_ATTRIBUTE);
        fs::write(&attribute, "0\n").unwrap();
        let (devices, connections) = crate::devices::discover_with_connections(sysfs);
        let id = &devices[0].id;
        let proof = super::super::readbacks(sysfs, &devices, &connections)[id]
            .combined_pedal_access
            .unwrap();
        let mut inputs = Inputs::default();
        let sample = |inputs: &mut Inputs, expected: &[u8]| {
            inputs
                .read_with_sampler(sysfs, &devices, &connections, id, |_, cached, codes| {
                    assert_eq!(codes, expected);
                    Ok((
                        axes_only(codes.iter().map(|_| Some(reading(50, 0, 100))).collect())?,
                        cached.unwrap_or(tempfile::tempfile()?),
                    ))
                })
                .unwrap()
        };
        assert_eq!(sample(&mut inputs, &[ABS_X]).pedals, Pedals::UnknownMode);
        let state = super::super::CombinedPedals {
            connection: proof,
            mode: PedalMode::Separate,
            writable: true,
        };
        inputs.remember_combined_pedals(id, state);
        let separate = sample(&mut inputs, &[ABS_X, ABS_RX, ABS_RY, ABS_RZ]);
        assert_eq!(separate.pedals, Pedals::Separate);
        assert_eq!(separate.axes.len(), 4);
        inputs.expire(Instant::now() + COMBINED_MODE_LIFETIME);
        assert_eq!(sample(&mut inputs, &[ABS_X]).pedals, Pedals::UnknownMode);
        inputs.remember_combined_pedals(
            id,
            super::super::CombinedPedals {
                mode: PedalMode::AcceleratorBrake,
                ..state
            },
        );
        assert_eq!(sample(&mut inputs, &[ABS_X]).pedals, Pedals::Combined);
        fs::write(wheel.join("wheel_profile"), "3\n").unwrap();
        fs::write(wheel.join("wheel_mode"), "onboard\n").unwrap();
        assert_eq!(sample(&mut inputs, &[ABS_X]).pedals, Pedals::UnknownMode);
        fs::write(wheel.join("wheel_profile"), "0\n").unwrap();
        fs::write(wheel.join("wheel_mode"), "desktop\n").unwrap();
        assert_eq!(sample(&mut inputs, &[ABS_X]).pedals, Pedals::UnknownMode);
        inputs.remember_combined_pedals(id, state);
        fs::rename(&attribute, wheel.join("former-pedals")).unwrap();
        fs::write(&attribute, "0\n").unwrap();
        assert_eq!(sample(&mut inputs, &[ABS_X]).pedals, Pedals::UnknownMode);
        assert!(inputs.combined_modes.is_empty());
        fs::remove_file(&attribute).unwrap();
        assert_eq!(sample(&mut inputs, &[ABS_X]).pedals, Pedals::UnknownMode);
    }

    #[test]
    fn reads_steering_and_buttons_in_a_reported_onboard_slot() {
        let root = tempfile::tempdir().unwrap();
        let sysfs = root.path();
        let wheel = super::super::tests::interface(sysfs, "hidraw1", "1-1", "C276", "logitech-dd");
        fs::write(
            wheel.parent().unwrap().join("product"),
            "RS50 Base for PlayStation/PC",
        )
        .unwrap();
        endpoint(sysfs, &wheel, "event2");
        fs::write(wheel.join("wheel_profile"), "3\n").unwrap();
        fs::write(wheel.join("wheel_mode"), "onboard\n").unwrap();
        let (devices, connections) = crate::devices::discover_with_connections(sysfs);
        let selected = &devices[0];
        let read = |endpoint: &Endpoint, codes: &[u8]| {
            assert_eq!(endpoint.name, "event2");
            assert_eq!(codes, [ABS_X]);
            Ok(InputState {
                axes: vec![Some(reading(50, 0, 100))],
                buttons: Some(vec![Button::Number(2)]),
            })
        };
        let sample = read_with(sysfs, selected, &connections, None, read).unwrap();
        assert_eq!(sample.pedals, Pedals::UnknownMode);
        assert_eq!(sample.buttons, Some(vec![Button::Number(2)]));
        assert_eq!(
            sample.axes,
            [Reading {
                axis: Axis::Steering,
                percent: 50
            }]
        );
        let switched = read_with(sysfs, selected, &connections, None, |endpoint, codes| {
            fs::write(wheel.join("wheel_profile"), "4\n").unwrap();
            read(endpoint, codes)
        });
        assert!(matches!(switched, Err(Error::HidDeviceChanged(_))));
        fs::write(wheel.join("wheel_mode"), "desktop\n").unwrap();
        assert!(read_with(sysfs, selected, &connections, None, |_, _| unreachable!()).is_err());
    }

    #[test]
    fn samples_an_xbox_g923_input_once_when_two_driver_rules_match() {
        let root = tempfile::tempdir().unwrap();
        let sysfs = root.path();
        let wheel = super::super::tests::interface(sysfs, "hidraw1", "1-1", "C26E", "logitech-dd");
        endpoint(sysfs, &wheel, "event2");
        let (devices, connections) = crate::devices::discover_with_connections(sysfs);
        let mut reads = 0;
        let result = read_with(sysfs, &devices[0], &connections, None, |endpoint, codes| {
            assert_eq!(endpoint.name, "event2");
            assert_eq!(codes, [ABS_X, ABS_Y, ABS_Z, ABS_RZ]);
            reads += 1;
            Ok(InputState {
                axes: vec![Some(reading(50, 0, 100))],
                buttons: Some(vec![Button::Number(2), Button::Left]),
            })
        })
        .unwrap();
        assert_eq!(reads, 1);
        assert_eq!(result.buttons, Some(vec![Button::Number(2), Button::Left]));
        assert_eq!(
            result.axes,
            [Reading {
                axis: Axis::Steering,
                percent: 50
            }]
        );
    }

    #[test]
    fn rejects_replaced_and_ambiguous_event_nodes_and_reports_missing_access() {
        let root = tempfile::tempdir().unwrap();
        let sysfs = root.path();
        let wheel = super::super::tests::interface(
            sysfs,
            "hidraw1",
            "1-1",
            "C262",
            "logitech-hidpp-device",
        );
        let event = endpoint(sysfs, &wheel, "event2");
        let (devices, connections) = crate::devices::discover_with_connections(sysfs);
        let selected = &devices[0];
        let denied = read_with(sysfs, selected, &connections, None, |_, _| {
            Err(io::Error::from_raw_os_error(libc::EACCES))
        })
        .unwrap_err();
        assert!(denied.to_string().contains("permission"));

        let replaced = read_with(sysfs, selected, &connections, None, |_, codes| {
            assert_eq!(codes, [ABS_X, ABS_Y, ABS_Z, ABS_RZ]);
            fs::rename(&event, event.with_extension("former")).unwrap();
            fs::create_dir(&event).unwrap();
            fs::write(event.join("dev"), "13:64\n").unwrap();
            axes_only(vec![Some(reading(100, 0, 100))])
        });
        assert!(matches!(replaced, Err(Error::HidDeviceChanged(_))));

        endpoint(sysfs, &wheel, "event7");
        let ambiguous = read_with(sysfs, selected, &connections, None, |_, _| {
            axes_only(vec![Some(reading(100, 0, 100))])
        })
        .unwrap_err();
        assert!(ambiguous.to_string().contains("More than one"));
    }

    #[test]
    fn handles_full_integer_bounds_and_reports_zero_span_as_unavailable() {
        assert_eq!(
            reading(i32::MIN, i32::MIN, i32::MAX).percent(false),
            Some(0)
        );
        assert_eq!(
            reading(i32::MIN, i32::MIN, i32::MAX).percent(true),
            Some(100)
        );
        assert_eq!(reading(0, i32::MIN, i32::MAX).percent(false), Some(50));
        assert_eq!(reading(140, 0, 100).percent(false), Some(100));
        assert_eq!(reading(0, 0, 0).percent(false), None);
        assert_eq!(std::mem::size_of::<AbsInfo>(), 24);
    }
}
