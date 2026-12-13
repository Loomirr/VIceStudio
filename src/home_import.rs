//! Preview local artwork in memory. Only a saved preference creates a copy.
use super::*;
use sha2::{Digest, Sha256};
use std::io::{self, Write};

#[derive(Default)]
pub(super) struct Imports {
    saved: [Option<String>; 2],
    pending: [Option<Vec<u8>>; 2],
    notice: Option<Result<(), String>>,
}

fn key(bytes: &[u8]) -> String {
    let ext = if bytes.starts_with(b"\x89PNG") {
        "png"
    } else {
        "jpg"
    };
    format!("{:x}.{ext}", Sha256::digest(bytes))
}

impl Imports {
    pub(super) fn new(saved: [Option<String>; 2]) -> Self {
        Self {
            saved,
            ..Self::default()
        }
    }
    pub(super) fn read(&self, dir: &Path, index: usize) -> Option<Vec<u8>> {
        if index == 1 && !self.saved[index].as_ref()?.ends_with(".png") {
            return None;
        }
        self.read_photo(dir, index)
    }
    pub(super) fn read_photo(&self, dir: &Path, index: usize) -> Option<Vec<u8>> {
        let name = self.saved[index].as_deref()?;
        let (id, ext) = name.split_once('.')?;
        if id.len() != 64
            || !id.bytes().all(|b| b.is_ascii_hexdigit())
            || !matches!(ext, "png" | "jpg")
        {
            return None;
        }
        let bytes = artwork(&dir.join("Imports").join(name))?;
        (key(&bytes) == name).then_some(bytes)
    }
    pub(super) fn store(&self, dir: &Path) -> io::Result<[Option<String>; 2]> {
        let mut names = self.saved.clone();
        let dest = dir.join("Imports");
        for (slot, bytes) in self.pending.iter().enumerate() {
            let Some(bytes) = bytes else { continue };
            let name = key(bytes);
            let path = dest.join(&name);
            fs::create_dir_all(&dest)?;
            if artwork(&path).as_ref() != Some(bytes) {
                let mut tmp = tempfile::NamedTempFile::new_in(&dest)?;
                tmp.write_all(bytes)?;
                tmp.as_file().sync_all()?;
                tmp.persist_noclobber(path).map_err(|err| err.error)?;
            }
            names[slot] = Some(name);
        }
        Ok(names)
    }
}

impl Art {
    const CARD_KEYS: [&'static str; 2] = ["@manual", "@auto"];
    pub(super) fn card_crop(&self, index: usize) -> Framing {
        self.crops
            .get(Self::CARD_KEYS[index])
            .copied()
            .unwrap_or(Framing {
                zoom: 1.,
                x: 0.5,
                y: 0.27,
            })
    }
    fn reset_card(&mut self, index: usize) {
        self.portraits.saved[index] = None;
        self.portraits.pending[index] = None;
        self.cards[index] = self.originals[index].clone();
        self.crops.remove(Self::CARD_KEYS[index]);
    }
    fn try_card(&mut self, ctx: &egui::Context, index: usize, path: &Path) -> Result<(), String> {
        let bytes = artwork(path).ok_or("Choose a JPEG or PNG under 16 MiB and 16 megapixels.")?;
        let tex =
            catalog::local_art(ctx, "card-preview", &bytes).ok_or("Couldn’t read this image.")?;
        self.portraits.pending[index] = Some(bytes);
        self.cards[index] = Some(tex);
        self.crops.remove(Self::CARD_KEYS[index]);
        Ok(())
    }
    pub(super) fn card_controls(&mut self, ui: &mut egui::Ui, aspect: Option<f32>) {
        ui.label("Drag each photo to frame it on its card.");
        for (i, label, color, choose, reset) in [
            (0, "MANUAL", ICE, "Choose manual photo…", "Reset manual"),
            (
                1,
                "AUTOSAVE",
                PINK,
                "Choose autosave photo…",
                "Reset autosave",
            ),
        ] {
            ui.push_id(i, |ui| {
                ui.add_space(6.);
                let width = ui.available_width().min(aspect.map_or(f32::INFINITY, |ratio|ratio*168.));
                let height=aspect.map_or_else(||(width/3.7).max(100.), |ratio|width/ratio);
                let (r, drag) = ui
                    .allocate_exact_size(vec2(width,height), egui::Sense::drag());
                let p = ui.painter_at(r);
                let base = if i == 0 {
                    C::from_rgb(22, 34, 55)
                } else {
                    C::from_rgb(45, 26, 49)
                };
                p.rect_filled(r, 10, base);
                let mut crop = self.card_crop(i);
                if let Some(tex) = &self.cards[i] {
                    let frame = if aspect.is_some(){r}else{egui::Rect::from_min_max(r.min+vec2(0.4*r.width(),0.), r.max)};
                    let ratio = frame.aspect_ratio() / tex.aspect_ratio();
                    if drag.dragged() {
                        crop.pan(ratio, false, drag.drag_delta() / frame.size());
                    }
                    if aspect.is_some(){home_library::cover(&p,frame,tex,crop,base);}
                    else {paint_portrait(&p,frame,tex,crop,base);}
                }
                p.rect_stroke(
                    r,
                    10,
                    egui::Stroke::new(1., if drag.hovered() { color } else { EDGE }),
                    egui::StrokeKind::Inside,
                );
                let anchor=if aspect.is_some(){r.left_bottom()-vec2(0.,34.)}else{r.left_center()};
                p.rect_filled(
                    egui::Rect::from_min_size(anchor - vec2(0., 19.), vec2(3., 38.)),
                    2,
                    color,
                );
                p.text(
                    anchor + vec2(17., -15.),
                    egui::Align2::LEFT_CENTER,
                    label,
                    FontId::monospace(13.),
                    color,
                );
                p.text(
                    anchor + vec2(17., 12.),
                    egui::Align2::LEFT_CENTER,
                    if i == 0 {
                        "Latest manual"
                    } else {
                        "Latest autosave"
                    },
                    display(if width > 390. { 23. } else { 17. }),
                    WHITE,
                );
                let moved = drag.dragged();
                drag.on_hover_cursor(egui::CursorIcon::Grab);
                ui.horizontal_wrapped(|ui| {
                    let zoomed = ui
                        .add(
                            egui::Slider::new(&mut crop.zoom, 1.0..=3.0)
                                .fixed_decimals(2)
                                .suffix("×"),
                        )
                        .changed();
                    if zoomed || moved {
                        self.crops.insert(Self::CARD_KEYS[i].into(), crop);
                    }
                    if ui.button(choose).clicked()
                        && let Some(path) = rfd::FileDialog::new()
                            .add_filter("Photo", &["jpg", "jpeg", "png"])
                            .pick_file()
                    {
                        self.portraits.notice = Some(self.try_card(ui.ctx(), i, &path));
                    }
                    if ui.button(reset).clicked() {
                        self.reset_card(i);
                        self.portraits.notice = None;
                    }
                });
            });
        }
        ui.add_space(6.);
        if let Some(Err(msg)) = &self.portraits.notice {
            ui.colored_label(PINK, msg);
        }
        ui.weak("Use a 1280 × 720 shot. Keep faces above centre and clear of the upper left label. Done previews this session. Set as default saves local copies.");
        ui.weak("To pin a photo to one slot, use the + on its Timeline tile.");
    }
    fn try_art(&mut self, ctx: &egui::Context, path: &Path, logo: bool) -> Result<(), String> {
        let bytes = artwork(path).ok_or("Choose a JPEG or PNG under 16 MiB and 16 megapixels.")?;
        if logo && !bytes.starts_with(b"\x89PNG") {
            return Err("Choose a PNG for your wordmark.".into());
        }
        let tex =
            catalog::local_art(ctx, "home-preview", &bytes).ok_or("Couldn’t read this image.")?;
        if logo {
            self.logo = Some(tex);
            self.lettering = Lettering::Custom;
        } else {
            self.current = self
                .scenes
                .iter()
                .position(|(name, _)| *name == "My shot")
                .unwrap_or(self.scenes.len());
            if self.current == self.scenes.len() {
                self.scenes.push(("My shot", tex));
            } else {
                self.scenes[self.current].1 = tex;
            }
            self.crops.remove("My shot");
        }
        self.imports.pending[usize::from(logo)] = Some(bytes);
        Ok(())
    }
    pub(super) fn import_controls(&mut self, ui: &mut egui::Ui) {
        ui.horizontal_wrapped(|ui| {
            for (logo, label) in [(false, "Choose screenshot…"), (true, "Choose wordmark…")] {
                if ui.button(label).clicked() {
                    let picker = rfd::FileDialog::new();
                    let picker = if logo {
                        picker.add_filter("Wordmark", &["png"])
                    } else {
                        picker.add_filter("Screenshot", &["jpg", "jpeg", "png"])
                    };
                    if let Some(path) = picker.pick_file() {
                        let result = self.try_art(ui.ctx(), &path, logo);
                        self.imports.notice = Some(result);
                        ui.ctx().request_repaint();
                    }
                }
            }
        });
        match &self.imports.notice {
            Some(Err(msg)) => {
                ui.colored_label(PINK, msg);
            }
            _ => {
                ui.weak("Done previews for this session. Set as default saves a local copy.");
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn home_pair_preserves_sibling_and_reset() {
        let tmp = tempfile::tempdir().unwrap();
        let ctx = egui::Context::default();
        let mut art = Art::load(&ctx, None);
        let path = tmp.path().join("cover.jpg");
        fs::write(&path, SCREENSHOT).unwrap();
        for i in 0..2 {
            art.try_card(&ctx, i, &path).unwrap();
        }
        let names = art.portraits.store(tmp.path()).unwrap();
        assert_eq!(names[0], names[1]);
        art.portraits = Imports::new(names);
        assert_eq!(art.portraits.read_photo(tmp.path(), 1).unwrap(), SCREENSHOT);
        art.crops.insert(
            Art::CARD_KEYS[0].into(),
            Framing {
                zoom: 2.,
                x: 0.,
                y: 0.,
            },
        );
        art.reset_card(1);
        assert!(art.portraits.store(tmp.path()).unwrap()[1].is_none());
        assert_eq!(art.card_crop(0).zoom, 2.);
        assert_eq!(art.portraits.read_photo(tmp.path(), 0).unwrap(), SCREENSHOT);
        assert_eq!(fs::read(path).unwrap(), SCREENSHOT);
    }
    #[test]
    fn home_import_preview_save_and_reload() {
        let tmp = tempfile::tempdir().unwrap();
        let photo = tmp.path().join("photo.jpg");
        let logo = tmp.path().join("studio.png");
        let dir = tmp.path().join("Artwork");
        fs::write(&photo, SCREENSHOT).unwrap();
        let image = include_bytes!("../assets/art/app-icon.png");
        fs::write(&logo, image).unwrap();
        let ctx = egui::Context::default();
        let mut art = Art::load(&ctx, None);
        assert!(art.try_art(&ctx, &photo, true).is_err());
        art.try_art(&ctx, &photo, false).unwrap();
        let size = art.scenes.len();
        art.try_art(&ctx, &photo, false).unwrap();
        assert_eq!(art.scenes.len(), size);
        assert_eq!(art.scenes[art.current].0, "My shot");
        art.try_art(&ctx, &logo, true).unwrap();
        assert_eq!(art.lettering, Lettering::Custom);
        assert!(!dir.exists());
        let names = art.imports.store(&dir).unwrap();
        assert_eq!(art.imports.store(&dir).unwrap(), names);
        let saved = Imports::new(names.clone());
        assert_eq!(saved.read(&dir, 0).unwrap().as_slice(), SCREENSHOT);
        assert_eq!(saved.read(&dir, 1).unwrap().as_slice(), image);
        assert!(
            Imports::new([Some("../../photo.jpg".into()), None])
                .read(&dir, 0)
                .is_none()
        );
        let path = dir.join("Imports").join(names[1].as_ref().unwrap());
        fs::write(&path, b"other").unwrap();
        assert!(saved.read(&dir, 1).is_none());
        assert!(art.imports.store(&dir).is_err());
        assert_eq!(fs::read(&path).unwrap(), b"other");
        assert_eq!(fs::read(&logo).unwrap().as_slice(), image);
    }
}
