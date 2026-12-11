//! Physical USB identity shared by HID, video and sound discovery.
use std::{
    fs,
    path::{Path, PathBuf},
};

#[derive(Debug)]
pub(crate) struct UsbIdentity {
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

impl UsbIdentity {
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
        // Port + serial is stable across interface enumeration and other units'
        // hot-plug events. Raw serial alone can transfer between duplicate units.
        let serial: String = self
            .serial
            .as_deref()
            .unwrap_or("")
            .bytes()
            .map(|byte| format!("{byte:02x}"))
            .collect();
        format!(
            "{}:usb-path:{serial}:{}",
            self.usb_id,
            path.to_string_lossy()
        )
    }
}
