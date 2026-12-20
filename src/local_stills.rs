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
        let path = self.root.join(format!("{file}.png"));
        let meta = path.symlink_metadata().ok()?;
        if !meta.is_file() || meta.len() > 4 << 20 {
            return None;
        }
        let bytes = std::fs::read(path).ok()?;
        if bytes.get(..8)? != b"\x89PNG\r\n\x1a\n" {
            return None;
        }
        for size in bytes.get(16..24)?.chunks_exact(4) {
            if !(1..=1024).contains(&u32::from_be_bytes(size.try_into().ok()?)) {
                return None;
            }
        }
        let (tex, size) = super::decode_texture(ctx, &label, &bytes, egui::TextureOptions::LINEAR)?;
        remember_texture(ctx, id, size, &tex);
        Some((tex, approximate))
    }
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
            kind == "item" && lib.root.join(format!("{file}.png")).is_file()
        })
    })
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
            assert_eq!(tex.size(), [448, 448]);
            assert_eq!(tex.id(), exact(&ctx, id).unwrap().id());
        }
        assert!(character(&ctx, "cs_dook").is_some());
        assert!(character(&ctx, "cs_boobie_ike").is_some());
        assert!(exact(&ctx, "ffffffff").is_none());
    }
}
