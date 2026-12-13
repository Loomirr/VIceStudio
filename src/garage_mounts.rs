//! Classify individual children of a saved vehicle. A car contains all sorts
//! of inventory; an opaque row alone does not identify a removable part.
use super::*;
use serde::Deserialize;

#[derive(Deserialize)]
struct Recipes {
    suffixes: Vec<String>,
    pairs: HashMap<u32, HashSet<(u32, u32)>>,
}
#[derive(Deserialize)]
struct Shop {
    mounts: HashMap<String, String>,
    parts: Vec<String>,
}
#[derive(Deserialize)]
struct EquipmentNames {
    items: HashMap<String, String>,
    words: HashMap<String, String>,
}

fn verified_equipment_names() -> &'static (HashMap<u32, String>, HashMap<u32, String>) {
    type Names = HashMap<u32, String>;
    static NAMES: OnceLock<(Names, Names)> = OnceLock::new();
    NAMES.get_or_init(|| {
        let names: EquipmentNames =
            serde_json::from_str(include_str!("../assets/garage-equipment-names.json"))
                .expect("saved vehicle equipment names");
        let verify = |table: HashMap<String, String>| {
            table
                .into_iter()
                .map(|(hex, name)| {
                    let id = u32::from_str_radix(&hex, 16).expect("equipment hash");
                    assert_eq!(id, game_hash(&name));
                    (id, name)
                })
                .collect()
        };
        (verify(names.items), verify(names.words))
    })
}

pub(super) fn attached_item_name(item: u32) -> Option<&'static str> {
    verified_equipment_names().0.get(&item).map(String::as_str)
}

pub(super) fn record_word_name(word: u32) -> Option<&'static str> {
    verified_equipment_names().1.get(&word).map(String::as_str)
}

struct Data {
    recipes: Recipes,
    suffixes: Vec<String>,
    donor_slots: HashMap<u32, HashSet<u32>>,
    donor_items: HashSet<u32>,
    part_names: HashMap<u32, (u32, String)>,
}
fn data() -> &'static Data {
    static DATA: OnceLock<Data> = OnceLock::new();
    DATA.get_or_init(|| {
        let recipes: Recipes =
            serde_json::from_str(include_str!("../assets/garage-equipment-identity.json"))
                .expect("vehicle recipes");
        // Public slot/category hashes: six.mics.dev/vehicle-mods, 1.0.2.1;
        // global name index f58d100 (NotHGM/gta6-hash-database). Verify both
        // the independently listed shop hash and the full model-specific mount.
        let shop: Shop = serde_json::from_str(include_str!("../assets/garage-shop-mounts.json"))
            .expect("shop mounts");
        let mut suffixes = recipes.suffixes.clone();
        for (s, h) in shop.mounts {
            assert_eq!(Some(game_hash(&s)), u32::from_str_radix(&h, 16).ok());
            suffixes.push(s);
        }
        suffixes.sort_unstable();
        suffixes.dedup();
        let mut donor_slots = HashMap::new();
        let mut donor_items = HashSet::new();
        for (&model, rows) in &recipes.pairs {
            let mut slots = HashSet::new();
            for &(i, s) in rows {
                if s != game_hash("slotid_trunk") && s != game_hash("slotid_registration") {
                    slots.insert(s);
                    donor_items.insert(i);
                }
            }
            donor_slots.insert(model, slots);
        }
        let part_names = shop
            .parts
            .into_iter()
            .map(|n| (game_hash(&format!("vehiclemod_{n}")), (game_hash(&n), n)))
            .collect();
        Data {
            recipes,
            suffixes,
            donor_slots,
            donor_items,
            part_names,
        }
    })
}
pub(super) fn trunk(item: u32, slot: u32) -> Option<u8> {
    if slot != game_hash("slotid_trunk") {
        return None;
    }
    [2, 4, 6, 10]
        .into_iter()
        .find(|n| item == game_hash(&format!("vehicle_trunk_storage_{n}")))
}
pub(super) struct Classifier {
    model: u32,
    names: HashMap<u32, &'static str>,
}
impl Classifier {
    pub(super) fn new(model: u32, name: &str) -> Self {
        let names = data()
            .suffixes
            .iter()
            .map(|s| {
                (
                    game_hash(&format!("slotid_vmod_{name}_base_{s}")),
                    s.as_str(),
                )
            })
            .collect();
        Self { model, names }
    }
    pub(super) fn classify(&self, item: u32, slot: u32, words: &[u32]) -> Option<String> {
        let d = data();
        if let Some(size) = trunk(item, slot) {
            return Some(format!("Trunk · size {size}"));
        }
        if slot == game_hash("slotid_registration") && item == 0x1b0f3a0e {
            return Some("Vehicle registration".into());
        }
        if let Some(s) = self.names.get(&slot) {
            return Some(format!("{} · model mount", s.replace('_', " ")));
        }
        if d.recipes
            .pairs
            .get(&self.model)
            .is_some_and(|r| r.contains(&(item, slot)))
        {
            return Some("Vehicle fitting · recipe matches item and mount".into());
        }
        if d.donor_slots
            .get(&self.model)
            .is_some_and(|r| r.contains(&slot))
        {
            return Some("Vehicle fitting · mount documented on this model".into());
        }
        if let Some((word, name)) = d.part_names.get(&item)
            && words.contains(word)
        {
            return Some(format!(
                "{} · part in vehicle record",
                name.replace('_', " ")
            ));
        }
        None
    }
    pub(super) fn inspect(&self, item: u32, slot: u32, words: &[u32]) -> Option<String> {
        self.classify(item, slot, words).or_else(|| {
            data().donor_items.contains(&item).then(|| {
                "Item also appears in a vehicle recipe · unverified mount, protected".into()
            })
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn verified_names_do_not_authorize_equipment_removal() {
        assert_eq!(
            attached_item_name(0xa66daf14),
            Some("vehiclemod_towing_front_histr_02e")
        );
        assert_eq!(record_word_name(0xc39c5a1d), Some("power_mod_exhaust_2"));
        let on_elegy = Classifier::new(game_hash("elegy"), "elegy");
        assert!(on_elegy.classify(0xa66daf14, 0xdeadbeef, &[]).is_none());
    }
    #[test]
    fn a_familiar_item_in_an_unverified_mount_is_inspectable_only() {
        let on_manana = Classifier::new(game_hash("manana"), "manana");
        assert!(
            on_manana
                .inspect(0x0656b16a, 0x47191c0d, &[])
                .unwrap()
                .contains("protected")
        );
        assert!(on_manana.classify(0x0656b16a, 0x47191c0d, &[]).is_none());
        assert!(on_manana.inspect(0xdeadbeef, 0x47191c0d, &[]).is_none());
        let on_bison = Classifier::new(game_hash("bison1800"), "bison1800");
        assert!(
            on_bison
                .classify(0xdeadbeef, 0xe4be91c7, &[])
                .unwrap()
                .contains("wheel layouts")
        );
        assert!(on_manana.classify(0xdeadbeef, 0xe4be91c7, &[]).is_none());
    }
}
