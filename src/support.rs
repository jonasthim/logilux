//! Shareable metadata by allowlist. Never serialize the raw Snapshot into reports.
use crate::protocol::Snapshot;
use serde::{Deserialize, Serialize};

#[derive(Deserialize)]
struct Catalogue {
    models: Vec<Model>,
}
#[derive(Deserialize)]
struct Model {
    model_id: String,
    name: String,
    kind: String,
}
#[derive(Serialize)]
struct Application {
    name: &'static str,
    version: &'static str,
    platform: &'static str,
    architecture: &'static str,
    profile_schema: u32,
    ipc_version: u32,
}
#[derive(Serialize)]
struct Service {
    connected: bool,
    snapshot: &'static str,
}
#[derive(Serialize)]
struct Inventory {
    devices: usize,
    included_devices: usize,
    devices_truncated: bool,
    profiles: usize,
    macros: usize,
    audio_outputs: usize,
    audio_inputs: usize,
    diagnostic_messages: usize,
}
#[derive(Serialize)]
struct Probed {
    identity: bool,
    battery: bool,
    dpi: bool,
    report_rate: bool,
    lighting: bool,
    onboard_mode: bool,
}
#[derive(Serialize)]
struct Device {
    model_id: Option<String>,
    model: String,
    kind: String,
    usb_id: Option<String>,
    probed: Probed,
}
#[derive(Serialize)]
struct Microphone {
    running: bool,
    error_present: bool,
}
#[derive(Serialize)]
struct Report {
    report_version: u32,
    application: Application,
    service: Service,
    inventory: Inventory,
    devices: Vec<Device>,
    microphone: Microphone,
    note: &'static str,
}

fn usb_id(raw: &str) -> Option<String> {
    let (vendor, product) = raw.split_once(':')?;
    (vendor.len() == 4
        && product.len() == 4
        && vendor
            .bytes()
            .chain(product.bytes())
            .all(|b| b.is_ascii_hexdigit()))
    .then(|| raw.to_ascii_lowercase())
}
fn kind(raw: &str) -> &str {
    match raw {
        "MOUSE" | "KEYBOARD" | "HEADSET" | "EARBUDS" | "MICROPHONE" | "SPEAKER" | "CAMERA"
        | "WHEEL" | "MOUSEPAD" | "ILLUMINATION_LIGHT" => raw,
        _ => "UNKNOWN",
    }
}
pub fn render_report(snapshot: &Snapshot, connected: bool) -> String {
    let catalogue: Catalogue = serde_json::from_str(include_str!("../data/device-catalog.json"))
        .expect("built-in catalogue");
    let devices: Vec<_> = snapshot
        .devices
        .iter()
        .take(64)
        .map(|d| {
            let model = catalogue.models.iter().find(|m| m.model_id == d.model_id);
            let state = snapshot.hidpp_states.get(&d.id);
            Device {
                model_id: model.map(|m| m.model_id.clone()),
                model: model
                    .map(|m| m.name.clone())
                    .unwrap_or_else(|| "Unlisted device".into()),
                kind: kind(model.map(|m| m.kind.as_str()).unwrap_or(&d.kind)).into(),
                usb_id: usb_id(&d.usb_id),
                probed: Probed {
                    identity: state.is_some_and(|s| s.identity.is_some()),
                    battery: state.is_some_and(|s| s.battery.is_some()),
                    dpi: state.is_some_and(|s| s.dpi.is_some()),
                    report_rate: state.is_some_and(|s| s.report_rate.is_some()),
                    lighting: state
                        .is_some_and(|s| s.lighting.is_some() || s.illumination.is_some()),
                    onboard_mode: state.is_some_and(|s| s.onboard_mode.is_some()),
                },
            }
        })
        .collect();
    let report = Report {
        report_version: 1,
        application: Application {
            name: "Logilux",
            version: env!("CARGO_PKG_VERSION"),
            platform: std::env::consts::OS,
            architecture: std::env::consts::ARCH,
            profile_schema: crate::model::PROFILE_SCHEMA,
            ipc_version: crate::protocol::VERSION,
        },
        service: Service {
            connected,
            snapshot: if connected {
                "latest_received"
            } else {
                "last_received_may_be_stale"
            },
        },
        inventory: Inventory {
            devices: snapshot.devices.len(),
            included_devices: devices.len(),
            devices_truncated: devices.len() < snapshot.devices.len(),
            profiles: snapshot.profiles.len(),
            macros: snapshot.macros.len(),
            audio_outputs: snapshot.audio.len(),
            audio_inputs: snapshot.audio_sources.len(),
            diagnostic_messages: snapshot.diagnostics.len(),
        },
        devices,
        microphone: Microphone {
            running: matches!(
                snapshot.voice.phase.as_str(),
                "Processing" | "Waiting for audio"
            ),
            error_present: snapshot.voice.error.is_some(),
        },
        note: "Catalogue matches and probed fields do not establish hardware acceptance or full vendor equivalence.",
    };
    serde_json::to_string_pretty(&report).expect("bounded structured metadata serialization")
}
