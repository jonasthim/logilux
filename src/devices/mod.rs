mod observation;
pub use observation::Connections;
pub(crate) use observation::Hid as HidConnection;
pub mod assignment_controls;
pub mod centurion;
pub mod firmware;
pub mod gaming_keys;
pub mod hidpp;
pub mod hidpp_controls;
pub mod illumination;
pub mod mouse_buttons;
pub mod onboard;
pub mod pairing;
pub mod registry;
pub(crate) mod script_inputs;
pub(crate) mod sound;
pub mod transport;
mod usb;
pub(crate) mod video;
pub mod wheel;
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

impl Device {
    pub(crate) fn has_pro_x2_hid(&self) -> bool {
        self.usb_id == "046d:0af7" && self.hid_path.is_some()
    }

    pub(crate) fn is_g522(&self) -> bool {
        matches!(self.usb_id.as_str(), "046d:0b18" | "046d:0b19")
    }

    pub fn supports_centurion_read(&self) -> bool {
        self.has_pro_x2_hid() || (self.is_g522() && self.hid_path.is_some())
    }

    #[cfg(feature = "desktop")]
    pub(crate) fn headset_sleep_limit(&self) -> u16 {
        if self.is_g522() { 90 } else { 60 }
    }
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
    receiver_family: Option<String>,
    receiver_kind: Option<String>,
    #[serde(default)]
    receiver_restricted_pairing: bool,
    #[serde(default)]
    receiver_is_chargepad: bool,
    #[serde(default)]
    pairing_supports_2khz: bool,
    receiver_pairing: Option<pairing::PairingTargetMetadata>,
}

impl Catalog {
    fn load() -> Self {
        serde_json::from_str(include_str!("../../data/device-catalog.json"))
            .expect("built-in catalogue must parse")
    }

    fn by_usb_id<'a>(&'a self, usb_id: &str) -> impl Iterator<Item = &'a CatalogModel> {
        self.models
            .iter()
            .filter(move |m| m.usb_ids.iter().any(|id| id == usb_id))
    }
}

fn shared_usb_model(pid: u16, product: &str) -> Option<&'static str> {
    // Product strings observed in the direct-drive wheel USB captures.
    let product = product.trim();
    let product = product.strip_prefix("Logitech ").unwrap_or(product);
    match (pid, product) {
        (0xc268 | 0xc272, "PRO Racing Wheel") => Some("pro_racing_wheel"),
        (0xc268 | 0xc272 | 0xc276, "RS50 Base for PlayStation/PC")
        | (0xc276, "RS50 Base for PC") => Some("rs50_base_drive"),
        _ => None,
    }
}

pub fn discover(sysfs: &Path) -> Vec<Device> {
    discover_with_connections(sysfs).0
}
/// Discover devices and retain the same observed connection identity for audio preflight.
pub fn discover_with_connections(sysfs: &Path) -> (Vec<Device>, Connections) {
    let (devices, _, connections) = discover_observed(sysfs);
    (devices, connections)
}
pub(crate) fn discover_with_video_locations(
    sysfs: &Path,
) -> (Vec<Device>, std::collections::BTreeMap<String, PathBuf>) {
    let (devices, locations, _) = discover_observed(sysfs);
    (devices, locations)
}
fn discover_observed(
    sysfs: &Path,
) -> (
    Vec<Device>,
    std::collections::BTreeMap<String, PathBuf>,
    Connections,
) {
    use std::{collections::BTreeMap, fs};
    let catalog = Catalog::load();
    let mut connections = Connections::default();
    let entries = fs::read_dir(sysfs.join("class/hidraw"));
    let mut devices: BTreeMap<String, Device> = BTreeMap::new();
    let mut scores: BTreeMap<String, u8> = BTreeMap::new();
    let mut hid_usb: BTreeMap<PathBuf, Vec<(Device, u8)>> = BTreeMap::new();
    for entry in entries.into_iter().flatten().flatten() {
        let Some(observed) = observation::Hid::read(sysfs, &entry.path().join("device")) else {
            continue;
        };
        let values: BTreeMap<&str, &str> = observed
            .text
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
        let (model, shared) = {
            let mut candidates = catalog.by_usb_id(&usb_id).peekable();
            let first = candidates.next();
            let shared = candidates.peek().is_some();
            let model = if shared {
                observed
                    .usb_product(vid, pid)
                    .and_then(|product| shared_usb_model(pid, &product))
                    .and_then(|model_id| {
                        first
                            .into_iter()
                            .chain(candidates)
                            .find(|m| m.model_id == model_id)
                    })
            } else {
                first
            };
            let model = model.filter(|model| {
                model.kind != "RECEIVER"
                    || (matches!(fields[0], "0003" | "00000003") && observed.matches_usb(vid, pid))
            });
            (model, shared)
        };
        if vid != 0x046d && model.is_none() && !shared {
            continue;
        }
        let serial = values.get("HID_UNIQ").copied().unwrap_or("");
        let phys = values.get("HID_PHYS").copied().unwrap_or("");
        let location = observed
            .usb_path()
            .map(|usb| {
                let root = fs::canonicalize(sysfs).unwrap_or_else(|_| sysfs.to_path_buf());
                let serial: String = serial.bytes().map(|byte| format!("{byte:02x}")).collect();
                format!(
                    "usb-path:{serial}:{}",
                    usb.strip_prefix(root).unwrap_or(usb).to_string_lossy()
                )
            })
            .unwrap_or_else(|| hid_location(serial, phys, &entry.path()));
        let id = format!("{usb_id}:{location}");
        let path = Path::new("/dev").join(entry.file_name());
        connections.insert(path.clone(), id.clone(), observed.clone());
        let descriptor =
            fs::read(entry.path().join("device/report_descriptor")).unwrap_or_default();
        let centurion = (usb_id == "046d:0af7" && descriptor.windows(2).any(|p| p == [0x85, 0x51]))
            || (matches!(usb_id.as_str(), "046d:0b18" | "046d:0b19")
                && centurion::g522_interface(&observed, &descriptor));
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
            status: if shared && model.is_none() {
                "Shared USB ID; exact model unconfirmed".into()
            } else if !readable {
                "Device node unavailable in this environment".into()
            } else if centurion && pid == 0x0b19 {
                "Wired headset detected. Read headset settings to check the connection.".into()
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
        if let Some(usb) = observed.usb_path().map(Path::to_path_buf) {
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
    let mut cameras: BTreeMap<PathBuf, (usb::UsbIdentity, bool)> = video::enumerate(sysfs)
        .into_iter()
        .map(|camera| (camera.path.clone(), (camera, true)))
        .collect();
    // Include HID-only catalogue cameras in identity allocation, so their IDs
    // cannot be overwritten by a video-only camera's USB serial.
    for (path, entries) in &hid_usb {
        if entries.iter().any(|(device, _)| device.kind == "CAMERA")
            && let Some(camera) = usb::UsbIdentity::read(path.clone())
        {
            cameras.entry(path.clone()).or_insert((camera, false));
        }
    }
    let mut candidates = Vec::new();
    for (camera, has_video) in cameras.values() {
        let mut matches = catalog.by_usb_id(&camera.usb_id);
        let model = matches.next().filter(|_| matches.next().is_none());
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
        let id = camera.path_id(sysfs);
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
    let mut locations = BTreeMap::new();
    for (camera, has_video, device) in candidates {
        if has_video {
            connections.record_video_usb(&device.id, &camera.path);
            locations.insert(device.id.clone(), camera.path.clone());
        }
        devices.insert(device.id.clone(), device);
    }
    for (number, card) in sound::cards(sysfs) {
        let Some(usb) = usb::UsbIdentity::read(card.usb_path().to_path_buf()) else {
            continue;
        };
        if hid_usb.get(&usb.path).is_some_and(|entries| {
            entries
                .iter()
                .any(|(device, _)| device.usb_id == usb.usb_id)
        }) {
            continue;
        }
        let mut matches = catalog.by_usb_id(&usb.usb_id);
        let Some(model) = matches.next().filter(|_| matches.next().is_none()) else {
            continue;
        };
        let capture = card.supports(sound::Direction::Capture);
        let playback = card.supports(sound::Direction::Playback);
        let supported = (capture && crate::audio_device::capture_kind(&model.kind))
            || (playback && crate::audio_device::playback_kind(&model.kind));
        if !supported {
            continue;
        }
        let id = usb.path_id(sysfs);
        connections.record_sound_card(&id, number, card);
        devices.entry(id.clone()).or_insert_with(|| Device {
            id,
            model_id: model.model_id.clone(),
            name: model.name.clone(),
            kind: model.kind.clone(),
            usb_id: usb.usb_id.clone(),
            hid_path: None,
            capabilities: model.capabilities.clone(),
            status: "USB audio device detected through ALSA".into(),
            battery: None,
            hidpp: None,
        });
    }
    (devices.into_values().collect(), locations, connections)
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
