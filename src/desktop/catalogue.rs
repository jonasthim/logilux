use super::*;
impl App {
    pub(super) fn catalogue(&mut self, ui: &mut egui::Ui) {
        ui.heading("Catalogue");
        ui.label(format!("{} recognised models", self.catalogue_models.len()));
    }
}
