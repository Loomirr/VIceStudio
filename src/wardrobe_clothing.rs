//! Format reference: Save Garage 1.52.0 items.py, equip.py and weaponunlocks.py.
use super::*;
use crate::save::game_hash;

pub(super) struct Clothing {
    pub slot: u32,
    bodies: &'static str,
    pub ordinary: bool,
}

impl Clothing {
    pub(super) fn fits(&self, who: Owner) -> bool {
        self.bodies.contains(match who {
            Owner::Lucia => 'L',
            Owner::Jason => 'J',
        })
    }
}
pub(super) fn catalogue() -> &'static BTreeMap<u32, Clothing> {
    static DATA: OnceLock<BTreeMap<u32, Clothing>> = OnceLock::new();
    DATA.get_or_init(|| {
        include_str!("../assets/wardrobe-clothing.tsv")
            .lines()
            .filter(|s| !s.starts_with('#'))
            .map(|s| {
                let mut f = s.split('\t');
                let item = u32::from_str_radix(f.next().unwrap(), 16).unwrap();
                let slot = u32::from_str_radix(f.next().unwrap(), 16).unwrap();
                (
                    item,
                    Clothing {
                        slot,
                        bodies: f.next().unwrap(),
                        ordinary: f.next() == Some("1"),
                    },
                )
            })
            .collect()
    })
}

const WARD: &str = "$0x9098d12e";
const GUID: &str = "$0xb4bfeab1";
const PARENT: &str = "$0xc5730137";
const ITEM: &str = "$0xbe8e255c";
const SLOT: &str = "$0x12ae4287";
const EQUIPPED: &str = "$0x63b44f39";
const PARENTS: &str = "$0xd558e4da";
const ITEMS: &str = "$0xabb1e011";
const IDS: &str = "$0xc17a88eb";
const STATES: &str = "$0xd681b464";
const LAYOUT: &str = "This wardrobe inventory layout cannot be edited.";

fn column<'a>(node: &'a Value, key: &str) -> Result<&'a [Value], String> {
    let col = node.get(key).ok_or(LAYOUT)?;
    if let Some(a) = col.as_array() {
        return Ok(a);
    }
    if !matches!(
        col["$content"].as_str(),
        Some("int_array" | "int64_array" | "char_array")
    ) {
        return Err(LAYOUT.into());
    }
    match col.get("$data") {
        Some(v) => v.as_array().map(Vec::as_slice).ok_or_else(|| LAYOUT.into()),
        None => Ok(&[]),
    }
}
fn guid(v: &Value) -> Option<u64> {
    v.as_u64().or_else(|| v.as_i64().map(|n| n as u64))
}

// A missing ID is normal. A present garment at zero must be made visible.
pub(crate) fn item_unlock(save: &Save, item: u32) -> Result<Option<(u32, String, u8)>, String> {
    let mut result = None;
    for (section, bytes) in save.section_bodies() {
        if ![IDS, STATES]
            .iter()
            .any(|key| bytes.windows(key.len()).any(|s| s == key.as_bytes()))
        {
            continue;
        }
        let v = save.section_json(section)?;
        let base = format!("/$0x7a47cb05/$0x{section:08x}");
        let list = v.pointer(&base).ok_or("Unrecognized unlock table.")?;
        if list[IDS]["$content"] != "int_array" || list[STATES]["$content"] != "char_array" {
            return Err("Unrecognized unlock columns.".into());
        }
        let ids = column(list, IDS)?;
        let states = column(list, STATES)?;
        if ids.len() != states.len() {
            return Err("Incomplete garment unlock table.".into());
        }
        for (index, (id, state)) in ids.iter().zip(states).enumerate() {
            if game_word(id).ok_or("Invalid unlock ID.")? == item {
                let state = state
                    .as_u64()
                    .and_then(|n| u8::try_from(n).ok())
                    .ok_or("Invalid garment unlock state.")?;
                if result
                    .replace((section, format!("{base}/{STATES}/$data/{index}"), state))
                    .is_some()
                {
                    return Err("Ambiguous garment unlock row.".into());
                }
            }
        }
    }
    Ok(result)
}

/// Add one regular garment to a single character, with fresh ID, parent link, registry entry and visibility.
pub(super) fn grant(save: &mut Save, who: Owner, item: u32) -> Result<(), String> {
    grant_with_evidence(save, who, item, false)
}

pub(super) fn grant_collectible_watch(
    save: &mut Save,
    who: Owner,
    item: u32,
) -> Result<(), String> {
    if !matches!(
        (who, item),
        (Owner::Lucia, 0x4a5c93b6) | (Owner::Jason, 0xddaa75d6)
    ) {
        return Err("This watch has no confirmed wardrobe mapping for the character.".into());
    }
    let (_, rows) = inventory_rows(save, who)?;
    if rows.iter().any(|row| row.garment == item) {
        return Ok(());
    }
    grant_with_evidence(save, who, item, true)
}

fn grant_with_evidence(
    save: &mut Save,
    who: Owner,
    item: u32,
    confirmed_collectible: bool,
) -> Result<(), String> {
    let entry = catalogue()
        .get(&item)
        .filter(|e| (e.ordinary || confirmed_collectible) && e.fits(who))
        .ok_or("Choose a supported garment for this character.")?;
    let (nth, rows) = inventory_rows(save, who)?;
    if rows.iter().any(|r| r.garment == item) {
        return Err("This garment is already in the wardrobe.".into());
    }
    let data = save.section_json(INVENTORY)?;
    let path = format!("{INV_PLAYERS}/{nth}");
    let inv = data.pointer(&path).ok_or(LAYOUT)?;
    let owner = match who {
        Owner::Lucia => 0,
        Owner::Jason => 1,
    };
    let new_guid = crate::armory::next_inventory_guid(&data, owner)?;
    for list in [
        "$0xfc8f2620",
        "$0x6ebbccb1",
        "$0xc500ddf4",
        WARD,
        "$0x1085013f",
    ] {
        if column(&inv[list], ITEM)?
            .iter()
            .any(|id| game_word(id) == Some(item))
        {
            return Err("A copy is already stored in this inventory.".into());
        }
    }
    let unique_row =
        |list: &Value, item_id: u32, slot_id: u32, parent: Option<u64>| -> Result<u64, String> {
            let guids = column(list, GUID)?;
            let slots = column(list, SLOT)?;
            let ids = column(list, ITEM)?;
            let idx = column(list, PARENT)?;
            if [guids.len(), slots.len(), idx.len()]
                .iter()
                .any(|n| *n != ids.len())
            {
                return Err(LAYOUT.into());
            }
            let parents = column(inv, PARENTS)?;
            let mut found = None;
            for (i, id) in ids.iter().enumerate() {
                if game_word(id) == Some(item_id) && game_word(&slots[i]) == Some(slot_id) {
                    let p = idx[i]
                        .as_u64()
                        .and_then(|n| usize::try_from(n).ok())
                        .and_then(|i| parents.get(i))
                        .and_then(guid)
                        .ok_or(LAYOUT)?;
                    if parent.is_none_or(|expected| p == expected)
                        && found.replace(guid(&guids[i]).ok_or(LAYOUT)?).is_some()
                    {
                        return Err("Ambiguous wardrobe container.".into());
                    }
                }
            }
            found.ok_or_else(|| "Missing character wardrobe container.".into())
        };
    let root = unique_row(
        &inv["$0x1085013f"],
        game_hash("character"),
        game_hash(if owner == 0 {
            "slotid_character_0"
        } else {
            "slotid_character_1"
        }),
        None,
    )?;
    let wardrobe = unique_row(
        &inv["$0xfc8f2620"],
        game_hash("wardrobe"),
        game_hash("slotid_wardrobe"),
        Some(root),
    )?;
    let parents = column(inv, PARENTS)?;
    let pindex = parents.iter().position(|g| guid(g) == Some(wardrobe));
    let cols = &inv[WARD];
    if cols.as_object().map(|o| o.len()) != Some(7) {
        return Err(LAYOUT.into());
    }
    let mut append = Vec::new();
    let mut empty = Vec::new();
    for (name, v, kind) in [
        (GUID, json!(new_guid as i64), "int64_array"),
        (PARENT, json!(pindex.unwrap_or(parents.len())), "int_array"),
        (ITEM, json!(item), "int_array"),
        (SLOT, json!(entry.slot), "int_array"),
        ("$0xe3fead7a", json!(1), "int64_array"),
        (EQUIPPED, json!(false), "bools"),
        ("$0x9dac6294", json!(0), "int_array"),
    ] {
        let col = &cols[name];
        if column(cols, name)?.len() != rows.len() {
            return Err(LAYOUT.into());
        }
        let base = format!("{path}/{WARD}/{name}");
        if kind == "bools" && col.is_array() {
            append.push((base, v));
        } else if col["$content"] == kind && col.get("$data").is_some() {
            append.push((format!("{base}/$data"), v));
        } else if kind != "bools"
            && col["$content"] == kind
            && col.as_object().map(|o| o.len()) == Some(1)
        {
            empty.push((base, json!({"$content":kind,"$data":[v]})));
        } else {
            return Err(LAYOUT.into());
        }
    }
    if pindex.is_none() {
        append.push((format!("{path}/{PARENTS}/$data"), json!(wardrobe as i64)));
    }
    append.push((
        format!("{path}/{ITEMS}/$data"),
        json!((rows.len() << 4) | 4),
    ));
    let link = item_unlock(save, item)?;
    let mut next = save.clone();
    if !empty.is_empty() {
        next.patch_section(
            INVENTORY,
            &empty
                .iter()
                .map(|(p, v)| (p.as_str(), v.clone()))
                .collect::<Vec<_>>(),
        )?;
    }
    next.append_columns(INVENTORY, &append)?;
    if let Some((sec, p, 0)) = &link {
        next.patch_section(*sec, &[(p.as_str(), json!(15))])?;
    }
    let (_, r) = inventory_rows(&next, who)?;
    if r.strip_suffix(&[WearRow {
        garment: item,
        slot: entry.slot,
        equipped: false,
    }]) != Some(rows.as_slice())
        || item_unlock(&next, item)?.map(|(_, _, s)| s)
            != link.map(|(_, _, s)| if s == 0 { 15 } else { s })
    {
        return Err("Wardrobe ownership failed verification.".into());
    }
    *save = next;
    Ok(())
}

impl Wardrobe {
    fn piece_slot(&self, id: u32) -> Option<u32> {
        self.owned
            .get(&id)
            .copied()
            .or_else(|| catalogue().get(&id).map(|e| e.slot))
    }
    pub(super) fn active_changes_allowed(&self) -> bool {
        self.active_record.is_some() && !OUTFIT_SLOTS.contains(&self.active)
    }
    fn worn_row(&self, item: u32, slot: u32) -> Result<usize, String> {
        let mut matches = self
            .rows
            .iter()
            .enumerate()
            .filter(|(_, r)| r.garment == item && r.slot == slot);
        let i = matches
            .next()
            .ok_or("This garment has no wardrobe row at its clothing slot.")?
            .0;
        if matches.next().is_some() {
            return Err("Duplicate wardrobe rows for this garment.".into());
        }
        Ok(i)
    }
    pub(super) fn change_worn(
        &self,
        save: &mut Save,
        old: Piece,
        new: Piece,
    ) -> Result<(), String> {
        let latest = Wardrobe::read(save, self.owner)?;
        if !self.active_changes_allowed()
            || self.active != latest.active
            || self.active_record != latest.active_record
            || self.rows != latest.rows
        {
            return Err("Reopen the current look before applying this change.".into());
        }
        if old == new {
            return Ok(());
        }
        let (index, look) = self.active_record.as_ref().unwrap();
        if !catalogue()
            .get(&old.garment)
            .is_some_and(|e| e.ordinary && e.fits(self.owner))
        {
            return Err("This outfit piece is available for inspection.".into());
        }
        let entry = catalogue()
            .get(&new.garment)
            .filter(|e| e.ordinary && e.fits(self.owner))
            .ok_or("This garment is not supported for a current-look edit.")?;
        let slot = entry.slot;
        if self.piece_slot(old.garment) != Some(slot)
            || self.piece_slot(new.garment) != Some(slot)
            || !self
                .states
                .get(&new.garment)
                .is_some_and(|choices| choices.contains(&new.state))
        {
            return Err(
                "Choose an owned replacement in the same slot with a known wearing state.".into(),
            );
        }
        let mut matches = look
            .pieces
            .iter()
            .enumerate()
            .filter(|(_, p)| self.piece_slot(p.garment) == Some(slot));
        let (pos, piece) = matches.next().ok_or("No current garment at this slot.")?;
        if *piece != old || matches.next().is_some() {
            return Err("The active outfit has conflicting garments at this slot.".into());
        }
        let old_row = self.worn_row(old.garment, slot)?;
        let new_row = self.worn_row(new.garment, slot)?;
        if !self.rows[old_row].equipped
            || self
                .rows
                .iter()
                .enumerate()
                .any(|(i, r)| r.slot == slot && r.equipped && i != old_row)
        {
            return Err("The outfit and wardrobe equipment flags disagree for this slot.".into());
        }
        let mut next = save.clone();
        let kits = format!("{PLAYERS}/{}/{RECORDS}/{index}/{KITS}", self.player_index);
        let mut expected = look.clone();
        if old_row == new_row {
            next.patch_section(
                APPEARANCE,
                &[(
                    &format!("{kits}/{pos}/{STATE}/$data"),
                    json!(format!("0x{:08x}", new.state)),
                )],
            )?;
            expected.pieces[pos] = new;
        } else {
            expected.pieces.remove(pos);
            expected.pieces.push(new);
            let list:Vec<_>=expected.pieces.iter().map(|p|json!({
                (GARMENT):{"$data":format!("0x{:08x}",p.garment)},(STATE):{"$data":format!("0x{:08x}",p.state)}
            })).collect();
            next.patch_section(APPEARANCE, &[(&kits, Value::Array(list))])?;
            let flags = format!("{INV_PLAYERS}/{}/{WARD}/{EQUIPPED}", self.inventory_index);
            next.patch_section(
                INVENTORY,
                &[
                    (&format!("{flags}/{old_row}"), json!(false)),
                    (&format!("{flags}/{new_row}"), json!(true)),
                ],
            )?;
        }
        let reread = Wardrobe::read(&next, self.owner)?;
        let mut wanted = self.rows.clone();
        wanted[old_row].equipped = false;
        wanted[new_row].equipped = true;
        if reread.active_record.as_ref().map(|(_, r)| r) != Some(&expected) || reread.rows != wanted
        {
            return Err("Current look failed read-back.".into());
        }
        *save = next;
        Ok(())
    }
}

#[cfg(test)]
#[path = "wardrobe_clothing_tests.rs"]
mod tests;
