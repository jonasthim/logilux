mod artwork;
mod assignments;
mod audio_session;
mod automatic;
mod camera;
mod camera_live;
mod camera_preview;
mod catalogue;
mod character_voice;
mod device_access;
mod device_controls;
mod device_results;
mod devices;
mod graphs;
mod headphones;
mod macro_recording;
mod macro_save;
mod macros;
mod overview;
mod palette;
mod playback;
mod portable_audio;
mod presentation;
mod profile_copy;
mod profile_recovery;
mod profile_switch;
mod profiles;
mod readings;
mod settings;
mod shell;
mod steam_picker;
mod support_report;
mod theme;
mod voice;
mod voice_effects;
mod widgets;
mod window_chrome;
mod worker;
use crate::{
    error::{Error, Result},
    model::*,
    protocol::*,
    view_model::EditorState,
};
use eframe::egui::{self, RichText};
use std::{path::PathBuf, sync::mpsc::Receiver};
use theme::*;
#[derive(Clone, Copy, PartialEq, Eq)]
enum Page {
    Devices,
    Device,
    Profiles,
    Macros,
    Presets,
    Catalogue,
    Settings,
}
#[derive(Clone, Copy, PartialEq, Eq)]
enum DeviceTab {
    Overview,
    Acoustics,
    Microphone,
    Sensitivity,
    Assignments,
    Lighting,
    Identity,
    Image,
}
#[derive(Clone, Copy, PartialEq, Eq)]
enum VoicePanel {
    Equalizer,
    Cleanup,
    Character,
}
struct App {
    window_startup_pending: bool,
    x11_startup_map: Option<window_chrome::X11StartupMap>,
    editor: EditorState,
    page: Page,
    tab: DeviceTab,
    tx: worker::RequestSender,
    rx: Receiver<worker::Event>,
    pending: usize,
    snapshot_pending: usize,
    connected: bool,
    upgrade: Option<crate::client::upgrade::UpgradeNotice>,
    notice: Option<(String, bool)>,
    new_profile: String,
    macro_draft: Option<MacroDefinition>,
    macro_recording: Option<macro_recording::Recording>,
    scheduled_macro: Option<macros::ScheduledMacro>,
    macro_dirty: bool,
    key_code: u16,
    assignment_draft: assignments::AssignmentDraft,
    assignment_key_capture: Option<assignments::KeyCapture>,
    captured_assignment_key: Option<egui::Key>,
    json_open: bool,
    json_buffer: String,
    json_export: bool,
    json_draft_copy: bool,
    support_report: Option<String>,
    delete_profile: Option<uuid::Uuid>,
    delete_macro: Option<uuid::Uuid>,
    dialog_focus: Option<uuid::Uuid>,
    state_dir: PathBuf,
    audio_selection: String,
    audio_volume: Option<(crate::audio::VolumeTarget, u8)>,
    playback_ui: playback::State,
    preview: camera_preview::State,
    camera_live: camera_live::State,
    camera_editing: camera_live::EditSession,
    headphone_mode: headphones::Mode,
    microphone_selections: std::collections::BTreeMap<String, Option<crate::audio::CaptureChoice>>,
    microphone_retry_input: Option<(String, crate::audio::CaptureChoice)>,
    microphone_poll_at: Option<std::time::Instant>,
    microphone_poll_pending: bool,
    presets_voice: bool,
    voice_panel: VoicePanel,
    voice_advanced: Option<usize>,
    readings: presentation::Readings,
    automatic: automatic::AutomaticReads,
    firmware: device_controls::ConnectionRead<Vec<crate::devices::firmware::Versions>>,
    firmware_updates: device_controls::ConnectionRead<device_controls::FirmwareOffers>,
    firmware_check_pending: Option<(String, u64)>,
    firmware_confirmation: Option<device_controls::FirmwareConfirmation>,
    pairing_inventory: device_controls::ConnectionRead<device_controls::PairingInventory>,
    pairing_read_visit: Option<(String, u64)>,
    pairing_confirmation: Option<device_controls::PairingConfirmation>,
    pairing_action_pending: Option<device_controls::PairingConfirmation>,
    pairing_poll_at: Option<std::time::Instant>,
    pairing_cancel_pending: Option<uuid::Uuid>,
    onboard: device_controls::ConnectionRead<device_controls::OnboardRead>,
    onboard_shift_draft: Option<device_controls::GShiftDraft>,
    onboard_confirmation: Option<device_controls::OnboardConfirmation>,
    assignment_inventory:
        device_controls::ConnectionRead<Option<crate::devices::assignment_controls::Inventory>>,
    assignment_reporting: assignments::ReportingRead,
    button_macro_picker: assignments::ButtonMacroPicker,
    headset_mic: device_controls::ConnectionRead<crate::headset_mic::State>,
    headset_mic_gain: Option<(String, u64, u8)>,
    wheel_inputs: device_controls::WheelInputs,
    wheel_pedal_curves: device_controls::WheelPedalCurves,
    wheel_accessory: device_controls::WheelAccessory,
    wheel_accessory_read_pending: bool,
    wheel_pedal_curve_read_pending: bool,
    wheel_pedal_notice: Option<(String, crate::devices::wheel::PedalAxis, String)>,
    wheel_profile_draft: Option<(String, crate::devices::wheel::ProfileChange)>,
    wheel_calibration_confirmation: Option<(String, u64, [u64; 6])>,
    wheel_profile_names: device_controls::ConnectionRead<crate::devices::wheel::ProfileNames>,
    wheel_profile_name_draft: Option<(String, u64, crate::devices::wheel::ProfileNameChange)>,
    wheel_range_draft: Option<(String, crate::devices::wheel::RangeChange)>,
    wheel_pedal_draft: Option<(String, crate::devices::wheel::PedalChange)>,
    wheel_combined_pedals: device_controls::ConnectionRead<crate::devices::wheel::CombinedPedals>,
    wheel_combined_pedals_read_at: Option<(std::time::Instant, [u64; 6])>,
    wheel_centering_draft: Option<(String, crate::devices::wheel::CenteringSpringChange)>,
    wheel_filter_draft: Option<(String, crate::devices::wheel::FilterPairChange)>,
    wheel_lighting_draft: Option<(String, crate::devices::wheel::LightingEffectChange)>,
    wheel_lighting_slot_draft: Option<device_controls::WheelLightingSlotDraft>,
    wheel_tuning_drafts: std::collections::BTreeMap<
        crate::devices::wheel::TuningKind,
        (String, crate::devices::wheel::TuningChange),
    >,
    topology_pending: bool,
    device_access: device_access::Setup,
    portable_audio: portable_audio::Setup,
    preferences: presentation::Preferences,
    last_device: Option<crate::devices::Device>,
    pending_apply: std::collections::BTreeSet<(uuid::Uuid, String)>,
    last_apply: std::collections::BTreeMap<(uuid::Uuid, String), crate::devices::ApplyReport>,
    mic_start_pending: bool,
    mic_stop_pending: bool,
    notice_since: Option<std::time::Instant>,
    notice_key: Option<(String, bool)>,
    close_requested: bool,
    profile_switch: Option<profile_switch::Transition>,
    steam_picker: steam_picker::Picker,
    copy_save: Option<profile_copy::PendingCopy>,
    palette_open: bool,
    palette_focus: bool,
    palette_query: String,
    palette_index: usize,
    catalogue_models: Vec<presentation::CatalogueModel>,
    catalogue_query: String,
    catalogue_kind: Option<String>,
    catalogue_selected: Option<String>,
    pending_voice_preset: Option<String>,
}
pub fn run(state: PathBuf) -> Result<()> {
    let options = eframe::NativeOptions {
        clipboard_shortcuts: false,
        viewport: egui::ViewportBuilder::default()
            .with_title("Logilux")
            .with_inner_size(window_chrome::START_SIZE)
            .with_decorations(false)
            .with_resizable(true)
            .with_min_inner_size(window_chrome::MIN_SIZE),
        ..Default::default()
    };
    eframe::run_native(
        "Logilux",
        options,
        Box::new(move |cc| {
            configure(&cc.egui_ctx);
            window_chrome::initialize(&cc.egui_ctx);
            let (tx, rx) = worker::spawn(state.clone(), cc.egui_ctx.clone())?;
            let mut app = App::new(state, tx, rx);
            app.x11_startup_map = window_chrome::x11_startup_map(cc);
            Ok(Box::new(app))
        }),
    )
    .map_err(|e| Error::Unavailable(format!("Desktop window: {e}")))
}
impl App {
    fn connected_action_device(&self, device_id: &str) -> Option<&crate::devices::Device> {
        if !self.connected || self.topology_pending {
            return None;
        }
        self.editor
            .snapshot
            .devices
            .iter()
            .find(|device| device.id == device_id)
    }

    fn device_action_ready(&self, device_id: &str) -> bool {
        self.pending == 0 && self.connected_action_device(device_id).is_some()
    }

    fn hardware_apply_ready(&self, device_id: &str) -> bool {
        !self.editor.dirty
            && !self.camera_live.busy()
            && self
                .connected_action_device(device_id)
                .is_some_and(|device| {
                    if device.kind == "CAMERA" {
                        self.foreground_idle()
                            && self.readings.camera_apply_connection(device_id).is_some()
                    } else if device.kind == "ILLUMINATION_LIGHT" {
                        self.foreground_idle()
                            && self.readings.hidpp.get(device_id).is_some_and(|state| {
                                (state.illumination.is_some()
                                    && self
                                        .editor
                                        .draft
                                        .as_ref()
                                        .and_then(|profile| profile.devices.get(device_id))
                                        .and_then(|settings| settings.illumination)
                                        .is_some())
                                    || state
                                        .lighting
                                        .as_ref()
                                        .is_some_and(|rgb| !rgb.zones.is_empty())
                            })
                    } else if device.supports_centurion_read() && !device.has_pro_x2_hid() {
                        self.foreground_idle()
                            && (self
                                .readings
                                .verified(device_id, presentation::Feature::Sidetone)
                                || self
                                    .readings
                                    .verified(device_id, presentation::Feature::Sleep)
                                || self
                                    .readings
                                    .verified(device_id, presentation::Feature::BatterySaver)
                                || self
                                    .readings
                                    .verified(device_id, presentation::Feature::AudioPrompts)
                                || self
                                    .readings
                                    .verified(device_id, presentation::Feature::MicLed)
                                || self
                                    .readings
                                    .verified(device_id, presentation::Feature::OnboardEq)
                                || self.readings.headsets.get(device_id).is_some_and(|state| {
                                    !state.signature_lighting.is_empty()
                                        || state.lighting.as_ref().is_some_and(|lighting| {
                                            !lighting.available_effects().is_empty()
                                        })
                                }))
                    } else {
                        self.foreground_idle()
                    }
                })
    }

    fn apply_hardware(&mut self, device_id: &str, profile_id: uuid::Uuid, expected_revision: u64) {
        self.send(Request::ApplyDevice {
            device_id: device_id.into(),
            profile_id,
            expected_revision,
            camera_connection: self
                .readings
                .camera_apply_connection(device_id)
                .map(str::to_owned),
        });
    }

    fn button_restore_ready(&self) -> bool {
        // The worker can queue one restore behind a read-only device poll.
        self.connected && self.pending <= usize::from(self.automatic.in_flight())
    }

    fn send(&mut self, request: Request) {
        let refreshing_snapshot = matches!(&request, Request::Snapshot);
        let stopping_microphone = matches!(&request, Request::StopMicrophone);
        if stopping_microphone && self.mic_stop_pending {
            return;
        }
        let firmware_check = match &request {
            Request::FirmwareUpdates {
                device_id,
                connection_epoch,
            } => Some((device_id.clone(), *connection_epoch)),
            _ => None,
        };
        if firmware_check.is_some() && self.firmware_check_pending.is_some() {
            return;
        }
        let pairing_action = device_controls::PairingConfirmation::from_request(&request);
        let pairing_cancel = if let Request::PairingCancel { job_id } = &request {
            if self.pairing_cancel_pending == Some(*job_id) {
                return;
            }
            Some(*job_id)
        } else {
            None
        };
        if let Request::DeleteProfile { id } = &request
            && self.camera_live.owns_profile(*id)
        {
            self.begin_camera_restore(camera_live::AfterRestore::Delete(*id));
            return;
        }
        let starting = matches!(
            &request,
            Request::StartMicrophone { .. } | Request::RestartMicrophone { .. }
        );
        let camera_save = if let Request::SaveProfile { profile, .. } = &request
            && self
                .editor
                .draft
                .as_ref()
                .is_some_and(|draft| draft.id == profile.id)
        {
            Some(profile.clone())
        } else {
            None
        };
        let camera_command = if let Request::SetCameraControl(command) = &request {
            Some(command.clone())
        } else {
            None
        };
        let camera_apply = if let Request::ApplyDevice {
            profile_id,
            device_id,
            ..
        } = &request
        {
            self.editor
                .snapshot
                .devices
                .iter()
                .any(|d| d.id == *device_id && d.kind == "CAMERA")
                .then(|| (*profile_id, device_id.clone()))
        } else {
            None
        };
        let changes_button_reporting = matches!(&request, Request::ArmButtonMacro { .. })
            || matches!(&request, Request::CancelMacro)
                && (!self.editor.snapshot.button_macros.is_empty()
                    || self.editor.snapshot.button_restore_pending);
        if self.tx.send(request).is_ok() {
            if let Some(action) = pairing_action {
                self.pairing_action_pending = Some(action);
            }
            if let Some(job_id) = pairing_cancel {
                self.pairing_cancel_pending = Some(job_id);
            }
            if changes_button_reporting {
                self.assignment_reporting = Default::default();
            }
            if let Some((profile, device)) = camera_apply {
                self.camera_live.apply_started(profile, &device);
            }
            if let Some(profile) = camera_save {
                self.camera_live.save_started(&profile);
            }
            if starting {
                self.mic_start_pending = true;
            }
            if stopping_microphone {
                self.mic_stop_pending = true;
                self.notice = None;
            }
            if firmware_check.is_some() {
                self.firmware_check_pending = firmware_check;
            } else {
                self.pending += 1;
                if refreshing_snapshot {
                    self.snapshot_pending += 1;
                }
            }
        } else {
            if let Some(command) = camera_command {
                self.camera_live
                    .failed(&command, "Device service worker stopped");
            }
            self.notice = Some((
                "Device service worker stopped. Relaunch the app.".into(),
                true,
            ));
        }
    }

    fn firmware_install_active(&self) -> bool {
        self.editor
            .snapshot
            .firmware_install
            .as_ref()
            .is_some_and(|progress| progress.phase.active())
    }

    fn reset_pairing_visit(&mut self, device_id: &str, epoch: u64) {
        if self
            .pairing_confirmation
            .as_ref()
            .is_some_and(|confirmation| confirmation.device_id == device_id)
        {
            self.pairing_confirmation = None;
        }
        if self
            .pairing_read_visit
            .as_ref()
            .is_some_and(|(id, observed_epoch)| id == device_id && *observed_epoch == epoch)
        {
            self.pairing_read_visit = None;
        }
    }

    fn pairing_active(&self) -> bool {
        self.editor
            .snapshot
            .pairing
            .as_ref()
            .is_some_and(|progress| progress.phase.active())
    }

    fn poll_pairing(&mut self, ctx: &egui::Context) {
        let Some(job_id) = self
            .editor
            .snapshot
            .pairing
            .as_ref()
            .filter(|progress| progress.phase.active())
            .map(|progress| progress.job_id)
        else {
            self.pairing_poll_at = None;
            return;
        };
        let interval = std::time::Duration::from_millis(450);
        let now = std::time::Instant::now();
        if self.connected && self.pending == 0 && self.pairing_poll_at.is_none_or(|due| now >= due)
        {
            self.pairing_poll_at = Some(now + interval);
            self.send(Request::PairingStatus { job_id });
        }
        ctx.request_repaint_after(interval);
    }

    fn modal_open(&self) -> bool {
        self.camera_live.restoring()
            || self.profile_switch.is_some()
            || self.steam_picker.is_open()
            || self.assignment_key_capture.is_some()
            || self.support_report.is_some()
            || self.portable_audio.restart_confirmation
            || self.json_open
            || self.delete_profile.is_some()
            || self.delete_macro.is_some()
            || self.close_requested
    }
    fn can_discard_profile(&self) -> bool {
        // A camera restore can wait for an in-flight preview write to finish.
        self.foreground_idle() || self.camera_live.busy()
    }

    pub(super) fn discard_profile(&mut self) {
        if self.can_discard_profile() {
            self.begin_camera_restore(camera_live::AfterRestore::Discard);
            if self.camera_live.take_finished().is_some() {
                self.editor.discard();
            }
        }
    }
    fn foreground_idle(&self) -> bool {
        // The worker can queue one user action behind a read-only device refresh.
        self.pending == usize::from(self.automatic.in_flight())
    }

    fn can_save_profile(&self, ctx: &egui::Context) -> bool {
        self.editor.dirty
            && !self.camera_live.busy()
            && self.foreground_idle()
            && self.copy_save.is_none()
            && !self.modal_open()
            && !self.palette_open
            && !(self.page == Page::Device
                && self.tab == DeviceTab::Image
                && ctx.dragged_id().is_some())
    }
    fn save(&mut self, ctx: &egui::Context) {
        if !self.can_save_profile(ctx) {
            return;
        }
        if let Some(profile) = self.editor.draft.clone() {
            match profile.validate() {
                Ok(()) => self.send(Request::SaveProfile {
                    expected_revision: profile.revision,
                    profile,
                }),
                Err(e) => self.notice = Some((e.to_string(), true)),
            }
        }
    }
    fn receive(&mut self) {
        while let Ok(event) = self.rx.try_recv() {
            let (request, result, read_completed_at) = match event {
                worker::Event::Reply { request, result } => (request, result, None),
                worker::Event::AutomaticReadReply {
                    device_id,
                    connection_epoch,
                    result,
                    completed_at,
                } => (
                    Some(Request::AutomaticReadDevice {
                        device_id,
                        connection_epoch,
                    }),
                    result,
                    Some(completed_at),
                ),
                worker::Event::DevicesChanged(changes) => {
                    self.topology_pending |=
                        self.readings
                            .topology_changed(&changes.paths, &changes.nodes, changes.all);
                    continue;
                }
            };
            if matches!(request, Some(Request::MicrophoneStatus)) {
                self.microphone_poll_pending = false;
                if let Ok(Response::MicrophoneStatus(status)) = result {
                    self.editor.snapshot.voice = status;
                }
                continue;
            }
            let automatic = automatic::ticket(request.as_ref());
            if let Some(ticket) = &automatic {
                if !self.automatic.owns(ticket) {
                    continue;
                }
                if let Some(completed_at) = read_completed_at {
                    self.macro_device_read_completed(completed_at);
                }
                if self.readings.connection_epoch(&ticket.id) != Some(ticket.epoch) {
                    self.automatic
                        .complete(ticket, false, std::time::Instant::now());
                    self.pending = self.pending.saturating_sub(1);
                    continue;
                }
            }
            if matches!(request, Some(Request::StopMicrophone)) {
                self.mic_stop_pending = false;
            }
            if matches!(request, Some(Request::CameraEditing { .. })) {
                self.camera_editing.pending = false;
            } else if matches!(request, Some(Request::FirmwareUpdates { .. })) {
                self.firmware_check_pending = None;
            } else if matches!(request, Some(Request::WheelAccessory { change: None, .. })) {
                self.wheel_accessory_read_pending = false;
            } else if matches!(request, Some(Request::WheelPedalCurve { change: None, .. })) {
                self.wheel_pedal_curve_read_pending = false;
            } else if matches!(request, Some(Request::WheelAxes { .. })) {
                self.wheel_inputs.pending = false;
            } else if request.is_some() {
                self.pending = self.pending.saturating_sub(1);
                if matches!(request, Some(Request::Snapshot)) {
                    self.snapshot_pending = self.snapshot_pending.saturating_sub(1);
                }
            }
            if let Some(Request::WheelAxes {
                device_id,
                connection_epoch,
            }) = &request
            {
                if self.readings.connection_epoch(device_id) == Some(*connection_epoch) {
                    let sample = match &result {
                        Ok(Response::WheelAxes {
                            device_id: returned,
                            sample,
                        }) if returned == device_id => Ok(sample.clone()),
                        Ok(_) => Err("The input sample did not match this wheel.".into()),
                        Err(error) => Err(error.message.clone()),
                    };
                    let now = std::time::Instant::now();
                    let delay = if sample.is_ok() { 250 } else { 1000 };
                    self.wheel_inputs.next = Some(now + std::time::Duration::from_millis(delay));
                    self.wheel_inputs.sampled_at = Some(now);
                    self.wheel_inputs
                        .reading
                        .complete(device_id, *connection_epoch, sample);
                }
                if result.as_ref().err().is_none_or(|error| error.reachable) {
                    continue;
                }
            }
            if let Some(Request::FirmwareVersions {
                device_id,
                connection_epoch,
            }) = &request
            {
                if self.readings.connection_epoch(device_id) == Some(*connection_epoch) {
                    let versions = match &result {
                        Ok(Response::FirmwareVersions {
                            device_id: returned,
                            versions,
                        }) if returned == device_id => Ok(versions.clone()),
                        Ok(_) => Err("The firmware response did not match this device".into()),
                        Err(error) => Err(error.message.clone()),
                    };
                    self.firmware
                        .complete(device_id, *connection_epoch, versions);
                }
                if result.as_ref().err().is_none_or(|error| error.reachable) {
                    continue;
                }
            }
            if let Some(Request::FirmwareUpdates {
                device_id,
                connection_epoch,
            }) = &request
            {
                if self.readings.connection_epoch(device_id) == Some(*connection_epoch) {
                    let updates = match &result {
                        Ok(Response::FirmwareUpdates {
                            device_id: returned,
                            updates,
                            approval,
                        }) if returned == device_id => Ok(device_controls::FirmwareOffers {
                            updates: updates.clone(),
                            approval: approval.clone(),
                        }),
                        Ok(_) => {
                            Err("The firmware update response did not match this device".into())
                        }
                        Err(error) => Err(error.message.clone()),
                    };
                    if updates.is_ok()
                        && self
                            .editor
                            .snapshot
                            .firmware_install
                            .as_ref()
                            .is_some_and(|job| job.device_id == *device_id && !job.phase.active())
                    {
                        self.editor.snapshot.firmware_install = None;
                    }
                    self.firmware_updates
                        .complete(device_id, *connection_epoch, updates);
                }
                continue;
            }
            if let Ok(Response::FirmwareInstall(progress)) = &result {
                if let Some(Request::InstallFirmware {
                    device_id, version, ..
                }) = &request
                    && &progress.device_id == device_id
                    && &progress.requested_version == version
                {
                    self.firmware_updates.clear(device_id);
                    self.editor.snapshot.firmware_install = Some(progress.clone());
                    self.notice = None;
                } else {
                    self.notice = Some((
                        "The firmware response did not match the confirmed update".into(),
                        true,
                    ));
                }
                continue;
            }
            if let Some(Request::PairingInventory {
                device_id,
                connection_epoch,
            }) = &request
            {
                if self.readings.connection_epoch(device_id) == Some(*connection_epoch) {
                    let slots = match &result {
                        Ok(Response::PairingInventory {
                            device_id: returned,
                            protocol,
                            slots,
                            approval,
                            removable_slots,
                            pairing_choices,
                        }) if returned == device_id => Ok(device_controls::PairingInventory {
                            protocol: *protocol,
                            slots: slots.clone(),
                            approval: *approval,
                            removable_slots: removable_slots.clone(),
                            pairing_choices: pairing_choices.clone(),
                        }),
                        Ok(_) => Err("The pairing response did not match this receiver".into()),
                        Err(error) => Err(error.message.clone()),
                    };
                    self.pairing_inventory
                        .complete(device_id, *connection_epoch, slots);
                }
                if result.as_ref().err().is_none_or(|error| error.reachable) {
                    continue;
                }
            }
            if matches!(
                &request,
                Some(Request::PairingStart { .. } | Request::PairingRemove { .. })
            ) {
                self.pairing_action_pending = None;
            }
            if let Some(Request::PairingCancel { job_id }) = &request
                && self.pairing_cancel_pending == Some(*job_id)
            {
                self.pairing_cancel_pending = None;
            }
            if let Ok(Response::PairingProgress(progress)) = &result {
                let requested = match &request {
                    Some(
                        Request::PairingStart { device_id, .. }
                        | Request::PairingRemove { device_id, .. },
                    ) => progress.device_id == *device_id,
                    Some(Request::PairingCancel { job_id } | Request::PairingStatus { job_id }) => {
                        progress.job_id == *job_id
                    }
                    _ => false,
                };
                if requested {
                    self.editor.snapshot.pairing = Some(progress.clone());
                } else {
                    self.notice =
                        Some(("The pairing reply did not match the request".into(), true));
                }
                continue;
            }
            if let Some(Request::WheelCombinedPedals {
                device_id,
                connection_epoch,
                connection,
                change,
            }) = &request
            {
                if self.readings.connection_epoch(device_id) == Some(*connection_epoch)
                    && !self.topology_pending
                    && self
                        .editor
                        .snapshot
                        .wheels
                        .get(device_id)
                        .is_some_and(|settings| settings.combined_pedal_access == Some(*connection))
                {
                    let state = match &result {
                        Ok(Response::WheelCombinedPedals {
                            device_id: returned,
                            state,
                        }) if returned == device_id
                            && state.connection == *connection
                            && change.is_none_or(|change| state.mode == change.mode) =>
                        {
                            Ok(*state)
                        }
                        Ok(_) => Err("The pedal mode reply did not match this wheel.".into()),
                        Err(error) => Err(error.message.clone()),
                    };
                    let changed = self
                        .wheel_combined_pedals
                        .result(device_id, *connection_epoch)
                        != Some(&state);
                    if changed || change.is_some() {
                        self.wheel_inputs.reading.clear(device_id);
                    }
                    if change.is_some() {
                        self.wheel_pedal_draft = None;
                        self.notice = Some(match &state {
                            Ok(_) => ("Driver confirmed pedal mode.".into(), false),
                            Err(issue) => (issue.clone(), true),
                        });
                    }
                    self.wheel_combined_pedals_read_at =
                        Some((std::time::Instant::now(), *connection));
                    self.wheel_combined_pedals
                        .complete(device_id, *connection_epoch, state);
                }
                if result.as_ref().err().is_none_or(|error| error.reachable) {
                    continue;
                }
            }
            if let Some(Request::WheelAccessory {
                device_id,
                connection_epoch,
                connection,
                change,
            }) = &request
            {
                if change.is_none()
                    && result
                        .as_ref()
                        .is_err_and(|error| error.topology_invalidated)
                {
                    if self.readings.connection_epoch(device_id) == Some(*connection_epoch) {
                        self.wheel_accessory.read_at = None;
                        self.wheel_accessory.retry_at =
                            Some(std::time::Instant::now() + std::time::Duration::from_secs(1));
                    }
                    continue;
                }
                if self.readings.connection_epoch(device_id) == Some(*connection_epoch)
                    && !self.topology_pending
                    && self
                        .editor
                        .snapshot
                        .wheels
                        .get(device_id)
                        .is_some_and(|settings| settings.accessory_access == Some(*connection))
                {
                    if change.is_none()
                        && matches!(&result, Ok(Response::WheelAccessoryBusy { device_id: returned, connection: reported }) if returned == device_id && reported == connection)
                    {
                        self.wheel_accessory.retry_at =
                            Some(std::time::Instant::now() + std::time::Duration::from_secs(1));
                        continue;
                    }
                    self.wheel_accessory.retry_at = None;
                    let state = match &result {
                        Ok(Response::WheelAccessory {
                            device_id: returned,
                            state,
                        }) if returned == device_id
                            && state.connection == *connection
                            && change
                                .as_ref()
                                .is_none_or(|change| change.matches_after(state)) =>
                        {
                            Ok((**state).clone())
                        }
                        Ok(_) => {
                            Err("The accessory reply did not match this wheel or mode.".into())
                        }
                        Err(error)
                            if change.is_some() && error.adjustment_dispatched == Some(true) =>
                        {
                            Err(format!(
                                "The accessory setting may have changed. Refresh accessory settings before retrying. {}",
                                error.message
                            ))
                        }
                        Err(error) => Err(error.message.clone()),
                    };
                    if let Some(change) = change {
                        self.notice = Some(match &state {
                            Ok(_) => (
                                format!(
                                    "Driver accepted {}.",
                                    change
                                        .expected
                                        .mode
                                        .map(|mode| mode.mode.setting_label())
                                        .unwrap_or("accessory setting")
                                        .to_lowercase()
                                ),
                                false,
                            ),
                            Err(issue) => (issue.clone(), true),
                        });
                    }
                    if change.is_none()
                        && state.as_ref().is_ok_and(|state| {
                            self.wheel_accessory.changed_while_editing(
                                device_id,
                                *connection_epoch,
                                state,
                            )
                        })
                    {
                        self.notice = Some(("The accessory mode or setting changed. Review the current value before applying.".into(), true));
                    }
                    self.wheel_accessory.read_at = Some(std::time::Instant::now());
                    self.wheel_accessory
                        .reading
                        .complete(device_id, *connection_epoch, state);
                } else if change.is_some() {
                    let message = match &result {
                        Err(error) if error.adjustment_dispatched == Some(false) => error.message.clone(),
                        _ => "The accessory setting may have changed. Refresh accessory settings before retrying.".into(),
                    };
                    self.notice = Some((message, true));
                    self.notice_since = Some(std::time::Instant::now());
                    self.notice_key = None;
                }
                if result.as_ref().err().is_none_or(|error| error.reachable) {
                    continue;
                }
            }
            if let Some(Request::WheelPedalCurve {
                device_id,
                connection_epoch,
                axis,
                connection,
                change,
            }) = &request
            {
                if change.is_none()
                    && result
                        .as_ref()
                        .is_err_and(|error| error.topology_invalidated)
                {
                    if self.readings.connection_epoch(device_id) == Some(*connection_epoch) {
                        self.wheel_pedal_curves.defer(*axis);
                    }
                    continue;
                }
                if self.readings.connection_epoch(device_id) == Some(*connection_epoch)
                    && !self.topology_pending
                    && self
                        .editor
                        .snapshot
                        .wheels
                        .get(device_id)
                        .is_some_and(|settings| {
                            settings.pedal_curve_access[axis.index()] == Some(*connection)
                        })
                {
                    if change.is_none()
                        && matches!(&result, Ok(Response::WheelPedalCurveBusy { device_id: returned, axis: returned_axis, connection: returned_connection }) if returned == device_id && returned_axis == axis && returned_connection == connection)
                    {
                        self.wheel_pedal_curves.defer(*axis);
                        continue;
                    }
                    self.wheel_pedal_curves.finish_read(*axis);
                    let state = match &result {
                        Ok(Response::WheelPedalCurve {
                            device_id: returned,
                            axis: returned_axis,
                            state,
                        }) if returned == device_id
                            && returned_axis == axis
                            && state
                                .as_ref()
                                .is_none_or(|state| state.connection == *connection)
                            && change.as_ref().is_none_or(|change| {
                                state
                                    .as_ref()
                                    .is_some_and(|state| change.matches_after(**state))
                            }) =>
                        {
                            Ok(state.as_ref().map(|state| **state))
                        }
                        Ok(_) => {
                            Err("The pedal response reply did not match this wheel or axis.".into())
                        }
                        Err(error)
                            if change.is_some() && error.adjustment_dispatched == Some(true) =>
                        {
                            Err(format!(
                                "The pedal curve may have changed. Refresh pedal response before retrying. {}",
                                error.message
                            ))
                        }
                        Err(error) => Err(error.message.clone()),
                    };
                    if change.is_some() {
                        self.wheel_pedal_notice = state
                            .as_ref()
                            .err()
                            .map(|message| (device_id.clone(), *axis, message.clone()));
                        self.notice = Some(match &state {
                            Ok(_) => (
                                format!(
                                    "Driver accepted {} command and reported its point count.",
                                    axis.label().to_lowercase()
                                ),
                                false,
                            ),
                            Err(issue) => (issue.clone(), true),
                        });
                        self.wheel_inputs.reading.clear(device_id);
                    } else if matches!(&state, Ok(Some(_)))
                        && self
                            .wheel_pedal_notice
                            .as_ref()
                            .is_some_and(|(id, warning_axis, _)| {
                                id == device_id && warning_axis == axis
                            })
                    {
                        let (_, _, message) = self.wheel_pedal_notice.take().unwrap();
                        if self
                            .notice
                            .as_ref()
                            .is_some_and(|(current, error)| *error && *current == message)
                        {
                            self.notice = None;
                            self.notice_key = None;
                            self.notice_since = None;
                        }
                    }
                    self.wheel_pedal_curves
                        .readings
                        .entry(*axis)
                        .or_default()
                        .complete(device_id, *connection_epoch, state);
                } else if change.is_some() {
                    let message = match &result {
                        Err(error) if error.adjustment_dispatched == Some(false) => error.message.clone(),
                        _ => "The pedal curve may have changed. Refresh pedal response before retrying.".into(),
                    };
                    self.wheel_pedal_notice = Some((device_id.clone(), *axis, message.clone()));
                    self.notice = Some((message, true));
                    self.notice_since = Some(std::time::Instant::now());
                    self.notice_key = None;
                }
                if result.as_ref().err().is_none_or(|error| error.reachable) {
                    continue;
                }
            }
            if let Some(Request::WheelProfileNames {
                device_id,
                connection_epoch,
                change,
            }) = &request
            {
                if self.readings.connection_epoch(device_id) == Some(*connection_epoch) {
                    let names = match &result {
                        Ok(Response::WheelProfileNames {
                            device_id: returned,
                            names,
                        }) if returned == device_id => Ok(names.clone()),
                        Ok(_) => Err("The wheel profile names did not match this device".into()),
                        Err(error) => Err(error.message.clone()),
                    };
                    if let Some(change) = change {
                        if let Ok(reading) = &names {
                            if let Some(name) =
                                reading.names.iter().find(|name| name.slot == change.slot)
                            {
                                self.notice = Some((
                                    format!("Wheel slot {} is named {}.", name.slot, name.name),
                                    false,
                                ));
                            }
                        } else if let Err(issue) = &names {
                            self.wheel_profile_name_draft = None;
                            self.notice = Some((issue.clone(), true));
                        }
                    }
                    self.wheel_profile_names
                        .complete(device_id, *connection_epoch, names);
                }
                if result.as_ref().err().is_none_or(|error| error.reachable) {
                    continue;
                }
            }
            if let Some(Request::SetHostControl { device_id, .. }) = &request
                && let Some(epoch) = self.readings.connection_epoch(device_id)
                && let Some(Ok(previous)) = self.onboard.result(device_id, epoch)
            {
                let mut previous = previous.clone();
                previous.approval = None;
                previous.selection = None;
                previous.needs_read = true;
                self.onboard.complete(device_id, epoch, Ok(previous));
                self.onboard_confirmation = None;
            }
            if let Some(Request::OnboardProfiles {
                device_id,
                connection_epoch,
            }) = &request
            {
                if self.readings.connection_epoch(device_id) == Some(*connection_epoch) {
                    let backup = match &result {
                        Ok(Response::OnboardProfiles {
                            device_id: returned,
                            backup,
                            approval,
                            selection,
                            write_pending,
                        }) if returned == device_id
                            && selection
                                .as_ref()
                                .is_none_or(|offer| offer.valid_for(backup)) =>
                        {
                            Ok(device_controls::OnboardRead {
                                backup: backup.clone(),
                                approval: *approval,
                                selection: selection.clone(),
                                needs_read: false,
                                write_pending: *write_pending,
                            })
                        }
                        Ok(_) => {
                            Err("The onboard profile response did not match this device".into())
                        }
                        Err(error) => Err(error.message.clone()),
                    };
                    self.onboard.complete(device_id, *connection_epoch, backup);
                }
                if result.as_ref().err().is_none_or(|error| error.reachable) {
                    continue;
                }
            }
            if let Some(Request::SelectOnboardProfile {
                device_id,
                connection_epoch,
                slot,
                ..
            }) = &request
            {
                if self.readings.connection_epoch(device_id) == Some(*connection_epoch) {
                    match &result {
                        Ok(Response::OnboardProfileSelected { device_id: returned, slot: selected }) if returned == device_id && selected == slot => {
                            self.notice = Some((format!("Onboard profile {slot} selected and verified."), false));
                            self.onboard.clear(device_id);
                            self.send(Request::OnboardProfiles { device_id: device_id.clone(), connection_epoch: *connection_epoch });
                            self.send(Request::ProbeDevice { device_id: device_id.clone() });
                        }
                        Ok(_) => self.notice = Some(("Onboard selection could not be confirmed. Read onboard profiles again.".into(), true)),
                        Err(error) => self.notice = Some((format!("{}. Read onboard profiles again.", error.message), true)),
                    }
                }
                if result.as_ref().err().is_none_or(|error| error.reachable) {
                    continue;
                }
            }
            if let Some(Request::SetOnboardProfileEnabled {
                device_id,
                connection_epoch,
                slot,
                enabled,
                ..
            }) = &request
            {
                if self.readings.connection_epoch(device_id) == Some(*connection_epoch) {
                    match &result {
                        Ok(Response::OnboardProfileEnabled { device_id: returned, slot: applied, enabled: observed }) if returned == device_id && applied == slot && observed == enabled => {
                            let state = if *enabled { "enabled" } else { "disabled" };
                            self.notice = Some((format!("Onboard profile {slot} {state} and verified."), false));
                            self.onboard.clear(device_id);
                            self.send(Request::OnboardProfiles { device_id: device_id.clone(), connection_epoch: *connection_epoch });
                        }
                        Ok(_) => self.notice = Some(("The onboard directory change could not be confirmed. Read onboard profiles again.".into(), true)),
                        Err(error) => self.notice = Some((error.message.clone(), true)),
                    }
                }
                if result.as_ref().err().is_none_or(|error| error.reachable) {
                    continue;
                }
            }
            if let Some(Request::ApplyOnboardProfile {
                device_id,
                connection_epoch,
                slot,
                sensitivity,
                name,
                ..
            }) = &request
            {
                if self.readings.connection_epoch(device_id) == Some(*connection_epoch) {
                    let active = self
                        .onboard
                        .result(device_id, *connection_epoch)
                        .and_then(|result| result.as_ref().ok())
                        .is_some_and(|readback| {
                            readback.backup.selected_slot == Some(*slot)
                                && readback.backup.onboard_mode == Some(1)
                        });
                    // A flash commit may have reached the active slot even if its response was lost.
                    if active
                        && !matches!(&result, Ok(Response::OnboardProfileApplied {
                        device_id: returned,
                        slot: applied,
                        outcome: crate::devices::onboard::WriteOutcome::Unchanged,
                    }) if returned == device_id && applied == slot)
                    {
                        self.readings.onboard_settings_changed(device_id);
                        self.automatic.refresh_now(
                            device_id,
                            *connection_epoch,
                            std::time::Instant::now(),
                        );
                    }
                    let notice = match &result {
                        Ok(Response::OnboardProfileApplied {
                            device_id: returned,
                            slot: applied,
                            outcome,
                        }) if returned == device_id && applied == slot => {
                            self.onboard.clear(device_id);
                            self.onboard_shift_draft = None;
                            let summary = match outcome {
                                crate::devices::onboard::WriteOutcome::Verified => {
                                    if sensitivity.is_some() || name.is_some() { "Onboard profile settings verified." } else { "Onboard G-SHIFT settings verified." }
                                }
                                crate::devices::onboard::WriteOutcome::Unchanged => {
                                    if sensitivity.is_some() || name.is_some() { "The stored onboard settings already match." } else { "The stored G-SHIFT settings already match." }
                                }
                            };
                            (format!("{summary} Read onboard profiles to make another edit."), false)
                        }
                        Ok(_) => ("The onboard write result could not be confirmed. Read onboard profiles again.".into(), true),
                        Err(error) => (error.message.clone(), true),
                    };
                    self.notice = Some(notice);
                }
                if result.as_ref().err().is_none_or(|error| error.reachable) {
                    continue;
                }
            }
            if let Some(Request::AssignmentControls {
                device_id,
                connection_epoch,
            }) = &request
            {
                if self.readings.connection_epoch(device_id) == Some(*connection_epoch) {
                    let inventory = match &result {
                        Ok(Response::AssignmentControls {
                            device_id: returned,
                            inventory,
                        }) if returned == device_id => Ok(inventory.clone()),
                        Ok(_) => Err("The button response did not match this device".into()),
                        Err(error) => Err(error.message.clone()),
                    };
                    self.assignment_inventory
                        .complete(device_id, *connection_epoch, inventory);
                }
                if result.as_ref().err().is_none_or(|error| error.reachable) {
                    continue;
                }
            }
            if let Some(Request::AssignmentReporting {
                device_id,
                connection_epoch,
                control_id,
                ..
            }) = &request
            {
                if self.readings.connection_epoch(device_id) == Some(*connection_epoch) {
                    let reporting = match &result {
                        Ok(Response::AssignmentReporting {
                            device_id: returned,
                            mapping,
                        }) if returned == device_id
                            && mapping.reporting.control_id == *control_id =>
                        {
                            Ok(mapping.clone())
                        }
                        Ok(_) => Err("The mapping response did not match this button".into()),
                        Err(error) => Err(error.message.clone()),
                    };
                    self.assignment_reporting.complete(
                        &assignments::ReportingQuery {
                            device_id: device_id.clone(),
                            epoch: *connection_epoch,
                            control_id: *control_id,
                        },
                        reporting,
                    );
                }
                if result.as_ref().err().is_none_or(|error| error.reachable) {
                    continue;
                }
            }
            if let Some(Request::HeadsetMic {
                device_id,
                connection_epoch,
                change,
            }) = &request
            {
                if self.readings.connection_epoch(device_id) == Some(*connection_epoch) {
                    let state = match &result {
                        Ok(Response::HeadsetMic {
                            device_id: returned,
                            state,
                        }) if returned == device_id => Ok(*state),
                        Ok(_) => Err("The microphone response did not match this device".into()),
                        Err(error) => Err(error.message.clone()),
                    };
                    if (state.is_err()
                        || !matches!(change, Some((_, crate::headset_mic::Change::Mute(_)))))
                        && self
                            .headset_mic_gain
                            .as_ref()
                            .is_some_and(|(id, epoch, _)| {
                                id == device_id && epoch == connection_epoch
                            })
                    {
                        self.headset_mic_gain = None;
                    }
                    self.headset_mic
                        .complete(device_id, *connection_epoch, state);
                }
                if result.as_ref().err().is_none_or(|error| error.reachable) {
                    continue;
                }
            }
            if let Some(Request::CalibrateWheel {
                device_id,
                connection_epoch,
                connection,
            }) = &request
            {
                self.wheel_calibration_confirmation = None;
                self.wheel_inputs.reading.clear(device_id);
                if let Ok(response) = &result {
                    let confirmed = matches!(response, Response::WheelCalibrated { device_id: returned, connection: proof } if returned == device_id && proof == connection)
                        && !self.topology_pending
                        && self.readings.connection_epoch(device_id) == Some(*connection_epoch)
                        && self
                            .editor
                            .snapshot
                            .wheels
                            .get(device_id)
                            .is_some_and(|settings| settings.calibration == Some(*connection));
                    self.notice = Some(if confirmed {
                        (
                            "Driver accepted the new wheel centre. Check steering in Wheel inputs."
                                .into(),
                            false,
                        )
                    } else {
                        ("Wheel calibration could not be matched. Check the physical centre before retrying.".into(), true)
                    });
                    self.connected = true;
                    self.upgrade = None;
                    continue;
                }
            }
            if let Some(Request::AdjustWheel { device_id, change }) = &request {
                use crate::devices::wheel::Adjustment;
                if matches!(change, Adjustment::Profile(_))
                    && let Ok(Response::WheelProfileChangeRejected {
                        device_id: returned,
                        message,
                    }) = &result
                    && returned == device_id
                    && !self.topology_pending
                {
                    // The service rejected the mode change before starting a write.
                    // The existing driver readings and other drafts are still usable.
                    self.notice = Some((message.clone(), true));
                    self.connected = true;
                    self.upgrade = None;
                    continue;
                }
                match change {
                    Adjustment::Profile(_) => {
                        self.wheel_profile_draft = None;
                        self.wheel_range_draft = None;
                        self.wheel_pedal_draft = None;
                        self.wheel_combined_pedals.clear(device_id);
                        self.wheel_pedal_curves = Default::default();
                        self.wheel_accessory = Default::default();
                        self.wheel_inputs.reading.clear(device_id);
                        self.wheel_centering_draft = None;
                        self.wheel_tuning_drafts.clear();
                        self.wheel_filter_draft = None;
                        self.wheel_lighting_draft = None;
                        self.wheel_lighting_slot_draft = None;
                    }
                    Adjustment::Range(_) => self.wheel_range_draft = None,
                    Adjustment::Pedals(_) => self.wheel_pedal_draft = None,
                    Adjustment::CenteringSpring(_) => self.wheel_centering_draft = None,
                    Adjustment::Tuning(change) => {
                        self.wheel_tuning_drafts.remove(&change.kind);
                    }
                    Adjustment::FilterPair(_) => self.wheel_filter_draft = None,
                    Adjustment::LightingEffect(_) => {
                        self.wheel_lighting_draft = None;
                        self.wheel_lighting_slot_draft = None;
                    }
                    Adjustment::LightingSlot(_) if result.is_err() => {
                        self.wheel_lighting_slot_draft = None
                    }
                    Adjustment::LightingSlot(_) => {}
                }
                let previous = self.editor.snapshot.wheels.remove(device_id);
                if let Ok(response) = &result {
                    if let Response::WheelSettings {
                        device_id: returned,
                        settings,
                    } = response
                        && returned == device_id
                        && !self.topology_pending
                        && previous.is_some_and(|settings| change.matches_before(settings))
                        && change.matches_after(**settings)
                        && let Some(device) = self
                            .editor
                            .snapshot
                            .devices
                            .iter()
                            .find(|device| &device.id == device_id)
                    {
                        if previous.and_then(|wheel| wheel.firmware_access)
                            != settings.firmware_access
                        {
                            self.firmware.clear(device_id);
                        }
                        self.editor
                            .snapshot
                            .wheels
                            .insert(device_id.clone(), **settings);
                        let confirmation = match change {
                            Adjustment::Profile(change) => {
                                if change.slot == 0 {
                                    "Driver confirmed desktop wheel mode".into()
                                } else {
                                    format!("Driver confirmed onboard wheel slot {}", change.slot)
                                }
                            }
                            Adjustment::Range(change) => {
                                if let Some(slot) = change.expected_slot {
                                    format!(
                                        "Selected slot {slot}. Driver accepted range of {}°",
                                        settings.range_degrees
                                    )
                                } else {
                                    format!("Driver reported {}°", settings.range_degrees)
                                }
                            }
                            Adjustment::Pedals(_) => "Driver confirmed pedal mode".into(),
                            Adjustment::CenteringSpring(_) => {
                                "Driver confirmed centering spring strength".into()
                            }
                            Adjustment::LightingEffect(change) => {
                                if let Some(slot) = change.expected.profile_slot {
                                    format!("Selected slot {slot}. Driver accepted lighting effect")
                                } else {
                                    "Driver confirmed lighting effect".into()
                                }
                            }
                            Adjustment::LightingSlot(change) => format!(
                                "Driver confirmed {} configuration",
                                change.expected.effect.label()
                            ),
                            Adjustment::FilterPair(change) => format!(
                                "Selected slot {}. Driver accepted filter settings",
                                change.expected.slot
                            ),
                            Adjustment::Tuning(change) => {
                                if let Some(slot) = change.expected_slot {
                                    format!(
                                        "Selected slot {slot}. Driver accepted {}",
                                        change.kind.label().to_lowercase()
                                    )
                                } else {
                                    format!(
                                        "Driver confirmed {}",
                                        change.kind.label().to_lowercase()
                                    )
                                }
                            }
                        };
                        self.notice = Some((format!("{confirmation} on {}.", device.name), false));
                    } else {
                        self.notice = Some((
                            "Wheel confirmation could not be matched. Refresh wheel.".into(),
                            true,
                        ));
                    }
                    self.connected = true;
                    self.upgrade = None;
                    continue;
                }
            }
            match result {
                Err(error) => {
                    self.camera_request_failed(request.as_ref(), &error.message);
                    self.playback_failed(request.as_ref(), &error.message);
                    let paired = automatic.as_ref().is_some_and(|ticket| {
                        error.reachable
                            && self.editor.snapshot.devices.iter().any(|device| {
                                device.id == ticket.id
                                    && device.hidpp.as_ref().is_some_and(|address| {
                                        address.parent_id.is_some() && address.identity.is_some()
                                    })
                            })
                    });
                    let offline_headset =
                        match &request {
                            Some(Request::AutomaticReadDevice { device_id, .. }) => Some(device_id),
                            Some(Request::ProbeDevice { device_id }) if !self.topology_pending => {
                                Some(device_id)
                            }
                            _ => None,
                        }
                        .filter(|id| {
                            error.headset_offline
                                && self.editor.snapshot.devices.iter().any(|device| {
                                    &device.id == *id && device.supports_centurion_read()
                                })
                        })
                        .and_then(|id| Some((id, self.readings.connection_epoch(id)?)));
                    let now = std::time::Instant::now();
                    if let Some((id, epoch)) = offline_headset {
                        self.automatic.retry_offline_headset(id, epoch, now);
                        self.readings.headset_offline(id);
                    } else {
                        if let Some(ticket) = &automatic {
                            if paired {
                                self.automatic.fail_paired_read(ticket, now);
                            } else {
                                self.automatic.complete(ticket, false, now);
                            }
                        }
                        if let Some(target) = device_results::read_target(request.as_ref()) {
                            if paired {
                                self.readings.failed_paired_read(target, &error.message);
                            } else {
                                self.readings.failed(target, &error.message);
                            }
                        }
                    }
                    if let Some(Request::SaveProfile { profile, .. }) = &request {
                        self.profile_switch_failed(profile, &error);
                        self.copy_failed(profile);
                    }
                    if matches!(
                        request,
                        Some(Request::StartMicrophone { .. } | Request::RestartMicrophone { .. })
                    ) {
                        self.mic_start_pending = false;
                    }
                    if request.is_none() || !error.reachable {
                        self.connected = false;
                        self.onboard_shift_draft = None;
                    }
                    self.upgrade = error.upgrade;
                    if matches!(
                        request,
                        Some(
                            Request::ArmButtonMacro { .. }
                                | Request::CancelMacro
                                | Request::DeleteMacro { .. }
                        )
                    ) && self.upgrade.is_none()
                    {
                        self.send(Request::Snapshot);
                    }
                    // The upgrade screen already explains the old service and its work.
                    if self.upgrade.is_none()
                        && offline_headset.is_none()
                        && (automatic.is_none() || !error.reachable)
                    {
                        let message = if matches!(
                            request,
                            Some(Request::WheelPedalCurve {
                                change: Some(_),
                                ..
                            })
                        ) && !error.reachable
                        {
                            format!(
                                "The pedal curve may have changed. Refresh pedal response before retrying. {}",
                                error.message
                            )
                        } else if matches!(
                            request,
                            Some(Request::WheelAccessory {
                                change: Some(_),
                                ..
                            })
                        ) && !error.reachable
                        {
                            format!(
                                "The accessory setting may have changed. Refresh accessory settings before retrying. {}",
                                error.message
                            )
                        } else {
                            error.message
                        };
                        self.notice = Some((message, true));
                    }
                }
                Ok(response) => {
                    if self.playback_reply(request.as_ref(), &response) {
                        self.connected = true;
                        self.upgrade = None;
                        continue;
                    }
                    let microphone_reply = match (&request, &response) {
                        (Some(Request::StartMicrophone { .. }), Response::Snapshot(snapshot)) => {
                            Some(&snapshot.voice)
                        }
                        (
                            Some(Request::RestartMicrophone { .. }),
                            Response::MicrophoneRestarted(status),
                        ) => Some(status),
                        _ => None,
                    };
                    if matches!(
                        request,
                        Some(Request::StartMicrophone { .. } | Request::RestartMicrophone { .. })
                    ) && microphone_reply.is_none()
                    {
                        self.mic_start_pending = false;
                        self.notice = Some(("The service returned an unexpected microphone response. Check its status and retry.".into(), true));
                        continue;
                    }
                    if matches!(
                        request,
                        Some(Request::SaveProfile { .. } | Request::SaveMacro { .. })
                    ) && !matches!(response, Response::Snapshot(_))
                    {
                        let error = "The service returned an unexpected save response. Your edits remain open.";
                        self.camera_request_failed(request.as_ref(), error);
                        if let Some(Request::SaveProfile { profile, .. }) = &request {
                            self.profile_switch_failed(profile, error);
                            self.copy_failed(profile);
                        }
                        self.notice = Some((error.into(), true));
                        continue;
                    }
                    if let Err(error) = device_results::validate_device_response(
                        request.as_ref(),
                        &response,
                        &self.editor.snapshot,
                    ) {
                        self.camera_request_failed(request.as_ref(), error);
                        if let Some(target) = device_results::read_target(request.as_ref()) {
                            self.readings.failed(target, error);
                        }
                        if let Some(ticket) = &automatic {
                            self.automatic
                                .complete(ticket, false, std::time::Instant::now());
                        } else {
                            self.notice = Some((error.into(), true));
                            self.notice_since = Some(std::time::Instant::now());
                        }
                        continue;
                    }
                    self.connected = true;
                    self.upgrade = None;
                    if let Some(
                        Request::StartMicrophone {
                            source,
                            profile_id,
                            device_id,
                            expected_revision,
                        }
                        | Request::RestartMicrophone {
                            source,
                            profile_id,
                            device_id,
                            expected_revision,
                        },
                    ) = &request
                        && let Some(voice) = microphone_reply
                    {
                        self.mic_start_pending = false;
                        let wrong_input = voice.running()
                            && (voice.input != source.name()
                                || voice.settings.as_ref().is_some_and(|settings| {
                                    settings.automatic_source_serial != source.automatic_serial()
                                        || settings.selected_source_serial
                                            != source.selected_serial()
                                }));
                        if voice.running()
                            && !wrong_input
                            && voice.settings.as_ref().is_none_or(|settings| {
                                settings.profile_id != *profile_id
                                    || settings.device_id != *device_id
                                    || settings.revision != *expected_revision
                            })
                        {
                            self.notice = Some((
                                "The service did not confirm the requested microphone profile revision. Check its status and try again."
                                    .into(),
                                true,
                            ));
                            continue;
                        }
                        if wrong_input {
                            self.microphone_retry_input = Some((device_id.clone(), source.clone()));
                        }
                        let error = voice.error.as_deref().or_else(|| {
                            if !voice.running() {
                                Some("Microphone processing did not stay active. Check its status.")
                            } else if wrong_input {
                                Some("The service reported a different microphone input. Try again or choose another input.")
                            } else {
                                None
                            }
                        });
                        if let Some(error) = error {
                            self.notice = Some((error.into(), true));
                        } else {
                            self.microphone_retry_input = None;
                            self.notice = (!self.mic_stop_pending
                                && matches!(request, Some(Request::RestartMicrophone { .. })))
                            .then(|| ("Microphone restarted".into(), false));
                        }
                    }
                    if let Some(ticket) = &automatic {
                        if matches!(response, Response::AutomaticHidppReadPaused { .. }) {
                            self.automatic.pause(ticket);
                            self.readings.clear_loading(&ticket.id);
                        } else {
                            self.automatic
                                .complete(ticket, true, std::time::Instant::now());
                        }
                    }
                    self.readings.observe_for(
                        request.as_ref(),
                        &response,
                        std::time::SystemTime::now(),
                    );
                    if request.is_some() && automatic.is_none() {
                        self.notice_since = Some(std::time::Instant::now());
                    }
                    if matches!(request, Some(Request::ImportProfile { .. })) {
                        self.json_open = false;
                    }
                    match response {
                        Response::ServiceInfo(_)
                        | Response::AutomaticHidppReadPaused { .. }
                        | Response::FirmwareVersions { .. }
                        | Response::FirmwareUpdates { .. }
                        | Response::FirmwareInstall(_)
                        | Response::PairingInventory { .. }
                        | Response::PairingProgress(_)
                        | Response::HeadsetMic { .. }
                        | Response::WheelProfileNames { .. }
                        | Response::WheelSettings { .. }
                        | Response::WheelProfileChangeRejected { .. }
                        | Response::WheelAxes { .. }
                        | Response::WheelCombinedPedals { .. }
                        | Response::WheelPedalCurve { .. }
                        | Response::WheelAccessory { .. }
                        | Response::WheelAccessoryBusy { .. }
                        | Response::WheelPedalCurveBusy { .. }
                        | Response::WheelCalibrated { .. }
                        | Response::OnboardProfiles { .. }
                        | Response::OnboardProfileSelected { .. }
                        | Response::OnboardProfileApplied { .. }
                        | Response::OnboardProfileEnabled { .. }
                        | Response::AssignmentControls { .. }
                        | Response::AssignmentReporting { .. } => {}
                        Response::Playback(_) => {
                            self.notice = Some((
                                "Unexpected playback status reply. Refresh the service status."
                                    .into(),
                                true,
                            ));
                        }
                        Response::MicrophoneStatus(status) => {
                            if matches!(request, Some(Request::StopMicrophone)) {
                                self.notice = Some(if let Some(error) = &status.error {
                                    (error.clone(), true)
                                } else if matches!(status.phase.as_str(), "" | "Stopped") {
                                    self.microphone_retry_input = None;
                                    ("Microphone stopped".into(), false)
                                } else {
                                    (
                                        "Microphone stop did not complete. Check its status."
                                            .into(),
                                        true,
                                    )
                                });
                                self.editor.snapshot.voice = status;
                            }
                        }
                        Response::MicrophoneRestarted(status) => {
                            if matches!(request, Some(Request::RestartMicrophone { .. })) {
                                self.editor.snapshot.voice = status;
                            } else {
                                self.notice = Some(("Unexpected microphone restart reply. Refresh the service status.".into(), true));
                            }
                        }
                        Response::Snapshot(snapshot) => {
                            self.topology_pending = false;
                            let snapshot = *snapshot;
                            for id in self
                                .editor
                                .snapshot
                                .wheels
                                .keys()
                                .chain(snapshot.wheels.keys())
                            {
                                let before = self
                                    .editor
                                    .snapshot
                                    .wheels
                                    .get(id)
                                    .and_then(|wheel| wheel.firmware_access);
                                let after = snapshot
                                    .wheels
                                    .get(id)
                                    .and_then(|wheel| wheel.firmware_access);
                                if before != after {
                                    self.firmware.clear(id);
                                }
                            }
                            if let Some((target, edited)) = self.audio_volume {
                                let applied = matches!(
                                    &request,
                                    Some(Request::SetAudioVolume { sink, target: applied_to, percent })
                                        if *sink == self.audio_selection && *applied_to == target && *percent == edited
                                );
                                let same_output = snapshot.audio.iter().any(|sink| {
                                    sink.name == self.audio_selection
                                        && sink.volume_target == Some(target)
                                });
                                if applied || !same_output {
                                    self.audio_volume = None;
                                }
                            }
                            if self.editor.snapshot.button_macros != snapshot.button_macros
                                || self.editor.snapshot.button_restore_pending
                                    != snapshot.button_restore_pending
                            {
                                self.assignment_reporting = Default::default();
                            }
                            if let Some(Request::SaveProfile { profile, .. }) = &request {
                                let before = self
                                    .editor
                                    .snapshot
                                    .profiles
                                    .iter()
                                    .find(|p| p.id == profile.id)
                                    .cloned();
                                if crate::view_model::confirmed_profile_save(profile, &snapshot) {
                                    self.camera_live.save_confirmed(profile);
                                } else {
                                    self.camera_live.save_failed(profile);
                                }
                                let confirmed = self.editor.acknowledge_save(profile, snapshot);
                                if confirmed {
                                    for (id, after) in &profile.devices {
                                        let default = DeviceSettings::default();
                                        let old = before
                                            .as_ref()
                                            .and_then(|p| p.devices.get(id))
                                            .unwrap_or(&default);
                                        let other_hardware_changed = old.headset != after.headset
                                            || old.onboard_eq != after.onboard_eq
                                            || old.onboard_parametric_eq
                                                != after.onboard_parametric_eq
                                            || old.onboard_parametric_slot
                                                != after.onboard_parametric_slot
                                            || old.report_rate != after.report_rate
                                            || old.dpi.get(old.active_dpi)
                                                != after.dpi.get(after.active_dpi)
                                            || old.lighting != after.lighting
                                            || old.lighting_zones != after.lighting_zones
                                            || old.signature_lighting != after.signature_lighting
                                            || old.illumination != after.illumination;
                                        let camera_current = self
                                            .editor
                                            .snapshot
                                            .devices
                                            .iter()
                                            .any(|d| d.id == *id && d.kind == "CAMERA")
                                            && !after.camera.is_empty()
                                            && self.readings.current_stamp(id).is_some()
                                            && self.readings.cameras.get(id).is_some_and(
                                                |controls| {
                                                    after.camera.iter().all(|(id, value)| {
                                                        controls.iter().any(|c| {
                                                            c.id == *id && c.current == Some(*value)
                                                        })
                                                    })
                                                },
                                            );
                                        if other_hardware_changed
                                            || (old.camera != after.camera && !camera_current)
                                        {
                                            self.pending_apply.insert((profile.id, id.clone()));
                                        } else if camera_current {
                                            self.pending_apply.remove(&(profile.id, id.clone()));
                                        }
                                    }
                                }
                                if !self.copy_saved(profile) {
                                    if confirmed {
                                        self.profile_switch_saved(profile);
                                        // A switch error (for example newer edits) remains visible.
                                        if self
                                            .profile_switch
                                            .as_ref()
                                            .is_none_or(|t| t.error.is_none())
                                        {
                                            self.notice = Some(("Profile saved".into(), false));
                                        }
                                    } else {
                                        let error = "The profile save could not be confirmed. Your edits remain open.";
                                        self.profile_switch_failed(profile, error);
                                        self.notice = Some((error.into(), true));
                                    }
                                }
                            } else if let Some(Request::DeleteProfile { id }) = &request {
                                self.editor.acknowledge_delete(*id, snapshot);
                            } else {
                                if self.editor.draft.as_ref().is_some_and(|p| {
                                    self.camera_live.owns_profile(p.id)
                                        && !snapshot.profiles.iter().any(|saved| saved.id == p.id)
                                }) {
                                    self.editor.dirty = true;
                                }
                                self.editor.reconcile(snapshot);
                            }
                            if let Some(Request::SaveMacro { definition }) = &request {
                                self.notice = Some(if self.macro_saved(definition) {
                                    ("Macro saved".into(), false)
                                } else {
                                    ("The macro save could not be confirmed. Your edits remain open.".into(), true)
                                });
                            } else if !self.macro_dirty
                                && let Some(current) = &self.macro_draft
                            {
                                self.macro_draft = self
                                    .editor
                                    .snapshot
                                    .macros
                                    .iter()
                                    .find(|m| m.id == current.id)
                                    .cloned();
                            }
                            if let Some(Request::DeleteMacro { id }) = &request
                                && self.macro_draft.as_ref().is_some_and(|m| m.id == *id)
                            {
                                self.macro_draft = None;
                                self.macro_dirty = false;
                            }
                        }
                        Response::ProfileCreated(profile) => {
                            let message = format!("Created profile {}", profile.name);
                            if let Some(Request::DuplicateProfile { id, .. }) = &request {
                                let keep_editor = self.camera_live.owns_profile(*id);
                                let dirty = self.editor.dirty;
                                if keep_editor {
                                    self.editor.dirty = true;
                                }
                                self.editor.acknowledge_created(*id, profile);
                                if keep_editor {
                                    self.editor.dirty = dirty;
                                }
                            }
                            self.notice = Some((message, false));
                            self.send(Request::Snapshot);
                        }
                        Response::ProfileExport(json) => {
                            if self.json_draft_copy {
                                continue;
                            }
                            self.json_buffer = json;
                            self.json_export = true;
                            self.json_open = true;
                        }
                        Response::Applied(applied) => {
                            let report = applied.report;
                            if let Some(Request::ApplyDevice {
                                profile_id,
                                device_id,
                                ..
                            }) = &request
                            {
                                self.last_apply
                                    .insert((*profile_id, device_id.clone()), report.clone());
                            }
                            if report.errors.is_empty()
                                && !report.applied.is_empty()
                                && {
                                    let mut profiles = self
                                        .editor
                                        .snapshot
                                        .profiles
                                        .iter()
                                        .filter(|p| p.id == applied.profile_id);
                                    profiles
                                        .next()
                                        .is_some_and(|p| p.revision == applied.revision)
                                        && profiles.next().is_none()
                                        && !(self.editor.dirty
                                            && self
                                                .editor
                                                .draft
                                                .as_ref()
                                                .is_some_and(|p| p.id == applied.profile_id))
                                }
                                && let Some(Request::ApplyDevice {
                                    profile_id,
                                    device_id,
                                    ..
                                }) = &request
                            {
                                self.pending_apply.remove(&(*profile_id, device_id.clone()));
                            }
                            if let Some(Request::ApplyDevice {
                                profile_id,
                                device_id,
                                ..
                            }) = &request
                                && self
                                    .editor
                                    .snapshot
                                    .devices
                                    .iter()
                                    .any(|d| d.id == *device_id && d.kind == "CAMERA")
                            {
                                self.camera_live.apply_completed(
                                    *profile_id,
                                    device_id,
                                    report.errors.is_empty()
                                        && report.unavailable.is_empty()
                                        && !report.applied.is_empty(),
                                );
                                self.readings.failed(
                                    device_id,
                                    "Camera settings changed · reading controls again",
                                );
                                self.send(Request::CameraControls {
                                    device_id: device_id.clone(),
                                });
                            }
                            if let Some(Request::ApplyDevice { device_id, .. }) = &request
                                && self
                                    .editor
                                    .snapshot
                                    .devices
                                    .iter()
                                    .any(|d| d.id == *device_id && d.supports_centurion_read())
                                && let Some(epoch) = self.readings.connection_epoch(device_id)
                            {
                                self.readings.headset_settings_changed(device_id);
                                self.automatic.refresh_now(
                                    device_id,
                                    epoch,
                                    std::time::Instant::now(),
                                );
                            }
                            let mut lines = report.applied;
                            let failed =
                                !report.errors.is_empty() || !report.unavailable.is_empty();
                            lines.extend(report.unavailable);
                            lines.extend(report.errors);
                            self.notice = Some((lines.join("\n"), failed));
                            self.send(Request::Snapshot);
                        }
                        Response::LightingControlAcknowledged(_) => {
                            self.notice = Some((
                                "The device acknowledged the lighting change. Ownership and sync settings are unavailable for verification.".into(),
                                false,
                            ));
                            self.send(Request::Snapshot);
                        }
                        Response::HidppStates(entries) => {
                            for entry in &entries {
                                let id = &entry.device.id;
                                use crate::devices::pairing::PairingProtocol;
                                if entry.state.pairing.is_some()
                                    && let Some(epoch) = self.readings.connection_epoch(id)
                                    && self.pairing_inventory.result(id, epoch).is_some_and(|result| {
                                        matches!(result, Ok(inventory) if inventory.protocol == PairingProtocol::Legacy)
                                    })
                                {
                                    self.pairing_inventory.clear(id);
                                    self.reset_pairing_visit(id, epoch);
                                }
                                if let Some(slots) = &entry.state.pairing_inventory
                                    && let Some(epoch) = self.readings.connection_epoch(id)
                                    && (self.editor.selected_device.as_ref() == Some(id)
                                        || self.pairing_inventory.result(id, epoch).is_some())
                                {
                                    let existing = self.pairing_inventory.result(id, epoch);
                                    let action_pending = self
                                        .pairing_action_pending
                                        .as_ref()
                                        .is_some_and(|pending| pending.device_id == *id);
                                    let job_blocks =
                                        self.editor.snapshot.pairing.as_ref().is_some_and(|job| {
                                            job.device_id == *id
                                                && (job.phase.active() || existing.is_none())
                                        });
                                    let unchanged_approval = existing.is_some_and(|result| {
                                        matches!(result, Ok(inventory) if inventory.protocol == PairingProtocol::Modern && inventory.approval.is_some() && &inventory.slots == slots)
                                    });
                                    if action_pending || job_blocks || unchanged_approval {
                                        continue;
                                    }
                                    if existing.is_some_and(|result| {
                                        matches!(result, Ok(inventory) if inventory.approval.is_some())
                                    }) {
                                        self.reset_pairing_visit(id, epoch);
                                    }
                                    self.pairing_inventory.complete(
                                        id,
                                        epoch,
                                        Ok(device_controls::PairingInventory {
                                            protocol: PairingProtocol::Modern,
                                            slots: slots.clone(),
                                            approval: None,
                                            removable_slots: Vec::new(),
                                            pairing_choices: Vec::new(),
                                        }),
                                    );
                                }
                            }
                            if automatic.is_none() {
                                self.notice = Some((
                                    format!("Read {} HID++ device endpoint(s)", entries.len()),
                                    false,
                                ));
                            }
                            self.send(Request::Snapshot);
                        }
                        Response::HeadsetState { state, .. } => {
                            if automatic.is_none() {
                                let message = if state.diagnostics.is_empty() {
                                    "Live headset settings read"
                                } else {
                                    "Some headset settings unavailable"
                                };
                                self.notice = Some((message.into(), false));
                            }
                            self.send(Request::Snapshot);
                        }
                        Response::CameraControls {
                            device_id,
                            controls,
                            ..
                        } => {
                            self.camera_editing_fresh(&device_id);
                            if let Some(context) = self.camera_context(&device_id) {
                                self.camera_live.fresh_read(&context, &controls);
                            }
                            if automatic.is_none() {
                                self.notice = Some(("Camera controls read".into(), false));
                            }
                        }
                        Response::CameraPreviewResolutions {
                            device_id,
                            connection,
                            rate_resolution,
                            inventory,
                        } => {
                            let epoch = self.readings.connection_epoch(&device_id);
                            if self
                                .readings
                                .camera_connections
                                .get(&device_id)
                                .is_some_and(|observed| observed != &connection)
                            {
                                self.preview.resolution_read_failed(
                                    &device_id,
                                    "Camera connection changed. Refresh controls and resolutions.",
                                );
                            } else {
                                self.preview.resolution_read(
                                    &device_id,
                                    epoch,
                                    rate_resolution,
                                    inventory,
                                );
                            }
                        }
                        // Only the dedicated preview controller may subscribe.
                        // An unexpected ordinary-queue descriptor expires unused.
                        Response::CameraPreviewSession(_) => {}
                        Response::CameraEditing { session, ready } => {
                            if matches!(request, Some(Request::CameraEditing { session: expected, .. }) if expected == session)
                            {
                                self.camera_editing_reply(session, ready);
                            }
                        }
                        Response::CameraControl(reply) => {
                            self.camera_control_reply(&reply);
                        }
                        Response::Message(message) => {
                            self.notice = Some((message, false));
                            self.send(Request::Snapshot);
                        }
                    }
                }
            }
        }
        if self
            .onboard_shift_draft
            .as_ref()
            .is_some_and(|draft| !draft.is_current(&self.readings))
        {
            self.onboard_shift_draft = None;
            self.onboard_confirmation = None;
        }
    }
    fn automatic_reads(&mut self, ctx: &egui::Context) {
        if !self.connected || self.topology_pending {
            return;
        }
        let now = std::time::Instant::now();
        let framing_camera = self.camera_preview_device(ctx).filter(|id| {
            self.readings.cameras.get(id).is_some_and(|controls| {
                controls.iter().any(|control| {
                    control.id == crate::camera::SHOW_MODE && control.current == Some(1)
                })
            })
        });
        let states: Vec<_> = self
            .editor
            .snapshot
            .devices
            .iter()
            .filter(|d| automatic::supported(d))
            .filter_map(|device| {
                Some(automatic::ReadState {
                    id: device.id.clone(),
                    epoch: self.readings.connection_epoch(&device.id)?,
                    stamp: self.readings.current_stamp(&device.id),
                    interval: if framing_camera.as_deref() == Some(&device.id) {
                        automatic::CAMERA_FRAMING_INTERVAL
                    } else {
                        automatic::DEVICE_INTERVAL
                    },
                })
            })
            .collect();
        self.automatic.reconcile(&states, now);
        // A held camera slider keeps priority even between debounced writes.
        // Its release will trigger another UI pass.
        if framing_camera.is_some() && ctx.dragged_id().is_some() {
            return;
        }
        // Keep the worker free for confirmations and time-sensitive commands.
        if self.pending > 0
            || self.scheduled_macro.is_some()
            || self.reviewing_firmware_update()
            || self.firmware_install_active()
            || self.reviewing_pairing()
            || self.pairing_active()
        {
            return;
        }
        if let Some(ticket) = self
            .automatic
            .next(self.editor.selected_device.as_deref(), now)
        {
            self.readings.loading(&ticket.id);
            self.send(Request::AutomaticReadDevice {
                device_id: ticket.id,
                connection_epoch: ticket.epoch,
            });
        } else if let Some(wait) = self.automatic.wait(now) {
            ctx.request_repaint_after(wait);
        }
    }
    fn new_profile(&mut self) {
        if self.editor.dirty {
            self.notice = Some(("Save or discard your current edits first.".into(), true));
            return;
        }
        match Profile::new(&self.new_profile) {
            Ok(profile) => {
                self.editor.draft = Some(profile.clone());
                self.editor.dirty = true;
                self.send(Request::SaveProfile {
                    profile,
                    expected_revision: 0,
                });
            }
            Err(e) => self.notice = Some((e.to_string(), true)),
        }
    }
}
impl eframe::App for App {
    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        if let Some(window) = window_chrome::map_delayed_x11_window(
            ctx,
            &mut self.x11_startup_map,
            std::time::Instant::now(),
        ) {
            window_chrome::retry_x11_startup_map(window);
        }
        let navigation = self.preview.client.navigation_guard();
        let _permission = navigation
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        // eframe also runs logic while minimized/occluded, without a UI pass.
        self.receive();
        self.poll_pairing(ctx);
        let (focused, closing) =
            ctx.input(|input| (input.viewport().focused, input.viewport().close_requested()));
        if let Some(delay) = self.advance_macro_run(std::time::Instant::now(), focused, closing) {
            ctx.request_repaint_after(delay);
        }
        self.check_macro_recording(ctx);
        if (self.assignment_key_capture.is_some() || self.captured_assignment_key.is_some())
            && !ctx.input(macro_recording::window_captures_keys)
        {
            self.capture_assignment_keys(ctx);
        }
        let now = std::time::Instant::now();
        self.preview.stop_without_redraw(now);
        self.reconcile_camera_preview(ctx);
        self.drive_camera_live(ctx, now);
    }
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        if ui
            .ctx()
            .input(|input| input.viewport().visible() == Some(true))
        {
            self.x11_startup_map = None;
        }
        window_chrome::fit_startup_size(ui.ctx(), &mut self.window_startup_pending);
        // Keep subscription outside the entire route/snapshot mutation pass,
        // including its final reconciliation. The worker's Hello write is bounded.
        let navigation = self.preview.client.navigation_guard();
        let _permission = navigation
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        self.receive();
        if self.page != Page::Device
            || self.tab != DeviceTab::Identity
            || !self.connected
            || self.topology_pending
        {
            self.wheel_calibration_confirmation = None;
            self.wheel_combined_pedals = Default::default();
            self.wheel_combined_pedals_read_at = None;
            self.wheel_pedal_curves = Default::default();
            self.wheel_accessory = Default::default();
        }
        self.record_macro_input(ui.ctx());
        self.capture_assignment_keys(ui.ctx());
        if self.macro_recording.is_none() {
            macro_recording::clipboard_shortcuts(ui.ctx());
        }
        self.reconcile_camera_preview(ui.ctx());
        self.poll_device_access(ui.ctx().input(|input| input.focused));
        self.poll_portable_audio(ui.ctx());
        if let Some(d) = self
            .editor
            .snapshot
            .devices
            .iter()
            .find(|d| Some(&d.id) == self.editor.selected_device.as_ref())
        {
            self.last_device = Some(d.clone());
        }
        if !self.modal_open()
            && ui
                .ctx()
                .input_mut(|i| i.consume_key(egui::Modifiers::CTRL, egui::Key::S))
        {
            if self.page == Page::Macros {
                self.save_macro();
            } else {
                self.save(ui.ctx());
            }
        }
        if !self.modal_open()
            && ui
                .ctx()
                .input_mut(|i| i.consume_key(egui::Modifiers::CTRL, egui::Key::K))
        {
            self.palette_open = !self.palette_open;
            self.palette_focus = true;
            self.palette_query.clear();
            self.palette_index = 0;
        }
        if ui.ctx().input(|i| i.viewport().close_requested())
            && (self.editor.dirty
                || self.macro_dirty
                || self.camera_live.has_history()
                || self.camera_live.busy())
        {
            ui.ctx()
                .send_viewport_cmd(egui::ViewportCommand::CancelClose);
            if self.profile_switch.is_none() {
                self.close_requested = true;
            }
        }
        self.topbar(ui);
        self.sidebar(ui);
        if self.page == Page::Device {
            self.device_sidebar(ui);
        }
        if self.page == Page::Profiles {
            self.profile_sidebar(ui);
        }
        if self.page == Page::Macros {
            self.macro_sidebar(ui);
        }
        self.macro_footer(ui);
        self.home_footer(ui);
        self.device_footer(ui);
        if self.page != Page::Device || self.tab != DeviceTab::Identity {
            self.pairing_read_visit = None;
        }
        egui::CentralPanel::default()
            .frame(
                egui::Frame::new()
                    .fill(BASE)
                    .inner_margin(egui::Margin::symmetric(
                        if self.page == Page::Device && self.tab == DeviceTab::Overview {
                            46
                        } else if self.page == Page::Devices {
                            32
                        } else {
                            PAGE_PAD as i8
                        },
                        if self.page == Page::Device && self.tab == DeviceTab::Overview {
                            26
                        } else {
                            24
                        },
                    )),
            )
            .show(ui, |ui| {
                // Image owns its control scroll pane; keep video and Stop fixed.
                if self.page == Page::Device && self.tab == DeviceTab::Image {
                    self.device(ui);
                    return;
                }
                if self.page == Page::Catalogue {
                    self.catalogue(ui);
                    return;
                }
                egui::ScrollArea::vertical()
                    .id_salt((
                        "page_scroll",
                        self.page as u8,
                        self.tab as u8,
                        self.editor.selected_device.clone(),
                    ))
                    .auto_shrink([false, false])
                    .show(ui, |ui| match self.page {
                        Page::Devices => self.home(ui),
                        Page::Device => self.device(ui),
                        Page::Profiles => self.profiles(ui),
                        Page::Macros => self.macro_editor(ui),
                        Page::Presets => self.presets(ui),
                        Page::Catalogue => unreachable!("Catalogue owns its scroll panes"),
                        Page::Settings => self.settings(ui),
                    });
            });
        self.toast(ui.ctx());
        if self.camera_live.restoring() {
            self.camera_restore_dialog(ui.ctx());
        } else if self.portable_audio.restart_confirmation {
            self.audio_restart_dialog(ui.ctx());
        } else if self.support_report.is_some() {
            self.support_report_dialog(ui.ctx());
        } else if self.profile_switch.is_some() {
            self.profile_switch_dialog(ui.ctx());
        } else if self.steam_picker.is_open() {
            self.steam_picker_dialog(ui.ctx());
        } else if self.assignment_key_capture.is_some() {
            self.assignment_key_dialog(ui.ctx());
        } else {
            self.dialogs(ui.ctx());
            self.close_dialog(ui.ctx());
            self.command_palette(ui.ctx());
        }
        self.drive_camera_live(ui.ctx(), std::time::Instant::now());
        if !self.camera_live.busy() {
            self.automatic_reads(ui.ctx());
        }
        self.poll_microphone(ui.ctx());
        self.reconcile_camera_preview(ui.ctx());
        if let Some(id) = ui.ctx().memory(|m| m.focused())
            && let Some(r) = ui.ctx().read_response(id)
        {
            ui.ctx().layer_painter(r.layer_id).rect_stroke(
                r.rect.expand(2.),
                11,
                egui::Stroke::new(2., ACCENT),
                egui::StrokeKind::Outside,
            );
        }
        window_chrome::resize_edges(ui.ctx());
    }
}
