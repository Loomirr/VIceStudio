//! Geometry-only, offline OBJ viewer. Ignore materials and all external references.
use eframe::egui::{self, Color32 as C, ColorImage, TextureHandle, vec2};
use std::{io::Read, path::Path, sync::Arc};
type V = [f32; 3];
type Paint = (u8,[Option<&'static str>; 3]);
const LIMIT: u64 = 16 << 20;
#[derive(Default)]
struct Mesh {
    vertices: Vec<V>,
    faces: Vec<([usize; 3], u8)>,
}
fn sub(a: V, b: V) -> V {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
fn unit([x, y, z]: V) -> V {
    let s = (x * x + y * y + z * z).sqrt().max(1e-12);
    [x / s, y / s, z / s]
}
fn normal(a: V, b: V, c: V) -> V {
    let [x, y, z] = sub(b, a);
    let [u, v, w] = sub(c, a);
    unit([y * w - z * v, z * u - x * w, x * v - y * u])
}
impl Mesh {
    fn read(path: &Path) -> Result<Self, String> {
        let f = std::fs::File::open(path).map_err(|e| e.to_string())?;
        if !f.metadata().is_ok_and(|m| m.is_file() && m.len() <= LIMIT) {
            return Err("Choose an OBJ file up to 16 MiB.".into());
        }
        let mut s = String::new();
        f.take(LIMIT + 1)
            .read_to_string(&mut s)
            .map_err(|_| "Expected a text OBJ file.")?;
        if s.len() > LIMIT as usize {
            return Err("OBJ larger than 16 MiB.".into());
        }
        Self::parse(&s).map_err(str::to_owned)
    }
    fn parse(s: &str) -> Result<Self, &'static str> {
        let mut m = Mesh::default();
        for line in s.lines() {
            let mut fields = line.split('#').next().unwrap().split_ascii_whitespace();
            match fields.next() {
                Some("v") => {
                    if m.vertices.len() >= 200_000 {
                        return Err("Too many vertices. Limit 200,000.");
                    }
                    let mut p = [0.; 3];
                    for v in &mut p {
                        *v = fields
                            .next()
                            .and_then(|s| s.parse::<f32>().ok())
                            .filter(|v| v.is_finite() && v.abs() <= 1e8)
                            .ok_or("Invalid vertex.")?;
                    }
                    m.vertices.push(p);
                }
                Some("f") => {
                    let mut face = Vec::new();
                    for token in fields {
                        let i = token
                            .split('/')
                            .next()
                            .and_then(|s| s.parse::<i64>().ok())
                            .ok_or("Invalid OBJ face index.")?;
                        let n = m.vertices.len() as i64;
                        if i == 0 || i > n || i < -n || face.len() >= 256 {
                            return Err("Invalid face or polygon larger than 256 corners.");
                        }
                        face.push(if i < 0 {
                            (n + i) as usize
                        } else {
                            i as usize - 1
                        });
                    }
                    if face.len() < 3 {
                        return Err("Incomplete OBJ face.");
                    }
                    for pair in face[1..].windows(2) {
                        if m.faces.len() >= 180_000 {
                            return Err("Too many triangles. Limit 180,000.");
                        }
                        m.faces.push(([face[0], pair[0], pair[1]], 0));
                    }
                }
                _ => {}
            }
        }
        if m.faces.is_empty() {
            return Err("No OBJ faces found.");
        }
        m.normalize()?;
        if !m
            .faces
            .iter()
            .any(|([a, b, c], _)| normal(m.vertices[*a], m.vertices[*b], m.vertices[*c]) != [0.; 3])
        {
            return Err("Mesh has no visible surface.");
        }
        Ok(m)
    }
    fn normalize(&mut self) -> Result<(), &'static str> {
        let mut low = [f32::MAX; 3];
        let mut high = [f32::MIN; 3];
        for p in &self.vertices {
            for i in 0..3 {
                low[i] = low[i].min(p[i]);
                high[i] = high[i].max(p[i]);
            }
        }
        let extent = sub(high, low).into_iter().fold(0., f32::max);
        if extent < 1e-8 {
            return Err("Empty geometry.");
        }
        for p in &mut self.vertices {
            for i in 0..3 {
                p[i] = (p[i] - (low[i] + high[i]) * 0.5) * 2. / extent;
            }
        }
        Ok(())
    }
    // Original speed-form paint sample, deliberately independent of game meshes.
    fn sample() -> Self {
        let mut m = Self::default();
        for (part, sections) in [
            (
                0,
                &[
                    (-2., 0.58, 0.35, 0.58),
                    (-1.84, 0.87, 0.22, 0.70),
                    (-1.3, 0.96, 0.21, 0.82),
                    (-0.68, 0.93, 0.20, 0.85),
                    (0.5, 0.92, 0.20, 0.86),
                    (1.3, 0.99, 0.20, 0.91),
                    (1.85, 0.90, 0.31, 0.88),
                    (2., 0.79, 0.41, 0.84),
                ][..],
            ),
            (
                1,
                &[
                    (-0.87, 0.8, 0.79, 0.84),
                    (-0.25, 0.69, 0.8, 1.29),
                    (0.13, 0.67, 0.81, 1.36),
                    (0.64, 0.67, 0.82, 1.33),
                    (1.44, 0.78, 0.84, 0.91),
                ][..],
            ),
        ] {
            let base = m.vertices.len();
            let n = 20;
            for (s, &(x, w, lo, hi)) in sections.iter().enumerate() {
                for j in 0..n {
                    let t = std::f32::consts::TAU * j as f32 / n as f32;
                    let curve = |x: f32| x.signum() * x.abs().powf(0.48);
                    m.vertices.push([
                        x,
                        lo + (hi - lo) * (0.5 + 0.5 * curve(t.cos())),
                        w * curve(t.sin()),
                    ]);
                }
                let start = base + s * n;
                if s == 0 || s + 1 == sections.len() {
                    for j in 1..n - 1 {
                        m.faces.push(([start, start + j, start + j + 1], part));
                    }
                }
                if s > 0 {
                    for j in 0..n {
                        let a = start + j;
                        let b = start + (j + 1) % n;
                        let material =
                            if part == 1 && (1..=3).contains(&s) && (j == 0 || j == n - 1) {
                                0
                            } else {
                                part
                            };
                        m.faces
                            .extend([([a, b, a - n], material), ([b, b - n, a - n], material)]);
                    }
                }
            }
        }
        for x in [-1.29, 1.3] {
            for side in [-1., 1.] {
                let base = m.vertices.len();
                for (r, z) in [
                    (0.405, 0.78),
                    (0.405, 0.985),
                    (0.365, 1.),
                    (0.273, 1.001),
                    (0.23, 1.012),
                    (0.07, 1.013),
                    (0., 1.014),
                ] {
                    for i in 0..32 {
                        let t = std::f32::consts::TAU * i as f32 / 32.;
                        m.vertices
                            .push([x + r * t.cos(), 0.405 + r * t.sin(), side * z]);
                    }
                }
                for j in 0..6 {
                    for i in 0..32 {
                        let a = base + 32 * j + i;
                        let b = base + 32 * j + (i + 1) % 32;
                        let k = if j < 3 || (j == 4 && i % 4 > 0) { 2 } else { 3 };
                        m.faces
                            .extend([([a, b, a + 32], k), ([b, b + 32, a + 32], k)]);
                    }
                }
            }
        }
        m.normalize().unwrap();
        m
    }
}
#[derive(Clone, Copy, PartialEq)]
struct View {
    yaw: f32,
    pitch: f32,
    zoom: f32,
    rgb: [u8; 3],
    shine: [u8; 3],
    finish: u8,
}
impl Default for View {
    fn default() -> Self {
        Self {
            yaw: 0.68,
            pitch: 0.29,
            zoom: 1.,
            rgb: [224, 73, 130],
            shine: [226, 244, 255],
            finish: 1,
        }
    }
}
fn render(mesh: &Mesh, view: View, size: [usize; 2]) -> Result<ColorImage, &'static str> {
    let [w, h] = size;
    let mut out = ColorImage::new(size, C::BLACK);
    for y in 0..h {
        let t = 1. - (y as f32 / h as f32 - 0.62).abs();
        out.pixels[y * w..(y + 1) * w].fill(C::from_rgb(
            (12. + 17. * t) as u8,
            (14. + 25. * t) as u8,
            (27. + 33. * t) as u8,
        ));
    }
    let mut depth = vec![f32::NEG_INFINITY; w * h];
    let (sy, cy) = view.yaw.sin_cos();
    let (sp, cp) = view.pitch.sin_cos();
    let scale = w.min(h) as f32 * 0.40 * view.zoom;
    let pts: Vec<_> = mesh
        .vertices
        .iter()
        .map(|&[x, y, z]| {
            let d = z * cy - x * sy;
            [
                w as f32 * 0.5 + (x * cy + z * sy) * scale,
                h as f32 * 0.5 - (y * cp - d * sp) * scale,
                d * cp + y * sp,
            ]
        })
        .collect();
    let mut work = 0usize;
    for &([ia, ib, ic], material) in &mesh.faces {
        let (a, b, c) = (pts[ia], pts[ib], pts[ic]);
        let [x1, y1, _] = sub(b, a);
        let [x2, y2, _] = sub(c, a);
        let area = x1 * y2 - y1 * x2;
        if area.abs() < 0.0001 {
            continue;
        }
        let range = |i: usize, n: usize| {
            (a[i].min(b[i]).min(c[i]) as usize).min(n)
                ..(a[i].max(b[i]).max(c[i]).ceil() as usize).min(n)
        };
        let xs = range(0, w);
        let ys = range(1, h);
        work += xs.len() * ys.len();
        if work > 35_000_000 {
            return Err("Too much overlapping geometry. Try a simplified mesh.");
        }
        let [nx, ny, nz] = normal(a, b, c).map(|n| n * area.signum());
        let light = (-nx * 0.36 - ny * 0.81 + nz * 0.45).max(0.);
        let base = match material {
            1 => [29, 53, 78],
            2 => [18, 21, 29],
            3 => [192, 205, 223],
            _ => view.rgb,
        };
        let mut spec =
            (-nx * 0.23 - ny * 0.51 + nz * 0.828)
                .clamp(0., 1.)
                .powi(match view.finish {
                    0 => 32,
                    1 => 12,
                    _ => 5,
                });
        if material == 2 {
            spec *= 0.07
        }
        let color = |i: usize| {
            (base[i] as f32 * (0.39 + light * 0.78)
                + view.shine[i] as f32 * spec * 0.69
                + (1. - nz).powi(3) * 36.) as u8
        };
        let rgb = C::from_rgb(color(0), color(1), color(2));
        for y in ys {
            for x in xs.clone() {
                let dx = x as f32 + 0.5 - a[0];
                let dy = y as f32 + 0.5 - a[1];
                let u = (dx * y2 - dy * x2) / area;
                let v = (dy * x1 - dx * y1) / area;
                if u < -0.00001 || v < -0.00001 || u + v > 1.00001 {
                    continue;
                }
                let z = a[2] + u * (b[2] - a[2]) + v * (c[2] - a[2]);
                let idx = y * w + x;
                if z > depth[idx] {
                    depth[idx] = z;
                    out.pixels[idx] = rgb;
                }
            }
        }
    }
    Ok(out)
}
#[derive(Default, Clone)]
struct Viewer {
    mesh: Option<Arc<Mesh>>,
    name: String,
    view: View,
    texture: Option<TextureHandle>,
    last: Option<(View, [usize; 2])>,
    error: Option<String>,
    custom: bool,
}
impl Viewer {
    fn draw(&mut self, ui: &mut egui::Ui, paint: Option<Paint>) {
        let sample = paint.is_some();
        if self.mesh.is_none() && sample {
            self.mesh = Some(Arc::new(Mesh::sample()));
            self.view.zoom = 1.67;
        }
        ui.horizontal_wrapped(|ui| {
            if ui.button("Open OBJ…").clicked()
                && let Some(file) = rfd::FileDialog::new()
                    .add_filter("Wavefront mesh", &["obj"])
                    .pick_file()
            {
                match Mesh::read(&file) {
                    Ok(m) => {
                        self.name = file
                            .file_name()
                            .unwrap_or_default()
                            .to_string_lossy()
                            .into_owned();
                        self.mesh = Some(Arc::new(m));
                        self.view = View::default();
                        self.last = None;
                        self.error = None;
                    }
                    Err(e) => self.error = Some(e),
                }
            }
            if !self.name.is_empty() && ui.button("Unload").clicked() {
                *self = Self::default();
                ui.ctx().request_repaint();
            }
            if let Some(m) = &self.mesh {
                ui.weak(format!(
                    "{}  ·  {} triangles",
                    if self.name.is_empty() {
                        "VIce paint sample"
                    } else {
                        crate::privacy::label(&self.name, "Imported mesh")
                    },
                    m.faces.len()
                ));
            }
        });
        if let Some(e) = &self.error {
            ui.colored_label(crate::studio_ui::PINK, e);
        }
        let Some(mesh) = &self.mesh else {
            ui.weak("Open your own OBJ to rotate and inspect it. Geometry only, up to 16 MiB.");
            return;
        };
        if let Some((channel,[color, shine, finish])) = paint {
            ui.checkbox(&mut self.custom, "Use a custom preview color");
            if !self.custom {
                self.view.rgb = color
                    .and_then(crate::paint_palette::rgb)
                    .unwrap_or([152, 164, 182]);
                self.view.shine = shine
                    .and_then(crate::paint_palette::rgb)
                    .unwrap_or([235, 245, 255]);
                self.view.finish = match finish {
                    Some("gloss" | "gloss_smooth" | "metal_chrome") => 0,
                    Some(
                        "carbon" | "matte_solid" | "matte_metallic" | "metal_brushed_matte" | "raw",
                    ) => 2,
                    _ => 1,
                };
                ui.weak(format!(
                    "Paint {channel}  ·  {}  /  {}",
                    color
                        .map(|k| crate::respray_catalog::named(k).map_or(k, |p| p.name))
                        .unwrap_or("neutral preview")
                        .replace('_', " "),
                    finish.map(crate::garage::paint::pretty).unwrap_or_else(|| "unknown finish".into())
                ));
                if finish.is_some_and(|s| s.starts_with("ior_") || s.starts_with("factory_") || s.starts_with("bad_rust_") || s == "colorshift") {
                    ui.weak("This preview shows the base paint only. Check the finish effect in-game.");
                }
            }
        }
        let width = ui.available_width().clamp(100., 760.);
        let height = (width * 0.51).clamp(155., 330.);
        let (rect, r) = ui.allocate_exact_size(vec2(width, height), egui::Sense::drag());
        if r.dragged() {
            let d = ui.input(|i| i.pointer.delta());
            self.view.yaw += d.x * 0.012;
            self.view.pitch = (self.view.pitch + d.y * 0.012).clamp(-1.56, 1.56);
        }
        let size = [(width * 1.25) as usize, (height * 1.25) as usize];
        if self.last != Some((self.view, size)) {
            self.last = Some((self.view, size));
            match render(mesh, self.view, size) {
                Ok(im) => {
                    if let Some(t) = &mut self.texture {
                        t.set(im, egui::TextureOptions::LINEAR)
                    } else {
                        self.texture = Some(ui.ctx().load_texture(
                            "vice-mesh",
                            im,
                            egui::TextureOptions::LINEAR,
                        ));
                    }
                }
                Err(e) => {
                    self.texture = None;
                    self.error = Some(e.into());
                }
            }
        }
        if let Some(texture) = &self.texture {
            ui.painter().image(
                texture.id(),
                rect,
                egui::Rect::from_min_max(egui::Pos2::ZERO, egui::pos2(1., 1.)),
                C::WHITE,
            );
        }
        ui.horizontal_wrapped(|ui| {
            if ui.button("Reset view").clicked() {
                self.view.yaw = 0.68;
                self.view.pitch = 0.29;
                self.view.zoom = if self.name.is_empty() { 1.67 } else { 1. };
            }
            ui.add(egui::Slider::new(&mut self.view.zoom, 0.4..=3.0).text("Zoom"));
            if self.custom || !sample {
                ui.color_edit_button_srgb(&mut self.view.rgb);
                ui.selectable_value(&mut self.view.finish, 0, "Gloss");
                ui.selectable_value(&mut self.view.finish, 1, "Metallic");
                ui.selectable_value(&mut self.view.finish, 2, "Soft");
            }
        });
        ui.weak("Drag to orbit. Approximate lighting and color. Preview only, no save changes.");
    }
}
pub(crate) fn show(ui: &mut egui::Ui, key: impl std::hash::Hash, paint: Option<Paint>) {
    let id = egui::Id::new(("mesh", key));
    let expanded = cfg!(feature = "ui-capture")
        && paint.is_some()
        && std::env::var("VICE_STUDIO_PREVIEW_PAGE").as_deref() == Ok("Paint");
    egui::CollapsingHeader::new(if paint.is_some() {
        "3D paint preview"
    } else {
        "3D viewer · local OBJ"
    })
    .default_open(expanded)
    .id_salt(id)
    .show(ui, |ui| {
        // Keep only the last mesh in memory, even when browsing hundreds of cards.
        let cache = egui::Id::new("vice-active-mesh");
        let mut v = ui
            .ctx()
            .data_mut(|d| d.get_temp::<(egui::Id, Viewer)>(cache))
            .filter(|(key, _)| *key == id)
            .map(|(_, v)| v)
            .unwrap_or_default();
        v.draw(ui, paint);
        ui.ctx().data_mut(|d| d.insert_temp(cache, (id, v)));
    });
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn obj_real_geometry_and_rejections() {
        let mesh = Mesh::parse(
            "mtllib ignored.mtl\nv -1 1 0\nv 1 1 0\nv 1 -1 0\nv -1 -1 0\nf -4/1 -3/2 -2/3 -1/4",
        )
        .unwrap();
        assert_eq!(mesh.faces.len(), 2);
        let v = View::default();
        let image = render(&mesh, v, [120, 100]).unwrap();
        assert_ne!(image[(60, 50)], image[(0, 50)]);
        let side = render(&mesh, View { yaw: 1.4, ..v }, [120, 100]).unwrap();
        assert_ne!(side.pixels, image.pixels);
        for f in ["1 2 4", "-4 2 3", "0 2 3", "1 1 1", "1 2", "1 2 NaN"] {
            assert!(Mesh::parse(&format!("v 0 0 0\nv 1 0 0\nv 1 1 0\nf {f}")).is_err());
        }
    }
    #[test]
    fn depth_and_paint_are_visible() {
        let mut m = Mesh {
            vertices: vec![
                [-1., -1., 0.],
                [1., -1., 0.],
                [0., 1., 0.],
                [-1., -1., 1.],
                [1., -1., 1.],
                [0., 1., 1.],
            ],
            faces: vec![([0, 1, 2], 0), ([3, 4, 5], 1)],
        };
        let v = View {
            pitch: 0.,
            yaw: 0.,
            ..Default::default()
        };
        let r = |m: &Mesh| render(m, v, [120, 100]).unwrap().pixels;
        let front = r(&m);
        m.faces.reverse();
        assert_eq!(front, r(&m));
        m.faces.remove(0);
        assert_ne!(front, r(&m));
        let m = Mesh::sample();
        assert_ne!(
            r(&m),
            render(
                &m,
                View {
                    rgb: [0, 0, 0],
                    ..v
                },
                [120, 100]
            )
            .unwrap()
            .pixels
        );
    }
}
