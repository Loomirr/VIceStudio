use super::{TextureHandle, egui, remember_texture};
use std::{collections::HashMap, path::PathBuf, sync::OnceLock};

struct Library {
    root: PathBuf,
    entries: HashMap<String, (String, String)>,
}

fn safe_name(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 160
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-'))
}

impl Library {
    fn path(&self, file: &str) -> PathBuf {
        let compact = self.root.join(format!("{file}.webp"));
        if compact.is_file() { compact } else { self.root.join(format!("{file}.png")) }
    }

    fn open(root: PathBuf) -> Option<Self> {
        let file = root.join("bindings.json");
        if file.metadata().ok()?.len() > 8 << 20 {
            return None;
        }
        let entries: HashMap<String, (String, String)> =
            serde_json::from_slice(&std::fs::read(file).ok()?).ok()?;
        if !entries.values().all(|(file, _)| safe_name(file)) {
            return None;
        }
        Some(Self { root, entries })
    }

    fn load(&self, ctx: &egui::Context, key: &str, shape: bool) -> Option<(TextureHandle, bool)> {
        let (file, kind) = self.entries.get(key)?;
        let approximate = kind == "shape";
        if approximate && !shape
            || !matches!(
                kind.as_str(),
                "portrait" | "item" | "variant" | "outfit" | "shape"
            )
        {
            return None;
        }
        let label = format!("studio-local-{file}");
        let id = egui::Id::new(("vice-art", &label));
        if let Some(tex) = ctx.data_mut(|d| d.get_temp::<TextureHandle>(id)) {
            return Some((tex, approximate));
        }
        let path = self.path(file);
        let meta = path.symlink_metadata().ok()?;
        if !meta.is_file() || meta.len() > 4 << 20 {
            return None;
        }
        let bytes = std::fs::read(path).ok()?;
        if !matches!(image::guess_format(&bytes).ok()?, image::ImageFormat::Png | image::ImageFormat::WebP) { return None; }
        let (w,h) = image::ImageReader::new(std::io::Cursor::new(&bytes))
            .with_guessed_format().ok()?.into_dimensions().ok()?;
        if !(1..=1024).contains(&w) || !(1..=1024).contains(&h) { return None; }
        let (tex, size) = super::decode_texture(ctx, &label, &bytes, egui::TextureOptions::LINEAR)?;
        remember_texture(ctx, id, size, &tex);
        Some((tex, approximate))
    }
}

/// The owner's own picture for a menu, from vice-previews/pages.
pub(crate) fn page(name: &str) -> Option<Vec<u8>> {
    owned("pages", name)
}
/// The owner's picture of an item, from vice-previews/items.
pub(crate) fn item_file(name: &str) -> Option<Vec<u8>> {
    owned("items", name)
}
fn owned(folder: &str, name: &str) -> Option<Vec<u8>> {
    if !safe_name(name) {
        return None;
    }
    let beside = std::env::current_exe().ok().and_then(|p| Some(p.parent()?.join("vice-previews")));
    std::env::var_os("VICE_PREVIEWS").map(PathBuf::from).into_iter().chain(beside).find_map(|root| {
        ["png", "jpg", "jpeg", "webp"].iter().find_map(|ext| {
            let path = root.join(folder).join(format!("{name}.{ext}"));
            let meta = std::fs::symlink_metadata(&path).ok()?;
            (meta.is_file() && meta.len() < 48_000_000).then(|| std::fs::read(path).ok())?
        })
    })
}

/// Bytes of a mission picture, if the optional folder has it.
pub(crate) fn mission(code: &str) -> Option<Vec<u8>> {
    if !safe_name(code) {
        return None;
    }
    let beside = std::env::current_exe().ok().and_then(|p| Some(p.parent()?.join("vice-previews")));
    std::env::var_os("VICE_PREVIEWS").map(PathBuf::from).into_iter().chain(beside).find_map(|root| {
        let path = root.join("missions").join(format!("{code}.webp"));
        let meta = std::fs::symlink_metadata(&path).ok()?;
        (meta.is_file() && meta.len() < 4_000_000).then(|| std::fs::read(path).ok())?
    })
}

fn library() -> Option<&'static Library> {
    static LIB: OnceLock<Option<Library>> = OnceLock::new();
    LIB.get_or_init(|| {
        let exe = std::env::current_exe().ok()?;
        let folder = exe.parent()?;
        std::env::var_os("VICE_PREVIEWS")
            .map(PathBuf::from)
            .into_iter()
            .chain([
                folder.join("vice-previews"),
                folder.join("Local/ModelExplorer/studio-stills"),
            ])
            .find_map(Library::open)
    })
    .as_ref()
}

pub(crate) fn preview(ctx:&egui::Context,key:&str)->Option<(TextureHandle,bool)>{
    library()?.load(ctx,key,true)
}
pub(super) fn exact(ctx: &egui::Context, key: &str) -> Option<TextureHandle> {
    library()?.load(ctx, key, false).map(|v| v.0)
}
pub(crate) fn available(key: &str) -> bool {
    library().is_some_and(|lib| {
        lib.entries.get(key).is_some_and(|(file, kind)| {
            kind == "item" && lib.path(file).is_file()
        })
    })
}
#[cfg(test)]
pub(crate) fn cached_label(key: &str) -> Option<String> {
    let (file, _) = library()?.entries.get(key)?;
    Some(format!("studio-local-{file}"))
}
pub(crate) fn persona(ctx: &egui::Context, model: &str, head: u32) -> Option<TextureHandle> {
    exact(ctx, &format!("{model}-{head:08x}")).or_else(|| character(ctx, model))
}

pub(crate) fn character(ctx: &egui::Context, model: &str) -> Option<TextureHandle> {
    exact(ctx, model).or_else(|| exact(ctx, &format!("{model}-01")))
}
pub(crate) fn piece(ui: &mut egui::Ui, id: u32, model: Option<&str>, size: f32) {
    let Some(lib) = library() else { return };
    let Some((tex, shape)) = lib
        .load(ui.ctx(), &format!("{id:08x}"), true)
        .or_else(|| lib.load(ui.ctx(), &format!("model-{}", model?), true))
    else {
        return;
    };
    let response = ui.image((tex.id(), egui::Vec2::splat(size)));
    if shape {
        ui.weak("Model only");
    }
    response.on_hover_ui(|ui| {
        ui.image((tex.id(), egui::Vec2::splat(230.)));
        if shape {
            ui.label("Shared model. Colors and details can vary.");
        } else {
            ui.label("Item preview. Fit depends on the outfit.");
        }
    });
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn local_stills_reject_unsafe_names() {
        for key in ["../private", "a/b", "a.b", "c:", "", r"a\b"] {
            assert!(!safe_name(key))
        }
        assert!(safe_name("exact-46c9719a0b930d84ff1a"));
    }
    #[test]
    fn local_stills_check_pack() {
        if std::env::var_os("VICE_PREVIEWS").is_none() {
            return;
        }
        let ctx = egui::Context::default();
        for id in [
            "c3eec7e4", "958612ae", "4928ba55", "fb742b85", "fe65abc4", "6d82a4a8",
        ] {
            assert!(available(id));
            let tex = exact(&ctx, id).unwrap();
            assert_eq!(tex.size(), if compact_pack() { [256,256] } else { [448,448] });
            assert_eq!(tex.id(), exact(&ctx, id).unwrap().id());
        }
        assert!(character(&ctx, "cs_dook").is_some());
        assert!(character(&ctx, "cs_boobie_ike").is_some());
        assert!(exact(&ctx, "ffffffff").is_none());
    }
}

#[cfg(test)]
#[test]
fn local_pack_262_keeps_faces_and_hair_separate() {
    if std::env::var_os("VICE_TEST_LIVE_262").is_none() { return; }
    let ctx = egui::Context::default();
    let first = persona(&ctx, "npc_072c8248", 0xa6fd0f16).unwrap();
    let second = persona(&ctx, "npc_072c8248", 0x902295de).unwrap();
    assert_ne!(first.id(), second.id());
    assert!(persona(&ctx, "npc_072c8248", 0).is_none());
    assert_eq!(exact(&ctx, "hair-jason-6324c736").unwrap().size(), if compact_pack() { [256,256] } else { [512,512] });
    assert!(exact(&ctx, "hair-lucia-6324c736").is_none());
    for key in ["17a43eea", "20f4d4a8", "06b222e8"] {
        assert_eq!(exact(&ctx, key).unwrap().size(), if compact_pack() { [256,256] } else { [448,448] });
    }
}

#[cfg(test)]
fn compact_pack() -> bool {
    library().is_some_and(|l| l.root.join("player-1fbc98dd.webp").is_file())
}
