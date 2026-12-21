use super::*;
use crate::{
    audio::{AudioSink, VolumeTarget},
    model::{PlaybackLayout, StereoPresentation, SurroundLevels, SurroundRoom},
    playback::{
        PlaybackOwner, PlaybackStatus, SurroundActivity, SurroundOutput, target::OutputTarget,
    },
};

#[derive(Default)]
pub(super) struct State {
    pub target: String,
    pub pending: Option<Pending>,
    pub error: Option<String>,
    surround_export_device: Option<String>,
}
pub(super) enum Pending {
    Start {
        sink: String,
        expected_output: VolumeTarget,
        owner: PlaybackOwner,
        gains: [f32; 10],
        levels: SurroundLevels,
        room: SurroundRoom,
        stereo_presentation: StereoPresentation,
        layout: PlaybackLayout,
        surround_output: SurroundOutput,
    },
    Update {
        output: String,
        target: Option<OutputTarget>,
        owner: PlaybackOwner,
        gains: [f32; 10],
        levels: SurroundLevels,
        room: SurroundRoom,
        stereo_presentation: StereoPresentation,
        layout: PlaybackLayout,
    },
    Stop,
}
impl Pending {
    pub fn stopping(&self) -> bool {
        matches!(self, Self::Stop)
    }
    fn request(&self) -> Request {
        match self {
            Self::Start {
                sink,
                expected_output,
                owner,
                surround_output,
                ..
            } => Request::StartPlaybackEq {
                sink: sink.clone(),
                expected_output: *expected_output,
                profile_id: owner.profile_id,
                device_id: owner.device_id.clone(),
                expected_revision: owner.revision,
                surround_output: *surround_output,
            },
            Self::Update { owner, .. } => Request::UpdatePlaybackEq {
                profile_id: owner.profile_id,
                device_id: owner.device_id.clone(),
                expected_revision: owner.revision,
            },
            Self::Stop => Request::StopPlaybackEq,
        }
    }
    fn matches(&self, request: &Request) -> bool {
        match (self, request) {
            (
                Self::Start {
                    sink,
                    expected_output,
                    owner,
                    surround_output,
                    ..
                },
                Request::StartPlaybackEq {
                    sink: requested,
                    expected_output: requested_output,
                    profile_id,
                    device_id,
                    expected_revision,
                    surround_output: requested_surround_output,
                },
            ) => {
                sink == requested
                    && expected_output == requested_output
                    && owner.profile_id == *profile_id
                    && owner.device_id == *device_id
                    && owner.revision == *expected_revision
                    && surround_output == requested_surround_output
            }
            (
                Self::Update { owner, .. },
                Request::UpdatePlaybackEq {
                    profile_id,
                    device_id,
                    expected_revision,
                },
            ) => {
                owner.profile_id == *profile_id
                    && owner.device_id == *device_id
                    && owner.revision == *expected_revision
            }
            (Self::Stop, Request::StopPlaybackEq) => true,
            _ => false,
        }
    }
    fn confirms(&self, status: &PlaybackStatus) -> bool {
        match self {
            Self::Stop => {
                status.phase == "Stopped" || (status.phase == "Failed" && status.error.is_some())
            }
            Self::Start {
                owner,
                gains,
                levels,
                room,
                stereo_presentation,
                sink,
                expected_output,
                layout,
                surround_output,
            } => {
                status.phase == "Running"
                    && status.error.is_none()
                    && status.owner.as_ref() == Some(owner)
                    && status.gains == *gains
                    && status.levels == *levels
                    && status.room == *room
                    && status.stereo_presentation == *stereo_presentation
                    && status.layout == *layout
                    && !status.output.is_empty()
                    && (*surround_output != SurroundOutput::LogiluxHeadphones
                        || (!status.in_place && status.output.starts_with("logilux_headphones_")))
                    && status.target.as_ref().is_some_and(|target| {
                        target.name == *sink && target.identity() == *expected_output
                    })
            }
            Self::Update {
                owner,
                gains,
                levels,
                room,
                stereo_presentation,
                output,
                target,
                layout,
            } => {
                status.phase == "Running"
                    && status.error.is_none()
                    && status.owner.as_ref() == Some(owner)
                    && status.gains == *gains
                    && status.levels == *levels
                    && status.room == *room
                    && status.stereo_presentation == *stereo_presentation
                    && status.layout == *layout
                    && status.output == *output
                    && status.target == *target
            }
        }
    }
}
pub(super) fn layout_label(layout: PlaybackLayout) -> &'static str {
    match layout {
        PlaybackLayout::Stereo => "Stereo",
        PlaybackLayout::Surround51 => "5.1 surround",
        PlaybackLayout::Surround71 => "7.1 surround",
    }
}

pub(super) use crate::audio_device::playback_kind as playback_owner;
fn is_request(request: Option<&Request>) -> bool {
    matches!(
        request,
        Some(
            Request::StartPlaybackEq { .. }
                | Request::UpdatePlaybackEq { .. }
                | Request::StopPlaybackEq
        )
    )
}
fn surround_wait(activity: Option<SurroundActivity>) -> Option<&'static str> {
    match activity {
        Some(SurroundActivity::WaitingForStream) => Some("Waiting for a matching surround stream"),
        Some(SurroundActivity::Checking) => Some("Checking the surround connection…"),
        Some(SurroundActivity::Attached) | None => None,
    }
}

fn associated_output(sink: &AudioSink, device_id: &str) -> bool {
    sink.device_id.as_deref() == Some(device_id) && !sink.name.starts_with("logilux_headphones_")
}

fn identified_output(sink: &AudioSink) -> Option<VolumeTarget> {
    sink.volume_target.filter(|target| {
        target.index != u32::MAX && target.serial.is_some_and(|serial| serial != 0)
    })
}

fn same_output(sink: &AudioSink, target: &OutputTarget) -> bool {
    sink.name == target.name && identified_output(sink) == Some(target.identity())
}

impl App {
    pub(super) fn playback_summary(&self) -> String {
        if let Some(pending) = &self.playback_ui.pending {
            return match pending {
                Pending::Start { .. } => "Starting EQ…",
                Pending::Update { .. } => "Updating EQ…",
                Pending::Stop => "Stopping EQ…",
            }
            .into();
        }
        let active = &self.editor.snapshot.playback;
        if active.phase == "Stopping" {
            return "Stopping EQ…".into();
        }
        if active.phase == "Recovering" {
            return "Restoring EQ on the selected output…".into();
        }
        if active.phase == "Running"
            && active.target.is_some()
            && self.current_playback_output(active).is_none()
        {
            return "Selected output changed".into();
        }
        if active.phase == "Running"
            && let Some(guidance) = surround_wait(active.surround_activity)
        {
            return guidance.into();
        }
        if active.phase == "Running"
            && let Some(followed) = &active.followed_profile
        {
            let name = self
                .editor
                .snapshot
                .profiles
                .iter()
                .find(|profile| profile.id == followed.profile_id)
                .map_or("Linked profile", |profile| profile.name.as_str());
            return format!("Following {name} · revision {}", followed.revision);
        }
        let saved = self.editor.draft.as_ref().and_then(|draft| {
            self.editor
                .snapshot
                .profiles
                .iter()
                .find(|saved| saved.id == draft.id)
        });
        if active.phase == "Running"
            && let Some(owner) = &active.owner
        {
            let name = self
                .editor
                .snapshot
                .profiles
                .iter()
                .find(|p| p.id == owner.profile_id)
                .map(|p| p.name.as_str())
                .unwrap_or("Another profile");
            return format!(
                "Running {name} · revision {}{}{}",
                owner.revision,
                if active.layout == PlaybackLayout::Stereo {
                    String::new()
                } else {
                    format!(" · {}", layout_label(active.layout))
                },
                if self.editor.dirty {
                    " · unsaved edits"
                } else if saved
                    .is_some_and(|p| p.id == owner.profile_id && p.revision != owner.revision)
                {
                    if saved
                        .and_then(|profile| profile.devices.get(&owner.device_id))
                        .map_or(PlaybackLayout::Stereo, |settings| settings.playback_layout)
                        != active.layout
                    {
                        " · stop and start to change format"
                    } else {
                        " · saved update ready"
                    }
                } else {
                    ""
                }
            );
        }
        if active.phase == "Failed" {
            return "EQ failed · Stop to retry cleanup".into();
        }
        if active.error.is_some() {
            return "EQ stopped after an error".into();
        }
        saved
            .map(|p| format!("Saved revision {} · EQ stopped", p.revision))
            .unwrap_or_else(|| "Save a profile first".into())
    }
    fn current_playback_output(&self, status: &PlaybackStatus) -> Option<&AudioSink> {
        let target = status.target.as_ref()?;
        let owner = status.owner.as_ref()?;
        self.editor.snapshot.audio.iter().find(|sink| {
            associated_output(sink, &owner.device_id)
                && sink.playback_error.is_none()
                && same_output(sink, target)
        })
    }

    fn playback_outputs(&self, device_id: &str) -> Vec<&AudioSink> {
        self.editor
            .snapshot
            .audio
            .iter()
            .filter(|sink| {
                associated_output(sink, device_id)
                    && sink.playback_error.is_none()
                    && identified_output(sink).is_some()
            })
            .collect()
    }

    fn playback_output_for_device(
        &self,
        device_id: &str,
    ) -> std::result::Result<&AudioSink, String> {
        let outputs = self.playback_outputs(device_id);
        match outputs.as_slice() {
            [] => {
                let mut associated = self
                    .editor
                    .snapshot
                    .audio
                    .iter()
                    .filter(|sink| associated_output(sink, device_id))
                    .peekable();
                if associated.peek().is_none() {
                    return Err(
                        "No associated audio output. Check its audio profile or reconnect it."
                            .into(),
                    );
                }
                Err(associated
                    .find_map(|sink| sink.playback_error.clone())
                    .unwrap_or_else(|| {
                        "The audio server did not report this output’s identity.".into()
                    }))
            }
            [only] => Ok(*only),
            _ => outputs
                .into_iter()
                .find(|sink| sink.name == self.playback_ui.target)
                .ok_or_else(|| "Choose between this device's audio outputs.".into()),
        }
    }

    pub(super) fn playback_output_controls(&mut self, ui: &mut egui::Ui, layout: PlaybackLayout) {
        let device_id = self.editor.selected_device.clone().unwrap_or_default();
        let outputs: Vec<_> = self
            .playback_outputs(&device_id)
            .into_iter()
            .cloned()
            .collect();
        let active = &self.editor.snapshot.playback;
        let same_owner = active
            .owner
            .as_ref()
            .is_some_and(|owner| owner.device_id == device_id);
        let running_target = if same_owner
            && matches!(active.phase.as_str(), "Running" | "Recovering" | "Stopping")
        {
            active.target.as_ref()
        } else {
            None
        };
        let selection = self.playback_output_for_device(&device_id);
        let current_output =
            running_target.and_then(|target| outputs.iter().find(|sink| same_output(sink, target)));
        let text = selection
            .as_ref()
            .ok()
            .map(|sink| sink.description.clone())
            .unwrap_or_else(|| "Choose output".into());
        let unavailable = selection.as_ref().err().cloned();
        ui.label(label("OUTPUT"));
        if let Some(target) = running_target {
            let pinned = current_output
                .map(|sink| sink.description.clone())
                .unwrap_or_else(|| format!("Output unavailable · {}", target.name));
            ui.add_sized(
                [ui.available_width().min(360.), 32.],
                egui::Label::new(pinned).truncate(),
            );
        } else {
            match outputs.as_slice() {
                [] => {
                    let reason = unavailable
                        .as_deref()
                        .filter(|reason| {
                            reason.contains("channel layout") || reason.contains("identity")
                        })
                        .unwrap_or("No associated audio output");
                    ui.label(RichText::new(reason).small().color(MUTED));
                }
                [only] => {
                    ui.add_sized(
                        [ui.available_width().min(360.), 32.],
                        egui::Label::new(&only.description).truncate(),
                    );
                }
                _ => {
                    ui.add_enabled_ui(!self.playback_stop_visible(), |ui| {
                        egui::ComboBox::from_id_salt(("playback-output", &device_id))
                            .width(ui.available_width().min(360.))
                            .truncate()
                            .selected_text(text)
                            .show_ui(ui, |ui| {
                                for sink in &outputs {
                                    ui.selectable_value(
                                        &mut self.playback_ui.target,
                                        sink.name.clone(),
                                        &sink.description,
                                    );
                                }
                            });
                    });
                }
            }
        }
        if !same_owner && matches!(active.phase.as_str(), "Running" | "Recovering" | "Stopping") {
            ui.label(
                RichText::new(
                    "EQ is running for another device. Stop it before starting this one.",
                )
                .small()
                .color(MUTED),
            );
        }
        ui.label(RichText::new(self.playback_summary()).small().color(MUTED));
        let surround_selected = layout != PlaybackLayout::Stereo
            && self
                .current_device()
                .is_some_and(|device| device.kind == "HEADSET");
        if surround_selected && !self.playback_stop_visible() {
            let mut export =
                self.playback_ui.surround_export_device.as_deref() == Some(device_id.as_str());
            if ui
                .checkbox(&mut export, "Use Logilux Headphones")
                .on_hover_text(
                    "Expose a surround output for apps that discover the channel layout.",
                )
                .changed()
            {
                self.playback_ui.surround_export_device = export.then_some(device_id.clone());
            }
        }
        if current_output.is_some()
            && active.phase == "Running"
            && surround_wait(active.surround_activity).is_none()
        {
            let guidance = if active.in_place {
                "EQ is active on your selected output."
            } else {
                "Select Logilux Headphones in your app or sound settings."
            };
            ui.label(RichText::new(guidance).small().color(MUTED));
        }
        if same_owner && active.phase == "Running" && active.started_without_direct_policy {
            ui.label(
                RichText::new("Direct audio component is not loaded.")
                    .small()
                    .color(MUTED),
            );
            let help = if self.portable_audio.available() {
                "Load the component from Settings, then stop and start EQ."
            } else {
                "After installing or updating Logilux, sign out and back in, then start EQ again."
            };
            ui.label(RichText::new(help).small().color(MUTED));
            self.direct_audio_setup_link(ui);
        }
        if let Some(error) =
            self.playback_ui
                .error
                .as_ref()
                .or(self.editor.snapshot.playback.error.as_ref())
        {
            ui.label(RichText::new(error).small().color(DANGER));
        }
    }
    pub(super) fn playback_stop_visible(&self) -> bool {
        self.playback_ui.pending.is_some()
            || matches!(
                self.editor.snapshot.playback.phase.as_str(),
                "Running" | "Recovering" | "Stopping" | "Failed"
            )
    }
    pub(super) fn playback_intent(&self) -> std::result::Result<Pending, String> {
        // The serial worker can finish a background read and its inventory
        // snapshot before the EQ command. The service validates the saved
        // revision and current output when the queued command executes.
        let background = usize::from(self.automatic.in_flight()) + self.snapshot_pending;
        if !self.connected
            || self.topology_pending
            || self.pending > background
            || self.playback_ui.pending.is_some()
            || self.copy_save.is_some()
            || self.modal_open()
            || self.palette_open
        {
            return Err(
                "Wait for the service and pending work before starting or updating EQ.".into(),
            );
        }
        if self.editor.dirty {
            return Err("Save the profile before starting or updating EQ.".into());
        }
        let device = self
            .editor
            .selected_device
            .as_ref()
            .and_then(|id| {
                self.editor
                    .snapshot
                    .devices
                    .iter()
                    .find(|d| d.id == *id && playback_owner(&d.kind))
            })
            .ok_or("Choose a connected headset, earbuds or speaker.")?;
        let profile = self
            .editor
            .draft
            .as_ref()
            .and_then(|draft| {
                self.editor
                    .snapshot
                    .profiles
                    .iter()
                    .find(|saved| saved.id == draft.id)
            })
            .filter(|p| p.revision > 0)
            .ok_or("Save a profile first.")?;
        let owner = PlaybackOwner {
            profile_id: profile.id,
            device_id: device.id.clone(),
            revision: profile.revision,
        };
        let (gains, layout, levels, room, stereo_presentation) = profile
            .devices
            .get(&device.id)
            .map(|settings| {
                (
                    settings.eq,
                    settings.playback_layout,
                    settings.surround_levels,
                    settings.surround_room,
                    settings.stereo_presentation,
                )
            })
            .unwrap_or((
                [0.; 10],
                PlaybackLayout::Stereo,
                SurroundLevels::default(),
                SurroundRoom::default(),
                StereoPresentation::default(),
            ));
        if layout != PlaybackLayout::Stereo && device.kind != "HEADSET" {
            return Err("Choose stereo playback for this audio device.".into());
        }
        let active = &self.editor.snapshot.playback;
        if active.phase == "Running" {
            if active.followed_profile.is_some() {
                return Err(
                    "Playback EQ follows the linked profile while its app is active.".into(),
                );
            }
            if active.owner.as_ref().is_none_or(|current| {
                current.profile_id != owner.profile_id || current.device_id != owner.device_id
            }) {
                return Err("Stop the running EQ before changing its profile or device.".into());
            }
            if self.current_playback_output(active).is_none() {
                return Err("The EQ output is unavailable. Stop EQ before starting again.".into());
            }
            if active.layout != layout {
                return Err("Stop playback and start again to change its format.".into());
            }
            if let Some(guidance) = surround_wait(active.surround_activity) {
                return Err(guidance.into());
            }
            if active.owner.as_ref() == Some(&owner)
                && active.gains == gains
                && active.levels == levels
                && active.room == room
                && active.stereo_presentation == stereo_presentation
            {
                return Err("The running saved EQ revision is current.".into());
            }
            return Ok(Pending::Update {
                output: active.output.clone(),
                target: active.target.clone(),
                owner,
                gains,
                layout,
                levels,
                room,
                stereo_presentation,
            });
        }
        if active.phase == "Recovering" {
            return Err("Wait for EQ to restore, or choose Stop EQ.".into());
        }
        if matches!(active.phase.as_str(), "Failed" | "Stopping") {
            return Err("Stop EQ to finish cleanup before starting again.".into());
        }
        let sink = self.playback_output_for_device(&device.id)?;
        let expected_output = identified_output(sink)
            .ok_or("The audio server did not report this output’s identity.")?;
        let surround_output = if layout == PlaybackLayout::Stereo {
            SurroundOutput::Automatic
        } else if self.playback_ui.surround_export_device.as_deref() == Some(device.id.as_str()) {
            SurroundOutput::LogiluxHeadphones
        } else {
            SurroundOutput::Headset
        };
        Ok(Pending::Start {
            sink: sink.name.clone(),
            expected_output,
            owner,
            gains,
            layout,
            levels,
            room,
            stereo_presentation,
            surround_output,
        })
    }
    fn queue_playback(&mut self, pending: Pending) {
        if self.tx.send(pending.request()).is_ok() {
            self.pending += 1;
            self.playback_ui.pending = Some(pending);
            self.playback_ui.error = None;
        } else {
            let error = "Device service worker stopped. Relaunch the app.";
            self.playback_ui.error = Some(error.into());
            self.notice = Some((error.into(), true));
        }
    }
    pub(super) fn request_playback_eq(&mut self) {
        match self.playback_intent() {
            Ok(pending) => self.queue_playback(pending),
            Err(error) => self.notice = Some((error, true)),
        }
    }
    pub(super) fn stop_playback_eq(&mut self) {
        if !self
            .playback_ui
            .pending
            .as_ref()
            .is_some_and(Pending::stopping)
        {
            self.queue_playback(Pending::Stop);
        }
    }
    pub(super) fn playback_failed(&mut self, request: Option<&Request>, error: &str) {
        if request.is_some_and(|request| {
            self.playback_ui
                .pending
                .as_ref()
                .is_some_and(|pending| pending.matches(request))
        }) {
            self.playback_ui.pending = None;
            self.playback_ui.error = Some(error.into());
        }
    }
    pub(super) fn playback_reply(
        &mut self,
        request: Option<&Request>,
        response: &Response,
    ) -> bool {
        if !is_request(request) {
            return false;
        }
        // Stop may supersede an outstanding Start/Update. Its older reply must
        // never clear Stop's pending state or replace a later stopped status.
        if !request.is_some_and(|request| {
            self.playback_ui
                .pending
                .as_ref()
                .is_some_and(|pending| pending.matches(request))
        }) {
            return true;
        }
        let pending = self.playback_ui.pending.take().unwrap();
        if let Response::Playback(status) = response
            && pending.confirms(status)
        {
            self.editor.snapshot.playback = status.clone();
            self.playback_ui.error = None;
            self.notice = if let Some(error) = &status.error {
                Some((error.clone(), true))
            } else {
                pending
                    .stopping()
                    .then(|| ("Playback EQ stopped".into(), false))
            };
        } else {
            let error = "The service did not confirm the requested EQ revision. Check its status and retry.";
            self.playback_ui.error = Some(error.into());
            self.notice = Some((error.into(), true));
            self.send(Request::Snapshot);
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::playback::{PlaybackOwner, PlaybackStatus, target::OutputTarget};
    use std::sync::mpsc::{self, Receiver, Sender};
    fn app() -> (
        App,
        Receiver<Request>,
        Sender<worker::Event>,
        tempfile::TempDir,
    ) {
        let state = tempfile::tempdir().unwrap();
        let (tx, requests) = mpsc::channel();
        let (events, rx) = mpsc::channel();
        let mut a = App::new(state.path().into(), tx, rx);
        let mut p = Profile::new("Playback owner").unwrap();
        p.revision = 2;
        p.devices
            .insert("headset".into(), DeviceSettings::default());
        a.editor.snapshot.profiles = vec![p.clone()];
        a.editor.draft = Some(p);
        a.editor.selected_device = Some("headset".into());
        a.editor.snapshot.devices.push(crate::devices::Device {
            id: "headset".into(),
            model_id: "fixture".into(),
            name: "Fixture".into(),
            kind: "HEADSET".into(),
            usb_id: "046d:0af7".into(),
            hid_path: None,
            capabilities: vec![],
            status: String::new(),
            battery: None,
            hidpp: None,
        });
        a.editor.snapshot.audio.push(crate::audio::AudioSink {
            name: "physical-output".into(),
            description: "Fixture output".into(),
            volume: 60,
            muted: false,
            device_id: Some("headset".into()),
            playback_error: None,
            volume_target: Some(VolumeTarget {
                index: 4,
                serial: Some(91),
            }),
        });
        a.playback_ui.target = "physical-output".into();
        a.connected = true;
        (a, requests, events, state)
    }
    fn associated(name: &str, device: &str) -> crate::audio::AudioSink {
        serde_json::from_value(serde_json::json!({"name":name,"description":name,"volume":60,"muted":false,"device_id":device,"volume_target":{"index":4,"serial":91}})).unwrap()
    }
    #[test]
    fn playback_intent_keeps_start_available_through_a_snapshot_reply() {
        let (mut a, requests, events, _state) = app();
        a.send(Request::Snapshot);
        assert!(matches!(requests.try_recv().unwrap(), Request::Snapshot));
        assert!(matches!(a.playback_intent(), Ok(Pending::Start { .. })));
        a.topology_pending = true;
        assert!(a.playback_intent().is_err());
        a.topology_pending = false;
        events
            .send(worker::Event::Reply {
                request: Some(Request::Snapshot),
                result: Ok(Response::Snapshot(Box::new(a.editor.snapshot.clone()))),
            })
            .unwrap();
        a.receive();
        assert_eq!(a.snapshot_pending, 0);
        assert_eq!(a.pending, 0);
        assert!(matches!(a.playback_intent(), Ok(Pending::Start { .. })));
    }

    #[test]
    fn restart_snapshot_does_not_consume_a_queued_refresh_count() {
        let (mut a, requests, events, _state) = app();
        a.connected = false;
        a.restart_service(crate::client::upgrade::ServicePeer {
            pid: 12,
            uid: 1000,
            device: 42,
            inode: 99,
        });
        a.send(Request::Snapshot);
        assert_eq!(a.pending, 2);
        assert_eq!(a.snapshot_pending, 2);
        assert!(matches!(requests.try_recv().unwrap(), Request::Snapshot));
        assert!(matches!(requests.try_recv().unwrap(), Request::Snapshot));
        for remaining in [1, 0] {
            events
                .send(worker::Event::Reply {
                    request: Some(Request::Snapshot),
                    result: Ok(Response::Snapshot(Box::new(a.editor.snapshot.clone()))),
                })
                .unwrap();
            a.receive();
            assert_eq!(a.pending, remaining);
            assert_eq!(a.snapshot_pending, remaining);
            assert!(matches!(a.playback_intent(), Ok(Pending::Start { .. })));
        }
    }

    #[test]
    fn a_unique_headset_output_is_automatic_even_before_rendering_the_picker() {
        let (mut a, _, _, _state) = app();
        a.playback_ui.target.clear();
        a.editor.snapshot.audio = vec![
            associated("other-output", "other-headset"),
            associated("own-output", "headset"),
        ];
        match a
            .playback_intent()
            .expect("unique own output must not require manual selection")
        {
            Pending::Start { sink, .. } => assert_eq!(sink, "own-output"),
            _ => panic!("expected a start intent"),
        }
    }
    #[test]
    fn playback_intent_accepts_background_reads_and_waits_for_a_pending_save() {
        let (mut a, _requests, _, _state) = app();
        let now = std::time::Instant::now();
        a.automatic.reconcile(
            &[crate::desktop::automatic::ReadState {
                id: "camera".into(),
                epoch: 1,
                stamp: None,
                interval: crate::desktop::automatic::DEVICE_INTERVAL,
            }],
            now,
        );
        let read = a.automatic.next(None, now).unwrap();
        a.send(Request::AutomaticReadDevice {
            device_id: read.id,
            connection_epoch: read.epoch,
        });
        a.send(Request::Snapshot);
        assert_eq!(a.snapshot_pending, 1);
        assert!(matches!(a.playback_intent(), Ok(Pending::Start { .. })));
        a.editor.snapshot.playback = status(&a, 1, [0.; 10]);
        assert!(matches!(a.playback_intent(), Ok(Pending::Update { .. })));

        let profile = a.editor.draft.clone().unwrap();
        a.send(Request::SaveProfile {
            expected_revision: profile.revision,
            profile,
        });
        assert!(a.playback_intent().is_err());
    }
    #[test]
    fn a_headset_never_starts_on_another_devices_named_output() {
        let (mut a, requests, _, _state) = app();
        a.editor.snapshot.audio = vec![associated("physical-output", "other-headset")];
        a.request_playback_eq();
        assert!(
            requests.try_recv().is_err(),
            "wrong-owner output must not reach the service"
        );
    }
    #[test]
    fn multiple_same_headset_outputs_require_an_explicit_matching_choice() {
        let (mut a, _, _, _state) = app();
        a.editor.snapshot.audio = vec![
            associated("first", "headset"),
            associated("second", "headset"),
            associated("foreign", "other-headset"),
        ];
        a.playback_ui.target.clear();
        assert!(a.playback_intent().is_err());
        a.playback_ui.target = "foreign".into();
        assert!(a.playback_intent().is_err());
        a.playback_ui.target = "second".into();
        match a.playback_intent().unwrap() {
            Pending::Start { sink, .. } => assert_eq!(sink, "second"),
            _ => panic!("start"),
        }
    }
    #[test]
    fn unsupported_outputs_do_not_hide_a_unique_usable_output_or_reach_start() {
        let (mut a, _, _, _state) = app();
        let unsupported=serde_json::from_value(serde_json::json!({"name":"multichannel","description":"Headset multichannel","volume":60,"muted":false,"device_id":"headset","playback_error":"Audio channel layout aux0,aux1,aux2 is unsupported"})).unwrap();
        a.playback_ui.target.clear();
        a.editor.snapshot.audio = vec![unsupported, associated("stereo", "headset")];
        match a
            .playback_intent()
            .expect("only a usable output is a valid choice")
        {
            Pending::Start { sink, .. } => assert_eq!(sink, "stereo"),
            _ => panic!("start"),
        }
        a.editor.snapshot.audio.pop();
        assert!(
            a.playback_intent()
                .err()
                .unwrap()
                .contains("Audio channel layout")
        );
    }
    fn status(a: &App, revision: u64, gains: [f32; 10]) -> PlaybackStatus {
        PlaybackStatus {
            phase: "Running".into(),
            owner: Some(PlaybackOwner {
                profile_id: a.editor.draft.as_ref().unwrap().id,
                device_id: "headset".into(),
                revision,
            }),
            output: "logilux_headphones_fixture".into(),
            target: Some(OutputTarget {
                name: "physical-output".into(),
                index: 4,
                serial: 91,
                layout: crate::audio_layout::ChannelLayout::Stereo,
            }),
            gains,
            ..Default::default()
        }
    }

    #[test]
    fn summary_identifies_the_linked_curve_while_the_original_route_stays_running() {
        let (mut a, _requests, _events, _state) = app();
        let mut linked = Profile::new("Linked game").unwrap();
        linked.revision = 3;
        let mut active = status(&a, 2, [0.; 10]);
        active.followed_profile = Some(PlaybackOwner {
            profile_id: linked.id,
            device_id: active.owner.as_ref().unwrap().device_id.clone(),
            revision: linked.revision,
        });
        a.editor.snapshot.profiles.push(linked);
        a.editor.snapshot.playback = active;
        assert_eq!(a.playback_summary(), "Following Linked game · revision 3");
    }
    #[test]
    fn summary_keeps_stopping_visible_during_failure_cleanup() {
        let (mut a, _, _, _state) = app();
        a.editor.snapshot.playback = status(&a, 2, [0.; 10]);
        a.editor.snapshot.playback.phase = "Stopping".into();
        assert_eq!(a.playback_summary(), "Stopping EQ…");
        a.editor.snapshot.playback.error = Some("Playback output check timed out".into());
        assert_eq!(a.playback_summary(), "Stopping EQ…");
        a.editor.snapshot.playback.phase = "Failed".into();
        assert_eq!(a.playback_summary(), "EQ failed · Stop to retry cleanup");
        assert!(a.playback_stop_visible());
        assert!(a.playback_intent().is_err());
        a.editor.snapshot.playback.phase = "Stopped".into();
        assert_eq!(a.playback_summary(), "EQ stopped after an error");
        assert!(!a.playback_stop_visible());
        assert!(matches!(a.playback_intent(), Ok(Pending::Start { .. })));
    }

    fn reply(a: &mut App, events: &Sender<worker::Event>, request: Request, response: Response) {
        events
            .send(worker::Event::Reply {
                request: Some(request),
                result: Ok(response),
            })
            .unwrap();
        a.receive();
    }
    #[test]
    fn running_and_stopping_output_labels_do_not_follow_a_replacement() {
        fn texts(shape: &egui::epaint::Shape, output: &mut Vec<String>) {
            match shape {
                egui::epaint::Shape::Text(t) => output.push(t.galley.job.text.clone()),
                egui::epaint::Shape::Vec(shapes) => {
                    for shape in shapes {
                        texts(shape, output);
                    }
                }
                _ => {}
            }
        }
        let (mut a, _, _, _state) = app();
        for phase in ["Running", "Recovering", "Stopping"] {
            a.editor.snapshot.playback = status(&a, 1, [0.; 10]);
            a.editor.snapshot.playback.phase = phase.into();
            let mut same_name = associated("physical-output", "headset");
            same_name.description = "Same-name replacement".into();
            same_name.volume_target = Some(crate::audio::VolumeTarget {
                index: 4,
                serial: Some(92),
            });
            for outputs in [
                vec![],
                vec![associated("replacement-output", "headset")],
                vec![same_name],
            ] {
                a.editor.snapshot.audio = outputs;
                let ctx = egui::Context::default();
                let mut frame = ctx.run_ui(Default::default(), |ui| {
                    a.playback_output_controls(ui, PlaybackLayout::Stereo);
                });
                frame.textures_delta.clear();
                let mut labels = Vec::new();
                for shape in &frame.shapes {
                    texts(&shape.shape, &mut labels);
                }
                assert!(
                    labels.iter().any(|label| label.contains("physical-output")
                        && label.to_lowercase().contains("unavailable")),
                    "lost pinned output: {labels:?}"
                );
                assert!(
                    !labels
                        .iter()
                        .any(|label| label.contains("replacement-output")),
                    "label followed a replacement: {labels:?}"
                );
            }
        }
    }
    #[test]
    fn playback_uses_only_saved_revision_and_waits_for_matching_acknowledgement() {
        let (mut a, requests, events, _state) = app();
        a.editor
            .draft
            .as_mut()
            .unwrap()
            .devices
            .get_mut("headset")
            .unwrap()
            .eq[4] = 6.;
        a.editor.dirty = true;
        a.request_playback_eq();
        assert!(requests.try_recv().is_err());
        a.save(&eframe::egui::Context::default());
        let save = requests.recv().unwrap();
        let mut saved = a.editor.draft.clone().unwrap();
        saved.revision = 3;
        let mut snapshot = a.editor.snapshot.clone();
        snapshot.profiles = vec![saved];
        reply(
            &mut a,
            &events,
            save,
            Response::Snapshot(Box::new(snapshot)),
        );
        assert!(!a.editor.dirty);
        a.request_playback_eq();
        let start = requests.recv().unwrap();
        assert!(
            matches!(&start, Request::StartPlaybackEq { expected_revision: 3, sink, .. } if sink == "physical-output")
        );
        assert!(a.playback_ui.pending.is_some());
        assert_ne!(a.editor.snapshot.playback.phase, "Running");
        a.request_playback_eq();
        assert!(
            requests.try_recv().is_err(),
            "duplicate Start must not queue"
        );
        let running = status(&a, 3, [0., 0., 0., 0., 6., 0., 0., 0., 0., 0.]);
        reply(&mut a, &events, start, Response::Playback(running));
        assert!(a.playback_ui.pending.is_none());
        assert_eq!(a.editor.snapshot.playback.owner.unwrap().revision, 3);
    }
    #[test]
    fn start_reply_must_confirm_the_observed_output_identity() {
        let (mut a, requests, events, _state) = app();
        a.request_playback_eq();
        let start = requests.recv().unwrap();
        assert!(matches!(
            start,
            Request::StartPlaybackEq {
                expected_output: VolumeTarget {
                    index: 4,
                    serial: Some(91)
                },
                ..
            }
        ));

        let mut stale = status(&a, 2, [0.; 10]);
        stale.target.as_mut().unwrap().serial = 92;
        reply(&mut a, &events, start, Response::Playback(stale));
        assert_ne!(a.editor.snapshot.playback.phase, "Running");
        assert!(a.playback_ui.error.is_some());
        assert!(matches!(requests.recv().unwrap(), Request::Snapshot));
    }

    #[test]
    fn wrong_update_ack_preserves_old_audio_and_draft_then_allows_explicit_retry() {
        let (mut a, requests, events, _state) = app();
        a.editor.snapshot.playback = status(&a, 1, [0.; 10]);
        a.editor.snapshot.profiles[0]
            .devices
            .get_mut("headset")
            .unwrap()
            .eq[4] = 6.;
        a.editor.draft = Some(a.editor.snapshot.profiles[0].clone());
        let draft = a.editor.draft.clone();
        a.request_playback_eq();
        let update = requests.recv().unwrap();
        assert!(matches!(
            update,
            Request::UpdatePlaybackEq {
                expected_revision: 2,
                ..
            }
        ));
        let wrong = status(&a, 99, [6.; 10]);
        reply(&mut a, &events, update, Response::Playback(wrong));
        assert_eq!(
            a.editor.snapshot.playback.owner.as_ref().unwrap().revision,
            1
        );
        assert_eq!(a.editor.snapshot.playback.gains, [0.; 10]);
        assert_eq!(a.editor.draft, draft);
        assert!(a.playback_ui.error.is_some());
        assert!(matches!(requests.recv().unwrap(), Request::Snapshot));
        // A read-only refresh clears ordinary pending work, never retries Update.
        let snapshot = a.editor.snapshot.clone();
        reply(
            &mut a,
            &events,
            Request::Snapshot,
            Response::Snapshot(Box::new(snapshot)),
        );
        a.request_playback_eq();
        let retry = requests.recv().unwrap();
        let valid = status(&a, 2, [0., 0., 0., 0., 6., 0., 0., 0., 0., 0.]);
        reply(&mut a, &events, retry, Response::Playback(valid));
        assert_eq!(
            a.editor.snapshot.playback.owner.as_ref().unwrap().revision,
            2
        );
        assert_eq!(
            a.editor.snapshot.playback.output,
            "logilux_headphones_fixture"
        );
        assert!(a.playback_ui.error.is_none());
        assert!(a.notice.is_none());
        assert!(a.playback_summary().contains("revision 2"));
    }
    #[test]
    fn stop_during_start_ignores_late_start_reply_and_preserves_dirty_draft() {
        let (mut a, requests, events, _state) = app();
        a.request_playback_eq();
        let start = requests.recv().unwrap();
        a.editor.dirty = true;
        a.stop_playback_eq();
        let stop = requests.recv().unwrap();
        assert!(matches!(stop, Request::StopPlaybackEq));
        let running = status(&a, 2, [0.; 10]);
        reply(&mut a, &events, start, Response::Playback(running));
        assert!(a.playback_ui.pending.is_some());
        a.stop_playback_eq();
        assert!(
            requests.try_recv().is_err(),
            "duplicate Stop must not queue"
        );
        reply(
            &mut a,
            &events,
            stop,
            Response::Playback(PlaybackStatus {
                phase: "Failed".into(),
                error: Some("Cleanup pending".into()),
                ..Default::default()
            }),
        );
        assert!(a.playback_ui.pending.is_none());
        assert!(a.playback_stop_visible());
        a.stop_playback_eq();
        let retry = requests.recv().unwrap();
        reply(
            &mut a,
            &events,
            retry,
            Response::Playback(PlaybackStatus {
                phase: "Stopped".into(),
                ..Default::default()
            }),
        );
        assert!(!a.playback_stop_visible());
        assert!(a.editor.dirty);
    }
    #[test]
    fn stop_during_cleanup_accepts_the_original_runtime_error() {
        let (mut a, requests, events, _state) = app();
        let cause = "Playback output check timed out";
        let mut active = status(&a, 2, [0.; 10]);
        active.phase = "Stopping".into();
        active.error = Some(cause.into());
        a.editor.snapshot.playback = active.clone();
        a.stop_playback_eq();
        let stop = requests.recv().unwrap();
        assert!(matches!(stop, Request::StopPlaybackEq));
        active.phase = "Stopped".into();
        reply(&mut a, &events, stop, Response::Playback(active));
        assert!(a.playback_ui.error.is_none());
        assert_eq!(a.notice, Some((cause.into(), true)));
        assert_eq!(a.editor.snapshot.playback.error.as_deref(), Some(cause));
        assert!(matches!(a.playback_intent(), Ok(Pending::Start { .. })));
        assert!(requests.try_recv().is_err());
    }

    #[test]
    fn playback_rejects_missing_output_feedback_microphones_and_other_running_owner() {
        let (mut a, requests, _, _state) = app();
        let own_output = a.editor.snapshot.audio[0].clone();
        a.editor.snapshot.audio.clear();
        a.playback_ui.target.clear();
        a.request_playback_eq();
        assert!(requests.try_recv().is_err());
        a.playback_ui.target = "logilux_headphones_feedback".into();
        a.editor.snapshot.audio.push(crate::audio::AudioSink {
            name: a.playback_ui.target.clone(),
            description: String::new(),
            volume: 60,
            muted: false,
            device_id: Some("headset".into()),
            playback_error: None,
            volume_target: None,
        });
        a.request_playback_eq();
        assert!(requests.try_recv().is_err());
        a.editor.snapshot.audio.push(own_output);
        a.playback_ui.target = "physical-output".into();
        a.editor.snapshot.devices[0].kind = "MICROPHONE".into();
        a.request_playback_eq();
        assert!(requests.try_recv().is_err());
        a.editor.snapshot.devices[0].kind = "HEADSET".into();
        a.editor.snapshot.playback = status(&a, 2, [0.; 10]);
        a.editor.snapshot.playback.owner.as_mut().unwrap().device_id = "other".into();
        a.request_playback_eq();
        assert!(requests.try_recv().is_err());
    }
    #[test]
    fn playback_presets_and_legacy_route_use_headphones_without_touching_microphone_settings() {
        let (mut a, requests, _, _state) = app();
        let voice = a.editor.draft.as_ref().unwrap().devices["headset"]
            .voice
            .clone();
        a.open_device("headset".into(), presentation::Section::SoftwareEq);
        assert!(a.tab == DeviceTab::Acoustics);
        assert!(a.headphone_mode == headphones::Mode::Playback);
        assert!(a.apply_playback_preset(1));
        assert_eq!(
            a.editor.draft.as_ref().unwrap().devices["headset"].eq,
            [4., 3., 2., 1., 0., 0., 0., 0., 0., 0.]
        );
        assert_eq!(
            a.editor.draft.as_ref().unwrap().devices["headset"].voice,
            voice
        );
        assert!(a.editor.dirty);
        assert!(requests.try_recv().is_err());
        a.editor.snapshot.devices[0].kind = "MICROPHONE".into();
        let before = a.editor.draft.clone();
        assert!(!a.apply_playback_preset(2));
        assert_eq!(a.editor.draft, before);
        a.open_device("headset".into(), presentation::Section::SoftwareEq);
        assert!(a.tab == DeviceTab::Microphone);
        assert!(
            !presentation::sections(&a.editor.snapshot.devices[0], &a.editor.snapshot)
                .contains(&presentation::Section::Headphones)
        );
        assert!(
            !presentation::search_commands(&a.editor.snapshot, "software equalizer")
                .iter()
                .any(|command| matches!(
                    command.destination,
                    presentation::Destination::Device {
                        section: presentation::Section::SoftwareEq,
                        ..
                    }
                ))
        );
    }
    #[test]
    fn hardware_apply_history_survives_draft_edits_without_becoming_revision_proof() {
        let (mut a, requests, events, _state) = app();
        let id = a.editor.draft.as_ref().unwrap().id;
        let key = (id, "headset".to_owned());
        a.pending_apply.insert(key.clone());
        reply(
            &mut a,
            &events,
            Request::ApplyDevice {
                profile_id: id,
                device_id: "headset".into(),
                expected_revision: 1,
                camera_connection: None,
            },
            Response::Applied(crate::protocol::AppliedDevice {
                profile_id: id,
                revision: 1,
                report: crate::devices::ApplyReport {
                    device_id: "headset".into(),
                    applied: vec!["Sidetone readback verified".into()],
                    unavailable: vec![],
                    errors: vec!["Onboard EQ mismatch".into()],
                },
            }),
        );
        assert_eq!(a.last_apply[&key].errors, ["Onboard EQ mismatch"]);
        assert!(a.pending_apply.contains(&key));
        a.editor
            .draft
            .as_mut()
            .unwrap()
            .devices
            .get_mut("headset")
            .unwrap()
            .eq[4] = 6.;
        a.editor.dirty = true;
        assert_eq!(a.last_apply[&key].errors, ["Onboard EQ mismatch"]);
        assert!(matches!(requests.recv().unwrap(), Request::Snapshot));
        assert!(requests.try_recv().is_err());
    }
    #[test]
    fn failed_or_closed_queue_never_leaves_false_pending_playback() {
        let (mut a, requests, events, _state) = app();
        a.request_playback_eq();
        let request = requests.recv().unwrap();
        events
            .send(worker::Event::Reply {
                request: Some(request),
                result: Err("Start failed".to_owned().into()),
            })
            .unwrap();
        a.receive();
        assert!(a.playback_ui.pending.is_none());
        assert!(a.playback_ui.error.is_some());
        a.request_playback_eq();
        assert!(matches!(
            requests.recv().unwrap(),
            Request::StartPlaybackEq { .. }
        ));
        drop(requests);
        a.stop_playback_eq();
        assert!(!a.playback_ui.pending.as_ref().is_some_and(|p| p.stopping()));
    }
}
