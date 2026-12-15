//! Retail kit IDs and typed components shared by different vehicle identifiers.
use serde::Deserialize;
use std::collections::{BTreeMap, HashSet};
use std::sync::OnceLock;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Links {
    tagged_kits: BTreeMap<u32, u32>,
    variant_components: BTreeMap<u32, [u32; 3]>,
}

impl Links {
    fn valid(&self) -> bool {
        let valid_id = |w: u32| w != 0 && w != u32::MAX;
        let mut seen = HashSet::new();
        !self.tagged_kits.is_empty()
            && self
                .tagged_kits
                .iter()
                .all(|(&model, &item)| valid_id(model) && valid_id(item) && seen.insert(item))
            && !self.variant_components.is_empty()
            && self
                .variant_components
                .iter()
                .all(|(&word, &[owner, variant, spec])| {
                    owner != variant && [word, owner, variant, spec].into_iter().all(valid_id)
                })
    }
}

fn links() -> &'static Links {
    static DATA: OnceLock<Links> = OnceLock::new();
    DATA.get_or_init(|| {
        let links: Links = serde_json::from_str(include_str!("../assets/garage-shop-links.json"))
            .expect("garage shop links");
        assert!(links.valid(), "invalid garage shop links");
        links
    })
}

pub(super) fn reserved_items() -> impl Iterator<Item = u32> {
    links().tagged_kits.values().copied()
}

pub(super) fn shared_components() -> impl Iterator<Item = (u32, u32)> {
    links()
        .variant_components
        .iter()
        .map(|(&word, link)| (word, link[0]))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reject_self_references_and_duplicate_kit_items() {
        let mut sample = Links {
            tagged_kits: BTreeMap::from([(3, 12), (4, 13)]),
            variant_components: BTreeMap::from([(9, [8, 7, 6])]),
        };
        assert!(sample.valid());
        sample.tagged_kits.insert(4, 12);
        assert!(!sample.valid());
        sample.tagged_kits.insert(4, 13);
        sample.variant_components.insert(9, [8, 8, 6]);
        assert!(!sample.valid());
    }

    #[test]
    fn reservations_match_exact_shop_products() {
        #[derive(Deserialize)]
        struct Products {
            items: BTreeMap<u32, u32>,
        }
        let products: Products =
            serde_json::from_str(include_str!("../assets/vehicle-shop.json")).unwrap();
        assert_eq!(reserved_items().count(), 4);
        for (key, item) in &links().tagged_kits {
            assert_eq!(products.items.get(key), Some(item));
        }
        assert_eq!(shared_components().count(), 14);
    }
}
