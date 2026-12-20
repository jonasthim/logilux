//! ALSA card observations for catalogue devices that have no HID interface.
use super::{observation::Directory, usb::usb_parent};
use std::{
    fs,
    path::{Path, PathBuf},
};

#[derive(Clone, Copy)]
pub(crate) enum Direction {
    Capture,
    Playback,
}

#[derive(PartialEq, Eq)]
pub(crate) struct Card {
    directory: Directory,
    usb: Directory,
    capture: u32,
    playback: bool,
}

impl Card {
    pub fn read(sysfs: &Path, number: u32) -> Option<Self> {
        let root = fs::canonicalize(sysfs).ok()?;
        let name = format!("card{number}");
        let class = root.join("class/sound").join(&name);
        let path = fs::canonicalize(&class).ok()?;
        let interface = fs::canonicalize(class.join("device")).ok()?;
        if !path.starts_with(root.join("devices"))
            || !path.starts_with(&interface)
            || path.file_name()? != name.as_str()
        {
            return None;
        }
        let directory = Directory::read(path.clone())?;
        let usb = usb_parent(&interface).filter(|path| path.starts_with(root.join("devices")))?;
        let usb = Directory::read(usb)?;

        let prefix = format!("pcmC{number}D");
        let mut capture = 0;
        let mut playback = false;
        for entry in fs::read_dir(&path).ok()?.flatten() {
            if !entry.file_type().is_ok_and(|kind| kind.is_dir()) {
                continue;
            }
            let name = entry.file_name();
            let Some(pcm) = name.to_str().and_then(|name| name.strip_prefix(&prefix)) else {
                continue;
            };
            let Some((device, direction)) = pcm.split_at_checked(pcm.len().saturating_sub(1))
            else {
                continue;
            };
            if !device.is_empty() && device.bytes().all(|byte| byte.is_ascii_digit()) {
                capture += u32::from(direction == "c");
                playback |= direction == "p";
            }
        }
        if Directory::read(path.clone()).as_ref() != Some(&directory)
            || Directory::read(usb.path().to_path_buf()).as_ref() != Some(&usb)
            || fs::canonicalize(&class).ok()? != path
            || fs::canonicalize(class.join("device")).ok()? != interface
        {
            return None;
        }
        Some(Self {
            directory,
            usb,
            capture,
            playback,
        })
    }

    pub fn usb_path(&self) -> &Path {
        self.usb.path()
    }

    pub fn has_single_capture(&self) -> bool {
        self.capture == 1
    }

    pub fn supports(&self, direction: Direction) -> bool {
        match direction {
            Direction::Capture => self.capture != 0,
            Direction::Playback => self.playback,
        }
    }
}

pub(super) fn cards(sysfs: &Path) -> impl Iterator<Item = (u32, Card)> {
    fs::read_dir(sysfs.join("class/sound"))
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|entry| card_number(entry.path()))
        .filter_map(move |number| Card::read(sysfs, number).map(|card| (number, card)))
}

fn card_number(path: PathBuf) -> Option<u32> {
    let number = path.file_name()?.to_str()?.strip_prefix("card")?;
    if number.is_empty() || !number.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    let parsed = number.parse::<u32>().ok()?;
    (parsed < 4096 && parsed.to_string() == number).then_some(parsed)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::os::unix::fs::symlink;

    fn usb_card(
        root: &Path,
        number: u32,
        port: &str,
        vid: &str,
        pid: &str,
        streams: &[&str],
    ) -> PathBuf {
        let usb = root.join("devices/usb1").join(port);
        let interface = usb.join(format!("{port}:1.0"));
        let card = interface.join("sound").join(format!("card{number}"));
        let class = root.join("class/sound");
        fs::create_dir_all(&card).unwrap();
        fs::create_dir_all(&class).unwrap();
        for (attr, value) in [("idVendor", vid), ("idProduct", pid), ("serial", "serial")] {
            fs::write(usb.join(attr), format!("{value}\n")).unwrap();
        }
        symlink(&interface, card.join("device")).unwrap();
        symlink(&card, class.join(format!("card{number}"))).unwrap();
        for stream in streams {
            fs::create_dir_all(card.join(stream)).unwrap();
        }
        usb
    }

    #[test]
    fn only_known_audio_models_with_usable_pcm_directions_appear() {
        let temp = tempfile::tempdir().unwrap();
        let sysfs = temp.path();
        usb_card(sysfs, 0, "1-1", "b58e", "9e84", &["pcmC0D0c"]);
        usb_card(sysfs, 1, "1-2", "046d", "0ab7", &["pcmC1D0p"]);
        usb_card(sysfs, 2, "1-3", "046d", "0a78", &["pcmC2D0p"]);
        usb_card(sysfs, 3, "1-4", "046d", "0893", &["pcmC3D0c"]);
        usb_card(sysfs, 4, "1-5", "046d", "ffff", &["pcmC4D0c"]);
        usb_card(
            sysfs,
            5,
            "1-6",
            "046d",
            "0ac4",
            &["controlC5", "pcmC5Dmissingc"],
        );
        usb_card(sysfs, 6, "1-7", "046d", "0ac4", &["pcmC6D0c", "pcmC6D0p"]);
        let devices = super::super::discover(sysfs);
        assert_eq!(
            devices
                .iter()
                .map(|d| d.model_id.as_str())
                .collect::<Vec<_>>(),
            ["g560", "g535", "yeti_classic"],
        );
        assert!(
            devices
                .iter()
                .all(|d| d.hid_path.is_none() && d.hidpp.is_none())
        );
    }

    #[test]
    fn earbuds_use_only_their_observed_usb_playback_and_capture_cards() {
        let temp = tempfile::tempdir().unwrap();
        let sysfs = temp.path();
        usb_card(sysfs, 0, "1-1", "046d", "0a7b", &["pcmC0D0p", "pcmC0D0c"]);
        usb_card(sysfs, 1, "1-2", "046d", "0a7b", &["pcmC1D0p"]);
        usb_card(sysfs, 2, "1-3", "046d", "0a7b", &["controlC2"]);
        let (devices, connections) = super::super::discover_with_connections(sysfs);
        assert_eq!(devices.len(), 2);
        assert!(
            devices
                .iter()
                .all(|d| d.name == "G FITS" && d.kind == "EARBUDS" && d.hid_path.is_none())
        );
        let sink = |card| json!({"properties": {"media.class":"Audio/Sink", "device.api":"alsa", "alsa.card":card}});
        let source = |card| json!({"properties": {"media.class":"Audio/Source", "device.api":"alsa", "alsa.card":card}});
        let left =
            crate::audio_device::sink_owner(sysfs, &devices, &connections, &sink(0)).unwrap();
        let right =
            crate::audio_device::sink_owner(sysfs, &devices, &connections, &sink(1)).unwrap();
        assert_ne!(left, right);
        assert_eq!(
            crate::audio_device::source_owner(sysfs, &devices, &connections, &source(0)),
            Some(left)
        );
        assert_eq!(
            crate::audio_device::source_owner(sysfs, &devices, &connections, &source(1)),
            None
        );
        assert_eq!(
            crate::audio_device::sink_owner(sysfs, &devices, &connections, &sink(2)),
            None
        );
        fs::remove_file(sysfs.join("class/sound/card1")).unwrap();
        assert_eq!(
            crate::audio_device::sink_owner(sysfs, &devices, &connections, &sink(1)),
            None
        );
    }

    #[test]
    fn card_numbers_and_duplicate_serials_do_not_change_physical_profile_keys() {
        let temp = tempfile::tempdir().unwrap();
        let sysfs = temp.path();
        let first = usb_card(sysfs, 0, "1-1", "046d", "0ab7", &["pcmC0D0c"]);
        usb_card(sysfs, 1, "1-2", "046d", "0ab7", &["pcmC1D0c"]);
        usb_card(sysfs, 2, "1-1", "046d", "0ab7", &["pcmC2D0c"]);
        let initial = super::super::discover(sysfs);
        assert_eq!(initial.len(), 2);
        fs::remove_file(sysfs.join("class/sound/card0")).unwrap();
        fs::remove_file(sysfs.join("class/sound/card1")).unwrap();

        let interface = first.join("1-1:1.0/HID");
        let class = sysfs.join("class/hidraw/hidraw99");
        fs::create_dir_all(&interface).unwrap();
        fs::create_dir_all(&class).unwrap();
        fs::write(
            interface.join("uevent"),
            "HID_ID=0003:0000046D:00000AB7\nHID_UNIQ=serial\n",
        )
        .unwrap();
        symlink(interface, class.join("device")).unwrap();

        let after = super::super::discover(sysfs);
        assert_eq!(after.len(), 1);
        assert_eq!(after[0].id, initial[0].id);
        assert!(after[0].hid_path.is_some());
    }

    #[test]
    fn source_association_checks_the_current_card_under_the_observed_usb_port() {
        let temp = tempfile::tempdir().unwrap();
        let sysfs = temp.path();
        let usb = usb_card(sysfs, 0, "1-1", "046d", "0ab7", &["pcmC0D0c"]);
        usb_card(sysfs, 1, "1-2", "046d", "0ab7", &["pcmC1D0c"]);
        let (devices, previous) = super::super::discover_with_connections(sysfs);
        let target = &devices[0];
        assert_eq!(
            previous.current_usb_path(sysfs, target),
            Some(usb.as_path())
        );
        let source = json!({
            "name": "anonymous", "description": "Unrelated label",
            "properties": {
                "media.class": "Audio/Source", "device.api": "alsa",
                "device.bus": "usb", "api.alsa.pcm.card": 0
            }
        });
        let owner =
            |connections| crate::audio_device::source_owner(sysfs, &devices, connections, &source);
        assert_eq!(owner(&previous).as_deref(), Some(target.id.as_str()));

        let card = sysfs.join("class/sound/card0");
        let physical = fs::canonicalize(&card).unwrap();
        fs::rename(&physical, physical.with_file_name("previous-card")).unwrap();
        fs::remove_file(card).unwrap();
        usb_card(sysfs, 0, "1-1", "046d", "0ab7", &["pcmC0D0c"]);
        assert_eq!(owner(&previous), None);
        assert_eq!(previous.current_usb_path(sysfs, target), None);

        let (_, current) = super::super::discover_with_connections(sysfs);
        assert_eq!(owner(&current).as_deref(), Some(target.id.as_str()));
        fs::remove_file(sysfs.join("class/sound/card0")).unwrap();
        assert_eq!(owner(&current), None);
    }
}
