//! Save Garage 1.52.0 items.State/Plan.part: metal finishes and camos are
//! quantity-one main-list rows below the particular weapon's base kit. They use
//! distinct slots. The reference grants these rows unselected. VIce's selection
//! follows the active flags observed in story saves. Additional game-labelled
//! finishes and construction variants come from itemcatalog and gamenames in
//! the same release. Their compatibility is per weapon, base kit and slot.
//! Coating and color channel numbers are local display labels. Construction
//! names come from matching the game's weaponmod part names on that model and
//! slot. Both the stock kit and any changed rows are rechecked on apply.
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
#[derive(Deserialize)]
struct Surfaces {
    slots: HashMap<u32, SurfaceSlot>,
    presets: Vec<Preset>,
}
fn surfaces() -> &'static Surfaces {
    static DATA: OnceLock<Surfaces> = OnceLock::new();
    DATA.get_or_init(|| {
        serde_json::from_str(include_str!("../assets/armory-surfaces.json"))
            .expect("packaged weapon surface catalogue")
    })
}
fn catalog() -> &'static [Preset] {
    static DATA: OnceLock<Vec<Preset>> = OnceLock::new();
    DATA.get_or_init(|| {
        serde_json::from_str(include_str!("../assets/armory-materials.json"))
            .expect("packaged metal and camo presets")
    })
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
) -> impl Iterator<Item = &'static Preset> {
    let model = w.id;
    let base = kit.id;
    catalog()
        .iter()
        .chain(surfaces().presets.iter())
        .filter(move |p| p.model == model && p.kit == base && p.slot == slot)
}
fn item_label(w: &WeaponInstance, kit: &Component, slot: u32, id: u32) -> String {
    presets(w, kit, slot)
        .find(|p| p.id == id)
        .map(|p| p.label.clone())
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
        let Some(base) = base_kit(donor).filter(|b| b.id == kit.id && b.installed()) else {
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
fn plan_with_saved(
    w: &WeaponInstance,
    slot: u32,
    to: Option<u32>,
    saved: &SavedChoices,
) -> Result<MaterialChange, String> {
    let kit = base_kit(w).ok_or("This weapon has no uniquely identified base kit.")?;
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
        && !presets(w, kit, slot).any(|p| p.id == id)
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
            base_kit(weapon).ok_or(LAYOUT)?,
            donor.owner,
            std::slice::from_ref(observed),
            &mut saved,
        );
    }
    if plan_with_saved(weapon, change.slot, change.to, &saved)? != change {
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
    let actual = rows_for(w, base_kit(w).ok_or(LAYOUT)?, change.slot)?;
    if actual.iter().find(|c| c.equipped).map(|c| c.id) != change.to {
        return Err("Appearance failed read-back.".into());
    }
    *save = next;
    Ok(())
}

#[derive(Default)]
pub(in crate::armory) struct Materials {
    pending: Option<(MaterialChange, String)>,
    selected_channel: Option<u32>,
    query: String,
    scroll_to_review: bool,
}
impl Materials {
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
            ui.horizontal_wrapped(|ui| {
                if ui
                    .add_enabled(
                        !blocked,
                        crate::studio_ui::primary("Apply appearance to draft"),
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
        let Some(kit) = base_kit(w) else {
            ui.weak("A recorded base kit is required for metal and camouflage.");
            return None;
        };
        let mut saved = SavedChoices::new();
        if let Ok(instances) = &view.instances {
            saved_choices(w, kit, view.owner, instances, &mut saved);
        }
        saved_choices(
            w,
            kit,
            1 - view.owner,
            &view.other_character_guns,
            &mut saved,
        );
        ui.weak(if kit.installed() {
            "Applies to the active base kit."
        } else {
            "Edits the stored base kit. Its appearance is visible when that kit is active."
        });
        ui.add(
            egui::TextEdit::singleline(&mut self.query)
                .desired_width(ui.available_width().min(340.))
                .hint_text("Filter finishes by name…"),
        );
        for slot in [METAL, CAMO] {
            crate::studio_ui::surface(11).show(ui, |ui| {
                ui.set_min_width(ui.available_width());
                ui.strong(channel(slot));
                self.show_options(ui, w, kit, slot, &saved, pending);
            });
        }
        let mut channels: Vec<_> = surfaces()
            .slots
            .iter()
            .filter(|(slot, definition)| {
                let has_preset = presets(w, kit, **slot).next().is_some();
                let owned = w
                    .components
                    .iter()
                    .filter(|c| c.parent == kit.guid && c.slot == **slot);
                if definition.kind == SurfaceKind::Construction {
                    has_preset && owned.into_iter().any(|c| c.equipped)
                } else {
                    has_preset || owned.count() > 0 || saved.keys().any(|(s, _)| s == *slot)
                }
            })
            .map(|(&slot, _)| slot)
            .collect();
        if !channels.is_empty() {
            channels.sort_by_key(|slot| (channel(*slot), *slot));
            let mut slot = self
                .selected_channel
                .filter(|s| channels.contains(s))
                .unwrap_or(channels[0]);
            ui.separator();
            ui.strong("Coatings, colors & part materials");
            ui.horizontal_wrapped(|ui| {
                ui.label("Change");
                egui::ComboBox::from_id_salt(("weapon_surface", w.guid))
                    .width((ui.available_width() - 24.).clamp(90., 250.))
                    .truncate()
                    .selected_text(channel(slot))
                    .show_ui(ui, |ui| {
                        for id in channels {
                            ui.selectable_value(&mut slot, id, channel(id));
                        }
                    });
            });
            self.selected_channel = Some(slot);
            match surfaces().slots[&slot].kind {
                SurfaceKind::Construction => {
                    ui.weak("Replaces the fitted part. Its shape may also change.");
                }
                _ => {
                    ui.weak("The save stores these channels separately. Their exact areas on the model are unverified.");
                }
            }
            self.show_options(ui, w, kit, slot, &saved, pending);
        }
        None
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
        ui.label(format!("Current · {current}"));
        let mut choices: BTreeMap<u32, String> = presets(w, kit, slot)
            .map(|p| (p.id, p.label.clone()))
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
        sorted.sort_by(|a, b| a.1.cmp(&b.1).then(a.0.cmp(&b.0)));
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
        let mut found = false;
        ui.horizontal_wrapped(|ui| {
            let can_clear = !surfaces()
                .slots
                .get(&slot)
                .is_some_and(|s| s.kind == SurfaceKind::Construction);
            for (id, label) in can_clear
                .then(|| (None, "Base appearance".to_owned()))
                .into_iter()
                .chain(sorted.into_iter().map(|(id, l)| (Some(id), l)))
            {
                let label = match id {
                    Some(id) if collisions.contains(&label) => format!("{label} · {id:08X}"),
                    _ => label,
                };
                if !terms.is_empty()
                    && !terms.iter().all(|word| label.to_lowercase().contains(word))
                {
                    continue;
                }
                found = true;
                let button = egui::Button::new(&label).wrap().selected(existing == id);
                let response = ui.add_enabled(!pending && existing != id, button);
                let response = if let Some(id) = id {
                    response.on_hover_text(format!("Item {id:08X} · slot {slot:08X}"))
                } else {
                    response
                };
                if response.clicked()
                    && let Ok(change) = plan_with_saved(w, slot, id, saved)
                {
                    let note = if id.is_some() && change.owned.is_none() {
                        " Adds the preset to this kit."
                    } else {
                        ""
                    };
                    self.pending = Some((
                        change,
                        format!(
                            "{} · {}\n{current} → {label}.{note}",
                            name(w.id),
                            channel(slot)
                        ),
                    ));
                    self.scroll_to_review = true;
                }
            }
        });
        if !found {
            ui.weak("No finishes match the filter.");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::session::{Draft, Source};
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
        click(&ctx, &mut panel, &mut s, "Extra Dark");
        assert!(panel.has_pending());
        assert_eq!(s.bytes(), before);
        click(&ctx, &mut panel, &mut s, "Discard selection");
        assert!(!panel.has_pending());
        assert_eq!(s.bytes(), before);
        click(&ctx, &mut panel, &mut s, "Extra Dark");
        click(&ctx, &mut panel, &mut s, "Apply appearance to draft");
        assert!(!panel.has_pending());
        assert_ne!(s.bytes(), before);
        let w = view(&s, 1);
        let gun = w.iter().find(|w| w.guid == first).unwrap();
        let metal = rows_for(gun, base_kit(gun).unwrap(), METAL).unwrap();
        assert_eq!(metal.iter().find(|c| c.equipped).unwrap().id, METAL_ID);
        let before_grip = s.clone();
        click(&ctx, &mut panel, &mut s, "Coating channel 1");
        click(&ctx, &mut panel, &mut s, "Pistol grip");
        click(&ctx, &mut panel, &mut s, "Standard Wood");
        assert!(panel.has_pending());
        assert_eq!(before_grip.bytes(), s.bytes());
        click(&ctx, &mut panel, &mut s, "Apply appearance to draft");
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


}
