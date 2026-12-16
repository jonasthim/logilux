//! Sysfs USB video identities. Enumeration never opens or starts a video stream.
use super::usb::UsbIdentity;
pub(crate) use super::usb::usb_parent;
use std::{collections::BTreeMap, fmt, fs, io, os::unix::fs::MetadataExt, path::Path};

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub(crate) struct UsbInstance {
    bus: u32,
    number: u32,
    filesystem: u64,
    inode: u64,
    changed_seconds: i64,
    changed_nanos: i64,
}

impl UsbInstance {
    pub(crate) fn same_enumeration(self, other: Self) -> bool {
        (self.bus, self.number, self.filesystem, self.inode)
            == (other.bus, other.number, other.filesystem, other.inode)
    }

    pub fn read(path: &Path) -> io::Result<Self> {
        let stamp = |m: &fs::Metadata| (m.dev(), m.ino(), m.ctime(), m.ctime_nsec());
        let before = stamp(&fs::metadata(path)?);
        let number = |name| -> io::Result<u32> {
            fs::read_to_string(path.join(name))?
                .trim()
                .parse()
                .map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error))
        };
        let bus = number("busnum")?;
        let number = number("devnum")?;
        let (filesystem, inode, changed_seconds, changed_nanos) = stamp(&fs::metadata(path)?);
        if before != (filesystem, inode, changed_seconds, changed_nanos) {
            return Err(io::Error::new(
                io::ErrorKind::NotFound,
                "USB enumeration changed while reading it",
            ));
        }
        Ok(Self {
            bus,
            number,
            filesystem,
            inode,
            changed_seconds,
            changed_nanos,
        })
    }
}

impl fmt::Display for UsbInstance {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            out,
            "{}:{}:{}:{}:{}:{}",
            self.bus,
            self.number,
            self.filesystem,
            self.inode,
            self.changed_seconds,
            self.changed_nanos
        )
    }
}

/// A change is a scheduling hint. Only the camera helper authorizes an open node.
pub(crate) fn instances(sysfs: &Path) -> BTreeMap<String, UsbInstance> {
    enumerate(sysfs)
        .into_iter()
        .filter_map(|camera| {
            let instance = UsbInstance::read(&camera.path).ok()?;
            Some((camera.path_id(sysfs), instance))
        })
        .collect()
}

pub(crate) fn enumerate(sysfs: &Path) -> Vec<UsbIdentity> {
    let mut devices = BTreeMap::new();
    for entry in fs::read_dir(sysfs.join("class/video4linux"))
        .into_iter()
        .flatten()
        .flatten()
    {
        if !entry.file_name().to_string_lossy().starts_with("video") {
            continue;
        }
        let Some(path) = usb_parent(&entry.path().join("device")) else {
            continue;
        };
        if let Some(camera) = UsbIdentity::read(path.clone()) {
            devices.entry(path).or_insert(camera);
        }
    }
    devices.into_values().collect()
}
