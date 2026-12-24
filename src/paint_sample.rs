//! A painted panel that shows a color with the character of its finish. The light is
//! drawn, not measured: it tells gloss from matte, not one shop finish from another.
use super::{ease_out, still};
use eframe::egui::{self, Color32 as C, Mesh, Painter, Pos2, Rect, Shape, vec2};
#[path = "finish_ball.rs"]
mod finish_ball;
pub(crate) use finish_ball::{Finish, Grain, Sheen, finish};

fn mix(a: [f32; 3], b: [f32; 3], t: f32) -> [f32; 3] {
    std::array::from_fn(|i| a[i] + (b[i] - a[i]) * t.clamp(0., 1.))
}
fn rgb(c: C) -> [f32; 3] {
    [c.r(), c.g(), c.b()].map(f32::from)
}
fn bump(d: f32, width: f32) -> f32 {
    (-(d / width).powi(2)).exp()
}

/// One point of the panel: `x` and `y` run from 0 to 1.
fn lit(base: C, sheen: Sheen, x: f32, y: f32) -> [f32; 3] {
    // A reflection that bends over the panel, and a fainter one below it.
    let bend = 0.52 - 0.34 * (1. - (x - 0.62).powi(2) * 2.2).max(0.);
    let low = bend + 0.34;
    let round = 1.08 - 0.62 * (y - 0.12).max(0.).powf(1.25);
    let c = rgb(base);
    let white = [255.; 3];
    let body = |k: f32| c.map(|v| (v * k).min(255.));
    match sheen {
        Sheen::Gloss => {
            let s = 0.78 * bump(y - bend, 0.055) + 0.25 * bump(y - low, 0.03);
            mix(body(round), white, s)
        }
        Sheen::Metallic => {
            let s = 0.42 * bump(y - bend, 0.16) + 0.10 * bump(y - low, 0.08);
            mix(body(round * 0.96), mix(c, white, 0.8), s)
        }
        Sheen::Satin => mix(body(round), mix(c, white, 0.6), 0.34 * bump(y - bend, 0.22)),
        Sheen::Matte => mix(body(0.92 - 0.22 * y), [150.; 3], 0.06 + 0.07 * bump(y - bend, 0.5)),
        Sheen::Chrome => {
            // Sky above, a dark horizon, light ground below.
            let t = y - bend;
            let sky = mix([70., 84., 110.], white, (1. - (t / 0.5).abs()).max(0.).powf(0.7));
            let ground = mix([28., 32., 44.], [205., 212., 226.], (t * 2.1).clamp(0., 1.));
            // A soft step: a hard one would show the mesh.
            let k = ((t + 0.03) / 0.12).clamp(0., 1.);
            mix(mix(sky, ground, k * k * (3. - 2. * k)), c, 0.26)
        }
    }
}

fn tone(c: [f32; 3]) -> C {
    C::from_rgb(c[0].clamp(0., 255.) as u8, c[1].clamp(0., 255.) as u8, c[2].clamp(0., 255.) as u8)
}

fn grain(p: &Painter, r: Rect, count: u32, chip: f32) {
    // The same flakes every frame.
    let mut n = 0x9e37_79b9u32;
    let mut next = || {
        n ^= n << 13;
        n ^= n >> 17;
        n ^= n << 5;
        (n >> 8) as f32 / (1 << 24) as f32
    };
    let mut mesh = Mesh::default();
    for _ in 0..count {
        let at = r.min + vec2(next(), next()) * r.size();
        let a = next();
        let size = chip * (0.5 + 0.7 * next());
        mesh.add_colored_rect(Rect::from_center_size(at, vec2(size, size)), if a > 0.4 { C::WHITE.gamma_multiply(0.18 + 0.5 * a) } else { C::from_black_alpha(70) });
    }
    p.add(Shape::mesh(mesh));
}

fn coated(coat: Coat, x: f32, y: f32) -> [f32; 3] {
    let mut color = coat.color;
    if coat.finish.flip {
        let c = rgb(color);
        let t = ((x - 0.35) / 0.6).clamp(0., 1.);
        color = tone(mix(c, finish_ball::flipped(c.map(|v| v / 255.)).map(|v| v * 255.), 0.85 * t * t * (3. - 2. * t)));
    }
    lit(color, coat.finish.sheen, x, y)
}

#[derive(Clone, Copy, PartialEq)]
struct Coat {
    color: C,
    finish: Finish,
}

/// The panel. A new color pours in from where the pointer is.
pub(crate) fn panel(p: &Painter, id: egui::Id, r: Rect, color: C, finish: Finish) {
    let ctx = p.ctx().clone();
    let coat = Coat { color, finish };
    let now = ctx.input(|i| i.time);
    type Saved = (Coat, Coat, f64, Pos2);
    let (from, to, start, spot) = ctx.data(|d| d.get_temp::<Saved>(id)).unwrap_or((coat, coat, f64::MIN, r.center()));
    let (from, to, start, spot) = if to == coat { (from, to, start, spot) } else {
        let at = ctx.pointer_latest_pos().map_or(r.center(), |at| at.clamp(r.min, r.max));
        (to, coat, now, at)
    };
    ctx.data_mut(|d| d.insert_temp(id, (from, to, start, spot)));
    let t = if still(&ctx) { 1. } else { ease_out(((now - start) / 0.75) as f32) };
    if t < 1. {
        ctx.request_repaint();
    }
    let reach = t * (r.width().hypot(r.height()) + 30.);
    const ROWS: usize = 40;
    let radius = 13.;
    let xs: Vec<f32> = (0..=10).map(|i| i as f32 * 1.3).chain((1..56).map(|i| radius + (r.width() - 2. * radius) * i as f32 / 56.))
        .chain((0..=10).map(|i| r.width() - radius + i as f32 * 1.3)).collect();
    let mut mesh = Mesh::default();
    for (n, x) in xs.iter().enumerate() {
        let into = (radius - x.min(r.width() - x)).max(0.);
        let inset = radius - (radius * radius - into * into).max(0.).sqrt();
        for row in 0..=ROWS {
            let y = inset + (r.height() - 2. * inset) * row as f32 / ROWS as f32;
            let at = r.min + vec2(*x, y);
            let (u, v) = (x / r.width(), y / r.height());
            let new = if t >= 1. { 1. } else { ((reach - at.distance(spot)) / 14.).clamp(0., 1.) };
            let mut c = if new > 0. { coated(to, u, v) } else { [0.; 3] };
            if new < 1. {
                c = mix(coated(from, u, v), c, new);
            }
            mesh.colored_vertex(at, tone(c));
        }
        if n > 0 {
            let (a, b) = (((n - 1) * (ROWS + 1)) as u32, (n * (ROWS + 1)) as u32);
            for row in 0..ROWS as u32 {
                mesh.add_triangle(a + row, a + row + 1, b + row);
                mesh.add_triangle(a + row + 1, b + row, b + row + 1);
            }
        }
    }
    p.add(Shape::mesh(mesh));
    let chip = match to.finish.grain {
        Grain::Flakes(size) => Some((size / 0.07).max(1.)),
        _ => (to.finish.sheen == Sheen::Metallic).then_some(1.),
    };
    if let Some(chip) = chip {
        let mut p = p.clone();
        p.multiply_opacity(t);
        grain(&p, r.shrink(4.), (r.area() / (34. * chip.powf(1.3))) as u32, chip);
    }
    p.rect_stroke(r, radius, egui::Stroke::new(1., C::from_white_alpha(46)), egui::StrokeKind::Inside);
}

/// A film on one window: its color and how much of the view it hides, both up to 255.
pub(crate) type Film = ([u8; 3], u8);

/// The body color for a finish sample. Very dark paint is lifted a little, or every finish
/// looks the same on it.
pub(crate) fn coat(rgb: Option<[u8; 3]>) -> C {
    let plain = C::from_rgb(150, 158, 176);
    let Some([r, g, b]) = rgb else { return plain };
    C::from_rgb(r, g, b).lerp_to_gamma(plain, 0.32 * (1. - f32::from(r.max(g).max(b)) / 255.))
}

#[derive(Clone, Copy, PartialEq)]
pub(crate) enum Sample {
    Paint(C, Finish),
    /// Front and rear windows.
    Glass(Film, Film),
}

/// A round sample for the finish and glass lists. `lift` runs to 1 under the pointer and
/// swings the light round.
pub(crate) fn ball(p: &Painter, id: egui::Id, center: Pos2, radius: f32, sample: Sample, lift: f32) {
    let ctx = p.ctx();
    let scale = ctx.pixels_per_point();
    let size = ((radius + 1.) * scale).ceil() as usize * 2;
    let turn = if still(ctx) { 0 } else { (lift * 20.).round() as u8 };
    type Drawn = ((Sample, usize, u8), egui::TextureHandle);
    let key = (sample, size, turn);
    let old = ctx.data(|d| d.get_temp::<Drawn>(id));
    let texture = match old {
        Some((was, texture)) if was == key => texture,
        old => {
            let r = radius * scale;
            let part = |c: [u8; 3]| c.map(|v| f32::from(v) / 255.);
            let film = |(c, hide): Film| (part(c), f32::from(hide) / 255.);
            let pixels = match sample {
                Sample::Paint(c, finish) => {
                    let paint = part([c.r(), c.g(), c.b()]);
                    finish_ball::bake(size, r, |x, y| finish_ball::ball(paint, finish, f32::from(turn) / 20. * 0.8, x, y))
                }
                Sample::Glass(front, rear) => finish_ball::bake(size, r, |x, y| finish_ball::glass(film(front), film(rear), x, y)),
            };
            let image = egui::ColorImage { size: [size; 2], pixels: pixels.into_iter().map(|[r, g, b, a]| C::from_rgba_premultiplied(r, g, b, a)).collect() };
            let texture = match old {
                Some((_, mut texture)) => { texture.set(image, egui::TextureOptions::LINEAR); texture }
                None => ctx.load_texture("finish-sample", image, egui::TextureOptions::LINEAR),
            };
            ctx.data_mut(|d| d.insert_temp(id, (key, texture.clone())));
            texture
        }
    };
    // On whole pixels, so nothing is resampled.
    let side = size as f32 / scale;
    let corner = center - vec2(side, side) * 0.5;
    let corner = egui::pos2((corner.x * scale).round() / scale, (corner.y * scale).round() / scale);
    p.image(texture.id(), Rect::from_min_size(corner, vec2(side, side)), Rect::from_min_max(Pos2::ZERO, egui::pos2(1., 1.)), C::WHITE);
}
