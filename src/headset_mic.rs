//! Gain and capture mute on the selected USB microphone or headset.
mod alsa;

use crate::{
    audio_device::usb_parent,
    devices::{Connections, Device},
    error::{Error, Result},
};
use alsa::{Control, Element, Kind, Reading};
use serde::{Deserialize, Serialize};
use std::{
    fs::{self, File},
    os::unix::fs::{FileTypeExt, MetadataExt, OpenOptionsExt},
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct State {
    connection: [u64; 3],
    gain_raw: Option<Reading>,
    switch_raw: Option<Reading>,
    pub gain: Option<u8>,
    pub muted: Option<bool>,
    pub partly_muted: bool,
}

impl State {
    pub(crate) fn gain_needs_apply(self, percent: u8) -> bool {
        self.gain_raw
            .is_some_and(|reading| reading.differs_from(reading.raw_for_percent(percent)))
    }
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize)]
pub enum Change {
    Gain(u8),
    Mute(bool),
}

pub fn supported(device: &Device) -> bool {
    !device.model_id.is_empty()
        && crate::audio_device::capture_kind(&device.kind)
        && device
            .hidpp
            .as_ref()
            .is_none_or(|address| !address.bluetooth && address.parent_id.is_none())
}

#[derive(Debug, PartialEq, Eq)]
struct Card {
    name: String,
    number: u32,
    path: PathBuf,
    usb: PathBuf,
    identity: [u64; 3],
}

impl Card {
    fn observe(root: &Path, name: &str) -> Option<Self> {
        let number = name.strip_prefix("controlC")?;
        let number = number
            .parse::<u32>()
            .ok()
            .filter(|n| n.to_string() == number)?;
        let path = root.join("class/sound").join(name).canonicalize().ok()?;
        let card = root
            .join("class/sound")
            .join(format!("card{number}"))
            .canonicalize()
            .ok()?;
        if path.parent() != Some(card.as_path()) || path.file_name()?.to_str()? != name {
            return None;
        }
        let usb = usb_parent(root, &path)?;
        let metadata = path.metadata().ok()?;
        let numbers = fs::read_to_string(path.join("dev")).ok()?;
        let (major, minor) = numbers.trim().split_once(':')?;
        let device = libc::makedev(major.parse().ok()?, minor.parse().ok()?);
        Some(Self {
            name: name.into(),
            number,
            path,
            usb,
            identity: [metadata.dev(), metadata.ino(), device],
        })
    }

    fn find(root: &Path, connections: &Connections, device: &Device) -> Result<Self> {
        let usb = connections
            .current_usb_path(root, device)
            .ok_or_else(missing)?;
        let mut cards = fs::read_dir(root.join("class/sound"))?
            .filter_map(std::result::Result::ok)
            .filter_map(|entry| Self::observe(root, entry.file_name().to_str()?))
            .filter(|card| {
                card.usb == usb
                    && crate::devices::sound::Card::read(root, card.number).is_some_and(
                        |observed| {
                            observed.usb_path() == usb
                                && observed.supports(crate::devices::sound::Direction::Capture)
                        },
                    )
            });
        let card = cards.next().ok_or_else(|| {
            Error::Unavailable("No associated USB capture mixer was found".into())
        })?;
        if cards.next().is_some() {
            return Err(Error::Unavailable(
                "Device has more than one ALSA control device".into(),
            ));
        }
        if !connections.owns_capture_mixer(root, device, &card.usb, card.number) {
            return Err(Error::Unavailable(
                "A unique USB capture mixer could not be verified for this microphone".into(),
            ));
        }
        Ok(card)
    }

    fn open(&self, writable: bool) -> Result<File> {
        let path = Path::new("/dev/snd").join(&self.name);
        let mut options = File::options();
        let file = options
            .read(true)
            .write(writable)
            .custom_flags(libc::O_NONBLOCK | libc::O_NOFOLLOW)
            .open(path)?;
        let metadata = file.metadata()?;
        if !metadata.file_type().is_char_device() || metadata.rdev() != self.identity[2] {
            return Err(missing());
        }
        Ok(file)
    }

    fn current(&self, root: &Path, connections: &Connections, device: &Device) -> bool {
        Self::find(root, connections, device).is_ok_and(|observed| &observed == self)
    }
}

fn missing() -> Error {
    Error::Unavailable("USB microphone connection changed or is unavailable".into())
}

fn state(
    control: &impl Control,
    identity: [u64; 3],
    gain: Option<Element>,
    switch: Option<Element>,
) -> Result<State> {
    let gain_raw = gain.map(|element| element.read(control)).transpose()?;
    let switch_raw = switch.map(|element| element.read(control)).transpose()?;
    let gain = gain_raw.map(|reading| reading.percent());
    let muted = switch_raw.map(|reading| reading.values().iter().all(|value| *value == 0));
    let partly_muted = switch_raw
        .is_some_and(|reading| reading.values().contains(&0) && reading.values().contains(&1));
    Ok(State {
        connection: identity,
        gain_raw,
        switch_raw,
        gain,
        muted,
        partly_muted,
    })
}

fn transaction(
    control: &impl Control,
    identity: [u64; 3],
    change: Option<(State, Change)>,
    current: impl Fn() -> bool,
) -> Result<State> {
    if !current() {
        return Err(missing());
    }
    let elements = control.elements()?;
    let gain = Element::query(control, &elements, Kind::Gain)?;
    let switch = Element::query(control, &elements, Kind::Switch)?;
    if gain.is_none() && switch.is_none() {
        return Err(Error::Unavailable(
            "This USB microphone does not expose a compatible capture gain or mute control".into(),
        ));
    }
    let before = state(control, identity, gain, switch)?;
    if let Some((expected, change)) = change {
        if before != expected {
            return Err(Error::Unavailable(
                "Microphone settings changed. Refresh them before applying a change.".into(),
            ));
        }
        if !current() {
            return Err(missing());
        }
        match change {
            Change::Gain(percent) if percent <= 100 => {
                let gain =
                    gain.ok_or_else(|| Error::Unavailable("Input gain is unavailable".into()))?;
                let reading = before
                    .gain_raw
                    .ok_or_else(|| Error::Unavailable("Input gain is unavailable".into()))?;
                let raw = reading.raw_for_percent(percent);
                if before.gain_needs_apply(percent) {
                    gain.write(control, raw)?;
                }
            }
            Change::Gain(_) => {
                return Err(Error::Protocol(
                    "Microphone gain must be between 0 and 100 percent".into(),
                ));
            }
            Change::Mute(muted) => {
                let switch = switch
                    .ok_or_else(|| Error::Unavailable("Capture mute is unavailable".into()))?;
                let value = i32::from(!muted);
                if before
                    .switch_raw
                    .is_some_and(|reading| reading.values().iter().any(|raw| *raw != value))
                {
                    switch.write(control, value)?;
                }
            }
        }
        let after = state(control, identity, gain, switch)?;
        return current().then_some(after).ok_or_else(missing);
    }
    current().then_some(before).ok_or_else(missing)
}

fn operate(
    sysfs: &Path,
    device_id: &str,
    change: Option<(State, Change)>,
    deadline: Instant,
) -> Result<State> {
    let root = sysfs.canonicalize()?;
    let (devices, connections) = crate::devices::discover_with_connections(&root);
    let device = devices
        .iter()
        .find(|device| device.id == device_id && supported(device))
        .ok_or_else(missing)?;
    let card = Card::find(&root, &connections, device)?;
    if change.is_some_and(|(expected, _)| expected.connection != card.identity) {
        return Err(missing());
    }
    let control = card.open(change.is_some())?;
    transaction(&control, card.identity, change, || {
        card.current(&root, &connections, device) && Instant::now() < deadline
    })
}

// Keep the service responsive if an ALSA driver delays a control request.
// At most one operation can be outstanding, including one that timed out.
#[derive(Default)]
pub(crate) struct Worker(crate::device_operation::Worker);

impl Worker {
    pub fn request(
        &mut self,
        sysfs: PathBuf,
        device_id: String,
        change: Option<(State, Change)>,
    ) -> Result<State> {
        self.exchange(Duration::from_secs(2), move |deadline| {
            operate(&sysfs, &device_id, change, deadline)
        })
    }

    fn exchange(
        &mut self,
        budget: Duration,
        operation: impl FnOnce(Instant) -> Result<State> + Send + 'static,
    ) -> Result<State> {
        self.0.exchange(
            "headset-microphone",
            "Waiting for the previous microphone operation. Refresh again when it finishes.",
            "Microphone operation did not finish in time. Refresh the actual settings before retrying.",
            budget,
            operation,
        )
    }

    pub fn active(&self) -> bool {
        self.0.active()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::symlink;

    fn capture_card(usb: &Path, root: &Path, card: u8, capture_streams: u8) -> PathBuf {
        let interface = usb.join("audio-interface");
        let directory = interface.join("sound").join(format!("card{card}"));
        let ctl = directory.join(format!("controlC{card}"));
        fs::create_dir_all(&ctl).unwrap();
        fs::create_dir_all(root.join("class/sound")).unwrap();
        symlink(&interface, directory.join("device")).unwrap();
        symlink(
            &directory,
            root.join("class/sound").join(format!("card{card}")),
        )
        .unwrap();
        fs::write(ctl.join("dev"), format!("116:{}\n", card + 14)).unwrap();
        symlink(
            &ctl,
            root.join("class/sound").join(format!("controlC{card}")),
        )
        .unwrap();
        for stream in 0..capture_streams {
            fs::create_dir_all(directory.join(format!("pcmC{card}D{stream}c"))).unwrap();
        }
        ctl
    }

    fn usb_device(root: &Path, port: &str, vid: &str, pid: &str, serial: &str) -> PathBuf {
        let usb = root.join("devices").join(port);
        fs::create_dir_all(&usb).unwrap();
        fs::write(usb.join("idVendor"), format!("{vid}\n")).unwrap();
        fs::write(usb.join("idProduct"), format!("{pid}\n")).unwrap();
        fs::write(usb.join("serial"), serial).unwrap();
        usb
    }

    fn receiver(root: &Path, port: &str, number: u8, card: u8, serial: &str) -> PathBuf {
        let usb = usb_device(root, port, "046d", "0af7", serial);
        let hid = usb.join("hid");
        let hidraw = root.join("class/hidraw").join(format!("hidraw{number}"));
        for path in [&hid, &hidraw] {
            fs::create_dir_all(path).unwrap();
        }
        fs::write(
            hid.join("uevent"),
            format!("HID_ID=0003:0000046D:00000AF7\nHID_UNIQ={serial}\n"),
        )
        .unwrap();
        symlink(hid, hidraw.join("device")).unwrap();
        capture_card(&usb, root, card, 1)
    }

    #[test]
    fn card_association_distinguishes_identical_duplicate_serial_receivers() {
        let directory = tempfile::tempdir().unwrap();
        let sysfs = directory.path();
        let first = receiver(sysfs, "1-1", 1, 0, "same");
        let second = receiver(sysfs, "1-2", 2, 1, "same");
        let (devices, connections) = crate::devices::discover_with_connections(sysfs);
        assert_eq!(devices.len(), 2);
        let mut matched = Vec::new();
        for device in &devices {
            let card = Card::find(sysfs, &connections, device).unwrap();
            assert!(card.current(sysfs, &connections, device));
            matched.push(card.path);
        }
        matched.sort();
        assert_eq!(matched, [first, second]);
    }

    #[test]
    fn audio_only_microphone_uses_its_own_capture_card() {
        let directory = tempfile::tempdir().unwrap();
        let root = directory.path();
        let yeti = usb_device(root, "1-1", "b58e", "9e84", "same");
        let first = capture_card(&yeti, root, 6, 1);
        let playback = capture_card(&yeti, root, 7, 0);
        fs::create_dir(playback.parent().unwrap().join("pcmC7D0p")).unwrap();
        let other = usb_device(root, "1-2", "b58e", "9e84", "same");
        capture_card(&other, root, 8, 2);
        let (devices, connections) = crate::devices::discover_with_connections(root);
        let selected = devices
            .iter()
            .find(|device| device.id.contains("1-1"))
            .unwrap();
        assert!(selected.hid_path.is_none() && supported(selected));
        let card = Card::find(root, &connections, selected).unwrap();
        assert_eq!(card.path, first);
        assert!(card.current(root, &connections, selected));
        let ambiguous = devices
            .iter()
            .find(|device| device.id.contains("1-2"))
            .unwrap();
        assert!(Card::find(root, &connections, ambiguous).is_err());
        capture_card(&yeti, root, 9, 1);
        assert!(!card.current(root, &connections, selected));
        fs::remove_file(root.join("class/sound/controlC9")).unwrap();
        fs::remove_file(root.join("class/sound/card9")).unwrap();
        assert!(card.current(root, &connections, selected));
        fs::rename(&first, first.with_extension("old")).unwrap();
        assert!(!card.current(root, &connections, selected));
    }

    #[test]
    fn card_observation_rejects_reuse_and_ambiguous_endpoints() {
        let directory = tempfile::tempdir().unwrap();
        let sysfs = directory.path();
        let ctl = receiver(sysfs, "1-1", 1, 0, "same");
        let (devices, connections) = crate::devices::discover_with_connections(sysfs);
        let device = &devices[0];
        let first = Card::find(sysfs, &connections, device).unwrap();
        fs::rename(&ctl, ctl.with_extension("old")).unwrap();
        fs::create_dir(&ctl).unwrap();
        fs::write(ctl.join("dev"), "116:14\n").unwrap();
        assert!(!first.current(sysfs, &connections, device));
        capture_card(&sysfs.join("devices/1-1"), sysfs, 1, 1);
        let error = Card::find(sysfs, &connections, device).unwrap_err();
        assert!(
            error
                .to_string()
                .contains("more than one ALSA control device")
        );
    }
}
