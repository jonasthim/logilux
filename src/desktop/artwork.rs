use super::*;
use crate::model::{Lighting, LightingEffect, LightingWaveDirection};
use egui::{Color32, Pos2, Rect, Vec2, ecolor::HsvaGamma, epaint::Vertex};
use std::{borrow::Cow, time::Duration};

fn svg(kind: &str) -> &'static str {
    match kind {
        "CAMERA" => include_str!("../../assets/design/devices/camera.svg"),
        "ILLUMINATION_LIGHT" => include_str!("../../assets/design/devices/light.svg"),
        "MOUSE" => include_str!("../../assets/design/devices/mouse.svg"),
        "KEYBOARD" => include_str!("../../assets/design/devices/keyboard.svg"),
        "STEERING_WHEEL" | "WHEEL" | "RACING_WHEEL" | "PEDALS" | "SHIFTER" | "H_SHIFTER" => {
            include_str!("../../assets/design/devices/wheel.svg")
        }
        "HEADSET" | "EARBUDS" => include_str!("../../assets/design/devices/headset.svg"),
        "SPEAKER" => include_str!("../../assets/design/devices/speaker.svg"),
        "MICROPHONE" => include_str!("../../assets/design/devices/microphone.svg"),
        _ => include_str!("../../assets/design/icons/catalogue.svg"),
    }
}
fn raster(kind: &str, accent: Option<&str>) -> egui::ColorImage {
    let source = svg(kind);
    let source = match accent {
        Some(paint) if source.contains("#D2F65A") => Cow::Owned(source.replace("#D2F65A", paint)),
        // The generic catalogue outline has no LED paths. Its panels serve
        // as schematic accents on the Lighting page.
        Some(paint) => {
            Cow::Owned(source.replacen("fill=\"none\"", &format!("fill=\"{paint}\""), 1))
        }
        None => Cow::Borrowed(source),
    };
    egui_extras::image::load_svg_bytes_with_size(
        source.as_bytes(),
        egui::SizeHint::Width(800),
        &Default::default(),
    )
    .expect("bundled device SVG must render")
}
fn texture(ctx: &egui::Context, kind: &str) -> egui::TextureHandle {
    let key = egui::Id::unique(("device_art", kind));
    if let Some(cached) = ctx.data(|d| d.get_temp::<egui::TextureHandle>(key)) {
        return cached;
    }
    let texture = ctx.load_texture(
        format!("device-{kind}"),
        raster(kind, None),
        egui::TextureOptions::LINEAR,
    );
    ctx.data_mut(|d| d.insert_temp(key, texture.clone()));
    texture
}

fn accent_mask(kind: &str) -> egui::ColorImage {
    let mut mask = raster(kind, Some("#FFFFFF"));
    let dark = raster(kind, Some("#000000"));
    // The difference between white and black paint is the visible accent
    // coverage. It preserves antialiasing and accents partly covered by art.
    for (light, dark) in mask.pixels_mut().iter_mut().zip(dark.pixels()) {
        *light = Color32::from_white_alpha(light.r().saturating_sub(dark.r()));
    }
    mask
}

#[derive(Clone)]
struct LightingArt {
    base: egui::TextureHandle,
    accents: egui::TextureHandle,
}

fn lighting_art(ctx: &egui::Context, kind: &str) -> LightingArt {
    let key = egui::Id::unique(("device_lighting_art", kind));
    if let Some(cached) = ctx.data(|d| d.get_temp::<LightingArt>(key)) {
        return cached;
    }
    let art = LightingArt {
        base: ctx.load_texture(
            format!("device-{kind}-unlit"),
            raster(kind, Some("none")),
            egui::TextureOptions::LINEAR,
        ),
        accents: ctx.load_texture(
            format!("device-{kind}-accents"),
            accent_mask(kind),
            egui::TextureOptions::LINEAR,
        ),
    };
    ctx.data_mut(|d| d.insert_temp(key, art.clone()));
    art
}

#[derive(Debug, PartialEq)]
enum LightingPreview {
    Unlit,
    Solid(Color32),
    Signature(Color32, Color32),
    Wave {
        phase: f32,
        brightness: f32,
        saturation: f32,
        direction: LightingWaveDirection,
    },
}

fn spectrum(hue: f32, brightness: f32, saturation: f32) -> Color32 {
    HsvaGamma {
        h: hue.rem_euclid(1.),
        s: saturation,
        v: brightness,
        a: 1.,
    }
    .into()
}

fn preview(lighting: &Lighting, supported: bool, seconds: f64) -> LightingPreview {
    if !supported || lighting.brightness == 0 {
        return LightingPreview::Unlit;
    }
    let period = f64::from(lighting.period_ms.max(100)) / 1000.;
    let phase = (seconds / period).rem_euclid(1.) as f32;
    let brightness = f32::from(lighting.brightness.min(100)) / 100.;
    let saturation = f32::from(lighting.saturation.unwrap_or(100).min(100)) / 100.;
    match lighting.effect {
        LightingEffect::Static => {
            let [r, g, b] = lighting.dimmed_color();
            LightingPreview::Solid(Color32::from_rgb(r, g, b))
        }
        LightingEffect::Breathing => {
            let power = (1. + (std::f32::consts::TAU * phase).cos()) / 2.;
            let [r, g, b] = lighting
                .dimmed_color()
                .map(|channel| (f32::from(channel) * power).round() as u8);
            LightingPreview::Solid(Color32::from_rgb(r, g, b))
        }
        LightingEffect::Cycle => LightingPreview::Solid(spectrum(phase, brightness, saturation)),
        LightingEffect::Wave => LightingPreview::Wave {
            phase,
            brightness,
            saturation,
            direction: lighting
                .wave_direction
                .unwrap_or(LightingWaveDirection::Vertical),
        },
        LightingEffect::Signature => {
            let [r, g, b] = lighting.dimmed_color();
            let [r2, g2, b2] = lighting.dimmed_rgb(
                lighting
                    .secondary_color
                    .unwrap_or(crate::devices::centurion::G522_SIGNATURE_SECONDARY),
            );
            LightingPreview::Signature(Color32::from_rgb(r, g, b), Color32::from_rgb(r2, g2, b2))
        }
        _ => LightingPreview::Unlit,
    }
}

fn paint_wave(
    painter: &egui::Painter,
    texture: egui::TextureId,
    image: Rect,
    phase: f32,
    brightness: f32,
    saturation: f32,
    direction: LightingWaveDirection,
) {
    const STRIPS: u32 = 24;
    let mut mesh = egui::Mesh::with_texture(texture);
    let horizontal = matches!(
        direction,
        LightingWaveDirection::Horizontal | LightingWaveDirection::ReverseHorizontal
    );
    let reversed = matches!(
        direction,
        LightingWaveDirection::ReverseHorizontal | LightingWaveDirection::ReverseVertical
    );
    for strip in 0..=STRIPS {
        let progress = strip as f32 / STRIPS as f32;
        let hue = if reversed {
            phase + 0.6 * progress
        } else {
            phase - 0.6 * progress
        };
        let color = spectrum(hue, brightness, saturation);
        for edge in [0., 1.] {
            let (u, v) = if horizontal {
                (progress, edge)
            } else {
                (edge, progress)
            };
            mesh.vertices.push(Vertex {
                pos: Pos2::new(
                    image.left() + image.width() * u,
                    image.top() + image.height() * v,
                ),
                uv: Pos2::new(u, v),
                color,
            });
        }
        if strip > 0 {
            let previous = 2 * (strip - 1);
            mesh.add_triangle(previous, previous + 1, previous + 2);
            mesh.add_triangle(previous + 2, previous + 1, previous + 3);
        }
    }
    painter.add(egui::Shape::mesh(mesh));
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
    let (rect, response) = ui.allocate_exact_size(size, egui::Sense::hover());
    grid(ui.painter(), rect);
    paint(ui, kind, rect);
    response
}

pub(super) fn draw_lighting(
    ui: &mut egui::Ui,
    kind: &str,
    size: Vec2,
    lighting: &Lighting,
    supported: bool,
) {
    let (rect, _) = ui.allocate_exact_size(size, egui::Sense::hover());
    if !ui.is_rect_visible(rect) {
        return;
    }
    let animate = supported
        && lighting.brightness > 0
        && matches!(
            lighting.effect,
            LightingEffect::Breathing | LightingEffect::Cycle | LightingEffect::Wave
        )
        && ui.style().animation_time > 0.
        && ui.input(|input| input.focused);
    let seconds = if animate {
        ui.ctx().request_repaint_after(Duration::from_millis(50));
        ui.input(|input| input.time)
    } else {
        0.
    };
    let art = lighting_art(ui.ctx(), kind);
    let image = image_rect(rect);
    let painter = ui.painter();
    grid(painter, rect);
    paint_texture(painter, &art.base, image, Color32::WHITE);
    match preview(lighting, supported, seconds) {
        LightingPreview::Unlit => {}
        LightingPreview::Solid(color) => paint_texture(painter, &art.accents, image, color),
        LightingPreview::Signature(first, second) => {
            let mut mesh = egui::Mesh::with_texture(art.accents.id());
            for (u, color) in [(0., first), (1., second)] {
                for v in [0., 1.] {
                    mesh.vertices.push(Vertex {
                        pos: Pos2::new(
                            image.left() + image.width() * u,
                            image.top() + image.height() * v,
                        ),
                        uv: Pos2::new(u, v),
                        color,
                    });
                }
            }
            mesh.add_triangle(0, 1, 2);
            mesh.add_triangle(2, 1, 3);
            painter.add(egui::Shape::mesh(mesh));
        }
        LightingPreview::Wave {
            phase,
            brightness,
            saturation,
            direction,
        } => {
            paint_wave(
                painter,
                art.accents.id(),
                image,
                phase,
                brightness,
                saturation,
                direction,
            );
        }
    }
}

fn image_rect(rect: Rect) -> Rect {
    let width = (rect.width() - 28.)
        .min((rect.height() - 12.) / 0.85)
        .clamp(1., 440.);
    Rect::from_center_size(rect.center(), Vec2::new(width, width * 0.85))
}

fn paint_texture(
    painter: &egui::Painter,
    texture: &egui::TextureHandle,
    image: Rect,
    tint: Color32,
) {
    painter.image(
        texture.id(),
        image,
        Rect::from_min_max(Pos2::ZERO, Pos2::new(1., 1.)),
        tint,
    );
}

pub(super) fn paint(ui: &egui::Ui, kind: &str, rect: Rect) {
    let texture = texture(ui.ctx(), kind);
    paint_texture(ui.painter(), &texture, image_rect(rect), Color32::WHITE);
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn lighting_mask_includes_device_accents_and_generic_panels() {
        for kind in ["MOUSE", "KEYBOARD", "HID_DEVICE", "SPEAKER", "MICROPHONE"] {
            let lit = raster(kind, Some("#D2F65A"));
            let base = raster(kind, Some("none"));
            let mask = accent_mask(kind);
            assert!(
                lit.pixels()
                    .iter()
                    .zip(mask.pixels())
                    .any(|(&lit, &mask)| lit == ACCENT && mask == Color32::WHITE),
                "{kind} lost its accent mask"
            );
            assert!(
                !base.pixels().contains(&ACCENT),
                "{kind} kept its old accent"
            );
            assert!(
                mask.pixels().iter().filter(|pixel| pixel.a() != 0).count()
                    < mask.pixels().len() / 2
            );
        }
        assert!(!raster("HID_DEVICE", None).pixels().contains(&ACCENT));
    }

    #[test]
    fn draft_lighting_preview_follows_the_period_and_brightness() {
        let mut lighting = Lighting {
            effect: LightingEffect::Breathing,
            color: [180, 40, 230],
            brightness: 50,
            period_ms: 2000,
            ..Lighting::default()
        };
        assert_eq!(
            preview(&lighting, true, 0.),
            LightingPreview::Solid(Color32::from_rgb(90, 20, 115))
        );
        assert_eq!(
            preview(&lighting, true, 1.),
            LightingPreview::Solid(Color32::BLACK)
        );
        assert_eq!(preview(&lighting, true, 2.), preview(&lighting, true, 0.));

        lighting.effect = LightingEffect::Cycle;
        assert_ne!(preview(&lighting, true, 0.), preview(&lighting, true, 0.5));
        assert_eq!(preview(&lighting, true, 2.), preview(&lighting, true, 0.));
        lighting.effect = LightingEffect::Wave;
        assert_eq!(
            preview(&lighting, true, 0.5),
            LightingPreview::Wave {
                phase: 0.25,
                brightness: 0.5,
                saturation: 1.,
                direction: LightingWaveDirection::Vertical,
            }
        );
        lighting.wave_direction = Some(LightingWaveDirection::ReverseHorizontal);
        lighting.saturation = Some(60);
        assert_eq!(
            preview(&lighting, true, 0.5),
            LightingPreview::Wave {
                phase: 0.25,
                brightness: 0.5,
                saturation: 0.6,
                direction: LightingWaveDirection::ReverseHorizontal,
            }
        );
        lighting.effect = LightingEffect::Cycle;
        lighting.saturation = Some(0);
        assert_eq!(preview(&lighting, true, 0.), preview(&lighting, true, 0.5));
        assert_eq!(preview(&lighting, false, 0.5), LightingPreview::Unlit);
        lighting.brightness = 0;
        assert_eq!(preview(&lighting, true, 0.5), LightingPreview::Unlit);
    }
}
