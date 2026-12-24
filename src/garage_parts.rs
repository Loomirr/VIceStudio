//! Parked-car modifications. Option mappings and game labels use attributed
//! save-format research. See CREDITS.md.
use super::*;
use serde::Deserialize;
#[cfg(test)]
#[path = "garage_fittings_tests.rs"]
mod fitting_tests;
#[path = "garage_fittings.rs"]
mod fittings;
#[path="garage_part_replay.rs"]
pub(super) mod replay;
#[path = "garage_stitching.rs"]
pub(super) mod stitching;
#[path = "garage_roof.rs"]
pub(super) mod roof;
#[path = "garage_materials.rs"]
pub(super) mod materials;
#[path="garage_livery.rs"]
pub(super) mod livery;
#[path="garage_lights.rs"]
pub(super) mod lights;
pub(super) use fittings::observed_item;


#[derive(Deserialize)]
pub(super) struct Definition {
    #[serde(skip)]
    livery: Option<Box<livery::List>>,
    kind: usize,
    pub(super) options: Vec<u32>,
    stock: Vec<u32>,
    pub(super) nullable: bool,
}

#[path = "garage_part_rules.rs"]
mod rules;

#[derive(Default)]
struct Catalogue {
    slots: Vec<(String, String)>,
    models: HashMap<u32, Vec<Definition>>,
    items: HashMap<u32, u32>,
    component_slots: HashMap<u32, usize>,
    loose: HashMap<u32, usize>,
    names: HashMap<u32, String>,
    rim_groups: HashMap<u32, String>,
    manual_roof_groups: HashMap<u32, [[u32; 2]; 2]>,
    technical_names: HashMap<u32, String>,
    fitting_labels: HashMap<u32, String>,
    partners: HashMap<u32, u32>,
    threads: HashMap<u32, stitching::Tone>,
    roofs: HashMap<u32, stitching::Tone>,
    finishes: HashMap<usize, Vec<u32>>,
    packed_surfaces: HashSet<usize>,
    donor_names: HashMap<u32,Vec<&'static str>>,
}

// The native record supplies a slot, never a vehicle fit or permission to edit.
fn slot_index(
    slots: &[(String, String)],
    mut groups: HashMap<u32, Vec<u32>>,
) -> Option<HashMap<u32, usize>> {
    let mut index = HashMap::with_capacity(groups.values().map(Vec::len).sum());
    for (kind, (suffix, _)) in slots.iter().enumerate() {
        let words = groups.remove(&crate::save::game_hash(suffix))?;
        if words.is_empty() || !words.windows(2).all(|w| w[0] < w[1]) {
            return None;
        }
        for word in words {
            if word == 0 || index.insert(word, kind).is_some() {
                return None;
            }
        }
    }
    groups.is_empty().then_some(index)
}

pub(super) fn manual_roof_groups(model: u32) -> Option<&'static [[u32; 2]; 2]> {
    catalogue().manual_roof_groups.get(&model)
}

pub(super) fn roof_group_for_word(groups: &[[u32; 2]; 2], word: u32) -> usize {
    groups.iter().position(|group| group.contains(&word)).map_or(0, |index| index + 1)
}

pub(super) fn saved_slot_label(word: u32) -> Option<&'static str> {
    let shop = catalogue();
    let kind = *shop.component_slots.get(&word)?;
    Some(&shop.slots[kind].1)
}

fn base_catalogue() -> Catalogue {
    let mut data = Catalogue::default();
    data.technical_names =
        serde_json::from_str(include_str!("../assets/garage-component-labels.json"))
            .expect("native vehicle component labels");
    #[derive(Deserialize)]
    #[serde(deny_unknown_fields)]
    struct FactoryMenus {
        loose: HashMap<u32, usize>,
        slots: Vec<(String, String)>,
        rim_groups: HashMap<u32, String>,
        wheel_order: HashMap<u32, Vec<u32>>,
        models: HashMap<u32, Vec<Definition>>,
        shared_models: HashMap<String, Vec<u32>>,
    }
    let native: FactoryMenus =
        serde_json::from_str(include_str!("../assets/garage-factory-menus.json"))
            .expect("native vehicle menus");
    data.slots = native.slots;
    let groups = serde_json::from_str(include_str!("../assets/garage-component-slots.json"))
        .expect("native vehicle component groups");
    data.component_slots = slot_index(&data.slots, groups).expect("distinct component slots");
    data.rim_groups = native.rim_groups;
    let mut wheel_order = native.wheel_order;
    data.models = native.models;
    rules::assemble(&mut data, native.loose);
    assert!(data.models.values().all(|rows| rows.windows(2).all(|p| p[0].kind < p[1].kind)));
    let mut groups: HashMap<String, Vec<u32>> =
        serde_json::from_str(include_str!("../assets/garage-shared-parts.json"))
            .expect("bundled shared parts");
    // Each model must already allow the family for this slot. In particular,
    // a factory wheel slot alone does not qualify a car for aftermarket rims.
    for (group, models) in native.shared_models {
        assert!(models.windows(2).all(|p| p[0] < p[1]));
        let suffix = if group == "rims_bike" { "rims" } else { &group };
        let kind = data.slots.iter().position(|s| s.0 == suffix).expect("known part slot");
        let parts = groups.remove(&group).expect("missing shared part family");
        for model in models {
            let def = data.models.get_mut(&model)
                .and_then(|rows| rows.iter_mut().find(|row| row.kind == kind))
                .expect("missing model fitment");
            def.options.extend_from_slice(&parts);
            def.options.sort_unstable();
            if suffix == "rims" && let Some(mut first) = wheel_order.remove(&model) {
                assert!(first.iter().all(|id| def.options.binary_search(id).is_ok()));
                def.options.retain(|id| !first.contains(id));
                first.append(&mut def.options);
                def.options = first;
            }
        }
    }
    assert!(groups.is_empty() && wheel_order.is_empty());
    data
}

#[test]
fn native_shared_memberships_preserve_the_entire_fleet() {
    use sha2::{Digest, Sha256};
    use std::collections::BTreeMap;

    let source: serde_json::Value =
        serde_json::from_str(include_str!("../assets/garage-factory-menus.json")).unwrap();
    let groups: BTreeMap<String, Vec<u32>> =
        serde_json::from_value(source["shared_models"].clone()).unwrap();
    assert_eq!(groups.len(), 20);
    assert_eq!(groups.values().map(Vec::len).sum::<usize>(), 3_127);
    let mut hash = Sha256::new();
    for (key, models) in groups {
        let ids = models.iter().map(u32::to_string).collect::<Vec<_>>().join(",");
        hash.update(format!("{key}\t{ids}\n"));
    }
    assert_eq!(
        format!("{:x}", hash.finalize()),
        "9e5c56bbb203d4a6660c0dc85267b442b455a7d248f99cb91b9405da7ea19436"
    );
    let source: Value =
        serde_json::from_str(include_str!("../assets/garage-fitment-sources.json")).unwrap();
    assert!(serde_json::from_value::<rules::Source>(source.clone()).is_ok());
    for key in ["shared_models", "wheel_order", "lamp_groups", "exclusions", "recognition"] {
        let mut modified = source.clone();
        modified[key] = serde_json::json!({});
        assert!(serde_json::from_value::<rules::Source>(modified).is_err());
    }
}

#[test]
fn native_slot_labels_do_not_grant_fitment() {
    let data = base_catalogue();
    assert_eq!(data.component_slots.len(), 11_247);
    let sample = 100_015_406;
    assert_eq!(saved_slot_label(sample), Some("Livery"));
    assert!(saved_slot_label(0).is_none());
    assert!(!data.loose.contains_key(&sample));
    assert!(data.models.values().flatten().all(|row| !row.accepts_saved(sample)));
    let mut source: Value =
        serde_json::from_str(include_str!("../assets/garage-fitment-sources.json")).unwrap();
    source["loose"] = serde_json::json!({"100015406": 27});
    assert!(serde_json::from_value::<rules::Source>(source).is_err());
}

#[test]
fn reject_untyped_or_conflicting_native_components() {
    let slots = [("roof".to_string(), "Roof".to_string()), ("rims".to_string(), "Rims".to_string())];
    let roof = crate::save::game_hash("roof");
    let rims = crate::save::game_hash("rims");
    let groups = |a, b| HashMap::from([(roof, a), (rims, b)]);
    assert!(slot_index(&slots, groups(vec![2, 9], vec![4])).is_some());
    assert!(slot_index(&slots, groups(vec![4], vec![4])).is_none());
    assert!(slot_index(&slots, groups(vec![0], vec![4])).is_none());
    assert!(slot_index(&slots, groups(vec![2, 2], vec![4])).is_none());
    assert!(slot_index(&slots, HashMap::from([(roof, vec![3])])).is_none());
}

#[test]
fn every_recognized_part_retains_its_original_slot() {
    use sha2::{Digest, Sha256};
    let data = base_catalogue();
    let mut pairs: Vec<_> = data.loose.into_iter().collect();
    pairs.sort_unstable();
    assert_eq!(pairs.len(), 2_129);
    let mut hash = Sha256::new();
    for (word, slot) in pairs {
        assert!(slot < data.slots.len());
        hash.update(word.to_le_bytes());
        hash.update((slot as u32).to_le_bytes());
    }
    assert_eq!(format!("{:x}", hash.finalize()), "6eb2f45bcc258672ef11088c7e5c01f15e1263e8d2cea497a2a8599308408f37");
}

#[test]
fn factory_rim_groups_match_every_supported_wheel_label() {
    use sha2::{Digest, Sha256};
    let data = base_catalogue();
    let mut ids: Vec<_> = data.rim_groups.keys().copied().collect();
    ids.sort_unstable();
    assert_eq!(ids.len(), 498);
    let mut hash = Sha256::new();
    for word in ids {
        let group = &data.rim_groups[&word];
        let label = &data.technical_names[&word];
        assert_eq!(crate::save::game_hash(label), word);
        let suffix = label.strip_prefix(&format!("rim_{group}_")).unwrap();
        assert!((2..=3).contains(&suffix.len()) && suffix.bytes().all(|v| v.is_ascii_digit()));
        hash.update(word.to_le_bytes());
        hash.update(group.as_bytes());
        hash.update([0u8]);
    }
    assert_eq!(format!("{:x}", hash.finalize()), "72d4dc598fe14afe8fa509047872c12041ba0f815378011f9f43b03449a81e84");
}

#[test]
fn native_component_labels_match_their_game_keys() {
    use sha2::{Digest, Sha256};
    let records = base_catalogue().technical_names;
    let mut ids: Vec<_> = records.keys().copied().collect();
    ids.sort_unstable();
    let mut hash = Sha256::new();
    assert_eq!(ids.len(), 4881);
    for id in ids {
        let name = &records[&id];
        assert_eq!(crate::save::game_hash(name), id);
        hash.update(id.to_le_bytes());
        hash.update(name.as_bytes());
        hash.update([0u8]);
    }
    assert_eq!(format!("{:x}", hash.finalize()), "2f2aac821baf1044e5766e297dd7cd96556cff413bd63d6f601c74a1d6c8f662");
}

#[test]
fn map_hash_collisions_use_the_verified_vehicle_identities() {
    use crate::save::game_hash;
    let data = catalogue();
    let paint = &data.technical_names[&0x7edeed60];
    assert_eq!(game_hash(&format!("vehiclemod_{paint}")), 0xb1548ab5);
    assert!(word_name(0x7edeed60).unwrap().to_lowercase().contains("pure black"));
    let design = 0x666d1064;
    let d = definitions(game_hash("shifter")).iter().find(|d| d.wraps()).unwrap();
    assert!(d.options.contains(&design));
    assert_eq!(d.edit_item(design), Some(0x6d59785e));
    assert!(!data.technical_names.contains_key(&design));
    assert_eq!(d.wrap_title(design), "Shifter livery · 666D1064");
}

#[test]
fn native_model_options_keep_their_order() {
    use sha2::{Digest, Sha256};
    let data = base_catalogue();
    let mut models: Vec<_> = data.models.keys().copied().collect();
    models.sort_unstable();
    let mut hash = Sha256::new();
    let mut settings = Sha256::new();
    let mut total = 0;
    for model in models {
        for row in &data.models[&model] {
            settings.update(model.to_le_bytes());
            settings.update((row.kind as u32).to_le_bytes());
            settings.update([u8::from(row.nullable)]);
            settings.update((row.stock.len() as u32).to_le_bytes());
            for word in &row.stock {
                settings.update(word.to_le_bytes());
            }
            hash.update(model.to_le_bytes());
            hash.update((row.kind as u32).to_le_bytes());
            hash.update((row.options.len() as u32).to_le_bytes());
            total += row.options.len();
            for word in &row.options {
                hash.update(word.to_le_bytes());
            }
        }
    }
    assert_eq!(total, 172_075);
    assert_eq!(format!("{:x}", settings.finalize()), "985e0a0f6cbd679b123133f69de6499e461774d93bf4c3db999b2a425fddef90");
    assert_eq!(format!("{:x}", hash.finalize()), "9fe35270be3a2ed8dba30d10d814d1ef599f2cefa6f78adb7bc7f17bf6f73a90");
}

fn catalogue() -> &'static Catalogue {
    static DATA: OnceLock<Catalogue> = OnceLock::new();
    DATA.get_or_init(|| catalogue_with_livery(stock::ordinary_livery_sources()))
}

fn catalogue_with_livery(sources: impl Iterator<Item = (u32, &'static str, &'static [u32], Option<u32>, bool)>) -> Catalogue {
        let mut data = base_catalogue();
        #[derive(Deserialize)]
        struct Shop {
            items: HashMap<u32, u32>,
            names: HashMap<u32, String>,
        }
        let shop: Shop = serde_json::from_str(include_str!("../assets/vehicle-shop.json"))
            .expect("vehicle shop references");
        // The shop also sells lighting, seat and surface products. Those
        // receive their own model-specific checks in the extension passes.
        let fitted: HashSet<u32> = data.models.values().flatten()
            .flat_map(|def| def.options.iter().chain(&def.stock)).copied().collect();
        data.items = shop.items.into_iter().filter(|(id, _)|
            fitted.contains(id) || data.loose.contains_key(id)).collect();
        data.names = shop.names.into_iter().filter(|(id, _)| data.items.contains_key(id)).collect();
        fittings::extend(&mut data);
        stitching::resolve(&mut data);
        materials::resolve(&mut data);
        livery::resolve_sources(&mut data, sources);
        lights::resolve(&mut data);
        roof::resolve(&mut data);
        // Two map strings collide with vehicle hashes. The livery's model,
        // slot and shop item are known, but its original design name isn't.
        data.names.entry(0x7edeed60).or_insert_with(|| "Pure Black".into());
        if data.items.get(&0x666d1064) == Some(&0x6d59785e) {
            data.names.entry(0x666d1064).or_insert_with(|| "Shifter livery".into());
        }
        data
}

pub(super) fn definitions(model: u32) -> &'static [Definition] {
    catalogue()
        .models
        .get(&model)
        .map(Vec::as_slice)
        .unwrap_or_default()
}

pub(super) fn word_name(word: u32) -> Option<&'static str> {
    let data = catalogue();
    data.names
        .get(&word)
        .or_else(|| data.technical_names.get(&word))
        .map(String::as_str)
}

pub(super) fn is_technical_name(word: u32) -> bool {
    let data = catalogue();
    !data.names.contains_key(&word) && data.technical_names.contains_key(&word)
}

impl Definition {
    pub(super) fn suffix(&self) -> &'static str {
        &catalogue().slots[self.kind].0
    }
    pub(super) fn accepts_saved(&self, word: u32) -> bool {
        self.ordinary_saved(word) || self.observed_structural(word)
    }

    pub(super) fn observed_structural(&self, word: u32) -> bool {
        observed::product(word).is_some_and(|product| product.0 == self.suffix())
    }

    fn ordinary_saved(&self, word: u32) -> bool {
        self.options.contains(&word) || catalogue().loose.get(&word) == Some(&self.kind)
            || (self.wraps() && (shared_livery::item(word).is_some() || self.factory_only(word).is_some()))
    }
    pub(super) fn label(&self) -> &'static str {
        &catalogue().slots[self.kind].1
    }

    pub(super) fn option_label(&self, value: Option<u32>) -> String {
        let Some(word) = value else {
            if self.lamp() {return "No override".into();}
            return "Unmodified".into();
        };
        if let Some(label) = self.bulb_title(word) {return label;}
        if self.stitching() && let Some(tone) = stitching::tone(word) {
            return tone.label.clone();
        }
        if self.livery.is_some() {
            return self.wrap_title(word);
        }
        if let Some(name) = catalogue().fitting_labels.get(&word) {
            return name.clone();
        }
        if let Some(name) = word_name(word) {
            return name.to_owned();
        }
        let Some(index) = self.options.iter().position(|&w| w == word) else {
            return format!("Existing shop part · {word:08X}");
        };
        if self.stock.contains(&word) {
            format!("Option {} · factory", index + 1)
        } else {
            format!("Option {}", index + 1)
        }
    }

    pub(super) fn rim_group(&self, word: u32) -> Option<&'static str> {
        (self.suffix() == "rims")
            .then(|| catalogue().rim_groups.get(&word).map(String::as_str))
            .flatten()
    }

    pub(super) fn is_factory(&self, word: u32) -> bool {
        self.stock.contains(&word)
    }
}
pub(super) fn shop_item(word: u32) -> Option<u32> {
    shared_livery::item(word)
        .or_else(|| catalogue().items.get(&word).copied())
        .or_else(|| observed::product(word).map(|product| product.1))
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Installed {
    pub(super) word: Option<u32>,
    pub(super) locked: bool,
    observed: bool,
    row: Option<(u64, u32)>,
    slot: u32,
}
impl Installed {
    pub(super) fn observed_part(&self) -> Option<(u32, Option<u64>)> {
        self.word.filter(|_| self.observed).map(|word| (word, self.link_guid()))
    }

    pub(super) fn link_guid(&self) -> Option<u64> { self.row.map(|(guid, _)| guid) }
    pub(super) fn linked(&self) -> bool {
        self.row.is_some()
    }
    pub(super) fn is_recorded(&self) -> bool {
        self.word.is_some() || self.row.is_some()
    }

    pub(super) fn evidence(&self) -> &'static str {
        match (self.word.is_some(), self.row.is_some()) {
            (true, true) => "Vehicle record and inventory",
            (true, false) => "Vehicle record",
            (false, true) => "Inventory only",
            (false, false) => "No saved variant",
        }
    }

    pub(super) fn label(&self, def: &Definition) -> String {
        if self.word.is_none()
            && let Some((_, item)) = self.row
        {
            if let Some(word) = def.options.iter().find(|&&w| shop_item(w) == Some(item)) {
                return format!("{} · inventory only", def.option_label(Some(*word)));
            }
            return format!("Unmapped item {item:08X}");
        }
        def.option_label(self.word)
    }
}

pub(super) fn inventory(
    inv: &Inventory,
    guid: u64,
    model: u32,
    name: &str,
    record: &Record,
) -> Vec<Installed> {
    let shop = catalogue();
    let children: Vec<_> = inv.rows.values().filter(|r| r.parent == guid).collect();
    let words = record.words();
    definitions(model)
        .iter()
        .map(|def| {
            let suffix = &shop.slots[def.kind].0;
            let slot = game_hash(&format!("slotid_vmod_{name}_base_{suffix}"));
            let mut matches = words
                .iter()
                .copied()
                .filter(|&w| def.accepts_saved(w));
            let word = matches.next();
            let observed = word.is_some_and(|word| !def.ordinary_saved(word) && def.observed_structural(word));
            let mut rows = children.iter().filter(|r| r.slot == slot);
            let row = rows.next();
            // An unfamiliar shop item can carry a modification that the slot catalogue
            // cannot reconstruct. Keep it intact, even when the record appears empty.
            let unknown_link = row.is_some_and(|r| match word {
                Some(w) => shop_item(w) != Some(r.item),
                None => !def.options.iter().any(|&w| shop_item(w) == Some(r.item)),
            });
            let ambiguous_observation = observed
                && (words.iter().filter(|word| shop.component_slots.get(word) == Some(&def.kind)).count() != 1
                    || row.is_some_and(|row| word.and_then(observed::product).is_none_or(|product| product.1 != row.item)));
            let locked = unknown_link || ambiguous_observation
                || fittings::conflict(def, word, &words, row.is_some())
                || matches.next().is_some()
                || rows.next().is_some()
                || row.is_some_and(|r| r.list != 0 || inv.parent_ids.contains(&r.guid));
            Installed {
                word,
                locked,
                observed,
                row: row.map(|r| (r.guid, r.item)),
                slot,
            }
        })
        .collect()
}

/// Drop one leaf of the main inventory. Compact its registry position and any
/// parent index freed by that removal across all five lists of this owner.
pub(super) fn remove_part(save: &mut Save, inv: &Inventory, victim: &Row) -> Result<(), String> {
    if victim.list != 0 || inv.parent_ids.contains(&victim.guid) {
        return Err("The installed part owns other items.".into());
    }
    let section = save.section_json(INV)?;
    let root = format!("{INVENTORIES}/0");
    let owner = section.pointer(&root).ok_or(LAYOUT)?;
    let orphan = if inv
        .rows
        .values()
        .any(|r| r.guid != victim.guid && r.parent == victim.parent)
    {
        None
    } else {
        Some(
            inv.parent_ids
                .iter()
                .position(|&guid| guid == victim.parent)
                .ok_or(LAYOUT)?,
        )
    };
    let mut edits = Vec::new();
    for (li, list) in LISTS.iter().enumerate() {
        let columns = owner[*list].as_object().ok_or(LAYOUT)?;
        for (key, column) in columns {
            if li != 0 && (key != PARENT || orphan.is_none()) {
                continue;
            }
            let old = array(&owner[*list], key)?;
            let mut next = Vec::with_capacity(old.len());
            for (pos, value) in old.iter().enumerate() {
                if li == 0 && pos == victim.pos {
                    continue;
                }
                if key == PARENT
                    && let Some(orphan) = orphan
                {
                    let p = value.as_u64().ok_or(LAYOUT)?;
                    next.push(json!(p - u64::from(p > orphan as u64)));
                } else {
                    next.push(value.clone());
                }
            }
            if next.as_slice() != old {
                let suffix = if column.is_array() { "" } else { "/$data" };
                edits.push((format!("{root}/{list}/{key}{suffix}"), Value::Array(next)));
            }
        }
    }
    if let Some(orphan) = orphan {
        let mut parents = array(owner, PARENTS)?.to_vec();
        parents.remove(orphan);
        edits.push((format!("{root}/{PARENTS}/$data"), Value::Array(parents)));
    }
    let mut registry = Vec::new();
    let removed = ((victim.pos as u64) << 4) | 1;
    for entry in array(owner, ITEMS)? {
        let id = entry.as_u64().ok_or(LAYOUT)?;
        if id != removed {
            registry.push(json!(if id & 15 == 1 && id > removed {
                id - 16
            } else {
                id
            }));
        }
    }
    edits.push((format!("{root}/{ITEMS}/$data"), Value::Array(registry)));
    let ops: Vec<_> = edits.iter().map(|(k, v)| (k.as_str(), v.clone())).collect();
    save.patch_section(INV, &ops)
}

pub(super) fn edit(
    save: &mut Save,
    inv: &Inventory,
    guid: u64,
    record: &mut Record,
    def: &Definition,
    current: &Installed,
    new: Option<u32>,
) -> Result<bool, String> {
    edit_with_confirmation(save, inv, guid, record, def, current, new, None, None)
}

pub(super) fn edit_with_confirmation(
    save: &mut Save,
    inv: &Inventory,
    guid: u64,
    record: &mut Record,
    def: &Definition,
    current: &Installed,
    new: Option<u32>,
    authorized: Option<shared_livery::Authorized>,
    confirmed: Option<observed::Confirmed>,
) -> Result<bool, String> {
    if current.locked {
        return Err("This part slot has conflicting records or owns other items.".into());
    }
    match confirmed {
        Some(proof) => proof.validate(save, inv, guid, record, def, current, new)?,
        None if current.observed => return Err("Review the observed part before changing it.".into()),
        None => {}
    }
    if def.packed_surface() && (current.linked() || current.word.is_none_or(|w| !def.accepts_saved(w))) {
        return Err("This surface requires an existing, independent finish.".into());
    }
    let stitch = def.stitching() && current.word.is_some();
    let finish = def.material() && current.word.is_some();
    if !new.map_or(def.nullable, |word| def.options.contains(&word)
        || (def.wraps() && authorized.is_some_and(|proof| proof.permits(word)))
        || (stitch && stitching::tone(word).is_some())
        || (finish && def.shared_finishes().contains(&word))) {
        return Err("This option is unavailable on this vehicle.".into());
    }
    if let Some(word) = new
        && current.word != Some(word)
        && record.has_word(word)
    {
        return Err("This variant is already recorded elsewhere on this car.".into());
    }
    if def.fitting() || ((stitch || finish || ((def.lamp() || def.roof_color()) && current.is_recorded())) && new.is_some()) {
        return fittings::edit(save, inv, guid, record, def, current, new.ok_or(LAYOUT)?);
    }
    if def.livery.is_some() && new.is_some() && current.word==new {return Ok(false);}
    let wanted_item = new.and_then(|w|def.edit_item(w));
    if def.livery.is_some() && current.word.is_some() && current.linked()
        && wanted_item.is_some() && let Some(id)=new {
        return fittings::edit(save,inv,guid,record,def,current,id);
    }
    let current_item = current.row.map(|(_, item)| item);
    if current.word == new && current_item == wanted_item {
        return Ok(false);
    }
    if current_item != wanted_item {
        let updated;
        let active = if let Some((guid, _)) = current.row {
            remove_part(save, inv, inv.rows.get(&guid).ok_or(LAYOUT)?)?;
            updated = Inventory::parse(save)?;
            &updated
        } else {
            inv
        };
        if let Some(item) = wanted_item {
            active.add_part(save, guid, current.slot, item)?;
        }
    }
    if current.word != new {
        let mut words = record.words();
        if let Some(old) = current.word {
            let pos = words.iter().position(|&w| w == old).ok_or(LAYOUT)?;
            if let Some(word) = new {
                words[pos] = word;
            } else {
                words.remove(pos);
            }
        } else if let Some(word) = new {
            words.push(word);
        }
        record.set_words(&words)?;
    }
    Ok(true)
}

pub(super) fn verified(
    def:&Definition,
    before: &[Installed],
    after: &[Installed],
    index: usize,
    word: Option<u32>,
) -> bool {
    let wanted = word.and_then(|w|def.edit_item(w));
    before.len() == after.len()
        && before.iter().zip(after).enumerate().all(|(i, (a, b))| {
            if i == index {
                if let Some(w) = word
                    && (catalogue().fitting_labels.contains_key(&w)
                        || ((def.lamp() || def.roof_color()) && a.is_recorded())
                        || (def.livery.is_some() && a.word.is_some() && a.linked() && wanted.is_some())
                        || (a.word.is_some() && (stitching::tone(w).is_some()
                            || materials::known_slot(w))))
                {
                    return fittings::verify(a, b, w);
                }
                !b.locked && b.word == word && b.row.map(|(_, item)| item) == wanted
            } else {
                a == b
            }
        })
}

pub(super) fn verify_scope(
    before: &Save,
    after: &Save,
    old_inv: &Inventory,
    new_inv: &Inventory,
    guid: u64,
    part: &Installed,
) -> Result<(), String> {
    if before
        .section_bodies()
        .any(|(id, payload)| id != INV && id != VEH && after.section_bytes(id) != Some(payload))
    {
        return Err("The part edit changed an unrelated save section.".into());
    }
    let old = before.section_json(INV)?;
    let new = after.section_json(INV)?;
    let old_owners = old
        .pointer(INVENTORIES)
        .and_then(Value::as_array)
        .ok_or(LAYOUT)?;
    let new_owners = new
        .pointer(INVENTORIES)
        .and_then(Value::as_array)
        .ok_or(LAYOUT)?;
    if old_owners[1..] != new_owners[1..] {
        return Err("The part edit changed other inventories.".into());
    }
    let rows = |inv: &Inventory, owner: &Value| {
        let mut result = HashMap::new();
        for row in inv
            .rows
            .values()
            .filter(|row| row.parent != guid || row.slot != part.slot)
        {
            let columns = owner[LISTS[row.list]].as_object().ok_or(LAYOUT)?;
            let fields = columns
                .keys()
                .filter(|key| key.as_str() != PARENT)
                .map(|key| {
                    array(&owner[LISTS[row.list]], key)
                        .map(|values| (key.clone(), values[row.pos].clone()))
                })
                .collect::<Result<std::collections::BTreeMap<_, _>, _>>()?;
            result.insert(row.guid, (row.parent, row.list, fields));
        }
        Ok::<_, String>(result)
    };
    if rows(old_inv, &old_owners[0])? != rows(new_inv, &new_owners[0])? {
        return Err("The part edit changed a different inventory item.".into());
    }
    Ok(())
}
