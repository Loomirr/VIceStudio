//! Story tattoo inventory and appearance links. See CREDITS.md for data sources.
use crate::{
    armory,
    save::{Save, game_hash},
};
use eframe::egui;
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::LazyLock;

const INVENTORY: u32 = 0xd3f59a5e;
const APPEARANCE: u32 = 0x9653b39d;
const INVENTORIES: &str = "/$0x7a47cb05/$0xd3f59a5e/$0x789bdd41";
const PLAYERS: &str = "/$0x7a47cb05/$0x9653b39d/$0x32fe6867";
const OUTFITS: &str = "$0x05d6ce7c";
const KITS: &str = "$0xfb5bb20d";
const ITEM: &str = "$0x65121749";
const STATE: &str = "$0x3eaddcd7";
const BASE: u32 = 0x44e21c90;
const TATTOO_SLOT: u32 = 0x1e13e02c;
const BASE_LOOK: u32 = 0x3db5f65a;
const LOOKS: [u32; 3] = [0x13cbed55, 0x2750d0b2, BASE_LOOK];
const EXTRA_LOOK: u32 = 0xa714bf1a;
#[cfg(test)]
const WREATH: [(u32, &str); 3] = [
    (0xf2fb1fc8, "Colored"),
    (0x444bc268, "Shaded"),
    (0x331e200d, "Outline"),
];
// Catalogue membership is character-specific. The separate cosmetic label table
// supplies names only and never authorizes a write.
#[derive(Clone, Copy)]
struct Design {
    owners: &'static str,
    evidence: &'static str,
    name: &'static str,
    style: &'static str,
    location: Option<(&'static str, &'static str, &'static str)>,
}
static DESIGNS: LazyLock<BTreeMap<u32, Design>> = LazyLock::new(|| {
    let mut designs: BTreeMap<_, _> = include_str!("../assets/tattoos.tsv")
        .lines()
        .map(|line| {
            let fields: Vec<_> = line.split('\t').collect();
            let id = u32::from_str_radix(fields[0], 16).expect("tattoo item ID");
            (
                id,
                Design {
                    owners: fields[1],
                    evidence: fields[2],
                    name: fields[3],
                    style: "",
                    location: None,
                },
            )
        })
        .collect();
    for line in include_str!("../assets/tattoo-parlours.tsv").lines() {
        let f: Vec<_> = line.split('\t').collect();
        let id = u32::from_str_radix(f[0], 16).expect("catalogue ID");
        let previous = designs.insert(
            id,
            Design {
                owners: f[1],
                name: f[2],
                style: "",
                evidence: "parlour",
                location: Some((f[3], f[4], f[5])),
            },
        );
        assert!(previous.is_none(), "duplicate tattoo ID");
    }
    for line in include_str!("../assets/tattoo-shop-catalogue.tsv").lines() {
        let fields: Vec<_> = line.split('\t').collect();
        let [hex, owner, name, style] = fields.as_slice() else {
            panic!("tattoo shop catalogue columns");
        };
        let id = u32::from_str_radix(hex, 16).expect("tattoo shop item");
        let existing = designs.get(&id).copied();
        let location = existing
            .filter(|d| d.owners == *owner)
            .and_then(|d| d.location);
        designs.insert(
            id,
            Design {
                owners: owner,
                evidence: "shop",
                name: if name.is_empty() {
                    existing
                        .filter(|d| d.owners == *owner)
                        .map_or("", |d| d.name)
                } else {
                    name
                },
                style,
                location,
            },
        );
    }
    designs
});
static LABELS: LazyLock<BTreeMap<u32, &'static str>> = LazyLock::new(|| {
    include_str!("../assets/cosmetic-display-labels.tsv")
        .lines()
        .filter_map(|line| {
            let (hex, name) = line.split_once('\t')?;
            Some((u32::from_str_radix(hex, 16).ok()?, name))
        })
        .collect()
});
const LAYOUT: &str = "The selected character’s tattoo records have an unfamiliar layout.";
fn supports(id: u32, owner: usize) -> bool {
    DESIGNS
        .get(&id)
        .is_some_and(|d| d.evidence != "disputed" && d.owners.contains(["L", "J"][owner]))
}
fn title(id: u32) -> String {
    DESIGNS
        .get(&id)
        .map(|d| d.name)
        .filter(|name| !name.is_empty())
        .or_else(|| LABELS.get(&id).copied())
        .map(str::to_owned)
        .unwrap_or_else(|| format!("Tattoo {id:08X}"))
}

fn kit_hash(value: &Value) -> Option<u32> {
    let text = value
        .as_str()
        .or_else(|| value.get("$data")?.as_str())?
        .strip_prefix("0x")?;
    if text.len() != 8 {
        return None;
    }
    u32::from_str_radix(text, 16).ok()
}
fn kit(item: u32) -> Value {
    json!({(ITEM):{"$data":format!("0x{item:08x}")},(STATE):{"$data":format!("0x{BASE:08x}")}})
}

struct Look {
    key: u32,
    path: String,
    items: Vec<u32>,
    follows: bool,
}

struct Snapshot {
    inventory_path: String,
    wardrobe: u64,
    owned: BTreeSet<u32>,
    elsewhere: BTreeSet<u32>,
    looks: Vec<Look>,
}

impl Snapshot {
    fn read(inventory: &Value, appearance: &Value, owner: usize) -> Result<Self, String> {
        let owners = inventory
            .pointer(INVENTORIES)
            .and_then(Value::as_array)
            .ok_or(LAYOUT)?;
        let mut matching = owners.iter().enumerate().filter(|(_, r)| {
            r["$0x3e226822"].as_i64().is_some_and(|id| {
                id == 0xc0000002_i64 + owner as i64 || id == -1073741822_i64 + owner as i64
            })
        });
        let (nth, inv) = matching.next().ok_or(LAYOUT)?;
        if matching.next().is_some() {
            return Err(LAYOUT.into());
        }
        let rows = (0..5)
            .map(|i| armory::inventory_rows(inv, i))
            .collect::<Result<Vec<_>, _>>()?;
        let mut roots = rows[4].iter().filter(|r| {
            r.item == game_hash("character")
                && r.slot == game_hash(["slotid_character_0", "slotid_character_1"][owner])
        });
        let root = roots.next().ok_or(LAYOUT)?.guid;
        if roots.next().is_some() {
            return Err(LAYOUT.into());
        }
        let mut wardrobes = rows[0].iter().filter(|r| {
            r.parent == root
                && r.item == game_hash("wardrobe")
                && r.slot == game_hash("slotid_wardrobe")
        });
        let wardrobe = wardrobes.next().ok_or(LAYOUT)?.guid;
        if wardrobes.next().is_some() {
            return Err(LAYOUT.into());
        }
        let parents: BTreeSet<_> = rows
            .iter()
            .flatten()
            .filter(|r| r.parent != r.guid)
            .map(|r| r.parent)
            .collect();
        let mut owned = BTreeSet::new();
        for (index, list) in rows.iter().enumerate() {
            for row in list {
                if row.slot == TATTOO_SLOT {
                    if index != 0
                        || row.parent != wardrobe
                        || row.quantity != 1
                        || parents.contains(&row.guid)
                        || !owned.insert(row.item)
                    {
                        return Err(LAYOUT.into());
                    }
                } else if supports(row.item, owner) {
                    return Err(
                        "A tattoo item is stored outside the expected wardrobe slot.".into(),
                    );
                }
            }
        }
        let players = appearance
            .pointer(PLAYERS)
            .and_then(Value::as_array)
            .ok_or(LAYOUT)?;
        let mut matching = players.iter().enumerate().filter(|(_, p)| {
            kit_hash(&p["$key"]) == Some(game_hash(["player_lucia", "player_jason"][owner]))
        });
        let (p, player) = matching.next().ok_or(LAYOUT)?;
        if matching.next().is_some() {
            return Err(LAYOUT.into());
        }
        let records = player[OUTFITS].as_array().ok_or(LAYOUT)?;
        let mut filled_base = false;
        let mut seen = BTreeSet::new();
        let mut looks = Vec::new();
        let mut elsewhere = BTreeSet::new();
        for (index, record) in records.iter().enumerate() {
            let key = kit_hash(&record["$key"]).ok_or(LAYOUT)?;
            if !LOOKS.contains(&key) && key != EXTRA_LOOK {
                for k in record[KITS].as_array().ok_or(LAYOUT)? {
                    elsewhere.insert(kit_hash(&k[ITEM]).ok_or(LAYOUT)?);
                }
                continue;
            }
            if !seen.insert(key) {
                return Err(LAYOUT.into());
            }
            let kits = record[KITS].as_array().ok_or(LAYOUT)?;
            if kits.is_empty() {
                continue;
            }
            filled_base |= key == BASE_LOOK;
            let mut items = Vec::new();
            for kit in kits {
                if kit.as_object().map(|o| o.len()) != Some(2) {
                    return Err(LAYOUT.into());
                }
                let item = kit_hash(&kit[ITEM]).ok_or(LAYOUT)?;
                let state = kit_hash(&kit[STATE]).ok_or(LAYOUT)?;
                if (supports(item, owner) || owned.contains(&item))
                    && (state != BASE || items.contains(&item))
                {
                    return Err(LAYOUT.into());
                }
                items.push(item);
            }
            looks.push(Look {
                key,
                path: format!("{PLAYERS}/{p}/{OUTFITS}/{index}/{KITS}"),
                follows: false,
                items,
            });
        }
        if !filled_base {
            return Err("This character’s base appearance has no saved pieces yet.".into());
        }
        let worn: BTreeSet<_> = looks
            .iter()
            .flat_map(|look| look.items.iter().copied())
            .filter(|item| owned.contains(item))
            .collect();
        for look in &mut looks {
            look.follows = look.key == BASE_LOOK
                || if worn.is_empty() {
                    look.key != EXTRA_LOOK
                } else {
                    worn.iter().all(|item| look.items.contains(item))
                };
        }
        Ok(Self {
            inventory_path: format!("{INVENTORIES}/{nth}"),
            wardrobe,
            owned,
            elsewhere,
            looks,
        })
    }
    fn state(&self, item: u32) -> (bool, usize) {
        (
            self.owned.contains(&item),
            self.looks
                .iter()
                .filter(|r| r.follows && r.items.contains(&item))
                .count(),
        )
    }
    fn population(&self) -> usize {
        self.looks.iter().filter(|look| look.follows).count()
    }
}

fn edit(
    save: &mut Save,
    owner: usize,
    item: u32,
    learned: &BTreeSet<u32>,
    add: bool,
) -> Result<bool, String> {
    if owner > 1 {
        return Err(LAYOUT.into());
    }
    let inventory = save.section_json(INVENTORY)?;
    let appearance = save.section_json(APPEARANCE)?;
    let before = Snapshot::read(&inventory, &appearance, owner)?;
    if !(supports(item, owner) || before.owned.contains(&item) || learned.contains(&item)) {
        return Err("This item has no tattoo evidence for the selected character.".into());
    }
    if learned.contains(&item) && !supports(item, owner) {
        let container = inventory.pointer(&before.inventory_path).ok_or(LAYOUT)?;
        for list in 0..5 {
            if armory::inventory_rows(container, list)?
                .iter()
                .any(|r| r.item == item && r.slot != TATTOO_SLOT)
            {
                return Err(
                    "The learned tattoo also occurs in another inventory slot in this save.".into(),
                );
            }
        }
    }
    // A learned ID must still have a compatible state in each destination look.
    for look in &before.looks {
        let hits: Vec<_> = appearance
            .pointer(&look.path)
            .and_then(Value::as_array)
            .ok_or(LAYOUT)?
            .iter()
            .filter(|v| kit_hash(&v[ITEM]) == Some(item))
            .collect();
        if hits.len() > 1 || hits.iter().any(|v| kit_hash(&v[STATE]) != Some(BASE)) {
            return Err(LAYOUT.into());
        }
    }
    let (owned, worn) = before.state(item);
    if (add && owned && worn == before.population())
        || (!add && !owned && !before.looks.iter().any(|look| look.items.contains(&item)))
    {
        return Ok(false);
    }
    if !add && before.elsewhere.contains(&item) {
        return Err("This tattoo is referenced by another saved look or outfit.".into());
    }
    let mut draft = save.clone();
    if owned != add {
        let parent = &before.inventory_path;
        let old = inventory.pointer(parent).ok_or(LAYOUT)?;
        let mut inv = old.clone();
        if add {
            insert_tattoo(
                &mut inv,
                armory::next_inventory_guid(&inventory, owner)?,
                before.wardrobe,
                item,
            )?;
        } else {
            remove_leaf(&mut inv, before.wardrobe, item)?;
        }
        mark_latest_tattoo(&mut inv, before.wardrobe)?;
        let mut edits = Vec::new();
        for list in [
            "$0xfc8f2620",
            "$0x6ebbccb1",
            "$0xc500ddf4",
            "$0x9098d12e",
            "$0x1085013f",
        ] {
            for (k, v) in inv[list].as_object().ok_or(LAYOUT)? {
                if *v != old[list][k] {
                    edits.push((format!("{parent}/{list}/{k}"), v.clone()));
                }
            }
        }
        for k in ["$0xd558e4da", "$0xabb1e011"] {
            if inv[k] != old[k] {
                edits.push((format!("{parent}/{k}"), inv[k].clone()));
            }
        }
        draft.patch_section(
            INVENTORY,
            &edits
                .iter()
                .map(|(p, v)| (p.as_str(), v.clone()))
                .collect::<Vec<_>>(),
        )?;
        if draft.section_json(INVENTORY)?.pointer(parent) != Some(&inv) {
            return Err("The saved tattoo ownership failed verification.".into());
        }
    }
    let mut edits = Vec::new();
    for look in before
        .looks
        .iter()
        .filter(|l| (!add || l.follows) && l.items.contains(&item) != add)
    {
        let mut kits = appearance
            .pointer(&look.path)
            .and_then(Value::as_array)
            .ok_or(LAYOUT)?
            .clone();
        if add {
            kits.push(kit(item));
        } else {
            kits.retain(|k| kit_hash(&k[ITEM]) != Some(item));
        }
        edits.push((look.path.as_str(), Value::Array(kits)));
    }
    if !edits.is_empty() {
        draft.patch_section(APPEARANCE, &edits)?;
    }
    let after = Snapshot::read(
        &draft.section_json(INVENTORY)?,
        &draft.section_json(APPEARANCE)?,
        owner,
    )?;
    if after.state(item) != (add, if add { before.population() } else { 0 })
        || (!add && after.looks.iter().any(|look| look.items.contains(&item)))
    {
        return Err("The appearance and ownership records did not agree after the edit.".into());
    }
    *save = draft;
    Ok(true)
}

include!("tattoo_panel.rs");

#[cfg(test)]
mod tests {
    use super::*;
    use sha2::{Digest, Sha256};

    fn apply(save: &mut Save, item: u32) -> Result<bool, String> {
        edit(save, 1, item, &BTreeSet::new(), true)
    }
    fn sample() -> Save {
        let mut save =
            Save::load(include_bytes!("../fixtures/wardrobe-equipped-story.jsav")).unwrap();
        for n in [1, 4] {
            let path = format!("{PLAYERS}/0/{OUTFITS}/{n}/{KITS}");
            save.patch_section(
                APPEARANCE,
                &[(
                    &path,
                    json!([kit(0x12345678), kit(0x02c0568e), kit(0x76543210)]),
                )],
            )
            .unwrap();
        }
        save
    }
    fn tattoo_flags(inv: &Value, wardrobe: u64) -> Vec<u32> {
        armory::inventory_rows(inv, 0)
            .unwrap()
            .into_iter()
            .filter(|r| r.parent == wardrobe && r.slot == TATTOO_SLOT && r.equipped)
            .map(|r| r.item)
            .collect()
    }

    fn digest(save: &Save, id: u32) -> String {
        let bytes = serde_json::to_vec(&save.section_json(id).unwrap()).unwrap();
        format!("{:x}", Sha256::digest(bytes))
    }
    #[test]
    fn parlour_entries_match_their_internal_hash_and_game_label() {
        for (&id, design) in DESIGNS.iter() {
            let Some((key, shop, zone)) = design.location else {
                continue;
            };
            assert_eq!(game_hash(key), id);
            assert!(LABELS.contains_key(&id));
            assert!(!zone.is_empty());
            if shop.is_empty() {
                assert!(key.contains(if design.owners == "L" {
                    "_fr1_"
                } else {
                    "_mr1_"
                }));
            }
        }
        assert!(!supports(0x02c0568e, 0));
        assert!(supports(0x00875c50, 0));
        assert!(!supports(0x00875c50, 1));
    }

    #[test]
    fn removing_new_tattoo_restores_original_inventory_and_appearance() {
        let mut save = sample();
        let before = save.clone();
        let id = WREATH[0].0;
        apply(&mut save, id).unwrap();
        assert!(edit(&mut save, 1, id, &BTreeSet::new(), false).unwrap());
        let reopened = Save::load(&save.bytes()).unwrap();
        for section in [INVENTORY, APPEARANCE] {
            assert_eq!(digest(&reopened, section), digest(&before, section));
        }
        assert!(!edit(&mut save, 1, id, &BTreeSet::new(), false).unwrap());
    }


    #[test]
    fn colored_preserves_unrelated_data_and_is_idempotent() {
        let mut save = sample();
        let before = save.clone();
        let colored = WREATH[0].0;
        assert!(apply(&mut save, colored).unwrap());
        let mut after = Save::load(&save.bytes()).unwrap();
        // The old reference used a registry append and no equipped flag.
        let view = Snapshot::read(
            &before.section_json(INVENTORY).unwrap(),
            &before.section_json(APPEARANCE).unwrap(),
            1,
        )
        .unwrap();
        let data = before.section_json(INVENTORY).unwrap();
        let mut owner = data.pointer(&view.inventory_path).unwrap().clone();
        armory::main_inventory_child(
            &mut owner,
            armory::next_inventory_guid(&data, 1).unwrap(),
            view.wardrobe,
            colored,
            TATTOO_SLOT,
        )
        .unwrap();
        let mut legacy = before.clone();
        legacy
            .patch_section(INVENTORY, &[(&view.inventory_path, owner)])
            .unwrap();
        assert_eq!(
            digest(&legacy, INVENTORY),
            "3a5f2bd9e423834a7dca3b0fb6d714201f6b1611cd5fa00625d2df4d5002916a"
        );
        let after_inv = after.section_json(INVENTORY).unwrap();
        assert_eq!(
            tattoo_flags(
                after_inv.pointer(&view.inventory_path).unwrap(),
                view.wardrobe
            ),
            [colored]
        );
        let mut expected = before.section_json(APPEARANCE).unwrap();
        // The fixture's two game looks already hold the same tattoo. Its other looks do not.
        for n in [1, 4] {
            let path = format!("{PLAYERS}/0/{OUTFITS}/{n}/{KITS}");
            expected
                .pointer_mut(&path)
                .unwrap()
                .as_array_mut()
                .unwrap()
                .push(kit(colored));
        }
        assert_eq!(after.section_json(APPEARANCE).unwrap(), expected);
        for (id, bytes) in before
            .section_bodies()
            .filter(|(id, _)| ![INVENTORY, APPEARANCE].contains(id))
        {
            assert_eq!(Some(bytes), after.section_bytes(id));
        }
        let bytes = after.bytes();
        assert!(!apply(&mut after, colored).unwrap());
        assert_eq!(bytes, after.bytes());
    }
    #[test]
    fn repairs_only_the_missing_link_and_never_writes_an_empty_game_look() {
        for (item, _) in WREATH {
            let mut save = sample();
            apply(&mut save, item).unwrap();
            let inv = save.section_bytes(INVENTORY).unwrap().to_vec();
            let look = save.section_json(APPEARANCE).unwrap();
            let view = Snapshot::read(&save.section_json(INVENTORY).unwrap(), &look, 1).unwrap();
            let path = view
                .looks
                .iter()
                .find(|look| look.key == BASE_LOOK)
                .unwrap()
                .path
                .clone();
            let mut kits = look.pointer(&path).unwrap().as_array().unwrap().clone();
            kits.retain(|k| kit_hash(&k[ITEM]) != Some(item));
            save.patch_section(APPEARANCE, &[(&path, Value::Array(kits))])
                .unwrap();
            assert!(apply(&mut save, item).unwrap());
            assert_eq!(save.section_bytes(INVENTORY).unwrap(), inv);
            let appearance = save.section_json(APPEARANCE).unwrap();
            assert_eq!(
                appearance
                    .pointer(&format!("{PLAYERS}/0/{OUTFITS}/3/{KITS}"))
                    .unwrap(),
                &json!([])
            );
            let before =
                Snapshot::read(&save.section_json(INVENTORY).unwrap(), &appearance, 1).unwrap();
            assert_eq!(before.state(item), (true, 2));
        }
    }
    #[test]
    fn rejects_unknown_style_unwritten_base_and_ambiguous_looks_atomically() {
        let mut save =
            Save::load(include_bytes!("../fixtures/wardrobe-equipped-story.jsav")).unwrap();
        let bytes = save.bytes();
        assert!(apply(&mut save, WREATH[0].0).is_err());
        assert_eq!(save.bytes(), bytes);
        let mut save = sample();
        let bytes = save.bytes();
        assert!(apply(&mut save, 0x82b672d2).is_err()); // Wreath display label, not an item.
        assert_eq!(save.bytes(), bytes);
        let path = format!("{PLAYERS}/0/{OUTFITS}/3/$key");
        save.patch_section(APPEARANCE, &[(&path, json!("0x3db5f65a"))])
            .unwrap();
        let bytes = save.bytes();
        assert!(apply(&mut save, WREATH[0].0).is_err());
        assert_eq!(save.bytes(), bytes);
    }
}
