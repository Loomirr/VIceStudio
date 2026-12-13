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

#[derive(Deserialize)]
struct Catalogue {
    slots: Vec<(String, String)>,
    models: HashMap<u32, Vec<Definition>>,
    items: HashMap<u32, u32>,
    loose: HashMap<u32, usize>,
    names: HashMap<u32, String>,
    rim_groups: HashMap<u32, String>,
    technical_names: HashMap<u32, String>,
    #[serde(skip)]
    fitting_labels: HashMap<u32, String>,
    #[serde(skip)]
    partners: HashMap<u32, u32>,
    #[serde(skip)]
    threads: HashMap<u32, stitching::Tone>,
    #[serde(skip)]
    roofs: HashMap<u32, stitching::Tone>,
    #[serde(skip)]
    finishes: HashMap<usize, Vec<u32>>,
    #[serde(skip)]
    packed_surfaces: HashSet<usize>,
    #[serde(skip)]
    shared_wraps: Vec<u32>,
    #[serde(skip)]
    donor_names: HashMap<u32,Vec<&'static str>>,
}

fn catalogue() -> &'static Catalogue {
    static DATA: OnceLock<Catalogue> = OnceLock::new();
    DATA.get_or_init(|| {
        let mut data: Catalogue = serde_json::from_str(include_str!("../assets/garage-parts.json"))
            .expect("bundled garage part catalogue");
        fittings::extend(&mut data);
        stitching::resolve(&mut data);
        materials::resolve(&mut data);
        livery::resolve(&mut data);
        lights::resolve(&mut data);
        roof::resolve(&mut data);
        data
    })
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
        self.options.contains(&word) || catalogue().loose.get(&word) == Some(&self.kind)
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
    catalogue().items.get(&word).copied()
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Installed {
    pub(super) word: Option<u32>,
    pub(super) locked: bool,
    row: Option<(u64, u32)>,
    slot: u32,
}
impl Installed {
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
                .filter(|w| def.options.contains(w) || shop.loose.get(w) == Some(&def.kind));
            let word = matches.next();
            let mut rows = children.iter().filter(|r| r.slot == slot);
            let row = rows.next();
            // An unfamiliar shop item can carry a modification that the slot catalogue
            // cannot reconstruct. Keep it intact, even when the record appears empty.
            let unknown_link = row.is_some_and(|r| match word {
                Some(w) => shop_item(w) != Some(r.item),
                None => !def.options.iter().any(|&w| shop_item(w) == Some(r.item)),
            });
            let locked = unknown_link
                || fittings::conflict(def, word, &words, row.is_some())
                || matches.next().is_some()
                || rows.next().is_some()
                || row.is_some_and(|r| r.list != 0 || inv.parent_ids.contains(&r.guid));
            Installed {
                word,
                locked,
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
    if current.locked {
        return Err("This part slot has conflicting records or owns other items.".into());
    }
    if def.packed_surface() && (current.linked() || current.word.is_none_or(|w| !def.accepts_saved(w))) {
        return Err("This surface requires an existing, independent finish.".into());
    }
    let stitch = def.stitching() && current.word.is_some();
    let finish = def.material() && current.word.is_some();
    if !new.map_or(def.nullable, |word| def.options.contains(&word)
        || (def.livery.is_some() && catalogue().shared_wraps.binary_search(&word).is_ok())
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
