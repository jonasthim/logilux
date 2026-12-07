mod artwork;
mod camera;
mod devices;
mod headphones;
mod macros;
mod presentation;
mod settings;
mod theme;
mod voice;
mod voice_effects;
mod widgets;
mod worker;
use crate::{
    error::{Error, Result},
    model::*,
    protocol::*,
    view_model::EditorState,
};
use eframe::egui::{self, RichText};
use std::{
    path::PathBuf,
    sync::mpsc::{Receiver, Sender},
};
use theme::*;
#[derive(Clone, Copy, PartialEq, Eq)]
enum Page {
    Devices,
    Device,
    Profiles,
    Macros,
    Presets,
    Community,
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
}
struct App {
    editor: EditorState,
    page: Page,
    tab: DeviceTab,
    tx: Sender<Request>,
    rx: Receiver<worker::Event>,
    pending: usize,
    connected: bool,
    notice: Option<(String, bool)>,
    new_profile: String,
    macro_draft: Option<MacroDefinition>,
    macro_dirty: bool,
    key_code: u16,
    json_open: bool,
    json_buffer: String,
    json_export: bool,
    delete_profile: Option<uuid::Uuid>,
    state_dir: PathBuf,
    live_headset: Option<(String, crate::devices::centurion::HeadsetState)>,
    live_camera: Option<(String, Vec<crate::camera::CameraControl>)>,
    audio_selection: String,
    audio_volume: u8,
    microphone_selection: String,
    voice_cleanup: bool,
}
pub fn run(state: PathBuf) -> Result<()> {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("Logilux")
            .with_inner_size([1180., 780.])
            .with_min_inner_size([940., 640.]),
        ..Default::default()
    };
    eframe::run_native(
        "Logilux",
        options,
        Box::new(move |cc| {
            configure(&cc.egui_ctx);
            let (tx, rx) = worker::spawn(state.clone(), cc.egui_ctx.clone());
            Ok(Box::new(App {
                editor: EditorState::default(),
                page: Page::Devices,
                tab: DeviceTab::Acoustics,
                tx,
                rx,
                pending: 0,
                connected: false,
                notice: None,
                new_profile: "Desktop".into(),
                macro_draft: None,
                macro_dirty: false,
                key_code: 57,
                json_open: false,
                json_buffer: String::new(),
                json_export: false,
                delete_profile: None,
                state_dir: state,
                live_headset: None,
                live_camera: None,
                audio_selection: String::new(),
                audio_volume: 70,
                microphone_selection: String::new(),
                voice_cleanup: false,
            }))
        }),
    )
    .map_err(|e| Error::Unavailable(format!("Desktop window: {e}")))
}
impl App {
    fn send(&mut self, request: Request) {
        if self.tx.send(request).is_ok() {
            self.pending += 1;
        } else {
            self.notice = Some((
                "Device service worker stopped. Relaunch the app.".into(),
                true,
            ));
        }
    }
    fn save(&mut self) {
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
            if event.request.is_some() {
                self.pending = self.pending.saturating_sub(1);
            }
            match event.result {
                Err(error) => {
                    if event.request.is_none() {
                        self.connected = false;
                    }
                    self.notice = Some((error, true));
                }
                Ok(response) => {
                    self.connected = true;
                    match response {
                        Response::Snapshot(snapshot) => {
                            let snapshot = *snapshot;
                            if let Some(Request::SaveProfile { profile, .. }) = &event.request {
                                self.editor.acknowledge_save(profile, snapshot);
                                self.notice = Some(("Profile saved".into(), false));
                            } else if let Some(Request::DeleteProfile { id }) = &event.request {
                                self.editor.acknowledge_delete(*id, snapshot);
                            } else {
                                self.editor.reconcile(snapshot);
                            }
                            if let Some(Request::SaveMacro { definition }) = &event.request {
                                if let Some(current) = &mut self.macro_draft
                                    && current.id == definition.id
                                {
                                    if current == definition {
                                        self.macro_dirty = false;
                                    }
                                    if let Some(saved) = self
                                        .editor
                                        .snapshot
                                        .macros
                                        .iter()
                                        .find(|m| m.id == definition.id)
                                    {
                                        current.revision = saved.revision;
                                    }
                                }
                                self.notice = Some(("Macro saved".into(), false));
                            }
                            if !self.macro_dirty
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
                            if let Some(Request::DeleteMacro { id }) = &event.request
                                && self.macro_draft.as_ref().is_some_and(|m| m.id == *id)
                            {
                                self.macro_draft = None;
                                self.macro_dirty = false;
                            }
                        }
                        Response::ProfileCreated(profile) => {
                            let message = format!("Created profile {}", profile.name);
                            if let Some(Request::DuplicateProfile { id, .. }) = &event.request {
                                self.editor.acknowledge_created(*id, profile);
                            }
                            self.notice = Some((message, false));
                            self.send(Request::Snapshot);
                        }
                        Response::ProfileExport(json) => {
                            self.json_buffer = json;
                            self.json_export = true;
                            self.json_open = true;
                        }
                        Response::Applied(report) => {
                            let mut lines = report.applied;
                            let failed =
                                !report.errors.is_empty() || !report.unavailable.is_empty();
                            lines.extend(report.unavailable);
                            lines.extend(report.errors);
                            self.notice = Some((lines.join("\n"), failed));
                            self.send(Request::Snapshot);
                        }
                        Response::HidppStates(entries) => {
                            self.notice = Some((
                                format!("Read {} HID++ device endpoint(s)", entries.len()),
                                false,
                            ));
                            self.send(Request::Snapshot);
                        }
                        Response::HeadsetState { device_id, state } => {
                            self.live_headset = Some((device_id, state));
                            self.notice = Some(("Live headset settings read".into(), false));
                            self.send(Request::Snapshot);
                        }
                        Response::CameraControls {
                            device_id,
                            controls,
                        } => {
                            self.live_camera = Some((device_id, controls));
                            self.notice = Some(("Camera controls read".into(), false));
                        }
                        Response::Message(message) => {
                            self.notice = Some((message, false));
                            self.send(Request::Snapshot);
                        }
                    }
                }
            }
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
    fn switch_profile(&mut self, id: uuid::Uuid) {
        if self.editor.dirty {
            self.notice = Some((
                "Save or discard your current edits before switching profiles.".into(),
                true,
            ));
        } else {
            self.editor.select_profile(id);
        }
    }
    fn sidebar(&mut self, ui: &mut egui::Ui) {
        use widgets::{Icon, icon_button};
        egui::Panel::left("navigation")
            .exact_size(72.)
            .resizable(false)
            .frame(egui::Frame::new().fill(BASE).inner_margin(egui::Margin {
                left: 14,
                right: 14,
                top: 12,
                bottom: 16,
            }))
            .show(ui, |ui| {
                if self.page == Page::Device {
                    if icon_button(ui, Icon::Back, "All devices", false).clicked() {
                        self.page = Page::Devices;
                    }
                    ui.add_space(20.);
                    let kind = self
                        .editor
                        .snapshot
                        .devices
                        .iter()
                        .find(|d| Some(&d.id) == self.editor.selected_device.as_ref())
                        .map(|d| d.kind.as_str())
                        .unwrap_or("");
                    let mut tabs = match kind {
                        "HEADSET" | "SPEAKER" | "MICROPHONE" => vec![
                            (DeviceTab::Acoustics, Icon::Headphones, "Headphones"),
                            (DeviceTab::Microphone, Icon::Microphone, "Microphone"),
                            (DeviceTab::Lighting, Icon::Lighting, "Lighting preferences"),
                            (DeviceTab::Overview, Icon::Device, "Device settings"),
                        ],
                        "MOUSE" => vec![
                            (DeviceTab::Sensitivity, Icon::Device, "Sensitivity"),
                            (DeviceTab::Assignments, Icon::Assignments, "Assignments"),
                            (DeviceTab::Lighting, Icon::Lighting, "LIGHTSYNC"),
                            (DeviceTab::Overview, Icon::Settings, "Device settings"),
                        ],
                        "KEYBOARD" => vec![
                            (DeviceTab::Assignments, Icon::Assignments, "Assignments"),
                            (DeviceTab::Lighting, Icon::Lighting, "LIGHTSYNC"),
                            (DeviceTab::Overview, Icon::Device, "Device settings"),
                        ],
                        _ => vec![
                            (DeviceTab::Overview, Icon::Device, "Device settings"),
                            (DeviceTab::Lighting, Icon::Lighting, "Lighting preferences"),
                        ],
                    };
                    if kind != "MOUSE"
                        && self
                            .editor
                            .selected_device
                            .as_ref()
                            .and_then(|id| self.editor.snapshot.hidpp_states.get(id))
                            .is_some_and(|s| s.report_rate.is_some())
                    {
                        tabs.insert(0, (DeviceTab::Sensitivity, Icon::Device, "Report rate"));
                    }
                    for (tab, icon, label) in tabs {
                        if icon_button(ui, icon, label, self.tab == tab).clicked() {
                            self.tab = tab;
                        }
                    }
                } else {
                    for (page, icon, label) in [
                        (Page::Devices, Icon::Home, "Devices"),
                        (Page::Profiles, Icon::Profiles, "Games & profiles"),
                        (Page::Macros, Icon::Macro, "Macros"),
                        (Page::Presets, Icon::Presets, "Presets"),
                        (Page::Community, Icon::Community, "Community"),
                    ] {
                        if icon_button(ui, icon, label, self.page == page).clicked() {
                            self.page = page;
                        }
                        ui.add_space(6.);
                    }
                }
                ui.with_layout(egui::Layout::bottom_up(egui::Align::LEFT), |ui| {
                    if icon_button(
                        ui,
                        Icon::Settings,
                        "Application settings",
                        self.page == Page::Settings,
                    )
                    .clicked()
                    {
                        self.page = Page::Settings;
                    }
                });
            });
    }
    fn topbar(&mut self, ui: &mut egui::Ui) {
        use widgets::{Icon, icon_button};
        egui::Panel::top("topbar")
            .exact_size(90.)
            .resizable(false)
            .frame(egui::Frame::new().fill(BASE).inner_margin(egui::Margin {
                left: 26,
                right: 28,
                top: 18,
                bottom: 14,
            }))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    if self.page == Page::Device {
                        let name = self
                            .editor
                            .snapshot
                            .devices
                            .iter()
                            .find(|d| Some(&d.id) == self.editor.selected_device.as_ref())
                            .map(|d| d.name.clone())
                            .unwrap_or_else(|| "Device".into());
                        ui.add_space(70.);
                        ui.allocate_ui_with_layout(
                            egui::vec2(
                                (ui.available_width()
                                    - if matches!(
                                        self.editor.snapshot.voice.phase.as_str(),
                                        "Processing" | "Waiting for audio"
                                    ) {
                                        580.
                                    } else {
                                        480.
                                    })
                                .max(230.),
                                44.,
                            ),
                            egui::Layout::left_to_right(egui::Align::Center),
                            |ui| {
                                ui.add(egui::Label::new(title(name, 28.)).truncate());
                            },
                        );
                    } else {
                        ui.label(title("Logilux", 30.));
                        ui.label(RichText::new("for Logitech gear").small().color(MUTED));
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if icon_button(ui, Icon::Refresh, "Refresh devices and settings", false)
                            .clicked()
                        {
                            self.send(Request::Snapshot);
                        }
                        let (dot, response) =
                            ui.allocate_exact_size(egui::vec2(12., 20.), egui::Sense::hover());
                        ui.painter().circle_filled(
                            dot.center(),
                            3.,
                            if self.connected { ACCENT } else { MUTED },
                        );
                        response.on_hover_text(if self.connected {
                            "Service connected"
                        } else {
                            "Connecting to service"
                        });
                        let profiles = self.editor.snapshot.profiles.clone();
                        let label = self
                            .editor
                            .draft
                            .as_ref()
                            .map(|p| p.name.as_str())
                            .unwrap_or("Choose profile");
                        let (_, choice) = widgets::profile_picker(
                            ui,
                            label,
                            &profiles,
                            self.editor.draft.as_ref().map(|p| p.id),
                        );
                        if let Some(id) = choice {
                            self.switch_profile(id);
                        }
                        if matches!(
                            self.editor.snapshot.voice.phase.as_str(),
                            "Processing" | "Waiting for audio"
                        ) && ui
                            .button("Stop mic")
                            .on_hover_text("Stop microphone capture")
                            .clicked()
                        {
                            self.send(Request::StopMicrophone);
                        }
                        if self.editor.dirty {
                            ui.label(RichText::new("Unsaved").small().color(ACCENT));
                        }
                        if self.pending > 0 {
                            ui.spinner();
                        }
                    });
                });
            });
    }
    fn profiles(&mut self, ui: &mut egui::Ui) {
        ui.heading("Games & profiles");
        ui.label(
            RichText::new("Keep device settings and assignments together for each application.")
                .color(MUTED),
        );
        ui.add_space(14.);
        let persistent = self.editor.snapshot.persistent_profile;
        let persistent_name = persistent
            .and_then(|id| self.editor.snapshot.profiles.iter().find(|p| p.id == id))
            .map(|p| p.name.clone())
            .unwrap_or_else(|| "None".into());
        ui.horizontal(|ui| {
            ui.label("Persistent profile");
            ui.add_enabled_ui(self.pending == 0, |ui| {
                egui::ComboBox::from_id_salt("persistent_profile")
                    .selected_text(persistent_name)
                    .show_ui(ui, |ui| {
                        if ui.selectable_label(persistent.is_none(), "None").clicked() {
                            self.send(Request::SetPersistentProfile { id: None });
                        }
                        for p in self.editor.snapshot.profiles.clone() {
                            if ui
                                .selectable_label(persistent == Some(p.id), &p.name)
                                .clicked()
                            {
                                self.send(Request::SetPersistentProfile { id: Some(p.id) });
                            }
                        }
                    });
            });
        });
        ui.label(RichText::new("A persistent profile stays selected. Foreground application detection is still in progress; profiles can be selected manually.").small().color(MUTED));
        ui.add_space(14.);
        ui.horizontal(|ui| {
            ui.add(
                egui::TextEdit::singleline(&mut self.new_profile)
                    .hint_text("Profile name")
                    .desired_width(240.),
            );
            if ui
                .add_enabled(self.pending == 0, egui::Button::new("Create profile"))
                .clicked()
            {
                self.new_profile();
            }
            if ui.button("Import JSON").clicked() {
                self.json_buffer.clear();
                self.json_export = false;
                self.json_open = true;
            }
        });
        ui.add_space(16.);
        if self.editor.snapshot.profiles.is_empty() {
            ui.add_space(20.);
            ui.heading("Create your first profile");
            ui.label(
                "Name a profile above, then add your device settings. Everything is saved locally.",
            );
            return;
        }
        ui.columns(2,|columns|{
   for profile in self.editor.snapshot.profiles.clone(){let chosen=self.editor.draft.as_ref().is_some_and(|p|p.id==profile.id);let active=self.editor.snapshot.selected==Some(profile.id);if columns[0].add_sized([columns[0].available_width(),42.],egui::Button::new(format!("{}{}",profile.name,if active{"  • active"}else{""})).selected(chosen)).clicked(){self.switch_profile(profile.id);}}
   let ui=&mut columns[1];if let Some(mut profile)=self.editor.draft.clone(){let mut changed=false;ui.label("Profile name");changed|=ui.text_edit_singleline(&mut profile.name).changed();ui.label("Application executable (optional)");let mut application=profile.application.clone().unwrap_or_default();if ui.text_edit_singleline(&mut application).changed(){profile.application=if application.trim().is_empty(){None}else{Some(application)};changed=true;}
    ui.label(RichText::new("Automatic application switching is not connected yet. Use Make active to select a profile manually.").small().color(MUTED));
    ui.add_space(12.);let mut save=false;ui.horizontal(|ui|{save=ui.add_enabled(self.pending==0,egui::Button::new("Save profile")).clicked();if ui.button("Discard edits").clicked(){self.editor.discard();}
if ui.add_enabled(!self.editor.dirty&&profile.revision>0,egui::Button::new(if self.editor.snapshot.persistent_profile.is_some() { "Activate and release persistent profile" } else { "Make active" })).clicked(){self.send(Request::SelectProfile{id:profile.id});}});
    ui.horizontal(|ui|{if ui.add_enabled(profile.revision>0,egui::Button::new("Export JSON")).clicked(){self.send(Request::ExportProfile{id:profile.id});}
if ui.add_enabled(!self.editor.dirty&&self.pending==0&&profile.revision>0,egui::Button::new("Duplicate profile")).clicked(){
 let name=format!("{} copy",profile.name.chars().take(75).collect::<String>());
 self.send(Request::DuplicateProfile{id:profile.id,name});
}
if ui.button("Delete profile").clicked(){self.delete_profile=Some(profile.id);}});
    ui.add_space(12.);ui.label(format!("{} configured devices · {} assignments",profile.devices.len(),profile.bindings.len()));
    if changed{self.editor.draft=Some(profile);self.editor.dirty=true;}
if save{self.save();}
   }
  });
    }
    fn dialogs(&mut self, ctx: &egui::Context) {
        if self.json_open {
            let mut open = true;
            let mut close = false;
            egui::Window::new(if self.json_export{"Export profile"}else{"Import profile"}).open(&mut open).default_width(680.).show(ctx,|ui|{
   ui.label(if self.json_export{"Copy this JSON to keep a portable backup of the saved profile."}else{"Paste an exported profile. Existing IDs are preserved and will not be overwritten."});ui.add(egui::TextEdit::multiline(&mut self.json_buffer).code_editor().desired_rows(18).desired_width(f32::INFINITY));ui.horizontal(|ui|{if self.json_export{if ui.button("Copy JSON").clicked(){ui.ctx().copy_text(self.json_buffer.clone());}}else if ui.button("Import profile").clicked(){self.send(Request::ImportProfile{json:self.json_buffer.clone()});close=true;}
if ui.button("Close").clicked(){close=true;}});
  });
            self.json_open = open && !close;
        }
        if let Some(id) = self.delete_profile {
            egui::Window::new("Delete profile?").collapsible(false).resizable(false).show(ctx,|ui|{ui.label("This removes the saved local profile. Export it first if you need a backup.");ui.horizontal(|ui|{if ui.button("Delete profile").clicked(){self.send(Request::DeleteProfile{id});self.delete_profile=None;}
if ui.button("Keep profile").clicked(){self.delete_profile=None;}});});
        }
    }
}
impl eframe::App for App {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        self.receive();
        if ui
            .ctx()
            .input_mut(|input| input.consume_key(egui::Modifiers::CTRL, egui::Key::S))
        {
            if self.page == Page::Macros {
                if let Some(definition) = self.macro_draft.clone() {
                    match definition.validate() {
                        Ok(()) => self.send(Request::SaveMacro { definition }),
                        Err(e) => self.notice = Some((e.to_string(), true)),
                    }
                }
            } else {
                self.save();
            }
        }
        self.topbar(ui);
        self.sidebar(ui);
        self.device_footer(ui);
        egui::CentralPanel::default()
            .frame(egui::Frame::new().fill(BASE).inner_margin(egui::Margin {
                left: 24,
                right: 32,
                top: 12,
                bottom: 24,
            }))
            .show(ui, |ui| {
                if let Some((message, true)) = self.notice.clone() {
                    egui::Frame::new()
                        .fill(egui::Color32::from_rgb(58, 38, 34))
                        .inner_margin(12)
                        .corner_radius(6)
                        .show(ui, |ui| {
                            ui.horizontal_wrapped(|ui| {
                                ui.label(message);
                                if ui.small_button("Dismiss").clicked() {
                                    self.notice = None;
                                }
                            });
                        });
                    ui.add_space(12.);
                }
                egui::ScrollArea::vertical()
                    .id_salt(("content_scroll", self.page as u8, self.tab as u8))
                    .show(ui, |ui| match self.page {
                        Page::Devices => self.home(ui),
                        Page::Device => self.device(ui),
                        Page::Profiles => self.profiles(ui),
                        Page::Macros => self.macro_editor(ui),
                        Page::Presets => self.presets(ui),
                        Page::Community => self.community(ui),
                        Page::Settings => self.settings(ui),
                    });
            });
        if let Some((message, false)) = self.notice.clone() {
            egui::Area::new(egui::Id::unique("success_notice"))
                .anchor(egui::Align2::RIGHT_BOTTOM, [-20., -16.])
                .show(ui.ctx(), |ui| {
                    egui::Frame::new()
                        .fill(PANEL)
                        .inner_margin(10)
                        .corner_radius(4)
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                ui.label(RichText::new(message).small().color(MUTED));
                                if ui.small_button("Dismiss").clicked() {
                                    self.notice = None;
                                }
                            });
                        });
                });
        }
        self.dialogs(ui.ctx());
    }
}
