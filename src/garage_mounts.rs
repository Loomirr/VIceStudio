//! Classify individual children of a saved vehicle. A car contains all sorts
//! of inventory; an opaque row alone does not identify a removable part.
use super::*;
use serde::Deserialize;

#[derive(Deserialize)]
struct Shop {
    mounts: HashMap<String, String>,
    names: Vec<String>,
    items: Vec<u32>,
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

/// Parts a paint preset must leave alone. Rust and wear overlays may change.
pub(super) fn physical_part(word: u32) -> bool {
    // An exhaust power mod with a typed native slot but no recovered name.
    word == 0xc39c5a1d || record_word_name(word).is_some_and(|name| !name.ends_with("_overlay"))
}

struct Data {
    suffixes: Vec<String>,
    parts: HashMap<u32, Option<String>>,
}
fn data() -> &'static Data {
    static DATA: OnceLock<Data> = OnceLock::new();
    DATA.get_or_init(|| {
        // Vehicle mod items from the LeonidaPedia shop catalogue, 1.0.2.1, plus
        // native mount groups. Trunks and registration keep their exact rules.
        // Earlier slot research: six.mics.dev/vehicle-mods and the name index
        // f58d100 (NotHGM/gta6-hash-database).
        let shop: Shop = serde_json::from_str(include_str!("../assets/garage-shop-mounts.json"))
            .expect("shop mounts");
        let mut suffixes = Vec::new();
        for (s, h) in shop.mounts {
            assert_eq!(Some(game_hash(&s)), u32::from_str_radix(&h, 16).ok());
            suffixes.push(s);
        }
        suffixes.sort_unstable();
        suffixes.dedup();
        let mut parts: HashMap<_, _> = shop.items.into_iter().map(|item| (item, None)).collect();
        for name in shop.names {
            let item = game_hash(&format!("vehiclemod_{name}"));
            assert!(parts.insert(item, Some(name)).is_none());
        }
        Data {
            suffixes,
            parts,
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
    names: HashMap<u32, &'static str>,
}
impl Classifier {
    pub(super) fn new(name: &str) -> Self {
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
        Self { names }
    }
    /// Name a direct child that belongs to the car. Replacing the car removes it.
    pub(super) fn classify(&self, item: u32, slot: u32) -> Option<String> {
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
        d.parts.get(&item).map(|name| match name {
            Some(name) => format!("{} · vehicle part", name.replace('_', " ")),
            None => "Vehicle part".into(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    /// The roof finish sold as "Large Forged Dry Carbon" (game item BD1B72CD). Its record
    /// word name must also give the item ID through the vehiclemod_ rule; a string that
    /// only matches the word is a collision.
    #[test]
    fn roof_finish_word_name_matches_its_game_item() {
        let name = record_word_name(0xdbecb8e7).unwrap();
        assert_eq!(game_hash(name), 0xdbecb8e7);
        assert_eq!(game_hash(&format!("vehiclemod_{name}")), 0xbd1b72cd);
        assert!(physical_part(0xdbecb8e7));
        assert_ne!(game_hash("vehiclemod_con_huntau_acwo_01"), 0xbd1b72cd);
    }

    #[test]
    fn known_parts_are_recognized_in_any_mount() {
        assert_eq!(
            attached_item_name(0xa66daf14),
            Some("vehiclemod_towing_front_histr_02e")
        );
        let (&word, name) = verified_equipment_names().1.iter().next().unwrap();
        assert_eq!(record_word_name(word), Some(name.as_str()));
        assert!(physical_part(0xc39c5a1d));
        assert!(physical_part(game_hash("cmn_stwheel_street_09")));
        assert!(record_word_name(game_hash("trotter_rusty_light_overlay")).is_some());
        assert!(!physical_part(game_hash("trotter_rusty_light_overlay")));
        let on_elegy = Classifier::new("elegy");
        assert_eq!(
            on_elegy.classify(0xa66daf14, 0xdeadbeef).as_deref(),
            Some("towing front histr 02e · vehicle part")
        );
        let on_manana = Classifier::new("manana");
        assert!(on_manana.classify(0x0656b16a, 0xdeadbeef).is_some());
        assert!(on_manana.classify(0xdeadbeef, 0xdeadbeef).is_none());
    }
    #[test]
    fn trunks_and_registration_need_their_own_mount() {
        let on_elegy = Classifier::new("elegy");
        for size in [2, 4, 6, 10] {
            let item = game_hash(&format!("vehicle_trunk_storage_{size}"));
            assert!(on_elegy.classify(item, game_hash("slotid_trunk")).is_some());
            assert!(on_elegy.classify(item, 0xdeadbeef).is_none());
        }
        assert!(on_elegy.classify(0x1b0f3a0e, game_hash("slotid_registration")).is_some());
        assert!(on_elegy.classify(0x1b0f3a0e, 0xdeadbeef).is_none());
        assert!(on_elegy.classify(0xdeadbeef, game_hash("slotid_trunk")).is_none());
    }
    #[test]
    fn model_mounts_stay_on_their_model() {
        let on_bison = Classifier::new("bison1800");
        assert!(on_bison.classify(0xdeadbeef, 0xe4be91c7).unwrap().contains("wheel layouts"));
        let on_manana = Classifier::new("manana");
        assert!(on_manana.classify(0xdeadbeef, 0xe4be91c7).is_none());
    }
    #[test]
    fn name_tables_label_parts_but_never_authorize_removal() {
        // Named items are recognized only because they are shop vehicle parts. Record-word
        // names are labels for packed parts and never make an inventory child removable.
        let (items, words) = verified_equipment_names();
        assert!(items.keys().all(|item| data().parts.contains_key(item)));
        let on_elegy = Classifier::new("elegy");
        let unlisted = game_hash("mount_name_table_unlisted_slot");
        let mut checked = 0;
        for word in words.keys().filter(|word| !data().parts.contains_key(word)) {
            assert!(on_elegy.classify(*word, unlisted).is_none(), "{word:08x}");
            checked += 1;
        }
        assert!(checked > 2000);
    }
}
