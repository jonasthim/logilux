//! UI-only models. Hardware truth stays in adapter responses, never catalogue labels.
use crate::{devices::Device, model::Profile, protocol::Snapshot};
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, BTreeSet},
    io::{Read, Write},
    os::unix::fs::{MetadataExt, OpenOptionsExt, PermissionsExt},
    path::Path,
};
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Support {
    VerifiedRead,
    Implemented,
    SavedOnly,
    Recognised,
    Detected,
    NotBuilt,
}
impl Support {
    pub fn label(self) -> &'static str {
        match self {
            Self::VerifiedRead => "Hardware read verified",
            Self::Implemented => "Implemented",
            Self::SavedOnly => "Saved preferences only",
            Self::Recognised => "Recognised",
            Self::Detected => "Model unconfirmed",
            Self::NotBuilt => "Not built",
        }
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Feature {
    Identity,
    Battery,
    Sidetone,
    Sleep,
    BatterySaver,
    MicLed,
    MicMute,
    AudioPrompts,
    OnboardEq,
    SoftwareEq,
    Voice,
    Image,
    Dpi,
    ReportRate,
    Lighting,
    Assignments,
    Firmware,
    Pairing,
    Preview,
}
pub(super) use super::readings::Readings;
pub(super) fn feature_support(
    d: &Device,
    feature: Feature,
    readings: &Readings,
    snapshot: &Snapshot,
) -> Support {
    if feature == Feature::Identity && d.model_id.is_empty() {
        return Support::Detected;
    }
    if readings.verified(&d.id, feature) {
        return Support::VerifiedRead;
    }
    let hidpp = snapshot.hidpp_states.get(&d.id);
    match feature {
        Feature::Voice => Support::Implemented,
        Feature::SoftwareEq if super::playback::playback_owner(&d.kind) => Support::Implemented,
        Feature::Assignments => Support::SavedOnly,
        Feature::Image if d.kind == "CAMERA" => Support::Implemented,
        Feature::Preview if d.kind == "CAMERA" => Support::Implemented,
        Feature::Battery | Feature::Sidetone | Feature::Sleep | Feature::OnboardEq
            if d.has_pro_x2_hid() =>
        {
            Support::Implemented
        }
        Feature::Battery | Feature::Sidetone | Feature::Sleep | Feature::OnboardEq
            if d.supports_centurion_read() =>
        {
            Support::Implemented
        }
        Feature::BatterySaver | Feature::MicLed | Feature::MicMute if d.is_g522() => {
            Support::Implemented
        }
        Feature::Battery if hidpp.is_some_and(|s| s.battery.is_some()) => Support::Implemented,
        Feature::Dpi if hidpp.is_some_and(|s| s.dpi.is_some()) => Support::Implemented,
        Feature::ReportRate if hidpp.is_some_and(|s| s.report_rate.is_some()) => {
            Support::Implemented
        }
        Feature::Lighting if d.is_g522() && d.supports_centurion_read() => Support::Implemented,
        Feature::Lighting
            if hidpp.is_some_and(|s| {
                s.illumination.is_some() || s.lighting.as_ref().is_some_and(|l| !l.zones.is_empty())
            }) =>
        {
            Support::Implemented
        }
        Feature::Dpi | Feature::ReportRate | Feature::Lighting => Support::SavedOnly,
        Feature::Firmware | Feature::Pairing | Feature::Preview => Support::NotBuilt,
        _ => Support::Recognised,
    }
}
pub(super) fn device_support(d: &Device, r: &Readings, s: &Snapshot) -> Support {
    if r.proof.get(&d.id).is_some_and(|f| !f.is_empty()) || s.wheels.contains_key(&d.id) {
        return Support::VerifiedRead;
    }
    if d.supports_centurion_read()
        || d.usb_id == "046d:0893"
        || s.hidpp_states.get(&d.id).is_some_and(|h| {
            h.dpi.is_some()
                || h.report_rate.is_some()
                || h.illumination.is_some()
                || h.lighting.as_ref().is_some_and(|l| !l.zones.is_empty())
        })
    {
        Support::Implemented
    } else if d.model_id.is_empty() {
        Support::Detected
    } else {
        Support::Recognised
    }
}
#[derive(Clone, Debug, Deserialize)]
pub(super) struct CatalogueModel {
    pub model_id: String,
    pub name: String,
    #[serde(default)]
    pub aliases: Vec<String>,
    pub kind: String,
    pub usb_ids: Vec<String>,
    pub capabilities: Vec<String>,
    #[serde(default)]
    pub receiver_family: Option<String>,
    #[serde(default)]
    pub receiver_pairing: Option<crate::devices::pairing::PairingTargetMetadata>,
}
pub(super) fn catalogue() -> Vec<CatalogueModel> {
    #[derive(Deserialize)]
    struct Root {
        models: Vec<CatalogueModel>,
    }
    serde_json::from_str::<Root>(include_str!("../../data/device-catalog.json"))
        .expect("built-in catalogue")
        .models
}
pub(super) fn catalogue_kind_label(kind: &str) -> &str {
    match kind {
        "ADAPTER" => "Adapter",
        "CAMERA" => "Camera",
        "CHARGE_PAD" => "Charging pad",
        "EARBUDS" => "Earbuds",
        "HEADSET" => "Headset",
        "HID_DEVICE" => "HID device",
        "H_SHIFTER" => "H-pattern shifter",
        "ILLUMINATION_LIGHT" => "Light",
        "KEYBOARD" => "Keyboard",
        "MICROPHONE" => "Microphone",
        "MOUSE" => "Mouse",
        "PEDALS" => "Pedals",
        "RECEIVER" => "Receiver",
        "RS_SHIFTER_HANDBRAKE" => "RS shifter / handbrake",
        "SPEAKER" => "Speaker",
        "STEERING_WHEEL" => "Racing wheel",
        _ => kind,
    }
}
pub(super) fn filter_catalogue<'a>(
    models: &'a [CatalogueModel],
    query: &str,
    kind: Option<&str>,
) -> Vec<&'a CatalogueModel> {
    let words: Vec<_> = query.split_whitespace().map(str::to_lowercase).collect();
    models
        .iter()
        .filter(|m| kind.is_none_or(|k| k == m.kind))
        .filter(|m| {
            if words.is_empty() {
                return true;
            }
            let hay = format!(
                "{} {} {} {} {} {} {} {} {}",
                m.name,
                m.model_id,
                m.kind,
                catalogue_kind_label(&m.kind),
                m.aliases.join(" "),
                m.usb_ids.join(" "),
                m.receiver_family.as_deref().unwrap_or(""),
                m.receiver_pairing
                    .as_ref()
                    .map_or("", |pairing| pairing.family.as_str()),
                m.receiver_pairing
                    .as_ref()
                    .and_then(|pairing| pairing.receiver_usb_id.as_deref())
                    .unwrap_or("")
            )
            .to_lowercase();
            words.iter().all(|w| hay.contains(w))
        })
        .collect()
}
pub(super) fn model_support(m: &CatalogueModel, s: &Snapshot, r: &Readings) -> Support {
    if let Some(d) = s.devices.iter().find(|d| d.model_id == m.model_id) {
        return device_support(d, r, s);
    }
    if m.usb_ids
        .iter()
        .any(|id| matches!(id.as_str(), "046d:0af7" | "046d:0893"))
    {
        Support::Implemented
    } else {
        Support::Recognised
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Section {
    Overview,
    Headphones,
    SoftwareEq,
    Microphone,
    Sensitivity,
    Assignments,
    Lighting,
    Image,
    Identity,
    ReportRate,
}
impl Section {
    pub fn label(self, kind: &str) -> &'static str {
        match self {
            Self::Overview => "Overview",
            Self::Headphones if kind == "SPEAKER" => "Speakers",
            Self::Headphones => "Headphones",
            Self::SoftwareEq => "Software equalizer",
            Self::Microphone => "Microphone",
            Self::Sensitivity => "Sensitivity",
            Self::Assignments => "Assignments",
            Self::Lighting => "Lighting",
            Self::Image => "Image",
            Self::Identity => "Device",
            Self::ReportRate => "Report rate",
        }
    }
}
pub(super) fn sections(d: &Device, s: &Snapshot) -> Vec<Section> {
    let mut tabs = match d.kind.as_str() {
        "HEADSET" | "EARBUDS" => vec![
            Section::Overview,
            Section::Headphones,
            Section::Microphone,
            Section::Identity,
        ],
        "SPEAKER" => vec![Section::Overview, Section::Headphones, Section::Identity],
        "MICROPHONE" => vec![Section::Overview, Section::Microphone, Section::Identity],
        "MOUSE" => vec![
            Section::Overview,
            Section::Sensitivity,
            Section::Assignments,
            Section::Lighting,
            Section::Identity,
        ],
        "KEYBOARD" => vec![
            Section::Overview,
            Section::Assignments,
            Section::Lighting,
            Section::Identity,
        ],
        "CAMERA" => vec![Section::Overview, Section::Image, Section::Identity],
        "ILLUMINATION_LIGHT" => vec![Section::Overview, Section::Lighting, Section::Identity],
        _ => vec![Section::Overview, Section::Identity],
    };
    if d.is_g522() && d.supports_centurion_read() {
        tabs.insert(tabs.len() - 1, Section::Lighting);
    }
    if let Some(h) = s.hidpp_states.get(&d.id) {
        if h.report_rate.is_some() && d.kind != "MOUSE" {
            tabs.insert(1, Section::ReportRate);
        }
        if h.lighting.as_ref().is_some_and(|l| !l.zones.is_empty())
            && !tabs.contains(&Section::Lighting)
        {
            tabs.insert(tabs.len() - 1, Section::Lighting);
        }
    }
    tabs
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Destination {
    Gear,
    Profiles,
    Macros,
    Presets,
    Catalogue,
    Settings,
    Device {
        device_id: String,
        section: Section,
    },
    Macro {
        id: uuid::Uuid,
    },
    VoicePreset {
        device_id: String,
        preset_id: String,
    },
}
#[derive(Clone, Debug)]
pub(super) struct Command {
    pub label: String,
    pub path: String,
    pub destination: Destination,
}
pub(super) fn search_commands(s: &Snapshot, query: &str) -> Vec<Command> {
    let mut list = Vec::new();
    for (label, destination) in [
        ("Your gear", Destination::Gear),
        ("Profiles", Destination::Profiles),
        ("Macros", Destination::Macros),
        ("Voice presets and equalizers", Destination::Presets),
        ("Catalogue", Destination::Catalogue),
        ("Settings and diagnostics", Destination::Settings),
    ] {
        list.push(Command {
            label: label.into(),
            path: "Logilux".into(),
            destination,
        });
    }
    for d in &s.devices {
        for section in sections(d, s) {
            list.push(Command {
                label: section.label(&d.kind).into(),
                path: d.name.clone(),
                destination: Destination::Device {
                    device_id: d.id.clone(),
                    section,
                },
            });
        }
        if super::playback::playback_owner(&d.kind) {
            list.push(Command {
                label: "Playback equalizer".into(),
                path: format!(
                    "{} / {} / Software equalizer",
                    d.name,
                    Section::Headphones.label(&d.kind)
                ),
                destination: Destination::Device {
                    device_id: d.id.clone(),
                    section: Section::SoftwareEq,
                },
            });
        }
        if crate::audio_device::capture_kind(&d.kind) {
            for preset in crate::dsp::bluevoice::presets() {
                list.push(Command {
                    label: preset.name.clone(),
                    path: format!("{} / Microphone / Voice presets", d.name),
                    destination: Destination::VoicePreset {
                        device_id: d.id.clone(),
                        preset_id: preset.id.clone(),
                    },
                });
            }
        }
    }
    for m in &s.macros {
        list.push(Command {
            label: m.name.clone(),
            path: "Macros".into(),
            destination: Destination::Macro { id: m.id },
        });
    }
    let words: Vec<_> = query.split_whitespace().map(str::to_lowercase).collect();
    list.into_iter()
        .filter(|c| {
            let text = format!("{} {}", c.label, c.path).to_lowercase();
            words.iter().all(|w| text.contains(w))
        })
        .collect()
}
pub(super) fn draft_changes(saved: Option<&Profile>, draft: &Profile) -> usize {
    fn count(a: &serde_json::Value, b: &serde_json::Value) -> usize {
        if a == b {
            return 0;
        }
        match (a, b) {
            (serde_json::Value::Object(a), serde_json::Value::Object(b)) => a
                .keys()
                .chain(b.keys())
                .collect::<BTreeSet<_>>()
                .into_iter()
                .map(|k| match (a.get(k), b.get(k)) {
                    (Some(a), Some(b)) => count(a, b),
                    _ => 1,
                })
                .sum(),
            (serde_json::Value::Array(a), serde_json::Value::Array(b)) => (0..a.len().max(b.len()))
                .map(|i| match (a.get(i), b.get(i)) {
                    (Some(a), Some(b)) => count(a, b),
                    _ => 1,
                })
                .sum(),
            _ => 1,
        }
    }
    let Some(saved) = saved else { return 1 };
    let mut a = serde_json::to_value(saved).expect("profile serializes");
    let mut b = serde_json::to_value(draft).expect("profile serializes");
    for value in [&mut a, &mut b] {
        for k in ["revision", "schema_version", "id"] {
            value.as_object_mut().unwrap().remove(k);
        }
    }
    count(&a, &b)
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(super) enum HomeView {
    #[default]
    Tile,
    List,
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(super) struct PreviewAppearance {
    pub mirror: bool,
    pub grid: bool,
    #[serde(flatten)]
    pub selection: crate::camera::native::PreviewSelection,
}
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub(super) struct Preferences {
    pub home_view: HomeView,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub camera_preview: BTreeMap<String, PreviewAppearance>,
}
const MAX_UI_PREFERENCE_BYTES: usize = 64 * 1024;

impl Preferences {
    fn private_dir(state: &Path) -> std::io::Result<()> {
        let m = std::fs::symlink_metadata(state)?;
        if !m.is_dir()
            || m.file_type().is_symlink()
            || m.uid() != unsafe { libc::geteuid() }
            || m.permissions().mode() & 0o077 != 0
        {
            return Err(std::io::Error::other(
                "Interface state directory must be private and owned by this user",
            ));
        }
        Ok(())
    }
    pub fn load(state: &Path) -> std::io::Result<Self> {
        Self::private_dir(state)?;
        let mut bytes = Vec::new();
        std::fs::OpenOptions::new()
            .read(true)
            .custom_flags(libc::O_NOFOLLOW | libc::O_CLOEXEC)
            .open(state.join("ui-preferences.json"))?
            .take((MAX_UI_PREFERENCE_BYTES + 1) as u64)
            .read_to_end(&mut bytes)?;
        if bytes.len() > MAX_UI_PREFERENCE_BYTES {
            return Err(std::io::Error::other(
                "Interface preferences exceed size limit",
            ));
        }
        serde_json::from_slice(&bytes).map_err(std::io::Error::other)
    }
    pub fn save(&self, state: &Path) -> std::io::Result<()> {
        Self::private_dir(state)?;
        let path = state.join("ui-preferences.json");
        if let Ok(m) = std::fs::symlink_metadata(&path)
            && (!m.is_file() || m.file_type().is_symlink())
        {
            return Err(std::io::Error::other(
                "Interface preference path must be a regular file",
            ));
        }
        let bytes = serde_json::to_vec(self).map_err(std::io::Error::other)?;
        if bytes.len() > MAX_UI_PREFERENCE_BYTES {
            return Err(std::io::Error::other(
                "Interface preferences exceed size limit",
            ));
        }
        let tmp = state.join(format!(".ui-preferences-{}.tmp", uuid::Uuid::new_v4()));
        let mut file = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .custom_flags(libc::O_CLOEXEC)
            .open(&tmp)?;
        let result = (|| {
            file.write_all(&bytes)?;
            file.sync_all()?;
            std::fs::rename(&tmp, path)
        })();
        if result.is_err() {
            let _ = std::fs::remove_file(tmp);
        }
        result
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::protocol::Response;
    use crate::{
        devices::hidpp_controls::{Battery, HidppState},
        devices::registry::ProbedDevice,
        model::DeviceSettings,
    };
    use std::time::{Duration, UNIX_EPOCH};
    fn mouse() -> Device {
        serde_json::from_value(serde_json::json!({
"id":"mouse","model_id":"unknown","name":"Mouse","kind":"MOUSE","usb_id":"046d:ffff","hid_path":null,"capabilities":["DPI","RGB"],"status":"Detected","battery":null}
)).unwrap()
    }
    #[test]
    fn capability_names_never_claim_hardware_support() {
        let d = mouse();
        let r = Readings::default();
        let s = Snapshot::default();
        assert_eq!(
            feature_support(&d, Feature::Dpi, &r, &s),
            Support::SavedOnly
        );
        assert_eq!(device_support(&d, &r, &s), Support::Recognised);
    }
    #[test]
    fn snapshots_do_not_refresh_read_times_or_frozen_values() {
        let d = mouse();
        let mut r = Readings::default();
        let state = HidppState {
            battery: Some(Battery {
                percent: Some(74),
                charging: false,
                level: None,
            }),
            ..Default::default()
        };
        r.observe(
            &Response::HidppStates(vec![ProbedDevice {
                device: d.clone(),
                state,
            }]),
            UNIX_EPOCH + Duration::from_secs(100),
        );
        let mut snapshot = Snapshot::default();
        snapshot.devices.push(d.clone());
        r.observe(
            &Response::Snapshot(Box::new(snapshot.clone())),
            UNIX_EPOCH + Duration::from_secs(200),
        );
        assert_eq!(
            r.last_read(&d.id),
            Some(UNIX_EPOCH + Duration::from_secs(100))
        );
        assert_eq!(r.hidpp[&d.id].battery.as_ref().unwrap().percent, Some(74));
        assert_eq!(
            feature_support(&d, Feature::Battery, &r, &snapshot),
            Support::VerifiedRead
        );
    }
    #[test]
    fn unreadable_and_empty_camera_reads_replace_old_values_and_proof() {
        let mut r = Readings::default();
        let controls = vec![crate::camera::CameraControl {
            id: 0x00980900,
            name: "Brightness".into(),
            kind: 1,
            minimum: 0,
            maximum: 255,
            step: 1,
            default: 128,
            current: Some(100),
            flags: 0,
            menu: Default::default(),
        }];
        let mut unreadable = controls[0].clone();
        unreadable.current = None;
        r.observe(
            &Response::CameraControls {
                connection: "fixture-connection-1".into(),
                device_id: "camera".into(),
                controls,
            },
            UNIX_EPOCH + Duration::from_secs(100),
        );
        assert!(r.verified("camera", Feature::Image));
        r.observe(
            &Response::CameraControls {
                connection: "fixture-connection-1".into(),
                device_id: "camera".into(),
                controls: vec![unreadable],
            },
            UNIX_EPOCH + Duration::from_secs(150),
        );
        assert_eq!(r.cameras["camera"][0].current, None);
        assert!(!r.verified("camera", Feature::Image));
        r.observe(
            &Response::CameraControls {
                connection: "fixture-connection-1".into(),
                device_id: "camera".into(),
                controls: vec![],
            },
            UNIX_EPOCH + Duration::from_secs(200),
        );
        assert!(
            r.cameras["camera"].is_empty(),
            "An empty successful read must replace old controls"
        );
        assert!(!r.verified("camera", Feature::Image));
        assert_eq!(
            r.last_read("camera"),
            Some(UNIX_EPOCH + Duration::from_secs(200))
        );
    }
    #[test]
    fn draft_count_tracks_user_fields_but_ignores_revisions() {
        let mut p = Profile::new("Desktop").unwrap();
        p.devices.insert("mouse".into(), DeviceSettings::default());
        let mut d = p.clone();
        d.name = "Game".into();
        d.devices.get_mut("mouse").unwrap().report_rate = 500;
        assert_eq!(draft_changes(Some(&p), &d), 2);
        d = p.clone();
        d.revision += 1;
        assert_eq!(draft_changes(Some(&p), &d), 0);
    }
    #[test]
    fn catalogue_has_model_specific_pairing_activation_without_inferred_families() {
        use crate::devices::pairing::PairingActivation;
        let models = catalogue();
        let pairing = |model_id: &str| {
            models
                .iter()
                .find(|m| m.model_id == model_id)
                .unwrap()
                .receiver_pairing
                .as_ref()
        };
        assert_eq!(
            models
                .iter()
                .filter(|m| m.receiver_pairing.is_some())
                .count(),
            37
        );
        assert_eq!(
            pairing("pro_x_2_wireless_mouse").unwrap().activation,
            PairingActivation::PowerCycle
        );
        assert_eq!(
            pairing("g715").unwrap().activation,
            PairingActivation::HoldConnectivity
        );
        assert_eq!(
            pairing("pro_x_tkl").unwrap().activation,
            PairingActivation::HoldLightspeed
        );
        assert_eq!(
            pairing("pro_x_3_superstrike_wireless_mouse")
                .unwrap()
                .family,
            "LSX"
        );
        assert_eq!(pairing("g305").unwrap().family, "LS1");
        assert_eq!(
            pairing("g305").unwrap().receiver_usb_id.as_deref(),
            Some("046d:c53f")
        );
        assert_eq!(
            pairing("g613").unwrap().receiver_usb_id.as_deref(),
            Some("046d:c53d")
        );
        assert!(pairing("g703").unwrap().chargepad_compatible);
        assert!(!pairing("g305_x").unwrap().chargepad_compatible);
        assert_eq!(
            filter_catalogue(&models, "046d:c53f", Some("MOUSE"))[0].model_id,
            "g305"
        );
        assert!(pairing("receiver_c541").is_none());
        assert_eq!(filter_catalogue(&models, "LSX", Some("MOUSE")).len(), 1);
        assert_eq!(filter_catalogue(&models, "LS2", Some("KEYBOARD")).len(), 9);
    }

    #[test]
    fn catalogue_search_includes_usb_identity_without_inventing_adapters() {
        let c = catalogue();
        assert_eq!(c.len(), 160);
        assert_eq!(filter_catalogue(&c, "receiver", Some("RECEIVER")).len(), 10);
        let receiver = filter_catalogue(&c, "046d:c54f", Some("RECEIVER"));
        assert_eq!(receiver.len(), 1);
        assert_eq!(receiver[0].receiver_family.as_deref(), Some("LSX"));
        assert_eq!(
            filter_catalogue(&c, "receiver LSX", Some("RECEIVER")).len(),
            1
        );
        let found = filter_catalogue(&c, "046d:0af7", None);
        assert_eq!(found.len(), 1);
        assert!(found[0].name.contains("PRO X 2"));
        let camera = filter_catalogue(&c, "Logitech BRIO 4K Stream Edition", Some("CAMERA"));
        assert_eq!(camera.len(), 1);
        assert_eq!(camera[0].usb_ids, ["046d:086b"]);
        let wheels = filter_catalogue(&c, "racing wheel", Some("STEERING_WHEEL"));
        assert!(wheels.iter().any(|m| m.model_id == "g29"));
        assert_eq!(
            wheels.len(),
            filter_catalogue(&c, "steering_wheel", Some("STEERING_WHEEL")).len()
        );
        let mouse = c.iter().find(|m| m.kind == "MOUSE").unwrap();
        assert_eq!(
            model_support(mouse, &Snapshot::default(), &Readings::default()),
            Support::Recognised
        );
    }
    #[test]
    fn commands_only_navigate_and_voice_search_reaches_the_microphone() {
        let mut s = Snapshot::default();
        let mut d = mouse();
        d.kind = "HEADSET".into();
        d.name = "PRO X 2".into();
        s.devices.push(d);
        let commands = search_commands(&s, "broadcaster");
        assert!(!commands.is_empty());
        assert!(
            commands
                .iter()
                .all(|c| matches!(c.destination, Destination::VoicePreset { .. }))
        );
    }
    #[test]
    fn earbuds_have_software_audio_pages_and_search_destinations() {
        let mut snapshot = Snapshot::default();
        let mut device = mouse();
        device.kind = "EARBUDS".into();
        device.name = "G FITS".into();
        snapshot.devices.push(device.clone());
        assert_eq!(
            sections(&device, &snapshot),
            vec![
                Section::Overview,
                Section::Headphones,
                Section::Microphone,
                Section::Identity
            ]
        );
        assert!(
            search_commands(&snapshot, "g fits playback equalizer")
                .iter()
                .any(|command| matches!(
                    command.destination,
                    Destination::Device {
                        section: Section::SoftwareEq,
                        ..
                    }
                ))
        );
        assert!(
            search_commands(&snapshot, "g fits broadcaster")
                .iter()
                .any(|command| matches!(command.destination, Destination::VoicePreset { .. }))
        );
    }

    #[test]
    fn tile_list_preference_roundtrips_with_private_file_permissions() {
        use std::os::unix::fs::PermissionsExt;
        let t = tempfile::tempdir().unwrap();
        std::fs::set_permissions(t.path(), std::fs::Permissions::from_mode(0o700)).unwrap();
        let prefs = Preferences {
            home_view: HomeView::List,
            ..Default::default()
        };
        prefs.save(t.path()).unwrap();
        assert_eq!(
            Preferences::load(t.path()).unwrap().home_view,
            HomeView::List
        );
        assert_eq!(
            std::fs::metadata(t.path().join("ui-preferences.json"))
                .unwrap()
                .permissions()
                .mode()
                & 0o777,
            0o600
        );
    }
    #[test]
    fn preview_appearance_roundtrips_independently_for_each_camera() {
        let t = tempfile::tempdir().unwrap();
        std::fs::set_permissions(t.path(), std::fs::Permissions::from_mode(0o700)).unwrap();
        let mut prefs = Preferences {
            home_view: HomeView::List,
            ..Default::default()
        };
        let mirror = PreviewAppearance {
            mirror: true,
            grid: false,
            selection: Default::default(),
        };
        let grid = PreviewAppearance {
            mirror: false,
            grid: true,
            selection: crate::camera::native::PreviewSelection {
                resolution: Some(crate::camera::native::PreviewResolution {
                    width: 1920,
                    height: 1080,
                }),
                frame_interval: Some(crate::camera::native::PreviewFrameInterval {
                    numerator: 1001,
                    denominator: 30000,
                }),
            },
        };
        prefs.camera_preview.insert("camera-one".into(), mirror);
        prefs.camera_preview.insert("camera-two".into(), grid);
        // Persist a larger remembered inventory than the old single-setting
        // file was able to accommodate, within the same private file format.
        for camera in 0..50 {
            prefs
                .camera_preview
                .insert(format!("camera-{camera}-{}", "x".repeat(128)), mirror);
        }
        prefs.save(t.path()).unwrap();
        let loaded = Preferences::load(t.path()).unwrap();
        assert_eq!(loaded.home_view, HomeView::List);
        assert_eq!(loaded.camera_preview, prefs.camera_preview);
        assert_eq!(
            loaded
                .camera_preview
                .get("another-camera")
                .copied()
                .unwrap_or_default(),
            PreviewAppearance::default()
        );
        let default_preferences: Preferences =
            serde_json::from_str(r#"{"home_view":"Tile"}"#).unwrap();
        assert!(default_preferences.camera_preview.is_empty());
    }

    #[test]
    fn preferences_refuse_symlink_targets() {
        use std::os::unix::fs::{PermissionsExt, symlink};
        let t = tempfile::tempdir().unwrap();
        std::fs::set_permissions(t.path(), std::fs::Permissions::from_mode(0o700)).unwrap();
        let target = t.path().join("outside");
        std::fs::write(&target, b"keep").unwrap();
        symlink(&target, t.path().join("ui-preferences.json")).unwrap();
        assert!(Preferences::load(t.path()).is_err());
        assert!(Preferences::default().save(t.path()).is_err());
        assert_eq!(std::fs::read(target).unwrap(), b"keep");
    }
}
