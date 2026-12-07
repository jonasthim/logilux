pub mod centurion;
pub mod hidpp;
pub mod hidpp_controls;
pub mod registry;
pub mod transport;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Device {
    pub id: String,
    pub model_id: String,
    pub name: String,
    pub kind: String,
    pub usb_id: String,
    pub hid_path: Option<PathBuf>,
    pub capabilities: Vec<String>,
    pub status: String,
    pub battery: Option<u8>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hidpp: Option<registry::HidppAddress>,
}
#[derive(Deserialize)]
struct Catalog {
    models: Vec<CatalogModel>,
}
#[derive(Deserialize)]
struct CatalogModel {
    model_id: String,
    name: String,
    kind: String,
    usb_ids: Vec<String>,
    capabilities: Vec<String>,
}
pub fn discover(sysfs: &Path) -> Vec<Device> {
    use std::{collections::BTreeMap, fs};
    let catalog: Catalog = serde_json::from_str(include_str!("../../data/device-catalog.json"))
        .expect("built-in catalogue must parse");
    let Ok(entries) = fs::read_dir(sysfs.join("class/hidraw")) else {
        return vec![];
    };
    let mut devices: BTreeMap<String, Device> = BTreeMap::new();
    let mut scores: BTreeMap<String, u8> = BTreeMap::new();
    for entry in entries.flatten() {
        let Ok(text) = fs::read_to_string(entry.path().join("device/uevent")) else {
            continue;
        };
        let values: BTreeMap<&str, &str> = text
            .lines()
            .filter_map(|line| line.split_once('='))
            .collect();
        let Some(raw) = values.get("HID_ID") else {
            continue;
        };
        let fields: Vec<_> = raw.split(':').collect();
        if fields.len() != 3 {
            continue;
        }
        let (Ok(vid), Ok(pid)) = (
            u16::from_str_radix(fields[1].trim_start_matches('0'), 16),
            u16::from_str_radix(fields[2].trim_start_matches('0'), 16),
        ) else {
            continue;
        };
        let usb_id = format!("{vid:04x}:{pid:04x}");
        let model = catalog.models.iter().find(|m| m.usb_ids.contains(&usb_id));
        if vid != 0x046d && model.is_none() {
            continue;
        }
        let serial = values.get("HID_UNIQ").copied().unwrap_or("");
        let phys = values.get("HID_PHYS").copied().unwrap_or("");
        let location = if !serial.is_empty() && serial.chars().any(|c| c != '0') {
            serial.to_owned()
        } else if !phys.is_empty() {
            phys.split("/input").next().unwrap_or(phys).to_owned()
        } else {
            fs::canonicalize(entry.path().join("device"))
                .ok()
                .and_then(|p| p.parent().map(|p| p.to_string_lossy().to_string()))
                .unwrap_or_else(|| entry.file_name().to_string_lossy().to_string())
        };
        let id = format!("{usb_id}:{location}");
        let path = Path::new("/dev").join(entry.file_name());
        let descriptor =
            fs::read(entry.path().join("device/report_descriptor")).unwrap_or_default();
        let centurion = usb_id == "046d:0af7" && descriptor.windows(2).any(|p| p == [0x85, 0x51]);
        let reports = hidpp::ReportSupport::from_descriptor(&descriptor);
        let score = if centurion {
            10
        } else {
            u8::from(reports.short) + 2 * u8::from(reports.long) + 3 * u8::from(reports.very_long)
        };
        let readable = path.exists();
        let candidate = Device {
            id: id.clone(),
            model_id: model.map(|m| m.model_id.clone()).unwrap_or_default(),
            name: model.map(|m| m.name.clone()).unwrap_or_else(|| {
                values
                    .get("HID_NAME")
                    .copied()
                    .unwrap_or("Logitech device")
                    .to_owned()
            }),
            kind: model
                .map(|m| m.kind.clone())
                .unwrap_or_else(|| "UNKNOWN".into()),
            usb_id,
            hid_path: Some(path),
            capabilities: model.map(|m| m.capabilities.clone()).unwrap_or_default(),
            status: if !readable {
                "Device node unavailable in this environment".into()
            } else if centurion {
                "Receiver detected. Read headset settings to check the connection.".into()
            } else {
                "Detected; model-specific Linux controls require verification".into()
            },
            battery: None,
            hidpp: reports.available().then_some(registry::HidppAddress {
                index: 255,
                bluetooth: fields[0] == "0005" || fields[0] == "00000005",
                reports,
                parent_id: None,
                identity: None,
            }),
        };
        if !devices.contains_key(&id)
            || score > scores[&id]
            || (score == scores[&id] && candidate.hid_path < devices[&id].hid_path)
        {
            scores.insert(id.clone(), score);
            devices.insert(id, candidate);
        }
    }
    devices.into_values().collect()
}
#[derive(Clone, Debug, Serialize, Deserialize, Default)]
pub struct ApplyReport {
    pub device_id: String,
    pub applied: Vec<String>,
    pub unavailable: Vec<String>,
    pub errors: Vec<String>,
}
