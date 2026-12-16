use super::*;
use crate::protocol::MacroTextAccess;
use std::time::{Duration, Instant};

const MACRO_START_DELAY: Duration = Duration::from_secs(3);

pub(super) struct ScheduledMacro {
    id: uuid::Uuid,
    revision: u64,
    profile: Option<uuid::Uuid>,
    start_at: Instant,
    read_finished_late: bool,
}

impl App {
    fn can_schedule_macro(&self, draft: &MacroDefinition) -> bool {
        !self.macro_dirty
            && self.connected
            && self.foreground_idle()
            && self.macro_recording.is_none()
            && self.editor.snapshot.button_macros.is_empty()
            && crate::macros::manual_playback_limit(draft, &self.editor.snapshot.macro_text_access)
                .is_none()
            && self
                .editor
                .snapshot
                .macros
                .iter()
                .any(|saved| saved.id == draft.id && saved.revision == draft.revision)
    }

    fn schedule_macro(&mut self, draft: &MacroDefinition, now: Instant) {
        if self.scheduled_macro.is_none() && self.can_schedule_macro(draft) {
            self.scheduled_macro = Some(ScheduledMacro {
                id: draft.id,
                revision: draft.revision,
                profile: self.editor.snapshot.selected,
                start_at: now + MACRO_START_DELAY,
                read_finished_late: false,
            });
        }
    }

    pub(super) fn macro_device_read_completed(&mut self, completed_at: Instant) {
        if let Some(scheduled) = &mut self.scheduled_macro {
            scheduled.read_finished_late = completed_at > scheduled.start_at;
        }
    }

    pub(super) fn advance_macro_run(
        &mut self,
        now: Instant,
        focused: Option<bool>,
        closing: bool,
    ) -> Option<Duration> {
        let scheduled = self.scheduled_macro.take()?;
        if closing {
            return None;
        }
        if self.page != Page::Macros
            || self.editor.snapshot.selected != scheduled.profile
            || !self.macro_draft.as_ref().is_some_and(|draft| {
                draft.id == scheduled.id
                    && draft.revision == scheduled.revision
                    && self.can_schedule_macro(draft)
            })
        {
            self.notice = Some((
                "Macro start canceled. Review the saved macro before running it.".into(),
                true,
            ));
            return None;
        }
        if now < scheduled.start_at {
            let remaining = scheduled.start_at - now;
            self.scheduled_macro = Some(scheduled);
            return Some(remaining.min(Duration::from_secs(1)));
        }
        if self.automatic.in_flight() || scheduled.read_finished_late {
            self.notice = Some((
                "Macro start canceled. A device read was still running. Try again when it finishes."
                    .into(),
                true,
            ));
        } else if focused == Some(false) {
            self.send(Request::RunMacro {
                id: scheduled.id,
                expected_revision: Some(scheduled.revision),
            });
        } else {
            self.notice = Some((
                "Macro start canceled. Switch to the target app before the countdown ends.".into(),
                true,
            ));
        }
        None
    }

    pub(super) fn macro_sidebar(&mut self, ui: &mut egui::Ui) {
        egui::Panel::left("macro_list")
            .exact_size(300.)
            .resizable(false)
            .frame(
                egui::Frame::new()
                    .fill(CHROME)
                    .stroke(egui::Stroke::new(1., LINE))
                    .inner_margin(14),
            )
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label(title("Macros", 18.));
                    if ui
                        .add_enabled(self.macro_recording.is_none(), widgets::primary("+ New"))
                        .clicked()
                    {
                        if self.macro_dirty {
                            self.notice =
                                Some(("Save or discard the current macro first.".into(), true));
                        } else {
                            self.macro_draft = Some(MacroDefinition::new("New macro"));
                            self.macro_dirty = true;
                        }
                    }
                });
                ui.add_space(12.);
                egui::ScrollArea::vertical()
                    .max_height((ui.available_height() - 110.).max(80.))
                    .show(ui, |ui| {
                        for m in self.editor.snapshot.macros.clone() {
                            if ui
                                .add_enabled(
                                    self.macro_recording.is_none(),
                                    egui::Button::new(format!(
                                        "{} · {} steps",
                                        m.name,
                                        m.steps.len()
                                    ))
                                    .min_size(egui::vec2(ui.available_width(), 40.))
                                    .selected(
                                        self.macro_draft.as_ref().is_some_and(|d| d.id == m.id),
                                    )
                                    .stroke(egui::Stroke::NONE),
                                )
                                .clicked()
                            {
                                self.navigate(presentation::Destination::Macro { id: m.id });
                            }
                        }
                    });
                ui.with_layout(egui::Layout::bottom_up(egui::Align::LEFT), |ui| {
                    ui.label(
                        RichText::new(
                            "Key playback uses /dev/uinput. Record captures keys in this window.",
                        )
                        .small()
                        .color(MUTED),
                    );
                });
            });
    }
    pub(super) fn macro_footer(&mut self, ui: &mut egui::Ui) {
        if self.page != Page::Macros || self.macro_draft.is_none() {
            return;
        }
        egui::Panel::bottom("macro_dock")
            .exact_size(76.)
            .resizable(false)
            .frame(egui::Frame::new().fill(BASE).inner_margin(12))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.add_space(((ui.available_width() - 430.) / 2.).max(0.));
                    egui::Frame::new()
                        .fill(FLOAT)
                        .stroke(egui::Stroke::new(1., LINE_STRONG))
                        .corner_radius(14)
                        .inner_margin(egui::Margin::symmetric(16, 10))
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                ui.label(if self.macro_dirty {
                                    "● Unsaved macro edits"
                                } else {
                                    "No unsaved edits"
                                });
                                if ui
                                    .add_enabled(
                                        self.pending == 0 && self.macro_recording.is_none(),
                                        egui::Button::new("Discard"),
                                    )
                                    .clicked()
                                {
                                    self.discard_macro();
                                }
                                if widgets::action(ui, self.can_save_macro(), "Save macro")
                                    .clicked()
                                {
                                    self.save_macro();
                                }
                            });
                        });
                });
            });
    }
    fn macro_text_permission(&mut self, ui: &mut egui::Ui) {
        let access = &self.editor.snapshot.macro_text_access;
        let has_text = self
            .macro_draft
            .as_ref()
            .is_some_and(crate::macros::has_text)
            || self
                .editor
                .snapshot
                .macros
                .iter()
                .any(crate::macros::has_text);
        let (message, action, request, color) = match access {
            MacroTextAccess::NeedsPermission if has_text => (
                "Wayland asks for keyboard access before Logilux can type text.",
                "Allow text playback",
                Request::AuthorizeMacroText,
                MUTED,
            ),
            MacroTextAccess::AwaitingPermission => (
                "Respond to the desktop’s keyboard access prompt.",
                "Cancel permission request",
                Request::RevokeMacroText,
                CAUTION,
            ),
            MacroTextAccess::Ready => (
                "The desktop has granted keyboard access for text macros.",
                "Remove keyboard access",
                Request::RevokeMacroText,
                MUTED,
            ),
            MacroTextAccess::Failed(error) if has_text => (
                error.as_str(),
                "Allow text playback",
                Request::AuthorizeMacroText,
                CAUTION,
            ),
            _ => return,
        };
        let clicked = ui
            .horizontal_wrapped(|ui| {
                ui.label(RichText::new(message).color(color));
                ui.add_enabled(
                    self.connected && self.pending == 0,
                    egui::Button::new(action),
                )
                .clicked()
            })
            .inner;
        if clicked {
            self.scheduled_macro = None;
            self.send(request);
        }
        ui.add_space(8.);
    }

    pub(super) fn macro_editor(&mut self, ui: &mut egui::Ui) {
        if self.macro_recording.is_none() {
            self.macro_text_permission(ui);
        }
        let Some(mut d) = self.macro_draft.clone() else {
            ui.heading("Build your first macro");
            ui.label("Create a named key sequence with explicit timing and playback mode.");
            return;
        };
        if let Some(recording) = &self.macro_recording {
            ui.heading(&d.name);
            ui.colored_label(CAUTION, "Recording keyboard input");
            ui.label("Type in this window. F11 finishes the recording and F12 discards it.");
            ui.label(format!("{} steps captured", recording.step_count()));
            ui.horizontal_wrapped(|ui| {
                if ui.button("Finish recording").clicked() {
                    self.finish_macro_recording();
                }
                if ui.button("Cancel recording").clicked() {
                    self.cancel_macro_recording();
                }
            });
            return;
        }
        let before = d.clone();
        ui.horizontal_wrapped(|ui| {
            ui.label(title(&d.name, 24.));
            if ui
                .add_enabled(self.pending == 0, egui::Button::new("Record"))
                .on_hover_text("Capture keys while this window is focused.")
                .clicked()
            {
                self.start_macro_recording(ui.ctx());
            }
            if self.scheduled_macro.is_some() && ui.button("Cancel start").clicked() {
                self.scheduled_macro = None;
            }
            if ui.button("Stop playback").clicked() {
                self.scheduled_macro = None;
                self.send(Request::CancelMacro);
            }
            if ui
                .add_enabled(
                    self.scheduled_macro.is_none() && self.can_schedule_macro(&d),
                    egui::Button::new("Run saved macro"),
                )
                .on_hover_text("Switch to the target app during the three-second countdown.")
                .clicked()
            {
                self.schedule_macro(&d, Instant::now());
                ui.ctx().request_repaint();
            }
            if ui.button(RichText::new("Delete").color(DANGER)).clicked() {
                self.delete_macro = Some(d.id);
            }
        });
        if let Some(scheduled) = &self.scheduled_macro {
            let millis = scheduled
                .start_at
                .saturating_duration_since(Instant::now())
                .as_millis();
            ui.colored_label(
                CAUTION,
                format!(
                    "Switch to the target app. Starting in {} s.",
                    millis.div_ceil(1000).max(1)
                ),
            );
        } else if !self.editor.snapshot.button_macros.is_empty() {
            ui.label(
                RichText::new("Stop the armed button macro before running a macro manually.")
                    .color(MUTED),
            );
        } else if let Some(reason) =
            crate::macros::manual_playback_limit(&d, &self.editor.snapshot.macro_text_access)
        {
            ui.label(RichText::new(reason).color(MUTED));
        } else if let Some(s) = &self.editor.snapshot.macro_status {
            ui.label(RichText::new(s).color(MUTED));
        }
        ui.add_space(12.);
        card().show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(label("NAME"));
            ui.add(egui::TextEdit::singleline(&mut d.name).desired_width(f32::INFINITY));
            ui.label(label("REPEAT"));
            let name = match d.mode {
                RepeatMode::Once => "No repeat",
                RepeatMode::Count(_) => "Repeat count",
                RepeatMode::Toggle => "Until stopped",
                RepeatMode::WhileHeld => "While held",
            };
            egui::ComboBox::from_id_salt("macro_mode")
                .selected_text(name)
                .show_ui(ui, |ui| {
                    ui.selectable_value(&mut d.mode, RepeatMode::Once, "No repeat");
                    if ui
                        .selectable_label(matches!(d.mode, RepeatMode::Count(_)), "Repeat count")
                        .clicked()
                    {
                        d.mode = RepeatMode::Count(3);
                    }
                    ui.selectable_value(&mut d.mode, RepeatMode::Toggle, "Until stopped");
                    ui.selectable_value(&mut d.mode, RepeatMode::WhileHeld, "While held");
                });
            if let RepeatMode::Count(c) = &mut d.mode {
                ui.add(egui::DragValue::new(c).range(1..=1000).prefix("Cycles "));
            }
        });
        ui.add_space(16.);
        card().show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(label("STEPS"));
            let mut remove = None;
            let mut move_up = None;
            for (i, step) in d.steps.iter_mut().enumerate() {
                let text_id = ui.make_persistent_id(("macro_text", d.id, i));
                ui.push_id(i, |ui| {
                    ui.horizontal_wrapped(|ui| {
                        ui.label(mono(format!("{:02}", i + 1), 11.5));
                        match step {
                            MacroStep::KeyDown(code) => {
                                ui.label("Press key");
                                ui.add(egui::DragValue::new(code).range(1..=767));
                            }
                            MacroStep::KeyUp(code) => {
                                ui.label("Release key");
                                ui.add(egui::DragValue::new(code).range(1..=767));
                            }
                            MacroStep::Delay(ms) => {
                                ui.label("Wait");
                                ui.add(egui::DragValue::new(ms).range(0..=60000).suffix(" ms"));
                            }
                            MacroStep::Text(text) => {
                                ui.label("Text");
                                ui.add(
                                    egui::TextEdit::multiline(text)
                                        .id(text_id)
                                        .desired_width(260.)
                                        .desired_rows(2)
                                        .hint_text("Text to type"),
                                );
                            }
                        }
                        if i > 0 && ui.small_button("↑").clicked() {
                            move_up = Some(i);
                        }
                        if ui.small_button("×").clicked() {
                            remove = Some(i);
                        }
                    });
                    ui.separator();
                });
            }
            if let Some(i) = remove {
                d.steps.remove(i);
            } else if let Some(i) = move_up {
                d.steps.swap(i, i - 1);
            }
            ui.horizontal_wrapped(|ui| {
                ui.add(
                    egui::DragValue::new(&mut self.key_code)
                        .range(1..=767)
                        .prefix("Key code "),
                );
                if ui.button("+ Press and release").clicked() {
                    d.steps.extend([
                        MacroStep::KeyDown(self.key_code),
                        MacroStep::Delay(50),
                        MacroStep::KeyUp(self.key_code),
                    ]);
                }
                if ui.button("+ Delay").clicked() {
                    d.steps.push(MacroStep::Delay(100));
                }
                if ui.button("+ Text").clicked() {
                    d.steps.push(MacroStep::Text(String::new()));
                }
            });
            ui.label(
                RichText::new("57 = Space · 30 = A · 29 = Left Ctrl")
                    .small()
                    .color(MUTED),
            );
        });
        if d != before {
            self.macro_dirty = true;
        }
        self.macro_draft = Some(d);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn playback_app() -> (
        tempfile::TempDir,
        App,
        std::sync::mpsc::Receiver<Request>,
        std::sync::mpsc::Sender<worker::Event>,
        MacroDefinition,
    ) {
        let state = tempfile::tempdir().unwrap();
        let (sender, requests) = std::sync::mpsc::channel();
        let (replies, events) = std::sync::mpsc::channel();
        let mut app = App::new(state.path().into(), sender, events);
        let mut definition = MacroDefinition::new("Saved macro");
        definition.revision = 3;
        definition.steps = vec![MacroStep::KeyDown(30), MacroStep::KeyUp(30)];
        app.page = Page::Macros;
        app.connected = true;
        app.macro_draft = Some(definition.clone());
        app.editor.snapshot.macros.push(definition.clone());
        (state, app, requests, replies, definition)
    }

    #[test]
    fn countdown_waits_and_sends_only_one_run_with_the_saved_revision() {
        let (_state, mut app, requests, _replies, definition) = playback_app();
        let start = Instant::now();
        app.schedule_macro(&definition, start);
        assert_eq!(
            app.advance_macro_run(start, Some(true), false),
            Some(Duration::from_secs(1))
        );
        assert!(
            app.advance_macro_run(start + Duration::from_secs(2), Some(false), false)
                .is_some()
        );
        assert!(requests.try_recv().is_err());
        assert_eq!(
            app.advance_macro_run(start + MACRO_START_DELAY, Some(false), false),
            None
        );
        assert!(
            matches!(requests.try_recv().unwrap(), Request::RunMacro { id, expected_revision: Some(3) } if id == definition.id)
        );
        app.advance_macro_run(start + MACRO_START_DELAY, Some(false), false);
        assert!(requests.try_recv().is_err());
    }

    fn add_camera_to_read(app: &mut App) -> String {
        let device = crate::devices::Device {
            id: "qa-camera".into(),
            model_id: "streamcam".into(),
            name: "Synthetic StreamCam".into(),
            kind: "CAMERA".into(),
            usb_id: "046d:0893".into(),
            hid_path: None,
            capabilities: Vec::new(),
            status: String::new(),
            battery: None,
            hidpp: None,
        };
        app.editor.snapshot.devices.push(device.clone());
        app.readings.observe(
            &Response::Snapshot(Box::new(app.editor.snapshot.clone())),
            std::time::SystemTime::now(),
        );
        device.id
    }

    #[test]
    fn automatic_device_reads_resume_after_the_macro_countdown() {
        let (_state, mut app, requests, _replies, definition) = playback_app();
        let camera = add_camera_to_read(&mut app);
        let ctx = egui::Context::default();
        let start = Instant::now();
        app.schedule_macro(&definition, start);
        app.automatic_reads(&ctx);
        assert!(requests.try_recv().is_err());
        assert_eq!(
            app.advance_macro_run(start, Some(true), false),
            Some(Duration::from_secs(1))
        );

        app.advance_macro_run(start + MACRO_START_DELAY, Some(true), false);
        app.automatic_reads(&ctx);
        assert!(matches!(
            requests.try_recv().unwrap(),
            Request::AutomaticReadDevice { device_id, .. } if device_id == camera
        ));
    }

    #[test]
    fn countdown_accepts_an_existing_device_read_and_requires_it_to_finish_by_start() {
        let early = Duration::from_secs(2);
        let late = Duration::from_secs(4);
        for completion in [Some(early), None, Some(late)] {
            let (_state, mut app, requests, replies, definition) = playback_app();
            let camera = add_camera_to_read(&mut app);
            app.automatic_reads(&egui::Context::default());
            let Request::AutomaticReadDevice {
                device_id,
                connection_epoch,
            } = requests.try_recv().unwrap()
            else {
                panic!("expected an automatic camera read");
            };
            assert_eq!(device_id, camera);
            let start = Instant::now();
            app.schedule_macro(&definition, start);
            assert_eq!(
                app.advance_macro_run(start, Some(true), false),
                Some(Duration::from_secs(1))
            );
            assert!(requests.try_recv().is_err());

            let complete_read = |app: &mut App, elapsed| {
                replies
                    .send(worker::Event::AutomaticReadReply {
                        device_id: device_id.clone(),
                        connection_epoch,
                        completed_at: start + elapsed,
                        result: Ok(Response::CameraControls {
                            device_id: device_id.clone(),
                            connection: "camera-connection".into(),
                            controls: Vec::new(),
                        }),
                    })
                    .unwrap();
                app.receive();
            };
            if let Some(elapsed) = completion {
                complete_read(&mut app, elapsed);
            }
            assert_eq!(
                app.advance_macro_run(start + late, Some(false), false),
                None
            );
            if completion == Some(early) {
                assert!(
                    matches!(requests.try_recv().unwrap(), Request::RunMacro { id, expected_revision: Some(3) } if id == definition.id)
                );
            } else {
                assert!(requests.try_recv().is_err());
                assert!(app.notice.as_ref().unwrap().0.contains("device read"));
                if completion.is_none() {
                    complete_read(&mut app, late);
                }
            }
            app.advance_macro_run(start + MACRO_START_DELAY * 2, Some(false), false);
            assert!(requests.try_recv().is_err());
        }
    }

    #[test]
    fn focused_or_unknown_window_cannot_start_macro_playback() {
        for focus in [Some(true), None] {
            let (_state, mut app, requests, _replies, definition) = playback_app();
            let start = Instant::now();
            app.schedule_macro(&definition, start);
            app.advance_macro_run(start + MACRO_START_DELAY, focus, false);
            assert!(requests.try_recv().is_err());
            assert!(app.scheduled_macro.is_none());
            assert!(app.notice.unwrap().0.contains("Switch to the target app"));
        }
    }

    #[test]
    fn changed_revision_profile_or_closed_window_cancels_the_countdown() {
        for change in 0..3 {
            let (_state, mut app, requests, _replies, definition) = playback_app();
            let start = Instant::now();
            app.schedule_macro(&definition, start);
            match change {
                0 => app.editor.snapshot.macros[0].revision += 1,
                1 => app.editor.snapshot.selected = Some(uuid::Uuid::new_v4()),
                _ => {}
            }
            app.advance_macro_run(start + MACRO_START_DELAY, Some(false), change == 2);
            assert!(requests.try_recv().is_err());
            assert!(app.scheduled_macro.is_none());
        }
    }
}
