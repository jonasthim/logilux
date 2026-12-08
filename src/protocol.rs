use crate::{
    audio::AudioSink,
    devices::{ApplyReport, Device},
    model::{MacroDefinition, Profile},
};
use serde::{Deserialize, Serialize};
use uuid::Uuid;
pub const VERSION: u32 = 7;
pub const MAX_MESSAGE: usize = 16 * 1024 * 1024;
#[derive(Clone, Debug, Serialize, Deserialize, Default)]
pub struct Snapshot {
    pub profiles: Vec<Profile>,
    pub selected: Option<Uuid>,
    #[serde(default)]
    pub persistent_profile: Option<Uuid>,
    pub macros: Vec<MacroDefinition>,
    pub devices: Vec<Device>,
    #[serde(default)]
    pub hidpp_states:
        std::collections::BTreeMap<String, crate::devices::hidpp_controls::HidppState>,
    pub audio: Vec<AudioSink>,
    #[serde(default)]
    pub audio_sources: Vec<crate::audio::AudioSource>,
    #[serde(default)]
    pub voice: crate::voice::VoiceStatus,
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
    DuplicateProfile {
        id: Uuid,
        name: String,
    },
    DeleteProfile {
        id: Uuid,
    },
    SetPersistentProfile {
        id: Option<Uuid>,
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
    SetHostControl {
        device_id: String,
        enabled: bool,
    },
    RunMacro {
        id: Uuid,
    },
    CameraControls {
        device_id: String,
    },
    CancelMacro,
    StartMicrophone {
        source: String,
        profile_id: Uuid,
        device_id: String,
    },
    RestartMicrophone {
        source: String,
        profile_id: Uuid,
        device_id: String,
    },
    StopMicrophone,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub enum Response {
    Snapshot(Box<Snapshot>),
    ProfileExport(String),
    ProfileCreated(Profile),
    Applied(ApplyReport),
    HidppStates(Vec<crate::devices::registry::ProbedDevice>),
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
