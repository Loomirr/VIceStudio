//! Metal finishes and camos are quantity-one main-list rows below the particular
//! weapon's base kit, in distinct slots. Selection follows the active flags
//! observed in story saves.
//! Construction choices join fitted metadata to native model and kit membership. Native groups define finish and color eligibility.
//! Coating and color channel numbers are local display labels. Construction
//! names come from matching the game's weaponmod part names on that model and
//! slot. Both the stock kit and any changed rows are rechecked on apply.
//! Palette choices follow native profile groups, observed save channels and
//! localized game labels. RGB samples are unlit values, not rendered previews.
use super::*;
use std::collections::HashMap;

const METAL: u32 = 0x8cf182e6;
const CAMO: u32 = 0x06ff21b4;
pub(super) fn is_surface_slot(slot: u32) -> bool {
    matches!(slot, METAL | CAMO)
        || surfaces()
            .slots
            .get(&slot)
            .is_some_and(|s| s.kind != SurfaceKind::Construction)
}

#[derive(Deserialize)]
struct Preset {
    model: u32,
    kit: u32,
    slot: u32,
    id: u32,
    label: String,
}
#[derive(Clone, Copy, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
enum SurfaceKind {
    Coating,
    Pigment,
    Construction,
}
#[derive(Deserialize)]
struct SurfaceSlot {
    kind: SurfaceKind,
    label: String,
}
struct Surfaces {
    slots: HashMap<u32, SurfaceSlot>,
    presets: Vec<Preset>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct MaterialLibrary {
    captions: BTreeMap<u32, String>,
    presets: Vec<Preset>,
}

impl MaterialLibrary {
    fn validated(self) -> Result<Surfaces, &'static str> {
        let mut keys = BTreeSet::new();
        let mut slots = HashMap::new();
        for p in &self.presets {
            let label = self.captions.get(&p.slot).ok_or("Missing material slot")?;
            if [p.model,p.kit,p.slot,p.id].contains(&0) || matches!(p.slot,METAL|CAMO)
                || label.trim().is_empty() || p.label.trim().is_empty()
                || !keys.insert((p.model,p.kit,p.slot,p.id))
            {
                return Err("Invalid or duplicate material");
            }
            slots.entry(p.slot).or_insert_with(|| SurfaceSlot {
                kind: SurfaceKind::Construction, label: label.clone(),
            });
        }
        if slots.is_empty() || slots.len()!=self.captions.len() {
            return Err("Incomplete material roster");
        }
        Ok(Surfaces {slots, presets:self.presets})
    }
}

fn surfaces() -> &'static Surfaces {
    static DATA: OnceLock<Surfaces> = OnceLock::new();
    DATA.get_or_init(|| {
        let mut surfaces = serde_json::from_str::<MaterialLibrary>(
            include_str!("../assets/native-materials.json")
        ).expect("material library").validated().expect("valid fitted materials");
        let mut channels = BTreeSet::new();
        for group in channel_groups() {
            let (caption, control_order) = match group.kind {
                SurfaceKind::Coating => ("Coating", [4, 2, 3, 1, 6, 5]),
                SurfaceKind::Pigment => ("Color", [2, 1, 3, 4, 5, 6]),
                SurfaceKind::Construction => panic!("construction in game palette channels"),
            };
            // The old public UI numbered its controls differently from the
            // native channels. Preserve that presentation, not an alternative
            // slot ID or a claim about where the appearance is rendered.
            let number = control_order[usize::from(group.channel)];
            assert!(channels.insert((caption, number)));
            let label = format!("{caption} channel {number}");
            assert!(surfaces.slots.insert(group.slot, SurfaceSlot {
                kind: group.kind, label,
            }).is_none());
        }
        assert_eq!(channels.len(), 12);
        surfaces
    })
}
type Profiles = BTreeMap<(u32, u32, u32), Vec<Preset>>;
fn catalog() -> &'static Profiles {
    #[derive(Deserialize)]
    struct Group {
        slot: u32,
        profiles: Vec<[u32; 2]>,
        items: Vec<u32>,
    }
    static DATA: OnceLock<Profiles> = OnceLock::new();
    DATA.get_or_init(|| {
        let names: HashMap<u32, String> =
            serde_json::from_str(include_str!("../assets/palette-titles.json"))
                .expect("packaged palette titles");
        let groups: Vec<Group> =
            serde_json::from_str(include_str!("../assets/palette-groups.json"))
                .expect("native palette groups");
        let mut result = Profiles::new();
        for Group { slot, profiles, items } in groups {
            for [model, kit] in profiles {
                let entries = items.iter().map(|&id| Preset {
                    model, kit, slot, id,
                    label: names[&id].clone(),
                }).collect();
                assert!(result.insert((model, kit, slot), entries).is_none());
            }
        }
        result
    })
}

fn colors(id: u32) -> Option<[u32; 2]> {
    static VALUES: OnceLock<HashMap<u32, [u32; 2]>> = OnceLock::new();
    VALUES.get_or_init(|| {
        serde_json::from_str(include_str!("../assets/palette-rgb.json"))
            .expect("packaged palette colors")
    }).get(&id).copied()
}

#[derive(Deserialize)]
struct ChannelGroup {
    slot: u32,
    kind: SurfaceKind,
    channel: u8,
    profiles: Vec<[u32; 2]>,
    items: Vec<(u32, String, String)>,
}

fn channel_groups() -> &'static [ChannelGroup] {
    static DATA: OnceLock<Vec<ChannelGroup>> = OnceLock::new();
    DATA.get_or_init(|| {
        serde_json::from_str(include_str!("../assets/palette-channels.json"))
            .expect("game palette channels")
    })
}

#[test]
fn material_library_requires_unique_scoped_choices_and_captions() {
    let load = || serde_json::from_str::<MaterialLibrary>(include_str!("../assets/native-materials.json")).unwrap();
    let mut bad = load();
    bad.captions.clear();
    assert!(bad.validated().is_err());
    let mut duplicate = load();
    duplicate.presets.push(load().presets.pop().unwrap());
    assert!(duplicate.validated().is_err());
    assert_eq!(surfaces().presets.len(), 96);
    let unmatched = surfaces().presets.iter().find(|p| {
        (p.model, p.kit, p.slot, p.id) == (0xF6A49C8C, 0xD9140C1B, 0x4149810C, 0xFD7F40E7)
    }).unwrap();
    assert_eq!(unmatched.label, "Wood");

}

#[test]
fn native_palette_channels_keep_existing_ui_captions_and_classification() {
    let expected = [
        (2046268190, "Coating channel 1", SurfaceKind::Coating),
        (3407589279, "Coating channel 2", SurfaceKind::Coating),
        (1034753657, "Coating channel 3", SurfaceKind::Coating),
        (1822073270, "Coating channel 4", SurfaceKind::Coating),
        (3272779146, "Coating channel 5", SurfaceKind::Coating),
        (3477507370, "Coating channel 6", SurfaceKind::Coating),
        (1160785388, "Color channel 1", SurfaceKind::Pigment),
        (38227154, "Color channel 2", SurfaceKind::Pigment),
        (2858386131, "Color channel 3", SurfaceKind::Pigment),
        (427630256, "Color channel 4", SurfaceKind::Pigment),
        (2374621522, "Color channel 5", SurfaceKind::Pigment),
        (2641419243, "Color channel 6", SurfaceKind::Pigment),
    ];
    for (slot, caption, kind) in expected {
        let native = channel_groups().iter().find(|g| g.slot == slot).unwrap();
        assert!(native.kind == kind);
        assert_eq!(channel(slot), caption);
        assert!(is_surface_slot(slot));
    }
    assert_eq!(surfaces().slots.values().filter(|s| s.kind == SurfaceKind::Construction).count(), 34);
    assert_eq!(surfaces().slots.len(), 34 + expected.len());
    assert_eq!(surfaces().presets.len(), 96);
}

// Reuse the same labels across all eligible profiles.
struct ChannelMenu {
    profiles: BTreeSet<[u32; 2]>,
    labels: BTreeMap<u32, String>,
}
fn channel_menus() -> &'static BTreeMap<u32, ChannelMenu> {
    static DATA: OnceLock<BTreeMap<u32, ChannelMenu>> = OnceLock::new();
    DATA.get_or_init(|| {
        let mut out = BTreeMap::new();
        for group in channel_groups() {
            assert!(group.channel < 6 && surfaces().slots[&group.slot].kind == group.kind);
            let mut labels = BTreeMap::new();
            for (id, name, note) in &group.items {
                let mut title = if !name.is_empty() {
                    name.clone()
                } else {
                    let [a, _] = colors(*id).expect("missing native shade");
                    format!("{} #{a:06X}", color_family(a))
                };
                if !note.is_empty() {
                    title.push_str(" \u{b7} ");
                    title.push_str(note);
                }
                assert!(labels.insert(*id, title).is_none());
            }
            let profiles = group.profiles.iter().copied().collect();
            assert!(out.insert(group.slot, ChannelMenu { profiles, labels }).is_none());
        }
        out
    })
}

// Simple navigation aid for unlabeled colors. The actual hex value stays visible.
fn color_family(rgb: u32) -> &'static str {
    let [_, r, g, b] = rgb.to_be_bytes();
    let (r,g,b) = (f32::from(r),f32::from(g),f32::from(b));
    let peak = r.max(g).max(b);
    let span = peak - r.min(g).min(b);
    if peak < 32. { return "Black"; }
    if span < peak * 0.10 {
        return if peak > 224. { "White" } else { "Gray" };
    }
    let hue = if r == peak { (g-b)/span }
        else if g == peak { 2. + (b-r)/span } else { 4. + (r-g)/span };
    match (hue.rem_euclid(6.) * 60.) as u16 {
        0..=16 | 345.. => "Red",
        17..=45 if peak < 165. => "Brown",
        17..=45 => "Orange",
        46..=69 => "Yellow",
        70..=159 => "Green",
        160..=194 => "Teal",
        195..=256 => "Blue",
        257..=304 => "Purple",
        _ => "Pink",
    }
}

/// A round sample: the game's own two colors when it has them, otherwise a drawing of the material.
pub(in crate::armory) fn swatch(p: &egui::Painter, r: egui::Rect, id: Option<u32>, label: &str) {
    use egui::{Color32 as C, Stroke, vec2};
    let (at, radius) = (r.center(), r.width().min(r.height()) * 0.5);
    let ink = |rgb: u32| C::from_rgb((rgb >> 16) as u8, (rgb >> 8) as u8, rgb as u8);
    // A line across the circle at height `y`, bowed a little in the middle.
    let grain = |y: f32, bow: f32, color: C| {
        let half = (radius * radius - y * y).max(0.).sqrt() - 1.5;
        let line: Vec<_> = (0..=8).map(|n| {
            let t = n as f32 / 4. - 1.;
            at + vec2(half * t, y + bow * (1. - t * t))
        }).collect();
        p.add(egui::Shape::line(line, Stroke::new(1.3, color)));
    };
    if let Some([a, b]) = id.and_then(colors) {
        p.circle_filled(at, radius, ink(a));
        if a != b {
            let half = (0..=20).map(|n| at + egui::Vec2::angled((n as f32 / 20. * 180. - 45.).to_radians()) * radius).collect();
            p.add(egui::Shape::convex_polygon(half, ink(b), Stroke::NONE));
        }
    } else if id.is_none() {
        p.circle_filled(at, radius, C::from_rgb(30, 38, 56));
        p.line_segment([at + vec2(-0.55, 0.55) * radius, at + vec2(0.55, -0.55) * radius], Stroke::new(1.5, crate::studio_ui::MUTED));
    } else if label.contains("Wood") {
        p.circle_filled(at, radius, C::from_rgb(134, 84, 48));
        for (y, bow) in [(-0.62, 2.), (-0.3, 3.), (0.02, 3.5), (0.34, 3.), (0.64, 1.5)] {
            grain(y * radius, bow, C::from_rgb(88, 50, 27));
        }
    } else if label.contains("Rubber") {
        p.circle_filled(at, radius, C::from_rgb(31, 32, 37));
        for y in [-0.6, -0.2, 0.2, 0.6] {
            grain(y * radius, 0., C::from_rgb(66, 68, 76));
        }
    } else if label.contains("Polymer") {
        p.circle_filled(at, radius, C::from_rgb(58, 63, 73));
        for y in -2..=2 {
            for x in -2..=2 {
                let dot = vec2(x as f32 + if y % 2 == 0 { 0. } else { 0.5 }, y as f32) * radius * 0.36;
                if dot.length() < radius * 0.82 {
                    p.circle_filled(at + dot, radius * 0.07, C::from_rgb(103, 111, 126));
                }
            }
        }
    } else {
        p.circle_filled(at, radius, C::from_rgb(35, 50, 72));
        let first: String = label.chars().next().into_iter().collect();
        p.text(at, egui::Align2::CENTER_CENTER, first, crate::studio_ui::display(radius), crate::studio_ui::ICE);
    }
    p.circle_stroke(at, radius - 0.5, Stroke::new(1., C::from_white_alpha(56)));
}

fn part_title(ui: &mut egui::Ui, slot: u32, on: bool) {
    use crate::studio_ui::{MUTED, WHITE, display};
    ui.label(egui::RichText::new(format!("{} material", channel(slot))).font(display(16.5)).color(if on { WHITE } else { MUTED }));
}

/// One choice: its sample and name, lit when it's the one on the gun.
fn choice_tile(ui: &mut egui::Ui, width: f32, id: Option<u32>, label: &str, fitted: bool, enabled: bool) -> egui::Response {
    use crate::studio_ui::{self as skin, ICE, MUTED, SKY, WHITE, display};
    let (r, response) = ui.allocate_exact_size(egui::vec2(width, 56.), if enabled { egui::Sense::click() } else { egui::Sense::hover() });
    response.widget_info(|| egui::WidgetInfo::selected(egui::WidgetType::Button, enabled, fitted, label));
    if !ui.is_rect_visible(r) {
        return response;
    }
    let lit = skin::glow(ui.ctx(), response.id.with("lit"), enabled && (response.hovered() || response.has_focus()));
    if fitted {
        ui.painter().add(skin::gradient_box(r.expand(1.2), 11.2));
    }
    ui.painter().rect_filled(r, 10, egui::Color32::from_rgb(22, 29, 45).lerp_to_gamma(skin::ACTIVE, if fitted { 0.6 } else { lit }));
    if !fitted {
        ui.painter().rect_stroke(r, 10, egui::Stroke::new(1., skin::EDGE.lerp_to_gamma(ICE, lit)), egui::StrokeKind::Inside);
    }
    swatch(ui.painter(), egui::Rect::from_center_size(r.left_center() + egui::vec2(28., 0.), egui::Vec2::splat(32. + 3. * lit)), id, label);
    // Same-named finishes carry their item ID. Keep it, but quieter than the name.
    let (name, code) = match label.rsplit_once(" \u{b7} ") {
        Some((_, code)) if code.len() == 8 && code.bytes().all(|b| b.is_ascii_hexdigit()) => label.split_at(label.len() - code.len() - 4),
        _ => (label, ""),
    };
    let mut job = egui::text::LayoutJob::simple(name.into(), display(13.), if enabled || fitted { WHITE } else { MUTED }, r.width() - 57.);
    if !code.is_empty() {
        job.append(code, 0., egui::TextFormat { font_id: egui::FontId::proportional(11.5), color: MUTED.gamma_multiply(0.8), ..Default::default() });
    }
    job.wrap.max_rows = if fitted { 1 } else { 2 };
    let name = ui.painter().layout_job(job);
    let y = if fitted { r.top() + 10. } else { r.center().y - name.size().y * 0.5 };
    ui.painter().galley(egui::pos2(r.left() + 53., y), name, WHITE);
    if fitted {
        ui.painter().text(r.min + egui::vec2(53., 30.), egui::Align2::LEFT_TOP, "On this gun", egui::FontId::proportional(12.), SKY);
    }
    let response = match crate::seen_in_game::camo(label) {
        Some(note) => {
            skin::Console::PlayStation.tick(ui.painter(), r.right_top() + egui::vec2(-12., 12.));
            response.on_hover_text(format!("PS5 \u{b7} {note}"))
        }
        None => response,
    };
    if enabled { response.on_hover_cursor(egui::CursorIcon::PointingHand) } else { response }
}

const PAGE_SIZE: usize = 16;
fn page_range(ui: &mut egui::Ui, page: &mut usize, count: usize) -> std::ops::Range<usize> {
    let last = count.saturating_sub(1) / PAGE_SIZE;
    *page = (*page).min(last);
    if last != 0 {
        ui.horizontal_wrapped(|ui| {
            if ui.add_enabled(*page > 0, egui::Button::new("Previous")).clicked() {
                *page -= 1;
            }
            if ui.add_enabled(*page < last, egui::Button::new("Next")).clicked() {
                *page += 1;
            }
            ui.weak(format!("{} of {}  /  {count} choices", *page + 1, last + 1));
        });
    }
    *page * PAGE_SIZE..count.min((*page + 1) * PAGE_SIZE)
}

fn channel(slot: u32) -> &'static str {
    match slot {
        METAL => "Metal finish",
        CAMO => "Camouflage",
        _ => surfaces()
            .slots
            .get(&slot)
            .map_or("Unknown surface", |s| s.label.as_str()),
    }
}
// Derive display text only for parts with one consistent fitted name.
pub(super) fn add_fitted_names(labels: &mut Labels) {
    let mut names = BTreeMap::<u32, BTreeSet<&str>>::new();
    for part in &surfaces().presets {
        names.entry(part.id).or_default().insert(&part.label);
    }
    for (id, captions) in names {
        if captions.len() == 1 {
            let name = captions.first().unwrap();
            labels.items.entry(id).or_insert_with(|| ("attachment".into(), Some((*name).into())));
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct KitChoice {
    guid: u64,
    item: u32,
    slot: u32,
}

impl KitChoice {
    fn of(kit: &Component) -> Self {
        Self { guid: kit.guid, item: kit.id, slot: kit.slot }
    }
}

fn unidentified(w: &WeaponInstance, c: &Component) -> bool {
    static DEFINED: OnceLock<BTreeSet<u32>> = OnceLock::new();
    let defined = DEFINED.get_or_init(|| {
        serde_json::from_str(include_str!("../assets/native-component-ids.json"))
            .expect("native component identifiers")
    });
    c.parent == w.guid && c.depth == 1 && c.quantity == 1 && c.id != 0 && c.slot != 0
        && !defined.contains(&c.id)
        && !labels().items.contains_key(&c.id)
}

fn chosen_kit(w: &WeaponInstance, choice: Option<KitChoice>) -> Option<&Component> {
    let Some(choice) = choice else { return base_kit(w) };
    if w.components.iter().any(|c| c.parent == w.guid
        && labels().items.get(&c.id).is_some_and(|(role, _)| role == "base")) {
        return None;
    }
    let mut matches = w.components.iter()
        .filter(|c| unidentified(w, c) && KitChoice::of(c) == choice);
    let kit = matches.next()?;
    matches.next().is_none().then_some(kit)
}

fn base_kit(w: &WeaponInstance) -> Option<&Component> {
    let mut found = w.components.iter().filter(|c| {
        c.parent == w.guid && labels().items.get(&c.id).is_some_and(|(k, _)| k == "base")
    });
    let kit = found.next()?;
    if found.next().is_some() {
        return None;
    }
    Some(kit)
}
fn rows_for<'a>(
    w: &'a WeaponInstance,
    kit: &Component,
    slot: u32,
) -> Result<Vec<&'a Component>, String> {
    if ![METAL, CAMO].contains(&slot) && !surfaces().slots.contains_key(&slot) {
        return Err("Choose a supported appearance slot.".into());
    }
    let rows: Vec<_> = w
        .components
        .iter()
        .filter(|c| c.parent == kit.guid && c.slot == slot)
        .collect();
    let mut seen = BTreeSet::new();
    for row in &rows {
        if row.quantity != 1
            || !seen.insert(row.id)
            || w.components.iter().any(|c| c.parent == row.guid)
        {
            return Err("The saved material rows are ambiguous.".into());
        }
    }
    if rows.iter().filter(|r| r.equipped).count() > 1 {
        return Err("Several appearances occupy this slot.".into());
    }
    Ok(rows)
}
fn presets(
    w: &WeaponInstance,
    kit: &Component,
    slot: u32,
) -> impl Iterator<Item = (u32, &'static str)> {
    let model = w.id;
    let base = kit.id;
    let shared = channel_menus().get(&slot)
        .filter(|menu| menu.profiles.contains(&[model,base]));
    catalog().get(&(model, base, slot)).into_iter().flatten()
        .chain(surfaces().presets.iter()
            .filter(move |p| p.model == model && p.kit == base && p.slot == slot))
        .map(|p| (p.id, p.label.as_str()))
        .chain(shared.into_iter().flat_map(|menu| menu.labels.iter())
            .map(|(&key, value)| (key, value.as_str())))
}
fn item_label(w: &WeaponInstance, kit: &Component, slot: u32, id: u32) -> String {
    presets(w, kit, slot)
        .find_map(|(key, label)| (key == id).then(|| label.to_owned()))
        .or_else(|| channel_menus().get(&slot)?.labels.get(&id).cloned())
        .or_else(|| {
            surfaces()
                .presets
                .iter()
                .find(|p| p.slot == slot && p.id == id)
                .map(|p| p.label.clone())
        })
        .or_else(|| labels().items.get(&id).and_then(|(_, l)| l.clone()))
        .unwrap_or_else(|| format!("Saved {} {id:08X}", channel(slot).to_lowercase()))
}
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
struct SavedFinish {
    owner: usize,
    weapon: u64,
}
type SavedChoices = BTreeMap<(u32, u32), SavedFinish>;

// A finish on a different copy is evidence only when model, kit, and channel
// all agree and the exact item was selected. No account-wide unlock is inferred.
fn saved_choices(
    w: &WeaponInstance,
    kit: &Component,
    owner: usize,
    others: &[WeaponInstance],
    out: &mut SavedChoices,
) {
    for donor in others.iter().filter(|d| d.guid != w.guid && d.id == w.id) {
        let donor_base = if unidentified(w, kit) {
            let mut same = donor.components.iter().filter(|c| {
                c.id == kit.id && c.slot == kit.slot && c.installed() && unidentified(donor, c)
            });
            let Some(first) = same.next() else { continue };
            if same.next().is_some() { continue; }
            chosen_kit(donor, Some(KitChoice::of(first)))
        } else {
            base_kit(donor)
        };
        let Some(base) = donor_base.filter(|b| b.id == kit.id && b.installed()) else {
            continue;
        };
        for r in donor
            .components
            .iter()
            .filter(|r| r.parent == base.guid && r.equipped && is_surface_slot(r.slot))
        {
            if rows_for(donor, base, r.slot).is_ok() {
                out.entry((r.slot, r.id)).or_insert(SavedFinish {
                    owner,
                    weapon: donor.guid,
                });
            }
        }
    }
}
#[derive(Copy, Clone, Debug, PartialEq)]
pub(in crate::armory) struct MaterialChange {
    weapon: u64,
    model: u32,
    kit: u64,
    choice: Option<KitChoice>,
    slot: u32,
    from: Option<(u64, u32)>,
    to: Option<u32>,
    owned: Option<u64>,
    donor: Option<SavedFinish>,
}
#[cfg(test)]
fn plan(w: &WeaponInstance, slot: u32, to: Option<u32>) -> Result<MaterialChange, String> {
    plan_with_saved(w, slot, to, &SavedChoices::default())
}
#[cfg(test)]
fn plan_with_saved(
    w: &WeaponInstance,
    slot: u32,
    to: Option<u32>,
    saved: &SavedChoices,
) -> Result<MaterialChange, String> {
    plan_for_kit(w, None, slot, to, saved)
}
fn plan_for_kit(
    w: &WeaponInstance,
    choice: Option<KitChoice>,
    slot: u32,
    to: Option<u32>,
    saved: &SavedChoices,
) -> Result<MaterialChange, String> {
    let kit = chosen_kit(w, choice).ok_or("Choose a kit on this weapon again.")?;
    let rows = rows_for(w, kit, slot)?;
    let from = rows.iter().find(|c| c.equipped).map(|c| (c.guid, c.id));
    if surfaces()
        .slots
        .get(&slot)
        .is_some_and(|s| s.kind == SurfaceKind::Construction)
        && (to.is_none() || from.is_none())
    {
        return Err("Choose a replacement for a fitted part.".into());
    }
    if from.map(|(_, i)| i) == to {
        return Err("This appearance is already selected.".into());
    }
    let owned = rows.iter().find(|c| Some(c.id) == to).map(|c| c.guid);
    let donor = if let Some(id) = to
        && owned.is_none()
        && !presets(w, kit, slot).any(|(key, _)| key == id)
    {
        Some(
            *saved
                .get(&(slot, id))
                .ok_or("This finish has no matching catalogue entry or saved example.")?,
        )
    } else {
        None
    };
    Ok(MaterialChange {
        weapon: w.guid,
        model: w.id,
        kit: kit.guid,
        choice,
        slot,
        from,
        to,
        owned,
        donor,
    })
}
fn apply_equipped_flags(
    save: &mut Save,
    path: &str,
    edits: &[(usize, bool)],
) -> Result<(), String> {
    if edits.is_empty() {
        return Ok(());
    }
    let operations: Vec<_> = edits
        .iter()
        .map(|(i, flag)| (format!("{path}/{i}"), json!(flag)))
        .collect();
    save.patch_section(
        INV,
        &operations
            .iter()
            .map(|(p, v)| (p.as_str(), v.clone()))
            .collect::<Vec<_>>(),
    )
}
pub(in crate::armory) fn apply_material(
    save: &mut Save,
    owner: usize,
    change: MaterialChange,
) -> Result<(), String> {
    let data = save.section_json(INV)?;
    let view = Armory::read(&data, owner)?;
    let weapon = view
        .instances
        .as_ref()
        .map_err(Clone::clone)?
        .iter()
        .find(|w| w.guid == change.weapon && w.id == change.model)
        .ok_or("The selected weapon changed.")?;
    let mut saved = SavedChoices::new();
    if let Some(donor) = change.donor {
        let donor_view = Armory::read(&data, donor.owner)?.instances?;
        let observed = donor_view
            .iter()
            .find(|w| w.guid == donor.weapon)
            .ok_or("The source weapon changed.")?;
        saved_choices(
            weapon,
            chosen_kit(weapon, change.choice).ok_or(LAYOUT)?,
            donor.owner,
            std::slice::from_ref(observed),
            &mut saved,
        );
    }
    if plan_for_kit(weapon, change.choice, change.slot, change.to, &saved)? != change {
        return Err("The saved appearance changed. Select it again.".into());
    }
    let base_path = format!("{PLAYERS}/{}", view.player);
    let original = data.pointer(&base_path).ok_or(LAYOUT)?;
    let main = &original[LISTS[0]];
    let mut next = save.clone();
    let mut edits = Vec::new();
    for c in &weapon.components {
        if Some((c.guid, c.id)) == change.from {
            edits.push((c.index, false));
        }
        if Some(c.guid) == change.owned {
            edits.push((c.index, true));
        }
    }
    if let (Some(id), None) = (change.to, change.owned) {
        let (guid, _) = view.next_guid(&data)?;
        let mut inv = original.clone();
        add_child(&mut inv, guid, change.kit, id, change.slot, 1, true)?;
        // Keep every existing token, including unknown numeric representations.
        // All main-list columns contain existing entries for the character root.
        let mut tails = Vec::new();
        for key in [GUID, PARENT, ITEM, SLOT, QTY, FLAG] {
            let old = column(main, key)?;
            let new = column(&inv[LISTS[0]], key)?;
            if new.len() != old.len() + 1 {
                return Err(LAYOUT.into());
            }
            let suffix = if main[key].is_array() { "" } else { "/$data" };
            tails.push((
                format!("{base_path}/{}/{key}{suffix}", LISTS[0]),
                new[old.len()].clone(),
            ));
        }
        for key in [ITEMS, PARENTS] {
            let old = column(original, key)?;
            let new = column(&inv, key)?;
            if new.len() == old.len() {
                continue;
            }
            if new.len() != old.len() + 1 {
                return Err(LAYOUT.into());
            }
            let suffix = if original[key].is_array() {
                ""
            } else {
                "/$data"
            };
            tails.push((format!("{base_path}/{key}{suffix}"), new[old.len()].clone()));
        }
        next.append_columns(INV, &tails)?;
    }
    let suffix = if main[FLAG].is_array() { "" } else { "/$data" };
    apply_equipped_flags(
        &mut next,
        &format!("{base_path}/{}/{FLAG}{suffix}", LISTS[0]),
        &edits,
    )?;
    let after = Armory::read(&next.section_json(INV)?, owner)?.instances?;
    let w = after
        .iter()
        .find(|w| w.guid == change.weapon)
        .ok_or(LAYOUT)?;
    let actual = rows_for(w, chosen_kit(w, change.choice).ok_or(LAYOUT)?, change.slot)?;
    if actual.iter().find(|c| c.equipped).map(|c| c.id) != change.to {
        return Err("Appearance failed read-back.".into());
    }
    *save = next;
    Ok(())
}

// Include owned variants even when the catalogue has no preset for this kit.
// A shared finish stays on the kit. Never synthesize a per-part metal ID.
fn editable_channels(w: &WeaponInstance, kit: &Component, saved: &SavedChoices) -> Vec<u32> {
    let mut slots = vec![METAL, CAMO];
    slots.extend(surfaces().slots.keys().copied());
    slots.retain(|&slot| {
        let has_choice = presets(w, kit, slot).next().is_some()
            || saved.keys().any(|(s, _)| *s == slot);
        let mut owned = w.components.iter().filter(|c| c.parent == kit.guid && c.slot == slot);
        if surfaces().slots.get(&slot).is_some_and(|d| d.kind == SurfaceKind::Construction) {
            let fitted = owned.clone().any(|c| c.equipped);
            fitted && (has_choice || owned.count() > 1)
        } else {
            has_choice || owned.next().is_some()
        }
    });
    slots.sort_by_key(|&id| {
        let rank = match id {
            METAL => 0, CAMO => 1,
            _ => match surfaces().slots[&id].kind {
                SurfaceKind::Construction => 2, SurfaceKind::Coating => 3, SurfaceKind::Pigment => 4,
            }
        };
        (rank, channel(id), id)
    });
    slots
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum AppearanceScope {
    Part,
    SharedKit,
    Channel,
}

impl AppearanceScope {
    const ORDER: [Self; 3] = [Self::Part, Self::SharedKit, Self::Channel];

    fn of(slot: u32) -> Self {
        match slot {
            METAL | CAMO => Self::SharedKit,
            _ => match surfaces().slots[&slot].kind {
                SurfaceKind::Construction => Self::Part,
                SurfaceKind::Coating | SurfaceKind::Pigment => Self::Channel,
            },
        }
    }

    fn title(self) -> &'static str {
        match self {
            Self::Part => "Fitted parts",
            Self::SharedKit => "Shared kit",
            Self::Channel => "Finish channels",
        }
    }

    fn description(self) -> &'static str {
        match self {
            Self::Part => "Choose a fitted part. Some material variants also change its shape.",
            Self::SharedKit => "Metal finish and camouflage apply to the selected kit.",
            Self::Channel => "Coatings and colors use separate saved channels. Their rendered locations are unverified.",
        }
    }
}

#[derive(Default)]
pub(in crate::armory) struct Materials {
    pending: Option<(MaterialChange, String)>,
    /// What the staged change swaps, for the review card.
    swap: [(Option<u32>, String); 2],
    source: Option<u64>,
    choice: Option<KitChoice>,
    scope: Option<AppearanceScope>,
    selected_channel: Option<u32>,
    query: String,
    page: usize,
    scroll_to_review: bool,
    /// The part buttons are already under the gun, so leave them out here.
    staged_parts: bool,
    jump: Option<u32>,
}

/// Where a click on a fitted part leads.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::armory) enum Opens {
    Part,
    Finish,
    List,
}
/// One thing on the gun, for the row of parts under it.
pub(in crate::armory) struct Fitted {
    pub(in crate::armory) slot: u32,
    pub(in crate::armory) id: Option<u32>,
    pub(in crate::armory) place: String,
    pub(in crate::armory) label: String,
    pub(in crate::armory) opens: Opens,
}

impl Materials {
    pub(in crate::armory) fn parts_on_stage(&mut self, on: bool) {
        self.staged_parts = on;
    }
    pub(in crate::armory) fn at(&self, slot: u32) -> bool {
        self.selected_channel == Some(slot)
    }
    /// Open one part or finish of this gun.
    pub(in crate::armory) fn focus(&mut self, w: &WeaponInstance, slot: u32) {
        if self.source != Some(w.guid) {
            self.source = Some(w.guid);
            self.choice = None;
        }
        self.scope = Some(AppearanceScope::of(slot));
        self.selected_channel = Some(slot);
        self.jump = Some(slot);
        self.query.clear();
        self.page = 0;
    }
    fn saved_for(w: &WeaponInstance, kit: &Component, view: &Armory) -> SavedChoices {
        let mut saved = SavedChoices::new();
        if let Ok(instances) = &view.instances {
            saved_choices(w, kit, view.owner, instances, &mut saved);
        }
        saved_choices(w, kit, 1 - view.owner, &view.other_character_guns, &mut saved);
        saved
    }
    /// Everything on the gun: parts that can change first, then its finishes, then the rest.
    pub(in crate::armory) fn sheet(&self, w: &WeaponInstance, view: &Armory) -> Vec<Fitted> {
        let choice = self.choice.filter(|_| self.source == Some(w.guid) && base_kit(w).is_none());
        let mut parts = Vec::new();
        let mut listed = BTreeSet::new();
        if let Some(kit) = chosen_kit(w, choice) {
            for slot in editable_channels(w, kit, &Self::saved_for(w, kit, view)) {
                let Ok(rows) = rows_for(w, kit, slot) else { continue };
                let id = rows.iter().find(|c| c.equipped).map(|c| c.id);
                let scope = AppearanceScope::of(slot);
                if scope == AppearanceScope::Channel && id.is_none() {
                    continue;
                }
                listed.insert(slot);
                parts.push(Fitted {
                    slot, id, place: channel(slot).into(),
                    label: id.map_or_else(|| "Base".into(), |id| item_label(w, kit, slot, id)),
                    opens: if scope == AppearanceScope::Part { Opens::Part } else { Opens::Finish },
                });
            }
        }
        parts.sort_by_key(|p| p.opens != Opens::Part);
        parts.extend(w.components.iter().filter(|c| c.depth > 1 && c.installed() && !listed.contains(&c.slot)).map(|c| Fitted {
            slot: c.slot, id: Some(c.id), place: c.slot_name().into(), label: c.label(), opens: Opens::List,
        }));
        parts
    }
    pub(in crate::armory) fn clear_pending(&mut self) {
        self.pending = None;
        self.scroll_to_review = false;
        self.query.clear();
        self.page = 0;
    }
    pub(in crate::armory) fn has_pending(&self) -> bool {
        self.pending.is_some()
    }
    pub(in crate::armory) fn confirm(
        &mut self,
        ui: &mut egui::Ui,
        blocked: bool,
    ) -> Option<Action> {
        let (change, summary) = self.pending.as_ref()?;
        let change = *change;
        let mut action = None;
        let mut discard = false;
        crate::studio_ui::surface(13).show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            if std::mem::take(&mut self.scroll_to_review) {
                ui.scroll_to_cursor(Some(egui::Align::Min));
            }
            ui.heading("Review weapon appearance");
            ui.label(summary);
            ui.add_space(4.);
            ui.horizontal(|ui| {
                for (n, (id, label)) in self.swap.iter().enumerate() {
                    if n > 0 {
                        ui.label(egui::RichText::new("→").size(20.).color(crate::studio_ui::PINK));
                    }
                    let (r, sample) = ui.allocate_exact_size(egui::Vec2::splat(44.), egui::Sense::hover());
                    swatch(ui.painter(), r.shrink(3.), *id, label);
                    sample.on_hover_text(label);
                }
            });
            ui.add_space(4.);
            ui.horizontal_wrapped(|ui| {
                if ui
                    .add_enabled(
                        !blocked,
                        crate::studio_ui::primary(if AppearanceScope::of(change.slot) == AppearanceScope::Part { "Apply part material" } else { "Apply finish" }),
                    )
                    .clicked()
                {
                    action = Some(Action::Material(change));
                }
                if ui.button("Discard selection").clicked() {
                    discard = true;
                }
            });
        });
        if discard {
            self.pending = None;
        }
        action
    }
    pub(super) fn show(
        &mut self,
        ui: &mut egui::Ui,
        w: &WeaponInstance,
        view: &Armory,
        pending: bool,
    ) -> Option<Action> {
        self.render(ui, w, view, pending, None);
        None
    }

    pub(in crate::armory) fn show_parts(
        &mut self, ui: &mut egui::Ui, w: &WeaponInstance, view: &Armory, pending: bool,
    ) {
        self.render(ui, w, view, pending, Some(AppearanceScope::Part));
    }

    pub(in crate::armory) fn show_kit(
        &mut self, ui: &mut egui::Ui, w: &WeaponInstance, view: &Armory, pending: bool,
    ) {
        self.render(ui, w, view, pending, Some(AppearanceScope::SharedKit));
    }

    fn render(
        &mut self, ui: &mut egui::Ui, w: &WeaponInstance, view: &Armory, pending: bool,
        panel: Option<AppearanceScope>,
    ) {
        if self.source != Some(w.guid) {
            self.source = Some(w.guid);
            self.choice = None;
            self.scope = None;
            self.selected_channel = None;
            self.query.clear();
            self.page = 0;
        }
        if base_kit(w).is_none() {
            let mut any = false;
            for c in w.components.iter().filter(|c| unidentified(w, c)) {
                let key = KitChoice::of(c);
                if chosen_kit(w, Some(key)).is_none() { continue; }
                if !any {
                    ui.strong("Choose a saved kit");
                    ui.weak("Use a kit already on this weapon for finish edits. This leaves ownership and locker settings unchanged.");
                }
                any = true;
                let text = format!("Kit {:08X} · {} · row {}", c.id, c.state(), c.index + 1);
                if ui.add_enabled(!pending, egui::Button::new(text).selected(self.choice == Some(key))).clicked() {
                    self.choice = Some(key);
                    self.scope = None;
                    self.selected_channel = None;
                    self.query.clear();
                    self.page = 0;
                }
            }
            if !any { ui.weak("No unique base kit or eligible saved kit on this weapon."); }
        } else {
            self.choice = None;
        }
        let Some(kit) = chosen_kit(w, self.choice) else { return };
        let saved = Self::saved_for(w, kit, view);
        if !kit.installed() {
            ui.colored_label(crate::studio_ui::PINK, "This kit is stored. Its finishes appear only when active.");
        }
        let channels = editable_channels(w, kit, &saved);
        let allowed = |scope| match panel {
            Some(AppearanceScope::Part) => scope == AppearanceScope::Part,
            Some(_) => scope != AppearanceScope::Part,
            None => true,
        };
        let scopes: Vec<_> = AppearanceScope::ORDER.into_iter().filter(|&scope| {
            allowed(scope) && channels.iter().any(|&slot| AppearanceScope::of(slot) == scope)
        }).collect();
        let Some(&first) = scopes.first() else {
            ui.weak(if panel == Some(AppearanceScope::Part) {
                "No fitted part has a supported material choice on this kit."
            } else {
                "No separate finish options found for this kit."
            });
            return;
        };
        let mut scope = self.scope.filter(|current| scopes.contains(current)).unwrap_or(first);
        if scopes.len() > 1 {
            ui.horizontal_wrapped(|ui| {
                for choice in scopes {
                    if ui.add_enabled_ui(!pending, |ui| crate::studio_ui::pill(ui, choice == scope, choice.title(), "")).inner.clicked() && scope != choice {
                        scope = choice;
                    }
                }
            });
        }
        if self.scope != Some(scope) {
            self.selected_channel = None;
            self.query.clear();
            self.page = 0;
        }
        self.scope = Some(scope);
        if panel != Some(AppearanceScope::Part) {
            ui.weak(scope.description());
        }
        let channels: Vec<_> = channels.into_iter().filter(|&slot| AppearanceScope::of(slot) == scope).collect();
        let mut slot = self.selected_channel.filter(|s| channels.contains(s)).unwrap_or(channels[0]);
        if panel == Some(AppearanceScope::Part) {
            if !self.staged_parts {
                ui.horizontal_wrapped(|ui| {
                for &id in &channels {
                    let label = match channel(id) {
                        "Pistol grip" => "Grip",
                        other => other,
                    };
                    if ui.add_enabled(!pending, egui::Button::new(label).selected(id == slot)).clicked() && slot != id {
                        slot = id;
                        self.query.clear();
                        self.page = 0;
                    }
                }
                });
                ui.separator();
            }
            if !self.staged_parts {
                part_title(ui, slot, true);
            }
        } else {
            ui.horizontal_wrapped(|ui| {
                for &id in &channels {
                    if ui.add_enabled_ui(!pending, |ui| crate::studio_ui::pill(ui, id == slot, channel(id), "")).inner.clicked() && slot != id {
                        slot = id;
                        self.query.clear();
                        self.page = 0;
                    }
                }
            });
        }
        self.selected_channel = Some(slot);
        ui.add_space(4.);
        ui.scope(|ui| {
            ui.horizontal_wrapped(|ui| {
                if ui.add(egui::TextEdit::singleline(&mut self.query)
                    .desired_width(155.).hint_text("Name, ID or #RGB")).changed() {
                    self.page = 0;
                }
                if !self.query.is_empty() && ui.button("Clear").clicked() {
                    self.query.clear();
                    self.page = 0;
                }
            });
            if panel == Some(AppearanceScope::Part) && self.staged_parts {
                // Room for every part at once; the row under the gun scrolls to one.
                for &part in &channels {
                    ui.add_space(8.);
                    if self.jump == Some(part) {
                        ui.scroll_to_cursor(Some(egui::Align::Center));
                    }
                    part_title(ui, part, part == slot);
                    self.show_options(ui, w, kit, part, &saved, pending);
                    ui.add_space(4.);
                }
                self.jump = None;
            } else {
                self.show_options(ui, w, kit, slot, &saved, pending);
            }
        });
    }
    fn show_options(
        &mut self,
        ui: &mut egui::Ui,
        w: &WeaponInstance,
        kit: &Component,
        slot: u32,
        saved: &SavedChoices,
        pending: bool,
    ) {
        let rows = match rows_for(w, kit, slot) {
            Ok(r) => r,
            Err(e) => {
                ui.weak(e);
                return;
            }
        };
        let existing = rows.iter().find(|c| c.equipped).map(|c| c.id);
        let current = existing.map_or_else(
            || "Base appearance".into(),
            |id| item_label(w, kit, slot, id),
        );
        let mut choices: BTreeMap<u32, String> = presets(w, kit, slot)
            .map(|(key, label)| (key, label.to_owned()))
            .collect();
        for (&(s, id), donor) in saved {
            if s == slot && !rows.iter().any(|r| r.id == id) {
                choices.entry(id).or_insert_with(|| {
                    format!(
                        "{} · from {}",
                        item_label(w, kit, slot, id),
                        OWNER[donor.owner]
                    )
                });
            }
        }
        for r in &rows {
            choices
                .entry(r.id)
                .or_insert_with(|| item_label(w, kit, slot, r.id));
        }
        if choices.is_empty() {
            ui.weak("No documented presets for this model.");
            return;
        }
        let mut sorted: Vec<_> = choices.into_iter().collect();
        sorted.sort_by(|a, b| {
            let rank = |item: &(u32, String)| (Some(item.0) != existing, !item.1.starts_with("Standard "));
            rank(a).cmp(&rank(b)).then(a.1.cmp(&b.1)).then(a.0.cmp(&b.0))
        });
        let mut collisions = BTreeSet::new();
        for pair in sorted.windows(2) {
            if pair[0].1 == pair[1].1 {
                collisions.insert(pair[0].1.clone());
            }
        }
        let terms: Vec<_> = self
            .query
            .split_whitespace()
            .map(str::to_lowercase)
            .collect();
        let can_clear = !surfaces().slots.get(&slot)
            .is_some_and(|s| s.kind == SurfaceKind::Construction);
        let matches: Vec<_> = can_clear.then(|| (None, "Base appearance".to_owned()))
            .into_iter()
            .chain(sorted.into_iter().map(|(id, label)| (Some(id), label)))
            .filter_map(|(id, label)| {
                let label = match id {
                    Some(id) if collisions.contains(&label) => format!("{label} \u{b7} {id:08X}"),
                    _ => label,
                };
                if !terms.is_empty() {
                    let mut text = label.to_lowercase();
                    if let Some([a,b]) = id.and_then(colors) {
                        text.push_str(&format!(" #{a:06x} #{b:06x} {}", color_family(a).to_lowercase()));
                    }
                    let code = id.map(|n| format!("{n:08x}")).unwrap_or_default();
                    if !terms.iter().all(|term| text.contains(term) || code.contains(term)) {
                        return None;
                    }
                }
                Some((id, label))
            }).collect();
        if matches.is_empty() {
            ui.weak("No finishes match the filter.");
            return;
        }
        let range = page_range(ui, &mut self.page, matches.len());
        let visible = &matches[range];
        if visible.iter().any(|(id, _)| id.and_then(colors).is_some()) {
            ui.weak("Samples use game colors. Lighting can change the result.");
        }
        let gap = 9.;
        let columns = if ui.available_width() >= 300. { 2 } else { 1 };
        let width = (ui.available_width() - 6. - gap * (columns - 1) as f32) / columns as f32;
        ui.add_space(4.);
        for row in visible.chunks(columns) {
            ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = gap;
            ui.add_space(2.);
            for &(id, ref label) in row {
                let pair = id.and_then(colors);
                let fitted = existing == id;
                let response = choice_tile(ui, width, id, label, fitted, !pending && !fitted);
                let response = if let Some(id) = id {
                    let mut detail = format!("Item {id:08X} \u{b7} slot {slot:08X}");
                    if let Some([a,b]) = pair {
                        detail.push_str(&format!("\n#{a:06X}"));
                        if a != b { detail.push_str(&format!(" / #{b:06X}")); }
                    }
                    response.on_hover_text(detail)
                } else {
                    response
                };
                if response.clicked()
                    && let Ok(change) = plan_for_kit(w, self.choice, slot, id, saved)
                {
                    let note = if id.is_some() && change.owned.is_none() {
                        match AppearanceScope::of(slot) {
                            AppearanceScope::Part => " Adds the replacement in this part slot.",
                            _ => " Adds the preset to this kit.",
                        }
                    } else {
                        ""
                    };
                    self.swap = [(existing, current.clone()), (id, label.clone())];
                    self.pending = Some((
                        change,
                        format!(
                            "{} · {} · {}{}\n{current} → {label}.{note}",
                            name(w.id),
                            AppearanceScope::of(slot).title(),
                            channel(slot),
                            change.choice.map(|c| format!(" · kit {:08X}", c.item)).unwrap_or_default()
                        ),
                    ));
                    self.scroll_to_review = true;
                }
            }
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::session::{Draft, Source};
    #[test]
    fn finish_scopes_cover_each_native_slot_once() {
        assert_eq!(AppearanceScope::of(METAL), AppearanceScope::SharedKit);
        assert_eq!(AppearanceScope::of(CAMO), AppearanceScope::SharedKit);
        assert!(surfaces().presets.iter().all(|row| AppearanceScope::of(row.slot) == AppearanceScope::Part));
        assert!(channel_groups().iter().all(|row| AppearanceScope::of(row.slot) == AppearanceScope::Channel));
        let counts = AppearanceScope::ORDER.map(|scope| [METAL, CAMO].into_iter()
            .chain(surfaces().slots.keys().copied())
            .filter(|&slot| AppearanceScope::of(slot) == scope)
            .count());
        assert_eq!(counts, [34, 2, 12]);
    }

    #[test]
    fn changing_one_fitted_part_preserves_siblings_and_shared_metal() {
        let (mut draft, first, _, _, _) = super::super::tests::two_copies();
        let change = selection(&draft, 1, first, METAL, Some(METAL_ID));
        apply(&mut draft, 1, Action::Material(change)).unwrap();
        let before = draft.clone();
        let grip = 0xc771068f;
        let change = selection(&draft, 1, first, grip, Some(0xb389ba23));
        assert_eq!(AppearanceScope::of(grip), AppearanceScope::Part);
        apply(&mut draft, 1, Action::Material(change)).unwrap();
        let reopened = Save::load(&draft.bytes()).unwrap();
        assert_scoped(&before, &reopened, 1, change);
        let sibling_rows = |save: &Save| view(save, 1).into_iter().flat_map(|w| {
            w.components.into_iter().filter(move |c| w.guid != first || c.slot != grip)
                .map(|c| (c.guid, c.parent, c.id, c.slot, c.quantity, c.equipped, c.inherited))
        }).collect::<BTreeSet<_>>();
        let siblings = sibling_rows(&before);
        assert!(siblings.iter().any(|row| row.2 == METAL_ID && row.3 == METAL && row.5));
        assert!(siblings.len() > 2);
        assert_eq!(siblings, sibling_rows(&reopened));
    }

    const CAMO_ID: u32 = 0x043dedd7; // Pink Topo Map: civilian pistol.
    const METAL_ID: u32 = 0x5076dd80; // Extra Dark: civilian pistol and two other models.
    fn view(s: &Save, owner: usize) -> Vec<WeaponInstance> {
        Armory::read(&s.section_json(INV).unwrap(), owner)
            .unwrap()
            .instances
            .unwrap()
    }
    fn selection(
        s: &Save,
        owner: usize,
        instance: u64,
        slot: u32,
        to: Option<u32>,
    ) -> MaterialChange {
        let ws = view(s, owner);
        plan(ws.iter().find(|w| w.guid == instance).unwrap(), slot, to).unwrap()
    }
    fn assert_scoped(old: &Save, new: &Save, owner: usize, change: MaterialChange) {
        let mut expected = old.section_json(INV).unwrap();
        let armory = Armory::read(&expected, owner).unwrap();
        let g = if change.to.is_some() && change.owned.is_none() {
            Some(armory.next_guid(&expected).unwrap().0)
        } else {
            None
        };
        let inv = &mut expected.pointer_mut(PLAYERS).unwrap()[armory.player];
        for row in rows(inv, 0).unwrap() {
            if Some((row.guid, row.item)) == change.from {
                array_mut(&mut inv[LISTS[0]], FLAG).unwrap()[row.index] = json!(false);
            }
            if Some(row.guid) == change.owned {
                array_mut(&mut inv[LISTS[0]], FLAG).unwrap()[row.index] = json!(true);
            }
        }
        if let (Some(g), Some(id)) = (g, change.to) {
            add_child(inv, g, change.kit, id, change.slot, 1, true).unwrap();
        }
        for (section, raw) in old.section_bodies().filter(|(id, _)| *id != INV) {
            assert_eq!(new.section_bytes(section).unwrap(), raw);
        }
        assert_eq!(new.section_json(INV).unwrap(), expected);
        let ws = view(new, owner);
        let w = ws.iter().find(|w| w.guid == change.weapon).unwrap();
        let active = rows_for(w, base_kit(w).unwrap(), change.slot)
            .unwrap()
            .into_iter()
            .filter(|r| r.equipped)
            .map(|r| r.id)
            .collect::<Vec<_>>();
        assert_eq!(active, change.to.into_iter().collect::<Vec<_>>());
    }
    #[test]
    fn colors_are_bound_to_ids_and_missing_data_stays_blank() {
        assert_eq!(colors(5356917), Some([3357477; 2]));
        assert_eq!(colors(0), None);
        assert!(!catalog().contains_key(&(0, 0, CAMO)));
        let tones = catalog().values().find(|items| items[0].slot == METAL).unwrap();
        assert_eq!(tones.iter().filter(|p| colors(p.id).is_some()).count(), 24);
        assert!(tones.iter().filter(|p| p.label == "Natural").all(|p| colors(p.id).is_none()));
        assert!(tones.iter().any(|p| tones.iter().any(|q|
            p.id != q.id && p.label == q.label && colors(p.id) != colors(q.id))));
    }

    #[test]
    fn palette_pages_reach_every_item_and_clamp_after_filtering() {
        for width in [240., 1024.] {
            let ctx = egui::Context::default();
            let _ = ctx.run(egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO, egui::vec2(width, 1000.))),
                ..Default::default()
            }, |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    let mut all = Vec::new();
                    for mut page in 0..9 {
                        all.extend(page_range(ui, &mut page, 130));
                    }
                    assert_eq!(all, (0..130).collect::<Vec<_>>());
                    let mut page = 8;
                    assert_eq!(page_range(ui, &mut page, 4), 0..4);
                    assert_eq!(page, 0);
                    assert_eq!(page_range(ui, &mut page, 0), 0..0);
                    assert!(ui.min_rect().width() <= width);
                });
            });
        }
    }

    #[test]
    fn palette_choices_rebuild_all_contexts_with_unique_labels_by_id() {
        use sha2::{Digest, Sha256};
        let mut rows = BTreeMap::new();
        let mut groups = BTreeSet::new();
        for p in catalog().values().flatten() {
            assert!(matches!(p.slot, METAL | CAMO));
            assert!(rows.insert((p.model, p.kit, p.slot, p.id), p.label.as_str()).is_none());
            groups.insert((p.model, p.kit, p.slot));
        }
        assert_eq!((rows.len(), groups.len()), (8475, 101));
        let mut digest = Sha256::new();
        for ((model, kit, slot, id), name) in rows {
            digest.update(format!("{model:08x}{kit:08x}{slot:08x}{id:08x} {name}\n"));
        }
        assert_eq!(format!("{:x}", digest.finalize()),
            "acf8c2d7d17a8072411da784bfd2eb1e1624dd4da312be54a4e09fcd06cab2ab");
    }
    #[test]
    fn channel_profiles_are_scoped_and_match_native_digest() {
        use sha2::{Digest,Sha256};
        let mut digest = Sha256::new();
        let mut checked = BTreeSet::new();
        assert_eq!(channel_menus().len(), 12);
        let named = channel_groups()
            .iter()
            .filter(|group| group.kind == SurfaceKind::Pigment)
            .flat_map(|group| &group.items)
            .filter(|(_, name, _)| !name.is_empty())
            .count();
        assert_eq!(named, 208);
        for g in channel_groups() {
            let menu = &channel_menus()[&g.slot];
            assert!(!menu.profiles.contains(&[0,0]));
            for (id,name,note) in &g.items {
                digest.update(format!("{:08x}{id:08x} {name}|{note}\n",g.slot));
                if !name.is_empty() { assert!(menu.labels[id].starts_with(name)); }
                else { assert!(colors(*id).is_some()); }
            }
            for &[m,k] in &g.profiles {
                assert!(menu.profiles.contains(&[m,k]));
                digest.update(format!("{m:08x}{k:08x}{:08x}\n",g.slot));
                for id in menu.labels.keys() {
                    assert!(checked.insert((m,k,g.slot,*id)));
                }
            }
        }
        assert_eq!(format!("{:x}",digest.finalize()),
            "120f4d0940925dd38494bbced46535b827007c07a767661e5ec8f6c293b53d55");
        assert_eq!(checked.len(),72035);
        assert_eq!(color_family(0x00ffff),"Teal");
        assert_eq!(color_family(0x000000),"Black");
        assert_eq!(color_family(0xffffff),"White");
        assert_eq!(color_family(0xff0080),"Pink");
    }
    #[test]
    fn finish_selector_covers_every_catalogued_appearance_on_its_own_kit() {
        let mut checked = BTreeSet::new();
        let mut models_seen = BTreeSet::new();
        let native = channel_groups().iter().flat_map(|group| {
            group.profiles.iter().flat_map(move |&[model,kit]| {
                group.items.iter().map(move |(id,label,_)| Preset {
                    model,kit,slot:group.slot,id:*id,label:label.clone(),
                })
            })
        }).collect::<Vec<_>>();
        for entry in catalog().values().flatten().chain(&surfaces().presets).chain(&native) {
            let mut w = WeaponInstance { id:entry.model, guid:1000, equipped:true, components:Vec::new(), weathering:None };
            // Each observed model/kit/channel is valid on an imported weapon with only its root.
            assert!(base_kit(&w).is_none());
            assert!(plan(&w, entry.slot, Some(entry.id)).is_err());
            w.components.push(Component { id:entry.kit, slot:0, guid:1, parent:w.guid,
                depth:1, quantity:1, equipped:true, inherited:true, index:0 });
            if surfaces().slots.get(&entry.slot).is_some_and(|s| s.kind == SurfaceKind::Construction) {
                assert!(plan(&w, entry.slot, Some(entry.id)).is_err());
                let fitted = surfaces().presets.iter().find(|p| p.model == entry.model
                    && p.kit == entry.kit && p.slot == entry.slot && p.id != entry.id)
                    .map_or(u32::MAX, |p| p.id);
                w.components.push(Component { id:fitted, slot:entry.slot, guid:2, parent:1,
                    depth:2, quantity:1, equipped:true, inherited:true, index:1 });
            }
            let kit = base_kit(&w).unwrap();
            assert_eq!(kit.id,entry.kit);
            let ids = editable_channels(&w,kit,&SavedChoices::new());
            assert!(ids.contains(&entry.slot));
            let rows = rows_for(&w,kit,entry.slot).unwrap();
            if !rows.iter().any(|c|c.equipped && c.id==entry.id) {
                let change=plan(&w,entry.slot,Some(entry.id)).unwrap();
                assert_eq!((change.kit,change.slot,change.to), (kit.guid,entry.slot,Some(entry.id)));
            }
            models_seen.insert(entry.model);
            checked.insert((entry.model,entry.kit,entry.slot,entry.id));
        }
        assert!(models_seen.len()>=55);
        assert_eq!(checked.len(),catalog().values().map(Vec::len).sum::<usize>()+surfaces().presets.len()+native.len());
    }
    include!("armory_material_roundtrip.rs");
    #[test]
    fn actual_component_construction_and_coating_roundtrip_on_only_one_copy() {
        let (mut save, first, second, _, _) = super::super::tests::two_copies();
        let original = save.clone();
        let grip = 0xc771068f;
        let coating = 0x79f7931e;
        let pigment = 0x45302dec;
        let ws = view(&save, 1);
        let gun = ws.iter().find(|x| x.guid == first).unwrap();
        assert!(plan(gun, grip, None).is_err());
        assert!(plan(gun, grip, Some(0x3807ce70)).is_err());
        for (slot, target) in [
            (grip, 0xb389ba23),
            (coating, 0x3807ce70),
            (pigment, 0x51459cb0),
        ] {
            let change = selection(&save, 1, first, slot, Some(target));
            let before = save.clone();
            apply(&mut save, 1, Action::Material(change)).unwrap();
            assert_scoped(&before, &Save::load(&save.bytes()).unwrap(), 1, change);
        }
        let after = view(&save, 1);
        let same_copy = after.iter().find(|w| w.guid == first).unwrap();
        let kit = base_kit(same_copy).unwrap();
        for (slot, expected) in [
            (grip, 0xb389ba23),
            (coating, 0x3807ce70),
            (pigment, 0x51459cb0),
        ] {
            let selected = rows_for(same_copy, kit, slot)
                .unwrap()
                .into_iter()
                .find(|r| r.equipped)
                .unwrap();
            assert_eq!(selected.id, expected);
        }
        let old_ws = view(&original, 1);
        let snapshot = |w: &WeaponInstance| {
            w.components
                .iter()
                .map(|r| (r.guid, r.id, r.equipped, r.parent, r.slot))
                .collect::<Vec<_>>()
        };
        assert_eq!(
            snapshot(old_ws.iter().find(|w| w.guid == second).unwrap()),
            snapshot(after.iter().find(|w| w.guid == second).unwrap())
        );
    }
    #[test]
    fn borrow_a_saved_surface_only_from_an_equipped_matching_copy() {
        let (mut save, first, second, _, _) = super::super::tests::two_copies();
        let data = save.section_json(INV).unwrap();
        let armory = Armory::read(&data, 1).unwrap();
        let mut inv = data
            .pointer(&format!("{PLAYERS}/{}", armory.player))
            .unwrap()
            .clone();
        let ws = armory.instances.as_ref().unwrap();
        let source_kit = base_kit(ws.iter().find(|w| w.guid == first).unwrap()).unwrap();
        let unknown = 0x49001234;
        let channel = 0x45302dec;
        let next = armory.next_guid(&data).unwrap().0;
        add_child(&mut inv, next, source_kit.guid, unknown, channel, 1, true).unwrap();
        save.patch_section(INV, &[(&format!("{PLAYERS}/{}", armory.player), inv)])
            .unwrap();
        let ws = view(&save, 1);
        let target = ws.iter().find(|w| w.guid == second).unwrap();
        let mut obs = SavedChoices::new();
        saved_choices(target, base_kit(target).unwrap(), 1, &ws, &mut obs);
        assert!(plan(target, channel, Some(unknown)).is_err());
        let change = plan_with_saved(target, channel, Some(unknown), &obs).unwrap();
        assert_eq!(
            change.donor,
            Some(SavedFinish {
                owner: 1,
                weapon: first
            })
        );
        let before = save.clone();
        apply(&mut save, 1, Action::Material(change)).unwrap();
        assert_scoped(&before, &Save::load(&save.bytes()).unwrap(), 1, change);
        let mut stale = before.clone();
        let remove = selection(&stale, 1, first, channel, None);
        apply(&mut stale, 1, Action::Material(remove)).unwrap();
        let stale_bytes = stale.bytes();
        assert!(apply(&mut stale, 1, Action::Material(change)).is_err());
        assert_eq!(stale.bytes(), stale_bytes);
        let mut wrong = before.clone();
        let forged = MaterialChange {
            donor: Some(SavedFinish {
                owner: 0,
                weapon: first,
            }),
            ..change
        };
        assert!(apply(&mut wrong, 1, Action::Material(forged)).is_err());
        assert_eq!(wrong.bytes(), before.bytes());
    }

    #[test]
    fn native_only_color_and_finish_reopen_and_undo_together() {
        let (save, first, _, _, _) = super::super::tests::two_copies();
        let source = Source::sample("New palette", &save.bytes()).unwrap();
        let mut draft = Draft::load(&source, 0).unwrap();
        let original = draft.save.bytes();
        for (slot, family) in [(0x45302dec, "#"), (0x79f7931e, "Coatrez Gloss")] {
            let instances = view(&draft.save, 1);
            let w = instances.iter().find(|w| w.guid == first).unwrap();
            let base = base_kit(w).unwrap();
            let (id, title) = presets(w, base, slot).find(|(id,label)|
                label.contains(family) && !w.components.iter().any(|r| r.id == *id)
            ).unwrap();
            let before = draft.save.clone();
            let change = plan(w, slot, Some(id)).unwrap();
            assert!(change.owned.is_none() && change.donor.is_none());
            apply(&mut draft.save, 1, Action::Material(change)).unwrap();
            draft.changed();
            let reopened = Save::load(&draft.save.bytes()).unwrap();
            assert_scoped(&before, &reopened, 1, change);
            let rows = view(&reopened, 1);
            let after = rows.iter().find(|w| w.guid == first).unwrap();
            assert_eq!(item_label(after, base_kit(after).unwrap(), slot, id), title);
            let wrong = WeaponInstance { id:0, guid:after.guid, equipped:true, components:Vec::new(), weathering:None };
            assert!(!presets(&wrong, base, slot).any(|(key, _)| key == id));
        }
        draft.undo().unwrap();
        draft.undo().unwrap();
        assert_eq!(draft.save.bytes(), original);
    }

    #[test]
    fn metal_and_camo_edits_are_independent_scoped_and_undoable() {
        let (original, first, second, _, _) = super::super::tests::two_copies();
        let source = Source::sample("Armory test", &original.bytes()).unwrap();
        let mut draft = Draft::load(&source, 0).unwrap();
        let start = draft.save.bytes();
        for (slot, id) in [(CAMO, CAMO_ID), (METAL, METAL_ID)] {
            let change = selection(&draft.save, 1, first, slot, Some(id));
            let origin = draft.save.clone();
            let unchanged = origin.bytes();
            let wrong = MaterialChange {
                weapon: second,
                ..change
            };
            for (owner, delta) in [
                (0, change),
                (1, wrong),
                (1, MaterialChange { model: 0, ..change }),
            ] {
                assert!(apply(&mut draft.save, owner, Action::Material(delta)).is_err());
                assert_eq!(draft.save.bytes(), unchanged);
            }
            apply(&mut draft.save, 1, Action::Material(change)).unwrap();
            draft.changed();
            assert!(draft.can_undo());
            let mut again = Save::load(&draft.save.bytes()).unwrap();
            assert_scoped(&origin, &again, 1, change);
            assert!(apply(&mut again, 1, Action::Material(change)).is_err());
            assert_eq!(again.bytes(), draft.save.bytes());
        }
        let with_both = draft.save.clone();
        let ws = view(&with_both, 1);
        let w = ws.iter().find(|w| w.guid == first).unwrap();
        assert!(plan(w, METAL, Some(CAMO_ID)).is_err());
        assert!(plan(w, METAL, Some(0x12345678)).is_err());
        let clear = plan(w, METAL, None).unwrap();
        apply(&mut draft.save, 1, Action::Material(clear)).unwrap();
        draft.changed();
        assert_scoped(&with_both, &draft.save, 1, clear);
        let reselect = selection(&draft.save, 1, first, METAL, Some(METAL_ID));
        assert!(reselect.owned.is_some());
        apply(&mut draft.save, 1, Action::Material(reselect)).unwrap();
        draft.changed();
        assert_eq!(draft.save.bytes(), with_both.bytes());
        while draft.can_undo() {
            draft.undo().unwrap();
        }
        assert_eq!(draft.save.bytes(), start);
        assert!(!draft.needs_export);
    }

    #[test]
    fn material_picker_stages_discards_and_applies_through_armory() {
        let (mut s, first, _, _, _) = super::super::tests::two_copies();
        let before = s.bytes();
        let mut panel = ArmoryPanel::default();
        panel.owner = 1;
        panel.weapons.selected = Some(first);
        panel.weapons.components.filter = Filter::Appearance;
        let ctx = egui::Context::default();
        crate::studio_ui::configure(&ctx);
        fn render(
            ctx: &egui::Context,
            panel: &mut ArmoryPanel,
            s: &mut Save,
            events: Vec<egui::Event>,
        ) -> Vec<(String, egui::Pos2)> {
            let input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(1100., 920.),
                )),
                events,
                ..Default::default()
            };
            let frame = ctx.run(input, |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    panel.show(ui, s);
                });
            });
            frame
                .shapes
                .into_iter()
                .filter_map(|r| {
                    let egui::Shape::Text(t) = r.shape else {
                        return None;
                    };
                    let pos = t.visual_bounding_rect().center();
                    r.clip_rect
                        .contains(pos)
                        .then(|| (t.galley.text().to_owned(), pos))
                })
                .collect()
        }
        fn click(ctx: &egui::Context, panel: &mut ArmoryPanel, s: &mut Save, label: &str) {
            for _ in 0..3 { render(ctx, panel, s, vec![]); }
            let entries = render(ctx, panel, s, vec![]);
            let hits: Vec<_> = entries.iter().filter(|(text, _)| text == label).collect();
            assert_eq!(hits.len(), 1, "{label}: {entries:?}");
            let pos = hits[0].1;
            render(ctx, panel, s, vec![egui::Event::PointerMoved(pos)]);
            for pressed in [true, false] {
                render(
                    ctx,
                    panel,
                    s,
                    vec![egui::Event::PointerButton {
                        pos,
                        button: egui::PointerButton::Primary,
                        pressed,
                        modifiers: egui::Modifiers::NONE,
                    }],
                );
            }
        }
        {
            let (mut imported, id, key) = imported_fixture();
            let original = imported.bytes();
            let mut picker = ArmoryPanel::default();
            picker.owner = 1;
            picker.weapons.selected = Some(id);
            picker.weapons.components.filter = Filter::Appearance;
            let ui = egui::Context::default();
            crate::studio_ui::configure(&ui);
            let entries = render(&ui, &mut picker, &mut imported, vec![]);
            let kit = entries.iter().find(|(label, _)| label.starts_with("Kit 9305B597")).unwrap();
            click(&ui, &mut picker, &mut imported, &kit.0);
            click(&ui, &mut picker, &mut imported, "Kit finish");
            click(&ui, &mut picker, &mut imported, "Base appearance");
            assert!(picker.has_pending());
            assert_eq!(original, imported.bytes());
            click(&ui, &mut picker, &mut imported, "Apply finish");
            let result = view(&imported, 1);
            let gun = result.iter().find(|w| w.guid == id).unwrap();
            let root = chosen_kit(gun, Some(key)).unwrap();
            assert!(!rows_for(gun, root, METAL).unwrap()[0].equipped);
        }
        click(&ctx, &mut panel, &mut s, "Kit finish");
        click(&ctx, &mut panel, &mut s, "Name, ID or #RGB");
        render(&ctx, &mut panel, &mut s, vec![egui::Event::Text(format!("{METAL_ID:08X}"))]);
        click(&ctx, &mut panel, &mut s, &format!("Extra Dark · {METAL_ID:08X}"));
        assert!(panel.has_pending());
        assert_eq!(s.bytes(), before);
        click(&ctx, &mut panel, &mut s, "Discard selection");
        assert!(!panel.has_pending());
        assert_eq!(s.bytes(), before);
        click(&ctx, &mut panel, &mut s, &format!("Extra Dark · {METAL_ID:08X}"));
        click(&ctx, &mut panel, &mut s, "Apply finish");
        assert!(!panel.has_pending());
        assert_ne!(s.bytes(), before);
        let w = view(&s, 1);
        let gun = w.iter().find(|w| w.guid == first).unwrap();
        let metal = rows_for(gun, base_kit(gun).unwrap(), METAL).unwrap();
        assert_eq!(metal.iter().find(|c| c.equipped).unwrap().id, METAL_ID);
        let before_grip = s.clone();
        render(&ctx, &mut panel, &mut s, vec![
            egui::Event::PointerMoved(egui::pos2(818., 528.)),
            egui::Event::MouseWheel {
                unit: egui::MouseWheelUnit::Point,
                delta: egui::vec2(0., 680.),
                modifiers: egui::Modifiers::NONE,
            },
        ]);
        for _ in 0..22 { render(&ctx, &mut panel, &mut s, vec![]); }
        click(&ctx, &mut panel, &mut s, "Finish channels");
        click(&ctx, &mut panel, &mut s, "Coating channel 1");
        assert_eq!(s.bytes(), before_grip.bytes());
        click(&ctx, &mut panel, &mut s, "Parts");
        click(&ctx, &mut panel, &mut s, "Grip");
        click(&ctx, &mut panel, &mut s, "Standard Wood");
        assert!(panel.has_pending());
        assert_eq!(before_grip.bytes(), s.bytes());
        click(&ctx, &mut panel, &mut s, "Apply part material");
        assert!(!panel.has_pending());
        assert_scoped(
            &before_grip,
            &s,
            1,
            selection(&before_grip, 1, first, 0xc771068f, Some(0xb389ba23)),
        );
    }
    #[test]
    fn ambiguous_active_materials_refuse_to_write() {
        let (mut s, first, _, _, _) = super::super::tests::two_copies();
        let op = selection(&s, 1, first, CAMO, Some(CAMO_ID));
        apply(&mut s, 1, Action::Material(op)).unwrap();
        let ds = s.section_json(INV).unwrap();
        let v = Armory::read(&ds, 1).unwrap();
        let mut inv = ds.pointer(&format!("{PLAYERS}/1")).unwrap().clone();
        add_child(
            &mut inv,
            v.next_guid(&ds).unwrap().0,
            op.kit,
            0x12345678,
            CAMO,
            1,
            true,
        )
        .unwrap();
        s.patch_section(INV, &[(&format!("{PLAYERS}/1"), inv)])
            .unwrap();
        let original = s.bytes();
        assert!(apply(&mut s, 1, Action::Material(op)).is_err());
        assert_eq!(s.bytes(), original);
    }


    fn imported_fixture() -> (Save, u64, KitChoice) {
        let (mut save, first, _, _, _) = super::super::tests::two_copies();
        let data = save.section_json(INV).unwrap();
        let armory = Armory::read(&data, 1).unwrap();
        let mut inv = data.pointer(&format!("{PLAYERS}/{}", armory.player)).unwrap().clone();
        let weapon = armory.instances.as_ref().unwrap().iter().find(|w| w.guid == first).unwrap();
        let root = base_kit(weapon).unwrap();
        let mut key = KitChoice::of(root);
        key.item = 0x9305B597;
        array_mut(&mut inv[LISTS[0]], ITEM).unwrap()[root.index] = json!(key.item);
        let guid = armory.next_guid(&data).unwrap().0;
        add_child(&mut inv, guid, root.guid, METAL_ID, METAL, 1, true).unwrap();
        save.patch_section(INV, &[(&format!("{PLAYERS}/{}", armory.player), inv)]).unwrap();
        (save, first, key)
    }

    #[test]
    fn only_an_explicit_local_kit_can_edit_imported_finishes() {
        let (original, first, key) = imported_fixture();
        let source = Source::sample("Imported kit", &original.bytes()).unwrap();
        let mut draft = Draft::load(&source, 0).unwrap();
        let before = draft.save.bytes();
        let ws = view(&draft.save, 1);
        let weapon = ws.iter().find(|w| w.guid == first).unwrap();
        assert!(base_kit(weapon).is_none());
        assert!(plan(weapon, METAL, None).is_err());
        let kit = chosen_kit(weapon, Some(key)).unwrap();
        assert_eq!(kit.id, key.item);
        assert!(!kit.is_variant());
        let other = ws.iter().find(|w| w.guid != first).unwrap();
        assert!(chosen_kit(other, Some(key)).is_none());
        assert!(chosen_kit(other, Some(KitChoice::of(base_kit(other).unwrap()))).is_none());
        let change = plan_for_kit(weapon, Some(key), METAL, None, &SavedChoices::new()).unwrap();
        assert!(plan_for_kit(weapon, Some(key), METAL, Some(0x12345678), &SavedChoices::new()).is_err());
        for invalid in [None, Some(KitChoice { slot: key.slot ^ 1, ..key }),
            Some(KitChoice { item: key.item ^ 1, ..key }), Some(KitChoice { guid: other.guid, ..key })] {
            assert!(apply(&mut draft.save, 1, Action::Material(MaterialChange {
                choice: invalid, ..change
            })).is_err());
            assert_eq!(draft.save.bytes(), before);
        }
        apply(&mut draft.save, 1, Action::Material(change)).unwrap();
        draft.changed();
        let mut reopened = Save::load(&draft.save.bytes()).unwrap();
        let after = view(&reopened, 1);
        let w = after.iter().find(|w| w.guid == first).unwrap();
        let root = chosen_kit(w, Some(key)).unwrap();
        let metal = rows_for(w, root, METAL).unwrap();
        assert_eq!(metal.len(), 1);
        assert!(!metal[0].equipped);
        let restore = plan_for_kit(w, Some(key), METAL, Some(METAL_ID), &SavedChoices::new()).unwrap();
        assert_eq!(restore.owned, Some(metal[0].guid));
        apply(&mut reopened, 1, Action::Material(restore)).unwrap();
        assert_eq!(reopened.bytes(), before);
        draft.undo().unwrap();
        assert_eq!(draft.save.bytes(), before);
    }
}
