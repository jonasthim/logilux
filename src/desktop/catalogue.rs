use super::*;

const MODEL_ROW_HEIGHT: f32 = 56.;

impl App {
    fn catalogue_rows(
        &mut self,
        ui: &mut egui::Ui,
        models: &[presentation::CatalogueModel],
        filters_changed: bool,
    ) {
        let noun = if models.len() == 1 { "model" } else { "models" };
        ui.label(
            RichText::new(format!("{} {noun}", models.len()))
                .color(TEXT)
                .strong(),
        );
        let content_height = models.len() as f32 * (MODEL_ROW_HEIGHT + ui.spacing().item_spacing.y);
        let mut results = egui::ScrollArea::vertical()
            .id_salt("catalogue_models")
            .auto_shrink([false, false]);
        if content_height > ui.available_height() {
            results = results
                .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysVisible);
        }
        if filters_changed || models.is_empty() {
            results = results.vertical_scroll_offset(0.);
        }
        results.show(ui, |ui| {
            if models.is_empty() {
                ui.label(title("No matching models", 18.));
                ui.label("Try a model name or USB ID, or clear the type filter.");
                if ui.button("Clear filters").clicked() {
                    self.catalogue_query.clear();
                    self.catalogue_kind = None;
                }
            } else {
                for m in models {
                    let selected = self.catalogue_selected.as_ref() == Some(&m.model_id);
                    let text = format!(
                        "{}\n{} · {}",
                        m.name,
                        presentation::catalogue_kind_label(&m.kind),
                        m.usb_ids.first().map(String::as_str).unwrap_or("No USB ID")
                    );
                    let row = widgets::row(ui, text, selected, MODEL_ROW_HEIGHT);
                    if row.gained_focus() {
                        row.scroll_to_me(None);
                    }
                    if row.clicked() {
                        self.catalogue_selected = Some(m.model_id.clone());
                    }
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
        card().show(ui,|ui|{
ui.set_width(ui.available_width());
artwork::draw(ui,&m.kind,egui::vec2(ui.available_width(),154.));
ui.label(title(&m.name,18.));
ui.label(label(presentation::catalogue_kind_label(&m.kind)));
widgets::badge(ui,presentation::model_support(&m,&self.editor.snapshot,&self.readings));
ui.label(RichText::new("Recognition is separate from implemented controls. Device pages show per-feature support after connecting and reading.").small().color(MUTED));
ui.separator();
if let Some(pairing)=&m.receiver_pairing {
ui.label(label("RECEIVER PAIRING FAMILY"));
ui.label(&pairing.family);
ui.label(label("DEVICE PAIRING ACTION"));
ui.label(pairing.activation.instruction());
if let Some(receiver)=&pairing.receiver_usb_id {
ui.label(label("REQUIRED RECEIVER"));
ui.label(receiver);
}
if pairing.chargepad_compatible {
ui.label("POWERPLAY compatible");
}
ui.separator();
}
ui.label(label("USB IDS"));
for id in &m.usb_ids{
ui.label(mono(id,11.5));
}
ui.label(label("MODEL ID"));
ui.add(egui::Label::new(mono(&m.model_id,10.5)).wrap());
if let Some(family)=&m.receiver_family {
ui.label(label("RECEIVER FAMILY"));
ui.label(family);
}
if !m.capabilities.is_empty() {
ui.label(label("CATALOGUE CAPABILITIES"));
}
for cap in &m.capabilities{
ui.label(RichText::new(cap).small());
}
ui.separator();
if let Some(d)=self.editor.snapshot.devices.iter().find(|d|d.model_id==m.model_id).cloned()&&ui.button("Open connected device ›").clicked(){
self.open_device(d.id,presentation::Section::Overview);
}
ui.hyperlink_to("Report this device","https://github.com/jonasthim/logilux/issues/new?template=device-support.yml");});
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
        let query_changed = ui
            .add(
                egui::TextEdit::singleline(&mut self.catalogue_query)
                    .hint_text("Search models, device types, USB IDs…")
                    .desired_width(f32::INFINITY),
            )
            .changed();
        let previous_kind = self.catalogue_kind.clone();
        let mut counts = std::collections::BTreeMap::<&str, usize>::new();
        for m in &self.catalogue_models {
            *counts.entry(&m.kind).or_default() += 1;
        }
        let mut kinds: Vec<_> = counts
            .into_iter()
            .map(|(kind, count)| {
                (
                    presentation::catalogue_kind_label(kind).to_owned(),
                    kind.to_owned(),
                    count,
                )
            })
            .collect();
        kinds.sort_by_cached_key(|(kind_label, _, _)| kind_label.to_ascii_lowercase());
        let wide = ui.available_width() > 1000.;
        if !wide {
            egui::ComboBox::from_id_salt("catalogue_type")
                .selected_text(
                    self.catalogue_kind
                        .as_deref()
                        .map(presentation::catalogue_kind_label)
                        .unwrap_or("All devices"),
                )
                .show_ui(ui, |ui| {
                    ui.selectable_value(&mut self.catalogue_kind, None, "All devices");
                    for (kind_label, kind, n) in &kinds {
                        ui.selectable_value(
                            &mut self.catalogue_kind,
                            Some(kind.clone()),
                            format!("{kind_label} · {n}"),
                        );
                    }
                });
        }
        ui.add_space(10.);
        let size = ui.available_size();
        let gap = ui.spacing().item_spacing.x;
        let sidebar_width = 200.;
        let detail_width = if wide { 316. } else { 280. };
        let results_width =
            size.x - detail_width - gap - if wide { sidebar_width + gap } else { 0. };
        ui.horizontal_top(|ui| {
            if wide {
                ui.allocate_ui_with_layout(
                    egui::vec2(sidebar_width, size.y),
                    egui::Layout::top_down(egui::Align::LEFT),
                    |ui| {
                        ui.set_width(sidebar_width);
                        egui::ScrollArea::vertical()
                            .id_salt("catalogue_types")
                            .show(ui, |ui| {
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
                                for (kind_label, kind, n) in &kinds {
                                    if ui
                                        .selectable_label(
                                            self.catalogue_kind.as_ref() == Some(kind),
                                            format!("{kind_label} · {n}"),
                                        )
                                        .clicked()
                                    {
                                        self.catalogue_kind = Some(kind.clone());
                                    }
                                }
                            });
                    },
                );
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
            ui.allocate_ui_with_layout(
                egui::vec2(results_width, size.y),
                egui::Layout::top_down(egui::Align::LEFT),
                |ui| {
                    ui.set_width(results_width);
                    self.catalogue_rows(
                        ui,
                        &filtered,
                        query_changed || previous_kind != self.catalogue_kind,
                    );
                },
            );
            ui.allocate_ui_with_layout(
                egui::vec2(detail_width, size.y),
                egui::Layout::top_down(egui::Align::LEFT),
                |ui| {
                    ui.set_width(detail_width);
                    egui::ScrollArea::vertical()
                        .id_salt(("catalogue_detail", &self.catalogue_selected))
                        .show(ui, |ui| self.catalogue_detail(ui));
                },
            );
        });
    }
}
