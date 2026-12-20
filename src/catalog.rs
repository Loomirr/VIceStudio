use eframe::egui::{self, ColorImage, Sense, TextureHandle, TextureOptions, Vec2};
use serde::Deserialize;
#[path = "local_stills.rs"]
pub(crate) mod stills;
use std::sync::OnceLock;

#[derive(Deserialize)]
pub struct Item {
    pub id: String,
    pub group: String,
    pub title: String,
    pub category: String,
    pub owners: Vec<String>,
    #[serde(default)]
    pub parts: Vec<String>,
    #[serde(default)]
    pub credit: String,
    #[serde(default)]
    pub source: String,
}

pub fn items() -> &'static [Item] {
    static ITEMS: OnceLock<Vec<Item>> = OnceLock::new();
    ITEMS.get_or_init(|| {
        let mut items: Vec<Item> = serde_json::from_str(include_str!("../assets/catalog.json"))
            .expect("packaged item catalogue");
        // Photo captions are keyed by character and inventory ID. A drawable
        // description may differ even when the image and style match exactly.
        let captions: std::collections::BTreeMap<_, _> = include_str!("../assets/salon-photos.tsv")
            .lines()
            .filter_map(|line| {
                let mut fields = line.split('\t');
                Some(((fields.next()?, fields.next()?), fields.next()?))
            })
            .collect();
        for line in include_str!("../assets/scalp-salon.tsv").lines() {
            let fields = line.split('\t').collect::<Vec<_>>();
            let [who, "style", id, title, _] = fields.as_slice() else {
                continue;
            };
            let owner = if *who == "J" { "jason" } else { "lucia" };
            items.push(Item {
                id: id.to_string(),
                title: captions.get(&(*id, owner)).copied().unwrap_or(*title).to_owned(),
                group: "Hair".into(),
                owners: vec![owner.into()],
                category: "Salon hairstyle".into(),
                parts: vec![],
                credit: String::new(),
                source: String::new(),
            });
        }
        items
    })
}

fn lookup(group: &str, ident: &str, owner: &str) -> Option<&'static Item> {
    items().iter().find(|r| {
        r.group == group
            && r.id.eq_ignore_ascii_case(ident)
            && (r.owners.is_empty() || r.owners.iter().any(|o| o.eq_ignore_ascii_case(owner)))
    })
}

pub fn item_name(group: &str, ident: &str, owner: &str) -> Option<String> {
    lookup(group, ident, owner).map(|r| r.title.clone())
}

pub fn item_art(ui: &mut egui::Ui, group: &str, ident: &str, owner: &str, size: Vec2) -> bool {
    if group == "Clothing" && let Some(tex) = stills::exact(ui.ctx(), &ident.to_ascii_lowercase()) {
        ui.image((tex.id(), Vec2::splat(size.min_elem())));
        return true;
    }
    if lookup(group, ident, owner).is_some_and(|item| paint_item(ui, item, size)) { return true }
    if group=="Clothing" && let Some((tex,true))=stills::preview(ui.ctx(),&ident.to_ascii_lowercase()) {
        ui.image((tex.id(), Vec2::splat(size.min_elem()))).on_hover_text("Shared model. Colors and details can vary.");
        return true;
    }
    false
}

pub fn texture(ctx: &egui::Context, label: &str, bytes: &[u8]) -> Option<TextureHandle> {
    let filter = TextureOptions {
        mipmap_mode: Some(egui::TextureFilter::Linear),
        ..TextureOptions::LINEAR
    };
    cached_texture(ctx, label, bytes, filter)
}

fn cached_texture(
    ctx: &egui::Context,
    label: &str,
    bytes: &[u8],
    filter: TextureOptions,
) -> Option<TextureHandle> {
    let key = egui::Id::new(("vice-art", label));
    if let Some(texture) = ctx.data_mut(|d| d.get_temp::<TextureHandle>(key)) {
        return Some(texture);
    }
    let (texture, size) = decode_texture(ctx, label, bytes, filter)?;
    remember_texture(ctx, key, size, &texture);
    Some(texture)
}

// Local artwork can change under the same file name between previews.
pub(crate) fn local_art(ctx: &egui::Context, name: &str, bytes: &[u8]) -> Option<TextureHandle> {
    let filter = TextureOptions { mipmap_mode: Some(egui::TextureFilter::Linear), ..TextureOptions::LINEAR };
    decode_texture(ctx, name, bytes, filter).map(|(tex,_)| tex)
}

fn decode_texture(ctx:&egui::Context, label:&str, bytes:&[u8], filter:TextureOptions) -> Option<(TextureHandle,usize)> {
    let decoded = image::load_from_memory(bytes).ok()?;
    let cap = if label == "intro-cortez" { 2560 } else { 2048 };
    let limit = ctx.input(|i| i.max_texture_side).min(cap) as u32;
    let decoded = if decoded.width().max(decoded.height()) > limit {
        decoded.thumbnail(limit, limit).into_rgba8()
    } else {
        decoded.into_rgba8()
    };
    let image = ColorImage::from_rgba_unmultiplied(
        [decoded.width() as usize, decoded.height() as usize],
        &decoded,
    );
    let texture = ctx.load_texture(label, image, filter);
    Some((texture, decoded.as_raw().len()))
}
fn remember_texture(ctx:&egui::Context,key:egui::Id,size:usize,texture:&TextureHandle) {
    ctx.data_mut(|d| {
        let cache_id = egui::Id::new("vice-image-cache");
        let queue =
            d.get_temp_mut_or_default::<std::collections::VecDeque<(egui::Id, usize)>>(cache_id);
        queue.push_back((key, size));
        let mut bytes = queue.iter().map(|(_, n)| n).sum::<usize>();
        let mut old = Vec::new();
        while bytes > 96 << 20 || queue.len() > 160 {
            let (id, n) = queue.pop_front().unwrap();
            old.push(id);
            bytes -= n;
        }
        for id in old {
            d.remove::<TextureHandle>(id);
        }
        d.insert_temp(key, texture.clone());
    });
}

pub fn preview_icon(group: &str) -> crate::studio_ui::Icon {
    use crate::studio_ui::Icon;
    match group {
        "Vehicles" | "Special builds" => Icon::Car,
        "Clothing" | "Outfits" => Icon::Shirt,
        "Weapons" => Icon::Target,
        "Hair" => Icon::Sparkle,
        _ => Icon::Library,
    }
}

pub fn glyph_preview(ui: &mut egui::Ui, group: &str, size: Vec2) {
    let rect = ui.allocate_exact_size(size, Sense::hover()).0;
    let chip = egui::Rect::from_center_size(rect.center(), Vec2::splat(30.));
    ui.painter().rect_filled(rect, 6, crate::studio_ui::BG);
    ui.painter().rect_filled(chip, 6, crate::studio_ui::PANEL);
    crate::studio_ui::icon(
        ui.painter(),
        chip.center(),
        preview_icon(group),
        crate::studio_ui::MUTED,
    );
}

pub(crate) fn model_texture(ctx: &egui::Context, id: &str) -> Option<TextureHandle> {
    texture(ctx, id, model_photo(id)?.bytes)
}
pub fn vehicle_texture(ctx: &egui::Context, id: &str) -> Option<egui::TextureHandle> {
    texture(ctx, id, vehicle_screenshot(id)?.bytes)
}

struct Screenshot {
    bytes: &'static [u8],
    bounds: [f32; 4],
    credit: &'static str,
    source: &'static str,
}

const MODELS: &[(&str, &str, &[u8])] = include!(concat!(env!("OUT_DIR"), "/models.rs"));
fn model_photo(id: &str) -> Option<Screenshot> {
    let i = MODELS.binary_search_by_key(&id, |m| m.0).ok()?;
    let (_, source, bytes) = MODELS[i];
    Some(Screenshot {
        bytes,
        source,
        credit: "GTA Wiki · game model reference · © Rockstar Games",
        bounds: [0., 0., 1., 1.],
    })
}
fn vehicle_screenshot(id: &str) -> Option<Screenshot> {
    let (bytes, credit, source): (&[u8], _, _) = match id {
        "462fe277" => (
            include_bytes!("../assets/art/dubsta.jpg"),
            "PC Gamer · © Rockstar Games",
            "https://www.pcgamer.com/games/grand-theft-auto/gta-6-benefactor-dubsta-location/",
        ),
        "bb78956a" => (
            include_bytes!("../assets/art/itali-rsx.jpg"),
            "Heist Notes · © Rockstar Games",
            "https://heistnotes.net/cars/grotti-itali-rsx/",
        ),
        "4dc079d7" => (
            include_bytes!("../assets/art/growler.jpg"),
            "GamesRadar+ · © Rockstar Games",
            "https://www.gamesradar.com/games/grand-theft-auto/gta-6-growler-pink-porsche/",
        ),
        "4ee74355" => (
            include_bytes!("../assets/art/emerus.jpg"),
            "PC Gamer · © Rockstar Games",
            "https://www.pcgamer.com/games/grand-theft-auto/gta-6-cars-list/",
        ),
        "3e3d1f59" => (
            include_bytes!("../assets/art/thrax.jpg"),
            "PC Gamer · © Rockstar Games",
            "https://www.pcgamer.com/games/grand-theft-auto/gta-6-truffade-thrax-andrew-node-no-flusher/",
        ),
        _ => return model_photo(id),
    };
    Some(Screenshot {
        bytes,
        bounds: [0., 0., 1., 1.],
        credit,
        source,
    })
}

type GarmentPhoto = (&'static str, &'static str, &'static str, &'static [u8]);
const GARMENTS: &[GarmentPhoto] = include!(concat!(env!("OUT_DIR"), "/garments.rs"));
fn garment(id: &str, owner: &str) -> Option<Screenshot> {
    let idx = GARMENTS.binary_search_by_key(&id, |row| row.0).ok()?;
    let (_, who, source, bytes) = GARMENTS[idx];
    who.eq_ignore_ascii_case(owner).then_some(Screenshot {
        bytes,
        bounds: [0., 0., 1., 1.],
        credit: "GTAFits.com via GTA6 Fits · item render · © Rockstar Games",
        source,
    })
}
pub(crate) fn has_render(id: u32, owner: &str) -> bool {
    let key = format!("{id:08x}");
    stills::available(&key) || garment(&key, owner).is_some()
}
pub(crate) fn garment_row(ctx: &egui::Context,id:u32,owner:&str)->(Option<TextureHandle>,bool){
    if let Some(tex)=garment_texture(ctx,id,owner){return (Some(tex),false)}
    match stills::preview(ctx,&format!("{id:08x}")){
        Some((tex,shape))=>(Some(tex),shape),
        None=>(None,false),
    }
}

pub(crate) fn garment_texture(ctx: &egui::Context, id: u32, owner: &str) -> Option<TextureHandle> {
    let key = format!("{id:08x}");
    stills::exact(ctx,&key).or_else(|| texture(ctx, &key, garment(&key, owner)?.bytes))
}
fn screenshot(item: &Item) -> Option<Screenshot> {
    const FULL: [f32; 4] = [0., 0., 1., 1.];
    if item.group == "Hair" {
        let id = item.id.as_str();
        let owner = item.owners.first()?.as_str();
        let bytes = include!(concat!(env!("OUT_DIR"), "/salon.rs"))?;
        return Some(Screenshot {
            bytes,
            bounds: FULL,
            credit: "NiaMeowDB via GameMapa · © Rockstar Games",
            source: "https://gamemapa.com/en/gta-6/tools/style/",
        });
    }
    if item.group == "Vehicles" {
        return vehicle_screenshot(&item.id);
    }
    if item.group == "Weapons" {
        let (bytes, bounds): (&[u8], _) = match item.id.as_str() {
            "weaponspec_pistol_service_default" => (
                include_bytes!("../assets/art/duke-1922.jpg"),
                [0.34, 0.22, 0.67, 0.62],
            ),
            "weaponspec_pistol_military_default" => {
                (include_bytes!("../assets/art/girardi-es9.jpg"), FULL)
            }
            "weaponspec_pistol_polymer_default" => {
                (include_bytes!("../assets/art/klose-k17.jpg"), FULL)
            }
            "weaponspec_tacrifle_carbine_default" => {
                (include_bytes!("../assets/art/mediator.png"), FULL)
            }
            "weaponspec_revolver_civilian_default" => {
                (include_bytes!("../assets/art/hawk-little-38.jpg"), FULL)
            }
            "weaponspec_revolver_compact_default" => (
                include_bytes!("../assets/art/wortham-wcr1.jpg"),
                [0.11, 0.03, 0.7, 0.72],
            ),
            "weaponspec_revolver_magnum_default" => {
                (include_bytes!("../assets/art/duke-mustang.jpg"), FULL)
            }
            "weaponspec_shotgun_pumpaction_short" => (
                include_bytes!("../assets/art/gorse-425.jpg"),
                [0.23, 0.29, 0.78, 0.62],
            ),
            "weaponspec_shotgun_pumpaction_default" => (
                include_bytes!("../assets/art/moreland-850.jpg"),
                [0.055, 0.275, 0.85, 0.635],
            ),
            "weaponspec_autorifle_carbine_default" => {
                (include_bytes!("../assets/art/duke-556.jpg"), FULL)
            }
            "weaponspec_pistol_civilian_default" => {
                (include_bytes!("../assets/art/scorpio-nipper.jpg"), FULL)
            }
            "weaponspec_shotgun_sbs_short" => {
                (include_bytes!("../assets/art/shrewsbury-hobo.jpg"), FULL)
            }
            "weaponspec_shotgun_sbs_default" => {
                (include_bytes!("../assets/art/shrewsbury-drifter.jpg"), FULL)
            }
            _ => return model_photo(&item.id),
        };
        return Some(Screenshot {
            bytes,
            bounds,
            credit: "GTA6DATA · © Rockstar Games",
            source: "https://gta6data.com/gta-6-weapon-names-and-evidence/",
        });
    }
    if item.group == "Clothing"
        && let [who] = item.owners.as_slice()
        && let Some(photo) = garment(&item.id, who)
    {
        return Some(photo);
    }
    if item.group != "Clothing" || item.owners.as_slice() != ["lucia"] {
        return None;
    }
    let (bytes, bounds, credit, source): (&[u8], _, _, _) = match item.id.as_str() {
        "54db90a5" => (
            include_bytes!("../assets/art/trickster-sun-bleached-yellow.webp"),
            [0.455, 0.26, 0.74, 0.8],
            "GTA Vice Guides · © Rockstar Games",
            "https://www.gtaviceguides.com/missions/how-do-i-look/",
        ),
        "3e552e34" => (
            include_bytes!("../assets/art/leopard-halter.webp"),
            [0.37, 0.20, 1., 0.89],
            "r0gues_fr0ntier via GTA Town · © Rockstar Games",
            "https://gtatown.com/style/outfits/leopard-print-halter-mini-dress-bd2e5",
        ),
        "916e7de6" => (
            include_bytes!("../assets/art/green-plaid-slip.webp"),
            [0.24, 0.21, 0.81, 0.75],
            "SixStash via GTA Town · © Rockstar Games",
            "https://gtatown.com/style/outfits/green-plaid-slip-dress-80fac",
        ),
        "b3d031df" => (
            include_bytes!("../assets/art/black-biker-jacket.webp"),
            [0.24, 0.15, 0.79, 0.55],
            "Venim via GTA Town · © Rockstar Games",
            "https://gtatown.com/style/outfits/black-biker-jacket-pink-crop-top-4107d",
        ),
        "080c7449" => (
            include_bytes!("../assets/art/menslaughter-tee.webp"),
            [0.25, 0.15, 0.72, 0.45],
            "creepybro via GTA Town · © Rockstar Games",
            "https://gtatown.com/style/outfits/menslaughter-tee-and-cuffed-denim-shorts-f1ba1",
        ),
        "5eb877b8" => (
            include_bytes!("../assets/art/red-coveralls.webp"),
            [0.22, 0.11, 0.79, 0.98],
            "Stahtistics_ via GTA Town · © Rockstar Games",
            "https://gtatown.com/style/outfits/red-coveralls-and-black-boots-ba892",
        ),
        _ => return None,
    };
    Some(Screenshot {
        bytes,
        bounds,
        credit,
        source,
    })
}

pub fn image_reference(item: &Item) -> (&str, &str) {
    screenshot(item).map_or((&item.credit, &item.source), |image| {
        (image.credit, image.source)
    })
}

pub fn has_photo(item: &Item) -> bool {
    screenshot(item).is_some()
}

pub fn paint_item(ui: &mut egui::Ui, item: &Item, size: Vec2) -> bool {
    if item.group == "Clothing" && let Some(tex)=stills::exact(ui.ctx(),&item.id.to_ascii_lowercase()){
        ui.image((tex.id(),Vec2::splat(size.min_elem())));
        return true;
    }
    if item.group == "Vehicles"
        && let Some(texture) = vehicle_texture(ui.ctx(), &item.id)
    {
        let rect = ui.allocate_exact_size(size, Sense::hover()).0;
        crate::studio_ui::cover(ui, &texture, rect, 0.63, egui::Color32::WHITE);
        return true;
    }
    let Some(image) = screenshot(item) else {
        return false;
    };
    let Some(texture) = texture(ui.ctx(), &item.id, image.bytes) else {
        return false;
    };
    let rect = ui.allocate_exact_size(size, Sense::hover()).0;
    let [left, top, right, bottom] = image.bounds;
    let uv = egui::Rect::from_min_max(egui::pos2(left, top), egui::pos2(right, bottom));
    let pixels = texture.size_vec2() * uv.size();
    let scale = (rect.width() / pixels.x).min(rect.height() / pixels.y);
    ui.painter().rect_filled(rect, 4, crate::studio_ui::BG);
    ui.painter().image(
        texture.id(),
        egui::Rect::from_center_size(rect.center(), pixels * scale),
        uv,
        egui::Color32::WHITE,
    );
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn salon_photos_match_the_character_and_shop_name() {
        let mut seen = std::collections::BTreeSet::new();
        for line in include_str!("../assets/salon-photos.tsv").lines() {
            let fields: Vec<_> = line.split('\t').collect();
            let [id, who, title, file] = fields.as_slice() else {
                panic!("photo credit")
            };
            assert!(file.ends_with(".webp") && seen.insert(*id));
            let item = lookup("Hair", id, who).unwrap();
            assert_eq!(item.title, *title);
            let photo = screenshot(item).unwrap();
            let image = image::load_from_memory(photo.bytes).unwrap();
            assert!(image.height() >= 120 && image.width() >= 90);
            assert!(lookup("Hair", id, if *who == "jason" { "lucia" } else { "jason" }).is_none());
        }
        assert_eq!(seen.len(), 169);
    }

    #[test]
    fn item_catalogue_still_has_editable_identifiers_after_art_swap() {
        assert!(items().len() > 5000);
        let mascot = crate::wardrobe::mascot::gallery_id().expect("wearable Mascot");
        assert!(lookup("Outfits", mascot, "Jason").is_some());
        assert!(lookup("Vehicles", "462fe277", "").is_some());
    }

    #[test]
    fn bundled_previews_decode_and_identify_their_source() {
        let weapons = MODELS
            .iter()
            .filter(|row| row.0.starts_with("weapon"))
            .count();
        for (group, expected) in [
            ("Weapons", 13 + weapons),
            ("Clothing", 6 + GARMENTS.len()),
            ("Vehicles", 5 + MODELS.len() - weapons),
        ] {
            let mut count = 0;
            for item in items().iter().filter(|entry| entry.group == group) {
                let Some(preview) = screenshot(item) else {
                    continue;
                };
                count += 1;
                let decoded = image::load_from_memory(preview.bytes).unwrap();
                assert!((96..=4096).contains(&decoded.width()), "{}", item.id);
                assert!((32..=4096).contains(&decoded.height()), "{}", item.id);
                let [left, top, right, bottom] = preview.bounds;
                assert!(0. <= left && left < right && right <= 1.);
                assert!(0. <= top && top < bottom && bottom <= 1.);
                let (credit, source) = image_reference(item);
                assert!(credit.contains("Rockstar Games"));
                assert!(source.starts_with("https://"));
                let owner = item.owners.first().map(String::as_str).unwrap_or_default();
                assert!(std::ptr::eq(lookup(group, &item.id, owner).unwrap(), item));
            }
            assert_eq!(count, expected);
        }
        assert!(lookup("Clothing", "54db90a5", "Jason").is_none());
        assert!(garment("7dfeecf4", "Lucia").is_none());
        assert!(garment("7dfeecf4", "Jason").is_some());
        assert!(garment("86881a9b", "Lucia").is_some());
        let rsx = lookup("Vehicles", "bb78956a", "").unwrap();
        assert!(
            image_reference(rsx)
                .1
                .starts_with("https://heistnotes.net/")
        );
    }
}
