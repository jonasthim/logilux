//! Sysfs USB video identities. Enumeration never opens or starts a video stream.
use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
};

#[derive(Debug)]
pub(crate) struct UsbVideo {
    pub path: PathBuf,
    pub usb_id: String,
    pub serial: Option<String>,
    pub product: String,
}

pub(crate) fn usb_parent(interface: &Path) -> Option<PathBuf> {
    fs::canonicalize(interface)
        .ok()?
        .ancestors()
        .find(|p| p.join("idVendor").is_file() && p.join("idProduct").is_file())
        .map(Path::to_path_buf)
}

impl UsbVideo {
    pub fn read(path: PathBuf) -> Option<Self> {
        let vid =
            u16::from_str_radix(fs::read_to_string(path.join("idVendor")).ok()?.trim(), 16).ok()?;
        let pid = u16::from_str_radix(fs::read_to_string(path.join("idProduct")).ok()?.trim(), 16)
            .ok()?;
        let serial = fs::read_to_string(path.join("serial")).unwrap_or_default();
        let serial = serial.trim();
        Some(Self {
            product: fs::read_to_string(path.join("product"))
                .unwrap_or_default()
                .trim()
                .to_owned(),
            path,
            usb_id: format!("{vid:04x}:{pid:04x}"),
            serial: (!serial.is_empty() && serial.chars().any(|c| c != '0'))
                .then(|| serial.to_owned()),
        })
    }

    pub fn path_id(&self, sysfs: &Path) -> String {
        let root = fs::canonicalize(sysfs).unwrap_or_else(|_| sysfs.to_path_buf());
        let path = self.path.strip_prefix(root).unwrap_or(&self.path);
        format!("{}:usb-path:{}", self.usb_id, path.to_string_lossy())
    }

    pub fn matches(&self, device: &super::Device, sysfs: &Path, bus: &str) -> bool {
        if device.usb_id != self.usb_id {
            return false;
        }
        if device.id == self.path_id(sysfs)
            || self
                .serial
                .as_ref()
                .is_some_and(|s| device.id == format!("{}:{s}", self.usb_id))
            || (!bus.is_empty() && device.id == format!("{}:{bus}", self.usb_id))
        {
            return true;
        }
        // Keep existing HID camera identities, but only on the same physical USB unit.
        for entry in fs::read_dir(sysfs.join("class/hidraw"))
            .into_iter()
            .flatten()
            .flatten()
        {
            let interface = entry.path().join("device");
            if usb_parent(&interface).as_ref() != Some(&self.path) {
                continue;
            }
            let text = fs::read_to_string(interface.join("uevent")).unwrap_or_default();
            let values: BTreeMap<_, _> = text
                .lines()
                .filter_map(|line| line.split_once('='))
                .collect();
            let location = super::hid_location(
                values.get("HID_UNIQ").copied().unwrap_or(""),
                values.get("HID_PHYS").copied().unwrap_or(""),
                &entry.path(),
            );
            if device.id == format!("{}:{location}", self.usb_id) {
                return true;
            }
        }
        false
    }
}

pub(crate) fn enumerate(sysfs: &Path) -> Vec<UsbVideo> {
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
        if let Some(camera) = UsbVideo::read(path.clone()) {
            devices.entry(path).or_insert(camera);
        }
    }
    devices.into_values().collect()
}
