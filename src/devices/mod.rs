pub mod centurion;
pub mod hidpp;
pub mod hidpp_controls;
pub mod registry;
pub mod transport;
pub(crate) mod video;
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
    discover_with_video_locations(sysfs).0
}
pub(crate) fn discover_with_video_locations(
    sysfs: &Path,
) -> (Vec<Device>, std::collections::BTreeMap<String, PathBuf>) {
    use std::{collections::BTreeMap, fs};
    let catalog: Catalog = serde_json::from_str(include_str!("../../data/device-catalog.json"))
        .expect("built-in catalogue must parse");
    let entries = fs::read_dir(sysfs.join("class/hidraw"));
    let mut devices: BTreeMap<String, Device> = BTreeMap::new();
    let mut scores: BTreeMap<String, u8> = BTreeMap::new();
    let mut hid_usb: BTreeMap<PathBuf, Vec<(Device, u8)>> = BTreeMap::new();
    for entry in entries.into_iter().flatten().flatten() {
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
        let location = hid_location(serial, phys, &entry.path());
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
        if let Some(usb) = video::usb_parent(&entry.path().join("device")) {
            hid_usb
                .entry(usb)
                .or_default()
                .push((candidate.clone(), score));
        }
        if !devices.contains_key(&id)
            || score > scores[&id]
            || (score == scores[&id] && candidate.hid_path < devices[&id].hid_path)
        {
            scores.insert(id.clone(), score);
            devices.insert(id, candidate);
        }
    }
    let mut cameras: BTreeMap<PathBuf, (video::UsbVideo, bool)> = video::enumerate(sysfs)
        .into_iter()
        .map(|camera| (camera.path.clone(), (camera, true)))
        .collect();
    // Include HID-only catalogue cameras in identity allocation, so their IDs
    // cannot be overwritten by a video-only camera's USB serial.
    for (path, entries) in &hid_usb {
        if entries.iter().any(|(device, _)| device.kind == "CAMERA")
            && let Some(camera) = video::UsbVideo::read(path.clone())
        {
            cameras.entry(path.clone()).or_insert((camera, false));
        }
    }
    let mut candidates = Vec::new();
    for (camera, has_video) in cameras.values() {
        let model = catalog
            .models
            .iter()
            .find(|m| m.usb_ids.contains(&camera.usb_id));
        if !camera.usb_id.starts_with("046d:") && !model.is_some_and(|m| m.kind == "CAMERA") {
            continue;
        }
        if model.is_some_and(|m| m.kind != "CAMERA") {
            continue;
        }
        let mut existing = hid_usb.get(&camera.path).cloned().unwrap_or_default();
        // Same report-score and lexicographic endpoint preference as HID discovery.
        existing.sort_by(|(a, sa), (b, sb)| {
            sb.cmp(sa)
                .then_with(|| a.hid_path.cmp(&b.hid_path))
                .then_with(|| a.id.cmp(&b.id))
        });
        let old = existing.first().map(|(device, _)| device);
        for (entry, _) in &existing {
            devices.remove(&entry.id);
        }
        let serial_unique = camera.serial.as_ref().is_some_and(|serial| {
            cameras
                .values()
                .filter(|(other, _)| {
                    other.usb_id == camera.usb_id && other.serial.as_ref() == Some(serial)
                })
                .count()
                == 1
        });
        let id = old.map(|d| d.id.clone()).unwrap_or_else(|| {
            if serial_unique {
                format!("{}:{}", camera.usb_id, camera.serial.as_deref().unwrap())
            } else {
                camera.path_id(sysfs)
            }
        });
        let device = Device {
            id,
            model_id: model.map(|m| m.model_id.clone()).unwrap_or_default(),
            name: model.map(|m| m.name.clone()).unwrap_or_else(|| {
                if camera.product.is_empty() {
                    "Logitech camera".into()
                } else {
                    camera.product.clone()
                }
            }),
            kind: "CAMERA".into(),
            usb_id: camera.usb_id.clone(),
            hid_path: old.and_then(|d| d.hid_path.clone()),
            capabilities: model.map(|m| m.capabilities.clone()).unwrap_or_default(),
            status: if *has_video {
                "USB video camera detected; read controls to check access and supported settings"
                    .into()
            } else {
                old.map(|d| d.status.clone()).unwrap_or_default()
            },
            battery: old.and_then(|d| d.battery),
            hidpp: old.and_then(|d| d.hidpp.clone()),
        };
        candidates.push((camera, *has_video, device));
    }
    let mut counts = BTreeMap::<String, usize>::new();
    for (_, _, device) in &candidates {
        *counts.entry(device.id.clone()).or_default() += 1;
    }
    let mut locations = BTreeMap::new();
    for (camera, has_video, mut device) in candidates {
        if counts[&device.id] > 1 || devices.contains_key(&device.id) {
            device.id = camera.path_id(sysfs);
        }
        if has_video {
            locations.insert(device.id.clone(), camera.path.clone());
        }
        devices.insert(device.id.clone(), device);
    }
    (devices.into_values().collect(), locations)
}

fn hid_location(serial: &str, phys: &str, entry: &Path) -> String {
    if !serial.is_empty() && serial.chars().any(|c| c != '0') {
        serial.to_owned()
    } else if !phys.is_empty() {
        phys.split("/input").next().unwrap_or(phys).to_owned()
    } else {
        std::fs::canonicalize(entry.join("device"))
            .ok()
            .and_then(|p| p.parent().map(|p| p.to_string_lossy().to_string()))
            .unwrap_or_else(|| {
                entry
                    .file_name()
                    .unwrap_or_default()
                    .to_string_lossy()
                    .to_string()
            })
    }
}
#[derive(Clone, Debug, Serialize, Deserialize, Default)]
pub struct ApplyReport {
    pub device_id: String,
    pub applied: Vec<String>,
    pub unavailable: Vec<String>,
    pub errors: Vec<String>,
}
