use super::*;
impl App {
    fn catalogue_rows(&mut self, ui: &mut egui::Ui, models: &[presentation::CatalogueModel]) {
        ui.label(label(format!("{} MODELS", models.len())));
        egui::ScrollArea::vertical()
            .id_salt("catalogue_models")
            .max_height((ui.available_height() - 8.).max(200.))
            .show(ui, |ui| {
                for m in models {
                    let selected = self.catalogue_selected.as_ref() == Some(&m.model_id);
                    let text = format!(
                        "{}\n{} · {}",
                        m.name,
                        m.kind,
                        m.usb_ids.first().map(String::as_str).unwrap_or("No USB ID")
                    );
                    if ui
                        .add_sized(
                            [ui.available_width(), 56.],
                            egui::Button::new(text)
                                .selected(selected)
                                .stroke(egui::Stroke::NONE),
                        )
                        .clicked()
                    {
                        self.catalogue_selected = Some(m.model_id.clone());
                    }
                }
            });
    }
    fn catalogue_detail(&mut self, ui: &mut egui::Ui) {
        let Some(m) = self
            .catalogue_models
            .iter()
            .find(|m| Some(&m.model_id) == self.catalogue_selected.as_ref())
            .cloned()
        else {
            ui.label("Choose a model to inspect its definition.");
            return;
        };
        card().show(ui,|ui|{ui.set_width(ui.available_width());artwork::draw(ui,&m.kind,egui::vec2(ui.available_width(),154.));ui.label(title(&m.name,18.));ui.label(label(&m.kind));widgets::badge(ui,presentation::model_support(&m,&self.editor.snapshot,&self.readings));ui.label(RichText::new("Recognition is separate from implemented controls. Device pages show per-feature support after connecting and reading.").small().color(MUTED));ui.separator();ui.label(label("USB IDS"));for id in &m.usb_ids{ui.label(mono(id,11.5));}ui.label(label("MODEL ID"));ui.add(egui::Label::new(mono(&m.model_id,10.5)).wrap());ui.label(label("CATALOGUE CAPABILITIES"));for cap in &m.capabilities{ui.label(RichText::new(cap).small());}ui.separator();if let Some(d)=self.editor.snapshot.devices.iter().find(|d|d.model_id==m.model_id).cloned()&&ui.button("Open connected device ›").clicked(){self.open_device(d.id,presentation::Section::Overview);}ui.hyperlink_to("Report this device","https://github.com/jonasthim/logilux/issues/new?template=device-support.yml");});
    }
    pub(super) fn catalogue(&mut self, ui: &mut egui::Ui) {
        ui.heading("Catalogue");
        ui.label(
            RichText::new(format!(
                "{} model definitions · recognition does not mean every control is implemented.",
                self.catalogue_models.len()
            ))
            .color(MUTED),
        );
        ui.add_space(12.);
        ui.add(
            egui::TextEdit::singleline(&mut self.catalogue_query)
                .hint_text("Search models, device types, USB IDs…")
                .desired_width(f32::INFINITY),
        );
        let mut kinds = std::collections::BTreeMap::<String, usize>::new();
        for m in &self.catalogue_models {
            *kinds.entry(m.kind.clone()).or_default() += 1;
        }
        let wide = ui.available_width() > 1000.;
        if !wide {
            egui::ComboBox::from_id_salt("catalogue_type")
                .selected_text(self.catalogue_kind.as_deref().unwrap_or("All devices"))
                .show_ui(ui, |ui| {
                    ui.selectable_value(&mut self.catalogue_kind, None, "All devices");
                    for (k, n) in &kinds {
                        ui.selectable_value(
                            &mut self.catalogue_kind,
                            Some(k.clone()),
                            format!("{k} · {n}"),
                        );
                    }
                });
        }
        let filtered = presentation::filter_catalogue(
            &self.catalogue_models,
            &self.catalogue_query,
            self.catalogue_kind.as_deref(),
        )
        .into_iter()
        .cloned()
        .collect::<Vec<_>>();
        if !filtered
            .iter()
            .any(|m| Some(&m.model_id) == self.catalogue_selected.as_ref())
        {
            self.catalogue_selected = filtered.first().map(|m| m.model_id.clone());
        }
        let width = ui.available_width();
        ui.add_space(10.);
        ui.horizontal_top(|ui| {
            if wide {
                ui.allocate_ui_with_layout(
                    egui::vec2(200., 500.),
                    egui::Layout::top_down(egui::Align::LEFT),
                    |ui| {
                        ui.set_width(200.);
                        ui.label(label("DEVICE TYPE"));
                        if ui
                            .selectable_label(
                                self.catalogue_kind.is_none(),
                                format!("All devices · {}", self.catalogue_models.len()),
                            )
                            .clicked()
                        {
                            self.catalogue_kind = None;
                        }
                        for (k, n) in &kinds {
                            if ui
                                .selectable_label(
                                    self.catalogue_kind.as_ref() == Some(k),
                                    format!("{k} · {n}"),
                                )
                                .clicked()
                            {
                                self.catalogue_kind = Some(k.clone());
                            }
                        }
                    },
                );
            }
            let detail = if wide { 316. } else { 280. };
            let results = width - detail - if wide { 220. } else { 10. };
            ui.allocate_ui_with_layout(
                egui::vec2(results, 500.),
                egui::Layout::top_down(egui::Align::LEFT),
                |ui| {
                    ui.set_width(results);
                    if filtered.is_empty() {
                        ui.label(title("No matching models", 18.));
                        ui.label("Try a model name or USB ID, or clear the type filter.");
                        if ui.button("Clear filters").clicked() {
                            self.catalogue_query.clear();
                            self.catalogue_kind = None;
                        }
                    } else {
                        self.catalogue_rows(ui, &filtered);
                    }
                },
            );
            ui.allocate_ui_with_layout(
                egui::vec2(detail, 500.),
                egui::Layout::top_down(egui::Align::LEFT),
                |ui| {
                    ui.set_width(detail);
                    self.catalogue_detail(ui);
                },
            );
        });
    }
}
