use eframe::egui::{self, Color32, FontFamily, FontId, Stroke, TextStyle};
pub const BASE: Color32 = Color32::from_rgb(16, 21, 28);
pub const PANEL: Color32 = Color32::from_rgb(24, 32, 42);
pub const RAISED: Color32 = Color32::from_rgb(32, 43, 56);
pub const ACCENT: Color32 = Color32::from_rgb(93, 200, 219);
pub const TEXT: Color32 = Color32::from_rgb(228, 237, 243);
pub const MUTED: Color32 = Color32::from_rgb(145, 164, 181);
pub const LINE: Color32 = Color32::from_rgb(47, 64, 80);
pub fn configure(ctx: &egui::Context) {
    ctx.set_theme(egui::Theme::Dark);
    ctx.all_styles_mut(|s| {
        s.visuals.panel_fill = BASE;
        s.visuals.window_fill = PANEL;
        s.visuals.extreme_bg_color = BASE;
        s.visuals.faint_bg_color = RAISED;
        s.visuals.override_text_color = Some(TEXT);
        s.visuals.weak_text_color = Some(MUTED);
        s.visuals.selection.bg_fill = Color32::from_rgb(35, 91, 105);
        s.visuals.selection.stroke = Stroke::new(1., ACCENT);
        s.visuals.widgets.inactive.bg_fill = RAISED;
        s.visuals.widgets.inactive.weak_bg_fill = RAISED;
        s.visuals.widgets.hovered.bg_fill = Color32::from_rgb(44, 68, 83);
        s.visuals.widgets.hovered.weak_bg_fill = Color32::from_rgb(44, 68, 83);
        s.visuals.widgets.active.bg_fill = Color32::from_rgb(35, 91, 105);
        s.visuals.widgets.active.weak_bg_fill = Color32::from_rgb(35, 91, 105);
        s.visuals.widgets.noninteractive.bg_stroke = Stroke::new(1., LINE);
        s.spacing.item_spacing = egui::vec2(12., 10.);
        s.spacing.button_padding = egui::vec2(14., 9.);
        s.spacing.interact_size.y = 34.;
        s.text_styles.insert(
            TextStyle::Heading,
            FontId::new(28., FontFamily::Proportional),
        );
        s.text_styles
            .insert(TextStyle::Body, FontId::new(15., FontFamily::Proportional));
        s.text_styles
            .insert(TextStyle::Small, FontId::new(12., FontFamily::Proportional));
        s.text_styles.insert(
            TextStyle::Button,
            FontId::new(15., FontFamily::Proportional),
        );
    });
}
