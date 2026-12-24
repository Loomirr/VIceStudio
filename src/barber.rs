//! Purchased scalp styles, dyes, and Jason's beard, using attributed item/kit mappings.
use super::{
    APPEARANCE, BASE, Body, KIT, KITS, OUTFIT_SLOTS, PLAYERS, RECORDS, STATE, Save, character_looks,
    face_kits, hash,
};
use crate::{armory, save::game_hash};
use eframe::egui;
use serde_json::{Value, json};
use std::{collections::BTreeMap, sync::OnceLock};

const INVENTORY: u32 = 0xd3f59a5e;
const OWNERS: &str = "/$0x7a47cb05/$0xd3f59a5e/$0x789bdd41";
const MAIN: &str = "$0xfc8f2620";
const BEARD_SLOT: u32 = 0x1eeeb258;
const COLOUR_SLOT: u32 = 0x104ddb0a;
const SCALP_STYLE: u32 = 0x68146fbf;
const SCALP_COLOUR: u32 = 0xc428c925;

struct ScalpChoice {
    body: Body,
    style: bool,
    item: u32,
    name: &'static str,
    evidence: &'static str,
}

pub(super) fn offers_dye(body: Body, id: u32) -> bool {
    scalp_catalogue()
        .iter()
        .any(|item| !item.style && item.evidence == "menu" && item.body == body && item.item == id)
}

fn scalp_catalogue() -> &'static [ScalpChoice] {
    static DATA: OnceLock<Vec<ScalpChoice>> = OnceLock::new();
    DATA.get_or_init(|| {
        include_str!("../assets/scalp-salon.tsv")
            .lines()
            .filter(|line| !line.starts_with('#'))
            .map(|line| {
                let parts: Vec<_> = line.split('\t').collect();
                let [body, kind, id, name, evidence] = parts.as_slice() else {
                    panic!("salon catalogue columns");
                };
                ScalpChoice {
                    body: match *body {
                        "L" => Body::Lucia,
                        "J" => Body::Jason,
                        _ => unreachable!("salon character"),
                    },
                    style: match *kind {
                        "style" => true,
                        "colour" => false,
                        _ => unreachable!("salon category"),
                    },
                    item: u32::from_str_radix(id, 16).expect("salon item ID"),
                    name: if *evidence == "fit" {
                        super::kits().get(&u32::from_str_radix(id, 16).unwrap())
                            .map_or(*name, |kit| kit.name)
                    } else { *name },
                    evidence,
                }
            })
            .collect()
    })
    .as_slice()
}
const BEARDS: &[(&str, u32, u32)] = &[
    ("Heavy Stubble", 0x43987b75, 0x6ce0ddaa),
    ("Light Growth", 0xd1259691, 0xbd527351),
    ("Medium Growth", 0xdf1c327e, 0x7b5b5658),
    ("Patchy Chevron & Goatee", 0xb5a160bd, 0xa2793f3a),
    ("Smart Stubble", 0x96d6a1f0, 0x6527af78),
    ("Wispy Horseshoe & Growth", 0x8b570c29, 0xd4d4a60c),
];
struct Colour {
    name: &'static str,
    item: u32,
    shades: [u32; 4],
}
const COLOURS: &[Colour] = &[
    Colour {
        name: "Blonde Ash",
        item: 0x60f85e8e,
        shades: [0x55df024b, 0x10a378ae, 0x17ac4f72, 0x11ab0a19],
    },
    Colour {
        name: "Dark Chestnut Brown",
        item: 0x83aa2aea,
        shades: [0x1ca0b427, 0x95d358b0, 0xd78b3d56, 0xaa2d3930],
    },
    Colour {
        name: "Intense Jet Black",
        item: 0x922b201d,
        shades: [0x4f935c6b, 0xef637836, 0x515bc092, 0x3821c17d],
    },
    Colour {
        name: "Intense Light Blonde",
        item: 0x458f434e,
        shades: [0x7f232e65, 0x5c4b22e5, 0x89976e69, 0x8d129233],
    },
    Colour {
        name: "Light Brown",
        item: 0x7e926c2d,
        shades: [0x30979494, 0xfe27ba29, 0x5ac72b90, 0xcc90b7fd],
    },
];
const COLOUR_CATALOGUE: &[u32] = &[
    0x0a583c2e, 0x0dd7d3d0, 0x0f893530, 0x14cea566, 0x2b7910ff, 0x30808f68, 0x3233c81b, 0x34e9bb0d,
    0x37c7ec24, 0x3a7a2f01, 0x3c481c27, 0x458f434e, 0x45d17a9b, 0x4c110104, 0x57a81e4c, 0x5b204000,
    0x5dc7f8d4, 0x60f85e8e, 0x637514cf, 0x646dac8e, 0x6d0dc655, 0x70c5acd5, 0x76a70332, 0x7e926c2d,
    0x7f2549e1, 0x83aa2aea, 0x84947373, 0x88b22352, 0x922b201d, 0x95eef727, 0xa1a05ca2, 0xa20bacf8,
    0xa4a8f773, 0xa7316c3c, 0xb5617cb0, 0xbd83d07c, 0xc45d63f4, 0xc498014d, 0xc68cbd2b, 0xcea0725e,
    0xe1a4dcb9, 0xe40e9604, 0xe9320a85, 0xfe4c15fc, 0xff32a24a,
];

fn column_number(value: &Value) -> Option<u64> {
    value.as_i64().map(|n| n as u64).or_else(|| value.as_u64())
}

struct ShopSlot<'a> {
    index: usize,
    owner: &'a Value,
    wardrobe: u64,
    row: Option<armory::InventoryRow>,
}

fn shop_slot(data: &Value, body: Body, slot: u32) -> Result<ShopSlot<'_>, String> {
    let owners = data
        .pointer(OWNERS)
        .and_then(Value::as_array)
        .ok_or("Missing character inventories.")?;
    let owner_index = usize::from(body == Body::Jason);
    let mut matching = owners.iter().enumerate().filter(|(_, node)| {
        column_number(&node["$0x3e226822"])
            .is_some_and(|id| id as u32 == 0xc0000002 + owner_index as u32)
    });
    let (index, owner) = matching.next().ok_or("Missing character inventory.")?;
    if matching.next().is_some() {
        return Err("Ambiguous character inventory.".into());
    }
    let mut rows = (0..5)
        .map(|list| armory::inventory_rows(owner, list))
        .collect::<Result<Vec<_>, _>>()?;
    let main = std::mem::take(&mut rows[0]);
    let containers = &rows[4];
    let mut roots = containers.iter().filter(|row| {
        row.item == game_hash("character")
            && row.slot == game_hash(["slotid_character_0", "slotid_character_1"][owner_index])
    });
    let root = roots.next().ok_or("Missing character container.")?.guid;
    let mut wardrobes = main.iter().filter(|row| {
        row.parent == root
            && row.item == game_hash("wardrobe")
            && row.slot == game_hash("slotid_wardrobe")
    });
    let wardrobe = wardrobes.next().ok_or("Missing character wardrobe.")?.guid;
    if roots.next().is_some() || wardrobes.next().is_some() {
        return Err("Ambiguous character wardrobe.".into());
    }
    let mut existing = main
        .into_iter()
        .filter(|row| row.parent == wardrobe && row.slot == slot);
    let row = existing.next();
    if existing.next().is_some() || row.as_ref().is_some_and(|row| row.quantity != 1) {
        return Err("This salon slot has an unsupported inventory layout.".into());
    }
    Ok(ShopSlot {
        index,
        owner,
        wardrobe,
        row,
    })
}

pub(super) fn current_item(save: &Save, body: Body, slot: u32) -> Result<Option<u32>, String> {
    let data = save.section_json(INVENTORY)?;
    Ok(shop_slot(&data, body, slot)?.row.map(|row| row.item))
}

pub(super) fn sells(body: Body, id: u32, style: bool) -> bool {
    scalp_catalogue().iter().any(|s| s.body == body && s.style == style && s.item == id)
}

/// Every salon style and colour made for this character: item, name, is a style, evidence.
pub(super) fn offers(body: Body) -> impl Iterator<Item = (u32, &'static str, bool, &'static str)> {
    scalp_catalogue().iter().filter(move |s| s.body == body).map(|s| (s.item, s.name, s.style, s.evidence))
}

pub(super) fn scalp_name(body: Body, id: u32) -> Option<&'static str> {
    scalp_catalogue().iter().find(|s|s.body==body && s.style && s.item==id).map(|s|s.name)
}

// A story hair kit conflicts with the purchased scalp row. Only touch the
// single verified salon item, leaving dyes, beard and other equipment alone.
pub(super) fn clear_scalp_for_look(save: &mut Save, body: Body) -> Result<(), String> {
    clear_verified_scalp(save, body, false)
}

pub(super) fn clear_verified_scalp(save: &mut Save, body: Body, kodak: bool) -> Result<(), String> {
    let data = save.section_json(INVENTORY)?;
    let slot = shop_slot(&data, body, SCALP_STYLE)?;
    let Some(row) = slot.row else { return Ok(()) };
    if !scalp_catalogue()
        .iter()
        .any(|s| s.style && s.body == body && s.item == row.item)
        && !face_kits::is_scalp_style(row.item)
        && !(kodak && body == Body::Jason && row.item == 0xc19cac13)
    {
        return Err(format!(
            "Unknown {} hairstyle item {:08X}. No edits applied.",
            body.name(), row.item
        ));
    }
    let edits = armory::remove_inventory_leaves(
        slot.owner,
        &format!("{OWNERS}/{}", slot.index),
        &[(0, row.index)],
        &[],
    )?;
    save.patch_sections(BTreeMap::from([(INVENTORY, edits)]))?;
    if current_item(save, body, SCALP_STYLE)?.is_some() {
        return Err("Could not verify the hairstyle change.".into());
    }
    Ok(())
}

// A single opt-in test on a copy. No generic removal of unknown salon items.
pub(super) fn remove_shaped_stubble(save: &mut Save) -> Result<(), String> {
    let data = save.section_json(INVENTORY)?;
    let slot = shop_slot(&data, Body::Jason, BEARD_SLOT)?;
    let row = slot.row.filter(|r| r.item == 0xaa57d686).ok_or("Expected Shaped Stubble.")?;
    let edits = armory::remove_inventory_leaves(
        slot.owner, &format!("{OWNERS}/{}", slot.index), &[(0, row.index)], &[],
    )?;
    save.patch_sections(BTreeMap::from([(INVENTORY, edits)]))
}

pub(super) fn update_item(
    save: &mut Save,
    body: Body,
    slot: u32,
    item: u32,
) -> Result<bool, String> {
    let data = save.section_json(INVENTORY)?;
    let ShopSlot {
        index,
        owner,
        wardrobe,
        row,
    } = shop_slot(&data, body, slot)?;
    let equipped = row.as_ref().is_some_and(|row| row.equipped);
    if row.as_ref().is_some_and(|row| row.item == item) {
        return Ok(false);
    }
    let guid = armory::next_inventory_guid(&data, usize::from(body == Body::Jason))?;
    let path = format!("{OWNERS}/{index}");
    if let Some(row) = row {
        let parents = owner
            .pointer("/$0xd558e4da/$data")
            .and_then(Value::as_array)
            .ok_or("Missing wardrobe parent links.")?;
        if parents
            .iter()
            .any(|value| column_number(value) == Some(row.guid))
        {
            return Err("The current barber item is referenced by another inventory row.".into());
        }
        save.patch_sections(BTreeMap::from([(
            INVENTORY,
            vec![
                (
                    format!("{path}/{MAIN}/$0xb4bfeab1/$data/{}", row.index),
                    json!(guid as i64),
                ),
                (
                    format!("{path}/{MAIN}/$0xbe8e255c/$data/{}", row.index),
                    json!(item),
                ),
            ],
        )]))?;
    } else {
        let mut updated = owner.clone();
        armory::main_inventory_child(&mut updated, guid, wardrobe, item, slot)?;
        save.patch_sections(BTreeMap::from([(INVENTORY, vec![(path.clone(), updated)])]))?;
    }
    let data = save.section_json(INVENTORY)?;
    let rows = armory::inventory_rows(
        data.pointer(&path)
            .ok_or("Missing character inventory after the edit.")?,
        0,
    )?;
    if !rows.iter().any(|row| {
        row.guid == guid
            && row.parent == wardrobe
            && row.slot == slot
            && row.item == item
            && row.quantity == 1
            && row.equipped == equipped
    }) {
        return Err("Barber inventory edit failed read-back.".into());
    }
    Ok(true)
}

fn kit(id: u32) -> Value {
    json!({(KIT): {"$data": format!("0x{id:08x}")}, (STATE): {"$data": format!("0x{BASE:08x}")}})
}

fn colour_look(kits: &[Value], colour: &Colour) -> Option<Vec<Value>> {
    let ids = kits
        .iter()
        .map(|entry| {
            hash(&entry[STATE]["$data"])?;
            hash(&entry[KIT]["$data"])
        })
        .collect::<Option<Vec<_>>>()?;
    if !ids.iter().copied().any(face_kits::is_scalp_style) {
        return None;
    }
    let is_worn = |id| COLOURS.iter().any(|entry| entry.item == id);
    let is_shade = |id| COLOURS.iter().any(|entry| entry.shades.contains(&id));
    if ids
        .iter()
        .copied()
        .any(|id| COLOUR_CATALOGUE.contains(&id) && !is_worn(id))
    {
        return None;
    }
    let mut worn = ids
        .iter()
        .copied()
        .enumerate()
        .filter(|&(_, id)| is_worn(id));
    let worn_kit = worn.next();
    if worn.next().is_some() {
        return None;
    }
    let shades: Vec<_> = ids
        .iter()
        .copied()
        .enumerate()
        .filter(|&(_, id)| is_shade(id))
        .collect();
    let mut updated = kits.to_vec();
    if worn_kit.is_none() && shades.is_empty() {
        let anchor = ids.iter().copied().rposition(|id| {
            face_kits::is_scalp_style(id)
                || face_kits::is_scalp_colour(id)
                || face_kits::is_beard(id)
        })?;
        updated.splice(
            anchor + 1..anchor + 1,
            std::iter::once(colour.item).chain(colour.shades).map(kit),
        );
    } else if COLOURS.iter().any(|old| {
        worn_kit.is_none_or(|(_, id)| id == old.item)
            && shades.iter().map(|&(_, id)| id).eq(old.shades)
    }) {
        for (index, id) in worn_kit
            .map(|(index, _)| (index, colour.item))
            .into_iter()
            .chain(
                shades
                    .iter()
                    .zip(colour.shades)
                    .map(|(&(index, _), id)| (index, id)),
            )
        {
            updated[index][KIT]["$data"] = json!(format!("0x{id:08x}"));
        }
    } else {
        return None;
    }
    Some(updated)
}

fn recolour(save: &mut Save, colour: &Colour) -> Result<usize, String> {
    edit_looks(save, Body::Jason, |_, kits| colour_look(kits, colour))
}

fn edit_looks(
    save: &mut Save,
    body: Body,
    edit: impl Fn(u32, &[Value]) -> Option<Vec<Value>>,
) -> Result<usize, String> {
    let doc = save.section_json(APPEARANCE)?;
    let players = doc
        .pointer(PLAYERS)
        .and_then(Value::as_array)
        .ok_or("Missing character appearance.")?;
    let mut matching = players
        .iter()
        .enumerate()
        .filter(|(_, entry)| hash(&entry["$key"]) == Some(body.player()));
    let (index, player) = matching.next().ok_or("Missing character appearance.")?;
    if matching.next().is_some() {
        return Err("Ambiguous character appearance.".into());
    }
    let mut eligible = 0;
    let mut edits = Vec::new();
    for (look, row) in player[RECORDS]
        .as_array()
        .ok_or("Missing character looks.")?
        .iter()
        .enumerate()
    {
        if let Some(key) = hash(&row["$key"])
            && !OUTFIT_SLOTS.contains(&key)
            && let Some(kits) = row[KITS].as_array()
            && let Some(updated) = edit(key, kits)
        {
            eligible += 1;
            if &updated != kits {
                edits.push((
                    format!("{PLAYERS}/{index}/{RECORDS}/{look}/{KITS}"),
                    Value::Array(updated),
                ));
            }
        }
    }
    if eligible == 0 {
        return Err("No compatible story looks for this salon choice.".into());
    }
    let count = edits.len();
    if count != 0 {
        save.patch_sections(BTreeMap::from([(APPEARANCE, edits)]))?;
    }
    Ok(count)
}

fn stage(
    save: &mut Save,
    body: Body,
    slot: u32,
    item: u32,
    edit: impl FnOnce(&mut Save) -> Result<usize, String>,
) -> Result<(usize, bool), String> {
    let mut staged = save.clone();
    let looks = edit(&mut staged)?;
    let item_changed = update_item(&mut staged, body, slot, item)?;
    if looks != 0 || item_changed {
        *save = staged;
    }
    Ok((looks, item_changed))
}

#[derive(Default)]
pub(super) struct Panel {
    message: String,
}
impl Panel {
    pub(super) fn show(&mut self, ui: &mut egui::Ui, save: &mut Save) -> bool {
        let mut changed = false;
        crate::studio_ui::group(ui, "Beard", |ui| {
            ui.horizontal_wrapped(|ui| {
                for &(name, item, worn) in BEARDS {
                    if crate::studio_ui::pill(ui, false, name, "").clicked() {
                        let result = stage(save, Body::Jason, BEARD_SLOT, item, |save| face_kits::apply_barber_beard(save, worn));
                        changed = self.report(name, result);
                    }
                }
            });
            ui.add_space(4.);
            ui.label(egui::RichText::new("Beard colour").color(crate::studio_ui::MUTED));
            egui::ScrollArea::vertical().id_salt("beard-colours").max_height(70.).auto_shrink([false, true]).show(ui, |ui| {
                ui.horizontal_wrapped(|ui| {
                    for colour in COLOURS {
                        if crate::studio_ui::pill(ui, false, colour.name, "").clicked() {
                            let result = stage(save, Body::Jason, COLOUR_SLOT, colour.item, |save| recolour(save, colour));
                            changed = self.report(colour.name, result);
                        }
                    }
                });
            });
            if !self.message.is_empty() {
                ui.label(&self.message);
            }
        });
        changed
    }

    fn report(&mut self, name: &str, result: Result<(usize, bool), String>) -> bool {
        let (changed, message) = report_result(name, result);
        self.message = message;
        changed
    }
}

fn report_result(name: &str, result: Result<(usize, bool), String>) -> (bool, String) {
    match result {
        Ok((0, false)) => (false, format!("{name} is already set.")),
        Ok((looks, _)) => (true, format!("{name} staged · {looks} story looks changed")),
        Err(error) => (false, error),
    }
}

/// The looks that hold a character's own body. The outfit slots only hold clothes.
const BODY_LOOKS: [u32; 4] = [super::BASE_LOOK, 0x2750d0b2, 0x13cbed55, 0xa714bf1a];

/// One look with the chosen hair. Every other kit keeps its place and state. A
/// style replaces whatever scalp hair is there, also an NPC's own; a look without
/// hair gets one when `add` is set. None when the look has nothing to change.
fn restyle(kits: &[Value], style: Option<u32>, colour: Option<u32>, add: bool) -> Option<Vec<Value>> {
    let ids = kits
        .iter()
        .map(|entry| {
            hash(&entry[STATE]["$data"])?;
            hash(&entry[KIT]["$data"])
        })
        .collect::<Option<Vec<_>>>()?;
    let hair = |id: &u32| character_looks::is_hair(*id);
    if !ids.iter().any(hair) && !(add && style.is_some()) {
        return None;
    }
    let set = |entry: &Value, id: u32| {
        let mut entry = entry.clone();
        entry[KIT]["$data"] = json!(format!("0x{id:08x}"));
        entry
    };
    let mut updated = Vec::with_capacity(kits.len() + 2);
    let (mut styled, mut coloured) = (false, false);
    for (entry, id) in kits.iter().zip(&ids) {
        match (hair(id), style) {
            (true, Some(style)) if !styled => updated.push(set(entry, style)),
            // A second NPC hair piece belongs to the style being replaced.
            (true, Some(_)) => continue,
            _ if face_kits::is_scalp_colour(*id) => match colour {
                Some(colour) if !coloured => {
                    updated.push(set(entry, colour));
                    coloured = true;
                }
                Some(_) => continue,
                None => updated.push(entry.clone()),
            },
            _ => updated.push(entry.clone()),
        }
        styled |= hair(id);
    }
    // The game keeps the colour directly before the style.
    if let Some(style) = style.filter(|_| !styled) {
        updated.push(kit(style));
    }
    if let Some(colour) = colour.filter(|_| !coloured) {
        let at = updated
            .iter()
            .position(|e| hash(&e[KIT]["$data"]).is_some_and(|id| hair(&id)))
            .unwrap_or(updated.len());
        updated.insert(at, kit(colour));
    }
    Some(updated)
}

/// Give a character a hairstyle and/or colour the way the game stores a haircut:
/// the salon item and every body look name the same style, the worn outfit holds
/// no hair, and the render cache has no hair row. Leaving any of these on an NPC
/// look brings the NPC's own hair back (PS5, Test 277).
pub(super) fn wear(
    save: &mut Save,
    body: Body,
    style: Option<u32>,
    colour: Option<u32>,
) -> Result<(usize, bool), String> {
    if style.is_some_and(|id| !sells(body, id, true)) || colour.is_some_and(|id| !sells(body, id, false)) {
        return Err("Choose a hairstyle or colour made for this character.".into());
    }
    let size = save.byte_len();
    let mut staged = save.clone();
    let mut looks = edit_looks(&mut staged, body, |key, kits| {
        restyle(kits, style, colour, BODY_LOOKS.contains(&key) && !kits.is_empty())
    })?;
    if style.is_some() {
        looks += drop_npc_hair(&mut staged, body, size)?;
    }
    let mut bought = false;
    for (slot, item) in [(SCALP_STYLE, style), (SCALP_COLOUR, colour)] {
        if let Some(item) = item {
            bought |= update_item(&mut staged, body, slot, item)?;
        }
    }
    if looks != 0 || bought {
        *save = staged;
    }
    Ok((looks, bought))
}

/// Remove an NPC's own hair from the worn outfit and empty its render row.
/// Natural saves have neither, so this changes nothing on an ordinary look.
fn drop_npc_hair(save: &mut Save, body: Body, size: usize) -> Result<usize, String> {
    use character_looks::{CACHE, WORN, is_hair};
    let doc = save.section_json(APPEARANCE)?;
    let raw = save.section_bytes(APPEARANCE).ok_or("Missing character appearance.")?;
    let players = doc.pointer(PLAYERS).and_then(Value::as_array).ok_or("Missing character appearance.")?;
    let (at, player) = players
        .iter()
        .enumerate()
        .find(|(_, p)| hash(&p["$key"]) == Some(body.player()))
        .ok_or("Missing character appearance.")?;
    let is = |row: &Value| hash(&row[KIT]["$data"]).is_some_and(is_hair);
    let mut edits: Vec<(std::ops::Range<usize>, Vec<u8>)> = Vec::new();
    let span = |path: &str| -> Result<std::ops::Range<usize>, String> {
        let text = crate::save::raw_at(raw, path)?;
        let start = text.as_ptr() as usize - raw.as_ptr() as usize;
        Ok(start..start + text.len())
    };
    for (r, row) in player[RECORDS].as_array().into_iter().flatten().enumerate() {
        if hash(&row["$key"]) != Some(WORN) || !row[KITS].as_array().is_some_and(|k| k.iter().any(is)) {
            continue;
        }
        let kits: Vec<_> = row[KITS].as_array().unwrap().iter().filter(|k| !is(k)).collect();
        let text = serde_json::to_vec(&kits).map_err(|e| e.to_string())?;
        edits.push((span(&format!("{PLAYERS}/{at}/{RECORDS}/{r}/{KITS}"))?, text));
    }
    if let Some(rows) = player.get(CACHE).and_then(Value::as_array)
        && rows.iter().any(is)
    {
        // Reuse one of the game's own empty rows so positions and layout stay put.
        let empty = rows
            .iter()
            .position(|r| hash(&r[KIT]["$data"]) == Some(0))
            .ok_or("This look has no free render row for the hairstyle.")?;
        let blank = raw[span(&format!("{PLAYERS}/{at}/{CACHE}/{empty}"))?].to_vec();
        for (r, _) in rows.iter().enumerate().filter(|(_, r)| is(r)) {
            edits.push((span(&format!("{PLAYERS}/{at}/{CACHE}/{r}"))?, blank.clone()));
        }
    }
    let count = edits.len();
    if count == 0 {
        return Ok(0);
    }
    edits.sort_by_key(|(range, _)| range.start);
    let mut patched = raw.to_vec();
    for (range, bytes) in edits.into_iter().rev() {
        patched.splice(range, bytes);
    }
    *save = save.with_section_from_draft(APPEARANCE, patched, size)?;
    Ok(count)
}

#[cfg(test)]
fn apply_scalp(save: &mut Save, choice: &ScalpChoice) -> Result<(usize, bool), String> {
    let (style, colour) = if choice.style { (Some(choice.item), None) } else { (None, Some(choice.item)) };
    wear(save, choice.body, style, colour)
}

#[cfg(test)]
mod tests {
    use super::*;


    #[test]
    fn scalp_catalogue_covers_both_characters_with_known_worn_kits() {
        let catalog = scalp_catalogue();
        for (body, style, count) in [
            (Body::Lucia, true, 102),
            (Body::Lucia, false, 79),
            (Body::Jason, true, 130),
            (Body::Jason, false, 79),
        ] {
            let entries: Vec<_> = catalog
                .iter()
                .filter(|entry| entry.body == body && entry.style == style)
                .collect();
            let mut ids = std::collections::BTreeSet::new();
            assert_eq!(entries.len(), count);
            for entry in entries {
                assert!(ids.insert(entry.item));
                assert!(matches!(entry.evidence, "menu" | "fit" | "palette"));
                assert!(entry.evidence == "menu" || (entry.evidence == "fit") == style);
                assert!(if style {
                    face_kits::is_scalp_style(entry.item)
                } else {
                    face_kits::is_scalp_colour(entry.item)
                });
            }
        }
    }

    #[test]
    fn salon_stock_writes_only_the_chosen_inventory_slot_and_reopens() {
        let original = Save::load(include_bytes!("../fixtures/appearance-story.jsav")).unwrap();
        for item in scalp_catalogue() {
            let body = item.body;
            let other = if body == Body::Jason { Body::Lucia } else { Body::Jason };
            let (slot, keep) = if item.style { (SCALP_STYLE, SCALP_COLOUR) } else { (SCALP_COLOUR, SCALP_STYLE) };
            let mut staged = original.clone();
            apply_scalp(&mut staged, item).unwrap();
            let reopened = Save::load(&staged.bytes()).unwrap();
            assert_eq!(current_item(&reopened, body, slot).unwrap(), Some(item.item));
            for (who, key) in [(body, keep), (other, slot), (other, keep)] {
                assert_eq!(current_item(&reopened, who, key).unwrap(), current_item(&original, who, key).unwrap());
            }
        }
    }

    #[test]
    fn salon_hair_replaces_the_own_hair_of_every_npc_look() {
        use character_looks::{CACHE, WORN, is_hair};
        let base = natural_looks();
        check_every_look(&base, 1500);
    }

    #[test]
    #[ignore = "local story slots"]
    fn salon_hair_on_every_npc_look_in_story_slots() {
        // One early slot without a salon item and one late slot with one.
        let slots = crate::character::physique_story_slots();
        for (name, save) in slots.iter().filter(|(n, _)| n.contains("dec21-SARC0014")) {
            println!("{name}");
            let parts = std::env::var("VICE_LOOK_SHARD").ok().and_then(|v| v.split_once('/')?.1.parse().ok()).unwrap_or(1);
            check_every_look(save, 1500 / parts);
        }
    }

    #[test]
    #[ignore = "writes the synthetic practice looks"]
    fn write_appearance_sample() {
        std::fs::write(std::env::var("VICE_LOOKS_OUT").unwrap(), natural_looks().bytes()).unwrap();
    }

    /// The appearance fixture with complete body looks and a game-sized render cache.
    fn natural_looks() -> Save {
        use character_looks::{CACHE, WORN};
        let mut save = Save::load(include_bytes!("../fixtures/appearance-story.jsav")).unwrap();
        let mut doc = save.section_json(APPEARANCE).unwrap();
        for player in doc.pointer_mut(PLAYERS).unwrap().as_array_mut().unwrap() {
            let jason = hash(&player["$key"]) == Some(Body::Jason.player());
            let (head, style) = if jason { (0x1ffa54dc, 0x4c4ecae2) } else { (0x144e6ee3, 0xe8cb50f5) };
            let shade = scalp_catalogue().iter().find(|s| !s.style && s.body == if jason { Body::Jason } else { Body::Lucia }).unwrap().item;
            let row = |key: u32, kits: Vec<Value>| json!({"$key": format!("0x{key:08x}"), (KITS): kits, "$0x890aca98": [], "$0xce95106e": {"$data": "0x00000000"}, "$0xd690d968": 0});
            let body = || vec![kit(head), kit(shade), kit(style)];
            player[RECORDS] = json!([
                row(super::super::BASE_LOOK, body()), row(0x2750d0b2, body()),
                row(WORN, vec![kit(0x11111111)]), row(OUTFIT_SLOTS.iter().copied().find(|s| *s != WORN).unwrap(), vec![kit(0x22222222)]),
            ]);
            for link in ["$0x6a7e136d", "$0x8272bc03"] {
                player[link] = json!({"$data": format!("0x{WORN:08x}")});
            }
            let blank = json!({(KIT): {"$data": "0x00000000"}, "$0xebacf18c": [], "$0xc4d75d79": 0});
            player[CACHE] = json!(vec![blank; 23]);
        }
        save.replace_section(APPEARANCE, serde_json::to_vec(&doc).unwrap()).unwrap();
        save
    }

    fn check_every_look(base: &Save, at_least: usize) {
        use character_looks::{CACHE, WORN, is_hair};
        let hair_of = |list: &Value| -> Vec<u32> {
            list.as_array().into_iter().flatten().filter_map(|k| hash(&k[KIT]["$data"])).filter(|k| is_hair(*k)).collect()
        };
        let (mut looks, mut had_hair) = (0, 0);
        character_looks::every_npc_look(base, |save, body| {
            let pick = |style: bool| scalp_catalogue().iter().find(|s| s.body == body && s.style == style).unwrap().item;
            let (style, colour) = (pick(true), pick(false));
            let player = |save: &Save| {
                let doc = save.section_json(APPEARANCE).unwrap();
                doc.pointer(PLAYERS).unwrap().as_array().unwrap().iter().find(|p| hash(&p["$key"]) == Some(body.player())).unwrap().clone()
            };
            let before = player(save);
            had_hair += usize::from(!hair_of(&before[CACHE]).is_empty());
            let original = save.bytes();
            let mut edited = save.clone();
            wear(&mut edited, body, Some(style), Some(colour)).unwrap();
            let edited = Save::load(&edited.bytes()).unwrap();
            let after = player(&edited);
            assert_eq!(current_item(&edited, body, SCALP_STYLE).unwrap(), Some(style));
            assert_eq!(current_item(&edited, body, SCALP_COLOUR).unwrap(), Some(colour));
            assert!(hair_of(&after[CACHE]).is_empty());
            assert_eq!(after[CACHE].as_array().unwrap().len(), before[CACHE].as_array().unwrap().len());
            for (old, row) in before[RECORDS].as_array().unwrap().iter().zip(after[RECORDS].as_array().unwrap()) {
                let key = hash(&row["$key"]).unwrap();
                let hair = hair_of(&row[KITS]);
                if BODY_LOOKS.contains(&key) && !old[KITS].as_array().unwrap().is_empty() {
                    assert_eq!(hair, [style], "{key:08x}");
                } else if key == WORN {
                    assert!(hair.is_empty());
                } else if OUTFIT_SLOTS.contains(&key) {
                    assert_eq!(old, row, "named outfits stay as they are");
                }
                // Everything that is not scalp hair or its colour survives in order.
                let rest = |r: &Value| -> Vec<Value> {
                    r[KITS].as_array().unwrap().iter().filter(|k| hash(&k[KIT]["$data"]).is_some_and(|k| !is_hair(k) && !face_kits::is_scalp_colour(k))).cloned().collect()
                };
                assert_eq!(rest(old), rest(row));
            }
            for (key, bytes) in save.section_bodies() {
                if ![APPEARANCE, INVENTORY].contains(&key) {
                    assert_eq!(edited.section_bytes(key), Some(bytes));
                }
            }
            // The look is still recognised, repeating changes nothing, and undo is exact.
            character_looks::still_valid(&edited, body);
            let mut again = edited.clone();
            assert_eq!(wear(&mut again, body, Some(style), Some(colour)).unwrap(), (0, false));
            assert_eq!(save.bytes(), original);
            looks += 1;
        });
        println!("{looks} looks, {had_hair} with their own hair");
        assert!(looks > at_least && had_hair > at_least * 2 / 3);
    }

    #[test]
    fn recolours_all_four_existing_shades_without_adding_a_missing_item_kit() {
        let style = scalp_catalogue().iter().find(|item| item.style && item.body == Body::Lucia).unwrap().item;
        let before = &COLOURS[0];
        let after = &COLOURS[2];
        let mut kits: Vec<_> = std::iter::once(style)
            .chain(before.shades)
            .map(kit)
            .collect();
        kits[1][STATE]["$data"] = json!("0x12345678");
        let updated = colour_look(&kits, after).unwrap();
        assert_eq!(updated.len(), 5);
        assert!(
            updated
                .iter()
                .skip(1)
                .map(|value| hash(&value[KIT]["$data"]).unwrap())
                .eq(after.shades)
        );
        assert_eq!(updated[1][STATE], kits[1][STATE]);
        kits[2] = kit(COLOURS[1].shades[1]);
        assert!(colour_look(&kits, after).is_none());
    }


}
