// Policy selects a weapon and its ordered parts. Coordinates come from a
// unique fitted model/kit/item relationship wherever one exists.
use super::*;
use std::collections::{HashMap, HashSet};

#[derive(Deserialize)]
struct Coordinates {
    model_base_ids: HashMap<u32, u32>,
    stock_roots: HashMap<u32, (u32, u32)>,

    child_slots: HashMap<u32, HashMap<u32, HashMap<u32, u32>>>,
}

pub(super) fn title(id: u32) -> Option<String> {
    caption(id, None).or_else(|| caption(id, Some("preferred"))).or_else(|| caption(id, Some("descriptor"))).or_else(|| caption(id, Some("typed")))
}

fn caption(id: u32, mode: Option<&str>) -> Option<String> {
    static PREFERRED: OnceLock<HashMap<u32, String>> = OnceLock::new();
    static ALIASES: OnceLock<HashMap<u32, HashMap<String, String>>> = OnceLock::new();
    match mode {
        None => Some(weapon_catalogue().get(&id)?.title.clone()),
        Some(kind @ ("preferred" | "uppercase")) => {
            let title = PREFERRED
                .get_or_init(|| {
                    serde_json::from_str(include_str!("../assets/native-weapon-names.json"))
                        .expect("native weapon titles")
                })
                .get(&id)?;
            Some(if kind == "uppercase" {
                title.to_uppercase()
            } else {
                title.clone()
            })
        }
        Some(kind @ ("descriptor" | "typed")) => ALIASES
            .get_or_init(|| {
                serde_json::from_str(include_str!("../assets/native-weapon-name-variants.json"))
                    .expect("native weapon aliases")
            })
            .get(&id)?
            .get(kind)
            .cloned(),
        _ => None,
    }
}

#[derive(Deserialize)]
pub(super) struct Profile {
    pub(super) first: u32,
    pub(super) by_id: HashMap<u32, Vec<u32>>,
}

pub(super) fn profiles() -> &'static HashMap<u32, Profile> {
    static PROFILES: OnceLock<HashMap<u32, Profile>> = OnceLock::new();
    PROFILES.get_or_init(|| {
        serde_json::from_str(include_str!("../assets/native-presets.json"))
            .expect("native weapon presets")
    })
}

// Alternative presets require complete, exact coordinates. They never use
// guesses from the interactive mount selector.
pub(super) fn from_preset(base: &Recipe, preset: u32) -> Result<Recipe, &'static str> {
    static DATA: OnceLock<Coordinates> = OnceLock::new();
    let db = DATA.get_or_init(|| {
        serde_json::from_str(include_str!("../assets/native-coordinates.json"))
            .expect("weapon coordinates")
    });
    let id = base.id;
    let &(root, slot) = db.stock_roots.get(&id).ok_or("Missing root")?;
    if db.model_base_ids.get(&id) != Some(&root) {
        return Err("Invalid stock root");
    }
    let items = profiles()
        .get(&id)
        .and_then(|m| m.by_id.get(&preset))
        .filter(|v| !v.is_empty())
        .ok_or("Invalid preset")?;
    let fitted = db
        .child_slots
        .get(&id)
        .and_then(|m| m.get(&root))
        .ok_or("Unknown child slots")?;
    let mut used = HashSet::from([root]);
    let mut slots = HashSet::new();
    let mut tree = vec![(-1, root, slot, 1, true)];
    for item in items {
        let mount = *fitted.get(item).ok_or("Missing fitted coordinate")?;
        if *item == 0 || mount == 0 || !used.insert(*item) || !slots.insert(mount) {
            return Err("Invalid preset part");
        }
        tree.push((0, *item, mount, 1, true));
    }
    Ok(Recipe {
        id,
        name: base.name.clone(),
        tree,
    })
}
