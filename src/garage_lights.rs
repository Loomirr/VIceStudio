//! Lamp optics and bulbs. The rear and indicator tints have no verified shop items.
use super::*;
use crate::respray_catalog::extend;
use std::sync::LazyLock;
#[path = "garage_light_picker.rs"]
mod picker;
pub(in crate::garage) use picker::Browser;
#[cfg(test)]
#[path = "garage_light_tests.rs"]
mod tests;
const BULB: &str = "lightmod_headlights";
const FRONT: &str = "light_tint_front";
const TYPES: [(&str, &str); 5] = [
    (BULB, "Headlight bulbs"),
    (FRONT, "Headlight tint"),
    ("light_tint_rear", "Taillight tint"),
    ("indicator_tint_front", "Front indicator tint"),
    ("indicator_tint_rear", "Rear indicator tint"),
];
const TINTS: [&str; 14] = [
    "none",
    "black_10",
    "black_30",
    "black_50",
    "black_70",
    "black_90",
    "red_01",
    "orange_01",
    "yellow_01",
    "green_01",
    "cyan_01",
    "blue_01",
    "purple_01",
    "pink_01",
];
// Intermediate Jenkins states immediately before "_halogen" in each ID pair.
// Family letters are editor labels, not vehicle classes.
const ROOTS: [(u32, u32); 5] = [
    (0xb9ed668c, 0x2c16e796),
    (0xdb06bfd6, 0xf9d6816f),
    (0x54899791, 0xcc9910d5),
    (0x172481af, 0xcb64535d),
    (0xde80f951, 0x11c83bd1),
];
struct Bulb {
    item: u32,
    family: Option<usize>,
    token: &'static str,
    label: String,
    direct: bool,
}
static BULBS: LazyLock<HashMap<u32, Bulb>> = LazyLock::new(|| {
    let mut bulbs = HashMap::new();
    for row in include_str!("../assets/garage-bulbs.tsv").lines() {
        let mut f = row.split('\t');
        let word = u32::from_str_radix(f.next().unwrap(), 16).unwrap();
        let item = u32::from_str_radix(f.next().unwrap(), 16).unwrap();
        let family = f.next().unwrap().parse::<usize>().ok();
        let token = f.next().unwrap();
        let name = f.next().unwrap();
        if let Some(family) = family {
            let (a, b) = ROOTS[family];
            let suffix = format!("_{token}");
            assert_eq!((extend(a, &suffix), extend(b, &suffix)), (word, item));
        }
        let label = if name != "-" {
            name.to_owned()
        } else if token != "-" {
            let mut color = token.to_owned();
            color[..1].make_ascii_uppercase();
            format!("{color} bulbs")
        } else if word == 0x1082b7df {
            "Yago’s Elegy".to_owned()
        } else {
            format!("Special bulb · {word:08X}")
        };
        assert!(
            bulbs
                .insert(
                    word,
                    Bulb {
                        item,
                        family,
                        token,
                        label,
                        direct: name != "-"
                    }
                )
                .is_none()
        );
    }
    bulbs
});
static OBSERVED: LazyLock<HashSet<u32>> = LazyLock::new(|| {
    stock::glass_sources()
        .flat_map(|(_, _, w)| w.iter().copied())
        .collect()
});
pub(super) fn resolve(data: &mut Catalogue) {
    let mut models: HashMap<_, _> = include_str!("../assets/garage-lights.tsv")
        .lines()
        .map(|line| {
            let mut fields = line.split('\t');
            let model = game_hash(fields.next().unwrap());
            let counts: [u8; 5] = std::array::from_fn(|_| fields.next().unwrap().parse().unwrap());
            (model, counts)
        })
        .collect();
    let mut factory: HashMap<u32, HashSet<u32>> = HashMap::new();
    for (model, _, words) in stock::glass_sources() {
        factory.entry(model).or_default().extend(words);
    }
    for (column, (key, label)) in TYPES.into_iter().enumerate() {
        let kind = data
            .slots
            .iter()
            .position(|(s, _)| s == key)
            .unwrap_or_else(|| {
                data.slots.push((key.into(), label.into()));
                data.slots.len() - 1
            });
        let options = if key == BULB {
            let mut ids = vec![];
            for (&id, b) in BULBS.iter() {
                assert!(data.items.insert(id, b.item).is_none());
                data.names.insert(id, b.label.clone());
                ids.push(id);
            }
            ids.sort_unstable();
            ids
        } else {
            TINTS
                .map(|token| {
                    let name = format!("{key}_{token}");
                    let id = game_hash(&name);
                    let reference = game_hash(&format!("{FRONT}_{token}"));
                    if key == FRONT {
                        assert_eq!(
                            data.items.get(&id),
                            Some(&game_hash(&format!("vehiclemod_{name}")))
                        );
                    } else {
                        assert!(!data.items.contains_key(&id));
                        data.names.insert(id, data.names[&reference].clone());
                    }
                    data.technical_names.insert(id, name);
                    id
                })
                .to_vec()
        };
        for &id in &options {
            let prev = data.loose.insert(id, kind);
            assert!(prev.is_none() || prev == Some(kind));
        }
        for (&model, words) in &factory {
            if options.iter().any(|id| words.contains(id)) {
                models.entry(model).or_default()[column] = 1;
            }
        }
        for (&model, counts) in &models {
            if counts[column] == 0 {
                continue;
            }
            let defs = data.models.entry(model).or_default();
            let stock: Vec<_> = options
                .iter()
                .copied()
                .filter(|w| factory.get(&model).is_some_and(|f| f.contains(w)))
                .collect();
            if let Some(old) = defs.iter_mut().find(|d| d.kind == kind) {
                for id in stock {
                    if !old.stock.contains(&id) {
                        old.stock.push(id);
                    }
                }
                continue;
            }
            defs.push(Definition {
                kind,
                options: options.clone(),
                stock,
                nullable: true,
                livery: None,
            });
        }
    }
}

impl Definition {
    pub(in crate::garage) fn lamp(&self) -> bool {
        TYPES.iter().any(|(k, _)| *k == self.suffix())
    }
    pub(super) fn lamp_record_only(&self) -> bool {
        self.lamp() && self.suffix() != FRONT
    }
    fn family(&self, saved: &Installed) -> Option<usize> {
        if let Some(id) = self.current(saved)
            && let Some(f) = BULBS.get(&id)?.family
        {
            return Some(f);
        }
        let mut found = self.stock.iter().filter_map(|id| BULBS.get(id)?.family);
        let f = found.next()?;
        found.all(|n| n == f).then_some(f)
    }
    fn evidence(&self, id: u32) -> &'static str {
        if self.is_factory(id) {
            "This model"
        } else if OBSERVED.contains(&id) {
            "Other model"
        } else if self.suffix() == FRONT || self.suffix() == BULB {
            "Shop ID"
        } else {
            "Derived ID"
        }
    }
    pub(super) fn bulb_title(&self, id: u32) -> Option<String> {
        if self.suffix() != BULB {
            return None;
        }
        let b = BULBS.get(&id)?;
        Some(if let Some(f) = b.family {
            format!("{} · {}", b.label, (b'A' + f as u8) as char)
        } else if b.direct {
            format!("{} · {id:08X}", b.label)
        } else {
            b.label.clone()
        })
    }
}
