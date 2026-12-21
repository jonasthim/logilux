use super::*;
use presentation::{Destination, Section, Support};
use widgets::{Icon, badge, small_icon};
impl App {
    pub(super) fn new(
        state: PathBuf,
        tx: impl Into<worker::RequestSender>,
        rx: Receiver<worker::Event>,
    ) -> Self {
        let preferences = presentation::Preferences::load(&state).unwrap_or_default();
        let preview = camera_preview::State::new(&state);
        Self {
            window_startup_pending: true,
            x11_startup_map: None,
            editor: EditorState::default(),
            page: Page::Devices,
            tab: DeviceTab::Overview,
            tx: tx.into(),
            rx,
            pending: 0,
            snapshot_pending: 0,
            connected: false,
            upgrade: None,
            notice: None,
            new_profile: "Desktop".into(),
            macro_draft: None,
            macro_recording: None,
            scheduled_macro: None,
            macro_dirty: false,
            key_code: 57,
            assignment_draft: Default::default(),
            assignment_key_capture: None,
            captured_assignment_key: None,
            json_open: false,
            json_buffer: String::new(),
            json_export: false,
            json_draft_copy: false,
            support_report: None,
            delete_profile: None,
            delete_macro: None,
            dialog_focus: None,
            state_dir: state,
            audio_selection: String::new(),
            audio_volume: None,
            playback_ui: Default::default(),
            preview,
            camera_live: Default::default(),
            camera_editing: Default::default(),
            headphone_mode: Default::default(),
            microphone_selections: Default::default(),
            microphone_retry_input: None,
            microphone_poll_at: None,
            microphone_poll_pending: false,
            presets_voice: true,
            voice_panel: VoicePanel::Equalizer,
            voice_advanced: None,
            readings: Default::default(),
            firmware: Default::default(),
            pairing_inventory: Default::default(),
            pairing_read_visit: None,
            firmware_updates: Default::default(),
            firmware_check_pending: None,
            firmware_confirmation: None,
            pairing_confirmation: None,
            pairing_action_pending: None,
            pairing_poll_at: None,
            pairing_cancel_pending: None,
            onboard: Default::default(),
            onboard_shift_draft: None,
            onboard_confirmation: None,
            assignment_inventory: Default::default(),
            assignment_reporting: Default::default(),
            button_macro_picker: Default::default(),
            headset_mic: Default::default(),
            headset_mic_gain: None,
            wheel_inputs: Default::default(),
            wheel_pedal_curves: Default::default(),
            wheel_accessory: Default::default(),
            wheel_accessory_read_pending: false,
            wheel_pedal_curve_read_pending: false,
            wheel_pedal_notice: None,
            wheel_profile_draft: None,
            wheel_calibration_confirmation: None,
            wheel_profile_names: Default::default(),
            wheel_profile_name_draft: None,
            wheel_range_draft: None,
            wheel_pedal_draft: None,
            wheel_combined_pedals: Default::default(),
            wheel_combined_pedals_read_at: None,
            wheel_centering_draft: None,
            wheel_tuning_drafts: Default::default(),
            wheel_filter_draft: None,
            wheel_lighting_draft: None,
            wheel_lighting_slot_draft: None,
            automatic: Default::default(),
            topology_pending: false,
            device_access: Default::default(),
            portable_audio: Default::default(),
            preferences,
            last_device: None,
            pending_apply: Default::default(),
            last_apply: Default::default(),
            mic_start_pending: false,
            mic_stop_pending: false,
            notice_since: None,
            notice_key: None,
            close_requested: false,
            profile_switch: None,
            steam_picker: Default::default(),
            copy_save: None,
            palette_open: false,
            palette_focus: true,
            palette_query: String::new(),
            palette_index: 0,
            catalogue_models: presentation::catalogue(),
            catalogue_query: String::new(),
            catalogue_kind: None,
            catalogue_selected: None,
            pending_voice_preset: None,
        }
    }
    pub(super) fn voice_running(&self) -> bool {
        self.editor.snapshot.voice.running()
    }
    pub(super) fn stop_voice(&mut self) {
        self.send(Request::StopMicrophone);
    }
    pub(super) fn microphone_start_blocked(&self) -> bool {
        // The worker can finish a read-only poll before starting or
        // restarting the microphone. User operations and saves still wait.
        self.editor.dirty
            || self.mic_start_pending
            || self.pending > usize::from(self.automatic.in_flight())
    }
    pub(super) fn restart_voice(&mut self) {
        if self.microphone_start_blocked() {
            self.notice = Some((
                "Save the profile and wait for pending changes before restarting.".into(),
                true,
            ));
            return;
        }
        let Some(profile_id) = self.editor.draft.as_ref().map(|profile| profile.id) else {
            return;
        };
        let Some(device_id) = self.editor.selected_device.clone() else {
            return;
        };
        let Some(expected_revision) = self.microphone_saved_revision(profile_id, &device_id) else {
            self.notice = Some((
                "Save microphone settings for this device before restarting.".into(),
                true,
            ));
            return;
        };
        if !self.microphone_input_available() {
            self.notice = Some((
                "Choose an available raw microphone input before restarting.".into(),
                true,
            ));
            return;
        }
        if let Some(source) = self.microphone_input(&device_id) {
            self.send(Request::RestartMicrophone {
                source,
                profile_id,
                device_id,
                expected_revision,
            });
        }
    }
    pub(super) fn current_device(&self) -> Option<crate::devices::Device> {
        self.editor.selected_device.as_ref().and_then(|id| {
            self.editor
                .snapshot
                .devices
                .iter()
                .find(|d| &d.id == id)
                .cloned()
                .or_else(|| self.last_device.as_ref().filter(|d| &d.id == id).cloned())
        })
    }
    pub(super) fn open_device(&mut self, id: String, mut section: Section) {
        self.wheel_calibration_confirmation = None;
        self.wheel_combined_pedals = Default::default();
        self.wheel_combined_pedals_read_at = None;
        self.wheel_pedal_curves = Default::default();
        self.wheel_accessory = Default::default();
        if let Some(d) = self.editor.snapshot.devices.iter().find(|d| d.id == id) {
            self.last_device = Some(d.clone());
            if matches!(section, Section::Headphones | Section::SoftwareEq)
                && !playback::playback_owner(&d.kind)
            {
                section = if d.kind == "MICROPHONE" {
                    Section::Microphone
                } else {
                    Section::Overview
                };
                self.notice = Some((
                    "Playback EQ requires a headset, earbuds or speaker.".into(),
                    true,
                ));
            }
        }
        self.editor.selected_device = Some(id);
        self.page = Page::Device;
        if matches!(section, Section::Headphones | Section::SoftwareEq) {
            self.headphone_mode = headphones::Mode::Playback;
        }
        self.tab = match section {
            Section::Overview => DeviceTab::Overview,
            Section::Headphones => DeviceTab::Acoustics,
            Section::SoftwareEq => DeviceTab::Acoustics,
            Section::Microphone => DeviceTab::Microphone,
            Section::Sensitivity | Section::ReportRate => DeviceTab::Sensitivity,
            Section::Assignments => DeviceTab::Assignments,
            Section::Lighting => DeviceTab::Lighting,
            Section::Image => DeviceTab::Image,
            Section::Identity => DeviceTab::Identity,
        };
    }
    pub(super) fn navigate(&mut self, destination: Destination) {
        self.pairing_confirmation = None;
        self.firmware_confirmation = None;
        self.wheel_calibration_confirmation = None;
        self.wheel_combined_pedals = Default::default();
        self.wheel_combined_pedals_read_at = None;
        self.wheel_pedal_curves = Default::default();
        self.wheel_accessory = Default::default();
        self.onboard_confirmation = None;
        self.cancel_macro_recording();
        self.assignment_key_capture = None;
        match destination {
            Destination::Gear => self.page = Page::Devices,
            Destination::Profiles => self.page = Page::Profiles,
            Destination::Macros => self.page = Page::Macros,
            Destination::Presets => self.page = Page::Presets,
            Destination::Catalogue => self.page = Page::Catalogue,
            Destination::Settings => self.page = Page::Settings,
            Destination::Device { device_id, section } => self.open_device(device_id, section),
            Destination::VoicePreset {
                device_id,
                preset_id,
            } => {
                if self.voice_panel == VoicePanel::Character {
                    self.voice_panel = VoicePanel::Equalizer;
                }
                self.pending_voice_preset = Some(preset_id);
                self.open_device(device_id, Section::Microphone);
            }
            Destination::Macro { id } => {
                if self.macro_draft.as_ref().is_some_and(|m| m.id == id) {
                    self.page = Page::Macros;
                } else if self.macro_dirty {
                    self.notice = Some((
                        "Save or discard the current macro before switching.".into(),
                        true,
                    ));
                } else {
                    self.macro_draft = self
                        .editor
                        .snapshot
                        .macros
                        .iter()
                        .find(|m| m.id == id)
                        .cloned();
                    self.page = Page::Macros;
                }
            }
        }
    }
    pub(super) fn request_minimize(&mut self, ctx: &egui::Context) {
        self.cancel_macro_recording();
        self.preview.stop();
        ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(true));
    }
    pub(super) fn request_close(&mut self, ctx: &egui::Context) {
        self.cancel_macro_recording();
        self.preview.stop();
        if self.profile_switch.is_some() {
            return;
        }
        if self.editor.dirty || self.macro_dirty {
            self.close_requested = true;
        } else {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
    }
    pub(super) fn topbar(&mut self, ui: &mut egui::Ui) {
        egui::Panel::top("titlebar")
            .exact_size(TITLE_BAR)
            .resizable(false)
            .frame(
                egui::Frame::new()
                    .fill(CHROME)
                    .stroke(egui::Stroke::new(1., LINE)),
            )
            .show(ui, |ui| {
                let rect = ui.max_rect();
                let width = rect.width();
                let drag = ui.interact(
                    rect,
                    ui.scope_id().with("window_drag"),
                    egui::Sense::click_and_drag(),
                );
                if drag.drag_started() {
                    ui.ctx().send_viewport_cmd(egui::ViewportCommand::StartDrag);
                }
                if drag.double_clicked() {
                    let max = ui.ctx().input(|i| i.viewport().maximized.unwrap_or(false));
                    ui.ctx()
                        .send_viewport_cmd(egui::ViewportCommand::Maximized(!max));
                }
                ui.scope_builder(
                    egui::UiBuilder::new()
                        .max_rect(egui::Rect::from_min_size(
                            rect.min + egui::vec2(12., 6.),
                            egui::vec2(160., 36.),
                        ))
                        .layout(egui::Layout::left_to_right(egui::Align::Center)),
                    |ui| {
                        ui.add_sized(
                            [22., 22.],
                            egui::Image::from_bytes(
                                "bytes://logilux-logo.svg",
                                include_bytes!("../../assets/design/logo.svg"),
                            )
                            .fit_to_exact_size(egui::vec2(22., 22.)),
                        );
                        ui.label(title("Logilux", 13.));
                        if self.pending > 0 {
                            ui.spinner();
                        }
                    },
                );
                let profiles = self.editor.snapshot.profiles.clone();
                let name = self
                    .editor
                    .draft
                    .as_ref()
                    .map(|p| p.name.clone())
                    .unwrap_or_else(|| "Choose profile".into());
                let profile_width = if width < 1100. && self.playback_stop_visible() {
                    140.
                } else {
                    210.
                };
                ui.scope_builder(
                    egui::UiBuilder::new().max_rect(egui::Rect::from_min_size(
                        egui::pos2(rect.center().x - profile_width / 2., rect.top() + 6.),
                        egui::vec2(profile_width, 36.),
                    )),
                    |ui| {
                        let (_, choice) = widgets::profile_picker(
                            ui,
                            &name,
                            &profiles,
                            self.editor.draft.as_ref().map(|p| p.id),
                        );
                        if let Some(id) = choice {
                            self.switch_profile(id);
                        }
                    },
                );
                let window_rect = egui::Rect::from_min_size(
                    egui::pos2(rect.right() - 118., rect.top() + 6.),
                    egui::vec2(112., 36.),
                );
                ui.scope_builder(
                    egui::UiBuilder::new()
                        .max_rect(window_rect)
                        .layout(egui::Layout::left_to_right(egui::Align::Center)),
                    |ui| {
                        ui.spacing_mut().item_spacing.x = 3.;
                        if small_icon(ui, Icon::Minimize, "Minimize window").clicked() {
                            self.request_minimize(ui.ctx());
                        }
                        if small_icon(ui, Icon::Maximize, "Maximize or restore window").clicked() {
                            let max = ui.ctx().input(|i| i.viewport().maximized.unwrap_or(false));
                            ui.ctx()
                                .send_viewport_cmd(egui::ViewportCommand::Maximized(!max));
                        }
                        if small_icon(ui, Icon::Close, "Close window").clicked() {
                            self.request_close(ui.ctx());
                        }
                    },
                );
                let button_macro = !self.editor.snapshot.button_macros.is_empty();
                let button_restore = self.editor.snapshot.button_restore_pending;
                let firmware_install = self.firmware_install_active();
                let pairing = self
                    .editor
                    .snapshot
                    .pairing
                    .as_ref()
                    .filter(|progress| {
                        progress.phase.active()
                            && !matches!(
                                progress.phase,
                                crate::protocol::PairingPhase::Removing
                                    | crate::protocol::PairingPhase::Verifying
                            )
                    })
                    .map(|progress| {
                        (
                            progress.job_id,
                            progress.phase == crate::protocol::PairingPhase::Cancelling,
                        )
                    });
                let region_width = if width >= 1100. {
                    390.
                } else if button_macro || button_restore || pairing.is_some() || firmware_install {
                    290.
                } else if self.playback_stop_visible() {
                    260.
                } else {
                    220.
                };
                ui.scope_builder(
                    egui::UiBuilder::new()
                        .max_rect(egui::Rect::from_min_size(
                            egui::pos2(window_rect.left() - region_width - 10., rect.top() + 6.),
                            egui::vec2(region_width, 36.),
                        ))
                        .layout(egui::Layout::right_to_left(egui::Align::Center)),
                    |ui| {
                        let search = if width >= 1100. {
                            ui.button("Search  Ctrl K")
                        } else {
                            small_icon(ui, Icon::Search, "Search (Ctrl K)")
                        };
                        if search.clicked() {
                            self.palette_open = true;
                            self.palette_focus = true;
                            self.palette_query.clear();
                            self.palette_index = 0;
                        }
                        if width >= 1100.
                            && !self.playback_stop_visible()
                            && !button_macro
                            && !button_restore
                        {
                            ui.label(RichText::new("Service").small().color(MUTED));
                        }
                        let (dot, response) =
                            ui.allocate_exact_size(egui::vec2(10., 20.), egui::Sense::hover());
                        ui.painter().circle_filled(
                            dot.center(),
                            3.,
                            if self.connected { OK } else { CAUTION },
                        );
                        response.on_hover_text(if self.connected {
                            "Service connected"
                        } else {
                            "Service unavailable"
                        });
                        if firmware_install {
                            ui.label(RichText::new("Updating firmware").small().color(CAUTION));
                        }
                        if let Some((job_id, cancelling)) = pairing
                            && ui
                                .add_enabled(
                                    self.connected
                                        && self.pairing_cancel_pending != Some(job_id)
                                        && !cancelling,
                                    egui::Button::new(if cancelling {
                                        "Closing pairing"
                                    } else {
                                        "Stop pairing"
                                    }),
                                )
                                .clicked()
                        {
                            self.send(Request::PairingCancel { job_id });
                        }
                        if self.voice_running() || self.mic_start_pending || self.mic_stop_pending {
                            let label = if self.mic_stop_pending {
                                "Mic stopping"
                            } else if !self.voice_running() {
                                "Mic starting  Stop"
                            } else if !self.editor.snapshot.voice.in_place {
                                "Virtual mic  Stop"
                            } else if self.editor.snapshot.voice.phase == "Waiting for audio" {
                                "Mic ready  Stop"
                            } else if self.editor.snapshot.voice.phase
                                == crate::voice::MICROPHONE_ACTIVITY_UNKNOWN
                            {
                                "Mic status unknown  Stop"
                            } else {
                                "● Mic live  Stop"
                            };
                            if ui
                                .add_enabled(
                                    !self.mic_stop_pending,
                                    egui::Button::new(RichText::new(label).color(ACCENT)),
                                )
                                .on_hover_text("Stop microphone capture")
                                .clicked()
                            {
                                self.stop_voice();
                            }
                        }
                        if self.playback_stop_visible()
                            && ui
                                .add_enabled(
                                    !self
                                        .playback_ui
                                        .pending
                                        .as_ref()
                                        .is_some_and(playback::Pending::stopping),
                                    egui::Button::new(RichText::new("Stop EQ").color(ACCENT)),
                                )
                                .clicked()
                        {
                            self.stop_playback_eq();
                        }
                        if (button_macro || button_restore)
                            && ui
                                .add_enabled(
                                    self.button_restore_ready(),
                                    egui::Button::new(
                                        RichText::new(if button_macro {
                                            "Stop macro"
                                        } else {
                                            "Restore button"
                                        })
                                        .color(ACCENT),
                                    ),
                                )
                                .clicked()
                        {
                            self.send(Request::CancelMacro);
                        }
                    },
                );
            });
    }
    pub(super) fn sidebar(&mut self, ui: &mut egui::Ui) {
        egui::Panel::left("global_rail")
            .exact_size(RAIL)
            .resizable(false)
            .frame(
                egui::Frame::new()
                    .fill(CHROME)
                    .stroke(egui::Stroke::new(1., LINE))
                    .inner_margin(egui::Margin::symmetric(8, 10)),
            )
            .show(ui, |ui| {
                for (page, icon, name) in [
                    (Page::Devices, Icon::Home, "Gear"),
                    (Page::Profiles, Icon::Profiles, "Profiles"),
                    (Page::Macros, Icon::Macro, "Macros"),
                    (Page::Presets, Icon::Presets, "Presets"),
                    (Page::Catalogue, Icon::Community, "Catalogue"),
                ] {
                    let selected =
                        self.page == page || (page == Page::Devices && self.page == Page::Device);
                    let response = ui.add_sized(
                        [52., 56.],
                        egui::Button::new("")
                            .fill(if selected {
                                RAISED
                            } else {
                                egui::Color32::TRANSPARENT
                            })
                            .corner_radius(10)
                            .stroke(egui::Stroke::NONE),
                    );
                    response
                        .widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, name));
                    widgets::paint_icon(
                        ui.painter(),
                        response.rect.center() - egui::vec2(0., 8.),
                        icon,
                        if selected { ACCENT } else { MUTED },
                    );
                    ui.painter().text(
                        response.rect.center() + egui::vec2(0., 14.),
                        egui::Align2::CENTER_CENTER,
                        name,
                        egui::FontId::proportional(10.5),
                        if selected { TEXT } else { MUTED },
                    );
                    if response.on_hover_text(name).clicked() {
                        self.page = page;
                    }
                    ui.add_space(2.);
                }
                ui.with_layout(egui::Layout::bottom_up(egui::Align::Center), |ui| {
                    if widgets::icon_button(
                        ui,
                        Icon::Settings,
                        "Settings and diagnostics",
                        self.page == Page::Settings,
                    )
                    .clicked()
                    {
                        self.page = Page::Settings;
                    }
                    ui.label(RichText::new("Settings").size(10.5).color(MUTED));
                });
            });
    }
    pub(super) fn device_sidebar(&mut self, ui: &mut egui::Ui) {
        let Some(device) = self.current_device() else {
            return;
        };
        let connected = self
            .editor
            .snapshot
            .devices
            .iter()
            .any(|d| d.id == device.id);
        egui::Panel::left("device_sections")
            .exact_size(SIDE_PANE)
            .resizable(false)
            .frame(
                egui::Frame::new()
                    .fill(CHROME)
                    .stroke(egui::Stroke::new(1., LINE))
                    .inner_margin(14),
            )
            .show(ui, |ui| {
                if ui.button("‹  All gear").clicked() {
                    self.page = Page::Devices;
                }
                ui.add_space(12.);
                artwork::draw(ui, &device.kind, egui::vec2(ui.available_width(), 144.));
                ui.add_space(12.);
                ui.add(egui::Label::new(title(&device.name, 15.)).wrap());
                ui.label(
                    RichText::new(if !connected {
                        "Disconnected"
                    } else if device.usb_id == "046d:0b19" {
                        "Wired headset detected"
                    } else if device.kind == "HEADSET" {
                        "Receiver detected"
                    } else if device.hidpp.as_ref().is_some_and(|h| h.parent_id.is_some()) {
                        "Last-observed receiver unit"
                    } else {
                        "Device detected"
                    })
                    .small()
                    .color(if connected { MUTED } else { DANGER }),
                );
                ui.add_space(14.);
                for (index, section) in presentation::sections(&device, &self.editor.snapshot)
                    .into_iter()
                    .enumerate()
                {
                    let tab = match section {
                        Section::Overview => DeviceTab::Overview,
                        Section::Headphones => DeviceTab::Acoustics,
                        Section::Microphone => DeviceTab::Microphone,
                        Section::Sensitivity | Section::ReportRate => DeviceTab::Sensitivity,
                        Section::Assignments => DeviceTab::Assignments,
                        Section::Lighting => DeviceTab::Lighting,
                        Section::Image => DeviceTab::Image,
                        Section::Identity => DeviceTab::Identity,
                        Section::SoftwareEq => DeviceTab::Acoustics,
                    };
                    let chosen = self.tab == tab;
                    let response = ui.add_sized(
                        [ui.available_width(), 36.],
                        egui::Button::new("")
                            .fill(if chosen {
                                RAISED
                            } else {
                                egui::Color32::TRANSPARENT
                            })
                            .corner_radius(9)
                            .stroke(egui::Stroke::NONE),
                    );
                    response.widget_info(|| {
                        egui::WidgetInfo::labeled(
                            egui::Role::Button,
                            true,
                            section.label(&device.kind),
                        )
                    });
                    ui.painter().text(
                        response.rect.left_center() + egui::vec2(10., 0.),
                        egui::Align2::LEFT_CENTER,
                        format!("{:02}", index + 1),
                        egui::FontId::monospace(10.5),
                        if chosen { ACCENT } else { FAINT },
                    );
                    ui.painter().text(
                        response.rect.left_center() + egui::vec2(38., 0.),
                        egui::Align2::LEFT_CENTER,
                        section.label(&device.kind),
                        egui::FontId::proportional(13.),
                        if chosen { TEXT } else { MUTED },
                    );
                    if response.clicked() {
                        self.tab = tab;
                    }
                }
                ui.with_layout(egui::Layout::bottom_up(egui::Align::LEFT), |ui| {
                    badge(
                        ui,
                        presentation::device_support(
                            &device,
                            &self.readings,
                            &self.editor.snapshot,
                        ),
                    );
                    ui.label(label(format!("USB {}", device.usb_id.to_uppercase())));
                    ui.separator();
                });
            });
    }
    pub(super) fn home_footer(&mut self, ui: &mut egui::Ui) {
        if self.page != Page::Devices {
            return;
        }
        egui::Panel::bottom("home_status")
            .exact_size(92.)
            .resizable(false)
            .frame(egui::Frame::new().fill(BASE).inner_margin(egui::Margin {
                left: 32,
                right: 32,
                top: 8,
                bottom: 24,
            }))
            .show(ui, |ui| {
                egui::Frame::new()
                    .fill(CHROME)
                    .stroke(egui::Stroke::new(1., LINE))
                    .corner_radius(12)
                    .inner_margin(14)
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            if !self.connected {
                                ui.label("Profiles load when the service connects.");
                            } else if self.editor.snapshot.profiles.is_empty() {
                                ui.label("Create a profile to keep your device settings.");
                                if ui.add(widgets::primary("Create Desktop profile")).clicked() {
                                    self.new_profile = "Desktop".into();
                                    self.new_profile();
                                }
                            } else {
                                let name = self
                                    .editor
                                    .snapshot
                                    .active_profile()
                                    .and_then(|id| {
                                        self.editor.snapshot.profiles.iter().find(|p| p.id == id)
                                    })
                                    .map(|p| p.name.as_str())
                                    .unwrap_or("None");
                                ui.label(label("ACTIVE PROFILE"));
                                ui.add_sized(
                                    [160., 32.],
                                    egui::Label::new(title(name, 13.)).truncate(),
                                );
                                if ui.button("Manage").clicked() {
                                    self.page = Page::Profiles;
                                }
                            }
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    if ui.button("Diagnostics").clicked() {
                                        self.page = Page::Settings;
                                    }
                                    let text = if !self.connected {
                                        if self.upgrade.is_some() {
                                            "Service upgrade required"
                                        } else if self.notice.is_some() {
                                            "Service unavailable"
                                        } else {
                                            "Connecting to service…"
                                        }
                                    } else {
                                        self.editor
                                            .snapshot
                                            .diagnostics
                                            .first()
                                            .map(String::as_str)
                                            .unwrap_or("Service ready")
                                    };
                                    ui.add_sized(
                                        [(ui.available_width() - 12.).max(60.), 32.],
                                        egui::Label::new(RichText::new(text).small().color(
                                            if self.editor.snapshot.diagnostics.is_empty() {
                                                MUTED
                                            } else {
                                                CAUTION
                                            },
                                        ))
                                        .truncate(),
                                    );
                                },
                            );
                        });
                    });
            });
    }
    pub(super) fn device_dock_visible(&self) -> bool {
        if self.editor.draft.is_none() {
            return false;
        }
        if self.page == Page::Profiles {
            return true;
        }
        if self.page != Page::Device {
            return false;
        }
        if self.tab == DeviceTab::Microphone {
            return self.editor.dirty || self.microphone_restart_needed();
        }
        if self.playback_page() {
            return true;
        }
        // Keep camera controls stationary when a drag first makes the draft dirty.
        if self.tab == DeviceTab::Image
            || self.tab == DeviceTab::Lighting
                && self
                    .current_device()
                    .is_some_and(|device| device.kind == "ILLUMINATION_LIGHT")
        {
            return true;
        }
        if self.tab == DeviceTab::Assignments {
            return self.editor.dirty;
        }
        self.editor.dirty
            || self
                .editor
                .draft
                .as_ref()
                .zip(self.editor.selected_device.as_ref())
                .is_some_and(|(p, id)| self.pending_apply.contains(&(p.id, id.clone())))
    }
    pub(super) fn device_footer(&mut self, ui: &mut egui::Ui) {
        if !self.device_dock_visible() {
            return;
        }
        let Some(profile) = self.editor.draft.clone() else {
            return;
        };
        let device = self.current_device();
        let microphone = self.page == Page::Device && self.tab == DeviceTab::Microphone;
        let playback = self.playback_page();
        let pending = device
            .as_ref()
            .is_some_and(|d| self.pending_apply.contains(&(profile.id, d.id.clone())));
        egui::Panel::bottom("floating_dock_space")
            .exact_size(84.)
            .resizable(false)
            .frame(
                egui::Frame::new()
                    .fill(BASE)
                    .inner_margin(egui::Margin::symmetric(16, 12)),
            )
            .show(ui, |ui| {
                let width = ui.available_width().min(900.);
                let left = (ui.available_width() - width) / 2.;
                ui.add_space(0.);
                ui.horizontal(|ui| {
                    ui.add_space(left);
                    egui::Frame::new()
                        .fill(FLOAT)
                        .stroke(egui::Stroke::new(1., LINE_STRONG))
                        .corner_radius(14)
                        .inner_margin(egui::Margin::symmetric(16, 10))
                        .shadow(egui::epaint::Shadow {
                            offset: [0, 14],
                            blur: 36,
                            spread: 0,
                            color: egui::Color32::from_black_alpha(140),
                        })
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                let changes = presentation::draft_changes(
                                    self.editor
                                        .snapshot
                                        .profiles
                                        .iter()
                                        .find(|p| p.id == profile.id),
                                    &profile,
                                )
                                .max(1);
                                let text = if self.camera_live.restoring() { "Restoring camera…".into() }
                                else if self.camera_live.busy() { "Previewing camera change…".into() }
                                else if self.camera_live.has_history() && self.camera_live.error.is_none() { "Unsaved camera preview".into() }
                                else if self.editor.dirty {
                                    format!(
                                        "{changes} unsaved change{}",
                                        if changes == 1 { "" } else { "s" }
                                    )
                                } else if playback {
                                    self.playback_summary()
                                } else if microphone && self.microphone_changes_pending() {
                                    "Saved · restart to hear changes".into()
                                } else if microphone && self.microphone_restart_needed() {
                                    if device.as_ref().is_some_and(|device| {
                                        self.microphone_owned_by_another_device(&device.id)
                                    }) {
                                        "Switch microphone settings".into()
                                    } else {
                                        "Input changed · restart microphone".into()
                                    }
                                } else {
                                    format!(
                                        "Saved to {}{}",
                                        profile.name,
                                        if pending { "\nNot yet applied" } else { "" }
                                    )
                                };
                                ui.add_sized(
                                    [if width < 700. { 150. } else { 220. }, 32.],
                                    egui::Label::new(RichText::new(text).size(12.)).truncate(),
                                );
                                if (self.editor.dirty || self.camera_live.has_history())
                                    && ui
                                        .add_enabled(
                                            self.can_discard_profile(),
                                            egui::Button::new("Discard"),
                                        )
                                        .clicked()
                                {
                                    self.discard_profile();
                                }
                                if microphone
                                    && self.microphone_restart_needed()
                                    && !self.editor.dirty
                                {
                                    if widgets::action(
                                        ui,
                                        !self.microphone_start_blocked()
                                            && self.microphone_input_available()
                                            && device.as_ref().is_some_and(|device| {
                                                self.microphone_saved_revision(profile.id, &device.id).is_some()
                                            }),
                                        "Restart microphone",
                                    )
                                    .clicked()
                                    {
                                        self.restart_voice();
                                    }
                                } else {
                                    let can_save = self.can_save_profile(ui.ctx());
                                    let save = if self.page == Page::Device && self.tab == DeviceTab::Image {
                                        // A fixed style keeps Apply stationary as live replies settle.
                                        ui.add_enabled(can_save, widgets::primary("1  Save profile"))
                                    } else {
                                        widgets::action(ui, can_save, "1  Save profile")
                                    };
                                    if save.clicked() {
                                        self.save(ui.ctx());
                                    }
                                    if playback {
                                        let intent = self.playback_intent();
                                        let reason =
                                            intent.as_ref().err().cloned().unwrap_or_else(|| {
                                                "Use the saved profile revision.".into()
                                            });
                                        if ui
                                            .add_enabled(
                                                intent.is_ok(),
                                                widgets::primary(
                                                    match self.editor.snapshot.playback.phase.as_str() {
                                                        "Running" => "Update EQ",
                                                        "Recovering" => "Restoring EQ…",
                                                        _ => "Start EQ",
                                                    },
                                                ),
                                            )
                                            .on_hover_text(reason)
                                            .clicked()
                                        {
                                            self.request_playback_eq();
                                        }
                                        if pending
                                            && let Some(device) = device.as_ref().filter(|d| d.supports_centurion_read())
                                            && ui.add_enabled(self.hardware_apply_ready(&device.id), egui::Button::new("Apply hardware"))
                                                .on_hover_text("Apply saved sidetone, sleep and included onboard EQ settings to the headset.")
                                                .clicked()
                                        {
                                            self.apply_hardware(&device.id, profile.id, profile.revision);
                                        }
                                    } else if self.page == Page::Profiles {
                                        if ui
                                            .add_enabled(
                                                !self.editor.dirty
                                                    && profile.revision > 0
                                                    && self.pending == 0,
                                                egui::Button::new("Make active"),
                                            )
                                            .clicked()
                                        {
                                            self.send(Request::SelectProfile { id: profile.id });
                                        }
                                    } else if !microphone {
                                        let adapter =
                                            device.as_ref().is_some_and(|d| {
                                                presentation::device_support(
                                                    d,
                                                    &self.readings,
                                                    &self.editor.snapshot,
                                                ) != Support::Recognised
                                            }) && !matches!(self.tab, DeviceTab::Assignments);
                                        let allowed = adapter && device.as_ref().is_some_and(|d| {
                                            self.hardware_apply_ready(&d.id)
                                                && profile.devices.get(&d.id).is_some_and(|settings| {
                                                    !crate::devices::wheel::supported(d)
                                                        || settings.wheel_range.is_some()
                                                            && self.editor.snapshot.wheels.get(&d.id)
                                                                .is_some_and(|live| live.range_control.is_some())
                                                })
                                        });
                                        if ui
                                            .add_enabled(
                                                allowed,
                                                if allowed {
                                                    widgets::primary("2  Apply to device")
                                                } else {
                                                    egui::Button::new(if adapter {
                                                        "2  Apply to device"
                                                    } else {
                                                        "Apply needs an adapter"
                                                    })
                                                },
                                            )
                                            .clicked()
                                            && let Some(d) = &device
                                        {
                                            self.apply_hardware(&d.id, profile.id, profile.revision);
                                        }
                                    }
                                }
                            });
                        });
                });
            });
    }
    pub(super) fn toast(&mut self, ctx: &egui::Context) {
        let Some((message, error)) = self.notice.clone() else {
            self.notice_key = None;
            return;
        };
        if self.notice_key.as_ref() != Some(&(message.clone(), error)) {
            self.notice_key = Some((message.clone(), error));
            self.notice_since = Some(std::time::Instant::now());
        }
        if !error
            && self
                .notice_since
                .is_some_and(|t| t.elapsed() > std::time::Duration::from_secs(5))
        {
            self.notice = None;
            self.notice_key = None;
            return;
        }
        ctx.request_repaint_after(std::time::Duration::from_secs(1));
        egui::Area::new(egui::Id::unique("notice_toast"))
            .order(egui::Order::Foreground)
            .anchor(egui::Align2::RIGHT_BOTTOM, [-20., -92.])
            .show(ctx, |ui| {
                egui::Frame::new()
                    .fill(FLOAT)
                    .stroke(egui::Stroke::new(
                        1.,
                        if error { DANGER } else { LINE_STRONG },
                    ))
                    .corner_radius(14)
                    .inner_margin(12)
                    .shadow(egui::epaint::Shadow {
                        offset: [0, 14],
                        blur: 36,
                        spread: 0,
                        color: egui::Color32::from_black_alpha(140),
                    })
                    .show(ui, |ui| {
                        ui.set_max_width(340.);
                        ui.horizontal_top(|ui| {
                            ui.add(
                                egui::Label::new(
                                    RichText::new(&message).size(12.).color(if error {
                                        DANGER
                                    } else {
                                        TEXT
                                    }),
                                )
                                .wrap(),
                            );
                            if ui
                                .small_button("×")
                                .on_hover_text("Dismiss notice")
                                .clicked()
                            {
                                self.notice = None;
                            }
                        });
                    });
            });
    }
    pub(super) fn close_dialog(&mut self, ctx: &egui::Context) {
        if !self.close_requested {
            return;
        }
        egui::Modal::new(egui::Id::unique("close_drafts")).show(ctx, |ui| {
            ui.heading("Unsaved changes");
            ui.label("Keep editing to save your profile or macro changes.");
            ui.horizontal(|ui| {
                if ui.add(widgets::primary("Keep editing")).clicked() {
                    self.close_requested = false;
                }
                if ui
                    .add_enabled(
                        self.foreground_idle() || self.camera_live.busy(),
                        egui::Button::new("Discard and close"),
                    )
                    .clicked()
                {
                    self.begin_camera_restore(camera_live::AfterRestore::Close);
                }
            });
        });
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    fn app() -> (
        App,
        std::sync::mpsc::Receiver<Request>,
        std::sync::mpsc::Sender<worker::Event>,
        tempfile::TempDir,
    ) {
        let t = tempfile::tempdir().unwrap();
        let (tx, requests) = std::sync::mpsc::channel();
        let (events, rx) = std::sync::mpsc::channel();
        let mut app = App::new(t.path().into(), tx, rx);
        let mut p = Profile::new("Desktop").unwrap();
        p.revision = 1;
        p.devices
            .insert("headset".into(), DeviceSettings::default());
        app.editor.snapshot.profiles = vec![p.clone()];
        app.editor.snapshot.selected = Some(p.id);
        app.editor.draft = Some(p);
        app.editor.selected_device = Some("headset".into());
        app.editor
            .snapshot
            .audio_sources
            .push(crate::audio::AudioSource {
                name: "synthetic".into(),
                description: "Synthetic test".into(),
                monitor: false,
                processed: false,
                target: "node".into(),
                serial: None,
                association: None,
            });
        app.microphone_selections
            .insert("headset".into(), Some("synthetic".into()));
        app.editor.snapshot.voice.phase = "Processing".into();
        app.editor.snapshot.voice.input = "synthetic".into();
        app.editor.snapshot.voice.settings = Some(crate::voice::VoiceSettingsStatus {
            profile_id: app.editor.snapshot.selected.unwrap(),
            device_id: "headset".into(),
            revision: 1,
            update_pending: false,
            automatic_source_serial: None,
            selected_source_serial: None,
        });
        (app, requests, events, t)
    }

    fn set_microphone_update_pending(voice: &mut crate::voice::VoiceStatus, value: bool) {
        voice.settings.as_mut().unwrap().update_pending = value;
    }
    #[test]
    fn hardware_apply_requires_a_current_device_and_a_clean_draft() {
        let (mut app, _, _, _root) = app();
        app.editor.snapshot.devices.push(crate::devices::Device {
            id: "headset".into(),
            model_id: String::new(),
            name: "Fixture headset".into(),
            kind: "HEADSET".into(),
            usb_id: "046d:0af7".into(),
            hid_path: None,
            capabilities: Vec::new(),
            status: String::new(),
            battery: None,
            hidpp: None,
        });
        assert!(!app.hardware_apply_ready("headset"));
        app.connected = true;
        assert!(app.hardware_apply_ready("headset"));
        app.topology_pending = true;
        assert!(!app.hardware_apply_ready("headset"));
        app.topology_pending = false;
        app.pending = 1;
        assert!(!app.hardware_apply_ready("headset"));
        app.pending = 0;
        app.editor.dirty = true;
        assert!(!app.hardware_apply_ready("headset"));
        app.editor.dirty = false;
        assert!(app.hardware_apply_ready("headset"));
        app.editor.snapshot.devices.clear();
        assert!(!app.hardware_apply_ready("headset"));
    }

    #[test]
    fn g522_hardware_apply_accepts_each_verified_control() {
        let (mut app, _, events, _root) = app();
        let mut headset = camera_device("g522");
        headset.kind = "HEADSET".into();
        headset.usb_id = "046d:0b18".into();
        headset.hid_path = Some("/dev/hidraw77".into());
        let id = headset.id.clone();
        let mut snapshot = app.editor.snapshot.clone();
        snapshot.devices = vec![headset];
        events
            .send(worker::Event::Reply {
                request: None,
                result: Ok(Response::Snapshot(Box::new(snapshot))),
            })
            .unwrap();
        app.receive();
        app.connected = true;
        let eq = crate::model::OnboardParametricEq {
            slot: 0,
            bands: [crate::model::OnboardParametricBand {
                frequency_hz: 1000,
                gain_steps: 0,
                q_steps: 22,
            }; 10],
        };
        let slots = crate::devices::centurion::ParametricEqSlots {
            active: 0,
            factory_per_context: 1,
            custom_per_context: 1,
            contexts: 1,
        };
        for (sidetone, sleep_minutes, parametric_eq, parametric_slots, ready) in [
            (None, None, None, None, false),
            (Some(44), None, None, None, true),
            (None, Some(35), None, None, true),
            (Some(44), Some(35), None, None, true),
            (None, None, Some(eq), None, true),
            (None, None, None, Some(slots), true),
            (None, None, None, None, false),
        ] {
            app.readings.observe(
                &Response::HeadsetState {
                    device_id: id.clone(),
                    state: crate::devices::centurion::HeadsetState {
                        battery: Some(73),
                        charging: true,
                        sidetone,
                        sleep_minutes,
                        battery_saver: None,
                        mic_led: None,
                        hardware_mic_muted: None,
                        prompt_frequency: None,
                        prompt_sound: None,
                        diagnostics: Vec::new(),
                        onboard_eq: None,
                        onboard_parametric_eq: parametric_eq,
                        onboard_parametric_slots: parametric_slots,
                        onboard_parametric_names: Default::default(),
                        lighting: None,
                        signature_lighting: Default::default(),
                    },
                },
                std::time::SystemTime::now(),
            );
            assert_eq!(app.hardware_apply_ready(&id), ready);
            app.editor.dirty = true;
            assert!(!app.hardware_apply_ready(&id));
            app.editor.dirty = false;
        }
    }

    #[test]
    fn hardware_apply_queues_once_behind_an_automatic_read() {
        let (mut app, requests, _, _root) = app();
        app.connected = true;
        let id = "headset";
        app.editor.snapshot.devices.push(crate::devices::Device {
            id: id.into(),
            model_id: String::new(),
            name: "Fixture headset".into(),
            kind: "HEADSET".into(),
            usb_id: "046d:0af7".into(),
            hid_path: None,
            capabilities: Vec::new(),
            status: String::new(),
            battery: None,
            hidpp: None,
        });
        let now = std::time::Instant::now();
        app.automatic.reconcile(
            &[automatic::ReadState {
                id: "camera".into(),
                epoch: 1,
                stamp: None,
                interval: crate::desktop::automatic::DEVICE_INTERVAL,
            }],
            now,
        );
        let ticket = app.automatic.next(None, now).unwrap();
        app.send(Request::AutomaticReadDevice {
            device_id: ticket.id,
            connection_epoch: ticket.epoch,
        });
        assert!(app.hardware_apply_ready(id));
        let profile_id = uuid::Uuid::new_v4();
        app.apply_hardware(id, profile_id, 2);
        assert!(!app.hardware_apply_ready(id));
        assert!(matches!(
            requests.try_recv(),
            Ok(Request::AutomaticReadDevice { .. })
        ));
        assert!(
            matches!(requests.try_recv(), Ok(Request::ApplyDevice { device_id, expected_revision: 2, .. }) if device_id==id)
        );
        assert!(requests.try_recv().is_err());
    }

    #[test]
    fn camera_footer_apply_text_stays_fixed_when_preview_pending_changes() {
        let (mut app, _, _, _root) = app();
        app.page = Page::Device;
        app.tab = DeviceTab::Image;
        app.editor.dirty = true;
        app.editor.snapshot.devices = vec![crate::devices::Device {
            id: "headset".into(),
            model_id: "generated-camera".into(),
            name: "Generated camera".into(),
            kind: "CAMERA".into(),
            usb_id: "046d:0893".into(),
            hid_path: None,
            capabilities: vec![],
            status: "Synthetic".into(),
            battery: None,
            hidpp: None,
        }];
        fn text(shape: &egui::epaint::Shape) -> Option<egui::Rect> {
            match shape {
                egui::epaint::Shape::Text(t) if t.galley.job.text == "2  Apply to device" => {
                    Some(egui::Rect::from_min_size(t.pos, t.galley.size()))
                }
                egui::epaint::Shape::Vec(shapes) => shapes.iter().find_map(text),
                _ => None,
            }
        }
        for size in [egui::vec2(1280., 800.), egui::vec2(940., 640.)] {
            let ctx = egui::Context::default();
            configure(&ctx);
            let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, size);
            let mut positions = Vec::new();
            for pending in [1, 0, 1, 0] {
                app.pending = pending;
                let mut output = ctx.run_ui(
                    egui::RawInput {
                        screen_rect: Some(screen),
                        ..Default::default()
                    },
                    |ui| {
                        egui::Panel::left("camera-footer-test-sidebar")
                            .exact_size(300.)
                            .show(ui, |_| {});
                        app.device_footer(ui);
                    },
                );
                output.textures_delta.clear();
                let bounds = output
                    .shapes
                    .iter()
                    .find_map(|s| text(&s.shape))
                    .expect("visible Apply label");
                assert!(
                    screen.contains_rect(bounds),
                    "Apply label left the viewport: {bounds:?}"
                );
                positions.push(bounds);
            }
            assert!(
                positions.windows(2).all(|p| p[0] == p[1]),
                "Apply moved as live preview replies settled at {size:?}: {positions:?}"
            );
        }
    }

    #[test]
    fn factory_voice_navigation_leaves_character_for_the_preset_list() {
        let (mut a, requests, _, _t) = app();
        a.voice_panel = VoicePanel::Character;
        let preset_id = "factory-preset".to_owned();
        a.navigate(Destination::VoicePreset {
            device_id: "headset".into(),
            preset_id: preset_id.clone(),
        });
        assert!(a.voice_panel == VoicePanel::Equalizer);
        assert_eq!(a.pending_voice_preset, Some(preset_id));
        assert!(a.tab == DeviceTab::Microphone);
        assert!(requests.try_recv().is_err());
    }
    #[test]
    fn older_apply_completion_keeps_newer_saved_settings_pending() {
        let (mut a, _, events, _t) = app();
        let id = a.editor.draft.as_ref().unwrap().id;
        a.pending_apply.insert((id, "headset".into()));
        // The operation began at revision 1; a newer save is visible before its reply.
        a.editor.snapshot.profiles[0].revision = 2;
        a.editor.draft.as_mut().unwrap().revision = 2;
        events
            .send(worker::Event::Reply {
                request: Some(Request::ApplyDevice {
                    profile_id: id,
                    device_id: "headset".into(),
                    expected_revision: 1,
                    camera_connection: None,
                }),
                result: Ok(Response::Applied(crate::protocol::AppliedDevice {
                    profile_id: id,
                    revision: 1,
                    report: crate::devices::ApplyReport {
                        device_id: "headset".into(),
                        applied: vec!["Sidetone".into()],
                        ..Default::default()
                    },
                })),
            })
            .unwrap();
        a.receive();
        assert!(a.pending_apply.contains(&(id, "headset".into())));
    }
    #[test]
    fn apply_completion_preserves_newer_draft_edits() {
        let (mut a, _, events, _t) = app();
        let id = a.editor.draft.as_ref().unwrap().id;
        a.pending_apply.insert((id, "headset".into()));
        a.editor
            .draft
            .as_mut()
            .unwrap()
            .devices
            .get_mut("headset")
            .unwrap()
            .headset
            .sidetone = 33;
        a.editor.dirty = true;
        events
            .send(worker::Event::Reply {
                request: Some(Request::ApplyDevice {
                    profile_id: id,
                    device_id: "headset".into(),
                    expected_revision: 1,
                    camera_connection: None,
                }),
                result: Ok(Response::Applied(AppliedDevice {
                    profile_id: id,
                    revision: 1,
                    report: crate::devices::ApplyReport {
                        device_id: "headset".into(),
                        applied: vec!["Sidetone".into()],
                        ..Default::default()
                    },
                })),
            })
            .unwrap();
        a.receive();
        assert!(a.pending_apply.contains(&(id, "headset".into())));
        assert!(a.editor.dirty);
        assert_eq!(
            a.editor.draft.as_ref().unwrap().devices["headset"]
                .headset
                .sidetone,
            33
        );
    }
    #[test]
    fn apply_response_must_match_profile_and_saved_revision() {
        for wrong_profile in [true, false] {
            let (mut a, _, events, _t) = app();
            let id = a.editor.draft.as_ref().unwrap().id;
            a.pending_apply.insert((id, "headset".into()));
            events
                .send(worker::Event::Reply {
                    request: Some(Request::ApplyDevice {
                        profile_id: id,
                        device_id: "headset".into(),
                        expected_revision: 1,
                        camera_connection: None,
                    }),
                    result: Ok(Response::Applied(AppliedDevice {
                        profile_id: if wrong_profile {
                            uuid::Uuid::new_v4()
                        } else {
                            id
                        },
                        revision: if wrong_profile { 1 } else { 2 },
                        report: crate::devices::ApplyReport {
                            device_id: "headset".into(),
                            applied: vec!["Sidetone".into()],
                            ..Default::default()
                        },
                    })),
                })
                .unwrap();
            a.receive();
            assert!(a.pending_apply.contains(&(id, "headset".into())));
            assert!(a.last_apply.is_empty());
            assert!(a.notice.as_ref().unwrap().1);
        }
    }
    #[test]
    fn apply_completion_requires_unique_current_saved_profile() {
        for duplicate in [false, true] {
            let (mut a, _, events, _t) = app();
            let id = a.editor.draft.as_ref().unwrap().id;
            a.pending_apply.insert((id, "headset".into()));
            if duplicate {
                a.editor
                    .snapshot
                    .profiles
                    .push(a.editor.snapshot.profiles[0].clone());
            } else {
                a.editor.snapshot.profiles.clear();
            }
            events
                .send(worker::Event::Reply {
                    request: Some(Request::ApplyDevice {
                        profile_id: id,
                        device_id: "headset".into(),
                        expected_revision: 1,
                        camera_connection: None,
                    }),
                    result: Ok(Response::Applied(AppliedDevice {
                        profile_id: id,
                        revision: 1,
                        report: crate::devices::ApplyReport {
                            device_id: "headset".into(),
                            applied: vec!["Sidetone".into()],
                            ..Default::default()
                        },
                    })),
                })
                .unwrap();
            a.receive();
            assert!(a.pending_apply.contains(&(id, "headset".into())));
        }
    }
    #[test]
    fn dock_hides_when_done_and_partial_apply_retains_pending_state() {
        let (mut a, _, events, _t) = app();
        a.page = Page::Device;
        a.tab = DeviceTab::Acoustics;
        a.headphone_mode = headphones::Mode::Onboard;
        let id = a.editor.draft.as_ref().unwrap().id;
        let pair = (id, "headset".into());
        assert!(!a.device_dock_visible());
        a.pending_apply.insert(pair.clone());
        assert!(a.device_dock_visible());
        for errors in [vec!["one setting failed".into()], vec![]] {
            events
                .send(worker::Event::Reply {
                    request: Some(Request::ApplyDevice {
                        profile_id: id,
                        device_id: "headset".into(),
                        expected_revision: 1,
                        camera_connection: None,
                    }),
                    result: Ok(Response::Applied(crate::protocol::AppliedDevice {
                        profile_id: id,
                        revision: 1,
                        report: crate::devices::ApplyReport {
                            device_id: "headset".into(),
                            applied: vec!["Sidetone".into()],
                            unavailable: vec![],
                            errors: errors.clone(),
                        },
                    })),
                })
                .unwrap();
            a.receive();
            assert_eq!(a.device_dock_visible(), !errors.is_empty());
        }
        a.page = Page::Profiles;
        assert!(a.device_dock_visible());
    }
    #[test]
    fn reselecting_dirty_macro_preserves_draft_and_other_macro_is_guarded() {
        let (mut a, requests, _, _t) = app();
        let mut saved = MacroDefinition::new("Saved");
        saved.revision = 1;
        let other = MacroDefinition::new("Other");
        a.editor.snapshot.macros = vec![saved.clone(), other.clone()];
        let mut draft = saved.clone();
        draft.name = "Unsaved".into();
        a.macro_draft = Some(draft.clone());
        a.macro_dirty = true;
        a.navigate(Destination::Macro { id: saved.id });
        assert_eq!(a.macro_draft, Some(draft.clone()));
        assert!(a.macro_dirty);
        a.navigate(Destination::Macro { id: other.id });
        assert_eq!(a.macro_draft, Some(draft));
        assert!(a.macro_dirty);
        assert!(requests.try_recv().is_err());
    }
    #[test]
    fn escape_dismisses_each_delete_modal_without_deleting() {
        let (mut a, requests, _, _t) = app();
        let ctx = egui::Context::default();
        configure(&ctx);
        let id = a.editor.draft.as_ref().unwrap().id;
        for profile in [true, false] {
            if profile {
                a.delete_profile = Some(id);
            } else {
                a.delete_macro = Some(id);
            }
            let mut output = ctx.run_ui(Default::default(), |ui| a.dialogs(ui.ctx()));
            output.textures_delta.clear();
            let mut output = ctx.run_ui(
                egui::RawInput {
                    events: vec![egui::Event::Key {
                        key: egui::Key::Escape,
                        physical_key: None,
                        pressed: true,
                        repeat: false,
                        modifiers: egui::Modifiers::NONE,
                    }],
                    ..Default::default()
                },
                |ui| a.dialogs(ui.ctx()),
            );
            output.textures_delta.clear();
            assert!(a.delete_profile.is_none() && a.delete_macro.is_none());
        }
        assert!(requests.try_recv().is_err());
    }
    #[test]
    fn a_reconnected_output_does_not_restore_an_edit_from_another_page() {
        let (mut app, _, events, _t) = app();
        let sink = crate::audio::AudioSink {
            name: "headset".into(),
            description: "Fixture headphones".into(),
            volume: 65,
            muted: false,
            device_id: None,
            playback_error: None,
            volume_target: Some(crate::audio::VolumeTarget {
                index: 7,
                serial: Some(91),
            }),
        };
        app.editor.snapshot.audio = vec![sink.clone()];
        app.audio_selection = sink.name.clone();
        app.audio_volume = Some((sink.volume_target.unwrap(), 25));
        app.page = Page::Devices;
        let mut reconnected = app.editor.snapshot.clone();
        reconnected.audio[0].volume = 82;
        let mut disconnected = reconnected.clone();
        disconnected.audio.clear();
        for snapshot in [disconnected, reconnected] {
            events
                .send(worker::Event::Reply {
                    request: Some(Request::Snapshot),
                    result: Ok(Response::Snapshot(Box::new(snapshot))),
                })
                .unwrap();
        }
        app.receive();
        assert_eq!(app.audio_selection, sink.name);
        assert_eq!(app.editor.snapshot.audio[0].volume, 82);
        assert_eq!(app.audio_volume, None);
    }

    #[test]
    fn a_same_named_replacement_clears_the_previous_outputs_volume_edit() {
        let (mut app, _, events, _t) = app();
        let output = |serial, volume| {
            serde_json::from_value::<crate::audio::AudioSink>(serde_json::json!({
                "name": "headset", "description": "Fixture headphones", "volume": volume,
                "muted": false, "device_id": null, "playback_error": null,
                "volume_target": { "index": 7, "serial": serial }
            }))
            .unwrap()
        };
        let original = output(91, 65);
        app.audio_volume = Some((original.volume_target.unwrap(), 25));
        app.editor.snapshot.audio = vec![original];
        app.audio_selection = "headset".into();
        app.page = Page::Devices;
        let mut replacement = app.editor.snapshot.clone();
        replacement.audio = vec![output(92, 82)];
        events
            .send(worker::Event::Reply {
                request: Some(Request::Snapshot),
                result: Ok(Response::Snapshot(Box::new(replacement))),
            })
            .unwrap();
        app.receive();
        assert_eq!(app.audio_selection, "headset");
        assert_eq!(app.editor.snapshot.audio[0].volume, 82);
        assert_eq!(app.audio_volume, None);
    }

    #[test]
    fn save_tracks_changes_for_devices_other_than_the_open_page() {
        let (mut a, requests, events, _t) = app();
        let mut p = a.editor.draft.clone().unwrap();
        p.devices.get_mut("headset").unwrap().headset.sidetone = 23;
        a.editor.draft = Some(p.clone());
        a.editor.dirty = true;
        a.editor.selected_device = Some("camera".into());
        a.save(&eframe::egui::Context::default());
        let request = requests.recv().unwrap();
        let mut snapshot = a.editor.snapshot.clone();
        let mut saved = p.clone();
        saved.revision += 1;
        snapshot.profiles = vec![saved];
        events
            .send(worker::Event::Reply {
                request: Some(request),
                result: Ok(Response::Snapshot(Box::new(snapshot))),
            })
            .unwrap();
        a.receive();
        assert!(a.pending_apply.contains(&(p.id, "headset".into())));
        assert!(requests.try_recv().is_err());
    }
    #[test]
    fn input_only_change_exposes_restart_without_profile_writes() {
        let (mut a, requests, _events, _t) = app();
        a.page = Page::Device;
        a.tab = DeviceTab::Microphone;
        a.editor.snapshot.voice.input = "synthetic".into();
        let mut second = a.editor.snapshot.audio_sources[0].clone();
        second.name = "second".into();
        a.editor.snapshot.audio_sources.push(second);
        a.microphone_selections
            .insert("headset".into(), Some("second".into()));
        assert!(!a.editor.dirty && !a.microphone_changes_pending());
        assert!(a.device_dock_visible(), "input-only change hides Restart");
        a.restart_voice();
        assert!(
            matches!(requests.recv().unwrap(),Request::RestartMicrophone {source,..} if source.name()=="second")
        );
        assert!(requests.try_recv().is_err());
    }

    #[test]
    fn manual_microphone_selection_needs_confirmation_after_same_name_replacement() {
        use crate::audio::CaptureChoice;
        let (mut app, requests, _events, _state) = app();
        let original = &mut app.editor.snapshot.audio_sources[0];
        original.serial = Some(41);
        app.microphone_selections
            .insert("headset".into(), original.manual_choice());
        assert!(app.microphone_input_available());

        app.editor.snapshot.audio_sources[0].serial = Some(42);
        assert!(!app.microphone_input_available());
        app.restart_voice();
        assert!(requests.try_recv().is_err());

        app.microphone_selections.insert(
            "headset".into(),
            app.editor.snapshot.audio_sources[0].manual_choice(),
        );
        assert!(app.microphone_restart_needed());
        app.restart_voice();
        assert!(matches!(
            requests.recv().unwrap(),
            Request::RestartMicrophone {
                source: CaptureChoice::Selected { serial: 42, .. },
                ..
            }
        ));
    }

    #[test]
    fn reopened_microphone_can_switch_from_a_pinned_manual_input_to_automatic() {
        use crate::audio::{CaptureAssociation, CaptureChoice};
        let (mut app, _requests, _events, _state) = app();
        let source = &mut app.editor.snapshot.audio_sources[0];
        source.serial = Some(42);
        source.association = Some(CaptureAssociation {
            device_id: "headset".into(),
            serial: 42,
        });
        app.editor
            .snapshot
            .voice
            .settings
            .as_mut()
            .unwrap()
            .selected_source_serial = Some(41);
        app.microphone_selections.clear();
        assert!(matches!(
            app.microphone_input("headset"),
            Some(CaptureChoice::Selected { serial: 41, .. })
        ));
        assert!(!app.microphone_input_available());

        app.microphone_selections.insert("headset".into(), None);
        assert!(matches!(
            app.microphone_input("headset"),
            Some(CaptureChoice::Device { serial: 42, .. })
        ));
        assert!(app.microphone_input_available());
    }

    #[test]
    fn automatic_microphone_restart_uses_the_reconnected_source_identity() {
        use crate::audio::{CaptureAssociation, CaptureChoice};
        let (mut app, requests, _events, _state) = app();
        app.microphone_selections.remove("headset");
        app.editor
            .snapshot
            .voice
            .settings
            .as_mut()
            .unwrap()
            .automatic_source_serial = Some(41);
        app.editor.snapshot.audio_sources[0].association = Some(CaptureAssociation {
            device_id: "headset".into(),
            serial: 41,
        });
        assert!(!app.microphone_restart_needed());

        let association = app.editor.snapshot.audio_sources[0]
            .association
            .as_mut()
            .unwrap();
        association.device_id = "another-device".into();
        assert!(!app.microphone_input_available());
        app.restart_voice();
        assert!(requests.try_recv().is_err());

        app.editor.snapshot.audio_sources[0].association = Some(CaptureAssociation {
            device_id: "headset".into(),
            serial: 42,
        });
        assert!(app.microphone_restart_needed());
        app.restart_voice();
        assert!(matches!(
            requests.try_recv(),
            Ok(Request::RestartMicrophone {
                source: CaptureChoice::Device { device_source, serial: 42 },
                ..
            }) if device_source == "synthetic"
        ));
    }

    #[test]
    fn automatic_microphone_retry_refreshes_its_source_identity() {
        use crate::audio::{CaptureAssociation, CaptureChoice};
        let (mut app, _requests, _events, _state) = app();
        app.microphone_selections.remove("headset");
        app.microphone_retry_input = Some((
            "headset".into(),
            CaptureChoice::Device {
                device_source: "synthetic".into(),
                serial: 41,
            },
        ));
        assert!(!app.microphone_input_available());
        app.editor.snapshot.audio_sources[0].association = Some(CaptureAssociation {
            device_id: "headset".into(),
            serial: 42,
        });
        assert!(matches!(
            app.microphone_input("headset"),
            Some(CaptureChoice::Device { serial: 42, .. })
        ));
    }

    #[test]
    fn switching_device_settings_on_the_same_input_requires_a_saved_profile_entry() {
        let (mut app, requests, _events, _state) = app();
        let profile_id = app.editor.draft.as_ref().unwrap().id;
        app.editor.selected_device = Some("yeti".into());
        app.microphone_selections
            .insert("yeti".into(), Some("synthetic".into()));
        assert!(app.microphone_restart_needed());
        app.restart_voice();
        assert!(requests.try_recv().is_err());

        app.editor.snapshot.profiles[0]
            .devices
            .insert("yeti".into(), DeviceSettings::default());
        app.restart_voice();
        assert!(matches!(
            requests.recv().unwrap(),
            Request::RestartMicrophone {
                source, device_id, expected_revision: 1, profile_id: requested_profile
            } if source.name() == "synthetic" && device_id == "yeti" && requested_profile == profile_id
        ));
        assert!(requests.try_recv().is_err());
    }

    #[test]
    fn rendering_preserves_explicit_or_live_microphone_identity() {
        for (selected, live, expected) in [
            ("missing", "synthetic", "missing"),
            ("", "synthetic", "synthetic"),
            ("", "vanished", "vanished"),
        ] {
            let (mut a, requests, _events, _t) = app();
            a.microphone_selections.remove("headset");
            if !selected.is_empty() {
                a.microphone_selections
                    .insert("headset".into(), Some(selected.into()));
            }
            a.editor.snapshot.voice.input = live.into();
            let mut preferred = a.editor.snapshot.audio_sources[0].clone();
            preferred.name = "PRO_X_2_preferred".into();
            a.editor.snapshot.audio_sources.push(preferred);
            let ctx = egui::Context::default();
            configure(&ctx);
            let id = a.editor.draft.as_ref().unwrap().id;
            let mut config = crate::dsp::VoiceConfig::default();
            let mut changed = false;
            let device = crate::devices::Device {
                id: "headset".into(),
                model_id: "fixture".into(),
                name: "Synthetic headset".into(),
                kind: "HEADSET".into(),
                usb_id: "046d:0af7".into(),
                hid_path: None,
                capabilities: vec![],
                status: "Synthetic".into(),
                battery: None,
                hidpp: None,
            };
            let mut output = ctx.run_ui(Default::default(), |ui| {
                a.voice_controls(ui, &device, id, &mut config, &mut changed)
            });
            output.textures_delta.clear();
            assert_eq!(
                a.microphone_selections
                    .get("headset")
                    .and_then(Option::as_ref)
                    .map_or("", crate::audio::CaptureChoice::name),
                selected
            );
            assert_eq!(a.microphone_input("headset").unwrap().name(), expected);
            assert!(requests.try_recv().is_err());
            if expected != "synthetic" {
                a.restart_voice();
                assert!(requests.try_recv().is_err());
            }
        }
    }
    #[test]
    fn stop_notice_uses_its_own_status_instead_of_stale_restart_feedback() {
        for cleanup_error in [None, Some("Export cleanup failed".to_owned())] {
            for previous_error in [false, true] {
                let (mut a, _requests, events, _t) = app();
                a.notice = Some(("Microphone restarted".into(), previous_error));
                set_microphone_update_pending(&mut a.editor.snapshot.voice, true);
                let mut snapshot = a.editor.snapshot.clone();
                if cleanup_error.is_none() {
                    snapshot.voice.phase = "Stopped".into();
                    snapshot.voice.settings = None;
                }
                snapshot.voice.error = cleanup_error.clone();
                events
                    .send(worker::Event::Reply {
                        request: Some(Request::StopMicrophone),
                        result: Ok(Response::MicrophoneStatus(snapshot.voice)),
                    })
                    .unwrap();
                a.receive();
                let expected = cleanup_error.as_deref().unwrap_or("Microphone stopped");
                assert_eq!(a.notice, Some((expected.into(), cleanup_error.is_some())));
                assert_eq!(a.microphone_changes_pending(), cleanup_error.is_some());
            }
        }
    }
    #[test]
    fn restart_uses_one_request_with_the_saved_profile() {
        let (mut a, requests, _events, _t) = app();
        let id = a.editor.draft.as_ref().unwrap().id;
        set_microphone_update_pending(&mut a.editor.snapshot.voice, true);
        a.restart_voice();
        assert!(
            matches!(requests.recv().unwrap(),Request::RestartMicrophone{
            source,profile_id,device_id,expected_revision: 1}
            if source.name()=="synthetic"&&profile_id==id&&device_id=="headset")
        );
        assert!(requests.try_recv().is_err());
        assert!(a.mic_start_pending && a.microphone_changes_pending());
    }
    #[test]
    fn dirty_or_missing_input_does_not_stop_a_running_microphone() {
        let (mut a, requests, _events, _t) = app();
        a.editor.dirty = true;
        a.restart_voice();
        assert!(requests.try_recv().is_err());
        a.editor.dirty = false;
        a.microphone_selections
            .insert("headset".into(), Some("missing".into()));
        a.restart_voice();
        assert!(requests.try_recv().is_err());
    }
    #[test]
    fn microphone_restart_requires_an_active_status_for_the_requested_settings() {
        for failure in [
            "rejected",
            "wrong reply",
            "wrong source",
            "wrong source serial",
            "wrong selected serial",
            "wrong profile",
            "wrong revision",
            "missing settings",
            "worker failed",
            "stopped",
        ] {
            let (mut a, requests, events, _t) = app();
            if failure == "wrong source serial" {
                a.microphone_selections.remove("headset");
                a.editor.snapshot.audio_sources[0].association =
                    Some(crate::audio::CaptureAssociation {
                        device_id: "headset".into(),
                        serial: 41,
                    });
                a.editor
                    .snapshot
                    .voice
                    .settings
                    .as_mut()
                    .unwrap()
                    .automatic_source_serial = Some(41);
            } else if failure == "wrong selected serial" {
                let source = &mut a.editor.snapshot.audio_sources[0];
                source.serial = Some(41);
                a.microphone_selections
                    .insert("headset".into(), source.manual_choice());
                a.editor
                    .snapshot
                    .voice
                    .settings
                    .as_mut()
                    .unwrap()
                    .selected_source_serial = Some(41);
            }
            set_microphone_update_pending(&mut a.editor.snapshot.voice, true);
            a.restart_voice();
            let request = requests.recv().unwrap();
            assert!(matches!(request, Request::RestartMicrophone { .. }));
            let mut snapshot = a.editor.snapshot.clone();
            snapshot.voice.input = "synthetic".into();
            let result = match failure {
                "rejected" => Err("replacement failed".into()),
                "wrong reply" => Ok(Response::Message("unexpected reply".into())),
                "wrong source" => {
                    snapshot.voice.input = "another source".into();
                    Ok(Response::MicrophoneRestarted(snapshot.voice))
                }
                "wrong source serial" => {
                    snapshot
                        .voice
                        .settings
                        .as_mut()
                        .unwrap()
                        .automatic_source_serial = Some(999);
                    Ok(Response::MicrophoneRestarted(snapshot.voice))
                }
                "wrong selected serial" => {
                    snapshot
                        .voice
                        .settings
                        .as_mut()
                        .unwrap()
                        .selected_source_serial = Some(999);
                    Ok(Response::MicrophoneRestarted(snapshot.voice))
                }
                "wrong profile" => {
                    snapshot.voice.settings.as_mut().unwrap().profile_id = uuid::Uuid::new_v4();
                    Ok(Response::MicrophoneRestarted(snapshot.voice))
                }
                "wrong revision" => {
                    snapshot.voice.settings.as_mut().unwrap().revision = 2;
                    Ok(Response::MicrophoneRestarted(snapshot.voice))
                }
                "missing settings" => {
                    snapshot.voice.settings = None;
                    Ok(Response::MicrophoneRestarted(snapshot.voice))
                }
                "worker failed" => {
                    snapshot.voice.phase = "Failed".into();
                    snapshot.voice.error = Some("Capture ended".into());
                    Ok(Response::MicrophoneRestarted(snapshot.voice))
                }
                "stopped" => {
                    snapshot.voice.phase = "Stopped".into();
                    Ok(Response::MicrophoneRestarted(snapshot.voice))
                }
                _ => unreachable!(),
            };
            events
                .send(worker::Event::Reply {
                    request: Some(request),
                    result,
                })
                .unwrap();
            a.receive();
            assert_eq!(
                a.microphone_changes_pending(),
                a.voice_running(),
                "{failure}"
            );
            assert!(!a.mic_start_pending, "{failure}");
            assert_eq!(a.pending, 0);
            assert!(a.notice.as_ref().unwrap().1, "{failure}");
            assert!(requests.try_recv().is_err());

            if !a.voice_running() {
                continue;
            }
            a.restart_voice();
            let retry = requests.recv().unwrap();
            let Request::RestartMicrophone { source, .. } = &retry else {
                panic!("expected a microphone restart");
            };
            let mut ready = a.editor.snapshot.clone();
            let settings = ready.voice.settings.as_mut().unwrap();
            settings.automatic_source_serial = source.automatic_serial();
            settings.selected_source_serial = source.selected_serial();
            ready.voice.input = "synthetic".into();
            ready.voice.phase = "Waiting for audio".into();
            set_microphone_update_pending(&mut ready.voice, false);
            events
                .send(worker::Event::Reply {
                    request: Some(retry),
                    result: Ok(Response::MicrophoneRestarted(ready.voice)),
                })
                .unwrap();
            a.receive();
            assert!(!a.mic_start_pending && !a.microphone_changes_pending());
            assert!(!a.notice.as_ref().unwrap().1);
        }
    }
    #[test]
    fn automatic_restart_retries_the_requested_input_after_a_mismatch() {
        let (mut app, requests, events, _state) = app();
        app.microphone_selections.remove("headset");
        set_microphone_update_pending(&mut app.editor.snapshot.voice, true);
        app.restart_voice();
        let restart = requests.recv().unwrap();
        let mut status = app.editor.snapshot.voice.clone();
        status.input = "other".into();
        events
            .send(worker::Event::Reply {
                request: Some(restart),
                result: Ok(Response::MicrophoneRestarted(status)),
            })
            .unwrap();
        app.receive();
        assert!(app.microphone_selections.is_empty());
        assert_eq!(app.editor.snapshot.voice.input, "other");
        app.restart_voice();
        assert!(matches!(requests.recv().unwrap(),
            Request::RestartMicrophone { source, .. } if source.name() == "synthetic"));
    }

    #[test]
    fn microphone_poll_reply_updates_the_live_meter() {
        let (mut app, _requests, events, _state) = app();
        let mut status = app.editor.snapshot.voice.clone();
        status.in_place_meter = true;
        status.frames = 49_152;
        status.peak = 0.637;
        app.microphone_poll_pending = true;
        app.pending = 1;
        events
            .send(worker::Event::Reply {
                request: Some(Request::MicrophoneStatus),
                result: Ok(Response::MicrophoneStatus(status)),
            })
            .unwrap();

        app.receive();

        assert!(app.editor.snapshot.voice.in_place_meter);
        assert_eq!(app.editor.snapshot.voice.frames, 49_152);
        assert_eq!(app.editor.snapshot.voice.peak, 0.637);
        assert!(!app.microphone_poll_pending);
        assert_eq!(app.pending, 1);
    }

    #[test]
    fn global_stop_cancels_pending_restart() {
        let (mut a, requests, events, _t) = app();
        a.restart_voice();
        let restart = requests.recv().unwrap();
        a.notice = Some(("Microphone restarted".into(), false));
        a.stop_voice();
        a.stop_voice();
        assert!(matches!(requests.recv().unwrap(), Request::StopMicrophone));
        assert!(requests.try_recv().is_err(), "Repeated Stop was queued");
        assert!(a.mic_stop_pending);
        assert!(a.notice.is_none());
        events
            .send(worker::Event::Reply {
                request: Some(restart),
                result: Ok(Response::MicrophoneRestarted(
                    a.editor.snapshot.voice.clone(),
                )),
            })
            .unwrap();
        a.receive();
        assert!(a.mic_stop_pending && a.notice.is_none());
        let mut stopped = a.editor.snapshot.voice.clone();
        stopped.phase = "Stopped".into();
        events
            .send(worker::Event::Reply {
                request: Some(Request::StopMicrophone),
                result: Ok(Response::MicrophoneStatus(stopped)),
            })
            .unwrap();
        a.receive();
        assert!(requests.try_recv().is_err());
        assert_eq!(a.pending, 0);
        assert!(!a.mic_start_pending && !a.mic_stop_pending && !a.voice_running());
        assert_eq!(a.notice, Some(("Microphone stopped".into(), false)));
    }

    #[test]
    fn microphone_stop_retry_remains_available_after_a_failed_reply() {
        let (mut app, requests, events, _state) = app();
        app.connected = true;
        app.stop_voice();
        let stop = requests.recv().unwrap();
        assert!(matches!(stop, Request::StopMicrophone));
        events
            .send(worker::Event::Reply {
                request: Some(stop),
                result: Err(Error::Remote {
                    kind: "Unavailable".into(),
                    message: "Cleanup could not be verified".into(),
                }
                .into()),
            })
            .unwrap();
        app.receive();
        assert!(!app.mic_stop_pending);
        assert!(app.connected && app.voice_running());
        assert_eq!(
            app.notice,
            Some(("Cleanup could not be verified".into(), true))
        );

        app.stop_voice();
        assert!(matches!(requests.try_recv(), Ok(Request::StopMicrophone)));
        assert!(app.mic_stop_pending);
    }

    #[test]
    fn microphone_restart_queues_behind_a_background_device_read_once() {
        let (mut app, requests, _, _state) = app();
        let now = std::time::Instant::now();
        app.automatic.reconcile(
            &[automatic::ReadState {
                id: "camera".into(),
                epoch: 1,
                stamp: None,
                interval: crate::desktop::automatic::DEVICE_INTERVAL,
            }],
            now,
        );
        let camera_read = app.automatic.next(None, now).unwrap();
        app.send(Request::AutomaticReadDevice {
            device_id: camera_read.id,
            connection_epoch: camera_read.epoch,
        });

        app.restart_voice();
        app.restart_voice();

        assert!(matches!(
            requests.try_recv(),
            Ok(Request::AutomaticReadDevice { .. })
        ));
        assert!(matches!(
            requests.try_recv(),
            Ok(Request::RestartMicrophone { source, .. }) if source.name() == "synthetic"
        ));
        assert!(requests.try_recv().is_err());
    }

    #[test]
    fn a_fresh_snapshot_shows_pending_microphone_settings_only_for_the_running_profile_and_device()
    {
        let (mut app, requests, events, _state) = app();
        app.page = Page::Device;
        app.tab = DeviceTab::Microphone;

        let mut snapshot = app.editor.snapshot.clone();
        let other_profile = Profile::new("Other profile").unwrap();
        snapshot.profiles.push(other_profile.clone());
        set_microphone_update_pending(&mut snapshot.voice, true);
        events
            .send(worker::Event::Reply {
                request: None,
                result: Ok(Response::Snapshot(Box::new(snapshot))),
            })
            .unwrap();
        app.receive();
        assert!(app.microphone_changes_pending());
        assert!(app.device_dock_visible());

        app.editor.select_profile(other_profile.id);
        assert!(!app.microphone_restart_needed());
        let running_profile = app.editor.snapshot.selected.unwrap();
        app.editor.select_profile(running_profile);
        app.editor.selected_device = Some("different device".into());
        assert!(!app.microphone_restart_needed());
        assert!(requests.try_recv().is_err());
    }

    #[test]
    fn saving_voice_settings_never_queues_hardware_apply_or_automatic_capture() {
        let (mut app, requests, events, _state) = app();
        app.page = Page::Device;
        app.tab = DeviceTab::Microphone;
        app.editor
            .draft
            .as_mut()
            .unwrap()
            .devices
            .get_mut("headset")
            .unwrap()
            .voice
            .bypass = true;
        app.editor.dirty = true;
        app.save(&eframe::egui::Context::default());
        let request = requests.recv().unwrap();
        let Request::SaveProfile { profile, .. } = &request else {
            panic!("Save must only save the profile")
        };
        let mut snapshot = app.editor.snapshot.clone();
        let mut saved = profile.clone();
        saved.revision += 1;
        snapshot.profiles = vec![saved];
        set_microphone_update_pending(&mut snapshot.voice, true);
        events
            .send(worker::Event::Reply {
                request: Some(request),
                result: Ok(Response::Snapshot(Box::new(snapshot))),
            })
            .unwrap();
        app.receive();
        assert!(requests.try_recv().is_err());
        assert!(
            app.pending_apply.is_empty(),
            "microphone edits are not hardware settings"
        );
        assert!(
            app.microphone_changes_pending(),
            "saved live edits require an explicit restart"
        );
    }
    fn camera_device(id: &str) -> crate::devices::Device {
        serde_json::from_value(serde_json::json!({"id":id,"model_id":"fixture","name":id,"kind":"CAMERA","usb_id":"046d:0893","hid_path":null,"capabilities":[],"status":"Detected","battery":null})).unwrap()
    }
    fn camera_reply(id: &str) -> Response {
        Response::CameraControls {
            connection: "fixture-connection-1".into(),
            device_id: id.into(),
            controls: vec![crate::camera::CameraControl {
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
            }],
        }
    }
    #[test]
    fn device_result_failed_camera_read_retires_only_its_observation_and_keeps_draft() {
        let (mut a, _, events, _t) = app();
        a.editor.snapshot.devices = vec![camera_device("camera"), camera_device("other")];
        a.editor.draft.as_mut().unwrap().name = "Unsaved".into();
        a.editor.dirty = true;
        let draft = a.editor.draft.clone();
        let at = std::time::UNIX_EPOCH + std::time::Duration::from_secs(100);
        a.readings.observe(&camera_reply("camera"), at);
        a.readings.observe(&camera_reply("other"), at);
        events
            .send(worker::Event::Reply {
                request: Some(Request::CameraControls {
                    device_id: "camera".into(),
                }),
                result: Err("Permission denied".into()),
            })
            .unwrap();
        a.receive();
        assert!(!a.readings.cameras.contains_key("camera"));
        assert!(a.readings.status("camera").is_some());
        assert_eq!(a.readings.last_read("camera"), Some(at));
        assert_eq!(a.readings.cameras["other"].len(), 1);
        assert_eq!(a.editor.draft, draft);
        assert!(a.editor.dirty);
        events
            .send(worker::Event::Reply {
                request: Some(Request::CameraControls {
                    device_id: "camera".into(),
                }),
                result: Ok(camera_reply("camera")),
            })
            .unwrap();
        a.receive();
        assert_eq!(a.readings.cameras["camera"].len(), 1);
        assert!(a.readings.status("camera").is_none());
        assert_eq!(a.editor.draft, draft);
        assert!(a.editor.dirty);
    }
    #[test]
    fn device_result_wrong_camera_target_or_variant_cannot_grant_proof() {
        for response in [
            camera_reply("unrelated"),
            Response::Message("Wrong variant".into()),
        ] {
            let (mut a, _, events, _t) = app();
            a.editor.snapshot.devices = vec![camera_device("camera")];
            let at = std::time::SystemTime::now();
            a.readings.observe(&camera_reply("camera"), at);
            let draft = a.editor.draft.clone();
            a.editor.dirty = true;
            events
                .send(worker::Event::Reply {
                    request: Some(Request::CameraControls {
                        device_id: "camera".into(),
                    }),
                    result: Ok(response),
                })
                .unwrap();
            a.receive();
            assert!(!a.readings.cameras.contains_key("unrelated"));
            assert!(!a.readings.cameras.contains_key("camera"));
            assert!(a.notice.as_ref().unwrap().1);
            assert_eq!(a.editor.draft, draft);
            assert!(a.editor.dirty);
        }
    }
    fn receiver_entry(id: &str, parent: &str) -> crate::devices::registry::ProbedDevice {
        serde_json::from_value(serde_json::json!({"device":{"id":id,"model_id":"fixture","name":id,"kind":"MOUSE","usb_id":"046d:ffff","hid_path":null,"capabilities":[],"status":"Detected","battery":null,"hidpp":{"index":1,"bluetooth":false,"reports":{"short":true,"long":true,"very_long":false},"parent_id":parent,"identity":id}},"state":{"battery":{"percent":74,"charging":false,"level":null}}})).unwrap()
    }
    #[test]
    fn device_result_unrelated_or_duplicate_receiver_entries_are_rejected_atomically() {
        for entries in [
            vec![receiver_entry("foreign", "other-receiver")],
            vec![
                receiver_entry("new", "receiver"),
                receiver_entry("new", "receiver"),
            ],
        ] {
            let (mut a, _, events, _t) = app();
            a.editor.snapshot.devices = vec![review_hidpp_source("receiver")];
            a.readings.observe(
                &Response::HidppStates(vec![
                    receiver_entry("old", "receiver"),
                    receiver_entry("sibling", "other-receiver"),
                ]),
                std::time::SystemTime::now(),
            );
            events
                .send(worker::Event::Reply {
                    request: Some(Request::ProbeDevice {
                        device_id: "receiver".into(),
                    }),
                    result: Ok(Response::HidppStates(entries)),
                })
                .unwrap();
            a.receive();
            assert!(!a.readings.hidpp.contains_key("foreign"));
            assert!(!a.readings.hidpp.contains_key("new"));
            assert!(!a.readings.hidpp.contains_key("old"));
            assert!(a.readings.hidpp.contains_key("sibling"));
            assert!(a.notice.as_ref().unwrap().1);
        }
    }
    #[test]
    fn device_result_apply_for_other_device_cannot_clear_pending_settings() {
        let (mut a, _, events, _t) = app();
        let id = a.editor.draft.as_ref().unwrap().id;
        a.pending_apply.insert((id, "headset".into()));
        events
            .send(worker::Event::Reply {
                request: Some(Request::ApplyDevice {
                    profile_id: id,
                    device_id: "headset".into(),
                    expected_revision: 1,
                    camera_connection: None,
                }),
                result: Ok(Response::Applied(crate::protocol::AppliedDevice {
                    profile_id: id,
                    revision: 1,
                    report: crate::devices::ApplyReport {
                        device_id: "other".into(),
                        applied: vec!["Sidetone".into()],
                        ..Default::default()
                    },
                })),
            })
            .unwrap();
        a.receive();
        assert!(a.pending_apply.contains(&(id, "headset".into())));
        assert!(a.notice.as_ref().unwrap().1);
    }
    fn review_hidpp_source(id: &str) -> crate::devices::Device {
        let mut source = receiver_entry(id, "unused").device;
        let address = source.hidpp.as_mut().unwrap();
        address.parent_id = None;
        address.index = 255;
        address.identity = None;
        source.kind = "RECEIVER".into();
        source
    }
    #[test]
    fn legacy_lighting_acknowledgement_is_visible_and_bound_to_the_control_request() {
        use crate::devices::{
            hidpp_controls::HidppState,
            registry::{ProbedDevice, endpoint_device},
        };

        let source = review_hidpp_source("receiver");
        let state = HidppState {
            identity: Some("unit".into()),
            ..Default::default()
        };
        let entry = ProbedDevice {
            device: endpoint_device(&source, 1, &state),
            state,
        };
        for (request, matched) in [
            (
                Request::SetHostControl {
                    device_id: entry.device.id.clone(),
                    enabled: true,
                },
                true,
            ),
            (
                Request::ProbeDevice {
                    device_id: entry.device.id.clone(),
                },
                false,
            ),
        ] {
            let (mut app, _requests, events, _t) = app();
            app.editor.snapshot.devices = vec![source.clone(), entry.device.clone()];
            events
                .send(worker::Event::Reply {
                    request: Some(request),
                    result: Ok(Response::LightingControlAcknowledged(vec![entry.clone()])),
                })
                .unwrap();
            app.receive();
            let (message, is_error) = app.notice.as_ref().unwrap();
            assert_eq!(app.readings.hidpp.contains_key(&entry.device.id), matched);
            assert_eq!(message.contains("unavailable for verification"), matched);
            assert_eq!(*is_error, !matched);
        }
    }

    #[test]
    fn lighting_confirmation_requires_exactly_the_requested_endpoint() {
        use crate::devices::{
            hidpp_controls::HidppState,
            registry::{ProbedDevice, endpoint_device},
        };
        let source = review_hidpp_source("receiver");
        let state = HidppState {
            identity: Some("unit".into()),
            ..Default::default()
        };
        let root = ProbedDevice {
            device: endpoint_device(&source, 255, &state),
            state: state.clone(),
        };
        let child = ProbedDevice {
            device: endpoint_device(&source, 1, &state),
            state,
        };
        let snapshot = Snapshot {
            devices: vec![source],
            ..Default::default()
        };
        let request = Request::SetHostControl {
            device_id: root.device.id.clone(),
            enabled: true,
        };
        for (entries, accepted) in [
            (vec![root.clone()], true),
            (vec![], false),
            (vec![child.clone()], false),
            (vec![root, child], false),
        ] {
            for response in [
                Response::HidppStates(entries.clone()),
                Response::LightingControlAcknowledged(entries),
            ] {
                assert_eq!(
                    device_results::validate_device_response(Some(&request), &response, &snapshot)
                        .is_ok(),
                    accepted
                );
            }
        }
    }

    #[test]
    fn exhausted_automatic_hidpp_ids_keep_the_last_manual_read() {
        use crate::devices::{
            hidpp_controls::HidppState,
            registry::{ProbedDevice, endpoint_device},
        };
        let source = review_hidpp_source("receiver");
        let state = HidppState {
            identity: Some("unit".into()),
            ..Default::default()
        };
        let device = endpoint_device(&source, 1, &state);
        let id = device.id.clone();
        let (mut app, _, events, _t) = app();
        app.editor.snapshot.devices = vec![device.clone()];
        let at = std::time::SystemTime::now();
        app.readings.observe(
            &Response::HidppStates(vec![ProbedDevice { device, state }]),
            at,
        );
        let epoch = app.readings.connection_epoch(&id).unwrap();
        let now = std::time::Instant::now();
        let mut read = automatic::ReadState {
            id: id.clone(),
            epoch,
            stamp: Some(at),
            interval: crate::desktop::automatic::DEVICE_INTERVAL,
        };
        app.automatic.reconcile(&[read.clone()], now);
        let due = now + std::time::Duration::from_secs(30);
        let ticket = app.automatic.next(Some(&id), due).unwrap();
        app.readings.loading(&id);
        let request = Request::AutomaticReadDevice {
            device_id: id.clone(),
            connection_epoch: ticket.epoch,
        };
        let response = Response::AutomaticHidppReadPaused {
            device_id: id.clone(),
        };
        assert!(
            device_results::validate_device_response(
                Some(&Request::ProbeDevice {
                    device_id: id.clone()
                }),
                &response,
                &app.editor.snapshot
            )
            .is_err()
        );
        events
            .send(worker::Event::Reply {
                request: Some(request),
                result: Ok(response),
            })
            .unwrap();
        app.receive();
        assert!(app.automatic.paused(&id));
        assert!(app.readings.status(&id).is_none());
        assert_eq!(app.readings.current_stamp(&id), Some(at));
        assert_eq!(app.readings.last_read(&id), Some(at));
        assert!(app.readings.hidpp.contains_key(&id));
        read.stamp = Some(at + std::time::Duration::from_secs(32));
        app.automatic.reconcile(&[read.clone()], due);
        assert!(
            app.automatic
                .next(Some(&id), due + std::time::Duration::from_secs(30))
                .is_none()
        );
        read.epoch += 1;
        read.stamp = None;
        app.automatic.reconcile(&[read], due);
        assert!(!app.automatic.paused(&id));
        assert!(app.automatic.next(Some(&id), due).is_some());
    }

    #[test]
    fn failed_paired_reads_keep_stale_values_without_granting_write_proof() {
        use crate::devices::{
            hidpp_controls::{HidppState, RateState},
            registry::{ProbedDevice, endpoint_device},
        };
        let source = review_hidpp_source("receiver");
        let state = HidppState {
            identity: Some("unit".into()),
            report_rate: Some(RateState {
                current: 1000,
                values: vec![125, 1000],
                extended: false,
            }),
            ..Default::default()
        };
        let device = endpoint_device(&source, 1, &state);
        let id = device.id.clone();
        let (mut app, _, events, _t) = app();
        app.editor.snapshot.devices = vec![device.clone()];
        let manual_read = Response::HidppStates(vec![ProbedDevice { device, state }]);
        let at = std::time::SystemTime::now();
        app.readings.observe(&manual_read, at);
        let epoch = app.readings.connection_epoch(&id).unwrap();
        let now = std::time::Instant::now();
        app.automatic.reconcile(
            &[automatic::ReadState {
                id: id.clone(),
                epoch,
                stamp: Some(at),
                interval: crate::desktop::automatic::DEVICE_INTERVAL,
            }],
            now,
        );
        let after_retry = now + std::time::Duration::from_secs(60);
        for _ in 0..4 {
            let ticket = app.automatic.next(Some(&id), after_retry).unwrap();
            app.readings.loading(&id);
            let request = Request::AutomaticReadDevice {
                device_id: id.clone(),
                connection_epoch: ticket.epoch,
            };
            events
                .send(worker::Event::Reply {
                    request: Some(request),
                    result: Err("Operation timed out".into()),
                })
                .unwrap();
            app.receive();
            assert_eq!(app.readings.last_read(&id), Some(at));
            assert!(app.readings.current_stamp(&id).is_none());
            assert!(!app.readings.proof.contains_key(&id));
        }
        let ticket = app
            .automatic
            .next(Some(&id), after_retry)
            .expect("pool exhaustion can be reported");
        let request = Request::AutomaticReadDevice {
            device_id: id.clone(),
            connection_epoch: ticket.epoch,
        };
        events
            .send(worker::Event::Reply {
                request: Some(request),
                result: Ok(Response::AutomaticHidppReadPaused {
                    device_id: id.clone(),
                }),
            })
            .unwrap();
        app.receive();
        assert!(app.automatic.paused(&id));
        assert!(!app.readings.hidpp.contains_key(&id));
        assert_eq!(
            app.readings.stale_hidpp[&id]
                .report_rate
                .as_ref()
                .unwrap()
                .current,
            1000
        );
        assert_eq!(app.readings.last_read(&id), Some(at));
        events
            .send(worker::Event::Reply {
                request: Some(Request::ProbeDevice {
                    device_id: id.clone(),
                }),
                result: Ok(manual_read),
            })
            .unwrap();
        app.receive();
        assert!(app.readings.stale_hidpp.is_empty());
        assert!(app.readings.current_stamp(&id).is_some());
        assert!(app.readings.proof.contains_key(&id));
    }

    #[test]
    fn review_receiver_endpoint_ids_and_slots_must_be_canonical() {
        use crate::devices::{
            hidpp_controls::HidppState,
            registry::{ProbedDevice, endpoint_device},
        };
        let source = review_hidpp_source("receiver");
        let first_state = HidppState {
            identity: Some("first".into()),
            ..Default::default()
        };
        let first = ProbedDevice {
            device: endpoint_device(&source, 1, &first_state),
            state: first_state,
        };
        let second_state = HidppState {
            identity: Some("second".into()),
            ..Default::default()
        };
        let second = ProbedDevice {
            device: endpoint_device(&source, 1, &second_state),
            state: second_state,
        };
        let mut foreign = first.clone();
        foreign.device.id = "unrelated-camera".into();
        for entries in [vec![foreign], vec![first.clone(), second]] {
            let (mut a, _, events, _t) = app();
            a.editor.snapshot.devices = vec![source.clone()];
            events
                .send(worker::Event::Reply {
                    request: Some(Request::ProbeDevice {
                        device_id: "receiver".into(),
                    }),
                    result: Ok(Response::HidppStates(entries)),
                })
                .unwrap();
            a.receive();
            assert!(a.readings.hidpp.is_empty());
            assert!(a.notice.as_ref().unwrap().1);
        }
        // A child target cannot authorize endpoints masquerading as its children.
        let (mut a, _, events, _t) = app();
        let nested = endpoint_device(&first.device, 1, &first.state);
        a.editor.snapshot.devices = vec![first.device.clone()];
        events
            .send(worker::Event::Reply {
                request: Some(Request::ProbeDevice {
                    device_id: first.device.id.clone(),
                }),
                result: Ok(Response::HidppStates(vec![ProbedDevice {
                    device: nested,
                    state: first.state,
                }])),
            })
            .unwrap();
        a.receive();
        assert!(a.readings.hidpp.is_empty());
        assert!(a.notice.as_ref().unwrap().1);
    }
    #[test]
    fn extended_receiver_endpoint_requires_matching_modern_inventory() {
        use crate::devices::{
            hidpp_controls::HidppState,
            registry::{ProbedDevice, endpoint_device},
        };
        let source = review_hidpp_source("receiver");
        let child_state = HidppState {
            identity: Some("0102030405060708090a".into()),
            kind: Some("KEYBOARD".into()),
            ..Default::default()
        };
        let child = ProbedDevice {
            device: endpoint_device(&source, 7, &child_state),
            state: child_state,
        };
        let root_state: HidppState = serde_json::from_value(serde_json::json!({
            "kind":"RECEIVER",
            "pairing":{"feature_version":2,"capability_byte":160,"information_bytes":[18,52,2,0,0,0,1],"pairing_slots":2},
            "pairing_inventory":[{"slot":7,"wireless_pid":"4029","device_type":1,"name":"Extended Keys"}]
        })).unwrap();
        let root = ProbedDevice {
            device: source.clone(),
            state: root_state,
        };
        let (mut a, _, _, _t) = app();
        a.editor.snapshot.devices = vec![source.clone()];
        let request = Request::ProbeDevice {
            device_id: source.id.clone(),
        };
        let accepts = |entries| {
            crate::desktop::device_results::validate_device_response(
                Some(&request),
                &Response::HidppStates(entries),
                &a.editor.snapshot,
            )
            .is_ok()
        };
        assert!(accepts(vec![root.clone(), child.clone()]));
        assert!(!accepts(vec![child.clone()]));
        let mut unrelated = root.clone();
        unrelated.state.pairing_inventory.as_mut().unwrap()[0].slot = 8;
        assert!(!accepts(vec![unrelated, child.clone()]));
        let mut legacy = root.clone();
        legacy.state.pairing = None;
        assert!(!accepts(vec![legacy, child.clone()]));
        let mut anonymous = child.clone();
        anonymous.device.id = "receiver:hidpp:7:unidentified".into();
        anonymous.device.hidpp.as_mut().unwrap().identity = None;
        anonymous.state.identity = None;
        assert!(!accepts(vec![root, anonymous]));
        a.editor.snapshot.devices = vec![child.device.clone()];
        assert!(
            crate::desktop::device_results::validate_device_response(
                Some(&Request::ProbeDevice {
                    device_id: child.device.id.clone()
                }),
                &Response::HidppStates(vec![child]),
                &a.editor.snapshot
            )
            .is_ok()
        );
    }

    #[test]
    fn review_probe_replies_must_match_the_known_adapter_family() {
        let mut mouse = review_hidpp_source("mouse");
        mouse.kind = "MOUSE".into();
        let mut centurion = review_hidpp_source("centurion");
        centurion.usb_id = "046d:0af7".into();
        centurion.kind = "HEADSET".into();
        centurion.hidpp = None;
        let headset=serde_json::from_value(serde_json::json!({"battery":74,"charging":false,"sidetone":40,"sleep_minutes":15,"diagnostics":[],"onboard_eq":null})).unwrap();
        for (source, response) in [
            (
                mouse,
                Response::HeadsetState {
                    device_id: "mouse".into(),
                    state: headset,
                },
            ),
            (centurion, Response::HidppStates(vec![])),
        ] {
            let (mut a, _, events, _t) = app();
            let id = source.id.clone();
            a.editor.snapshot.devices = vec![source];
            events
                .send(worker::Event::Reply {
                    request: Some(Request::ProbeDevice {
                        device_id: id.clone(),
                    }),
                    result: Ok(response),
                })
                .unwrap();
            a.receive();
            assert!(a.readings.hidpp.is_empty() && a.readings.headsets.is_empty());
            assert!(a.readings.last_read(&id).is_none());
            assert!(a.notice.as_ref().unwrap().1);
        }
    }
    #[test]
    fn review_unexpected_start_reply_unlocks_start_and_allows_retry() {
        let (mut a, requests, events, _t) = app();
        a.editor.snapshot.voice = Default::default();
        let profile_id = a.editor.draft.as_ref().unwrap().id;
        let request = Request::StartMicrophone {
            source: "synthetic".into(),
            profile_id,
            device_id: "headset".into(),
            expected_revision: 1,
        };
        a.send(request.clone());
        assert!(a.mic_start_pending);
        requests.recv().unwrap();
        events
            .send(worker::Event::Reply {
                request: Some(request.clone()),
                result: Ok(camera_reply("headset")),
            })
            .unwrap();
        a.receive();
        assert!(
            !a.mic_start_pending,
            "Rejected Start reply must release its pending UI state"
        );
        assert!(a.notice.as_ref().unwrap().1);
        assert!(a.readings.cameras.is_empty());
        a.send(request);
        assert!(matches!(
            requests.recv().unwrap(),
            Request::StartMicrophone { .. }
        ));
        assert!(a.mic_start_pending);
    }
    #[test]
    fn confirmed_start_clears_the_previous_start_error() {
        let (mut app, requests, events, _state) = app();
        app.editor.snapshot.voice = Default::default();
        let start = Request::StartMicrophone {
            source: "synthetic".into(),
            profile_id: app.editor.draft.as_ref().unwrap().id,
            device_id: "headset".into(),
            expected_revision: 1,
        };
        for phase in ["Failed", "Waiting for audio"] {
            app.send(start.clone());
            assert!(matches!(
                requests.recv().unwrap(),
                Request::StartMicrophone { .. }
            ));
            let mut snapshot = app.editor.snapshot.clone();
            snapshot.voice.phase = phase.into();
            snapshot.voice.input = "synthetic".into();
            snapshot.voice.settings = Some(crate::voice::VoiceSettingsStatus {
                profile_id: app.editor.draft.as_ref().unwrap().id,
                device_id: "headset".into(),
                revision: 1,
                update_pending: false,
                automatic_source_serial: None,
                selected_source_serial: None,
            });
            events
                .send(worker::Event::Reply {
                    request: Some(start.clone()),
                    result: Ok(Response::Snapshot(Box::new(snapshot))),
                })
                .unwrap();
            app.receive();
            assert!(!app.mic_start_pending);
            assert_eq!(
                app.notice.as_ref().is_some_and(|(_, error)| *error),
                phase == "Failed"
            );
        }
    }

    #[test]
    fn review_canonical_root_child_and_empty_scans_are_accepted() {
        use crate::devices::{
            hidpp_controls::HidppState,
            registry::{ProbedDevice, endpoint_device},
        };
        let source = review_hidpp_source("receiver");
        let state = HidppState {
            identity: Some("unit".into()),
            ..Default::default()
        };
        let root = ProbedDevice {
            device: endpoint_device(&source, 255, &state),
            state: state.clone(),
        };
        let child = ProbedDevice {
            device: endpoint_device(&source, 1, &state),
            state,
        };
        for (target, entries, expected) in [
            (
                "receiver".to_owned(),
                vec![root.clone()],
                Some("receiver".to_owned()),
            ),
            (
                "receiver".to_owned(),
                vec![child.clone()],
                Some(child.device.id.clone()),
            ),
            (
                child.device.id.clone(),
                vec![child.clone()],
                Some(child.device.id.clone()),
            ),
            ("receiver".to_owned(), vec![], None),
        ] {
            let (mut a, requests, events, _t) = app();
            a.editor.snapshot.devices = vec![source.clone(), child.device.clone()];
            events
                .send(worker::Event::Reply {
                    request: Some(Request::ProbeDevice {
                        device_id: target.clone(),
                    }),
                    result: Ok(Response::HidppStates(entries)),
                })
                .unwrap();
            a.receive();
            assert!(
                !a.notice.as_ref().unwrap().1,
                "target={target}, notice={:?}",
                a.notice
            );
            assert!(a.readings.last_read(&target).is_some());
            assert!(matches!(requests.try_recv().unwrap(), Request::Snapshot));
            if let Some(expected) = expected {
                assert!(a.readings.hidpp.contains_key(&expected));
            }
        }
    }
    #[test]
    fn upgrade_prompt_preserves_dirty_draft_and_clears_after_matching_snapshot() {
        let (mut a, _, events, _t) = app();
        a.connected = true;
        a.editor.draft.as_mut().unwrap().name = "Unsaved edits".into();
        a.editor.dirty = true;
        let draft = a.editor.draft.clone();
        let notice = crate::client::upgrade::UpgradeNotice {
            peer: crate::client::upgrade::ServicePeer {
                pid: 123,
                uid: 1000,
                device: 1,
                inode: 2,
            },
            reason: "Older service is processing microphone audio".into(),
            can_restart: true,
        };
        events
            .send(worker::Event::Reply {
                request: None,
                result: Err(Error::Upgrade(Box::new(notice)).into()),
            })
            .unwrap();
        a.receive();
        assert!(!a.connected);
        assert!(a.upgrade.as_ref().is_some_and(|n| n.can_restart));
        assert!(a.notice.is_none());
        assert!(a.editor.dirty);
        assert_eq!(a.editor.draft, draft);
        let snapshot = a.editor.snapshot.clone();
        events
            .send(worker::Event::Reply {
                request: Some(Request::Snapshot),
                result: Ok(Response::Snapshot(Box::new(snapshot))),
            })
            .unwrap();
        a.receive();
        assert!(a.connected && a.upgrade.is_none());
        assert!(a.editor.dirty);
        assert_eq!(a.editor.draft, draft);
    }
    #[test]
    fn a_reachable_device_error_keeps_the_service_connected() {
        let (mut a, _, events, _t) = app();
        a.connected = true;
        events
            .send(worker::Event::Reply {
                request: Some(Request::ProbeDevice {
                    device_id: "headset".into(),
                }),
                result: Err(Error::Remote {
                    kind: "unavailable".into(),
                    message: "Read permission denied".into(),
                }
                .into()),
            })
            .unwrap();
        a.receive();
        assert!(a.connected);
        assert!(a.upgrade.is_none());
        assert!(a.notice.as_ref().unwrap().0.contains("permission"));
    }
    #[test]
    fn active_framing_refresh_waits_for_a_held_camera_drag() {
        let (mut app, requests, events, _root) = app();
        let mut camera = camera_device("camera");
        camera.usb_id = "046d:0944".into();
        let mut snapshot = app.editor.snapshot.clone();
        snapshot.devices = vec![camera];
        events
            .send(worker::Event::Reply {
                request: None,
                result: Ok(Response::Snapshot(Box::new(snapshot))),
            })
            .unwrap();
        app.receive();
        app.page = Page::Device;
        app.tab = DeviceTab::Image;
        app.editor.selected_device = Some("camera".into());
        let at = std::time::SystemTime::now();
        let response = Response::CameraControls {
            device_id: "camera".into(),
            connection: "fixture-connection-1".into(),
            controls: vec![crate::camera::CameraControl {
                id: crate::camera::SHOW_MODE,
                name: "Show mode".into(),
                kind: 2,
                minimum: 0,
                maximum: 1,
                step: 1,
                default: 0,
                current: Some(1),
                flags: 0,
                menu: Default::default(),
            }],
        };
        app.readings.observe(&response, at);
        let epoch = app.readings.connection_epoch("camera").unwrap();
        app.automatic.reconcile(
            &[automatic::ReadState {
                id: "camera".into(),
                epoch,
                stamp: Some(at),
                interval: automatic::CAMERA_FRAMING_INTERVAL,
            }],
            std::time::Instant::now() - std::time::Duration::from_secs(2),
        );
        let ctx = egui::Context::default();
        ctx.set_dragged_id(egui::Id::unique("held-camera-slider"));
        app.automatic_reads(&ctx);
        assert!(requests.try_recv().is_err());
        assert_eq!(app.pending, 0);
        ctx.stop_dragging();
        app.automatic_reads(&ctx);
        assert!(
            matches!(requests.try_recv(), Ok(Request::AutomaticReadDevice { device_id, connection_epoch }) if device_id == "camera" && connection_epoch == epoch)
        );
    }

    #[test]
    fn automatic_camera_read_populates_controls_without_touching_a_dirty_draft_or_toast() {
        let (mut a, requests, events, _t) = app();
        let mut snapshot = a.editor.snapshot.clone();
        snapshot.devices = vec![camera_device("camera")];
        events
            .send(worker::Event::Reply {
                request: None,
                result: Ok(Response::Snapshot(Box::new(snapshot))),
            })
            .unwrap();
        a.receive();
        a.editor.draft.as_mut().unwrap().name = "Unsaved edits".into();
        a.editor.dirty = true;
        let draft = a.editor.draft.clone();
        a.notice = Some(("Previous manual feedback".into(), false));
        a.automatic_reads(&egui::Context::default());
        let request = requests.try_recv().expect("initial camera getter");
        assert!(
            matches!(&request,Request::AutomaticReadDevice{device_id,..} if device_id=="camera")
        );
        events
            .send(worker::Event::Reply {
                request: Some(request),
                result: Ok(camera_reply("camera")),
            })
            .unwrap();
        a.receive();
        assert_eq!(a.readings.cameras["camera"].len(), 1);
        assert_eq!(a.editor.draft, draft);
        assert!(a.editor.dirty);
        assert_eq!(a.notice.as_ref().unwrap().0, "Previous manual feedback");
        a.automatic_reads(&egui::Context::default());
        assert!(requests.try_recv().is_err());
    }
    #[test]
    fn automatic_reply_from_before_observed_reconnect_cannot_restore_old_controls() {
        let (mut a, requests, events, _t) = app();
        let mut snapshot = a.editor.snapshot.clone();
        snapshot.devices = vec![camera_device("camera")];
        events
            .send(worker::Event::Reply {
                request: None,
                result: Ok(Response::Snapshot(Box::new(snapshot.clone()))),
            })
            .unwrap();
        a.receive();
        a.automatic_reads(&egui::Context::default());
        let old = requests.try_recv().unwrap();
        let mut disconnected = snapshot.clone();
        disconnected.devices.clear();
        for snapshot in [disconnected, snapshot] {
            events
                .send(worker::Event::Reply {
                    request: None,
                    result: Ok(Response::Snapshot(Box::new(snapshot))),
                })
                .unwrap();
        }
        events
            .send(worker::Event::Reply {
                request: Some(old.clone()),
                result: Ok(camera_reply("camera")),
            })
            .unwrap();
        a.receive();
        assert!(!a.readings.cameras.contains_key("camera"));
        a.automatic_reads(&egui::Context::default());
        let fresh = requests.try_recv().unwrap();
        assert_ne!(
            automatic::ticket(Some(&old)),
            automatic::ticket(Some(&fresh))
        );
        events
            .send(worker::Event::Reply {
                request: Some(old),
                result: Ok(camera_reply("camera")),
            })
            .unwrap();
        a.receive();
        assert_eq!(
            a.pending, 1,
            "duplicate old reply must not acknowledge the current read"
        );
        assert!(!a.readings.cameras.contains_key("camera"));
        events
            .send(worker::Event::Reply {
                request: Some(fresh),
                result: Ok(camera_reply("camera")),
            })
            .unwrap();
        a.receive();
        assert_eq!(a.pending, 0);
        assert!(a.readings.cameras.contains_key("camera"));
    }
    #[test]
    fn pending_user_action_defers_automatic_reads_and_unsupported_devices_are_skipped() {
        let (mut a, requests, events, _t) = app();
        let mut snapshot = a.editor.snapshot.clone();
        snapshot.devices = vec![camera_device("camera")];
        let mut unsupported = camera_device("wheel");
        unsupported.kind = "WHEEL".into();
        unsupported.usb_id = "046d:ffff".into();
        snapshot.devices.push(unsupported);
        events
            .send(worker::Event::Reply {
                request: None,
                result: Ok(Response::Snapshot(Box::new(snapshot))),
            })
            .unwrap();
        a.receive();
        a.pending = 1;
        a.automatic_reads(&egui::Context::default());
        assert!(requests.try_recv().is_err());
        a.pending = 0;
        a.automatic_reads(&egui::Context::default());
        let request = requests.try_recv().unwrap();
        assert!(
            matches!(&request,Request::AutomaticReadDevice{device_id,..} if device_id=="camera")
        );
        events
            .send(worker::Event::Reply {
                request: Some(request),
                result: Ok(camera_reply("camera")),
            })
            .unwrap();
        a.receive();
        a.automatic_reads(&egui::Context::default());
        assert!(requests.try_recv().is_err());
    }
    #[test]
    fn automatic_read_failure_keeps_an_actionable_reason_without_a_recurring_toast() {
        let (mut a, requests, events, _t) = app();
        let mut snapshot = a.editor.snapshot.clone();
        snapshot.devices = vec![camera_device("camera")];
        events
            .send(worker::Event::Reply {
                request: None,
                result: Ok(Response::Snapshot(Box::new(snapshot))),
            })
            .unwrap();
        a.receive();
        a.notice = Some(("Previous manual feedback".into(), false));
        a.automatic_reads(&egui::Context::default());
        let request = requests.try_recv().unwrap();
        events
            .send(worker::Event::Reply {
                request: Some(request),
                result: Err(Error::Remote {
                    kind: "permission".into(),
                    message: "Permission denied opening the camera controls".into(),
                }
                .into()),
            })
            .unwrap();
        a.receive();
        assert_eq!(
            a.readings.error_detail("camera"),
            Some("Permission denied opening the camera controls")
        );
        assert!(!a.readings.cameras.contains_key("camera"));
        assert!(a.connected);
        assert_eq!(a.notice.as_ref().unwrap().0, "Previous manual feedback");
    }
    #[test]
    fn confirmed_offline_headset_invalidates_controls_and_recovers_on_the_same_receiver() {
        headset_recovers_after_offline_reply(false, "046d:0af7");
        headset_recovers_after_offline_reply(false, "046d:0b18");
    }

    #[test]
    fn manual_refresh_rearms_headset_polling_after_generic_retries_stop() {
        headset_recovers_after_offline_reply(true, "046d:0af7");
        headset_recovers_after_offline_reply(true, "046d:0b18");
    }

    fn headset_recovers_after_offline_reply(manual: bool, usb_id: &str) {
        let (mut app, _, events, _t) = app();
        let mut headset = camera_device("headset");
        headset.kind = "HEADSET".into();
        headset.usb_id = usb_id.into();
        headset.hid_path = Some("/dev/hidraw77".into());
        let id = headset.id.clone();
        let mut snapshot = app.editor.snapshot.clone();
        snapshot.devices = vec![headset];
        events
            .send(worker::Event::Reply {
                request: None,
                result: Ok(Response::Snapshot(Box::new(snapshot))),
            })
            .unwrap();
        app.receive();
        let state = Response::HeadsetState {
            device_id: id.clone(),
            state: crate::devices::centurion::HeadsetState {
                battery: Some(62),
                charging: false,
                sidetone: (usb_id == "046d:0af7").then_some(40),
                sleep_minutes: (usb_id == "046d:0af7").then_some(15),
                battery_saver: None,
                mic_led: None,
                hardware_mic_muted: None,
                prompt_frequency: None,
                prompt_sound: None,
                onboard_eq: None,
                onboard_parametric_eq: None,
                onboard_parametric_slots: None,
                onboard_parametric_names: Default::default(),
                lighting: None,
                signature_lighting: Default::default(),
                diagnostics: Vec::new(),
            },
        };
        let observed = std::time::SystemTime::now();
        app.readings.observe(&state, observed);
        let epoch = app.readings.connection_epoch(&id).unwrap();
        let now = std::time::Instant::now();
        app.automatic.reconcile(
            &[automatic::ReadState {
                id: id.clone(),
                epoch,
                stamp: Some(observed),
                interval: crate::desktop::automatic::DEVICE_INTERVAL,
            }],
            now,
        );
        let due = now + std::time::Duration::from_secs(30);
        let first = app.automatic.next(Some(&id), due).unwrap();
        let request = Request::AutomaticReadDevice {
            device_id: id.clone(),
            connection_epoch: epoch,
        };
        let offline_read = if manual {
            app.automatic.complete(&first, false, due);
            for delay in [2, 7] {
                let at = due + std::time::Duration::from_secs(delay);
                let retry = app.automatic.next(Some(&id), at).unwrap();
                app.automatic.complete(&retry, false, at);
            }
            assert!(app.automatic.wait(due).is_none());
            Request::ProbeDevice {
                device_id: id.clone(),
            }
        } else {
            request.clone()
        };
        let before_reply = std::time::Instant::now();
        events
            .send(worker::Event::Reply {
                request: Some(offline_read),
                result: Err(Error::Remote {
                    kind: crate::protocol::RemoteError::HEADSET_OFFLINE.into(),
                    message: Error::HeadsetOffline.to_string(),
                }
                .into()),
            })
            .unwrap();
        app.receive();
        assert_eq!(
            app.readings.status(&id),
            Some("Headset offline · will retry automatically")
        );
        assert!(!app.readings.headsets.contains_key(&id));
        assert!(!app.readings.proof.contains_key(&id));
        assert_eq!(app.readings.last_read(&id), Some(observed));
        assert!(app.connected && app.notice.is_none());
        assert!(
            app.automatic
                .next(Some(&id), before_reply + std::time::Duration::from_secs(29))
                .is_none()
        );
        let retry = app
            .automatic
            .next(
                Some(&id),
                std::time::Instant::now() + std::time::Duration::from_secs(30),
            )
            .unwrap();
        assert_eq!(retry.epoch, epoch);
        app.readings.loading(&id);
        assert_eq!(
            app.readings.status(&id),
            Some("Headset offline · will retry automatically")
        );
        events
            .send(worker::Event::Reply {
                request: Some(request),
                result: Ok(state),
            })
            .unwrap();
        app.receive();
        assert_eq!(app.readings.connection_epoch(&id), Some(epoch));
        assert!(app.readings.status(&id).is_none());
        assert_eq!(app.readings.headsets[&id].battery, Some(62));
        assert_eq!(
            app.readings.headsets[&id].sidetone,
            (usb_id == "046d:0af7").then_some(40)
        );
    }

    #[test]
    fn coalesced_hotplug_waits_for_discovery_then_rereads_an_unchanged_camera_identity() {
        let (mut a, requests, events, _t) = app();
        let mut camera = camera_device("046d:086b:usb-path:abcd:devices/pci/usb1/1-2");
        camera.usb_id = "046d:086b".into();
        let mut snapshot = a.editor.snapshot.clone();
        snapshot.devices = vec![camera.clone()];
        events
            .send(worker::Event::Reply {
                request: None,
                result: Ok(Response::Snapshot(Box::new(snapshot.clone()))),
            })
            .unwrap();
        a.receive();
        a.readings.observe(
            &Response::CameraControls {
                connection: "fixture-connection-1".into(),
                device_id: camera.id.clone(),
                controls: vec![],
            },
            std::time::SystemTime::now(),
        );
        a.automatic_reads(&egui::Context::default());
        assert!(requests.try_recv().is_err());
        events
            .send(worker::Event::DevicesChanged(worker::TopologyChanges {
                paths: vec!["/sys/devices/pci/usb1/1-2".into()],
                ..Default::default()
            }))
            .unwrap();
        a.receive();
        assert!(!a.readings.cameras.contains_key(&camera.id));
        a.automatic_reads(&egui::Context::default());
        assert!(
            requests.try_recv().is_err(),
            "wait for the debounced discovery snapshot"
        );
        events
            .send(worker::Event::Reply {
                request: None,
                result: Ok(Response::Snapshot(Box::new(snapshot))),
            })
            .unwrap();
        a.receive();
        a.automatic_reads(&egui::Context::default());
        assert!(
            matches!(requests.try_recv(),Ok(Request::AutomaticReadDevice{device_id,..}) if device_id==camera.id)
        );
    }
}
