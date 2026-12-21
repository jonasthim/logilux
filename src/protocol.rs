use crate::{
    audio::AudioSink,
    devices::{ApplyReport, Device},
    error::{Error, Result},
    model::{MacroDefinition, Profile},
};
use serde::{Deserialize, Serialize};
use std::time::{Duration, Instant};
use uuid::Uuid;
pub const VERSION: u32 = 69;
pub const BUILD_VERSION: &str = env!("CARGO_PKG_VERSION");
pub const MAX_MESSAGE: usize = 16 * 1024 * 1024;
pub const HOST_CONTROL_FORWARD_BUDGET: Duration = Duration::from_secs(6);
// Linux USB HID can block for USB_CTRL_SET_TIMEOUT after a send starts.
const HOST_CONTROL_SEND_ALLOWANCE: Duration = Duration::from_secs(5);
const HOST_CONTROL_RECOVERY_BUDGET: Duration = Duration::from_secs(6);
pub(crate) const HOST_CONTROL_RECOVERY_CUTOFF: Duration = HOST_CONTROL_FORWARD_BUDGET
    .saturating_add(HOST_CONTROL_SEND_ALLOWANCE)
    .saturating_add(HOST_CONTROL_RECOVERY_BUDGET);
pub(crate) const HOST_CONTROL_BUDGET: Duration =
    HOST_CONTROL_RECOVERY_CUTOFF.saturating_add(HOST_CONTROL_SEND_ALLOWANCE);
pub(crate) const HOST_CONTROL_WINDOW: Duration =
    HOST_CONTROL_BUDGET.saturating_add(Duration::from_secs(1));
pub(crate) const APPLY_DEVICE_WINDOW: Duration = Duration::from_secs(8);

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ApplicationDetection {
    #[default]
    Unconfigured,
    Waiting,
    Unavailable,
    Ready,
}
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MacroTextAccess {
    #[default]
    Unavailable,
    NeedsPermission,
    AwaitingPermission,
    Ready,
    Failed(String),
}

#[derive(Clone, Debug, Serialize, Deserialize, Default)]
pub struct Snapshot {
    pub profiles: Vec<Profile>,
    pub selected: Option<Uuid>,
    #[serde(default)]
    pub persistent_profile: Option<Uuid>,
    #[serde(default)]
    pub foreground_profile: Option<Uuid>,
    #[serde(default)]
    pub application_detection: ApplicationDetection,
    pub macros: Vec<MacroDefinition>,
    pub devices: Vec<Device>,
    #[serde(default)]
    pub hidpp_states:
        std::collections::BTreeMap<String, crate::devices::hidpp_controls::HidppState>,
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub wheels: std::collections::BTreeMap<String, crate::devices::wheel::Settings>,
    pub audio: Vec<AudioSink>,
    #[serde(default)]
    pub audio_sources: Vec<crate::audio::AudioSource>,
    #[serde(default)]
    pub voice: crate::voice::VoiceStatus,
    #[serde(default)]
    pub playback: crate::playback::PlaybackStatus,
    pub diagnostics: Vec<String>,
    #[serde(default)]
    pub macro_status: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub script_status: Option<crate::profile_script::ScriptStatus>,
    #[serde(default)]
    pub macro_text_access: MacroTextAccess,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub button_macros: Vec<ArmedButtonMacro>,
    #[serde(default)]
    pub button_restore_pending: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pairing: Option<PairingProgress>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub firmware_install: Option<FirmwareInstallProgress>,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct FirmwareApproval {
    pub token: Uuid,
    pub versions: Vec<String>,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FirmwareInstallPhase {
    Running,
    WaitingForDaemon,
    Verified,
    CheckAgain,
    Failed(String),
}

#[cfg(feature = "desktop")]
impl FirmwareInstallPhase {
    pub(crate) fn active(&self) -> bool {
        matches!(self, Self::Running | Self::WaitingForDaemon)
    }
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct FirmwareInstallProgress {
    pub device_id: String,
    pub requested_version: String,
    pub phase: FirmwareInstallPhase,
}
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PairingPhase {
    Preparing,
    Open,
    Cancelling,
    Verifying,
    Removing,
    Removed {
        slot: u8,
        remaining: Vec<crate::devices::pairing::PairingSlot>,
    },
    RemovalAcknowledged {
        slot: u8,
        observed: Option<Vec<crate::devices::pairing::PairingSlot>>,
        status: String,
    },
    Paired(crate::devices::pairing::PairingSlot),
    ModernPairingObserved(crate::devices::pairing::PairingSlot),
    Cancelled,
    Failed(String),
}

impl PairingPhase {
    pub fn active(&self) -> bool {
        self.cancellable() || matches!(self, Self::Cancelling | Self::Verifying | Self::Removing)
    }

    pub fn cancellable(&self) -> bool {
        matches!(self, Self::Preparing | Self::Open)
    }
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct PairingProgress {
    pub job_id: Uuid,
    pub device_id: String,
    pub phase: PairingPhase,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target: Option<crate::devices::pairing::PairingChoice>,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct ArmedButtonMacro {
    pub device_id: String,
    pub control_id: u16,
    pub macro_id: Uuid,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ButtonMacroProof {
    pub observation: Uuid,
    pub macro_revision: u64,
}

impl Snapshot {
    pub fn active_profile(&self) -> Option<Uuid> {
        self.persistent_profile
            .or(self.foreground_profile)
            .or(self.selected)
    }
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(tag = "op", content = "data")]
pub enum Request {
    ServiceInfo,
    ShutdownIfIdle,
    Shutdown,
    Snapshot,
    MicrophoneStatus,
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
        expected_revision: u64,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        camera_connection: Option<String>,
    },
    SetAudioVolume {
        sink: String,
        target: crate::audio::VolumeTarget,
        percent: u8,
    },
    ProbeDevice {
        device_id: String,
    },
    FirmwareVersions {
        device_id: String,
        connection_epoch: u64,
    },
    FirmwareUpdates {
        device_id: String,
        connection_epoch: u64,
    },
    InstallFirmware {
        device_id: String,
        approval: Uuid,
        version: String,
    },
    PairingInventory {
        device_id: String,
        connection_epoch: u64,
    },
    PairingStart {
        device_id: String,
        connection_epoch: u64,
        approval: Uuid,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        target: Option<crate::devices::pairing::PairingChoice>,
    },
    PairingRemove {
        device_id: String,
        connection_epoch: u64,
        approval: Uuid,
        slot: u8,
    },
    PairingCancel {
        job_id: Uuid,
    },
    PairingStatus {
        job_id: Uuid,
    },
    OnboardProfiles {
        device_id: String,
        connection_epoch: u64,
    },
    SelectOnboardProfile {
        device_id: String,
        connection_epoch: u64,
        approval: Uuid,
        slot: u8,
    },
    SetOnboardProfileEnabled {
        device_id: String,
        connection_epoch: u64,
        approval: Uuid,
        slot: u8,
        enabled: bool,
    },
    ApplyOnboardProfile {
        device_id: String,
        connection_epoch: u64,
        approval: Uuid,
        slot: u8,
        edits: Vec<crate::devices::onboard::ShiftEdit>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        sensitivity: Option<crate::devices::onboard::StoredSensitivity>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        name: Option<String>,
    },
    AssignmentControls {
        device_id: String,
        connection_epoch: u64,
    },
    AssignmentReporting {
        device_id: String,
        connection_epoch: u64,
        control_id: u16,
        change: Option<crate::devices::assignment_controls::Remap>,
    },
    ApplyButtonMappings {
        device_id: String,
        profile_id: Uuid,
        expected_revision: u64,
    },
    HeadsetMic {
        device_id: String,
        connection_epoch: u64,
        change: Option<(crate::headset_mic::State, crate::headset_mic::Change)>,
    },
    AdjustWheel {
        device_id: String,
        change: crate::devices::wheel::Adjustment,
    },
    WheelAxes {
        device_id: String,
        connection_epoch: u64,
    },
    WheelCombinedPedals {
        device_id: String,
        connection_epoch: u64,
        connection: [u64; 6],
        change: Option<crate::devices::wheel::PedalChange>,
    },
    WheelPedalCurve {
        device_id: String,
        connection_epoch: u64,
        axis: crate::devices::wheel::PedalAxis,
        connection: [u64; 6],
        change: Option<Box<crate::devices::wheel::PedalCurveChange>>,
    },
    WheelAccessory {
        device_id: String,
        connection_epoch: u64,
        connection: [u64; 6],
        change: Option<Box<crate::devices::wheel::AccessoryChange>>,
    },
    CalibrateWheel {
        device_id: String,
        connection_epoch: u64,
        connection: [u64; 6],
    },
    WheelProfileNames {
        device_id: String,
        connection_epoch: u64,
        change: Option<crate::devices::wheel::ProfileNameChange>,
    },
    AutomaticReadDevice {
        device_id: String,
        connection_epoch: u64,
    },
    SetHostControl {
        device_id: String,
        enabled: bool,
    },
    AuthorizeMacroText,
    RevokeMacroText,
    RunMacro {
        id: Uuid,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        expected_revision: Option<u64>,
    },
    ArmButtonMacro {
        id: Uuid,
        device_id: String,
        control_id: u16,
        #[serde(default)]
        proof: Option<ButtonMacroProof>,
    },
    CameraControls {
        device_id: String,
    },
    CameraPreviewResolutions {
        device_id: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        rate_resolution: Option<crate::camera::native::PreviewResolution>,
    },
    SetCameraControl(crate::camera::control_helper::ControlCommand),
    CameraEditing {
        session: Uuid,
        devices: Vec<String>,
    },
    StartCameraPreview {
        device_id: String,
        session_id: Uuid,
        #[serde(flatten)]
        selection: crate::camera::native::PreviewSelection,
    },
    CancelMacro,
    StartMicrophone {
        source: crate::audio::CaptureChoice,
        profile_id: Uuid,
        device_id: String,
        expected_revision: u64,
    },
    RestartMicrophone {
        source: crate::audio::CaptureChoice,
        profile_id: Uuid,
        device_id: String,
        expected_revision: u64,
    },
    StopMicrophone,
    StartPlaybackEq {
        sink: String,
        expected_output: crate::audio::VolumeTarget,
        profile_id: Uuid,
        device_id: String,
        expected_revision: u64,
        #[serde(default)]
        surround_output: crate::playback::SurroundOutput,
    },
    UpdatePlaybackEq {
        profile_id: Uuid,
        device_id: String,
        expected_revision: u64,
    },
    StopPlaybackEq,
}
impl Request {
    pub fn is_bootstrap(&self) -> bool {
        matches!(
            self,
            Self::ServiceInfo | Self::ShutdownIfIdle | Self::Shutdown
        )
    }
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct ServiceInfo {
    pub build_version: String,
    pub protocol_version: u32,
    pub voice_active: bool,
    pub macro_active: bool,
    // Playback did not exist in services with IPC<=8. Bootstrap inspection of
    // those known older services remains available before normal IPC matching.
    #[serde(default)]
    pub playback_active: bool,
    // IPC<=9 services never had camera capture. This default permits their
    // bootstrap inspection; ordinary requests still require matching versions.
    #[serde(default)]
    pub preview_active: bool,
    /// Published IPC<=11 services could not own a live camera-control operation.
    #[serde(default)]
    pub camera_control_active: bool,
    #[serde(default)]
    pub headset_mic_active: bool,
    #[serde(default)]
    pub wheel_range_active: bool,
    #[serde(default)]
    pub button_mapping_active: bool,
    #[serde(default)]
    pub pairing_active: bool,
    #[serde(default)]
    pub firmware_install_active: bool,
}
impl ServiceInfo {
    pub fn idle(&self) -> bool {
        !self.voice_active
            && !self.macro_active
            && !self.playback_active
            && !self.preview_active
            && !self.camera_control_active
            && !self.headset_mic_active
            && !self.wheel_range_active
            && !self.button_mapping_active
            && !self.pairing_active
            && !self.firmware_install_active
    }
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct AppliedDevice {
    pub profile_id: Uuid,
    pub revision: u64,
    pub report: ApplyReport,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub enum Response {
    ServiceInfo(ServiceInfo),
    Snapshot(Box<Snapshot>),
    MicrophoneStatus(crate::voice::VoiceStatus),
    MicrophoneRestarted(crate::voice::VoiceStatus),
    Playback(crate::playback::PlaybackStatus),
    ProfileExport(String),
    ProfileCreated(Profile),
    Applied(AppliedDevice),
    HidppStates(Vec<crate::devices::registry::ProbedDevice>),
    AutomaticHidppReadPaused {
        device_id: String,
    },
    LightingControlAcknowledged(Vec<crate::devices::registry::ProbedDevice>),
    FirmwareVersions {
        device_id: String,
        versions: Vec<crate::devices::firmware::Versions>,
    },
    FirmwareUpdates {
        device_id: String,
        updates: crate::devices::firmware::updates::UpdateCheck,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        approval: Option<FirmwareApproval>,
    },
    FirmwareInstall(FirmwareInstallProgress),
    PairingInventory {
        device_id: String,
        protocol: crate::devices::pairing::PairingProtocol,
        slots: Vec<crate::devices::pairing::PairingSlot>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        approval: Option<Uuid>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        removable_slots: Vec<u8>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        pairing_choices: Vec<crate::devices::pairing::PairingChoice>,
    },
    PairingProgress(PairingProgress),
    OnboardProfiles {
        device_id: String,
        backup: crate::devices::onboard::Backup,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        approval: Option<Uuid>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        selection: Option<crate::devices::onboard::SelectionOffer>,
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        write_pending: bool,
    },
    OnboardProfileSelected {
        device_id: String,
        slot: u8,
    },
    OnboardProfileEnabled {
        device_id: String,
        slot: u8,
        enabled: bool,
    },
    OnboardProfileApplied {
        device_id: String,
        slot: u8,
        outcome: crate::devices::onboard::WriteOutcome,
    },
    AssignmentControls {
        device_id: String,
        inventory: Option<crate::devices::assignment_controls::Inventory>,
    },
    AssignmentReporting {
        device_id: String,
        mapping: crate::devices::assignment_controls::Mapping,
    },
    HeadsetMic {
        device_id: String,
        state: crate::headset_mic::State,
    },
    WheelSettings {
        device_id: String,
        settings: Box<crate::devices::wheel::Settings>,
    },
    WheelProfileChangeRejected {
        device_id: String,
        message: String,
    },
    WheelCombinedPedals {
        device_id: String,
        state: crate::devices::wheel::CombinedPedals,
    },
    WheelPedalCurve {
        device_id: String,
        axis: crate::devices::wheel::PedalAxis,
        state: Option<Box<crate::devices::wheel::PedalCurve>>,
    },
    WheelAccessory {
        device_id: String,
        state: Box<crate::devices::wheel::AccessoryState>,
    },
    WheelAccessoryBusy {
        device_id: String,
        connection: [u64; 6],
    },
    WheelPedalCurveBusy {
        device_id: String,
        axis: crate::devices::wheel::PedalAxis,
        connection: [u64; 6],
    },
    WheelCalibrated {
        device_id: String,
        connection: [u64; 6],
    },
    WheelAxes {
        device_id: String,
        sample: crate::devices::wheel::axes::Sample,
    },
    WheelProfileNames {
        device_id: String,
        names: crate::devices::wheel::ProfileNames,
    },
    CameraControls {
        device_id: String,
        connection: String,
        controls: Vec<crate::camera::CameraControl>,
    },
    CameraPreviewResolutions {
        device_id: String,
        connection: String,
        rate_resolution: Option<crate::camera::native::PreviewResolution>,
        inventory: crate::camera::native::PreviewInventory,
    },
    CameraPreviewSession(crate::camera::preview::SessionDescriptor),
    CameraControl(crate::camera::control_helper::ControlReply),
    CameraEditing {
        session: Uuid,
        ready: Vec<String>,
    },
    Message(String),
    HeadsetState {
        device_id: String,
        state: crate::devices::centurion::HeadsetState,
    },
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct WireRequest {
    #[serde(default)]
    pub client_version: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub deadline_monotonic_ns: Option<u64>,
    pub version: u32,
    pub id: u64,
    pub request: Request,
}
fn monotonic_ns() -> Result<u64> {
    let mut time = std::mem::MaybeUninit::uninit();
    // SAFETY: clock_gettime initializes a valid timespec on success.
    if unsafe { libc::clock_gettime(libc::CLOCK_MONOTONIC, time.as_mut_ptr()) } != 0 {
        return Err(std::io::Error::last_os_error().into());
    }
    let time = unsafe { time.assume_init() };
    let seconds = u64::try_from(time.tv_sec)
        .map_err(|_| Error::Protocol("Invalid Linux monotonic clock".into()))?;
    seconds
        .checked_mul(1_000_000_000)
        .and_then(|seconds| seconds.checked_add(time.tv_nsec as u64))
        .ok_or_else(|| Error::Protocol("Linux monotonic clock overflow".into()))
}

impl WireRequest {
    pub(crate) fn deadline_at(deadline: Instant) -> Result<u64> {
        let clock = monotonic_ns()?;
        let remaining = deadline
            .checked_duration_since(Instant::now())
            .ok_or(Error::Timeout)?;
        let nanos = u64::try_from(remaining.as_nanos()).map_err(|_| Error::Timeout)?;
        clock.checked_add(nanos).ok_or(Error::Timeout)
    }

    pub(crate) fn dispatch_deadline(&self) -> Result<Option<Instant>> {
        let needed = match self.request {
            Request::SetHostControl { .. } => HOST_CONTROL_WINDOW,
            Request::ApplyDevice { .. } => APPLY_DEVICE_WINDOW,
            Request::ApplyOnboardProfile { .. } | Request::SetOnboardProfileEnabled { .. } => {
                crate::devices::onboard::WRITE_BUDGET
            }
            Request::SelectOnboardProfile { .. } => crate::devices::onboard::SELECT_BUDGET,
            _ => Duration::ZERO,
        };
        let Some(deadline) = self.deadline_monotonic_ns else {
            return if needed.is_zero() {
                Ok(None)
            } else {
                Err(Error::Protocol(
                    "This device command requires a deadline".into(),
                ))
            };
        };
        let sampled = Instant::now();
        let remaining = deadline
            .checked_sub(monotonic_ns()?)
            .ok_or(Error::Timeout)?;
        let remaining = Duration::from_nanos(remaining);
        if remaining.is_zero() || remaining < needed {
            return Err(Error::Timeout);
        }
        sampled
            .checked_add(remaining)
            .map(Some)
            .ok_or(Error::Timeout)
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct RemoteError {
    pub kind: String,
    pub message: String,
}
impl RemoteError {
    pub(crate) const HEADSET_OFFLINE: &'static str = "headset_offline";
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct WireResponse {
    #[serde(default)]
    pub service_version: Option<String>,
    pub version: u32,
    pub id: u64,
    pub result: std::result::Result<Response, RemoteError>,
}
