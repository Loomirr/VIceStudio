//! Body armour ownership, active outfit and stored armour are separate records.
use super::{
    APPEARANCE, GARMENT, INV_PLAYERS, INVENTORY, KITS, Owner, PLAYERS, RECORDS, STATE, game_word,
    hash,
};
use crate::{
    armory::{inventory_rows, validate_inventory},
    save::{Save, game_hash},
    studio_ui,
};
use eframe::egui;
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};

const LISTS: [&str; 5] = [
    "$0xfc8f2620",
    "$0x6ebbccb1",
    "$0xc500ddf4",
    "$0x9098d12e",
    "$0x1085013f",
];
const WARDROBE: usize = 3;
const EQUIPPED: &str = "$0x63b44f39";
const WEAR_STATE: &str = "$0x9dac6294";
const ACTIVE: &str = "$0x6a7e136d";
const PARTS: &str = "$0x5e8a4ee1";
const ARMOUR: &str = "$0x45b925e3";
const MAXIMUM: &str = "$0x9f8e2fa0";
const PART_FLAG: &str = "$0x8034969a";
const CACHED: &str = "$0x65be54f8";
const BASE: u32 = 0x44e21c90;
const STORED_STATE: u32 = 0xeacfba90;
const LIMIT: f64 = 150.0;
const UNKNOWN: &str = "The saved body armour layout could not be verified.";

fn garment_variants(sex: &str) -> [u32; 4] {
    std::array::from_fn(|i| {
        game_hash(&format!(
            "garment_s01_armortorsomilitary_{sex}_000_{:03}",
            i + 1
        ))
    })
}

fn array(column: &Value) -> Option<(&[Value], &'static str)> {
    if let Some(values) = column.as_array() {
        return Some((values, ""));
    }
    if let Some(values) = column.get("$data").and_then(Value::as_array) {
        return Some((values, "/$data"));
    }
    matches!(
        column.get("$content").and_then(Value::as_str),
        Some("int_array" | "int64_array" | "char_array")
    )
    .then_some((&[], "/$data"))
}

fn one<T>(mut matches: impl Iterator<Item = T>) -> Result<T, String> {
    let first = matches.next().ok_or(UNKNOWN)?;
    if matches.next().is_some() {
        return Err(UNKNOWN.into());
    }
    Ok(first)
}

#[derive(Clone, Copy)]
struct VestRow {
    item: u32,
    index: usize,
    equipped: bool,
    wardrobe: bool,
}

#[derive(Clone)]
struct Summary {
    rows: Vec<VestRow>,
    armour: f64,
    max: f64,
    worn: bool,
    equip_verified: bool,
}

struct Layout<'a> {
    inv_path: String,
    inventory: &'a Value,
    player_path: String,
    kits_path: String,
    kits: &'a [Value],
    worn_kit: Option<usize>,
    summary: Summary,
}

fn read<'a>(
    inventory: &'a Value,
    appearance: &'a Value,
    owner: Owner,
) -> Result<Layout<'a>, String> {
    let inventories = inventory
        .pointer(INV_PLAYERS)
        .and_then(Value::as_array)
        .ok_or(UNKNOWN)?;
    let (inv_index, inv) = one(inventories
        .iter()
        .enumerate()
        .filter(|(_, value)| game_word(&value["$0x3e226822"]) == Some(owner.inventory_key())))?;
    let worn_slot = game_hash("slotid_wardrobe_armor_torso");
    let locker_slots = [
        "slotid_locker_armor_01",
        "slotid_locker_armor_02",
        "slotid_locker_armor_03",
    ]
    .map(game_hash);
    let wardrobe_item = game_hash("wardrobe");
    let locker_item = game_hash("container_locker");
    let variants = [garment_variants("fr1"), garment_variants("mr1")];
    let is_vest = |item| {
        [0xc07229a3, 0x6ef3077f].contains(&item)
            || variants.iter().any(|by_actor| by_actor.contains(&item))
    };
    let all_rows = (0..LISTS.len())
        .map(|list| inventory_rows(inv, list))
        .collect::<Result<Vec<_>, _>>()?;
    let mut rows = Vec::new();
    let mut slots = BTreeSet::new();
    for (list, items) in all_rows.iter().enumerate() {
        for row in items {
            let wardrobe = row.slot == worn_slot;
            let locker = locker_slots.contains(&row.slot);
            if !wardrobe && !locker && !is_vest(row.item) {
                continue;
            }
            let parent = all_rows[0].iter().find(|parent| parent.guid == row.parent);
            if list != WARDROBE
                || !is_vest(row.item)
                || (!wardrobe && !locker)
                || row.quantity != 1
                || (locker && row.equipped)
                || !slots.insert(row.slot)
                || parent.is_none_or(|parent| {
                    parent.item != if wardrobe { wardrobe_item } else { locker_item }
                })
                || all_rows
                    .iter()
                    .flatten()
                    .any(|child| child.parent == row.guid)
            {
                return Err("A body armour item has an unexpected slot or inventory link.".into());
            }
            rows.push(VestRow {
                item: row.item,
                index: row.index,
                equipped: row.equipped,
                wardrobe,
            });
        }
    }
    let players = appearance
        .pointer(PLAYERS)
        .and_then(Value::as_array)
        .ok_or(UNKNOWN)?;
    let (player_index, player) = one(players
        .iter()
        .enumerate()
        .filter(|(_, player)| hash(&player["$key"]) == Ok(owner.appearance_key())))?;
    let player_path = format!("{PLAYERS}/{player_index}");
    let active = hash(&player[ACTIVE]["$data"])?;
    let (outfit_index, outfit) = one(player[RECORDS]
        .as_array()
        .ok_or(UNKNOWN)?
        .iter()
        .enumerate()
        .filter(|(_, row)| hash(&row["$key"]) == Ok(active)))?;
    let kits = outfit[KITS].as_array().ok_or(UNKNOWN)?.as_slice();
    let mut worn_kit = None;
    for (index, kit) in kits.iter().enumerate() {
        let item = hash(&kit[GARMENT]["$data"])?;
        if is_vest(item) {
            if hash(&kit[STATE]["$data"])? != BASE
                || worn_kit.replace(index).is_some()
                || !rows.iter().any(|row| row.equipped && row.item == item)
            {
                return Err("The active outfit and the body armour inventory disagree.".into());
            }
        }
    }
    let worn = worn_kit.is_some();
    if worn != rows.iter().any(|row| row.equipped) {
        return Err("The active outfit and the body armour inventory disagree.".into());
    }
    let parts = player[PARTS].as_array().ok_or(UNKNOWN)?;
    if parts.len() != 6 {
        return Err(UNKNOWN.into());
    }
    let mut condition = (0.0, 0.0);
    for (index, part) in parts.iter().enumerate() {
        let a = part[ARMOUR].as_f64().ok_or(UNKNOWN)?;
        let m = part[MAXIMUM].as_f64().ok_or(UNKNOWN)?;
        if part[PART_FLAG].as_bool() != Some(false)
            || !(0.0..=m).contains(&a)
            || (index != 1 && (a != 0.0 || m != 0.0))
            || (index == 1 && m != 0.0 && m != LIMIT)
        {
            return Err(UNKNOWN.into());
        }
        if index == 1 {
            condition = (a, m);
        }
    }
    let (armour, max) = condition;
    if player[CACHED].as_bool() != Some(max != 0.0)
        || (worn && max == 0.0)
        || (max != 0.0 && rows.is_empty())
    {
        return Err("The stored armour and the owned vest records disagree.".into());
    }
    let equip_verified = rows.iter().find(|row| row.wardrobe).is_some_and(|row| {
        variants[usize::from(owner == Owner::Jason)].contains(&row.item)
            && array(&inv[LISTS[WARDROBE]][WEAR_STATE])
                .and_then(|(values, _)| values.get(row.index))
                .and_then(game_word)
                .is_some_and(|state| [BASE, STORED_STATE].contains(&state))
    });
    Ok(Layout {
        inv_path: format!("{INV_PLAYERS}/{inv_index}"),
        inventory: inv,
        player_path,
        kits_path: format!("{PLAYERS}/{player_index}/{RECORDS}/{outfit_index}/{KITS}"),
        kits,
        worn_kit,
        summary: Summary {
            rows,
            armour,
            max,
            worn,
            equip_verified,
        },
    })
}

fn removal(inv: &Value, rows: &[VestRow], root: &str) -> Result<Vec<(String, Value)>, String> {
    let columns = inv[LISTS[WARDROBE]].as_object().ok_or(UNKNOWN)?;
    if columns.len() != 7
        || !columns.contains_key(WEAR_STATE)
        || inventory_rows(inv, WARDROBE)?.len() <= rows.len()
    {
        return Err(UNKNOWN.into());
    }
    let victims: Vec<_> = rows.iter().map(|row| (WARDROBE, row.index)).collect();
    crate::armory::remove_inventory_leaves(inv, root, &victims, &[game_hash("container_locker")])
}

#[derive(Clone, Copy)]
enum Action {
    Refill,
    Wear,
    TakeOff,
    Remove,
}

fn apply(save: &mut Save, owner: Owner, action: Action) -> Result<bool, String> {
    let inventory = save.section_json(INVENTORY)?;
    let appearance = save.section_json(APPEARANCE)?;
    let view = read(&inventory, &appearance, owner)?;
    let status = &view.summary;
    let wardrobe = status.rows.iter().find(|row| row.wardrobe);
    let mut looks = Vec::new();
    let mut inv = Vec::new();
    match action {
        Action::Refill | Action::Wear => {
            if status.rows.is_empty() {
                return Err("This character has no owned vest.".into());
            }
            if matches!(action, Action::Wear) && !status.worn {
                let row = wardrobe
                    .filter(|_| status.equip_verified)
                    .ok_or("Equip requires a supported vest in the wardrobe.")?;
                let mut kits = view.kits.to_vec();
                kits.push(json!({(GARMENT):{"$data":format!("0x{:08x}",row.item)},(STATE):{"$data":format!("0x{BASE:08x}")}}));
                looks.push((view.kits_path.clone(), Value::Array(kits)));
                inv.push((
                    format!(
                        "{}/{}/{EQUIPPED}/{}",
                        view.inv_path, LISTS[WARDROBE], row.index
                    ),
                    Value::from(true),
                ));
                let (_, suffix) =
                    array(&view.inventory[LISTS[WARDROBE]][WEAR_STATE]).ok_or(UNKNOWN)?;
                inv.push((
                    format!(
                        "{}/{}/{WEAR_STATE}{suffix}/{}",
                        view.inv_path, LISTS[WARDROBE], row.index
                    ),
                    Value::from(BASE),
                ));
            }
            // Preparing a previously empty vest also initializes its cached capacity.
            // Wearing a vest that already has capacity keeps its damage.
            if status.max == 0.0 || (matches!(action, Action::Refill) && status.armour != LIMIT) {
                looks.push((
                    format!("{}/{PARTS}/1/{ARMOUR}", view.player_path),
                    Value::from(LIMIT),
                ));
            }
            if status.max == 0.0 {
                looks.push((
                    format!("{}/{PARTS}/1/{MAXIMUM}", view.player_path),
                    Value::from(LIMIT),
                ));
                looks.push((format!("{}/{CACHED}", view.player_path), Value::from(true)));
            }
        }
        Action::TakeOff | Action::Remove => {
            if let Some(index) = view.worn_kit {
                let mut kits = view.kits.to_vec();
                kits.remove(index);
                looks.push((view.kits_path.clone(), Value::Array(kits)));
            }
            if matches!(action, Action::TakeOff) {
                if let Some(row) = wardrobe.filter(|row| row.equipped) {
                    inv.push((
                        format!(
                            "{}/{}/{EQUIPPED}/{}",
                            view.inv_path, LISTS[WARDROBE], row.index
                        ),
                        Value::from(false),
                    ));
                }
            } else if !status.rows.is_empty() {
                inv = removal(view.inventory, &status.rows, &view.inv_path)?;
                if status.max != 0.0 {
                    looks.push((
                        format!("{}/{PARTS}/1/{ARMOUR}", view.player_path),
                        Value::from(0.0),
                    ));
                    looks.push((
                        format!("{}/{PARTS}/1/{MAXIMUM}", view.player_path),
                        Value::from(0.0),
                    ));
                    looks.push((format!("{}/{CACHED}", view.player_path), Value::from(false)));
                }
            }
        }
    }
    let edits: BTreeMap<_, _> = [(APPEARANCE, looks), (INVENTORY, inv)]
        .into_iter()
        .filter(|(_, values)| !values.is_empty())
        .collect();
    if edits.is_empty() {
        return Ok(false);
    }
    let person = usize::from(owner == Owner::Jason);
    if matches!(action, Action::Remove) {
        validate_inventory(&inventory, person)?;
    }
    let mut next = save.clone();
    next.patch_sections(edits.clone())?;
    let new_inventory = next.section_json(INVENTORY)?;
    let new_appearance = next.section_json(APPEARANCE)?;
    for (section, operations) in edits {
        let data = if section == INVENTORY {
            &new_inventory
        } else {
            &new_appearance
        };
        if operations
            .iter()
            .any(|(path, expected)| data.pointer(path) != Some(expected))
        {
            return Err("Body armour field read-back failed.".into());
        }
    }
    let after = read(&new_inventory, &new_appearance, owner)?.summary;
    let valid = match action {
        Action::Refill => after.armour == LIMIT && after.worn == status.worn,
        Action::Wear => {
            after.worn
                && after.max == LIMIT
                && after.armour
                    == if status.max == 0.0 {
                        LIMIT
                    } else {
                        status.armour
                    }
        }
        Action::TakeOff => {
            !after.worn
                && after.armour == status.armour
                && after.max == status.max
                && after.rows.len() == status.rows.len()
        }
        Action::Remove => {
            validate_inventory(&new_inventory, person)?;
            !after.worn && after.rows.is_empty() && after.max == 0.0
        }
    };
    if !valid {
        return Err("The body armour records disagree after editing.".into());
    }
    *save = next;
    Ok(true)
}

#[derive(Default)]
pub(super) struct Panel {
    last: Option<(u64, Owner, Result<Summary, String>)>,
    remove: bool,
    message: String,
}

impl Panel {
    pub(super) fn show(&mut self, ui: &mut egui::Ui, save: &mut Save, owner: Owner) -> bool {
        if self
            .last
            .as_ref()
            .is_none_or(|(revision, who, _)| *revision != save.revision() || *who != owner)
        {
            if self.last.as_ref().is_some_and(|(_, who, _)| *who != owner) {
                self.message.clear();
            }
            self.remove = false;
            let checked = save.section_json(INVENTORY).and_then(|inv| {
                save.section_json(APPEARANCE)
                    .and_then(|look| read(&inv, &look, owner).map(|data| data.summary))
            });
            self.last = Some((save.revision(), owner, checked));
        }
        ui.heading("Body armour");
        let status = match &self.last.as_ref().unwrap().2 {
            Ok(status) => status,
            Err(message) => {
                ui.weak(message);
                return false;
            }
        };
        let locker_count = status.rows.iter().filter(|row| !row.wardrobe).count();
        let mut action = None;
        studio_ui::surface(14).show(ui, |ui| {
            ui.set_min_width(ui.available_width().min(430.0));
            ui.strong(if status.worn { "Worn" } else if status.rows.iter().any(|row| row.wardrobe) { "In wardrobe" } else if locker_count > 0 { "In locker" } else { "No owned vest" });
            ui.label(format!("Saved armour · {:.1} / {:.0}", status.armour, status.max));
            ui.weak(format!("Locker vests · {locker_count}"));
            ui.horizontal_wrapped(|ui| {
                if ui.add_enabled(!status.rows.is_empty() && status.armour < LIMIT, studio_ui::primary(if status.max == 0.0 { "Prepare full armour" } else { "Refill armour" })).clicked() { action = Some(Action::Refill); }
                if status.worn {
                    if ui.button("Take off vest").clicked() { action = Some(Action::TakeOff); }
                } else if ui.add_enabled(status.equip_verified, egui::Button::new("Wear vest")).clicked() { action = Some(Action::Wear); }
                if ui.add_enabled(!status.rows.is_empty(), egui::Button::new("Remove body armour…")).clicked() { self.remove = true; }
            });
            if self.remove {
                ui.weak("Remove this character’s wardrobe and locker vests so you can buy another in-game.");
                ui.horizontal_wrapped(|ui| {
                    if ui.button("Confirm vest removal").clicked() { action = Some(Action::Remove); }
                    if ui.button("Cancel removal").clicked() { self.remove = false; }
                });
            }
        });
        if let Some(action) = action {
            self.remove = false;
            match apply(save, owner, action) {
                Ok(true) => {
                    self.message = "Body armour edit applied to draft.".into();
                    return true;
                }
                Ok(false) => self.message.clear(),
                Err(error) => self.message = error,
            }
        }
        if !self.message.is_empty() {
            ui.label(&self.message);
        }
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const PARENTS: &str = "$0xd558e4da";
    const PARENT: &str = "$0xc5730137";

    fn guid(value: &Value) -> Option<u64> {
        value.as_u64().or_else(|| value.as_i64().map(|i| i as u64))
    }

    fn summary(save: &Save, owner: Owner) -> Summary {
        let inv = save.section_json(INVENTORY).unwrap();
        let looks = save.section_json(APPEARANCE).unwrap();
        read(&inv, &looks, owner).unwrap().summary
    }

}
