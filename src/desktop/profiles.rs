use super::*;
use crate::devices::script_inputs::ScriptInputKind;

fn profile_devices(profile: &Profile) -> std::collections::BTreeSet<&str> {
    profile
        .devices
        .keys()
        .chain(profile.button_macros.keys())
        .chain(profile.button_mappings.keys())
        .chain(
            profile
                .script
                .as_ref()
                .and_then(|script| script.gaming_keyboard.as_ref()),
        )
        .chain(
            profile
                .script
                .as_ref()
                .and_then(|script| script.gaming_mouse.as_ref()),
        )
        .map(String::as_str)
        .collect()
}

fn script_input_picker(
    ui: &mut egui::Ui,
    devices: &[crate::devices::Device],
    kind: ScriptInputKind,
    selected: &mut Option<String>,
) -> bool {
    let (label, none, disconnected) = match kind {
        ScriptInputKind::Keyboard => (
            "Gaming-key events",
            "Keyboard handles G/M keys",
            "Disconnected keyboard",
        ),
        ScriptInputKind::Mouse => (
            "Mouse-button events",
            "No mouse selected",
            "Disconnected mouse",
        ),
    };
    let text = selected
        .as_ref()
        .map(|id| {
            devices
                .iter()
                .find(|device| &device.id == id)
                .map_or(disconnected, |device| device.name.as_str())
        })
        .unwrap_or(none);
    let mut choice = selected.clone();
    ui.horizontal(|ui| {
        ui.label(label);
        egui::ComboBox::from_id_salt(("script_input", kind.device_kind()))
            .selected_text(text)
            .show_ui(ui, |ui| {
                ui.selectable_value(&mut choice, None, none);
                for device in devices.iter().filter(|device| {
                    device.kind == kind.device_kind()
                        && device.hidpp.as_ref().is_some_and(|address| {
                            address.reports.long || address.reports.very_long
                        })
                }) {
                    ui.selectable_value(&mut choice, Some(device.id.clone()), &device.name);
                }
            });
    });
    if choice == *selected {
        return false;
    }
    *selected = choice;
    true
}

fn profile_assignment_count(profile: &Profile) -> usize {
    profile.bindings.len()
        + profile
            .button_macros
            .values()
            .map(|buttons| buttons.len())
            .sum::<usize>()
        + profile
            .button_mappings
            .values()
            .map(|buttons| buttons.len())
            .sum::<usize>()
}

impl App {
    pub(super) fn profile_sidebar(&mut self, ui: &mut egui::Ui) {
        egui::Panel::left("profile_list")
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
                    ui.label(title("Profiles", 18.));
                    if ui.button("Import").clicked() {
                        self.json_buffer.clear();
                        self.json_export = false;
                        self.json_draft_copy = false;
                        self.json_open = true;
                    }
                    if ui
                        .add(widgets::primary("+"))
                        .on_hover_text("New profile")
                        .clicked()
                    {
                        self.new_profile = "New profile".into();
                        self.new_profile();
                    }
                });
                ui.add_space(12.);
                egui::ScrollArea::vertical()
                    .id_salt("profiles_list")
                    .max_height((ui.available_height() - 170.).max(80.))
                    .show(ui, |ui| {
                        for p in self.editor.snapshot.profiles.clone() {
                            let chosen = self.editor.draft.as_ref().is_some_and(|d| d.id == p.id);
                            let devices = profile_devices(&p).len();
                            let noun = if devices == 1 { "device" } else { "devices" };
                            let text = format!(
                                "{}{}\n{devices} {noun} · revision {}",
                                p.name,
                                if self.editor.snapshot.active_profile() == Some(p.id) {
                                    " · Active"
                                } else {
                                    ""
                                },
                                p.revision
                            );
                            if widgets::row(ui, text, chosen, 52.).clicked() {
                                self.switch_profile(p.id);
                            }
                        }
                    });
                ui.add_space((ui.available_height() - 136.).max(8.));
                ui.scope(|ui| {
                    card().show(ui, |ui| {
                        ui.vertical(|ui| {
                            ui.set_width(238.);
                            ui.label(title("Persistent profile", 13.));
                            ui.label(
                                RichText::new("Stays active when you switch applications.")
                                    .small()
                                    .color(MUTED),
                            );
                            let id = self.editor.snapshot.persistent_profile;
                            egui::ComboBox::from_id_salt("persistent_profile")
                                .width(238.)
                                .selected_text(
                                    id.and_then(|id| {
                                        self.editor.snapshot.profiles.iter().find(|p| p.id == id)
                                    })
                                    .map(|p| p.name.as_str())
                                    .unwrap_or("None"),
                                )
                                .show_ui(ui, |ui| {
                                    if ui.selectable_label(id.is_none(), "None").clicked() {
                                        self.send(Request::SetPersistentProfile { id: None });
                                    }
                                    for p in self.editor.snapshot.profiles.clone() {
                                        if ui.selectable_label(id == Some(p.id), &p.name).clicked()
                                        {
                                            self.send(Request::SetPersistentProfile {
                                                id: Some(p.id),
                                            });
                                        }
                                    }
                                });
                        });
                    });
                });
            });
    }
    pub(super) fn profiles(&mut self, ui: &mut egui::Ui) {
        let Some(mut p) = self.editor.draft.clone() else {
            ui.heading("Create your first profile");
            ui.label("Keep device settings and assignments together locally.");
            ui.text_edit_singleline(&mut self.new_profile);
            if ui.add(widgets::primary("Create profile")).clicked() {
                self.new_profile();
            }
            return;
        };
        let mut changed = false;
        let mut show_script = false;
        ui.horizontal_wrapped(|ui| {
            ui.label(title(&p.name, 24.));
            if self.editor.snapshot.active_profile() == Some(p.id) {
                ui.colored_label(
                    OK,
                    if self.editor.snapshot.foreground_profile == Some(p.id) {
                        "Active · foreground app"
                    } else {
                        "Active"
                    },
                );
            }
            if ui
                .add_enabled(
                    !self.editor.dirty && self.pending == 0 && p.revision > 0,
                    egui::Button::new("Duplicate"),
                )
                .clicked()
            {
                self.send(Request::DuplicateProfile {
                    id: p.id,
                    name: format!("{} copy", p.name.chars().take(75).collect::<String>()),
                });
            }
            if ui
                .add_enabled(p.revision > 0, egui::Button::new("Export saved"))
                .clicked()
            {
                self.json_draft_copy = false;
                self.send(Request::ExportProfile { id: p.id });
            }
            if ui
                .add_enabled(self.editor.dirty, egui::Button::new("Export draft copy"))
                .clicked()
            {
                self.export_draft_copy();
            }
            if ui
                .add_enabled(
                    self.can_save_edited_copy(),
                    egui::Button::new("Save edited copy"),
                )
                .clicked()
            {
                self.save_edited_copy();
            }
            if ui.button(RichText::new("Delete").color(DANGER)).clicked() {
                self.delete_profile = Some(p.id);
            }
        });
        ui.add_space(12.);
        card().show(ui, |ui| {
            use crate::protocol::ApplicationDetection;
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.label(RichText::new("Profile name").small().color(MUTED));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.link(if p.script.is_some() { "Edit Lua script" } else { "Add Lua script" }).clicked() {
                        if p.script.is_none() {
                            p.script = Some(Box::new(crate::model::ProfileScript {
                                source: "function OnEvent(event, arg, family)\n    if event == \"PROFILE_ACTIVATED\" then\n        OutputLogMessage(\"Profile active\\n\")\n    end\nend".into(),
                                enabled: false,
                                gaming_keyboard: None,
                                gaming_mouse: None,
                            }));
                            changed = true;
                        }
                        show_script = true;
                    }
                });
            });
            changed |= ui.add(egui::TextEdit::singleline(&mut p.name).desired_width(f32::INFINITY)).changed();
            ui.label(RichText::new("Application executable or Steam App ID").small().color(MUTED));
            let mut application = p.application.clone().unwrap_or_default();
            let link_changed = ui.allocate_ui_with_layout(
                egui::vec2(ui.available_width(), ui.spacing().interact_size.y),
                egui::Layout::right_to_left(egui::Align::Center),
                |ui| {
                    if ui.button("Steam library").clicked() {
                        self.steam_picker.open(p.id, ui.ctx());
                    }
                    ui.add(egui::TextEdit::singleline(&mut application).hint_text("/usr/bin/… or steam:730").desired_width(f32::INFINITY)).changed()
                },
            ).inner;
            if link_changed {
                p.application = (!application.trim().is_empty()).then_some(application);
                p.apply_on_activation &= p.application.is_some();
                p.follow_playback_eq &= p.application.is_some();
                p.follow_microphone &= p.application.is_some();
                p.follow_camera &= p.application.is_some();
                p.follow_wheel_range &= p.application.is_some();
                changed = true;
            }
            let status = match self.editor.snapshot.application_detection {
                ApplicationDetection::Unconfigured => "Save an absolute executable path or choose an app from your Steam library.",
                ApplicationDetection::Waiting => "Connecting to foreground application detection…",
                ApplicationDetection::Unavailable => "Foreground application detection is unavailable in this session. Use Make active.",
                ApplicationDetection::Ready if self.editor.snapshot.persistent_profile.is_some() => "The persistent profile takes priority over application links.",
                ApplicationDetection::Ready => "The foreground app uses its linked profile. Make active sets the fallback.",
            };
            ui.label(RichText::new(status).small().color(MUTED));
            if self.editor.snapshot.application_detection != ApplicationDetection::Ready
                && crate::application_focus::wayland_session()
                && crate::application_focus::gnome::is_desktop()
            {
                ui.horizontal_wrapped(|ui| {
                    if ui.button("Install GNOME integration").clicked() {
                        self.notice = Some(match crate::application_focus::gnome::install() {
                            Ok(()) => (
                                "Sign out and back in, then enable Logilux App Profiles in Extensions.".into(),
                                false,
                            ),
                            Err(error) => (format!("Could not install GNOME integration. {error}"), true),
                        });
                    }
                    ui.label(RichText::new("GNOME app links require the Logilux App Profiles extension.").small().color(MUTED));
                });
            }
            if p.application.as_deref().is_some_and(|link| crate::application_link::ApplicationLink::parse(link).is_none()) {
                ui.label(RichText::new("Enter an absolute path or a Steam link such as steam:730.").small().color(CAUTION));
            }
            if p.application.is_some() {
                changed |= ui.checkbox(&mut p.apply_on_activation, "Apply device settings when active")
                    .on_hover_text("Switch HID++ mouse and keyboard settings and white light power, brightness and temperature when both profiles have saved values.")
                    .changed();
                changed |= ui.checkbox(&mut p.follow_playback_eq, "Use saved playback EQ when active")
                    .on_hover_text("Switch a running EQ to this profile's saved curve when the output and audio format match.")
                    .changed();
                changed |= ui.checkbox(&mut p.follow_microphone, "Use saved microphone processing when active")
                    .on_hover_text("Switch a running microphone to the processing saved for the same device.")
                    .changed();
                changed |= ui.checkbox(&mut p.follow_camera, "Apply saved camera settings when active")
                    .on_hover_text("Use saved camera settings while this app is in the foreground. Leaving it restores the previous camera values.")
                    .changed();
                changed |= ui.checkbox(&mut p.follow_wheel_range, "Apply saved steering range when active")
                    .on_hover_text("Switch to this game's saved steering range. Save a range for the same wheel in the desktop fallback profile.")
                    .changed();
            }
            if p.follow_button_macros || !p.button_macros.is_empty() {
                changed |= ui.checkbox(&mut p.follow_button_macros, "Arm saved button macros when active")
                    .on_hover_text("Arm the buttons saved in Assignments. Changing the active profile restores those buttons.")
                    .changed();
            }
            if p.follow_button_mappings || !p.button_mappings.is_empty() {
                changed |= ui.checkbox(&mut p.follow_button_mappings, "Apply saved button mappings when active")
                    .on_hover_text("Use this profile's native targets and restore the previous mappings when the profile changes.")
                    .changed();
            }
        });
        if let Some(script) = p.script.as_mut() {
            ui.add_space(16.);
            let mut remove = false;
            let panel = card().show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    ui.label(title("Lua script", 19.));
                    if ui.button("Remove script").clicked() { remove = true; }
                });
                changed |= ui.checkbox(&mut script.enabled, "Run script when this profile is active").changed();
                ui.label(RichText::new("Scripts run only after Save profile. Review imported scripts before enabling them.").small().color(MUTED));
                changed |= ui.add(egui::TextEdit::multiline(&mut script.source)
                    .code_editor().desired_rows(12).desired_width(f32::INFINITY)
                    .char_limit(crate::profile_script::MAX_SOURCE_BYTES)).changed();
                if !crate::profile_script::valid_source(&script.source) {
                    ui.colored_label(CAUTION, "Enter Lua source up to 64 KiB before saving.");
                }
                ui.label(RichText::new("Available: profile and button events, named macros, key and mouse input, M-key banks, mouse-button state, logging and Sleep.").small().color(MUTED));
                changed |= script_input_picker(ui, &self.editor.snapshot.devices, ScriptInputKind::Keyboard, &mut script.gaming_keyboard);
                if script.gaming_keyboard.is_some() {
                    ui.label(RichText::new("While the script is active, G/M keys go to Logilux. Stopping the script returns control to the keyboard.").small().color(MUTED));
                }
                changed |= script_input_picker(ui, &self.editor.snapshot.devices, ScriptInputKind::Mouse, &mut script.gaming_mouse);
                if script.gaming_mouse.is_some() {
                    ui.label(RichText::new("Mouse buttons keep their saved behavior. Primary button events require EnablePrimaryMouseButtonEvents(true).").small().color(MUTED));
                }
                if let Some(status) = self.editor.snapshot.script_status.as_ref().filter(|status| status.profile_id == p.id) {
                    use crate::profile_script::ScriptPhase;
                    let (state, color) = match status.phase {
                        ScriptPhase::Starting => ("Starting", CAUTION),
                        ScriptPhase::Active => ("Active", OK),
                        ScriptPhase::Stopped => ("Stopped", MUTED),
                        ScriptPhase::Failed => ("Failed", DANGER),
                    };
                    ui.horizontal(|ui| { ui.label("Script status"); ui.colored_label(color, state); });
                    if let Some(error) = &status.error { ui.colored_label(DANGER, error); }
                    if status.gaming_keys_active {
                        ui.colored_label(OK, "Gaming keys listening");
                    }
                    if let Some(error) = &status.gaming_keys_error { ui.colored_label(CAUTION, error); }
                    if status.mouse_buttons_active { ui.colored_label(OK, "Mouse buttons listening"); }
                    if let Some(error) = &status.mouse_buttons_error { ui.colored_label(CAUTION, error); }
                    ui.label(label("SCRIPT LOG"));
                    egui::ScrollArea::vertical().id_salt("profile-script-log").max_height(160.).show(ui, |ui| {
                        if status.log.is_empty() { ui.label(RichText::new("No script output").color(MUTED)); }
                        else { ui.add(egui::Label::new(mono(&status.log, 11.5)).wrap()); }
                    });
                }
            });
            if show_script {
                panel.response.scroll_to_me(Some(egui::Align::Min));
            }
            if remove {
                p.script = None;
                changed = true;
            }
        }
        ui.add_space(16.);
        card().show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(label("SAVED IN THIS PROFILE"));
            for id in profile_devices(&p) {
                let d = self
                    .editor
                    .snapshot
                    .devices
                    .iter()
                    .find(|d| d.id == id)
                    .cloned();
                ui.horizontal_wrapped(|ui| {
                    ui.label(d.as_ref().map(|d| d.name.as_str()).unwrap_or(id));
                    if let Some(d) = d {
                        if ui.button("Open device ›").clicked() {
                            self.open_device(d.id, presentation::Section::Overview);
                        }
                    } else {
                        ui.label(RichText::new("Disconnected").small().color(MUTED));
                    }
                });
                ui.separator();
            }
            let assignments = profile_assignment_count(&p);
            let noun = if assignments == 1 {
                "assignment"
            } else {
                "assignments"
            };
            ui.label(mono(
                format!("{assignments} {noun} · revision {}", p.revision),
                11.5,
            ));
        });
        if changed {
            self.editor.draft = Some(p);
            self.editor.dirty = true;
        }
    }
    pub(super) fn dialogs(&mut self, ctx: &egui::Context) {
        if self.json_open {
            let mut close = false;
            let r = egui::Modal::new(egui::Id::unique("profile_json")).show(ctx, |ui| {
                ui.set_width((ctx.content_rect().width() - 96.).min(680.));
                ui.heading(if self.json_export {
                    if self.json_draft_copy { "Export draft copy" } else { "Export saved profile" }
                } else {
                    "Import profile"
                });
                ui.label(if self.json_export {
                    if self.json_draft_copy {
                        "Contains your edited settings and assignments. Import creates a separate recovery profile."
                    } else { "Copy this JSON for a portable backup of the saved profile." }
                } else {
                    "Paste an exported profile. Existing IDs will not be overwritten."
                });
                egui::ScrollArea::vertical()
                    .max_height((ctx.content_rect().height() - 250.).max(120.))
                    .show(ui, |ui| {
                        if self.json_export {
                            ui.add(
                                egui::TextEdit::multiline(&mut self.json_buffer.as_str())
                                    .code_editor()
                                    .desired_rows(16)
                                    .desired_width(f32::INFINITY),
                            );
                        } else {
                            ui.add(
                                egui::TextEdit::multiline(&mut self.json_buffer)
                                    .code_editor()
                                    .desired_rows(16)
                                    .desired_width(f32::INFINITY),
                            );
                        }
                    });
                ui.horizontal(|ui| {
                    if self.json_export {
                        if ui.add(widgets::primary("Copy JSON")).clicked() {
                            ctx.copy_text(self.json_buffer.clone());
                        }
                    } else if widgets::action(ui, self.foreground_idle(), "Import profile").clicked() {
                        self.send(Request::ImportProfile {
                            json: self.json_buffer.clone(),
                        });
                    }
                    if ui.button("Close").clicked() {
                        close = true;
                    }
                });
            });
            if close || r.should_close() {
                self.json_open = false;
            }
        }
        if let Some(id) = self.delete_profile {
            let focus = self.dialog_focus != Some(id);
            self.dialog_focus = Some(id);
            let mut close = false;
            let response = egui::Modal::new(egui::Id::unique("delete_profile")).show(ctx, |ui| {
                ui.set_width(420.);
                ui.heading("Delete profile?");
                ui.label(
                    "This removes the saved local profile. Export it first if you need a backup.",
                );
                ui.horizontal(|ui| {
                    let keep = ui.button("Keep profile");
                    if focus {
                        keep.request_focus();
                    }
                    if keep.clicked() {
                        close = true;
                    }
                    if ui
                        .add_enabled(
                            self.pending == 0,
                            egui::Button::new(RichText::new("Delete profile").color(DANGER)),
                        )
                        .clicked()
                    {
                        self.send(Request::DeleteProfile { id });
                        close = true;
                    }
                });
            });
            if close || response.should_close() {
                self.delete_profile = None;
                self.dialog_focus = None;
            }
        }
        if let Some(id) = self.delete_macro {
            let focus = self.dialog_focus != Some(id);
            self.dialog_focus = Some(id);
            let mut close = false;
            let response = egui::Modal::new(egui::Id::unique("delete_macro")).show(ctx, |ui| {
                ui.heading("Delete macro?");
                ui.label("Existing assignments to this macro will need updating.");
                ui.horizontal(|ui| {
                    let keep = ui.button("Keep macro");
                    if focus {
                        keep.request_focus();
                    }
                    if keep.clicked() {
                        close = true;
                    }
                    if ui
                        .button(RichText::new("Delete macro").color(DANGER))
                        .clicked()
                    {
                        self.send(Request::DeleteMacro { id });
                        close = true;
                    }
                });
            });
            if close || response.should_close() {
                self.delete_macro = None;
                self.dialog_focus = None;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn summary_includes_devices_with_only_native_button_mappings() {
        let mut profile = Profile::new("Imported mappings").unwrap();
        profile
            .button_mappings
            .insert("mouse".into(), [(0xc3, 0x50), (0xc4, 0xc4)].into());

        assert_eq!(profile_devices(&profile), ["mouse"].into());
        assert_eq!(profile_assignment_count(&profile), 2);
    }
}
