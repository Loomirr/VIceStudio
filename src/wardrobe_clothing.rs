//! Format reference: Save Garage 1.52.0 items.py, equip.py and weaponunlocks.py.
use super::*;
use crate::save::game_hash;

pub(super) struct Clothing {
    pub slot: u32,
    bodies: &'static str,
    pub ordinary: bool,
    pub(super) shop_price: Option<u16>,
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
        let mut exceptions = BTreeMap::new();
        for row in include_str!("../assets/wardrobe-clothing.tsv").lines().filter(|r| !r.starts_with('#')) {
            let (key, rule) = row.split_once('\t').expect("wardrobe exception");
            let item = u32::from_str_radix(key, 16).expect("wardrobe item");
            assert!(exceptions.insert(item, rule).is_none());
        }
        let mut clothes = BTreeMap::new();
        for row in include_str!("../assets/garment-identities.tsv").lines().filter(|r| !r.starts_with('#')) {
            let mut fields = row.split('\t');
            let id = u32::from_str_radix(fields.next().unwrap(), 16).unwrap();
            let slot = u32::from_str_radix(fields.next().unwrap(), 16).unwrap();
            let bodies = fields.next().unwrap();
            let source = fields.next().unwrap();
            let price = fields.next().unwrap().parse::<u16>().unwrap();
            assert!(fields.next().is_none() && matches!(bodies, "L" | "J"));
            let shop_price = (price > 0).then_some(price);
            // Protect event merchandise and paired story grants even when sold in a shop.
            // Keep five collectible exceptions and all unverified decisions explicit.
            let ordinary = match (source, exceptions.remove(&id)) {
                ("M" | "G" | "D" | "W", None) => false,
                ("W" | "-", Some("1")) => true,
                ("S" | "-", Some("0")) => false,
                // These menus carry either a separate purchase or a costless
                // transaction. Neither establishes a physical shop price.
                ("C" | "A", None) if shop_price.is_none() => true,
                ("R", None) | ("C", Some("0")) if shop_price.is_none() => false,
                ("S", None) if shop_price.is_some() => true,
                // Story pieces, personal-menu items and paired awards have no shop listing.
                // Do not show a store price when the garment is absent from the shop.
                // U is a personal wardrobe award on a garment that had no
                // stronger rule. It never overrides a protected paired reward.
                // N requires a complete named inventory set with matching
                // personal menus, character, and distinct garment slots.
                // V matches a registered player variation, fitted body and kit category.
                ("P" | "B" | "T" | "U" | "N" | "V", None) if shop_price.is_none() => true,
                // X identifies a complete saved outfit alias in the native catalogue.
                ("E" | "X", None) if shop_price.is_none() => false,
                ("S", Some("omit")) | ("-", None) => continue,
                _ => panic!("inconsistent wardrobe rule for {id:08X}"),
            };
            let entry = Clothing { slot, bodies, ordinary, shop_price };
            assert!(clothes.insert(id, entry).is_none());
        }
        assert!(exceptions.is_empty(), "wardrobe exception missing model evidence");
        // Never allow a truncated exception file to silently enable story grants.
        assert_eq!(clothes.len(), 4805);
        assert_eq!(clothes.values().filter(|g| g.ordinary).count(), 4078);
        clothes
    })
}

#[test]
fn personal_awards_keep_their_owner_and_protected_pairs_stay_locked() {
    let mut counts = [0; 3];
    for row in include_str!("../assets/garment-identities.tsv").lines() {
        let fields: Vec<_> = row.split('\t').collect();
        let [id, slot, body, rule, _] = fields.as_slice() else { continue };
        if !matches!(*rule, "G" | "U") {
            continue;
        }
        let item = &catalogue()[&u32::from_str_radix(id, 16).unwrap()];
        assert_eq!(item.slot, u32::from_str_radix(slot, 16).unwrap());
        assert_eq!(item.fits(Owner::Jason), *body == "J");
        assert_eq!(item.fits(Owner::Lucia), *body == "L");
        if *rule == "G" {
            assert!(!item.ordinary);
            counts[2] += 1;
        } else {
            assert!(item.ordinary && item.shop_price.is_none());
            counts[usize::from(*body == "L")] += 1;
        }
    }
    assert_eq!(counts, [2, 5, 55]);
}

#[test]
fn unpriced_personal_and_named_outfit_entries_keep_exact_fits() {
    let mut totals = [0; 2];
    for line in include_str!("../assets/garment-identities.tsv").lines().skip(1) {
        let fields: Vec<_> = line.split('\t').collect();
        let [id, slot, body, source, price] = fields.as_slice() else { panic!("bad garment row") };
        if !matches!(*source, "B" | "N") {
            continue;
        }
        let row = &catalogue()[&u32::from_str_radix(id, 16).unwrap()];
        assert_eq!(row.slot, u32::from_str_radix(slot, 16).unwrap());
        assert_eq!(row.fits(Owner::Jason), *body == "J");
        assert_eq!(row.fits(Owner::Lucia), *body == "L");
        assert_eq!(*price, "0");
        assert!(row.ordinary && row.shop_price.is_none());
        totals[usize::from(*source == "N")] += 1;
    }
    assert_eq!(totals, [102, 4]);
}

#[test]
fn paired_awards_keep_character_and_slot_without_a_shop_price() {
    let mut slots = BTreeMap::<u32, [u32; 2]>::new();
    for row in include_str!("../assets/garment-identities.tsv").lines() {
        let mut fields = row.split('\t');
        let (Some(id), Some(slot), Some(body), Some("T")) =
            (fields.next(), fields.next(), fields.next(), fields.next())
        else {
            continue;
        };
        let item = &catalogue()[&u32::from_str_radix(id, 16).unwrap()];
        assert_eq!(item.slot, u32::from_str_radix(slot, 16).unwrap());
        assert!(item.ordinary && item.shop_price.is_none());
        assert_eq!(item.fits(Owner::Jason), body == "J");
        assert_eq!(item.fits(Owner::Lucia), body == "L");
        slots.entry(item.slot).or_default()[usize::from(body == "L")] += 1;
    }
    assert_eq!(slots.values().map(|v| v[0]).sum::<u32>(), 29);
    assert!(slots.values().all(|v| v[0] == v[1]));
    // These two Hawaiian designs have different permissions for each protagonist.
    for (jason, lucia) in [(0xcbad5ee9, 0x26c6dbd7), (0x54ddb8be, 0xbb240803)] {
        assert!(!catalogue()[&jason].ordinary);
        assert!(catalogue()[&lucia].ordinary);
    }
}

#[test]
fn accessory_pickups_use_native_owner_and_slot_without_store_price() {
    let mut seen = BTreeSet::new();
    let mut lucia = 0;
    for line in include_str!("../assets/garment-identities.tsv").lines() {
        let fields: Vec<_> = line.split('\t').collect();
        if fields.get(3) != Some(&"A") {
            continue;
        }
        let item = u32::from_str_radix(fields[0], 16).unwrap();
        let garment = &catalogue()[&item];
        assert!(seen.insert(item));
        assert_eq!(garment.slot, u32::from_str_radix(fields[1], 16).unwrap());
        assert!(garment.ordinary && garment.shop_price.is_none());
        assert_eq!(garment.fits(Owner::Lucia), fields[2] == "L");
        assert_eq!(garment.fits(Owner::Jason), fields[2] == "J");
        lucia += usize::from(garment.fits(Owner::Lucia));
    }
    assert_eq!((seen.len(), lucia), (13, 6));
    let left = &catalogue()[&0x0ce0dd79];
    let right = &catalogue()[&0x3cc001cb];
    assert_eq!(left.slot, right.slot);
    assert!(left.fits(Owner::Lucia) && !left.fits(Owner::Jason));
    assert!(right.fits(Owner::Jason) && !right.fits(Owner::Lucia));
}

#[test]
fn clothing_menu_keeps_wardrobe_only_items_and_exceptions_protected() {
    let mut counts = [0; 3];
    for line in include_str!("../assets/garment-identities.tsv").lines().skip(1) {
        let mut fields = line.split('\t');
        let id = u32::from_str_radix(fields.next().unwrap(), 16).unwrap();
        let rule = fields.nth(2).unwrap();
        if !matches!(rule, "C" | "R") {
            continue;
        }
        let garment = &catalogue()[&id];
        assert_eq!(garment.shop_price, None);
        match (rule, garment.ordinary) {
            ("C", true) => counts[0] += 1,
            ("C", false) => counts[1] += 1,
            ("R", false) => counts[2] += 1,
            _ => panic!("unexpected wardrobe permission"),
        }
    }
    assert_eq!(counts, [42, 6, 11]);
}

const WARD: &str = "$0x9098d12e";
const GUID: &str = "$0xb4bfeab1";
const PARENT: &str = "$0xc5730137";
const ITEM: &str = "$0xbe8e255c";
const SLOT: &str = "$0x12ae4287";
const EQUIPPED: &str = "$0x63b44f39";
const WEAR_STATE: &str = "$0x9dac6294";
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

// The table is separate from both inventory and the appearance records.
// Missing rows are normal. Never invent an entry when the game omits one.
fn visit_unlocks(save: &Save, mut visit: impl FnMut(u32,u32,usize,&Value)->Result<(),String>) -> Result<usize,String> {
    let mut tables = 0;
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
        tables += 1;
        for (index, (id, state)) in ids.iter().zip(states).enumerate() {
            visit(game_word(id).ok_or("Invalid unlock ID.")?, section, index, state)?;
        }
    }
    Ok(tables)
}

fn unlock_value(value:&Value) -> Option<u8> {
    value.as_u64().and_then(|n|u8::try_from(n).ok())
}

pub(crate) fn item_unlock(save: &Save, item: u32) -> Result<Option<(u32, String, u8)>, String> {
    let mut result = None;
    visit_unlocks(save, |id, section, index, value| {
        if id == item {
            let state = unlock_value(value).ok_or("Invalid garment unlock state.")?;
            let path = format!("/$0x7a47cb05/$0x{section:08x}/{STATES}/$data/{index}");
            if result.replace((section, path, state)).is_some() {
                return Err("Ambiguous garment unlock row.".into());
            }
        }
        Ok(())
    })?;
    Ok(result)
}

#[derive(Clone,Copy,Debug,Default,PartialEq,Eq)]
pub(super) enum Visibility {
    #[default]
    NoTable,
    Missing,
    Unclear,
    State(u8),
}

#[derive(Default)]
pub(super) struct VisibilityIndex {
    tables: usize,
    rows: BTreeMap<u32,Visibility>,
}

impl VisibilityIndex {
    pub(super) fn read(save:&Save) -> Result<Self,String> {
        let mut rows = BTreeMap::new();
        let tables = visit_unlocks(save, |id,_,_,value| {
            rows.entry(id).and_modify(|state| *state = Visibility::Unclear)
                .or_insert_with(|| unlock_value(value).map_or(Visibility::Unclear,Visibility::State));
            Ok(())
        })?;
        Ok(Self {tables,rows})
    }

    pub(super) fn get(&self,id:u32) -> Visibility {
        if self.tables==0 { return Visibility::NoTable; }
        self.rows.get(&id).copied().unwrap_or(Visibility::Missing)
    }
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
    append_with_visibility(save, who, item, entry.slot, None, AppendVisibility::Grant)
}

// Saved looks supply the exact original wearing state. Their inventory-only link leaves unlocks alone.
pub(super) fn append_item(save: &mut Save, who: Owner, item: u32, slot: u32, saved_state: Option<u32>) -> Result<(), String> {
    append_with_visibility(save, who, item, slot, saved_state, AppendVisibility::Preserve)
}

enum AppendVisibility { Grant, Preserve }

fn append_with_visibility(
    save: &mut Save, who: Owner, item: u32, slot: u32,
    saved_state: Option<u32>, visibility: AppendVisibility,
) -> Result<(), String> {
    let (nth, rows) = inventory_rows(save, who)?;
    if rows.len() >= 4095 {
        return Err("The wardrobe inventory is full.".into());
    }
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
        (SLOT, json!(slot), "int_array"),
        ("$0xe3fead7a", json!(1), "int64_array"),
        (EQUIPPED, json!(false), "bools"),
        (WEAR_STATE, json!(saved_state.unwrap_or_default()), "int_array"),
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
    if column(inv, ITEMS)?.len() >= 4095 {
        return Err("The character inventory is full.".into());
    }
    let link = item_unlock(save, item)?;
    let unlock = matches!(visibility, AppendVisibility::Grant) && matches!(link, Some((_, _, 0)));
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
    if unlock && let Some((sec, p, 0)) = &link {
        next.patch_section(*sec, &[(p.as_str(), json!(15))])?;
    }
    let (_, r) = inventory_rows(&next, who)?;
    if r.strip_suffix(&[WearRow {
        garment: item,
        slot,
        equipped: false,
    }]) != Some(rows.as_slice())
        || item_unlock(&next, item)?.map(|(_, _, s)| s)
            != link.map(|(_, _, s)| if unlock { 15 } else { s })
    {
        return Err("Wardrobe ownership failed verification.".into());
    }
    *save = next;
    Ok(())
}

#[path = "npc_saved_links.rs"]
mod saved_links;
pub(super) use saved_links::OutfitLinks;

/// Store one mapped NPC garment without replacing the active outfit or a saved look.
/// An inventory record alone cannot guarantee that the game lists the item in a shop.
pub(super) fn grant_npc(save: &mut Save, who: Owner, item: u32) -> Result<(), String> {
    let slot = npc_clothing::inventory_slot(who, item)
        .ok_or("No supported wardrobe slot for this piece.")?;
    let other = match who {
        Owner::Jason => Owner::Lucia,
        Owner::Lucia => Owner::Jason,
    };
    let sibling = inventory_rows(save, other)?;
    let mut next = save.clone();
    append_item(&mut next, who, item, slot, None)?;
    let non_inventory = |&(section, _): &(u32, &[u8])| section != INVENTORY;
    if !next.section_bodies().filter(non_inventory).eq(save.section_bodies().filter(non_inventory))
        || sibling != inventory_rows(&next, other)?
        || Wardrobe::read(&next, who)?.owned.get(&item) != Some(&slot)
    {
        return Err("Could not verify this inventory-only change.".into());
    }
    *save = next;
    Ok(())
}

pub(super) fn linked(save: &Save, owner: Owner, id:u32, state:u32)->Result<bool,String>{
    let (nth,rows)=inventory_rows(save,owner)?;
    let slot=wearable(owner,id).ok_or(LAYOUT)?;
    let mut active=rows.iter().enumerate().filter(|(_,r)|r.slot==slot && r.equipped);
    let Some((index,row))=active.next() else {return Ok(false)};
    if row.garment!=id || active.next().is_some(){return Ok(false)}
    let doc=save.section_json(INVENTORY)?;
    let base=format!("{INV_PLAYERS}/{nth}/{WARD}/{WEAR_STATE}/$data/{index}");
    Ok(doc.pointer(&base).and_then(game_word)==Some(state))
}

// The wardrobe keeps a separate last wearing state, including on some
// unequipped items. Preserve the old item's state when switching layers.
pub(super) fn link_npc(
    save: &mut Save, who: Owner, target: u32, state: u32, prior: Option<u32>,
) -> Result<(), String> {
    let slot = wearable(who, target).ok_or(LAYOUT)?;
    let host = who == Owner::Jason && target == super::npc_wear::SOVEREIGN;
    if !host && !npc_clothing::garment_states(who, target).is_some_and(|s| s.contains(&state)){
        return Err("No matching NPC wearing state.".into());
    }
    let (_, before) = inventory_rows(save, who)?;
    let mut next = save.clone();
    if !before.iter().any(|r| r.garment == target) {
        if host { return Err("The Silver Sovereign Pendant must already be in this inventory.".into()); }
        grant_npc(&mut next, who, target)?;
    }
    let (nth, rows) = inventory_rows(&next, who)?;
    let mut copies = rows.iter().enumerate().filter(|(_, r)| r.garment == target);
    let (index, row) = copies.next().ok_or(LAYOUT)?;
    if copies.next().is_some() || row.slot != slot {
        return Err("Ambiguous inventory entry for this piece.".into());
    }
    let mut active = rows.iter().enumerate().filter(|(_,r)| r.slot == slot && r.equipped);
    let old = active.next();
    if active.next().is_some() || old.is_some_and(|(_,r)| {
        Some(r.garment) != prior && !(prior == Some(target)
            && catalogue().get(&r.garment).is_some_and(|g| g.slot==slot && g.fits(who)))
    }) {
        return Err("This layer has a conflicting equipped item. Try an unedited outfit.".into());
    }
    let base = format!("{INV_PLAYERS}/{nth}/{WARD}");
    let mut expected = next.section_json(INVENTORY)?;
    let wardrobe = expected.pointer(&base).ok_or(LAYOUT)?;
    if column(wardrobe,WEAR_STATE)?.len()!=rows.len() || wardrobe[WEAR_STATE]["$content"]!="int_array" {
        return Err(LAYOUT.into());
    }
    if host && game_word(&column(wardrobe,WEAR_STATE)?[index]) != Some(state) {
        return Err("This pendant has no matching wearing state. Equip it normally first.".into());
    }
    let mut edits=vec![(format!("{base}/{EQUIPPED}/{index}"),json!(true)),
                       (format!("{base}/{WEAR_STATE}/$data/{index}"),json!(state))];
    if let Some((other,_)) = old && other != index {
        edits.push((format!("{base}/{EQUIPPED}/{other}"),json!(false)));
    }
    for (path, value) in &edits {
        *expected.pointer_mut(path).ok_or(LAYOUT)?=value.clone();
    }
    next.patch_section(INVENTORY, &edits.iter().map(|(k,v)|(k.as_str(),v.clone())).collect::<Vec<_>>())?;
    if next.section_json(INVENTORY)? != expected {
        return Err("The linked wardrobe entry failed verification.".into());
    }
    *save=next;
    Ok(())
}

pub(super) fn wearable(who: Owner, id: u32) -> Option<u32> {
    catalogue()
        .get(&id)
        .filter(|g| g.ordinary && g.fits(who))
        .map(|g| g.slot)
        .or_else(|| npc_clothing::inventory_slot(who, id))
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
            || !latest.active_has_plain_kits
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
        if wearable(self.owner, old.garment).is_none() {
            return Err("This outfit piece is available for inspection.".into());
        }
        let slot = wearable(self.owner, new.garment)
            .ok_or("This garment is not supported for a current-look edit.")?;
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
        let appearance=save.section_json(APPEARANCE)?;
        let player_path=format!("{PLAYERS}/{}",self.player_index);
        let secondary=format!("{player_path}/$0x8272bc03/$data");
        if appearance.pointer(&secondary).and_then(|p|hash(p).ok())!=Some(self.active) {
            return Err("The current outfit links disagree. Choose an unsaved outfit first.".into());
        }
        // Keep the original rendering payload when the same NPC piece is
        // chosen from the general picker instead of the dedicated panel.
        if super::npc_wear::direct_states(self.owner,new.garment).is_some_and(|s|s.contains(&new.state)) {
            return super::npc_wear::wear_rendered(save,self.owner,new);
        }
        let mut next = save.clone();
        let kits = format!("{player_path}/{RECORDS}/{index}/{KITS}");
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
        }
        // The game records a wearing state for the equipped row as well
        // as the outfit. Leave the old item's last-used state intact.
        let base = format!("{INV_PLAYERS}/{}/{WARD}", self.inventory_index);
        let inv = save.section_json(INVENTORY)?;
        let ward=inv.pointer(&base).ok_or(LAYOUT)?;
        let states=column(ward,WEAR_STATE)?;
        if ward[WEAR_STATE]["$content"]!="int_array" || states.len()!=self.rows.len()
            || game_word(&states[new_row]).is_none() {
            return Err(LAYOUT.into());
        }
        let old_flag=format!("{base}/{EQUIPPED}/{old_row}");
        let new_flag=format!("{base}/{EQUIPPED}/{new_row}");
        let new_state=format!("{base}/{WEAR_STATE}/$data/{new_row}");
        let mut edits=Vec::<(&str,Value)>::new();
        if old_row!=new_row{
            edits.push((&old_flag,json!(false)));
            edits.push((&new_flag,json!(true)));
        }
        if game_word(&states[new_row])!=Some(new.state) {
            edits.push((&new_state,json!(new.state)));
        }
        if !edits.is_empty(){next.patch_section(INVENTORY,&edits)?;}
        let reread = Wardrobe::read(&next, self.owner)?;
        let mut wanted = self.rows.clone();
        wanted[old_row].equipped = false;
        wanted[new_row].equipped = true;
        if reread.active_record.as_ref().map(|(_, r)| r) != Some(&expected) || reread.rows != wanted
            || !linked(&next,self.owner,new.garment,new.state)?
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
