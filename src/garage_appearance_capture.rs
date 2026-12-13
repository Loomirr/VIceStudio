//! Replay a user-identified appearance change from two saves of the same vehicle.
use super::*;
use serde::{Deserialize, Serialize};
use std::{
    io::{Read, Write},
    path::Path,
};

pub(super) const TINT: &str = "manufacturer_window_tints";
const COLOR: &str = "manufacturer_paint";
const FINISH: &str = "manufacturer_paint_type";
const RESPRAY: &str = "paynspray_paint";
const CHASSIS: &str = "respray_chs_frame";
const SLOTS: [&str; 6] = [TINT, COLOR, FINISH, RESPRAY, CHASSIS, ROOF_COLOR_SLOT];
const CONTROL: &str = "The comparison must contain the same supported vehicle and placement.";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum PackedSetting {
    Tint,
    Color,
    Finish,
    Respray,
    PayNSpray,
    Chassis,
    Roof,
}
impl PackedSetting {
    pub(super) const ALL: [Self; 7] = [
        Self::Tint,
        Self::Color,
        Self::Finish,
        Self::Respray,
        Self::PayNSpray,
        Self::Chassis,
        Self::Roof,
    ];
    pub(super) fn label(self) -> &'static str {
        match self {
            Self::Tint => "window tint",
            Self::Color => "body color",
            Self::Finish => "paint finish",
            Self::Respray => "body color and paint finish",
            Self::PayNSpray => "Pay ’n’ Spray color",
            Self::Chassis => "chassis paint",
            Self::Roof => "roof color",
        }
    }

    fn slots(self) -> &'static [&'static str] {
        match self {
            Self::Tint => &[TINT],
            Self::Color => &[COLOR],
            Self::Finish => &[FINISH],
            Self::Respray => &[COLOR, FINISH],
            Self::PayNSpray => &[RESPRAY],
            Self::Chassis => &[CHASSIS],
            Self::Roof => &[ROOF_COLOR_SLOT],
        }
    }

    fn permits_paint_change(self, before: &[u32], after: &[u32]) -> bool {
        if self != Self::Tint && !tint::preserved(before, after) {
            return false;
        }
        paint::preserves_fields(
            before,
            after,
            matches!(self, Self::Color | Self::Respray | Self::PayNSpray),
            matches!(self, Self::Finish | Self::Respray | Self::PayNSpray),
        )
    }
}

struct Selection {
    slot: u32,
    old_item: Option<(u64, u32)>,
    new_item: Option<u32>,
}

impl Selection {
    fn apply(&self, saved: &mut Save, vehicle: u64) -> Result<(), String> {
        let inv = Inventory::parse(saved)?;
        let mut rows = inv
            .rows
            .values()
            .filter(|row| row.parent == vehicle && row.slot == self.slot);
        let current = rows.next();
        if rows.next().is_some()
            || current.map(|row| (row.guid, row.item)) != self.old_item
            || current.is_some_and(|row| row.list != 0 || inv.parent_ids.contains(&row.guid))
        {
            return Err("An appearance item changed or has attached inventory.".into());
        }
        match (current, self.new_item) {
            (Some(row), Some(item)) => saved.patch_section(
                INV,
                &[(
                    &format!("{INVENTORIES}/0/{}/{ITEM}/$data/{}", LISTS[0], row.pos),
                    json!(item),
                )],
            ),
            (Some(row), None) => body::remove_part(saved, &inv, row),
            (None, Some(item)) => inv.add_part(saved, vehicle, self.slot, item),
            (None, None) => Err("There is no appearance change to apply.".into()),
        }
    }

    fn persisted(&self, inv: &Inventory, vehicle: u64) -> bool {
        let mut rows = inv
            .rows
            .values()
            .filter(|row| row.parent == vehicle && row.slot == self.slot);
        rows.next().map(|row| row.item) == self.new_item && rows.next().is_none()
    }
}

pub(super) struct Capture {
    vehicle: u64,
    model: u32,
    key: u32,
    serial: u32,
    storage: Option<&'static str>,
    placement: BTreeMap<String, Value>,
    selections: Vec<Selection>,
    pub(super) label: &'static str,
    before: Vec<u8>,
    after: Vec<u8>,
    after_words: Vec<u32>,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Preset {
    version: u32,
    model: u32,
    setting: PackedSetting,
    before_words: Vec<u32>,
    after_words: Vec<u32>,
    inventory: Vec<PresetItem>,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct PresetItem {
    mount: u32,
    before: Option<u32>,
    after: Option<u32>,
}

impl Preset {
    const MAX_BYTES: u64 = 2 * 1024 * 1024;

    pub(super) fn read(path: &Path) -> Result<Self, String> {
        let file = std::fs::File::open(path).map_err(|e| e.to_string())?;
        if !file.metadata().map_err(|e| e.to_string())?.is_file() {
            return Err("Choose a regular appearance preset file.".into());
        }
        let mut bytes = Vec::new();
        file.take(Self::MAX_BYTES + 1)
            .read_to_end(&mut bytes)
            .map_err(|e| e.to_string())?;
        if bytes.len() as u64 > Self::MAX_BYTES {
            return Err("The appearance preset is too large.".into());
        }
        serde_json::from_slice(&bytes).map_err(|e| format!("Invalid VIce appearance preset · {e}"))
    }

    pub(super) fn write_file(&self, path: &Path) -> Result<(), String> {
        let bytes = serde_json::to_vec_pretty(self).map_err(|e| e.to_string())?;
        let dir = path
            .parent()
            .ok_or("Choose an appearance preset destination.")?;
        let mut file = tempfile::NamedTempFile::new_in(dir).map_err(|e| e.to_string())?;
        file.write_all(&bytes)
            .and_then(|()| file.as_file().sync_all())
            .map_err(|e| e.to_string())?;
        file.persist_noclobber(path)
            .map_err(|e| e.error.to_string())?;
        Ok(())
    }

    pub(super) fn for_vehicle(&self, view: &Vehicle, record: &Record) -> Result<Capture, String> {
        if self.version != 1 || self.before_words.len() > 65535 || self.after_words.len() > 65535 {
            return Err("Unsupported appearance preset format.".into());
        }
        if view.model != Some(self.model) || record.words() != self.before_words {
            return Err(
                "This vehicle does not match the preset’s model and starting parts.".into(),
            );
        }
        if self.inventory.is_empty() && self.before_words == self.after_words {
            return Err("The preset has no changes.".into());
        }
        if !view.appearance_editable() || view.raw.as_deref() != Some(record.raw.as_slice()) {
            return Err(CONTROL.into());
        }
        let (_, name) = model_identity(view).ok_or(CONTROL)?;
        let allowed: Vec<_> = self
            .setting
            .slots()
            .iter()
            .map(|&suffix| {
                (
                    game_hash(&format!("slotid_vmod_{name}_base_{suffix}")),
                    suffix,
                )
            })
            .collect();
        let mut entries = Vec::new();
        if !self.inventory.is_empty() && self.inventory.len() != allowed.len() {
            return Err("The preset has the wrong inventory slots for its setting.".into());
        }
        for (item, &(mount, suffix)) in self.inventory.iter().zip(&allowed) {
            if item.mount != mount || item.before == item.after {
                return Err("The preset has an invalid appearance inventory change.".into());
            }
            let current = captured_item(view, mount, suffix)?;
            if current.map(|(_, id)| id) != item.before {
                return Err("This vehicle does not match the preset’s starting appearance.".into());
            }
            entries.push(Selection {
                slot: mount,
                old_item: current,
                new_item: item.after,
            });
        }
        let mut roof = None;
        if self.setting == PackedSetting::Roof {
            if let Some(entry) = self.inventory.first() {
                if roof_count(&self.before_words, entry.before)
                    && roof_count(&self.after_words, entry.after)
                {
                    roof = Some([ROOF_BLACK_WORD; 2]);
                }
            } else if captured_item(view, allowed[0].0, ROOF_COLOR_SLOT)?.is_none() {
                roof = paint::roof_switch(self.model, &self.before_words, &self.after_words);
            }
        }
        if !preserves_known_parts(self.model, &self.before_words, &self.after_words, roof) {
            return Err("The preset changes a known body part or upgrade.".into());
        }
        if !self
            .setting
            .permits_paint_change(&self.before_words, &self.after_words)
        {
            return Err(
                "The preset changes a named paint field outside its selected setting.".into(),
            );
        }
        let mut after = record.clone();
        after.set_words(&self.after_words)?;
        Ok(Capture {
            vehicle: view.guid,
            model: self.model,
            key: view.key,
            serial: view.serial,
            storage: view.storage(),
            placement: view.fields.clone(),
            selections: entries,
            label: self.setting.label(),
            before: record.raw.clone(),
            after: after.raw,
            after_words: self.after_words.clone(),
        })
    }
}

impl Capture {
    pub(super) fn differs(left: &Vehicle, right: &Vehicle) -> bool {
        SLOTS
            .iter()
            .any(|&slot| left.appearance.get(slot) != right.appearance.get(slot))
    }

    pub(super) fn from_pair(
        left: &Vehicle,
        right: &Vehicle,
        right_inventory: &Inventory,
    ) -> Result<Self, &'static str> {
        let (Some(model), Some(a), Some(b)) = (left.model, &left.raw, &right.raw) else {
            return Err(CONTROL);
        };
        if left.guid != right.guid
            || Some(model) != right.model
            || left.key != right.key
            || left.serial != right.serial
            || left.fields != right.fields
            || !left.appearance_editable()
            || !right.appearance_editable()
            || left.storage() != right.storage()
        {
            return Err(CONTROL);
        }
        let (_, name) = model_identity(left).ok_or(CONTROL)?;
        let mut selections = Vec::new();
        let mut changed = Vec::new();
        for suffix in SLOTS {
            if left.appearance.get(suffix) == right.appearance.get(suffix) {
                continue;
            }
            let slot = game_hash(&format!("slotid_vmod_{name}_base_{suffix}"));
            let old_item = captured_item(left, slot, suffix)?;
            let donor = captured_item(right, slot, suffix)?;
            if donor.is_some_and(|(guid, _)| right_inventory.parent_ids.contains(&guid)) {
                return Err("An appearance item has attached inventory.");
            }
            changed.push(suffix);
            selections.push(Selection {
                slot,
                old_item,
                new_item: donor.map(|(_, item)| item),
            });
        }
        let mut roof = None;
        if changed.as_slice() == [ROOF_COLOR_SLOT]
            && roof_count(&left.words, selections[0].old_item.map(|(_, item)| item))
            && roof_count(&right.words, selections[0].new_item)
        {
            roof = Some([ROOF_BLACK_WORD; 2]);
        } else if changed.is_empty() && left.appearance[ROOF_COLOR_SLOT].is_empty() {
            roof = paint::roof_switch(model, &left.words, &right.words);
        }
        let label = match changed.as_slice() {
            [TINT] => PackedSetting::Tint.label(),
            [COLOR] => PackedSetting::Color.label(),
            [FINISH] => PackedSetting::Finish.label(),
            [COLOR, FINISH] => PackedSetting::Respray.label(),
            [RESPRAY] => PackedSetting::PayNSpray.label(),
            [CHASSIS] => PackedSetting::Chassis.label(),
            [ROOF_COLOR_SLOT] => PackedSetting::Roof.label(),
            [] if roof.is_some() => PackedSetting::Roof.label(),
            [] if left.words != right.words => "packed appearance",
            [] => {
                return Err("The two saves have the same appearance selections.");
            }
            _ => {
                return Err(
                    "Compare one appearance setting at a time, or use one body respray that changes both color and finish.",
                );
            }
        };
        let old_count = selections
            .iter()
            .filter(|edit| edit.old_item.is_some())
            .count();
        let new_count = selections
            .iter()
            .filter(|edit| edit.new_item.is_some())
            .count();
        if left.items.len() - old_count != right.items.len() - new_count
            || left.items.iter().any(|(guid, row)| {
                !selections.iter().any(|edit| edit.slot == row.slot)
                    && right.items.get(guid).is_none_or(|other| {
                        other.slot != row.slot
                            || other.item != row.item
                            || other.fields.len() != row.fields.len()
                            || row.fields.iter().any(|(field, value)| {
                                field != PARENT && other.fields.get(field) != Some(value)
                            })
                    })
            })
        {
            return Err("Other vehicle equipment differs between the two saves.");
        }
        if a[4..30] != b[4..30]
            || a[34..38] != b[34..38]
            || a[42 + 4 * left.words.len()..] != b[42 + 4 * right.words.len()..]
        {
            return Err("The plate or another packed vehicle block differs between the two saves.");
        }

        if !preserves_known_parts(model, &left.words, &right.words, roof) {
            return Err("A known body part or upgrade differs between the two saves.");
        }
        if PackedSetting::ALL
            .iter()
            .find(|setting| setting.label() == label)
            .is_some_and(|setting| !setting.permits_paint_change(&left.words, &right.words))
        {
            return Err("A named paint field outside the selected setting also changed.");
        }
        Ok(Self {
            vehicle: left.guid,
            model,
            key: left.key,
            serial: left.serial,
            storage: left.storage(),
            placement: left.fields.clone(),
            selections,
            label,
            before: a.clone(),
            after: b.clone(),
            after_words: right.words.clone(),
        })
    }

    pub(super) fn needs_setting(&self) -> bool {
        self.label == "packed appearance"
    }

    fn before_words(&self) -> Option<Vec<u32>> {
        let count = word(&self.before, 38)? as usize;
        (0..count).map(|i| word(&self.before, 42 + 4 * i)).collect()
    }

    pub(super) fn supports_setting(&self, setting: PackedSetting) -> bool {
        self.before_words()
            .is_some_and(|before| setting.permits_paint_change(&before, &self.after_words))
    }

    pub(super) fn preset(&self, selected: Option<PackedSetting>) -> Option<Preset> {
        let setting = if self.needs_setting() {
            selected?
        } else {
            PackedSetting::ALL
                .into_iter()
                .find(|setting| setting.label() == self.label)?
        };
        if !self.supports_setting(setting) {
            return None;
        }
        let before_words = self.before_words()?;
        Some(Preset {
            version: 1,
            model: self.model,
            setting,
            before_words,
            after_words: self.after_words.clone(),
            inventory: self
                .selections
                .iter()
                .map(|entry| PresetItem {
                    mount: entry.slot,
                    before: entry.old_item.map(|(_, item)| item),
                    after: entry.new_item,
                })
                .collect(),
        })
    }

    pub(super) fn write(&self, save: &mut Save) -> Result<(), String> {
        let (inventory, cars) = garage(save)?;
        let overview = Overview::read(save, &inventory, &cars)?;
        let record = overview
            .car(self.vehicle)
            .filter(|vehicle| self.matches_vehicle(vehicle, &self.before))
            .and_then(|vehicle| vehicle.appearance_record(&cars))
            .ok_or("The saved vehicle or its placement changed. Compare the saves again.")?;
        let mut staged = save.clone();
        for edit in &self.selections {
            edit.apply(&mut staged, self.vehicle)?;
        }
        if self.before != self.after {
            let mut edited = record.clone();
            edited.set_words(&self.after_words)?;
            if edited.raw != self.after {
                return Err("The packed change could not be reproduced exactly.".into());
            }
            edited.write(&mut staged)?;
            verify_vehicle_section(save, &staged, record, &edited)?;
        }
        let (after_inv, after_cars) = garage(&staged)?;
        let after = Overview::read(&staged, &after_inv, &after_cars)?;
        if after
            .car(self.vehicle)
            .is_none_or(|car| !self.matches_vehicle(car, &self.after))
            || self
                .selections
                .iter()
                .any(|edit| !edit.persisted(&after_inv, self.vehicle))
            || save.section_bodies().any(|(id, before)| {
                (id != VEH || self.before == self.after)
                    && (id != INV || self.selections.is_empty())
                    && staged.section_bytes(id) != Some(before)
            })
        {
            return Err("The saved appearance change failed read-back verification.".into());
        }
        *save = staged;
        Ok(())
    }

    fn matches_vehicle(&self, vehicle: &Vehicle, raw: &[u8]) -> bool {
        vehicle.appearance_editable()
            && vehicle.model == Some(self.model)
            && vehicle.key == self.key
            && vehicle.serial == self.serial
            && vehicle.storage() == self.storage
            && vehicle.fields == self.placement
            && vehicle.raw.as_deref() == Some(raw)
    }
}

fn roof_count(words: &[u32], item: Option<u32>) -> bool {
    words
        .iter()
        .filter(|&&word| word == ROOF_BLACK_WORD)
        .count()
        == usize::from(item == Some(ROOF_BLACK_ITEM))
}

fn preserves_known_parts(
    model: u32,
    before: &[u32],
    after: &[u32],
    roof: Option<[u32; 2]>,
) -> bool {
    let known = |&&word: &&u32| {
        if roof.is_some_and(|allowed| allowed.contains(&word)) {
            return false;
        }
        is_fixed_plate_id(word)
            || tracker::word_label(word).is_some()
            || body::definitions(model)
                .iter()
                .any(|d| d.accepts_saved(word))
            || UPGRADES.iter().any(|&(_, _, _, part)| part == word)
            || body::word_name(word).is_some()
            || paint::roof_name(word).is_some()
            || paint::trim_name(word).is_some()
            || colorways::label(word).is_some()
            || word == paint::CHASSIS_PAINT_WORD
            || crate::garage::mounts::record_word_name(word).is_some()
    };
    before.iter().filter(known).eq(after.iter().filter(known))
}

fn tint_mount(name: &str) -> u32 {
    game_hash(&format!("slotid_vmod_{name}_base_{TINT}"))
}

pub(super) fn write_tint(
    save: &mut Save,
    view: &Vehicle,
    words: Vec<u32>,
    sync: Option<u32>,
) -> Result<(), String> {
    let (inv, cars) = garage(save)?;
    let overview = Overview::read(save, &inv, &cars)?;
    let car = overview
        .car(view.guid)
        .filter(|v| {
            v.raw == view.raw
                && v.key == view.key
                && v.serial == view.serial
                && v.storage() == view.storage()
                && v.fields == view.fields
                && v.items == view.items
                && v.model == view.model
        })
        .ok_or("Vehicle data changed. Reopen the garage.")?;
    let (model, name) = model_identity(car).ok_or(CONTROL)?;
    let record = car.appearance_record(&cars).ok_or(CONTROL)?;
    let mut inventory = vec![];
    if let Some(item) = sync {
        let mount = tint_mount(name);
        let before = captured_item(car, mount, TINT)?.map(|(_, item)| item);
        if before.is_some_and(|id| shop::find(TINT, id).is_none())
            || shop::find(TINT, item).is_none()
        {
            return Err("Unknown tint selection. Keep the shop row unchanged.".into());
        }
        if before != Some(item) {
            inventory.push(PresetItem {
                mount,
                before,
                after: Some(item),
            });
        }
    }
    let preset = Preset {
        version: 1,
        model,
        setting: PackedSetting::Tint,
        before_words: car.words.clone(),
        after_words: words,
        inventory,
    };
    preset.for_vehicle(car, record)?.write(save)
}

pub(super) fn tint_options(view: &Vehicle, overview: &Overview) -> BTreeMap<u32, &'static str> {
    let Some((model, name)) = model_identity(view) else {
        return BTreeMap::new();
    };
    let mount = tint_mount(name);
    let mut options: BTreeMap<_, _> = stock::mounted_recipe_items(model, mount).collect();
    // Observed in the exact model-specific item slot of a readable PS5 save.
    // Only the item and model identifiers are kept. These are still visual probes.
    let recorded = match name {
        "bison1800" | "sultan" => Some(0xe056c07b),
        "elegy" => Some(0x052b49fc),
        "emerus" => Some(0x863bcb88),
        "thrax" => Some(0xcc268890),
        _ => None,
    };
    if let Some(item) = recorded {
        options.entry(item).or_insert("Recorded in a story save");
    }
    for vehicle in &overview.vehicles {
        if vehicle.model == Some(model)
            && vehicle.guid != view.guid
            && let Ok(Some((_, item))) = captured_item(vehicle, mount, TINT)
        {
            options.entry(item).or_insert("Same model in this save");
        }
    }
    for p in crate::respray_catalog::products()
        .iter()
        .filter(|p| p.slot == TINT)
    {
        options.entry(p.id).or_insert("Shop catalogue");
    }
    options
}

fn model_identity(view: &Vehicle) -> Option<(u32, &'static str)> {
    let id = view.model?;
    models().values().find(|(model, _)| *model == id).copied()
}

pub(super) fn edit_inventory_tint(
    save: &mut Save,
    viewed: &Vehicle,
    item: Option<u32>,
) -> Result<(), String> {
    edit_selection(save, viewed, TINT, item)
}

// Only called on the private wheel mix after checking that its packed layers
// no longer match this recognized purchase. Never delete a wheel or part row.
pub(super) fn clear_rim_purchase(
    save: &mut Save, car: &Vehicle, suffix: &str, expected: u32
) -> Result<u64, String> {
    if !matches!(suffix, colorways::RIM | colorways::FINISH)
        || colorways::item_label(suffix, expected).is_none() {
        return Err(CONTROL.into());
    }
    let (_, name) = model_identity(car).ok_or(CONTROL)?;
    let slot = game_hash(&format!("slotid_vmod_{name}_base_{suffix}"));
    let (id, item) = captured_item(car, slot, suffix)?.ok_or(CONTROL)?;
    if item != expected { return Err(CONTROL.into()); }
    let edit = Selection { slot, old_item: Some((id, item)), new_item: None };
    edit.apply(save, car.guid)?;
    if !edit.persisted(&Inventory::parse(save)?, car.guid) {
        return Err(CONTROL.into());
    }
    Ok(id)
}

pub(super) fn edit_selection(
    save: &mut Save,
    viewed: &Vehicle,
    suffix: &str,
    item: Option<u32>,
) -> Result<(), String> {
    let (inv, parked) = garage(save)?;
    let latest = Overview::read(save, &inv, &parked)?;
    let current = latest
        .car(viewed.guid)
        .filter(|car| {
            car.appearance_editable()
                && car.raw == viewed.raw
                && car.key == viewed.key
                && car.serial == viewed.serial
                && car.model == viewed.model
                && car.fields == viewed.fields
                && car.appearance.get(suffix) == viewed.appearance.get(suffix)
                && car.storage() == viewed.storage()
        })
        .ok_or("The vehicle placement or shop selection changed. Reopen the Garage.")?;
    let (_, name) =
        model_identity(current).ok_or("The saved tint mount for this model is unknown.")?;
    let mount = game_hash(&format!("slotid_vmod_{name}_base_{suffix}"));
    let old_item = captured_item(current, mount, suffix)?;
    if item == old_item.map(|(_, previous)| previous) {
        return Err("The shop entry already matches this choice.".into());
    }
    let preset=matches!(suffix,colorways::RIM|colorways::CABIN|colorways::FINISH);
    if !(matches!(suffix, TINT | COLOR | FINISH | RESPRAY) || preset)
        || (preset && old_item.is_none_or(|(_,id)| colorways::item_label(suffix,id).is_none()))
        || (suffix != TINT && item.is_none())
        || item.is_some_and(|id| {
            crate::respray_catalog::find(suffix, id).is_none()
                && colorways::item_label(suffix,id).is_none()
                && !(suffix == TINT && tint_options(current, &latest).contains_key(&id))
        })
    {
        return Err("No catalogued selection for this mount.".into());
    }
    let edit = Selection {
        slot: mount,
        old_item,
        new_item: item,
    };
    let mut staged = save.clone();
    edit.apply(&mut staged, viewed.guid)?;
    let after = Inventory::parse(&staged)?;
    if !edit.persisted(&after, viewed.guid) || staged.section_bytes(VEH) != save.section_bytes(VEH)
    {
        return Err("The shop inventory edit failed read-back verification.".into());
    }
    *save = staged;
    Ok(())
}

// Called only on the private staged copy after verifying the old vehicle.
// Keep the old manufacturer purchases when applying a Pay 'n' Spray coat.
pub(super) fn set_body_purchases(save:&mut Save, view:&Vehicle, items:[Option<u32>;3])->Result<(),String>{
    let (_,name)=model_identity(view).ok_or(CONTROL)?;
    for (suffix,new_item) in [COLOR,FINISH,RESPRAY].into_iter().zip(items){
        let slot=game_hash(&format!("slotid_vmod_{name}_base_{suffix}"));
        let old_item=captured_item(view,slot,suffix)?;
        if old_item.map(|(_,id)|id)==new_item{continue;}
        if old_item.is_some_and(|(_,id)|shop::find(suffix,id).is_none())
            || new_item.is_some_and(|id|shop::find(suffix,id).is_none()){
            return Err("Unknown body shop entry.".into());
        }
        let edit=Selection{slot,old_item,new_item};
        edit.apply(save,view.guid)?;
        if !edit.persisted(&Inventory::parse(save)?,view.guid){
            return Err("The paint purchase did not survive read-back.".into());
        }
    }
    Ok(())
}

pub(in crate::garage) fn sync_paint(
    save: &mut Save,
    vehicle: u64,
    name: &str,
    suffix: &str,
    item: u32,
    create_missing: bool,
) -> Result<(), String> {
    if !matches!(suffix, COLOR | FINISH) || shop::find(suffix, item).is_none() {
        return Err("Unknown body paint mount or item.".into());
    }
    let slot = game_hash(&format!("slotid_vmod_{name}_base_{suffix}"));
    let inv = Inventory::parse(save)?;
    let mut rows = inv
        .rows
        .values()
        .filter(|r| r.parent == vehicle && r.slot == slot);
    let row = rows.next();
    if rows.next().is_some() {
        return Err("Multiple paint entries occupy this mount.".into());
    }
    if row.is_none() && !create_missing {
        return Ok(());
    }
    if row.is_some_and(|r| shop::find(suffix, r.item).is_none()) {
        return Err("Unknown shop entry. Uncheck shop sync to keep it.".into());
    }
    let edit = Selection {
        slot,
        old_item: row.map(|r| (r.guid, r.item)),
        new_item: Some(item),
    };
    edit.apply(save, vehicle)?;
    if !edit.persisted(&Inventory::parse(save)?, vehicle) {
        return Err("Shop selection failed read-back.".into());
    }
    Ok(())
}

pub(super) fn captured_item(
    car: &Vehicle,
    slot: u32,
    suffix: &str,
) -> Result<Option<(u64, u32)>, &'static str> {
    let mut rows = car.items.iter().filter(|(_, row)| row.slot == slot);
    let Some((&guid, row)) = rows.next() else {
        return Ok(None);
    };
    if rows.next().is_some()
        || row.fields.len() != 6
        || row.fields.get(QTY).and_then(Value::as_u64) != Some(1)
        || row.fields.get(FLAG).and_then(Value::as_bool) != Some(false)
        || !car
            .appearance
            .get(suffix)
            .is_some_and(|items| items.as_slice() == [row.item])
    {
        return Err("An appearance inventory slot has an unsupported layout.");
    }
    Ok(Some((guid, row.item)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        package::Package,
        session::{Draft, Source},
    };
    use std::io::{Cursor, Write};

    fn view(save: &Save) -> (Inventory, Overview, u64, String) {
        let (inventory, cars) = garage(save).unwrap();
        let overview = Overview::read(save, &inventory, &cars).unwrap();
        (inventory, overview, cars[0].guid, cars[0].name.to_string())
    }

    #[test]
    fn replays_a_captured_tint_in_a_draft_and_preserves_other_payloads() {
        let mut fixture = zip::ZipArchive::new(Cursor::new(include_bytes!(
            "../fixtures/two-slot-outfits.zip"
        )))
        .unwrap();
        let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
        for i in 0..fixture.len() {
            let member = fixture.by_index(i).unwrap();
            if member.name() == "slots/SARC0000/SARC0000" {
                zip.start_file(member.name(), zip::write::SimpleFileOptions::default())
                    .unwrap();
                zip.write_all(include_bytes!("../fixtures/garage-story.jsav"))
                    .unwrap();
            } else {
                zip.raw_copy_file(member).unwrap();
            }
        }
        let source = Source::sample("tint-replay", &zip.finish().unwrap().into_inner()).unwrap();
        let index = |p: &Package, name: &str| p.slots.iter().position(|s| s.name == name).unwrap();
        let sibling = source
            .package
            .read_slot(index(&source.package, "SARC0001"))
            .unwrap();
        let mut draft = Draft::load(&source, index(&source.package, "SARC0000")).unwrap();
        let original = draft.save.bytes();
        let (before, left, guid, name) = view(&draft.save);
        let tint_slot = game_hash(&format!("slotid_vmod_{name}_base_{TINT}"));
        let mut comparison = draft.save.clone();

        // A synthetic split representation exercises the same code paths as a
        // capture with both a shop item and a newly observed packed tint word.
        before
            .add_part(&mut comparison, guid, tint_slot, 0x11112222)
            .unwrap();
        let (_, cars) = garage(&comparison).unwrap();
        let mut record = cars[0].record.clone();
        let comparison_word = 0x33334444;
        record.install(comparison_word).unwrap();
        record.write(&mut comparison).unwrap();
        let (after, right, _, _) = view(&comparison);
        let replay =
            Capture::from_pair(left.car(guid).unwrap(), right.car(guid).unwrap(), &after).unwrap();
        replay.write(&mut draft.save).unwrap();
        assert!(draft.save.bytes() == comparison.bytes());
        assert!(replay.write(&mut draft.save).is_err());

        draft.changed();
        let temp = tempfile::tempdir().unwrap();
        let output = temp.path().join("replayed.zip");
        draft.export(&source, output.clone()).unwrap();
        let package = Package::open(&output).unwrap();
        assert!(package.read_slot(index(&package, "SARC0000")).unwrap() == comparison.bytes());
        assert!(package.read_slot(index(&package, "SARC0001")).unwrap() == sibling);
        draft.undo().unwrap();
        assert!(draft.save.bytes() == original);

        let restore =
            Capture::from_pair(right.car(guid).unwrap(), left.car(guid).unwrap(), &before).unwrap();
        restore.write(&mut comparison).unwrap();
        let baseline = Save::load(&original).unwrap();
        assert_eq!(
            comparison.section_json(INV).unwrap(),
            baseline.section_json(INV).unwrap()
        );
        assert_eq!(
            comparison.section_json(VEH).unwrap(),
            baseline.section_json(VEH).unwrap()
        );
        assert_eq!(
            comparison.section_bytes(0x0635cbd9),
            baseline.section_bytes(0x0635cbd9)
        );
    }

    #[test]
    fn a_saved_respray_preset_preserves_the_target_plate_and_tint() {
        let baseline = Save::load(include_bytes!("../fixtures/garage-story.jsav")).unwrap();
        let (inv, before, guid, name) = view(&baseline);
        let mut painted = baseline.clone();
        for (slot, item) in [(COLOR, 0x11112222), (FINISH, 0x22223333)] {
            let mount = game_hash(&format!("slotid_vmod_{name}_base_{slot}"));
            Inventory::parse(&painted)
                .unwrap()
                .add_part(&mut painted, guid, mount, item)
                .unwrap();
        }
        let (_, cars) = garage(&painted).unwrap();
        let mut record = cars[0].record.clone();
        record.install(0x33334444).unwrap();
        record.write(&mut painted).unwrap();
        let (donor_inv, after, _, _) = view(&painted);
        let capture = Capture::from_pair(
            before.car(guid).unwrap(),
            after.car(guid).unwrap(),
            &donor_inv,
        )
        .unwrap();

        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join("body-appearance.json");
        capture.preset(None).unwrap().write_file(&path).unwrap();
        let mut preset = Preset::read(&path).unwrap();
        assert_eq!(preset.setting, PackedSetting::Respray);
        let mut target = baseline.clone();
        let tint_mount = game_hash(&format!("slotid_vmod_{name}_base_{TINT}"));
        inv.add_part(&mut target, guid, tint_mount, 0x44445555)
            .unwrap();
        let (_, cars) = garage(&target).unwrap();
        apply(&mut target, &cars[0], Change::Plate("VC1 061")).unwrap();
        let source = Source::sample("appearance-preset-target", &target.bytes()).unwrap();
        let mut draft = Draft::load(&source, 0).unwrap();
        let (inv, cars) = garage(&draft.save).unwrap();
        let overview = Overview::read(&draft.save, &inv, &cars).unwrap();
        let build = |preset: &Preset, car: &Car| {
            preset.for_vehicle(overview.car(car.guid).unwrap(), &car.record)
        };
        assert!(build(&preset, &cars[1]).is_err());
        let valid_mount = preset.inventory[0].mount;
        preset.inventory[0].mount = tint_mount;
        assert!(build(&preset, &cars[0]).is_err());
        preset.inventory[0].mount = valid_mount;
        build(&preset, &cars[0])
            .unwrap()
            .write(&mut draft.save)
            .unwrap();
        draft.changed();
        let path = temp.path().join("replayed-respray.jsav");
        draft.export(&source, path.clone()).unwrap();
        let payload = Package::open(&path).unwrap().read_slot(0).unwrap();
        let reopened = Save::load(&payload).unwrap();
        let (inv, cars_after) = garage(&reopened).unwrap();
        let read_back = Overview::read(&reopened, &inv, &cars_after).unwrap();
        assert_eq!(cars_after[0].record.plate(), cars[0].record.plate());
        assert_eq!(cars_after[1].record.raw, cars[1].record.raw);
        assert_eq!(read_back.car(guid).unwrap().appearance[COLOR], [0x11112222]);
        assert_eq!(
            read_back.car(guid).unwrap().appearance[FINISH],
            [0x22223333]
        );
        assert_eq!(read_back.car(guid).unwrap().appearance[TINT], [0x44445555]);
        assert_eq!(cars_after[0].record.words(), preset.after_words);
        assert!(
            preset
                .for_vehicle(read_back.car(guid).unwrap(), &cars_after[0].record)
                .is_err()
        );
        draft.undo().unwrap();
        assert!(draft.save.bytes() == source.package.read_slot(0).unwrap());
    }

    #[test]
    fn replays_a_packed_only_change_and_rejects_an_upgrade_word() {
        let mut save = Save::load(include_bytes!("../fixtures/garage-story.jsav")).unwrap();
        let (_, before, guid, _) = view(&save);
        let mut donor = save.clone();
        let (_, cars) = garage(&donor).unwrap();
        let mut record = cars[0].record.clone();
        record.install(0x5a5afefe).unwrap();
        record.write(&mut donor).unwrap();
        let (inv, after, _, _) = view(&donor);
        let capture =
            Capture::from_pair(before.car(guid).unwrap(), after.car(guid).unwrap(), &inv).unwrap();
        assert!(capture.needs_setting());
        assert!(save.section_bytes(INV) == donor.section_bytes(INV));
        capture.write(&mut save).unwrap();
        assert!(save.bytes() == donor.bytes());

        let (_, cars) = garage(&donor).unwrap();
        let mut record = cars[0].record.clone();
        let upgrade = UPGRADES
            .iter()
            .map(|entry| entry.3)
            .find(|&word| !record.has_word(word))
            .unwrap();
        record.install(upgrade).unwrap();
        record.write(&mut donor).unwrap();
        let (inv, after, _, _) = view(&donor);
        assert_eq!(
            Capture::from_pair(before.car(guid).unwrap(), after.car(guid).unwrap(), &inv).err(),
            Some("A known body part or upgrade differs between the two saves.")
        );
    }

    #[test]
    fn rejects_a_tint_capture_that_also_edits_the_plate_or_equipment() {
        let mut comparison = Save::load(include_bytes!("../fixtures/garage-story.jsav")).unwrap();
        let (inv, left, guid, name) = view(&comparison);
        inv.add_part(
            &mut comparison,
            guid,
            game_hash(&format!("slotid_vmod_{name}_base_{TINT}")),
            0x11112222,
        )
        .unwrap();
        let (_, cars) = garage(&comparison).unwrap();
        let mut plate = comparison.clone();
        apply(&mut plate, &cars[0], Change::Plate("VC1 066")).unwrap();
        let (after, right, _, _) = view(&plate);
        assert!(
            Capture::from_pair(left.car(guid).unwrap(), right.car(guid).unwrap(), &after).is_err()
        );
        assert!(
            Capture::from_pair(
                left.car(guid).unwrap(),
                right.vehicles.get(1).unwrap(),
                &after
            )
            .is_err()
        );

        let after = Inventory::parse(&comparison).unwrap();
        after
            .add_part(&mut comparison, guid, 0x12345678, 0x42424242)
            .unwrap();
        let (after, right, _, _) = view(&comparison);
        assert!(
            Capture::from_pair(left.car(guid).unwrap(), right.car(guid).unwrap(), &after).is_err()
        );
    }

    #[test]
    fn replays_shop_and_panel_colours_without_matching_unrelated_changes() {
        let baseline = Save::load(include_bytes!("../fixtures/garage-story.jsav")).unwrap();
        let (base_inv, before, guid, name) = view(&baseline);
        for (suffix, setting, item, word) in [
            (RESPRAY, PackedSetting::PayNSpray, 0x61a1131a, 0xcafe1001),
            (CHASSIS, PackedSetting::Chassis, 0x99d6475a, 0xcafe1002),
            (
                ROOF_COLOR_SLOT,
                PackedSetting::Roof,
                ROOF_BLACK_ITEM,
                ROOF_BLACK_WORD,
            ),
        ] {
            let mut donor = baseline.clone();
            base_inv
                .add_part(
                    &mut donor,
                    guid,
                    game_hash(&format!("slotid_vmod_{name}_base_{suffix}")),
                    item,
                )
                .unwrap();
            let (_, cars) = garage(&donor).unwrap();
            let mut record = cars[0].record.clone();
            record.install(word).unwrap();
            record.write(&mut donor).unwrap();
            let (inventory, after, _, _) = view(&donor);
            let capture = Capture::from_pair(
                before.car(guid).unwrap(),
                after.car(guid).unwrap(),
                &inventory,
            )
            .unwrap();
            assert_eq!(capture.label, setting.label());
            let mut draft = baseline.clone();
            capture.write(&mut draft).unwrap();
            assert!(draft.bytes() == donor.bytes());

            let inventory = Inventory::parse(&donor).unwrap();
            inventory
                .add_part(
                    &mut donor,
                    guid,
                    game_hash(&format!("slotid_vmod_{name}_base_{TINT}")),
                    0xe056c07b,
                )
                .unwrap();
            let (inventory, mixed, _, _) = view(&donor);
            assert!(
                Capture::from_pair(
                    before.car(guid).unwrap(),
                    mixed.car(guid).unwrap(),
                    &inventory
                )
                .is_err()
            );
        }
    }

    #[test]
    fn replays_a_respray_without_combining_it_with_a_tint_capture() {
        let mut save = Save::load(include_bytes!("../fixtures/garage-story.jsav")).unwrap();
        let (inv, base, guid, name) = view(&save);
        let set = |inv: &Inventory, save: &mut Save, suffix: &str, item| {
            let mount = game_hash(&format!("slotid_vmod_{name}_base_{suffix}"));
            inv.add_part(save, guid, mount, item).unwrap();
        };
        let mut color_and_finish = save.clone();
        set(&inv, &mut color_and_finish, COLOR, 0x11112222);
        let (inv, color, _, _) = view(&color_and_finish);
        let replay =
            Capture::from_pair(base.car(guid).unwrap(), color.car(guid).unwrap(), &inv).unwrap();
        assert_eq!(replay.label, "body color");
        let before_paint = color_and_finish.clone();
        set(&inv, &mut color_and_finish, FINISH, 0x22223333);
        let (inv, painted, _, _) = view(&color_and_finish);
        let finish =
            Capture::from_pair(color.car(guid).unwrap(), painted.car(guid).unwrap(), &inv).unwrap();
        assert_eq!(finish.label, "paint finish");
        let mut painted_finish = before_paint;
        finish.write(&mut painted_finish).unwrap();
        assert!(painted_finish.bytes() == color_and_finish.bytes());
        let replay =
            Capture::from_pair(base.car(guid).unwrap(), painted.car(guid).unwrap(), &inv).unwrap();
        assert_eq!(replay.label, "body color and paint finish");
        assert!(save.section_bytes(VEH) == color_and_finish.section_bytes(VEH));
        replay.write(&mut save).unwrap();
        assert!(save.bytes() == color_and_finish.bytes());

        set(&inv, &mut color_and_finish, TINT, 0x33334444);
        let (inv, mixed, _, _) = view(&color_and_finish);
        assert_eq!(
            Capture::from_pair(base.car(guid).unwrap(), mixed.car(guid).unwrap(), &inv).err(),
            Some(
                "Compare one appearance setting at a time, or use one body respray that changes both color and finish."
            )
        );
    }
}
