//! Ephemeral discovery evidence. Never persisted or sent over IPC.
use super::Device;
use std::{
    collections::BTreeMap,
    fs,
    io::Read,
    os::unix::fs::MetadataExt,
    path::{Path, PathBuf},
};

#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub(crate) struct Directory {
    path: PathBuf,
    dev: u64,
    ino: u64,
}
impl Directory {
    pub(super) fn read(path: PathBuf) -> Option<Self> {
        let meta = fs::metadata(&path).ok()?;
        meta.is_dir().then_some(Self {
            path,
            dev: meta.dev(),
            ino: meta.ino(),
        })
    }

    pub(super) fn path(&self) -> &Path {
        &self.path
    }
}
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub(crate) struct Hid {
    directory: Directory,
    usb: Option<Directory>,
    pub text: String,
}
impl Hid {
    pub fn read(sysfs: &Path, endpoint: &Path) -> Option<Self> {
        use std::os::unix::fs::OpenOptionsExt;
        let root = fs::canonicalize(sysfs).ok()?;
        let path = fs::canonicalize(endpoint).ok()?;
        if !path.starts_with(&root) {
            return None;
        }
        let directory = Directory::read(path.clone())?;
        let usb = super::video::usb_parent(&path)
            .filter(|p| p.starts_with(root.join("devices")))
            .and_then(Directory::read);
        let file = fs::OpenOptions::new()
            .read(true)
            .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK | libc::O_CLOEXEC)
            .open(path.join("uevent"))
            .ok()?;
        if !file.metadata().ok()?.is_file() {
            return None;
        }
        let mut text = String::new();
        file.take(4097).read_to_string(&mut text).ok()?;
        if text.len() > 4096
            || Directory::read(path) != Some(directory.clone())
            || fs::canonicalize(endpoint).ok()? != directory.path
            || usb
                .as_ref()
                .is_some_and(|u| Directory::read(u.path.clone()).as_ref() != Some(u))
        {
            return None;
        }
        Some(Self {
            directory,
            usb,
            text,
        })
    }
    pub fn path(&self) -> &Path {
        &self.directory.path
    }

    pub fn usb_path(&self) -> Option<&Path> {
        self.usb.as_ref().map(|u| u.path.as_path())
    }

    pub(crate) fn usb_instance(&self) -> Option<super::video::UsbInstance> {
        let parent = self.usb.as_ref()?;
        let instance = super::video::UsbInstance::read(parent.path()).ok()?;
        (Directory::read(parent.path.clone()).as_ref() == Some(parent)).then_some(instance)
    }

    pub(crate) fn same_physical_connection(&self, other: &Self) -> bool {
        match (&self.usb, &other.usb) {
            (Some(left), Some(right)) => left == right,
            _ => self == other,
        }
    }

    pub(super) fn usb_identity(&self) -> Option<[u64; 4]> {
        let usb = self.usb.as_ref()?;
        Some([self.directory.dev, self.directory.ino, usb.dev, usb.ino])
    }

    pub(super) fn matches_usb(&self, vid: u16, pid: u16) -> bool {
        let Some(usb) = self.usb.as_ref() else {
            return false;
        };
        let read_id = |file| {
            let value = fs::read_to_string(usb.path.join(file)).ok()?;
            u16::from_str_radix(value.trim(), 16).ok()
        };
        read_id("idVendor") == Some(vid)
            && read_id("idProduct") == Some(pid)
            && Directory::read(usb.path.clone()).as_ref() == Some(usb)
    }

    pub fn usb_product(&self, vid: u16, pid: u16) -> Option<String> {
        if !self.matches_usb(vid, pid) {
            return None;
        }
        let usb = self.usb.as_ref()?;
        let product = fs::read_to_string(usb.path.join("product")).ok()?;
        if Directory::read(usb.path.clone()).as_ref() != Some(usb) {
            return None;
        }
        Some(product)
    }
}

/// Physical connections observed during device discovery.
#[derive(Default)]
pub struct Connections {
    hid: BTreeMap<PathBuf, (String, Hid)>,
    sound: BTreeMap<String, BTreeMap<u32, super::sound::Card>>,
    video_usb: BTreeMap<String, (PathBuf, super::video::UsbInstance)>,
}
impl Connections {
    pub(crate) fn insert(&mut self, path: PathBuf, id: String, hid: Hid) {
        self.hid.insert(path, (id, hid));
    }

    pub(super) fn record_sound_card(&mut self, id: &str, number: u32, card: super::sound::Card) {
        self.sound
            .entry(id.into())
            .or_default()
            .insert(number, card);
    }

    pub(super) fn record_video_usb(&mut self, id: &str, usb: &Path) {
        if let Ok(instance) = super::video::UsbInstance::read(usb) {
            self.video_usb.insert(id.into(), (usb.into(), instance));
        }
    }

    pub(crate) fn current_usb_path(&self, sysfs: &Path, device: &Device) -> Option<&Path> {
        if let Some((path, instance)) = self.video_usb.get(&device.id) {
            let identity = super::usb::UsbIdentity::read(path.clone())?;
            if identity.path_id(sysfs) != device.id {
                return None;
            }
            return (super::video::UsbInstance::read(path).ok().as_ref() == Some(instance))
                .then_some(path.as_path());
        }
        if device.hid_path.is_some() {
            return self.current_hid(sysfs, device)?.usb_path();
        }
        self.sound
            .get(&device.id)?
            .iter()
            .find_map(|(&number, card)| {
                (super::sound::Card::read(sysfs, number).as_ref() == Some(card))
                    .then_some(card.usb_path())
            })
    }

    pub(crate) fn owns_audio(
        &self,
        sysfs: &Path,
        device: &Device,
        usb: &Path,
        number: u32,
        direction: super::sound::Direction,
    ) -> bool {
        if device.hid_path.is_some() {
            return self.owns_usb(sysfs, device, usb);
        }
        let Some(card) = self
            .sound
            .get(&device.id)
            .and_then(|cards| cards.get(&number))
        else {
            return false;
        };
        card.usb_path() == usb
            && card.supports(direction)
            && super::sound::Card::read(sysfs, number).as_ref() == Some(card)
    }
    pub(crate) fn owns_capture_mixer(
        &self,
        sysfs: &Path,
        device: &Device,
        usb: &Path,
        number: u32,
    ) -> bool {
        self.owns_audio(sysfs, device, usb, number, super::sound::Direction::Capture)
            && super::sound::Card::read(sysfs, number)
                .is_some_and(|card| card.usb_path() == usb && card.has_single_capture())
    }

    pub(crate) fn owns_usb(&self, sysfs: &Path, device: &Device, usb: &Path) -> bool {
        self.current_hid(sysfs, device)
            .is_some_and(|hid| hid.usb_path() == Some(usb))
    }

    pub(crate) fn owns_hid(&self, sysfs: &Path, device: &Device) -> bool {
        self.current_hid(sysfs, device).is_some()
    }

    fn current_hid(&self, sysfs: &Path, device: &Device) -> Option<&Hid> {
        let endpoint = device.hid_path.as_ref()?;
        let observed = self.observed_hid(device)?;
        let path = sysfs
            .join("class/hidraw")
            .join(endpoint.file_name()?)
            .join("device");
        (Hid::read(sysfs, &path).as_ref() == Some(observed)).then_some(observed)
    }

    pub(crate) fn physical_interfaces<'a>(
        &'a self,
        device_id: &'a str,
    ) -> impl Iterator<Item = (&'a Path, &'a Hid)> + 'a {
        self.hid
            .iter()
            .filter_map(move |(path, (id, hid))| (id == device_id).then_some((path.as_path(), hid)))
    }

    pub(crate) fn observed_hid(&self, device: &Device) -> Option<&Hid> {
        let (id, observed) = self.hid.get(device.hid_path.as_ref()?)?;
        let physical_id = device
            .hidpp
            .as_ref()
            .and_then(|h| h.parent_id.as_ref())
            .unwrap_or(&device.id);
        (id == physical_id).then_some(observed)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::symlink;

    #[test]
    fn observed_hid_rejects_reuse_of_the_same_device_node_name() {
        let root = tempfile::tempdir().unwrap();
        let sysfs = root.path();
        let interface = sysfs.join("class/hidraw/hidraw987654");
        let original = sysfs.join("devices/original");
        let replacement = sysfs.join("devices/replacement");
        fs::create_dir_all(&interface).unwrap();
        for path in [&original, &replacement] {
            fs::create_dir_all(path).unwrap();
            fs::write(path.join("uevent"), "HID_ID=0005:0000046D:0000B034\n").unwrap();
            fs::write(
                path.join("report_descriptor"),
                [6, 0, 255, 0x85, 16, 0x75, 8, 0x95, 6, 0x81, 0, 0x91, 0],
            )
            .unwrap();
        }
        let link = interface.join("device");
        symlink(original, &link).unwrap();
        let (devices, connections) = super::super::discover_with_connections(sysfs);
        let [device] = devices.as_slice() else {
            panic!("expected one HID device");
        };
        assert!(device.hidpp.is_some());
        assert!(connections.owns_hid(sysfs, device));
        fs::remove_file(&link).unwrap();
        symlink(replacement, &link).unwrap();
        assert!(!connections.owns_hid(sysfs, device));
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(2);
        assert!(matches!(
            super::super::registry::open_current_verified(sysfs, &connections, device, deadline),
            Err(crate::error::Error::Unavailable(message)) if message.contains("HID interface changed")
        ));
    }
}
