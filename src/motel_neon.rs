//! Loomirr's flattened sign. Mask only the pink lettering, including where the S crosses the e.
use eframe::egui::{self, Color32, Rect, TextureHandle, pos2, vec2};
use std::time::Duration;

const SIGN: &[u8] = include_bytes!("../assets/art/motel-neon.png");

#[derive(Clone)]
struct Sign {
    face: TextureHandle,
    dim: TextureHandle,
    uv: Rect,
    start: f64,
}

fn tube_alpha(x: u32, [r, _, b, a]: [u8; 4]) -> u8 {
    if x >= 512 {
        return a;
    }
    if x < 450 {
        return 0;
    }
    // The blue band of the VIce block has a low red channel, the sunset has low blue.
    let mix = ((r as f32 - 172.) / 72.)
        .clamp(0., 1.)
        .min(((b as f32 - 196.) / 37.).clamp(0., 1.));
    (a as f32 * mix) as u8
}

impl Sign {
    fn load(ctx: &egui::Context, start: f64) -> Self {
        let rgba = image::load_from_memory(SIGN)
            .expect("bundled sign")
            .into_rgba8();
        let (w, h) = rgba.dimensions();
        let mut mask = Vec::with_capacity(rgba.len());
        let mut edge = 0;
        for (x, _, pixel) in rgba.enumerate_pixels() {
            if pixel[3] > 0 {
                edge = edge.max(x + 1);
            }
            mask.extend([36, 5, 41, tube_alpha(x, pixel.0)]);
        }
        let upload = |name: &str, pixels: &[u8]| {
            let img = egui::ColorImage::from_rgba_unmultiplied([w as usize, h as usize], pixels);
            let filter = egui::TextureOptions {
                mipmap_mode: Some(egui::TextureFilter::Linear),
                ..egui::TextureOptions::LINEAR
            };
            ctx.load_texture(name, img, filter)
        };
        Self {
            face: upload("Motel neon", &rgba),
            dim: upload("Studio tubes", &mask),
            uv: Rect::from_min_max(pos2(0., 0.), pos2((edge + 8).min(w) as f32 / w as f32, 1.)),
            start,
        }
    }
}

// Two short dips on ignition, then a soft irregular dip every few seconds.
// Return the next wake-up as well so the editor sleeps between changes.
fn cycle(elapsed: f64) -> (u8, f64) {
    let time = elapsed.rem_euclid(24.);
    for (at, width, depth) in [
        (0.22, 0.14, 99.),
        (0.49, 0.18, 62.),
        (7.46, 0.21, 75.),
        (16.9, 0.16, 48.),
    ] {
        if time < at {
            return (0, at - time);
        }
        if time < at + width {
            let t = (time - at) / width;
            return ((depth * (t * std::f64::consts::PI).sin()) as u8, 0.016);
        }
    }
    (0, 24.22 - time)
}

pub(super) fn paint(ui: &egui::Ui, area: Rect, steady: bool) {
    if !ui.is_rect_visible(area) || !area.is_positive() {
        return;
    }
    let ctx = ui.ctx();
    let id = egui::Id::new("loomirr-motel-neon");
    let now = ctx.input(|i| i.time);
    let sign = ctx.data_mut(|d| d.get_temp::<Sign>(id)).unwrap_or_else(|| {
        let s = Sign::load(ctx, now);
        ctx.data_mut(|d| d.insert_temp(id, s.clone()));
        s
    });
    let aspect = sign.face.aspect_ratio() * sign.uv.width();
    let height = area.height().min(area.width() / aspect);
    let rect = Rect::from_min_size(
        area.left_center() - vec2(0., height / 2.),
        vec2(height * aspect, height),
    );
    let painter = ui.painter_at(area);
    painter.image(sign.face.id(), rect, sign.uv, Color32::WHITE);
    if steady || ui.style().animation_time <= 0. || !ctx.input(|i| i.focused) {
        return;
    }
    let (alpha, wait) = cycle(now - sign.start);
    if alpha > 0 {
        painter.image(
            sign.dim.id(),
            rect,
            sign.uv,
            Color32::from_white_alpha(alpha),
        );
    }
    ctx.request_repaint_after(Duration::from_secs_f64(wait));
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn tubes_only_and_steady_between_dips() {
        let image = image::load_from_memory(SIGN).unwrap().into_rgba8();
        assert_eq!(image.dimensions(), (1233, 320));
        let mask = |x, y| tube_alpha(x, image.get_pixel(x, y).0);
        assert_eq!(mask(455, 149), 0);
        assert_eq!(mask(475, 149), 255);
        assert_eq!(mask(1000, 0), 0);
        assert_eq!(mask(60, 80), 0);
        assert_eq!(cycle(3.).0, 0);
        assert!(cycle(3.).1 > 4.);
        assert!(cycle(0.29).0 > 90);
        assert_eq!(cycle(0.).0, cycle(24.).0);
        for i in 0..24000 {
            let (a, wait) = cycle(i as f64 * 0.001);
            assert!(a <= 99 && wait > 0.);
        }
    }
}
