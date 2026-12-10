//! Ephemeral discovery evidence. Never persisted or sent over IPC.
use super::Device;
use std::{
    collections::BTreeMap,
    fs,
    io::Read,
    os::unix::fs::MetadataExt,
    path::{Path, PathBuf},
};

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Directory {
    path: PathBuf,
    dev: u64,
    ino: u64,
}
impl Directory {
    fn read(path: PathBuf) -> Option<Self> {
        let meta = fs::metadata(&path).ok()?;
        meta.is_dir().then_some(Self {
            path,
            dev: meta.dev(),
            ino: meta.ino(),
        })
    }
}
#[derive(Clone, Debug, PartialEq, Eq)]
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
    pub fn usb_path(&self) -> Option<&Path> {
        self.usb.as_ref().map(|u| u.path.as_path())
    }
}

/// Connections captured atomically with the HID identity used by discovery.
#[derive(Default)]
pub struct Connections(BTreeMap<PathBuf, (String, Hid)>);
impl Connections {
    pub(crate) fn insert(&mut self, path: PathBuf, id: String, hid: Hid) {
        self.0.insert(path, (id, hid));
    }
    pub(crate) fn owns_usb(&self, sysfs: &Path, device: &Device, usb: &Path) -> bool {
        let Some(endpoint) = device.hid_path.as_ref() else {
            return false;
        };
        let Some((id, observed)) = self.0.get(endpoint) else {
            return false;
        };
        let physical_id = device
            .hidpp
            .as_ref()
            .and_then(|h| h.parent_id.as_ref())
            .unwrap_or(&device.id);
        if id != physical_id || observed.usb_path() != Some(usb) {
            return false;
        }
        let Some(name) = endpoint.file_name() else {
            return false;
        };
        Hid::read(sysfs, &sysfs.join("class/hidraw").join(name).join("device")).as_ref()
            == Some(observed)
    }
}
