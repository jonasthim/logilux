//! Gain and capture mute on the selected PRO X 2 USB receiver.
mod alsa;

use crate::{
    audio_device::usb_parent,
    devices::{Connections, Device},
    error::{Error, Result},
};
use alsa::{Control, Element, Kind};
use serde::{Deserialize, Serialize};
use std::{
    fs::{self, File},
    os::unix::fs::{FileTypeExt, MetadataExt, OpenOptionsExt},
    path::{Path, PathBuf},
    sync::mpsc,
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct State {
    connection: [u64; 3],
    raw_gain: i32,
    pub gain: u8,
    pub muted: bool,
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize)]
pub enum Change {
    Gain(u8),
    Mute(bool),
}

pub fn supported(device: &Device) -> bool {
    device.usb_id == "046d:0af7" && device.kind == "HEADSET"
}

#[derive(Debug, PartialEq, Eq)]
struct Card {
    name: String,
    path: PathBuf,
    usb: PathBuf,
    identity: [u64; 3],
}

impl Card {
    fn observe(root: &Path, name: &str) -> Option<Self> {
        let number = name.strip_prefix("controlC")?;
        number
            .parse::<u16>()
            .ok()
            .filter(|n| n.to_string() == number)?;
        let path = root.join("class/sound").join(name).canonicalize().ok()?;
        let usb = usb_parent(root, &path)?;
        let metadata = path.metadata().ok()?;
        let numbers = fs::read_to_string(path.join("dev")).ok()?;
        let (major, minor) = numbers.trim().split_once(':')?;
        let device = libc::makedev(major.parse().ok()?, minor.parse().ok()?);
        Some(Self {
            name: name.into(),
            path,
            usb,
            identity: [metadata.dev(), metadata.ino(), device],
        })
    }

    fn find(root: &Path, connections: &Connections, device: &Device) -> Result<Self> {
        let usb = connections
            .observed_hid(device)
            .and_then(|hid| hid.usb_path());
        let Some(usb) = usb else {
            return Err(missing());
        };
        if !connections.owns_usb(root, device, usb) {
            return Err(missing());
        }
        let mut cards = fs::read_dir(root.join("class/sound"))?
            .filter_map(std::result::Result::ok)
            .filter_map(|entry| Self::observe(root, entry.file_name().to_str()?))
            .filter(|card| card.usb == usb);
        let card = cards.next().ok_or_else(missing)?;
        if cards.next().is_some() {
            return Err(Error::Unavailable(
                "Receiver has more than one ALSA control device".into(),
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
        connections.owns_usb(root, device, &self.usb)
            && Self::observe(root, &self.name).as_ref() == Some(self)
    }
}

fn missing() -> Error {
    Error::Unavailable("Receiver microphone connection changed or is unavailable".into())
}

fn state(
    control: &impl Control,
    identity: [u64; 3],
    gain: Element,
    switch: Element,
) -> Result<State> {
    let raw_gain = gain.read(control)?;
    let span = gain.max - gain.min;
    let percent = ((raw_gain - gain.min) * 100 + span / 2) / span;
    Ok(State {
        connection: identity,
        raw_gain,
        gain: percent as u8,
        muted: switch.read(control)? == 0,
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
    let gain = Element::query(control, Kind::Gain)?;
    let switch = Element::query(control, Kind::Switch)?;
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
                let steps = (gain.max - gain.min) / gain.step;
                let raw = gain.min + gain.step * ((steps * i32::from(percent) + 50) / 100);
                if raw != before.raw_gain {
                    gain.write(control, raw)?;
                }
            }
            Change::Gain(_) => {
                return Err(Error::Protocol(
                    "Microphone gain must be between 0 and 100 percent".into(),
                ));
            }
            Change::Mute(muted) => {
                if muted != before.muted {
                    switch.write(control, i32::from(!muted))?;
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
pub(crate) struct Worker(Option<JoinHandle<()>>);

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
        if self.active() {
            return Err(Error::Unavailable(
                "Waiting for the previous microphone operation. Refresh again when it finishes."
                    .into(),
            ));
        }
        if let Some(previous) = self.0.take() {
            let _ = previous.join();
        }
        let (tx, rx) = mpsc::sync_channel(1);
        let deadline = Instant::now() + budget;
        self.0 = Some(
            thread::Builder::new()
                .name("headset-microphone".into())
                .spawn(move || {
                    let _ = tx.send(operation(deadline));
                })?,
        );
        match rx.recv_timeout(deadline.saturating_duration_since(Instant::now())) {
            Ok(result) => {
                if let Some(worker) = self.0.take() {
                    let _ = worker.join();
                }
                result
            }
            Err(_) => Err(Error::Unavailable("Microphone operation did not finish in time. Refresh the actual settings before retrying.".into())),
        }
    }

    pub fn active(&self) -> bool {
        self.0.as_ref().is_some_and(|worker| !worker.is_finished())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::symlink;

    fn receiver(root: &Path, port: &str, number: u8, card: u8, serial: &str) -> PathBuf {
        let usb = root.join("devices").join(port);
        let hid = usb.join("hid");
        let ctl = usb.join("sound").join(format!("controlC{card}"));
        let hidraw = root.join("class/hidraw").join(format!("hidraw{number}"));
        for path in [&hid, &ctl, &hidraw, &root.join("class/sound")] {
            fs::create_dir_all(path).unwrap();
        }
        fs::write(usb.join("idVendor"), "046d\n").unwrap();
        fs::write(usb.join("idProduct"), "0af7\n").unwrap();
        fs::write(usb.join("serial"), serial).unwrap();
        fs::write(
            hid.join("uevent"),
            format!("HID_ID=0003:0000046D:00000AF7\nHID_UNIQ={serial}\n"),
        )
        .unwrap();
        fs::write(ctl.join("dev"), format!("116:{}\n", card + 14)).unwrap();
        symlink(hid, hidraw.join("device")).unwrap();
        symlink(
            &ctl,
            root.join("class/sound").join(format!("controlC{card}")),
        )
        .unwrap();
        ctl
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
        let other = ctl.with_file_name("controlC1");
        fs::create_dir(&other).unwrap();
        fs::write(other.join("dev"), "116:15\n").unwrap();
        symlink(other, sysfs.join("class/sound/controlC1")).unwrap();
        let error = Card::find(sysfs, &connections, device).unwrap_err();
        assert!(
            error
                .to_string()
                .contains("more than one ALSA control device")
        );
    }

    #[test]
    fn timeout_retains_one_owner_and_blocks_another_operation() {
        let mut worker = Worker::default();
        let (release, stalled) = mpsc::channel();
        let expected = State {
            connection: [0; 3],
            raw_gain: 74,
            gain: 100,
            muted: false,
        };
        let error = worker
            .exchange(Duration::from_millis(5), move |_| {
                stalled.recv().unwrap();
                Ok(expected)
            })
            .unwrap_err();
        assert!(error.to_string().contains("did not finish in time"));
        assert!(worker.active());
        assert!(
            worker
                .exchange(Duration::from_millis(5), |_| panic!(
                    "second operation started"
                ))
                .is_err()
        );
        release.send(()).unwrap();
        worker.0.take().unwrap().join().unwrap();
        assert_eq!(
            worker
                .exchange(Duration::from_secs(1), move |_| Ok(expected))
                .unwrap(),
            expected
        );
    }
}
