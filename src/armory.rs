//! Native story inventory reader and ammunition writer. Field identities, standard
//! loads and row structure are from Save Garage 1.52.0, engine/{guns,ammo,items,savedit}.py.
use crate::{
    catalog,
    save::{Save, game_hash},
};
use eframe::egui;
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};
#[path = "pockets.rs"]
pub(crate) mod pockets;
#[path = "armory_removal.rs"]
mod removal;
#[path = "armory_weapons.rs"]
mod weapons;
pub(crate) use removal::remove_inventory_leaves;
pub(crate) use weapons::add_child as add_inventory_child;
pub(crate) use weapons::{Row as InventoryRow, rows as inventory_rows};

pub(crate) fn main_inventory_child(
    inv: &mut Value,
    guid: u64,
    parent: u64,
    item: u32,
    slot: u32,
) -> Result<(), String> {
    weapons::add_child(inv, guid, parent, item, slot, 1, false)
}

const INV: u32 = 0xd3f59a5e;
const PLAYERS: &str = "/$0x7a47cb05/$0xd3f59a5e/$0x789bdd41";
const LISTS: [&str; 5] = [
    "$0xfc8f2620",
    "$0x6ebbccb1",
    "$0xc500ddf4",
    "$0x9098d12e",
    "$0x1085013f",
];
const GUID: &str = "$0xb4bfeab1";
const PARENT: &str = "$0xc5730137";
const ITEM: &str = "$0xbe8e255c";
const SLOT: &str = "$0x12ae4287";
const QTY: &str = "$0xe3fead7a";
const FLAG: &str = "$0x63b44f39";
const ITEMS: &str = "$0xabb1e011";
const PARENTS: &str = "$0xd558e4da";
const LAYOUT: &str = "This character’s inventory has an unsupported armory layout.";
const OWNER: [&str; 2] = ["Lucia", "Jason"];

pub(crate) fn next_inventory_guid(data: &Value, owner: usize) -> Result<u64, String> {
    let view = Armory::read(data, owner)?;
    view.next_guid(data).map(|(value, _)| value)
}

pub(crate) fn validate_inventory(data: &Value, owner: usize) -> Result<(), String> {
    let view = Armory::read(data, owner)?;
    let inv = data
        .pointer(PLAYERS)
        .and_then(Value::as_array)
        .and_then(|items| items.get(view.player))
        .ok_or(LAYOUT)?;
    view.checked_registry(inv).map(|_| ())
}

pub(crate) fn held_items(data: &Value, wanted: &BTreeSet<u32>) -> Result<BTreeSet<u32>, String> {
    let inventories = data
        .pointer(PLAYERS)
        .and_then(Value::as_array)
        .ok_or(LAYOUT)?;
    let mut found = BTreeSet::new();
    for inventory in inventories {
        for key in LISTS {
            if let Some(list) = inventory.get(key)
                && list.get(ITEM).is_some()
            {
                for value in column(list, ITEM)? {
                    let item = word(value)?;
                    if wanted.contains(&item) {
                        found.insert(item);
                    }
                }
            }
        }
    }
    Ok(found)
}

pub(crate) fn give_unique_pocket_items(
    save: &mut Save,
    owner: usize,
    requested: &[u32],
) -> Result<usize, String> {
    give_unique_main_items(save, owner, requested, false)
}

pub(crate) fn give_shared_documents(save: &mut Save, requested: &[u32]) -> Result<usize, String> {
    give_unique_main_items(save, 0, requested, true)
}

fn give_unique_main_items(
    save: &mut Save,
    owner: usize,
    requested: &[u32],
    shared_documents: bool,
) -> Result<usize, String> {
    let before = save.section_json(INV)?;
    let wanted: BTreeSet<_> = requested.iter().copied().collect();
    if wanted.len() != requested.len() {
        return Err("The inventory selection includes duplicates.".into());
    }
    let held = held_items(&before, &wanted)?;
    let new: Vec<_> = requested
        .iter()
        .copied()
        .filter(|item| !held.contains(item))
        .collect();
    if new.is_empty() {
        return Ok(0);
    }
    let view = Armory::read(&before, owner)?;
    let (first, _) = view.next_guid(&before)?;
    let path = format!("{PLAYERS}/{}", view.player);
    let mut inv = before.pointer(&path).ok_or(LAYOUT)?.clone();
    if column(&inv, ITEMS)?.len() + new.len() > 5328 {
        return Err("The selected character’s inventory is full.".into());
    }
    let (parent, slot) = if shared_documents {
        let rows = inventory_rows(&inv, 0)?;
        let mut roots = rows
            .iter()
            .filter(|row| row.item == game_hash("sp_player") && row.guid == row.parent);
        let parent = roots
            .next()
            .ok_or("The shared inventory root is missing.")?
            .guid;
        if roots.next().is_some() {
            return Err("The shared inventory root is ambiguous.".into());
        }
        (parent, game_hash("slotid_document"))
    } else {
        (view.character_guid, game_hash("slotid_pocket"))
    };
    for (i, &item) in new.iter().enumerate() {
        let low = (first as u32)
            .checked_add(i as u32)
            .ok_or("The inventory GUID counter is full.")?;
        let guid = (first & 0xffff_ffff_0000_0000) | u64::from(low);
        main_inventory_child(&mut inv, guid, parent, item, slot)?;
    }
    let mut draft = save.clone();
    draft.patch_section(INV, &[(&path, inv.clone())])?;
    let doc = draft.section_json(INV)?;
    validate_inventory(&doc, owner)?;
    let mut expected = before;
    *expected.pointer_mut(&path).ok_or(LAYOUT)? = inv;
    if doc != expected || held_items(&doc, &wanted)? != wanted {
        return Err("The added inventory items failed read-back.".into());
    }
    *save = draft;
    Ok(new.len())
}

struct Ammo {
    key: &'static str,
    name: &'static str,
    full: u32,
}
const AMMO: [Ammo; 10] = [
    Ammo {
        key: "ammo_pistol",
        name: "Pistol",
        full: 100,
    },
    Ammo {
        key: "ammo_revolver",
        name: "Revolver",
        full: 100,
    },
    Ammo {
        key: "ammo_smg",
        name: "SMG",
        full: 300,
    },
    Ammo {
        key: "ammo_rifle",
        name: "Assault rifle",
        full: 300,
    },
    Ammo {
        key: "ammo_shotgun",
        name: "Shotgun",
        full: 100,
    },
    Ammo {
        key: "ammo_sniper",
        name: "Sniper rifle",
        full: 80,
    },
    Ammo {
        key: "ammo_marksman",
        name: "Tactical rifle",
        full: 120,
    },
    Ammo {
        key: "ammo_mg",
        name: "Machine gun",
        full: 200,
    },
    Ammo {
        key: "ammo_minigun",
        name: "Minigun",
        full: 300,
    },
    Ammo {
        key: "ammo_sporting",
        name: "Small game rifle",
        full: 200,
    },
];

fn column<'a>(node: &'a Value, key: &str) -> Result<&'a [Value], String> {
    let v = node.get(key).ok_or(LAYOUT)?;
    if let Some(data) = v.as_array() {
        return Ok(data);
    }
    if !matches!(
        v.get("$content").and_then(Value::as_str),
        Some("int_array" | "int64_array")
    ) {
        return Err(LAYOUT.into());
    }
    match v.get("$data") {
        Some(d) => d.as_array().map(Vec::as_slice).ok_or_else(|| LAYOUT.into()),
        None => Ok(&[]),
    }
}

#[derive(Default)]
pub struct ArmoryPanel {
    owner: usize,
    view: usize,
    kind: usize,
    quantity: u32,
    initial: u32,
    stage_new: bool,
    weapons: weapons::WeaponPicker,
    throwables: weapons::throwables::Panel,
    cached: Option<(u64, Result<Armory, String>)>,
    notice: String,
}

impl ArmoryPanel {
    #[cfg(feature = "ui-capture")]
    pub(crate) fn preview_loadout(&mut self, save: &mut Save) {
        self.owner = 1;
        if std::env::var("VICE_STUDIO_PREVIEW_PAGE").as_deref() == Ok("Weaponsmith finishes") {
            self.weapons.preview_finishes();
        }
        for name in [
            "weaponspec_pistol_civilian_default",
            "weaponspec_pistol_service_default",
        ] {
            weapons::apply(save, self.owner, weapons::stock_assembly(game_hash(name)).unwrap().confirmed(self.owner))
                .expect("populate synthetic armory preview");
        }
    }

    pub fn has_pending(&self) -> bool {
        self.stage_new
            || self.quantity != self.initial
            || self.weapons.has_pending()
            || self.throwables.has_pending()
    }
    fn reset_quantity(&mut self) {
        let old = self
            .cached
            .as_ref()
            .and_then(|(_, v)| v.as_ref().ok())
            .and_then(|v| v.rounds.get(&game_hash(AMMO[self.kind].key)));
        self.quantity = old.map_or(AMMO[self.kind].full, |r| r.quantity);
        self.initial = self.quantity;
        self.stage_new = false;
    }
    pub fn show(&mut self, ui: &mut egui::Ui, save: &mut Save) -> bool {
        let pending = self.has_pending();
        let previous = self.owner;
        crate::studio_ui::surface(10).show(ui, |ui| {
            ui.add_enabled_ui(!pending, |ui| {
                ui.horizontal_wrapped(|ui| {
                    crate::studio_ui::tabs(ui, &mut self.owner, [(0, "Lucia"), (1, "Jason")]);
                    if ui.available_width() < 370. { ui.end_row(); } else { ui.separator(); }
                    crate::studio_ui::tabs(
                        ui,
                        &mut self.view,
                        [(0, "Weapon loadout"), (1, "Ammunition"), (2, "Throwables")],
                    );
                });
            });
        });
        if self.owner != previous {
            self.cached = None;
            self.notice.clear();
            self.weapons = Default::default();
        }
        if self.view == 2 {
            ui.add_space(8.0);
            return self.throwables.show(ui, save, self.owner);
        }
        if self.cached.as_ref().map(|c| c.0) != Some(save.revision()) {
            self.cached = Some((
                save.revision(),
                save.section_json(INV)
                    .and_then(|v| {
                        let mut current = Armory::read(&v, self.owner)?;
                        current.other_character_guns = Armory::read(&v, 1 - self.owner)
                            .and_then(|other| other.instances)
                            .unwrap_or_default();
                        Ok(current)
                    })
                    .map(|mut armory| {
                        armory.discovered = weapons::discoveries(save).unwrap_or_default();
                        armory.locker = weapons::locker_states(save).unwrap_or_default();
                        armory
                    }),
            ));
            self.reset_quantity();
        }
        let view = match &self.cached.as_ref().unwrap().1 {
            Ok(v) => v,
            Err(e) => {
                ui.label(e.as_str());
                return false;
            }
        };
        ui.add_space(8.0);
        if self.view == 0 {
            let action = self.weapons.show(ui, view, self.stage_new || self.quantity != self.initial);
            if self.weapons.take_ammo_request() {
                self.view = 1;
                ui.ctx().request_repaint();
            }
            if let Some(action) = action {
                match weapons::apply(save, self.owner, action) {
                    Ok(()) => {
                        self.weapons.clear_staging();
                        self.notice = match action {
                            weapons::Action::EnableFinish { .. } => {
                                "Enabled the selected owned finish in the shared story locker."
                                    .into()
                            }
                            _ => format!(
                                "Updated {}’s weapon inventory in the draft.",
                                OWNER[self.owner]
                            ),
                        };
                        self.cached = None;
                        return true;
                    }
                    Err(e) => self.notice = e,
                }
            }
            if !self.notice.is_empty() {
                ui.label(&self.notice);
            }
            return false;
        }
        ui.heading("Rounds by weapon type");
        let mut choice = self.kind;
        ui.add_enabled_ui(!pending, |ui| {
            let columns = if ui.available_width() >= 700. { 3 } else { 2 };
            for (row, ammo_types) in AMMO.chunks(columns).enumerate() {
                ui.columns(columns, |cols| {
                    for (column, (ui, ammo)) in cols.iter_mut().zip(ammo_types).enumerate() {
                        let index = row * columns + column;
                        let count = view
                            .rounds
                            .get(&game_hash(ammo.key))
                            .map_or("Not carried".into(), |saved| {
                                format!("{} in save · {} capacity", saved.quantity, ammo.full)
                            });
                        if crate::studio_ui::record_row(
                            ui,
                            ammo.name,
                            &count,
                            crate::studio_ui::Icon::Target,
                            choice == index,
                        )
                        .clicked()
                        {
                            choice = index;
                        }
                    }
                });
            }
        });
        if self.kind != choice {
            self.kind = choice;
            self.reset_quantity();
            self.notice.clear();
        }
        let view = self.cached.as_ref().unwrap().1.as_ref().unwrap();
        let ammo = &AMMO[choice];
        let existing = view.rounds.contains_key(&game_hash(ammo.key));
        let mut applied = false;
        let mut discard = false;
        crate::studio_ui::surface(13).show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.heading(format!("{} ammunition", ammo.name));
            ui.weak(format!(
                "{} in save · up to {} rounds",
                if existing { self.initial } else { 0 },
                ammo.full
            ));
            if !existing {
                ui.checkbox(
                    &mut self.stage_new,
                    format!(
                        "Add {} ammunition to {}’s inventory",
                        ammo.name, OWNER[self.owner]
                    ),
                );
            }
            ui.add_enabled_ui(existing || self.stage_new, |ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.label("Rounds");
                    ui.add(egui::DragValue::new(&mut self.quantity).range(1..=ammo.full));
                    if ui.small_button("Full load").clicked() {
                        self.quantity = ammo.full;
                    }
                });
            });
            let pending = self.stage_new || self.quantity != self.initial;
            ui.horizontal_wrapped(|ui| {
                if ui
                    .add_enabled(
                        pending && (existing || self.stage_new),
                        crate::studio_ui::primary("Apply ammunition to draft"),
                    )
                    .clicked()
                {
                    match view.apply(save, self.kind, self.quantity) {
                        Ok(true) => {
                            self.notice = format!(
                                "{} · {} rounds for {}.",
                                ammo.name, self.quantity, OWNER[self.owner]
                            );
                            applied = true;
                        }
                        Ok(false) => {
                            discard = true;
                        }
                        Err(e) => self.notice = e,
                    }
                }
                if ui
                    .add_enabled(pending, egui::Button::new("Discard"))
                    .clicked()
                {
                    discard = true;
                }
            });
        });
        if discard {
            self.reset_quantity();
            self.notice.clear();
        }
        if applied {
            self.initial = self.quantity;
            self.stage_new = false;
            self.cached = None;
        }
        if !self.notice.is_empty() {
            ui.label(&self.notice);
        }
        applied
    }
}
fn word(v: &Value) -> Result<u32, String> {
    let n = v.as_i64().ok_or(LAYOUT)?;
    if !(i32::MIN as i64..=u32::MAX as i64).contains(&n) {
        return Err(LAYOUT.into());
    }
    Ok(n as u32)
}
fn guid(v: &Value) -> Result<u64, String> {
    v.as_u64()
        .or_else(|| v.as_i64().map(|i| i as u64))
        .ok_or_else(|| LAYOUT.into())
}

#[derive(Clone, Debug, PartialEq)]
struct AmmoRow {
    index: usize,
    guid: u64,
    quantity: u32,
}
struct Armory {
    owner: usize,
    player: usize,
    character_guid: u64,
    quantity_suffix: &'static str,
    instances: Result<Vec<weapons::WeaponInstance>, String>,
    other_character_guns: Vec<weapons::WeaponInstance>,
    locker: BTreeMap<u32, weapons::LockerState>,
    recorded: BTreeSet<u32>,
    discovered: BTreeSet<u32>,
    rounds: BTreeMap<u32, AmmoRow>,
}
impl Armory {
    fn read(data: &Value, owner: usize) -> Result<Self, String> {
        let inventories = data
            .pointer(PLAYERS)
            .and_then(Value::as_array)
            .ok_or(LAYOUT)?;
        let key = *[(0xc0000002u32), (0xc0000003u32)]
            .get(owner)
            .ok_or(LAYOUT)?;
        let mut matches = inventories
            .iter()
            .enumerate()
            .filter(|(_, v)| word(&v["$0x3e226822"]) == Ok(key));
        let (player, inv) = matches.next().ok_or(LAYOUT)?;
        if matches.next().is_some() {
            return Err(LAYOUT.into());
        }
        let root = &inv[LISTS[4]];
        let root_ids = column(root, ITEM)?;
        let root_guids = column(root, GUID)?;
        let root_slots = column(root, SLOT)?;
        if root_ids.len() != root_guids.len() || root_slots.len() != root_ids.len() {
            return Err(LAYOUT.into());
        }
        let root_slot = game_hash(if owner == 0 {
            "slotid_character_0"
        } else {
            "slotid_character_1"
        });
        let mut roots = root_ids.iter().enumerate().filter(|(i, v)| {
            word(v) == Ok(game_hash("character")) && word(&root_slots[*i]) == Ok(root_slot)
        });
        let (index, _) = roots.next().ok_or(LAYOUT)?;
        if roots.next().is_some() {
            return Err(LAYOUT.into());
        }
        let character_guid = guid(&root_guids[index])?;
        let parents = column(inv, PARENTS)?;
        let main = &inv[LISTS[0]];
        let registered = column(inv, ITEMS)?;
        let ids = column(main, ITEM)?;
        let slots = column(main, SLOT)?;
        let guids = column(main, GUID)?;
        let parent = column(main, PARENT)?;
        let qty = column(main, QTY)?;
        let flags = column(main, FLAG)?;
        if [
            slots.len(),
            guids.len(),
            parent.len(),
            qty.len(),
            flags.len(),
        ]
        .iter()
        .any(|n| *n != ids.len())
        {
            return Err(LAYOUT.into());
        }
        let mut rounds = BTreeMap::new();
        for (i, v) in ids.iter().enumerate() {
            let id = word(v)?;
            if !AMMO.iter().any(|a| game_hash(a.key) == id) {
                continue;
            }
            let parent = parent[i]
                .as_u64()
                .and_then(|p| usize::try_from(p).ok())
                .and_then(|p| parents.get(p))
                .ok_or(LAYOUT)?;
            if word(&slots[i])? != game_hash("slotid_ammo") {
                continue;
            }
            let id_in_items = ((i as u64) << 4) | 1;
            if guid(parent)? != character_guid
                || registered
                    .iter()
                    .filter(|v| v.as_u64() == Some(id_in_items))
                    .count()
                    != 1
            {
                return Err(LAYOUT.into());
            }
            let count = qty[i]
                .as_u64()
                .and_then(|n| u32::try_from(n).ok())
                .ok_or(LAYOUT)?;
            if count == 0 || flags[i].as_bool() != Some(false) {
                return Err(LAYOUT.into());
            }
            let row = AmmoRow {
                index: i,
                guid: guid(&guids[i])?,
                quantity: count,
            };
            if rounds.insert(id, row).is_some() {
                return Err("Duplicate ammunition rows for this character.".into());
            }
        }
        let weapons = &inv[LISTS[2]];
        let weapon_ids = column(weapons, ITEM)?;
        let quantity_suffix = if main[QTY].is_array() { "" } else { "/$data" };
        let instances = weapons::instances(inv, character_guid);
        let recorded = weapon_ids.iter().map(word).collect::<Result<_, _>>()?;
        Ok(Self {
            owner,
            player,
            character_guid,
            quantity_suffix,
            instances,
            other_character_guns: Vec::new(),
            locker: BTreeMap::new(),
            recorded,
            discovered: BTreeSet::new(),
            rounds,
        })
    }

    fn checked_registry(&self, inv: &Value) -> Result<(u64, usize), String> {
        let parents = column(inv, PARENTS)?
            .iter()
            .map(guid)
            .collect::<Result<Vec<_>, _>>()?;
        let items = column(inv, ITEMS)?;
        if parents.iter().collect::<BTreeSet<_>>().len() != parents.len() {
            return Err(LAYOUT.into());
        }
        let pindex = parents
            .iter()
            .position(|&p| p == self.character_guid)
            .ok_or(LAYOUT)?;
        // Resolve every registered row and its parent before adding an inventory entry.
        let mut registered = BTreeSet::new();
        let mut existing = BTreeSet::new();
        let mut used_parents = BTreeSet::new();
        let mut root_prefix = None;
        for (list, list_key) in LISTS.iter().enumerate() {
            let node = &inv[*list_key];
            let guids = column(node, GUID)?;
            let parent = column(node, PARENT)?;
            if guids.len() != parent.len() {
                return Err(LAYOUT.into());
            }
            for (i, (g, p)) in guids.iter().zip(parent).enumerate() {
                let g = guid(g)?;
                let p = p
                    .as_u64()
                    .and_then(|n| usize::try_from(n).ok())
                    .and_then(|n| parents.get(n))
                    .ok_or(LAYOUT)?;
                if !existing.insert(g) {
                    return Err(LAYOUT.into());
                }
                registered.insert(((i as u64) << 4) | (list as u64 + 1));
                used_parents.insert(*p);
                if *p == g {
                    if list != 0
                        || column(node, ITEM)?.get(i).and_then(|id| word(id).ok())
                            != Some(game_hash("sp_player"))
                        || root_prefix.replace(g >> 32).is_some()
                    {
                        return Err(LAYOUT.into());
                    }
                }
            }
        }
        let listed = items
            .iter()
            .map(|v| v.as_u64().ok_or(LAYOUT))
            .collect::<Result<BTreeSet<_>, _>>()?;
        if listed != registered
            || listed.len() != items.len()
            || !used_parents.is_subset(&existing)
            || used_parents.len() != parents.len()
        {
            return Err(LAYOUT.into());
        }
        Ok((root_prefix.ok_or(LAYOUT)?, pindex))
    }

    fn next_guid(&self, data: &Value) -> Result<(u64, usize), String> {
        let inventories = data
            .pointer(PLAYERS)
            .and_then(Value::as_array)
            .ok_or(LAYOUT)?;
        let inv = &inventories[self.player];
        if column(inv, ITEMS)?.len() >= 5328 {
            return Err("The inventory is full.".into());
        }
        let (high, pindex) = self.checked_registry(inv)?;
        let mut max_low = 0;
        for inventory in inventories {
            for key in LISTS.iter().copied() {
                if let Some(list) = inventory.get(key) {
                    for value in column(list, GUID)? {
                        let n = guid(value)?;
                        if n >> 32 == high {
                            max_low = max_low.max(n as u32);
                        }
                    }
                }
            }
            if inventory.get(PARENTS).is_some() {
                for p in column(inventory, PARENTS)? {
                    let n = guid(p)?;
                    if n >> 32 == high {
                        max_low = max_low.max(n as u32);
                    }
                }
            }
        }
        let next = (high << 32)
            | max_low
                .checked_add(1)
                .ok_or("The inventory GUID counter is full.")? as u64;
        Ok((next, pindex))
    }

    fn add_columns(
        &self,
        data: &Value,
        item: u32,
        slot: u32,
        quantity: u32,
    ) -> Result<Vec<(String, Value)>, String> {
        let (next, pindex) = self.next_guid(data)?;
        let inv = data
            .pointer(PLAYERS)
            .and_then(|v| v.get(self.player))
            .ok_or(LAYOUT)?;
        let root = format!("{PLAYERS}/{}", self.player);
        let main = &inv[LISTS[0]];
        let n = column(main, ITEM)?.len();
        if main.as_object().map(|o| o.len()) != Some(6) {
            return Err(LAYOUT.into());
        }
        let mut columns = Vec::new();
        for (k, value) in [
            (GUID, json!(next as i64)),
            (PARENT, json!(pindex)),
            (ITEM, json!(item)),
            (SLOT, json!(slot)),
            (QTY, json!(quantity)),
            (FLAG, json!(false)),
        ] {
            let tail = if main[k].is_array() { "" } else { "/$data" };
            columns.push((format!("{root}/{}/{k}{tail}", LISTS[0]), value));
        }
        let suffix = if inv[ITEMS].is_array() { "" } else { "/$data" };
        columns.push((format!("{root}/{ITEMS}{suffix}"), json!((n << 4) | 1)));
        Ok(columns)
    }

    fn apply(&self, save: &mut Save, kind: usize, quantity: u32) -> Result<bool, String> {
        let ammo = AMMO
            .get(kind)
            .ok_or("Choose a supported ammunition type.")?;
        if !(1..=ammo.full).contains(&quantity) {
            return Err(format!("Choose between 1 and {} rounds.", ammo.full));
        }
        let data = save.section_json(INV)?;
        let latest = Self::read(&data, self.owner)?;
        let id = game_hash(ammo.key);
        let old = self.rounds.get(&id);
        if old != latest.rounds.get(&id) || latest.character_guid != self.character_guid {
            return Err("The ammunition changed. Reopen the armory.".into());
        }
        let mut next = save.clone();
        if let Some(row) = old {
            if row.quantity == quantity {
                return Ok(false);
            }
            let path = format!(
                "{PLAYERS}/{}/{}/{QTY}{}/{}",
                latest.player, LISTS[0], latest.quantity_suffix, row.index
            );
            next.patch_section(INV, &[(&path, json!(quantity))])?;
        } else {
            next.append_columns(
                INV,
                &latest.add_columns(&data, id, game_hash("slotid_ammo"), quantity)?,
            )?;
        }
        let after = Self::read(&next.section_json(INV)?, self.owner)?;
        if after.rounds.get(&id).map(|r| r.quantity) != Some(quantity) {
            return Err("Ammunition failed read-back.".into());
        }
        *save = next;
        Ok(true)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const SAMPLE: &[u8] = include_bytes!("../fixtures/armory-story.jsav");
    fn view(s: &Save, owner: usize) -> Armory {
        Armory::read(&s.section_json(INV).unwrap(), owner).unwrap()
    }

    #[test]
    fn new_ammo_and_quantity_roundtrip_scope_to_one_character_and_row() {
        let initial = Save::load(SAMPLE).unwrap();
        let mut save = initial.clone();
        let jason = view(&save, 1);
        let lucia_before = initial
            .section_json(INV)
            .unwrap()
            .pointer(&format!("{PLAYERS}/0"))
            .unwrap()
            .clone();
        assert!(jason.rounds.is_empty());
        assert!(jason.apply(&mut save, 0, 55).unwrap());
        let reopened = Save::load(&save.bytes()).unwrap();
        let before_quantity = reopened.section_json(INV).unwrap();
        let jason = view(&reopened, 1);
        let pistol = &jason.rounds[&game_hash("ammo_pistol")];
        assert_eq!(pistol.quantity, 55);
        assert_eq!(
            before_quantity.pointer(&format!("{PLAYERS}/0")),
            Some(&lucia_before)
        );
        let path = format!("{PLAYERS}/1/{}/{QTY}/$data/{}", LISTS[0], pistol.index);
        assert!(jason.apply(&mut save, 0, 31).unwrap());
        let after = Save::load(&save.bytes()).unwrap();
        let mut expected = before_quantity;
        *expected.pointer_mut(&path).unwrap() = json!(31);
        assert_eq!(after.section_json(INV).unwrap(), expected);
        for id in [0x0635cbd9, 0xdbf71c51, 0x6296c122] {
            assert_eq!(after.section_bytes(id), initial.section_bytes(id));
        }
        assert_eq!(
            view(&after, 1).rounds[&game_hash("ammo_pistol")].guid,
            pistol.guid
        );
        assert_eq!(initial.bytes(), SAMPLE);
    }
    #[test]
    fn stale_out_of_range_duplicate_and_cross_character_ammo_guids() {
        let mut save = Save::load(SAMPLE).unwrap();
        let fresh = view(&save, 0);
        assert!(fresh.apply(&mut save, 0, 0).is_err());
        assert!(fresh.apply(&mut save, 0, 101).is_err());
        assert_eq!(save.bytes(), SAMPLE);
        fresh.apply(&mut save, 0, 100).unwrap();
        let bytes = save.bytes();
        assert!(fresh.apply(&mut save, 0, 30).is_err());
        let lucia = view(&save, 0);
        assert!(!lucia.apply(&mut save, 0, 100).unwrap());
        assert_eq!(save.bytes(), bytes);
        let jason = view(&save, 1);
        jason.apply(&mut save, 1, 20).unwrap();
        let jason = view(&save, 1);
        assert_ne!(
            lucia.rounds[&game_hash("ammo_pistol")].guid,
            jason.rounds[&game_hash("ammo_revolver")].guid
        );
    }
    #[test]
    fn a_corrupt_registry_blocks_ammo_additions() {
        let mut s = Save::load(SAMPLE).unwrap();
        let path = format!("{PLAYERS}/1/{ITEMS}/$data/0");
        s.patch_section(INV, &[(&path, json!(17))]).unwrap();
        let before = s.bytes();
        assert!(view(&s, 1).apply(&mut s, 0, 5).is_err());
        assert_eq!(s.bytes(), before);
    }

    #[test]
    fn owned_weapon_lists_use_the_active_character_and_the_catalogue_id() {
        let mut s = Save::load(SAMPLE).unwrap();
        let id = game_hash("weaponspec_pistol_service_default");
        weapons::apply(&mut s, 0, weapons::stock_assembly(id).unwrap().confirmed(0)).unwrap();
        weapons::apply(
            &mut s,
            0,
            weapons::stock_assembly(game_hash("weaponspec_pistol_tactical_default")).unwrap().confirmed(0),
        )
        .unwrap();
        let path = format!("{PLAYERS}/0/{}/{SLOT}/$data/1", LISTS[2]);
        s.patch_section(
            INV,
            &[(&path, json!(game_hash("slotid_unowned_weapons_0")))],
        )
        .unwrap();
        let weapons = view(&s, 0).instances.unwrap();
        assert_eq!(weapons.len(), 1);
        assert_eq!(weapons[0].id, id);
        assert!(view(&s, 1).instances.unwrap().is_empty());
        assert!(
            catalog::items()
                .iter()
                .any(|p| p.group == "Weapons" && game_hash(&p.id) == id && p.title == "Duke 1922")
        );
    }
}
