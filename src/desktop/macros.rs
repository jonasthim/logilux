use super::*;
impl App {
    pub(super) fn macro_sidebar(&mut self, ui: &mut egui::Ui) {
        egui::Panel::left("macro_list").exact_size(300.).resizable(false).frame(egui::Frame::new().fill(CHROME).stroke(egui::Stroke::new(1.,LINE)).inner_margin(14)).show(ui,|ui|{
ui.horizontal(|ui|{
ui.label(title("Macros",18.));
if ui.add(widgets::primary("+ New")).clicked(){
if self.macro_dirty{
self.notice=Some(("Save or discard the current macro first.".into(),true));
}
else{
self.macro_draft=Some(MacroDefinition::new("New macro"));
self.macro_dirty=true;
}
}
}
);
ui.add_space(12.);
egui::ScrollArea::vertical().max_height((ui.available_height()-110.).max(80.)).show(ui,|ui|{
for m in self.editor.snapshot.macros.clone(){
if ui.add_sized([ui.available_width(),40.],egui::Button::new(format!("{} · {} steps",m.name,m.steps.len())).selected(self.macro_draft.as_ref().is_some_and(|d|d.id==m.id)).stroke(egui::Stroke::NONE)).clicked(){
self.navigate(presentation::Destination::Macro{
id:m.id}
);
}
}
}
);
ui.with_layout(egui::Layout::bottom_up(egui::Align::LEFT),|ui|{
ui.label(RichText::new("Playback needs /dev/uinput. Physical recording and while-held triggers are not connected yet.").small().color(MUTED));
}
);
}
);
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
                                if ui.button("Discard").clicked() {
                                    self.macro_draft = self
                                        .macro_draft
                                        .as_ref()
                                        .and_then(|d| {
                                            self.editor
                                                .snapshot
                                                .macros
                                                .iter()
                                                .find(|m| m.id == d.id)
                                        })
                                        .cloned();
                                    self.macro_dirty = false;
                                }
                                if widgets::action(
                                    ui,
                                    self.macro_dirty && self.pending == 0,
                                    "Save macro",
                                )
                                .clicked()
                                    && let Some(d) = self.macro_draft.clone()
                                {
                                    match d.validate() {
                                        Ok(()) => self.send(Request::SaveMacro { definition: d }),
                                        Err(e) => self.notice = Some((e.to_string(), true)),
                                    }
                                }
                            });
                        });
                });
            });
    }
    pub(super) fn macro_editor(&mut self, ui: &mut egui::Ui) {
        let Some(mut d) = self.macro_draft.clone() else {
            ui.heading("Build your first macro");
            ui.label("Create a named key sequence with explicit timing and playback mode.");
            return;
        };
        let before = d.clone();
        ui.horizontal_wrapped(|ui| {
            ui.label(title(&d.name, 24.));
            ui.add_enabled(false, egui::Button::new("Record"))
                .on_hover_text("Physical input recording is not connected yet.");
            if ui.button("Stop playback").clicked() {
                self.send(Request::CancelMacro);
            }
            if ui
                .add_enabled(
                    !self.macro_dirty && self.editor.snapshot.macros.iter().any(|m| m.id == d.id),
                    egui::Button::new("Run saved macro"),
                )
                .clicked()
            {
                self.send(Request::RunMacro { id: d.id });
            }
            if ui.button(RichText::new("Delete").color(DANGER)).clicked() {
                self.delete_macro = Some(d.id);
            }
        });
        if let Some(s) = &self.editor.snapshot.macro_status {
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
                RepeatMode::WhileHeld => "While held (requires trigger)",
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
                                ui.label("Text (layout support pending)");
                                ui.text_edit_singleline(text);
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
