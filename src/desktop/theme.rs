//! Design tokens from the user-supplied Logilux handoff; fonts are bundled under OFL.
use eframe::egui::{self, Color32, FontFamily, FontId, Stroke, TextStyle};
pub const BASE: Color32 = Color32::from_rgb(10, 10, 11);
pub const CHROME: Color32 = Color32::from_rgb(13, 13, 15);
pub const PANEL: Color32 = Color32::from_rgb(17, 17, 19);
pub const RAISED: Color32 = Color32::from_rgb(25, 25, 28);
pub const HOVER: Color32 = Color32::from_rgb(34, 34, 38);
pub const LINE: Color32 = Color32::from_rgb(30, 30, 33);
pub const LINE_STRONG: Color32 = Color32::from_rgb(44, 44, 49);
pub const TEXT: Color32 = Color32::from_rgb(244, 244, 245);
pub const MUTED: Color32 = Color32::from_rgb(161, 161, 170);
pub const FAINT: Color32 = Color32::from_rgb(138, 138, 148); // Handoff HTML value; passes text contrast on raised surfaces.
pub const ACCENT: Color32 = Color32::from_rgb(210, 246, 90);
pub const ACCENT_INK: Color32 = Color32::from_rgb(17, 20, 10);
pub const OK: Color32 = Color32::from_rgb(95, 217, 166);
pub const CAUTION: Color32 = Color32::from_rgb(255, 181, 71);
pub const DANGER: Color32 = Color32::from_rgb(255, 123, 110);
pub const FLOAT: Color32 = Color32::from_rgb(28, 28, 32);
pub const MODAL: Color32 = Color32::from_rgb(21, 21, 23);
pub const RADIUS_CONTROL: u8 = 9;
pub const RADIUS_CARD: u8 = 12;
pub const RADIUS_STAGE: u8 = 14;
pub const TITLE_BAR: f32 = 48.;
pub const RAIL: f32 = 68.;
pub const SIDE_PANE: f32 = 232.;
pub const INSPECTOR: f32 = 280.;
pub fn title(text: impl Into<String>, size: f32) -> egui::RichText {
    egui::RichText::new(text).font(FontId::new(size, FontFamily::Name("Inter SemiBold".into())))
}
pub fn mono(text: impl Into<String>, size: f32) -> egui::RichText {
    egui::RichText::new(text).font(FontId::new(size, FontFamily::Monospace))
}
pub fn configure(ctx: &egui::Context) {
    let mut fonts = egui::FontDefinitions::default();
    for (name, bytes) in [
        (
            "Inter",
            include_bytes!("../../assets/fonts/Inter-Regular.ttf").as_slice(),
        ),
        (
            "Inter Medium",
            include_bytes!("../../assets/fonts/Inter-Medium.ttf").as_slice(),
        ),
        (
            "Inter SemiBold",
            include_bytes!("../../assets/fonts/Inter-SemiBold.ttf").as_slice(),
        ),
        (
            "JetBrains Mono",
            include_bytes!("../../assets/fonts/JetBrainsMono-Medium.ttf").as_slice(),
        ),
    ] {
        fonts
            .font_data
            .insert(name.into(), egui::FontData::from_static(bytes).into());
    }
    fonts
        .families
        .get_mut(&FontFamily::Proportional)
        .unwrap()
        .insert(0, "Inter".into());
    fonts
        .families
        .get_mut(&FontFamily::Monospace)
        .unwrap()
        .insert(0, "JetBrains Mono".into());
    for name in ["Inter Medium", "Inter SemiBold"] {
        fonts.families.insert(
            FontFamily::Name(name.into()),
            vec![name.into(), "Inter".into()],
        );
    }
    ctx.set_fonts(fonts);
    egui_extras::install_image_loaders(ctx);
    ctx.set_theme(egui::Theme::Dark);
    ctx.all_styles_mut(|s| {
        s.visuals.panel_fill = BASE;
        s.visuals.window_fill = MODAL;
        s.visuals.extreme_bg_color = BASE;
        s.visuals.faint_bg_color = RAISED;
        s.visuals.override_text_color = Some(TEXT);
        s.visuals.weak_text_color = Some(MUTED);
        s.visuals.selection.bg_fill = Color32::from_rgb(32, 38, 15);
        s.visuals.selection.stroke = Stroke::new(1., ACCENT);
        s.visuals.widgets.noninteractive.bg_stroke = Stroke::new(1., LINE);
        s.visuals.widgets.inactive.bg_fill = RAISED;
        s.visuals.widgets.inactive.weak_bg_fill = RAISED;
        s.visuals.widgets.inactive.bg_stroke = Stroke::new(1., LINE_STRONG);
        s.visuals.widgets.inactive.fg_stroke = Stroke::new(1., TEXT);
        s.visuals.widgets.hovered.bg_fill = HOVER;
        s.visuals.widgets.hovered.weak_bg_fill = HOVER;
        s.visuals.widgets.hovered.bg_stroke = Stroke::new(1., LINE_STRONG);
        s.visuals.widgets.hovered.fg_stroke = Stroke::new(1., TEXT);
        s.visuals.widgets.active.bg_fill = HOVER;
        s.visuals.widgets.active.weak_bg_fill = HOVER;
        s.visuals.widgets.active.fg_stroke = Stroke::new(1., TEXT);
        s.visuals.handle_shape = egui::style::HandleShape::Circle;
        s.visuals.slider_trailing_fill = true;
        for w in [
            &mut s.visuals.widgets.inactive,
            &mut s.visuals.widgets.hovered,
            &mut s.visuals.widgets.active,
        ] {
            w.corner_radius = egui::CornerRadius::same(RADIUS_CONTROL);
        }
        s.spacing.item_spacing = egui::vec2(10., 10.);
        s.spacing.button_padding = egui::vec2(12., 8.);
        s.spacing.interact_size.y = 32.;
        s.spacing.slider_rail_height = 4.;
        s.text_styles.insert(
            TextStyle::Heading,
            FontId::new(24., FontFamily::Name("Inter SemiBold".into())),
        );
        s.text_styles
            .insert(TextStyle::Body, FontId::new(13., FontFamily::Proportional));
        s.text_styles.insert(
            TextStyle::Button,
            FontId::new(12.5, FontFamily::Name("Inter SemiBold".into())),
        );
        s.text_styles
            .insert(TextStyle::Small, FontId::new(12., FontFamily::Proportional));
        s.text_styles.insert(
            TextStyle::Monospace,
            FontId::new(11.5, FontFamily::Monospace),
        );
    });
}

pub const PAGE_PAD: f32 = 28.;
pub const ROW_HEIGHT: f32 = 32.;
pub const LABEL_BG: Color32 = Color32::from_rgb(32, 38, 15);
pub const VERIFIED_BG: Color32 = Color32::from_rgb(18, 38, 31);
pub const CAUTION_BG: Color32 = Color32::from_rgb(42, 32, 15);
pub const DANGER_BG: Color32 = Color32::from_rgb(42, 22, 20);
pub fn label(text: impl Into<String>) -> egui::RichText {
    mono(text, 10.5).color(FAINT)
}
pub fn card() -> egui::Frame {
    egui::Frame::new()
        .fill(PANEL)
        .stroke(Stroke::new(1., LINE))
        .corner_radius(RADIUS_CARD)
        .inner_margin(16)
}
