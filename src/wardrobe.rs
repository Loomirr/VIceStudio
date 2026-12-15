//! Named story outfits in the PlayerAppearance section. An edit changes one record.
//! Format reference: Save Garage 1.52.0, outfits.py, equip.py and wearstates.py.
use crate::save::Save;
pub(crate) use clothing::item_unlock;
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::OnceLock;

const APPEARANCE: u32 = 0x9653b39d;
const INVENTORY: u32 = 0xd3f59a5e;
const PLAYERS: &str = "/$0x7a47cb05/$0x9653b39d/$0x32fe6867";
const INV_PLAYERS: &str = "/$0x7a47cb05/$0xd3f59a5e/$0x789bdd41";
const RECORDS: &str = "$0x05d6ce7c";
const KITS: &str = "$0xfb5bb20d";
const GARMENT: &str = "$0x65121749";
const STATE: &str = "$0x3eaddcd7";
const LABEL: &str = "$0xce95106e";
const FLAG: &str = "$0xd690d968";
const GENERIC: u32 = 0xcbe62f7c;
const HIDDEN: u32 = 0xa1205245;
pub(crate) const OUTFIT_SLOTS: [u32; 11] = [
    0x563e915a, 0x6d89bedc, 0x880274e1, 0x9c0b9d3b, 0x9dc7a0b3, HIDDEN, 0xb8a05664, 0xca6379ea,
    0xe251a9c6, 0xfd375f91, 0xfefd631d,
];

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Default, Debug, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
enum Owner {
    #[default]
    Lucia,
    Jason,
}

impl Owner {
    fn name(self) -> &'static str {
        match self {
            Self::Lucia => "lucia",
            Self::Jason => "jason",
        }
    }
    fn appearance_key(self) -> u32 {
        match self {
            Self::Lucia => 0xd058819f,
            Self::Jason => 0x072b3ff4,
        }
    }
    fn inventory_key(self) -> u32 {
        match self {
            Self::Lucia => 0xc0000002,
            Self::Jason => 0xc0000003,
        }
    }
}

pub(crate) fn grant_collectible_watch(save: &mut Save, item: u32) -> Result<(), String> {
    let owner = match item {
        0x4a5c93b6 => Owner::Lucia,
        0xddaa75d6 => Owner::Jason,
        _ => return Err("This collectible watch has no confirmed wardrobe mapping.".into()),
    };
    clothing::grant_collectible_watch(save, owner, item)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Ord, PartialOrd)]
struct Piece {
    garment: u32,
    state: u32,
}

#[derive(Clone, PartialEq, Eq, Debug)]
struct Outfit {
    pieces: Vec<Piece>,
    label: u32,
    flag: u64,
}

impl Outfit {
    fn blank() -> Self {
        Self {
            pieces: Vec::new(),
            label: GENERIC,
            flag: 0,
        }
    }
    fn empty(&self) -> bool {
        self.label == 0 && self.pieces.is_empty() && self.flag == 0
    }

    #[cfg(test)]
    fn jason_mascot() -> Self {
        presets()
            .iter()
            .find(|p| p.id == "j-9dc7a0b3")
            .unwrap()
            .outfit
            .clone()
    }
}

struct Preset {
    id: &'static str,
    owner: Owner,
    name: String,
    outfit: Outfit,
    required: Vec<u32>,
}

fn story_titles() -> &'static BTreeMap<u32, &'static str> {
    static TITLES: OnceLock<BTreeMap<u32, &'static str>> = OnceLock::new();
    TITLES.get_or_init(|| include_str!("../assets/story-titles.tsv").lines().map(|line| {
        let (id, name) = line.split_once('\t').expect("story title columns");
        (u32::from_str_radix(id, 16).expect("story title key"), name)
    }).collect())
}

// A costume may require a roster item outside the clothing browser or an
// equippable wardrobe item outside the roster. Check both in outfit order.
// Only the named costume menu uses this rule. Ordinary story looks carry
// their own inventory requirements.
fn costume_requirements(owner: Owner, pieces: &[Piece], roster: &[u32]) -> Vec<u32> {
    let garments = clothing::catalogue();
    assert!(roster.iter().all(|id| pieces.iter().any(|p| p.garment == *id)));
    pieces.iter().map(|p| p.garment)
        .filter(|id| roster.contains(id) || garments.get(id).is_some_and(|g| g.fits(owner)))
        .collect()
}

fn presets() -> &'static [Preset] {
    static PRESETS: OnceLock<Vec<Preset>> = OnceLock::new();
    PRESETS.get_or_init(|| {
        fn hash(text: &str) -> u32 {
            u32::from_str_radix(text, 16).expect("bundled wardrobe hash")
        }
        fn columns<const N: usize>(line: &'static str) -> [&'static str; N] {
            line.split('\t')
                .collect::<Vec<_>>()
                .try_into()
                .expect("bundled wardrobe columns")
        }
        // Keep compatibility IDs and display order separate from native appearance records.
        let mut native = BTreeMap::new();
        for line in include_str!("../assets/mission-looks.tsv").lines() {
            let [key, who, label, flag, pieces, required] = columns(line);
            assert!(native.insert(key, [who, label, flag, pieces, required]).is_none());
        }
        // Special looks use game text. Number repeated titles independently for each
        // character, in menu order. Story variations have their own full captions.
        let mut captions = BTreeMap::new();
        for line in include_str!("../assets/mission-captions.tsv").lines() {
            let [label, title] = columns(line);
            assert!(!title.is_empty() && captions.insert(label, title).is_none());
        }
        let mut totals = BTreeMap::new();
        let specials: Vec<_> = include_str!("../assets/outfit-presets.tsv")
            .lines()
            .filter(|s| !s.is_empty() && !s.starts_with('#'))
            .map(|line| {
                let [key, id, title, override_flag] =
                    columns(line.strip_prefix('@').expect("special look reference"));
                let [who, label, flag, parts, requirements] =
                    native.remove(key).expect("unique special look");
                let label = if title == "=" { label } else { title };
                // The registered game profiles have no nonzero flag. Keep
                // this single compatibility value bound to the exact look.
                let flag = match (override_flag, key, who, title, flag) {
                    ("=", _, _, _, value) => value,
                    ("1", "f641074e8091916b", "lucia", "=", "0") => "1",
                    _ => panic!("invalid special outfit flag override"),
                };
                let name = captions[label];
                *totals.entry((who, name)).or_insert(0usize) += 1;
                [who, id, name, label, flag, parts, requirements]
            })
            .collect();
        assert!(native.is_empty(), "unreferenced special look");
        let mut seen = BTreeMap::new();
        specials.into_iter().map(|row| (row, true))
            .chain(include_str!("../assets/outfit-story.tsv").lines()
                .filter(|line| !line.starts_with('#') && !line.is_empty())
                .map(|line| (columns(line), false)))
            .map(|([who, id, name, label, flag, parts, requirements], special)| {
                let name = if special && totals[&(who, name)] > 1 {
                    let index = seen.entry((who, name)).or_insert(0usize);
                    *index += 1;
                    format!("{name} · {index}")
                } else {
                    name.to_owned()
                };
                let owner = match who {
                    "jason" => Owner::Jason,
                    "lucia" => Owner::Lucia,
                    _ => unreachable!("bundled wardrobe character"),
                };
                let pieces: Vec<Piece> = parts
                    .split(',')
                    .map(|part| {
                        let (garment, state) =
                            part.split_once(':').expect("bundled wardrobe piece");
                        Piece {
                            garment: hash(garment),
                            state: hash(state),
                        }
                    })
                    .collect();
                let mut required: Vec<u32> = requirements
                    .split(',')
                    .filter(|s| !s.is_empty())
                    .map(hash)
                    .collect();
                if special {
                    required = costume_requirements(owner, &pieces, &required);
                }
                Preset {
                    id,
                    owner,
                    name,
                    outfit: Outfit {
                        pieces,
                        label: hash(label),
                        flag: flag.parse().expect("bundled wardrobe flag"),
                    },
                    required,
                }
            })
            .collect()
    })
}

#[derive(Clone)]
struct Slot {
    key: u32,
    number: usize,
    index: usize,
    record: Outfit,
}

struct Wardrobe {
    recovered: BTreeMap<u32,recovered::Accessory>,
    owner: Owner,
    player_index: usize,
    active: u32,
    active_record: Option<(usize, Outfit)>,
    active_has_plain_kits: bool,
    labels: BTreeSet<u32>,
    inventory_index: usize,
    rows: Vec<WearRow>,
    slots: Vec<Slot>,
    hidden_occupied: bool,
    owned: BTreeMap<u32, u32>,
    states: BTreeMap<u32, BTreeSet<u32>>,
}

fn hash(value: &Value) -> Result<u32, String> {
    let hex = value
        .as_str()
        .and_then(|s| s.strip_prefix("0x"))
        .filter(|s| s.len() == 8)
        .ok_or("Invalid hash in outfit record.")?;
    u32::from_str_radix(hex, 16).map_err(|_| "Invalid hash in outfit record.".into())
}

fn parse_record(row: &Value) -> Result<Outfit, String> {
    let pieces = row[KITS]
        .as_array()
        .ok_or("This outfit has an unsupported piece list.")?
        .iter()
        .map(|k| {
            if k.as_object().map(|o| o.len()) != Some(2)
                || [GARMENT, STATE]
                    .iter()
                    .any(|key| k[*key].as_object().map(|o| o.len()) != Some(1))
            {
                return Err("This save uses an unknown outfit-piece layout.".into());
            }
            Ok(Piece {
                garment: hash(&k[GARMENT]["$data"])?,
                state: hash(&k[STATE]["$data"])?,
            })
        })
        .collect::<Result<Vec<_>, String>>()?;
    Ok(Outfit {
        pieces,
        label: hash(&row[LABEL]["$data"])?,
        flag: row[FLAG].as_u64().ok_or("Invalid outfit flag.")?,
    })
}

fn game_word(v: &Value) -> Option<u32> {
    v.as_u64().and_then(|n| u32::try_from(n).ok()).or_else(|| {
        v.as_i64()
            .and_then(|n| i32::try_from(n).ok())
            .map(|n| n as u32)
    })
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct WearRow {
    garment: u32,
    slot: u32,
    equipped: bool,
}

fn inventory_rows(save: &Save, who: Owner) -> Result<(usize, Vec<WearRow>), String> {
    let data = save.section_json(INVENTORY)?;
    let mut players = data
        .pointer(INV_PLAYERS)
        .and_then(Value::as_array)
        .ok_or("No character inventory in this save.")?
        .iter()
        .enumerate()
        .filter(|(_, v)| game_word(&v["$0x3e226822"]) == Some(who.inventory_key()));
    let (index, player) = players.next().ok_or("No inventory for this character.")?;
    let wardrobe = &player["$0x9098d12e"];
    if players.next().is_some() {
        return Err("Ambiguous character inventory.".into());
    }
    fn column<'a>(w: &'a Value, key: &str) -> Result<&'a [Value], String> {
        let col = w[key]
            .as_object()
            .ok_or("Unrecognized wardrobe inventory.")?;
        match col.get("$data") {
            Some(v) => v
                .as_array()
                .map(Vec::as_slice)
                .ok_or_else(|| "Unrecognized wardrobe inventory.".into()),
            None if col.get("$content").and_then(Value::as_str) == Some("int_array") => Ok(&[]),
            None => Err("Unrecognized wardrobe inventory.".into()),
        }
    }
    let ids = column(wardrobe, "$0xbe8e255c")?;
    let slots = column(wardrobe, "$0x12ae4287")?;
    let flags = wardrobe["$0x63b44f39"]
        .as_array()
        .ok_or("Unknown wardrobe equipment flags.")?;
    if ids.len() != slots.len() || ids.len() != flags.len() {
        return Err("Incomplete wardrobe inventory.".into());
    }
    let rows = ids
        .iter()
        .zip(slots)
        .zip(flags)
        .map(|((id, slot), flag)| {
            Ok(WearRow {
                garment: game_word(id).ok_or("Invalid wardrobe item.")?,
                slot: game_word(slot).ok_or("Invalid wardrobe slot.")?,
                equipped: flag.as_bool().ok_or("Invalid wardrobe equipment flag.")?,
            })
        })
        .collect::<Result<_, String>>()?;
    Ok((index, rows))
}

// A renderable style is not permission to add a garment. Intersect game
// states with the matching player's inventory catalogue or existing record.
fn source_states() -> &'static BTreeMap<u32, BTreeSet<u32>> {
    static STATES: OnceLock<BTreeMap<u32, BTreeSet<u32>>> = OnceLock::new();
    STATES.get_or_init(|| {
        let mut table = BTreeMap::new();
        for line in include_str!("../assets/model-states.tsv").lines() {
            let mut fields = line.split('\t').map(|v| u32::from_str_radix(v, 16).expect("game style ID"));
            let id = fields.next().expect("garment ID");
            let values: BTreeSet<_> = fields.collect();
            assert!(!values.is_empty() && !values.contains(&0));
            assert!(table.insert(id, values).is_none());
        }
        table
    })
}

fn player_states(owner: Owner) -> &'static BTreeMap<u32, BTreeSet<u32>> {
    type Styles = BTreeMap<u32, BTreeSet<u32>>;
    static LUCIA: OnceLock<Styles> = OnceLock::new();
    static JASON: OnceLock<Styles> = OnceLock::new();
    let index = match owner { Owner::Lucia => &LUCIA, Owner::Jason => &JASON };
    index.get_or_init(|| source_states().iter()
        .filter(|(key, _)| clothing::catalogue().get(key).is_some_and(|row| row.fits(owner)))
        .map(|(&key, known)| (key, known.clone()))
        .collect())
}

pub(super) fn preferred_style(values: &BTreeSet<u32>) -> Option<&u32> {
    values.get(&0x44e21c90).or_else(|| values.first())
}

impl Wardrobe {
    fn read(save: &Save, owner: Owner) -> Result<Self, String> {
        let appearance = save
            .section_json(APPEARANCE)
            .map_err(|_| "This save has no readable character outfit section.")?;
        let players = appearance
            .pointer(PLAYERS)
            .and_then(Value::as_array)
            .ok_or("This save has no saved outfits.")?;
        let mut found = players
            .iter()
            .enumerate()
            .filter(|(_, p)| hash(&p["$key"]) == Ok(owner.appearance_key()));
        let (player_index, player) = found.next().ok_or("This character has no outfit record.")?;
        if found.next().is_some() {
            return Err("Ambiguous character outfit records.".into());
        }
        let active = hash(&player["$0x6a7e136d"]["$data"])?;
        let records = player[RECORDS]
            .as_array()
            .ok_or("Unsupported saved-outfit layout.")?;
        let mut slots = Vec::new();
        let mut keys = BTreeSet::new();
        let mut states = player_states(owner).clone();
        let mut hidden_occupied = false;
        let mut active_record = None;
        let mut active_has_plain_kits = false;
        let mut labels: BTreeSet<_> = presets()
            .iter()
            .filter(|p| p.owner == owner)
            .map(|p| p.outfit.label)
            .chain(story_titles().keys().copied())
            .chain([GENERIC])
            .collect();
        for (index, row) in records.iter().enumerate() {
            let key = hash(&row["$key"])?;
            if !keys.insert(key) {
                return Err("Duplicate saved-outfit key.".into());
            }
            let record = parse_record(row)?;
            if record.label != 0 {
                labels.insert(record.label);
            }
            if key == active {
                active_record = Some((index, record.clone()));
                active_has_plain_kits = row["$0x890aca98"].as_array().is_some_and(Vec::is_empty);
            }
            for p in &record.pieces {
                states.entry(p.garment).or_default().insert(p.state);
            }
            if let Some(position) = OUTFIT_SLOTS.iter().position(|s| s == &key) {
                if !row["$0x890aca98"].as_array().is_some_and(Vec::is_empty) {
                    return Err("This slot uses an unsupported outfit layout.".into());
                }
                if key == HIDDEN {
                    hidden_occupied = !record.empty();
                } else {
                    slots.push(Slot {
                        key,
                        number: position + 1,
                        index,
                        record,
                    });
                }
            }
        }
        if slots.len() != 10 || !keys.contains(&HIDDEN) {
            return Err("Incomplete saved-outfit slot table.".into());
        }
        let (inventory_index, rows) = inventory_rows(save, owner)?;
        let mut owned = BTreeMap::new();
        for r in &rows {
            // Prefer this item's catalogue wardrobe slot over a second copy in a locker.
            let slot = owned.entry(r.garment).or_insert(r.slot);
            if clothing::catalogue()
                .get(&r.garment)
                .is_some_and(|entry| entry.slot == r.slot)
            {
                *slot = r.slot;
            }
        }
        for (&id,&slot) in &owned {
            if npc_clothing::inventory_slot(owner,id)==Some(slot) && let Some(known)=npc_clothing::garment_states(owner,id) {
                states.entry(id).or_default().extend(known);
            }
        }
        for &id in owned.keys() {
            if !states.contains_key(&id) && !clothing::catalogue().contains_key(&id)
                && let Some(known) = source_states().get(&id)
                && !npc_clothing::archive().contains_key(&id)
            {
                states.insert(id, known.clone());
            }
        }
        let recovered = recovered::read(save,owner,player);
        for (&id,entry) in &recovered {
            states.entry(id).or_default().extend(&entry.states);
        }
        Ok(Self {
            owner,
            recovered,
            player_index,
            active,
            active_record,
            active_has_plain_kits,
            labels,
            inventory_index,
            rows,
            slots,
            hidden_occupied,
            owned,
            states,
        })
    }

    fn apply(
        &self,
        save: &mut Save,
        key: u32,
        expected: &Outfit,
        new: &Outfit,
    ) -> Result<(), String> {
        let target = self
            .slots
            .iter()
            .find(|s| s.key == key)
            .ok_or("Choose a listed outfit.")?;
        if target.record != *expected {
            return Err("The outfit changed. Reopen this slot.".into());
        }
        if key == self.active {
            return Err("The character is wearing this slot. Choose another outfit.".into());
        }
        if expected == new {
            return Ok(());
        }
        if new.pieces.is_empty() || new.pieces.len() > 60 {
            return Err("Choose between 1 and 60 pieces.".into());
        }
        if expected.empty()
            && self.hidden_occupied
            && self.slots.iter().filter(|s| !s.record.empty()).count() >= 9
        {
            return Err(
                "This character already has ten outfits, including the hidden slot.".into(),
            );
        }
        let preset = self.preset_for(new);
        if let Some(missing) =
            preset.and_then(|p| p.required.iter().find(|id| !self.owned.contains_key(id)))
        {
            return Err(format!(
                "This preset needs wardrobe item {missing:08X} in this character’s inventory."
            ));
        }
        let exact_template = preset.is_some() || self.slots.iter().any(|s| s.record == *new);
        let exact_npc_outfit = npc_clothing::is_outfit(self.owner, &new.pieces);
        let current_kits = self.active_has_plain_kits
            && self
                .active_record
                .as_ref()
                .is_some_and(|(_, record)| record.pieces == new.pieces);
        if new.label == 0 || !self.labels.contains(&new.label) {
            return Err("Choose an in-game outfit name available for this character.".into());
        }
        if new.flag != 0 && expected.flag != new.flag && !exact_template {
            return Err(
                "An unusual outfit flag can only be copied with its original outfit.".into(),
            );
        }
        let mut wardrobe_slots = BTreeSet::new();
        let mut garments = BTreeSet::new();
        for piece in &new.pieces {
            let npc_piece = npc_clothing::contains(self.owner, *piece);
            if !garments.insert(piece.garment) {
                return Err("The outfit has a duplicate garment.".into());
            }
            if matches!(piece.garment, 0x39fc8baa | 0xe54125f5 | 0xd63d6549) {
                return Err("This garment can hide the outfit in the wardrobe.".into());
            }
            if preset.is_none()
                && !npc_piece
                && !self
                    .states
                    .get(&piece.garment)
                    .is_some_and(|s| s.contains(&piece.state))
            {
                return Err("This wearing state is unverified for this garment.".into());
            }
            if let Some(slot) = self.garment_slot(piece.garment) {
                if !wardrobe_slots.insert(slot)
                    && !exact_template
                    && !current_kits
                    && !exact_npc_outfit
                {
                    return Err("Two pieces use the same clothing slot.".into());
                }
            }
            if !self.owned.contains_key(&piece.garment)
                && !self.recovered.get(&piece.garment).is_some_and(|e|e.states.contains(&piece.state))
                && !npc_piece
                && !exact_template
                && !current_kits
                && !expected.pieces.contains(piece)
            {
                return Err(
                    "This costume piece can only be kept in place or copied with its whole outfit."
                        .into(),
                );
            }
        }
        let path = format!("{PLAYERS}/{}/{RECORDS}/{}", self.player_index, target.index);
        let pieces: Vec<_> = new
            .pieces
            .iter()
            .map(|p| {
                json!({
                    (GARMENT): {"$data": format!("0x{:08x}",p.garment)},
                    (STATE): {"$data": format!("0x{:08x}",p.state)}
                })
            })
            .collect();
        let mut changed = Vec::new();
        if expected.pieces != new.pieces {
            changed.push((format!("{path}/{KITS}"), Value::Array(pieces)));
        }
        if expected.label != new.label {
            changed.push((
                format!("{path}/{LABEL}/$data"),
                json!(format!("0x{:08x}", new.label)),
            ));
        }
        if expected.flag != new.flag {
            changed.push((format!("{path}/{FLAG}"), json!(new.flag)));
        }
        let ops = changed
            .iter()
            .map(|(path, value)| (path.as_str(), value.clone()))
            .collect::<Vec<_>>();
        save.patch_section(APPEARANCE, &ops)
    }

    fn preset_for(&self, outfit: &Outfit) -> Option<&'static Preset> {
        presets()
            .iter()
            .find(|p| p.owner == self.owner && &p.outfit == outfit)
            .or_else(|| {
                // The display name is independent of a story variation's gear.
                // A name change never exempts an item from its ownership checks.
                if !story_titles().contains_key(&outfit.label) || outfit.flag != 0 {
                    return None;
                }
                presets().iter().find(|p| {
                    p.owner == self.owner && p.id.contains("-look-")
                        && p.outfit.flag == 0 && p.outfit.pieces == outfit.pieces
                })
            })
    }
}

// The panel is in a separate file so the format code can be reviewed independently.
#[path = "outfit_authoring.rs"]
mod authoring;
#[path = "wardrobe_clothing.rs"]
mod clothing;
#[path = "mascot_export.rs"]
pub(crate) mod mascot_export;
#[path = "npc_clothing.rs"]
mod npc_clothing;
#[path = "wardrobe_pools.rs"]
mod pools;
#[path = "found_accessories.rs"]
mod recovered;
#[path = "npc_wear.rs"]
pub(crate) mod npc_wear;
#[path = "outfit_recipe.rs"]
mod recipe;
#[path = "outfit_ui.rs"]
mod ui;
#[path = "wardrobe_vest.rs"]
mod vest;
pub use ui::WardrobePanel;

#[cfg(test)]
mod tests {
    use super::*;

    const STORY: &[u8] = include_bytes!("../fixtures/wardrobe-story.jsav");
    const FIRST: u32 = 0x563e915a;
    const ORIGINAL: u32 = 0xe251a9c6;

    #[test]
    fn costume_checks_preserve_order_and_character_boundaries() {
        let wearer = Owner::Jason;
        let pieces = [0xc8d69f59, 0x44977cef, 0x24323a74].map(|garment| Piece {
            garment, state: 0x44e21c90,
        });
        let shared = [0x44977cef];
        assert_eq!(costume_requirements(wearer, &pieces, &shared),
                   [0xc8d69f59, 0x44977cef, 0x24323a74]);
        assert_eq!(costume_requirements(Owner::Lucia, &pieces, &shared), shared);
        // The hoop earring belongs to the roster and is outside the clothing menu.
        let hoop = Piece { garment: 0x4f4a1246, state: 0x44e21c90 };
        assert!(clothing::catalogue().get(&hoop.garment).is_none());
        assert_eq!(costume_requirements(Owner::Lucia, &[hoop], &[0x4f4a1246]), [0x4f4a1246]);
    }

    #[test]
    fn special_looks_resolve_from_unique_profiles_with_one_legacy_flag() {
        let menu = &presets()[..49];
        let flags: Vec<_> = menu.iter().filter(|p| p.outfit.flag != 0).collect();
        assert_eq!(flags.len(), 1);
        assert_eq!(flags[0].outfit.flag, 1);
        assert_eq!(flags[0].id, "l-fd375f91");
        assert!(flags[0].required.is_empty());
        let profile_keys: BTreeSet<_> = include_str!("../assets/mission-looks.tsv")
            .lines().map(|row| row.split_once('\t').unwrap().0).collect();
        assert_eq!(profile_keys.len(), menu.len());
        assert!(include_str!("../assets/outfit-presets.tsv").lines()
            .filter(|row| !row.starts_with('#'))
            .all(|row| row.starts_with('@') && row.split('\t').count() == 4));
    }

    #[test]
    fn all_special_presets_retain_their_order_and_edit_effects() {
        use sha2::{Digest, Sha256};

        let mut digest = Sha256::new();
        let count = include_str!("../assets/outfit-presets.tsv")
            .lines()
            .filter(|line| !line.starts_with('#'))
            .count();
        assert_eq!(count, 49);
        for preset in &presets()[..count] {
            let pieces = preset.outfit.pieces.iter()
                .map(|piece| format!("{:08x}:{:08x}", piece.garment, piece.state))
                .collect::<Vec<_>>().join(",");
            let required = preset.required.iter()
                .map(|key| format!("{key:08x}"))
                .collect::<Vec<_>>().join(",");
            digest.update(format!(
                "{}\t{}\t{}\t{:08x}\t{}\t{pieces}\t{required}\n",
                preset.owner.name(), preset.id, preset.name, preset.outfit.label, preset.outfit.flag
            ));
        }
        assert_eq!(
            format!("{:x}", digest.finalize()),
            "2ef02b2673a380815f6657aab611e06c943dd2e85d44ee8427d8e56d613e8663"
        );
    }

    #[test]
    fn costume_numbers_are_local_to_each_character_and_preserve_ownership() {
        let specials = &presets()[..49];
        let get = |id: &str| specials.iter().find(|p| p.id == id).unwrap();
        assert_eq!(get("j-563e915a").name, "Dirt Bike");
        assert_eq!(get("l-563e915a").name, "Dirt Bike · 1");
        assert_eq!(get("l-dirt-bike-ps5").name, "Dirt Bike · 2");
        for id in ["l-ca6379ea-ps5", "l-fd375f91-ps5", "l-e251a9c6-ps5"] {
            let p = get(id);
            assert!(p.outfit.pieces.iter().any(|x| x.garment == 0xaa9decef));
            assert!(!p.required.contains(&0xaa9decef));
        }
        assert_eq!(get("j-9c0b9d3b-ps5").required, [0xc7d1eb4a]);
        assert_eq!(get("j-fd375f91").required, [0xc8d69f59, 0x24323a74]);
        assert_eq!(get("j-ca6379ea-ps5").required, [0x44977cef, 0xac6b0b9b]);
    }

    #[test]
    fn story_variations_still_require_the_same_items_after_renaming() {
        let save = Save::load(STORY).unwrap();
        let mut seen = BTreeSet::new();
        for owner in [Owner::Jason, Owner::Lucia] {
            let view = Wardrobe::read(&save, owner).unwrap();
            for p in presets().iter().filter(|p| p.owner == owner && p.id.contains("-look-")) {
                assert!(seen.insert(p.id));
                assert!(story_titles().contains_key(&p.outfit.label));
                assert!(!p.outfit.pieces.is_empty() && p.outfit.pieces.len() <= 60);
                assert!(p.required.iter().all(|k| p.outfit.pieces.iter().any(|piece| piece.garment == *k)));
                let mut edit = p.outfit.clone();
                for title in [GENERIC, 0x55224cae] {
                    edit.label = title;
                    assert!(view.labels.contains(&title));
                    assert_eq!(view.preset_for(&edit).unwrap().required, p.required);
                }
            }
        }
        assert_eq!(seen.len(), 487);
    }

    #[test]
    fn special_outfits_reopen_or_refuse_missing_ownership_without_edits() {
        let original = Save::load(STORY).unwrap();
        let mut checked = BTreeSet::new();
        let mut written = 0;
        for owner in [Owner::Jason, Owner::Lucia] {
            let view = Wardrobe::read(&original, owner).unwrap();
            let target = view.slots.iter().find(|s| s.key != view.active && !s.record.empty())
                .or_else(|| view.slots.iter().find(|s| s.key != view.active)).unwrap();
            for preset in presets().iter().take(49).filter(|p| p.owner == owner) {
                assert!(checked.insert(preset.id));
                let mut edit = original.clone();
                let outcome = view.apply(&mut edit, target.key, &target.record, &preset.outfit);
                if let Some(missing) = preset.required.iter().find(|id| !view.owned.contains_key(id)) {
                    let error = outcome.unwrap_err();
                    assert!(error.contains(&format!("needs wardrobe item {missing:08X}")), "{} {error}", preset.id);
                    assert_eq!(original.bytes(), edit.bytes());
                } else {
                    outcome.unwrap_or_else(|e| panic!("{} {e}", preset.id));
                    check_single_slot(&edit, &original, owner, target.key, &preset.outfit);
                    written += 1;
                }
            }
        }
        assert_eq!(checked.len(), 49);
        assert!((1..49).contains(&written));
        eprintln!("Special looks {written} reopened, {} missing ownership", 49 - written);
    }

    #[test]
    fn story_outfits_reopen_in_isolation_or_reject_missing_ownership_atomically() {
        let original = Save::load(STORY).unwrap();
        for owner in [Owner::Jason, Owner::Lucia] {
            let view = Wardrobe::read(&original, owner).unwrap();
            let target = view.slots.iter().find(|s| s.key != view.active && !s.record.empty())
                .or_else(|| view.slots.iter().find(|s| s.key != view.active)).unwrap();
            let mut written = 0;
            let mut refused = 0;
            for p in presets().iter().filter(|p| p.owner == owner && p.id.contains("-look-")) {
                let mut edit = original.clone();
                let result = view.apply(&mut edit, target.key, &target.record, &p.outfit);
                if p.required.iter().any(|id| !view.owned.contains_key(id)) {
                    assert!(result.unwrap_err().contains("needs wardrobe item"), "{}", p.id);
                    assert_eq!(original.bytes(), edit.bytes());
                    refused += 1;
                } else {
                    result.unwrap_or_else(|err| panic!("{} {err}", p.id));
                    check_single_slot(&edit, &original, owner, target.key, &p.outfit);
                    written += 1;
                }
            }
            assert!(written > 0 && refused > 0);
            eprintln!("Native story outfit checks {written} written, {refused} missing items");
        }
    }

    fn slot(view: &Wardrobe, key: u32) -> &Slot {
        view.slots.iter().find(|s| s.key == key).unwrap()
    }

    fn check_single_slot(save: &Save, before: &Save, owner: Owner, key: u32, new: &Outfit) {
        let reloaded = Save::load(&save.bytes()).unwrap();
        let view = Wardrobe::read(&reloaded, owner).unwrap();
        let row = slot(&view, key);
        assert_eq!(&row.record, new);
        let path = format!("{PLAYERS}/{}/{RECORDS}/{}", view.player_index, row.index);
        let original = before.section_json(APPEARANCE).unwrap();
        let mut mutated = reloaded.section_json(APPEARANCE).unwrap();
        *mutated.pointer_mut(&path).unwrap() = original.pointer(&path).unwrap().clone();
        assert_eq!(mutated, original, "only the target outfit may change");
        for id in [INVENTORY, 0x0635cbd9, 0xdbf71c51, 0x6296c122] {
            assert_eq!(reloaded.section_bytes(id), before.section_bytes(id));
        }
    }

    #[test]
    fn create_and_edit_individual_lucia_outfit_on_jsav() {
        let mut save = Save::load(STORY).unwrap();
        let original = Save::load(STORY).unwrap();
        let view = Wardrobe::read(&save, Owner::Lucia).unwrap();
        let source = slot(&view, ORIGINAL).record.clone();
        let empty = &slot(&view, FIRST).record;
        assert!(empty.empty());
        view.apply(&mut save, FIRST, empty, &source).unwrap();
        check_single_slot(&save, &original, Owner::Lucia, FIRST, &source);

        let copied = Save::load(&save.bytes()).unwrap();
        let view = Wardrobe::read(&save, Owner::Lucia).unwrap();
        let mut changed = source.clone();
        changed.pieces.remove(0);
        view.apply(&mut save, FIRST, &source, &changed).unwrap();
        check_single_slot(&save, &copied, Owner::Lucia, FIRST, &changed);
        let view = Wardrobe::read(&save, Owner::Lucia).unwrap();
        let now = save.bytes();
        assert!(view.apply(&mut save, FIRST, &source, &changed).is_err());
        assert_eq!(save.bytes(), now);
    }

    #[test]
    fn mascot_works_as_whole_costume_in_empty_and_occupied_jason_slots() {
        let original = Save::load(STORY).unwrap();
        let mut save = Save::load(STORY).unwrap();
        let mut view = Wardrobe::read(&save, Owner::Jason).unwrap();
        let empty = slot(&view, FIRST).record.clone();
        let mascot = Outfit::jason_mascot();
        assert_eq!(mascot.pieces[2].garment, 0x6df7e091);
        assert_eq!(mascot.pieces.len(), 5);
        assert!(
            mascot
                .pieces
                .iter()
                .all(|p| !view.owned.contains_key(&p.garment))
        );
        view.apply(&mut save, FIRST, &empty, &mascot).unwrap();
        check_single_slot(&save, &original, Owner::Jason, FIRST, &mascot);

        // Use an occupied destination independently of the saved Mascot.
        let mut save = Save::load(STORY).unwrap();
        let path = format!(
            "{PLAYERS}/{}/{RECORDS}/{}/{LABEL}/$data",
            view.player_index,
            slot(&view, FIRST).index
        );
        save.patch_section(APPEARANCE, &[(&path, json!("0xcbe62f7c"))])
            .unwrap();
        let occupied = Save::load(&save.bytes()).unwrap();
        view = Wardrobe::read(&save, Owner::Jason).unwrap();
        assert!(!slot(&view, FIRST).record.empty());
        view.apply(&mut save, FIRST, &slot(&view, FIRST).record, &mascot)
            .unwrap();
        check_single_slot(&save, &occupied, Owner::Jason, FIRST, &mascot);
    }

    #[test]
    fn invalid_piece_hidden_active_and_cross_character_attempts_are_atomic() {
        let mut save = Save::load(STORY).unwrap();
        let lucia = Wardrobe::read(&save, Owner::Lucia).unwrap();
        let empty = &slot(&lucia, FIRST).record;
        let mascot = Outfit::jason_mascot();
        let mut duplicate = slot(&lucia, ORIGINAL).record.clone();
        duplicate.pieces.push(duplicate.pieces[0]);
        assert!(lucia.apply(&mut save, FIRST, empty, &duplicate).is_err());
        assert!(lucia.apply(&mut save, FIRST, empty, &mascot).is_err());
        let jason = Wardrobe::read(&save, Owner::Jason).unwrap();
        let mut incomplete = mascot.clone();
        incomplete.pieces.pop();
        assert!(jason.apply(&mut save, FIRST, empty, &incomplete).is_err());
        assert!(jason.apply(&mut save, HIDDEN, empty, &mascot).is_err());
        assert_eq!(save.bytes(), STORY);
        let path = format!("{PLAYERS}/{}/$0x6a7e136d/$data", jason.player_index);
        save.patch_section(APPEARANCE, &[(&path, json!("0x563e915a"))])
            .unwrap();
        let before = save.bytes();
        let worn = Wardrobe::read(&save, Owner::Jason).unwrap();
        assert!(worn.apply(&mut save, FIRST, empty, &mascot).is_err());
        assert_eq!(before, save.bytes());
    }

    #[test]
    fn costume_requirements_fail_without_touching_inventory_or_outfits() {
        let mut save = Save::load(STORY).unwrap();
        let jason = Wardrobe::read(&save, Owner::Jason).unwrap();
        let incomplete = presets().iter().find(|p| p.id == "j-880274e1").unwrap();
        let error = jason
            .apply(
                &mut save,
                FIRST,
                &slot(&jason, FIRST).record,
                &incomplete.outfit,
            )
            .unwrap_err();
        assert!(error.contains("FE635241"));
        assert_eq!(save.bytes(), STORY);
    }

    #[test]
    fn selected_2106_mascot_export_keeps_2107_and_reopens_in_both_package_modes() {
        use crate::package::Package;
        const TARGET: i64 = 1_796_609_160; // 2026-12-06 21:06 America/New_York
        const LATER: i64 = TARGET + 60;
        const INPUT: &[u8] = include_bytes!("../fixtures/two-slot-outfits.zip");
        fn index_at(package: &Package, when: i64) -> usize {
            let matches: Vec<_> = package
                .slots
                .iter()
                .enumerate()
                .filter(|(_, s)| s.timestamp == Some(when))
                .collect();
            assert_eq!(matches.len(), 1);
            matches[0].0
        }
        let dir = tempfile::tempdir().unwrap();
        let input = dir.path().join("source.zip");
        std::fs::write(&input, INPUT).unwrap();
        let package = Package::open(&input).unwrap();
        assert_eq!(package.slots.len(), 2);
        let i = index_at(&package, TARGET);
        let earlier = package.read_slot(i).unwrap();
        let later = package.read_slot(index_at(&package, LATER)).unwrap();
        let original = Save::load(&earlier).unwrap();
        let mascot = Outfit::jason_mascot();
        let mut edit = Save::load(&earlier).unwrap();
        let view = Wardrobe::read(&edit, Owner::Jason).unwrap();
        view.apply(&mut edit, FIRST, &slot(&view, FIRST).record, &mascot)
            .unwrap();
        for selected_only in [false, true] {
            let output = dir
                .path()
                .join(if selected_only { "one.zip" } else { "set.zip" });
            if selected_only {
                package
                    .export_selected_workspace(i, &edit.bytes(), &output)
                    .unwrap();
            } else {
                package.export(i, &edit.bytes(), &output).unwrap();
            }
            let result = Package::open(&output).unwrap();
            assert_eq!(result.slots.len(), if selected_only { 1 } else { 2 });
            let changed = result.read_slot(index_at(&result, TARGET)).unwrap();
            check_single_slot(
                &Save::load(&changed).unwrap(),
                &original,
                Owner::Jason,
                FIRST,
                &mascot,
            );
            assert_ne!(changed, earlier);
            if !selected_only {
                assert_eq!(result.read_slot(index_at(&result, LATER)).unwrap(), later);
            }
        }
        assert_eq!(std::fs::read(input).unwrap(), INPUT);
    }

    #[test]
    fn npc_jeans_round_trip_one_named_outfit() {
        let original = Save::load(STORY).unwrap();
        let mut save = original.clone();
        for id in [0xc3eec7e4, 0x4928ba55, 0x5cab126b, 0xaddc063d] {
            let view = Wardrobe::read(&save, Owner::Jason).unwrap();
            let before = &slot(&view, FIRST).record;
            let mut edit = if before.empty() {
                Outfit::blank()
            } else {
                before.clone()
            };
            let prior = edit.pieces.first().map(|p| p.garment);
            let piece = Piece {
                garment: id,
                state: 0x44e21c90,
            };
            assert_eq!(view.stage_npc_piece(&mut edit, piece, None).unwrap(), prior);
            assert_eq!(edit.pieces, vec![piece]);
            Wardrobe::apply_composition(
                &mut save,
                Owner::Jason,
                FIRST,
                before,
                &edit,
                &BTreeSet::new(),
            )
            .unwrap();
            check_single_slot(&save, &original, Owner::Jason, FIRST, &edit);
        }
    }
}

#[cfg(test)]
pub(crate) fn check_named_trial(save: &Save, key: u32) -> (usize, u32) {
    let view = Wardrobe::read(save, Owner::Jason).unwrap();
    assert_ne!(view.active, key);
    let outfit = &view.slots.iter().find(|s| s.key == key).unwrap().record;
    assert!(view.labels.contains(&outfit.label));
    (outfit.pieces.len(), outfit.label)
}

#[cfg(test)]
pub(crate) fn trial_outfit_selection(save: &Save, key: u32, active: bool) -> Vec<u32> {
    let view = Wardrobe::read(save, Owner::Jason).unwrap();
    let named = &view.slots.iter().find(|s| s.key == key).unwrap().record;
    assert_eq!(view.active == key, active);
    let worn = &view.active_record.as_ref().unwrap().1;
    if active {
        assert_eq!(worn, named);
    }
    worn.pieces.iter().map(|piece| piece.garment).collect()
}

#[cfg(test)]
pub(crate) fn trial_wear_listed(save: &mut Save, key: u32) -> Vec<u32> {
    let owner = Owner::Jason;
    let view = Wardrobe::read(save, owner).unwrap();
    let named = &view.slots.iter().find(|s| s.key == key).unwrap().record;
    let selected: Vec<_> = named.pieces.iter().copied().filter(|piece| {
        npc_wear::render_states(owner, piece.garment).contains(&piece.state)
    }).collect();
    npc_wear::wear_from_outfit(save, owner, key, &selected).unwrap();
    selected.iter().map(|piece| piece.garment).collect()
}
