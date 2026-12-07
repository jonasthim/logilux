use eframe::egui::{self, Color32, FontFamily, FontId, Stroke, TextStyle};
pub const BASE: Color32 = Color32::from_rgb(8, 8, 8);
pub const PANEL: Color32 = Color32::from_rgb(32, 32, 32);
pub const RAISED: Color32 = Color32::from_rgb(48, 48, 48);
pub const ACCENT: Color32 = Color32::from_rgb(0, 184, 237);
pub const TEXT: Color32 = Color32::from_rgb(241, 241, 241);
pub const MUTED: Color32 = Color32::from_rgb(157, 157, 157);
pub const LINE: Color32 = Color32::from_rgb(56, 56, 56);
pub fn title(text: impl Into<String>, size: f32) -> egui::RichText {
    egui::RichText::new(text).font(FontId::new(size, FontFamily::Name("Fira Medium".into())))
}
pub fn configure(ctx: &egui::Context) {
    let mut fonts = egui::FontDefinitions::default();
    fonts.font_data.insert(
        "Fira".into(),
        egui::FontData::from_static(include_bytes!("../../assets/fonts/FiraSans-Regular.ttf"))
            .into(),
    );
    fonts.font_data.insert(
        "Fira Medium".into(),
        egui::FontData::from_static(include_bytes!("../../assets/fonts/FiraSans-Medium.ttf"))
            .into(),
    );
    fonts
        .families
        .get_mut(&FontFamily::Proportional)
        .unwrap()
        .insert(0, "Fira".into());
    fonts.families.insert(
        FontFamily::Name("Fira Medium".into()),
        vec!["Fira Medium".into(), "Fira".into()],
    );
    ctx.set_fonts(fonts);
    ctx.set_theme(egui::Theme::Dark);
    ctx.all_styles_mut(|s| {
        s.visuals.panel_fill = BASE;
        s.visuals.window_fill = PANEL;
        s.visuals.extreme_bg_color = BASE;
        s.visuals.faint_bg_color = RAISED;
        s.visuals.override_text_color = Some(TEXT);
        s.visuals.weak_text_color = Some(MUTED);
        s.visuals.selection.bg_fill = Color32::from_rgb(0, 97, 124);
        s.visuals.selection.stroke = Stroke::new(1., ACCENT);
        s.visuals.widgets.inactive.bg_fill = RAISED;
        s.visuals.widgets.inactive.weak_bg_fill = RAISED;
        s.visuals.widgets.inactive.fg_stroke = Stroke::new(1., TEXT);
        s.visuals.widgets.inactive.bg_stroke = Stroke::NONE;
        s.visuals.widgets.hovered.bg_fill = Color32::from_gray(64);
        s.visuals.widgets.hovered.weak_bg_fill = Color32::from_gray(64);
        s.visuals.widgets.hovered.fg_stroke = Stroke::new(1.5, TEXT);
        s.visuals.widgets.active.bg_fill = Color32::from_rgb(0, 112, 145);
        s.visuals.widgets.active.weak_bg_fill = Color32::from_rgb(0, 112, 145);
        s.visuals.widgets.active.fg_stroke = Stroke::new(1.5, TEXT);
        s.visuals.widgets.noninteractive.bg_stroke = Stroke::new(1., LINE);
        s.visuals.handle_shape = egui::style::HandleShape::Circle;
        s.visuals.slider_trailing_fill = false;
        for w in [
            &mut s.visuals.widgets.inactive,
            &mut s.visuals.widgets.hovered,
            &mut s.visuals.widgets.active,
        ] {
            w.corner_radius = egui::CornerRadius::same(3);
        }
        s.spacing.item_spacing = egui::vec2(12., 10.);
        s.spacing.button_padding = egui::vec2(14., 8.);
        s.spacing.interact_size.y = 20.;
        s.spacing.slider_rail_height = 2.;
        s.spacing.slider_width = 155.;
        s.text_styles.insert(
            TextStyle::Heading,
            FontId::new(28., FontFamily::Name("Fira Medium".into())),
        );
        s.text_styles
            .insert(TextStyle::Body, FontId::new(14., FontFamily::Proportional));
        s.text_styles
            .insert(TextStyle::Small, FontId::new(12., FontFamily::Proportional));
        s.text_styles.insert(
            TextStyle::Button,
            FontId::new(14., FontFamily::Proportional),
        );
    });
}
