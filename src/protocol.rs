use crate::{
    audio::AudioSink,
    devices::{ApplyReport, Device},
    model::{MacroDefinition, Profile},
};
use serde::{Deserialize, Serialize};
use uuid::Uuid;
pub const VERSION: u32 = 1;
pub const MAX_MESSAGE: usize = 16 * 1024 * 1024;
#[derive(Clone, Debug, Serialize, Deserialize, Default)]
pub struct Snapshot {
    pub profiles: Vec<Profile>,
    pub selected: Option<Uuid>,
    pub macros: Vec<MacroDefinition>,
    pub devices: Vec<Device>,
    pub audio: Vec<AudioSink>,
    pub diagnostics: Vec<String>,
    #[serde(default)]
    pub macro_status: Option<String>,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(tag = "op", content = "data")]
pub enum Request {
    Shutdown,
    Snapshot,
    SaveProfile {
        profile: Profile,
        expected_revision: u64,
    },
    DeleteProfile {
        id: Uuid,
    },
    SelectProfile {
        id: Uuid,
    },
    ImportProfile {
        json: String,
    },
    ExportProfile {
        id: Uuid,
    },
    SaveMacro {
        definition: MacroDefinition,
    },
    DeleteMacro {
        id: Uuid,
    },
    ApplyDevice {
        device_id: String,
        profile_id: Uuid,
    },
    SetAudioVolume {
        sink: String,
        percent: u8,
    },
    ProbeDevice {
        device_id: String,
    },
    RunMacro {
        id: Uuid,
    },
    CameraControls {
        device_id: String,
    },
    CancelMacro,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub enum Response {
    Snapshot(Snapshot),
    ProfileExport(String),
    Applied(ApplyReport),
    CameraControls {
        device_id: String,
        controls: Vec<crate::camera::CameraControl>,
    },
    Message(String),
    HeadsetState {
        device_id: String,
        state: crate::devices::centurion::HeadsetState,
    },
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct WireRequest {
    pub version: u32,
    pub id: u64,
    pub request: Request,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct RemoteError {
    pub kind: String,
    pub message: String,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct WireResponse {
    pub version: u32,
    pub id: u64,
    pub result: std::result::Result<Response, RemoteError>,
}
