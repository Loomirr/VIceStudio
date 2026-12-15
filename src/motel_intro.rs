//! Silent startup sign. Uses Loomirr's block lettering and a supersampled
//! render of the Studio script. The editor never needs Photoshop, a video player or a network.
#[cfg(test)]
use super::SCREENSHOT;
use super::catalog;
use eframe::egui::{self, Color32 as C, Key, Painter, Pos2, Rect, Stroke, pos2, vec2};
use std::{f32::consts::PI, path::PathBuf};

const CORTEZ: &[u8] = include_bytes!("../assets/art/cortez-night.png");
const LOGO: &[u8] = include_bytes!("../assets/art/motel-neon.png");
#[cfg(test)]
const TUBE: &[u8] = include_bytes!("../assets/art/intro-tube.png");
const SCRIPT: &[u8] = include_bytes!("../assets/art/intro-script.png");
const DURATION: f32 = 4.;
const STARS: [C; 6] = [
    C::from_rgb(99, 221, 255),
    C::from_rgb(132, 204, 255),
    C::from_rgb(179, 183, 255),
    C::from_rgb(221, 165, 248),
    C::from_rgb(255, 146, 219),
    C::from_rgb(255, 121, 185),
];
#[cfg(feature = "ui-capture")]
const FPS: f32 = 60.;
const BLACK: C = C::from_rgb(5, 5, 16);

pub(super) struct Intro {
    active: bool,
    start: Option<f64>,
    enabled: bool,
    steady: bool,
    failed: bool,
    photo: Option<egui::TextureHandle>,
    photo_checked: bool,
    photo_error: Option<&'static str>,
    #[cfg(feature = "ui-capture")]
    recording: Option<Recording>,
}

fn preference() -> Option<PathBuf> {
    Some(
        std::env::current_exe()
            .ok()?
            .with_file_name("vice-startup.json"),
    )
}
fn photo_path() -> Option<PathBuf> {
    Some(preference()?.with_file_name("vice-intro-photo.cache"))
}
const PHOTO_MAGIC: &[u8] = b"VIce Intro v1\n";
fn is_photo_cache(path: &std::path::Path) -> bool {
    use std::io::Read;
    let mut magic = [0; PHOTO_MAGIC.len()];
    std::fs::symlink_metadata(path).is_ok_and(|m| m.is_file())
        && std::fs::File::open(path)
            .and_then(|mut f| f.read_exact(&mut magic))
            .is_ok()
        && magic == PHOTO_MAGIC
}

// Save just the display image, with no original path or EXIF fields.
fn prepare_photo(path: &std::path::Path) -> Option<Vec<u8>> {
    use std::io::{BufReader, Read};
    let meta = std::fs::symlink_metadata(path).ok()?;
    if !meta.is_file() || meta.len() > 48 << 20 {
        return None;
    }
    let mut bytes = Vec::new();
    BufReader::new(std::fs::File::open(path).ok()?)
        .take((48 << 20) + 1)
        .read_to_end(&mut bytes)
        .ok()?;
    if bytes.len() > 48 << 20 {
        return None;
    }
    let format = image::guess_format(&bytes).ok()?;
    if !matches!(format, image::ImageFormat::Png | image::ImageFormat::Jpeg) {
        return None;
    }
    let (w, h) = image::ImageReader::with_format(std::io::Cursor::new(&bytes), format)
        .into_dimensions()
        .ok()?;
    if w == 0 || h == 0 || w > 8192 || h > 8192 || u64::from(w) * u64::from(h) > 34_000_000 {
        return None;
    }
    let img = image::load_from_memory_with_format(&bytes, format).ok()?;
    let rgb = if w.max(h) > 2048 {
        img.thumbnail(2048, 2048).into_rgb8()
    } else {
        img.into_rgb8()
    };
    let mut result = Vec::new();
    image::codecs::jpeg::JpegEncoder::new_with_quality(&mut result, 96)
        .encode_image(&rgb)
        .ok()?;
    Some(result)
}

fn store_photo(path: &std::path::Path, bytes: &[u8]) -> std::io::Result<()> {
    use std::io::Write;
    if path.try_exists()? && !is_photo_cache(path) {
        return Err(std::io::ErrorKind::AlreadyExists.into());
    }
    let mut tmp = tempfile::NamedTempFile::new_in(path.parent().unwrap())?;
    tmp.write_all(PHOTO_MAGIC)?;
    tmp.write_all(bytes)?;
    tmp.persist(path)?;
    Ok(())
}

fn read_photo(ctx: &egui::Context, path: &std::path::Path) -> Option<egui::TextureHandle> {
    use std::io::Read;
    let meta = std::fs::symlink_metadata(path).ok()?;
    if !meta.is_file() || meta.len() > 16 << 20 {
        return None;
    }
    let mut bytes = Vec::new();
    std::fs::File::open(path)
        .ok()?
        .take((16 << 20) + 1)
        .read_to_end(&mut bytes)
        .ok()?;
    if bytes.len() > 16 << 20 {
        return None;
    }
    let jpeg = bytes.strip_prefix(PHOTO_MAGIC)?;
    let (w, h) =
        image::ImageReader::with_format(std::io::Cursor::new(jpeg), image::ImageFormat::Jpeg)
            .into_dimensions()
            .ok()?;
    if w.max(h) > 2048 || image::guess_format(jpeg).ok()? != image::ImageFormat::Jpeg {
        return None;
    }
    catalog::local_art(ctx, "intro-photo", jpeg)
}
fn persist(enabled: bool) -> std::io::Result<()> {
    use std::io::Write;
    let path = preference().ok_or(std::io::ErrorKind::NotFound)?;
    let mut file =
        tempfile::NamedTempFile::new_in(path.parent().ok_or(std::io::ErrorKind::NotFound)?)?;
    file.write_all(if enabled { b"true" } else { b"false" })?;
    file.persist(path)?;
    Ok(())
}
impl Intro {
    pub(super) fn new(normal: bool, steady: bool) -> Self {
        let enabled = preference()
            .and_then(|p| {
                let meta = std::fs::symlink_metadata(&p).ok()?;
                if !meta.is_file() || meta.len() > 16 {
                    return None;
                }
                std::fs::read_to_string(p).ok()?.trim().parse::<bool>().ok()
            })
            .unwrap_or(true);
        let active = normal && enabled && !cfg!(test);
        #[cfg(feature = "ui-capture")]
        let recording = Recording::new();
        #[cfg(feature = "ui-capture")]
        let active =
            recording.is_some() || (active && std::env::var_os("VICE_STUDIO_SCREENSHOT").is_none());
        Self {
            active,
            start: None,
            enabled,
            steady,
            failed: false,
            photo: None,
            photo_checked: false,
            photo_error: None,
            #[cfg(feature = "ui-capture")]
            recording,
        }
    }
    fn load_photo(&mut self, ctx: &egui::Context) {
        if !self.photo_checked {
            self.photo_checked = true;
            self.photo = photo_path().and_then(|path| read_photo(ctx, &path));
        }
    }
    fn choose_photo(
        &mut self,
        ctx: &egui::Context,
        input: &std::path::Path,
    ) -> Result<(), &'static str> {
        let path = photo_path().ok_or("Couldn’t find the app folder.")?;
        if input.canonicalize().ok() == path.canonicalize().ok() && path.exists() {
            return Err("That’s the intro copy. Choose the original screenshot instead.");
        }
        let data = prepare_photo(input)
            .ok_or("Choose a PNG or JPEG screenshot up to 48 MB and 34 megapixels.")?;
        let texture =
            catalog::local_art(ctx, "intro-photo", &data).ok_or("Couldn’t preview this photo.")?;
        store_photo(&path, &data).map_err(|_| "Couldn’t save the intro photo beside the app.")?;
        self.photo = Some(texture);
        self.photo_checked = true;
        Ok(())
    }
    pub(super) fn settings(&mut self, ui: &mut egui::Ui, steady: bool) {
        self.steady = steady;
        self.load_photo(ui.ctx());
        ui.horizontal_wrapped(|ui| {
            if ui
                .checkbox(&mut self.enabled, "Play intro on startup")
                .changed()
            {
                self.failed = persist(self.enabled).is_err();
                if self.failed {
                    self.enabled = !self.enabled;
                }
            }
            if ui.button("Replay intro").clicked() {
                self.active = true;
                self.start = None;
                ui.ctx().request_repaint();
            }
        });
        ui.horizontal_wrapped(|ui| {
            if let Some(tex) = self
                .photo
                .clone()
                .or_else(|| catalog::texture(ui.ctx(), "intro-cortez", CORTEZ))
            {
                ui.add(egui::Image::new(&tex).max_size(vec2(80., 45.)));
            }
            if ui
                .button("Choose intro background…")
                .on_hover_text("A local copy is saved beside the app. Use a 16:9 PNG or JPEG.")
                .clicked()
                && let Some(path) = rfd::FileDialog::new()
                    .add_filter("Screenshot", &["png", "jpg", "jpeg"])
                    .pick_file()
            {
                self.photo_error = self.choose_photo(ui.ctx(), &path).err();
            }
            if self.photo.is_some() && ui.button("Use default").clicked() {
                if photo_path()
                    .is_some_and(|p| is_photo_cache(&p) && std::fs::remove_file(p).is_ok())
                {
                    self.photo = None;
                    self.photo_error = None;
                } else {
                    self.photo_error = Some("Couldn’t reset the intro photo.");
                }
            }
        });
        if let Some(message) = self.photo_error {
            ui.colored_label(super::PINK, message);
        }
        if self.failed {
            ui.colored_label(
                super::PINK,
                "Couldn’t save the startup preference beside the app.",
            );
        }
        ui.add_space(10.);
    }
    pub(super) fn show(&mut self, ctx: &egui::Context) -> bool {
        if !self.active {
            return false;
        }
        self.load_photo(ctx);
        #[cfg(feature = "ui-capture")]
        if let Some(rec) = self.recording.as_mut() {
            rec.frame(ctx, self.photo.as_ref());
            return true;
        }
        if ctx.input(|i| {
            !i.raw.dropped_files.is_empty()
                || !i.raw.hovered_files.is_empty()
                || i.viewport().close_requested()
        }) {
            self.active = false;
            return false;
        }
        if ctx.input(|i| {
            i.pointer.any_pressed()
                || [Key::Escape, Key::Space, Key::Enter]
                    .iter()
                    .any(|&k| i.key_pressed(k))
        }) {
            self.active = false;
            ctx.request_repaint();
            // Eat the skip input, even over a control in the editor.
            ctx.layer_painter(egui::LayerId::background())
                .rect_filled(ctx.screen_rect(), 0, BLACK);
            return true;
        }
        let now = ctx.input(|i| i.time);
        let t = (now - *self.start.get_or_insert(now)) as f32;
        if t >= DURATION {
            self.active = false;
            return false;
        }
        paint(
            ctx,
            t,
            self.steady || ctx.style().animation_time <= 0.,
            true,
            self.photo.as_ref(),
        );
        ctx.request_repaint();
        true
    }
}
fn ramp(t: f32, a: f32, b: f32) -> f32 {
    let u = ((t - a) / (b - a)).clamp(0., 1.);
    u * u * (3. - 2. * u)
}
fn star(p: &Painter, center: Pos2, r: f32, power: f32, color: C) {
    let mut points = [center; 10];
    for (i, q) in points.iter_mut().enumerate() {
        let theta = i as f32 * PI / 5. - PI / 2.;
        *q += vec2(theta.cos(), theta.sin()) * r * if i % 2 == 0 { 1. } else { 0.46 };
    }
    let mut mesh = egui::Mesh::default();
    mesh.colored_vertex(center, color.gamma_multiply(power));
    for q in points {
        mesh.colored_vertex(q, color.gamma_multiply(power));
    }
    for i in 0..10 {
        mesh.add_triangle(0, i + 1, (i + 1) % 10 + 1);
    }
    p.add(mesh);
    for (width, alpha) in [
        (r * 0.49, 0.06 * power),
        (r * 0.23, 0.16 * power),
        (1.1, 0.44 + power * 0.56),
    ] {
        p.add(egui::Shape::closed_line(
            points.to_vec(),
            Stroke::new(width, color.gamma_multiply(alpha)),
        ));
    }
}
fn sign_layout(screen: Rect) -> (Pos2, f32) {
    // Keep the visible wordmark centered. The stars sit below the mark
    // and the image's transparent padding isn't part of its visual bounds.
    let width = (screen.width() * 0.665).min(screen.height() * 1.24);
    (screen.center(), width)
}

fn paint(
    ctx: &egui::Context,
    t: f32,
    steady: bool,
    skip: bool,
    photo: Option<&egui::TextureHandle>,
) {
    let screen = ctx.screen_rect();
    let p = ctx.layer_painter(egui::LayerId::background());
    p.rect_filled(screen, 0, BLACK);
    let full = Rect::from_min_max(Pos2::ZERO, pos2(1., 1.));
    if let Some(city) = photo
        .cloned()
        .or_else(|| catalog::texture(ctx, "intro-cortez", CORTEZ))
    {
        let sz = city.size_vec2();
        let scale = (screen.width() / sz.x).max(screen.height() / sz.y);
        let push = if steady {
            1.
        } else {
            1. + 0.038 * ramp(t, 0., DURATION)
        };
        let bounds = Rect::from_center_size(screen.center(), sz * scale * push);
        if photo.is_some() {
            p.image(city.id(), bounds, full, C::from_rgb(87, 79, 111));
            p.rect_filled(screen, 0, C::from_rgba_unmultiplied(10, 4, 30, 100));
        } else {
            // The hotel shot is already a night exposure. Keep the street lights.
            p.image(city.id(), bounds, full, C::from_gray(228));
        }
    }
    let fade = 1. - ramp(t, DURATION - 0.36, DURATION);
    // Anchor the lighting to the visible sign even when the export padding changes.
    let (mid, w) = sign_layout(screen);
    let scale = w / 1215.;
    let origin = mid - vec2(w / 2., 170. * scale);
    let power = ramp(t, 0.035, 0.31);
    let ignition = ramp(t, 0.24, 1.05);
    let voltage = if steady {
        1.
    } else {
        1. - 0.21 * ramp(t, 1.05, 1.10) * (1. - ramp(t, 1.10, 1.18))
    };
    let halo = ctx
        .data_mut(|d| d.get_temp::<egui::TextureHandle>("intro-halo".into()))
        .unwrap_or_else(|| {
            let mut img = egui::ColorImage::new([128, 128], C::TRANSPARENT);
            for y in 0..128 {
                for x in 0..128 {
                    let d = vec2(x as f32 - 63.5, y as f32 - 63.5).length_sq() / 4096.;
                    img[(x, y)] = C::from_white_alpha((255. * (1. - d).max(0.).powi(3)) as u8);
                }
            }
            let h = ctx.load_texture("Motel light", img, egui::TextureOptions::LINEAR);
            ctx.data_mut(|d| d.insert_temp("intro-halo".into(), h.clone()));
            h
        });
    let glow = |at, size, c: C| {
        p.image(halo.id(), Rect::from_center_size(at, size), full, c);
    };
    glow(mid, vec2(w * 1.9, w * 0.96), C::from_black_alpha(185));
    glow(
        mid - vec2(w * 0.29, 0.),
        vec2(w * 0.70, w * 0.53),
        C::from_rgba_unmultiplied(73, 64, 254, (34. * power) as u8),
    );
    glow(
        mid + vec2(w * 0.19, 0.),
        vec2(w * 0.90, w * 0.51),
        C::from_rgba_unmultiplied(255, 19, 172, (43. * ignition * voltage) as u8),
    );
    // Preserve the original block letters, with the script on its own continuous layer.
    if let Some(mark) = catalog::texture(ctx, "startup-motel", LOGO) {
        let bounds = Rect::from_min_size(origin, vec2(510., 274.) * scale);
        let uv = Rect::from_min_max(Pos2::ZERO, pos2(510. / 1233., 274. / 320.));
        p.image(
            mark.id(),
            bounds,
            uv,
            C::from_gray((34. + power * 221.) as u8),
        );
    }
    if let Some(script) = catalog::texture(ctx, "intro-script", SCRIPT) {
        let area = Rect::from_min_size(origin + vec2(446., 25.) * scale, vec2(780., 292.) * scale);
        let edge = area.left() - 42. * scale + (area.width() + 84. * scale) * ignition;
        // Share the boundary vertices so the moving light never has gaps.
        let mut mesh = egui::Mesh::with_texture(script.id());
        let mut prev = None;
        for x in [
            area.left(),
            edge - 42. * scale,
            edge,
            edge + 42. * scale,
            area.right(),
        ] {
            let x = x.clamp(area.left(), area.right());
            if prev == Some(x) {
                continue;
            }
            prev = Some(x);
            let u = (x - area.left()) / area.width();
            let heat = ((edge - x) / (84. * scale) + 0.5).clamp(0., 1.);
            let color = C::from_gray((26. + 229. * heat * voltage) as u8);
            let n = mesh.vertices.len() as u32;
            mesh.vertices.push(egui::epaint::Vertex {
                pos: pos2(x, area.top()),
                uv: pos2(u, 0.),
                color,
            });
            mesh.vertices.push(egui::epaint::Vertex {
                pos: pos2(x, area.bottom()),
                uv: pos2(u, 1.),
                color,
            });
            if n >= 2 {
                mesh.add_triangle(n - 2, n - 1, n);
                mesh.add_triangle(n, n - 1, n + 1);
            }
        }
        p.add(mesh);
    }
    let radius = (w * 0.021).clamp(11., 42.);
    let y = mid.y + w * 0.161;
    let center = (STARS.len() - 1) as f32 * 0.5;
    for (i, col) in STARS.into_iter().enumerate() {
        let at = pos2(mid.x + (i as f32 - center) * radius * 2.78, y);
        let on = 0.84 + i as f32 * 0.13;
        let light = ramp(t, on, on + 0.11);
        glow(at, vec2(7., 7.) * radius, col.gamma_multiply(light * 0.18));
        star(
            &p,
            at,
            radius * (1. + 0.18 * light * (1. - ramp(t, on + 0.085, on + 0.21))),
            light,
            col,
        );
    }
    if skip {
        p.text(
            screen.right_bottom() - vec2(20., 16.),
            egui::Align2::RIGHT_BOTTOM,
            "Esc  /  Skip",
            egui::FontId::proportional(13.),
            C::from_white_alpha(160),
        );
    }
    let opacity = ramp(t, 0., 0.15) * fade;
    p.rect_filled(screen, 0, BLACK.gamma_multiply(1. - opacity));
}

#[cfg(feature = "ui-capture")]
struct Recording {
    path: PathBuf,
    index: u32,
    waiting: bool,
}
#[cfg(feature = "ui-capture")]
impl Recording {
    fn new() -> Option<Self> {
        let path = PathBuf::from(std::env::var_os("VICE_INTRO_FRAMES")?);
        if !path.is_dir() {
            return None;
        }
        Some(Self {
            path,
            index: 0,
            waiting: false,
        })
    }
    fn frame(&mut self, ctx: &egui::Context, photo: Option<&egui::TextureHandle>) {
        if self.waiting
            && let Some(img) = ctx.input(|i| {
                i.events.iter().find_map(|e| match e {
                    egui::Event::Screenshot { image, .. } => Some(image.clone()),
                    _ => None,
                })
            })
        {
            let rgba: Vec<u8> = img.pixels.iter().flat_map(|p| p.to_array()).collect();
            let path = self.path.join(format!("motel-{:03}.png", self.index));
            assert!(!path.exists());
            image::save_buffer(
                path,
                &rgba,
                img.width() as u32,
                img.height() as u32,
                image::ColorType::Rgba8,
            )
            .unwrap();
            self.index += 1;
            self.waiting = false;
        }
        if self.index >= (DURATION * FPS).round() as u32 {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            return;
        }
        paint(ctx, self.index as f32 / FPS, false, false, photo);
        if !self.waiting && ctx.cumulative_pass_nr() > 3 {
            ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot(Default::default()));
            self.waiting = true;
        }
        ctx.request_repaint();
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn startup_sign_is_centered_and_stars_fit() {
        for (x, y) in [(1280., 720.), (3440., 1440.), (800., 1000.)] {
            let view = Rect::from_min_size(pos2(17., 30.), vec2(x, y));
            let (mid, width) = sign_layout(view);
            assert_eq!(mid, view.center());
            assert!(width <= x);
            assert!(mid.y + width * 0.161 + (width * 0.021).clamp(11., 42.) * 1.18 < view.bottom());
        }
    }

    #[test]
    fn default_uses_the_full_cortez_frame() {
        let ctx = egui::Context::default();
        let _ = ctx.run(
            egui::RawInput {
                max_texture_side: Some(4096),
                ..Default::default()
            },
            |ctx| {
                let city = catalog::texture(ctx, "intro-cortez", CORTEZ).unwrap();
                assert_eq!(city.size(), [2560, 1440]);
            },
        );
        assert_eq!(STARS.len(), 6);
        assert_eq!(DURATION, 4.);
    }

    #[test]
    fn photo_copy_reopens_without_touching_originals() {
        let dir = tempfile::tempdir().unwrap();
        let input = dir.path().join("screenshot.png");
        let cache = dir.path().join("vice-intro-photo.cache");
        std::fs::write(&input, LOGO).unwrap();
        let data = prepare_photo(&input).unwrap();
        assert!(store_photo(&input, &data).is_err());
        assert_eq!(std::fs::read(&input).unwrap(), LOGO);
        store_photo(&cache, &data).unwrap();
        assert!(is_photo_cache(&cache));
        let ctx = egui::Context::default();
        let _ = ctx.run(egui::RawInput::default(), |ctx| {
            assert_eq!(read_photo(ctx, &cache).unwrap().size(), [1233, 320]);
        });
        std::fs::write(&input, b"broken").unwrap();
        assert!(prepare_photo(&input).is_none());
        assert!(!is_photo_cache(&input));
        std::fs::write(&input, SCREENSHOT).unwrap();
        store_photo(&cache, &prepare_photo(&input).unwrap()).unwrap();
        let _ = ctx.run(egui::RawInput::default(), |ctx| {
            assert_eq!(read_photo(ctx, &cache).unwrap().size(), [1920, 1080]);
        });
        assert_eq!(std::fs::read(&input).unwrap(), SCREENSHOT);
    }
    #[test]
    fn intro_art_aligns_and_replay_ends() {
        let logo = image::load_from_memory(LOGO).unwrap().into_rgba8();
        let mask = image::load_from_memory(TUBE).unwrap().into_rgba8();
        assert_eq!(logo.dimensions(), (1233, 320));
        assert_eq!(mask.dimensions(), (738, 251));
        let mut count = 0;
        for (x, y, p) in mask.enumerate_pixels() {
            if p[3] > 128 {
                count += 1;
                assert!(logo[(x + 467, y + 45)][3] > 100);
            }
        }
        assert!(count > 5000);
        let script = image::load_from_memory(SCRIPT).unwrap().into_rgba8();
        assert_eq!(script.dimensions(), (2340, 876));
        // Map each reference glyph pixel into the 3x neon layer, padding included.
        let covered = mask
            .enumerate_pixels()
            .filter(|(x, y, p)| p[3] > 128 && script[((x + 21) * 3 + 1, (y + 20) * 3 + 1)][3] > 100)
            .count();
        assert!(
            covered * 100 > count * 98,
            "Script coverage {covered} of {count}"
        );
        let ctx = egui::Context::default();
        let mut intro = Intro::new(false, true);
        assert!(!intro.active);
        intro.active = true;
        assert_eq!(STARS.len(), 6);
        for (t, state) in [
            (0., true),
            (1., true),
            (3.99, true),
            (4., false),
            (5., false),
        ] {
            let input = egui::RawInput {
                time: Some(t),
                ..Default::default()
            };
            let _ = ctx.run(input, |ctx| assert_eq!(intro.show(ctx), state));
        }
    }
}
