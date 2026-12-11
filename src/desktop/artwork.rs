use super::*;
use egui::{Color32, Pos2, Rect, Vec2};
fn svg(kind: &str) -> &'static str {
    match kind {
        "CAMERA" => include_str!("../../assets/design/devices/camera.svg"),
        "MOUSE" => include_str!("../../assets/design/devices/mouse.svg"),
        "KEYBOARD" => include_str!("../../assets/design/devices/keyboard.svg"),
        "STEERING_WHEEL" | "WHEEL" | "RACING_WHEEL" | "PEDALS" | "SHIFTER" | "H_SHIFTER" => {
            include_str!("../../assets/design/devices/wheel.svg")
        }
        "HEADSET" | "SPEAKER" | "MICROPHONE" | "EARBUDS" => {
            include_str!("../../assets/design/devices/headset.svg")
        }
        _ => include_str!("../../assets/design/icons/catalogue.svg"),
    }
}
fn raster(kind: &str, tint: Option<Color32>) -> egui::ColorImage {
    let source = if let Some(c) = tint {
        svg(kind).replace(
            "#D2F65A",
            &format!("#{:02X}{:02X}{:02X}", c.r(), c.g(), c.b()),
        )
    } else {
        svg(kind).to_owned()
    };
    egui_extras::image::load_svg_bytes_with_size(
        source.as_bytes(),
        egui::SizeHint::Width(800),
        &Default::default(),
    )
    .expect("bundled device SVG must render")
}
#[derive(Clone)]
struct CachedArt {
    color: Option<Color32>,
    texture: egui::TextureHandle,
}
fn texture(ctx: &egui::Context, kind: &str, color: Option<Color32>) -> egui::TextureHandle {
    let key = egui::Id::unique(("device_art", kind, color.is_some()));
    if let Some(cached) = ctx.data(|d| d.get_temp::<CachedArt>(key))
        && cached.color == color
    {
        return cached.texture;
    }
    let texture = ctx.load_texture(
        format!("device-{kind}-{color:?}"),
        raster(kind, color),
        egui::TextureOptions::LINEAR,
    );
    ctx.data_mut(|d| {
        d.insert_temp(
            key,
            CachedArt {
                color,
                texture: texture.clone(),
            },
        )
    });
    texture
}
pub(super) fn grid(p: &egui::Painter, rect: Rect) {
    p.rect_filled(rect, RADIUS_STAGE, CHROME);
    p.rect_stroke(
        rect,
        RADIUS_STAGE,
        egui::Stroke::new(1., LINE),
        egui::StrokeKind::Inside,
    );
    let clipped = p.with_clip_rect(rect.shrink(8.));
    let mut x = rect.left() + 16.;
    while x < rect.right() - 8. {
        let mut y = rect.top() + 16.;
        while y < rect.bottom() - 8. {
            clipped.circle_filled(Pos2::new(x, y), 0.7, LINE_STRONG);
            y += 16.;
        }
        x += 16.;
    }
}
pub(super) fn draw(ui: &mut egui::Ui, kind: &str, size: Vec2) -> egui::Response {
    draw_tinted(ui, kind, size, None)
}
pub(super) fn draw_tinted(
    ui: &mut egui::Ui,
    kind: &str,
    size: Vec2,
    tint: Option<Color32>,
) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(size, egui::Sense::hover());
    grid(ui.painter(), rect);
    paint(ui, kind, rect, tint);
    response
}
pub(super) fn paint(ui: &egui::Ui, kind: &str, rect: Rect, tint: Option<Color32>) {
    let texture = texture(ui.ctx(), kind, tint);
    let width = (rect.width() - 28.)
        .min((rect.height() - 12.) / 0.85)
        .clamp(1., 440.);
    let image = Rect::from_center_size(rect.center(), Vec2::new(width, width * 0.85));
    ui.painter().image(
        texture.id(),
        image,
        Rect::from_min_max(Pos2::ZERO, Pos2::new(1., 1.)),
        Color32::WHITE,
    );
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn lighting_preview_contains_the_selected_mouse_and_keyboard_color() {
        for kind in ["MOUSE", "KEYBOARD"] {
            let color = Color32::from_rgb(180, 40, 230);
            let image = raster(kind, Some(color));
            assert!(
                image.pixels().contains(&color),
                "{kind} lost selected lighting color"
            );
            assert!(
                !image.pixels().contains(&ACCENT),
                "old accent remains in recolored art"
            );
        }
    }
}
