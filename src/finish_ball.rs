//! Small lit balls for the finish and glass lists, worked out pixel by pixel so the edges
//! stay smooth. They are drawings that follow the name of each choice, not game renders.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) enum Sheen {
    Gloss,
    Metallic,
    Satin,
    Matte,
    Chrome,
}

/// What lies in or on the coat.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) enum Grain {
    Smooth,
    /// Fine lines in bare metal.
    Lines,
    /// Uneven paint from a hand brush.
    Strokes,
    /// Uneven paint from a can.
    Spray,
    Rust,
    /// Sparkling flakes, with their size as part of the radius.
    Flakes(f32),
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) struct Finish {
    pub sheen: Sheen,
    pub grain: Grain,
    /// The color turns into another one toward the edge.
    pub flip: bool,
    pub pearl: bool,
}

impl Finish {
    pub(crate) const PLAIN: Self = Self { sheen: Sheen::Gloss, grain: Grain::Smooth, flip: false, pearl: false };
}

pub(crate) fn finish(name: &str) -> Finish {
    let name = name.to_lowercase();
    let has = |word: &str| name.contains(word);
    let grain = if has("rust") {
        Grain::Rust
    } else if has("spray") {
        Grain::Spray
    } else if has("brushed") {
        Grain::Lines
    } else if has("brush") {
        Grain::Strokes
    } else if has("large flake") {
        Grain::Flakes(0.2)
    } else if has("medium flake") {
        Grain::Flakes(0.145)
    } else if has("glitter") || has("flake") {
        Grain::Flakes(0.1)
    } else if has("metallic") {
        Grain::Flakes(if has("premium") { 0.085 } else { 0.06 })
    } else {
        Grain::Smooth
    };
    let sheen = if has("chrome") && !has("satin") {
        Sheen::Chrome
    } else if has("matte") {
        Sheen::Matte
    } else if has("satin") || name == "raw" {
        Sheen::Satin
    } else if has("metal") || has("pearl") || has("glitter") {
        Sheen::Metallic
    } else {
        Sheen::Gloss
    };
    Finish { sheen, grain, flip: has("flip"), pearl: has("pearl") }
}

type Rgb = [f32; 3];
const WHITE: Rgb = [1.; 3];

fn mix(a: Rgb, b: Rgb, t: f32) -> Rgb {
    std::array::from_fn(|i| a[i] + (b[i] - a[i]) * t.clamp(0., 1.))
}
fn step(from: f32, to: f32, x: f32) -> f32 {
    let t = ((x - from) / (to - from)).clamp(0., 1.);
    t * t * (3. - 2. * t)
}
fn bump(d: f32, width: f32) -> f32 {
    (-(d / width).powi(2)).exp()
}
fn dot(a: Rgb, b: Rgb) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
fn unit(v: Rgb) -> Rgb {
    let n = dot(v, v).sqrt().max(1e-6);
    v.map(|c| c / n)
}
fn random(x: i32, y: i32) -> f32 {
    let mut n = (x as u32).wrapping_mul(0x9e37_79b1) ^ (y as u32).wrapping_mul(0x85eb_ca77);
    n = (n ^ (n >> 15)).wrapping_mul(0x2c1b_3c6d);
    n = (n ^ (n >> 12)).wrapping_mul(0x297a_2d39);
    ((n ^ (n >> 15)) >> 8) as f32 / (1 << 24) as f32
}
fn noise(x: f32, y: f32) -> f32 {
    let (a, b) = (x.floor(), y.floor());
    let (u, v) = (step(0., 1., x - a), step(0., 1., y - b));
    let at = |i, j| random(a as i32 + i, b as i32 + j);
    let top = at(0, 0) + (at(1, 0) - at(0, 0)) * u;
    let low = at(0, 1) + (at(1, 1) - at(0, 1)) * u;
    top + (low - top) * v
}

/// The second color of a flip coat: further round the color wheel, and never gray.
pub(crate) fn flipped(c: Rgb) -> Rgb {
    let peak = c[0].max(c[1]).max(c[2]);
    let span = peak - c[0].min(c[1]).min(c[2]);
    let hue = if span < 0.04 {
        4.
    } else if peak == c[0] {
        (c[1] - c[2]) / span
    } else if peak == c[1] {
        2. + (c[2] - c[0]) / span
    } else {
        4. + (c[0] - c[1]) / span
    };
    let value = peak.max(0.72);
    let channel = |offset: f32| {
        let k = (offset + hue + 1.7).rem_euclid(6.);
        value * (1. - 0.72 * k.min(4. - k).clamp(0., 1.))
    };
    [channel(5.), channel(3.), channel(1.)]
}

/// One point of the ball. `x` and `y` run from -1 to 1, y down. `turn` swings the light.
pub(crate) fn ball(paint: Rgb, f: Finish, turn: f32, x: f32, y: f32) -> Rgb {
    let z = (1. - x * x - y * y).max(0.).sqrt();
    let mut n = [x, y, z];
    let mut c = paint;
    let mut sheen = f.sheen;
    let edge = (1. - z).powi(3);

    if f.flip {
        c = mix(c, flipped(c), step(0.12, 0.85, 1. - z + 0.32 * (x + y)));
    }
    match f.grain {
        Grain::Strokes => {
            // Long wavy ridges that catch the light one by one.
            let (along, across) = (x * 0.9 + y * 0.44, y * 0.9 - x * 0.44 + 0.07 * (x * 4.).sin());
            let ridge = noise(along * 1.3 + 9., across * 8.5) - 0.5;
            c = c.map(|v| v * (1. + 0.62 * ridge));
            n = unit([n[0] - 0.44 * 0.55 * ridge, n[1] + 0.9 * 0.55 * ridge, n[2]]);
        }
        Grain::Spray => {
            // Thin coverage over primer, with stray droplets.
            let cover = noise(x * 2.3 + 5., y * 2.3 + 2.) * 0.7 + noise(x * 6., y * 6. + 8.) * 0.3;
            c = mix(c, [0.52, 0.53, 0.55], 0.62 * step(0.5, 0.78, cover));
            c = c.map(|v| v * (0.84 + 0.32 * noise(x * 15. + 40., y * 15.)));
        }
        Grain::Rust => {
            let spread = noise(x * 2.5 + 3.4, y * 2.5 + 7.1) * 0.66 + noise(x * 7. + 1., y * 7.) * 0.34;
            let rust = step(0.47, 0.55, spread);
            let brown = mix([0.36, 0.15, 0.07], [0.78, 0.38, 0.13], noise(x * 9. + 20., y * 9.));
            c = mix(c, brown, rust);
            if rust > 0.5 {
                sheen = Sheen::Matte;
            }
        }
        Grain::Lines => {
            let line = noise(x * 1.4 + 3., y * 26.) - 0.5;
            c = c.map(|v| v * (1. + 0.5 * line));
        }
        Grain::Flakes(_) | Grain::Smooth => {}
    }

    let (sin, cos) = turn.sin_cos();
    let (lx, ly) = (-0.46 * cos + 0.60 * sin, -0.60 * cos - 0.46 * sin);
    let light = unit([lx, ly, 0.66]);
    let lit = dot(n, light).max(0.);
    let sky = 0.5 - 0.5 * n[1];
    // The reflected view, and how far it is from the light.
    let r = [2. * n[2] * n[0], 2. * n[2] * n[1], 2. * n[2] * n[2] - 1.];
    let off = dot(r, light).clamp(-1., 1.).acos();
    let body = |low: f32, high: f32| c.map(|v| v * (low + high * lit + 0.10 * sky));
    let glint = |c: Rgb, k: f32| mix(c, WHITE, k);

    let mut out = match sheen {
        Sheen::Gloss => {
            // A crisp lamp, a bent sky and light off the ground.
            let lamp = 0.92 * (1. - step(0.20, 0.36, off)) + 0.16 * bump(off, 0.75);
            let ground = 0.20 * step(0.35, 0.95, n[1] * 0.8 - n[0] * lx.signum() * 0.35) * step(0.05, 0.4, 1. - z);
            glint(mix(body(0.24, 0.82), [0.72, 0.82, 0.98], 0.42 * edge + ground), lamp)
        }
        Sheen::Metallic => {
            let face = body(0.16, 0.62);
            let bright = mix(c, WHITE, 0.45);
            let coat = mix(face, bright, 0.72 * bump(off, 0.85));
            glint(mix(coat, bright, 0.34 * edge), 0.85 * bump(off, 0.30))
        }
        Sheen::Satin => glint(mix(body(0.26, 0.78), mix(c, WHITE, 0.6), 0.20 * edge), 0.40 * bump(off, 0.62)),
        Sheen::Matte => mix(body(0.42, 0.48), [0.6; 3], 0.07 + 0.10 * edge),
        Sheen::Chrome => {
            // Sky, a dark curved horizon, then the ground.
            let up = 0.12 - 0.17 * x * x - y;
            let above = mix([1.; 3], [0.34, 0.45, 0.64], step(0., 1.05, up));
            let below = mix([0.10, 0.12, 0.17], [0.86, 0.88, 0.93], step(0., 0.55, -up));
            let seen = mix(below, above, step(-0.05, 0.03, up)).map(|v| v * (1. - 0.45 * edge));
            let tinted: Rgb = std::array::from_fn(|i| seen[i] * (0.26 + 0.95 * c[i]));
            glint(mix(seen, tinted, 0.75), 0.95 * (1. - step(0.16, 0.34, off)))
        }
    };

    if f.pearl {
        let veil = mix([1., 0.78, 0.92], [0.70, 0.92, 1.], step(-0.6, 0.6, x - y));
        out = mix(out, veil, 0.12 + 0.42 * step(0.1, 0.75, 1. - z));
    }
    if f.grain == Grain::Lines {
        // Brushed metal stretches the light across its lines.
        let band = bump(n[0] - lx * 0.75, 0.24) * (1. - 0.75 * y * y);
        out = mix(out, mix(c, WHITE, 0.72), band * if sheen == Sheen::Matte { 0.30 } else { 0.70 });
    }
    if let Grain::Flakes(size) = f.grain {
        // Scattered chips: each point belongs to the nearest one.
        let (u, v) = (x / size + 40., y / size + 40.);
        let mut near = (f32::MAX, 0, 0);
        for i in -1..=1 {
            for j in -1..=1 {
                let (a, b) = (u.floor() as i32 + i, v.floor() as i32 + j);
                let d = (u - a as f32 - random(a, b)).powi(2) + (v - b as f32 - random(a + 57, b)).powi(2);
                if d < near.0 {
                    near = (d, a, b);
                }
            }
        }
        // Each chip leans its own way, so other ones light up as the light swings.
        let (d, a, b) = near;
        let chip = 1. - step(0.10, 0.26, d);
        let lean = std::f32::consts::TAU * random(a, b + 77);
        let glow = (0.5 + 0.5 * (lean + turn * 2.4).cos()).powi(5);
        let strength = if size < 0.1 { if matches!(sheen, Sheen::Metallic) { 0.6 * size / 0.085 } else { 0.5 } } else { 1. };
        out = out.map(|v| v * (1. + 0.55 * strength * chip * (random(a + 31, b) - 0.5)));
        out = mix(out, mix(c, WHITE, 0.82), strength * chip * glow * (0.30 + 0.70 * lit));
    }
    out.map(|v| v.clamp(0., 1.))
}

/// One point of a window sample: front film on the left, rear film on the right.
/// Each film is a color and how much of the view it hides.
pub(crate) fn glass(front: (Rgb, f32), rear: (Rgb, f32), x: f32, y: f32) -> Rgb {
    let hill = 0.22 + 0.10 * (x * 3.1 + 0.6).sin();
    let sky = mix([0.62, 0.80, 0.97], [0.99, 0.93, 0.86], step(-1., 0.25, y));
    let view = mix(sky, [0.42, 0.50, 0.52], step(-0.03, 0.03, y - hill));
    let split = x + 0.22 * y;
    let film = |(color, hide): (Rgb, f32)| mix(view, color, hide);
    let same = front == rear;
    let mut c = if same { film(front) } else { mix(film(front), film(rear), step(-0.02, 0.02, split)) };
    if !same {
        c = mix(c, [0.05, 0.07, 0.11], 1. - step(0.03, 0.07, split.abs()));
    }
    // Light sliding over the pane.
    let slide = x + y * 0.9;
    let shine = bump(slide + 0.62, 0.13) + 0.55 * bump(slide + 0.26, 0.05);
    let far = (x * x + y * y).sqrt();
    mix(mix(c, WHITE, 0.34 * shine * (1. - step(0.72, 0.95, far))), [0.85, 0.93, 1.], 0.45 * step(0.84, 1., far))
}

/// A square picture of a disc, `size` pixels wide, with soft edges and premultiplied alpha.
pub(crate) fn bake(size: usize, radius: f32, shade: impl Fn(f32, f32) -> Rgb) -> Vec<[u8; 4]> {
    // Fewer steps per pixel are enough once the pixels are small.
    let fine = if size > 44 { 3 } else { 4 };
    let middle = size as f32 * 0.5;
    let mut out = Vec::with_capacity(size * size);
    for py in 0..size {
        for px in 0..size {
            let (mut sum, mut hits) = ([0.; 3], 0.);
            for n in 0..fine * fine {
                let at = |p: usize, k: usize| (p as f32 + (k as f32 + 0.5) / fine as f32 - middle) / radius;
                let (x, y) = (at(px, n % fine), at(py, n / fine));
                if x * x + y * y <= 1. {
                    let c = shade(x, y);
                    sum = std::array::from_fn(|i| sum[i] + c[i]);
                    hits += 1.;
                }
            }
            let all = (fine * fine) as f32;
            let [r, g, b] = sum.map(|v| (v / all * 255.).round() as u8);
            out.push([r, g, b, (hits / all * 255.).round() as u8]);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finish_names_get_a_fitting_light() {
        for (name, sheen, grain) in [
            ("Gloss", Sheen::Gloss, Grain::Smooth),
            ("Pop IOR 05", Sheen::Gloss, Grain::Smooth),
            ("Solid Metallic", Sheen::Metallic, Grain::Flakes(0.06)),
            ("Solid Matte", Sheen::Matte, Grain::Smooth),
            ("Matte Metallic", Sheen::Matte, Grain::Flakes(0.06)),
            ("Satin Metallic", Sheen::Satin, Grain::Flakes(0.06)),
            ("Chrome", Sheen::Chrome, Grain::Smooth),
            ("Satin Chrome", Sheen::Satin, Grain::Smooth),
            ("Brush Gloss", Sheen::Gloss, Grain::Strokes),
            ("Brushed Metal", Sheen::Metallic, Grain::Lines),
            ("Matte Brushed Metal", Sheen::Matte, Grain::Lines),
            ("Rust Gloss", Sheen::Gloss, Grain::Rust),
            ("Spray Satin", Sheen::Satin, Grain::Spray),
        ] {
            let got = finish(name);
            assert_eq!((got.sheen, got.grain, got.flip), (sheen, grain, false), "{name}");
        }
        assert!(finish("Flip").flip && finish("Large Flake Glitter Flip").flip && finish("Pearlescent").pearl);
    }

    #[test]
    fn balls_have_soft_edges_and_tell_finishes_apart() {
        let size = 40;
        let draw = |name: &str| bake(size, 19., |x, y| ball([0.7, 0.8, 0.3], finish(name), 0., x, y));
        let gloss = draw("Gloss");
        assert_eq!((gloss[0], gloss[size * size / 2 + size / 2][3]), ([0; 4], 255));
        assert!(gloss.iter().filter(|p| p[3] > 0 && p[3] < 255).count() > 60);
        assert!(gloss.iter().all(|p| p[..3].iter().all(|&v| v <= p[3])));
        let names = ["Gloss", "Solid Metallic", "Solid Satin", "Solid Matte", "Chrome", "Brush Gloss", "Brushed Metal", "Rust Gloss", "Spray Gloss",
            "Fine Flake Glitter", "Medium Flake Glitter", "Large Flake Glitter", "Flip", "Pearlescent"];
        let seen: std::collections::BTreeSet<_> = names.iter().map(|name| draw(name)).collect();
        assert_eq!(seen.len(), names.len());
    }
}
