use super::*;
impl App {
    pub(super) fn command_palette(&mut self, ctx: &egui::Context) {
        if !self.palette_open {
            return;
        }
        let down = ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::ArrowDown));
        let up = ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::ArrowUp));
        let enter = ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Enter));
        let mut choice = None;
        let r = egui::Modal::new(egui::Id::unique("command_palette")).show(ctx, |ui| {
            ui.set_width((ctx.content_rect().width() - 96.).min(640.));
            ui.label(title("Go to…", 18.));
            let input = ui.add(
                egui::TextEdit::singleline(&mut self.palette_query)
                    .hint_text("Search pages, devices, macros and voice presets…")
                    .desired_width(f32::INFINITY),
            );
            if self.palette_focus {
                input.request_focus();
                self.palette_focus = false;
            }
            if input.changed() {
                self.palette_index = 0;
            }
            let results = presentation::search_commands(&self.editor.snapshot, &self.palette_query);
            if !results.is_empty() {
                if down {
                    self.palette_index = (self.palette_index + 1) % results.len();
                }
                if up {
                    self.palette_index = (self.palette_index + results.len() - 1) % results.len();
                }
                self.palette_index = self.palette_index.min(results.len() - 1);
                if enter {
                    choice = Some(results[self.palette_index].destination.clone());
                }
            }
            egui::ScrollArea::vertical()
                .id_salt("palette_results")
                .max_height((ctx.content_rect().height() - 270.).clamp(120., 360.))
                .show(ui, |ui| {
                    if results.is_empty() {
                        ui.label("No results. Try a device name, page or preset.");
                    }
                    for (i, c) in results.iter().enumerate() {
                        let row = ui.add_sized(
                            [ui.available_width(), 48.],
                            egui::Button::new(format!("{}\n{}", c.label, c.path))
                                .selected(i == self.palette_index)
                                .stroke(egui::Stroke::NONE),
                        );
                        if (up || down) && i == self.palette_index {
                            row.scroll_to_me(Some(egui::Align::Center));
                        }
                        if row.clicked() {
                            choice = Some(c.destination.clone());
                        }
                    }
                });
            ui.separator();
            ui.label(
                RichText::new("↑ ↓ Navigate     Enter Open     Esc Close     Ctrl K Search")
                    .small()
                    .color(MUTED),
            );
        });
        if let Some(destination) = choice {
            self.palette_open = false;
            self.navigate(destination);
        } else if r.should_close() {
            self.palette_open = false;
        }
    }
}
