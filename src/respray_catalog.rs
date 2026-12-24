//! VIce's shop index. Each named paint stem must match both independent game IDs.
//! See CREDITS.md for the factual item data and limits of the preview palette.
use std::sync::OnceLock;

pub(crate) const BODY: &str = "manufacturer_paint";
pub(crate) const FINISH: &str = "manufacturer_paint_type";
pub(crate) const TINT: &str = "manufacturer_window_tints";
pub(crate) const BASIC: &str = "paynspray_paint";
pub(crate) const FAMILIES: [&str; 12] = [
    "Black", "Gray", "White", "Red", "Blue", "Green", "Pink", "Purple", "Orange", "Yellow",
    "Brown", "Beige",
];

pub(crate) struct Product {
    pub slot: &'static str,
    pub id: u32,
    pub(crate) model: u32,
    pub name: &'static str,
    pub family: &'static str,
    pub rgb: [u8; 3],
    pub stem: Option<&'static str>,
}

impl Product {
    pub(crate) fn finish_group(&self) -> &'static str {
        match self.stem {
            Some(k) if k.starts_with("x_bad_") => "Weathered",
            Some(k) if k.starts_with("x_pop_ior") => "Pop IOR",
            Some(_) => "Standard",
            None => "Unidentified",
        }
    }
}

pub(crate) fn extend(mut h: u32, stem: &str) -> u32 {
    for b in stem.bytes() {
        h = h.wrapping_add(b as u32).wrapping_mul(1025);
        h ^= h >> 6;
    }
    h = h.wrapping_mul(9);
    (h ^ (h >> 11)).wrapping_mul(32769)
}

pub(crate) fn products() -> &'static [Product] {
    static ALL: OnceLock<Vec<Product>> = OnceLock::new();
    ALL.get_or_init(|| {
        let mut rows = vec![];
        let mut samples = std::collections::BTreeMap::new();
        for line in include_str!("../assets/garage-respray.tsv").lines() {
            let [item, family, rgb]: [&str; 3] = line.split('\t').collect::<Vec<_>>().try_into().unwrap();
            let id = u32::from_str_radix(item, 16).unwrap();
            assert!(samples.insert(id, (family, rgb)).is_none());
        }
        for line in include_str!("../assets/shop-paint.tsv").lines() {
            let mut fields = line.split('\t');
            let mut next = || fields.next().unwrap();
            let slot = next();
            let id = u32::from_str_radix(next(), 16).unwrap();
            let model = u32::from_str_radix(next(), 16).unwrap();
            let name = next();
            let (family, rgb) = if slot == BODY {
                samples.remove(&id).expect("missing paint sample")
            } else {
                ("-", "000000")
            };
            let [_, r, g, b] = u32::from_str_radix(rgb, 16).unwrap().to_be_bytes();
            let key = next();
            let stem = (key != "-").then_some(key);
            if let Some(stem) = stem {
                let (item_seed, model_seed) = match slot {
                    BODY => (0x1e4aadba, 0x711b25dd),
                    FINISH => (0x99c8f470, 0x39e3fe60),
                    _ => unreachable!(),
                };
                assert_eq!(id, extend(item_seed, stem));
                assert_eq!(model, extend(model_seed, stem));
            }
            rows.push(Product {
                slot,
                id,
                model,
                name,
                family,
                rgb: [r, g, b],
                stem,
            });
        }
        assert!(samples.is_empty());
        rows.sort_by_key(|row| (row.name, row.stem.is_none(), row.id));
        rows
    })
}
pub(crate) fn find(slot: &str, id: u32) -> Option<&'static Product> {
    products().iter().find(|p| p.slot == slot && p.id == id)
}

/// A packed manufacturer preset refers to the product model, not the inventory item.
pub(crate) fn mounted_product(word: u32) -> Option<&'static Product> {
    static MODELS: OnceLock<std::collections::HashMap<u32,&Product>> = OnceLock::new();
    MODELS.get_or_init(|| {
        let mut map = std::collections::HashMap::new();
        for p in products().iter().filter(|p| matches!(p.slot, TINT | BODY | FINISH)) {
            assert!(map.insert(p.model,p).is_none());
        }
        map
    }).get(&word).copied()
}

// The last-byte addition (before multiplication by 1025) yields eight runs
// of eight consecutive states in BOTH IDs. No text prefix or vehicle is assumed.
pub(crate) fn indexed_colors() -> &'static [[&'static Product; 8]; 8] {
    static GROUPS: OnceLock<[[&Product; 8]; 8]> = OnceLock::new();
    GROUPS.get_or_init(|| {
        let starts: [(u32, u32); 8] = [
            (0x6e5e2e7d, 0x45a844b9),
            (0xc2d14a1a, 0x9fad85de),
            (0xcdd49c61, 0x14167130),
            (0x6a28d1d5, 0xe71c21bb),
            (0xbb374c65, 0x4bf974d2),
            (0xaa706fdc, 0xc8d9c507),
            (0xccc3ceb0, 0xd0b66ad6),
            (0x94f63c86, 0x83ec309a),
        ];
        starts.map(|(item, model)| {
            std::array::from_fn(|i| {
                // Adding a zero byte to the recovered sum performs the remaining mix.
                let product =
                    find(BODY, extend(item + i as u32, "\0")).expect("indexed shop color");
                assert_eq!(product.model, extend(model + i as u32, "\0"));
                product
            })
        })
    })
}

pub(crate) fn named(key: &str) -> Option<&'static Product> {
    static BY_STEM: OnceLock<std::collections::HashMap<&str, &Product>> = OnceLock::new();
    BY_STEM
        .get_or_init(|| {
            products()
                .iter()
                .filter_map(|p| Some((p.stem?, p)))
                .collect()
        })
        .get(key)
        .copied()
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn indexed_colors_preserve_distinct_shop_ids() {
        let sets = indexed_colors();
        let ids: std::collections::BTreeSet<_> = sets.iter().flatten().map(|p| p.id).collect();
        assert_eq!(ids.len(), 64);
        assert_eq!(sets[7][0].name, "Sea Wash");
        assert_eq!(sets[7][1].name, "Seafoam");
        assert_ne!(sets[3][0].id, sets[6][6].id);
        assert_eq!(sets[3][0].name, "Ladybug");
        assert_eq!(sets[6][6].name, "Ladybug");
        assert!(sets.iter().flatten().all(|p| p.stem.is_none()));
    }

    #[test]
    fn tint_product_names_match_item_and_model_independently() {
        // Reversing Orange and Front 10% Back 40% gives two prefix pairs.
        // Cross-check the remaining products without assigning a third pane.
        let mut checked = [0; 2];
        for p in products().iter().filter(|p| p.slot == TINT) {
            let (family, suffix, seeds) = match p.name {
                "Orange" | "Red" | "Pink" | "Purple" | "Blue" | "Cyan" | "Green" | "Yellow" => {
                    (0, p.name.to_ascii_lowercase(), [42129768, 2395095652])
                }
                label if label.starts_with("Front ") => {
                    let (front, back) = label
                        .strip_prefix("Front ")
                        .unwrap()
                        .split_once("% Back ")
                        .unwrap();
                    (
                        1,
                        format!("{front}_{}", back.strip_suffix('%').unwrap()),
                        [1560200745, 3689036317],
                    )
                }
                _ => continue,
            };
            assert_eq!(
                seeds.map(|seed| extend(seed, &suffix)),
                [p.id, p.model],
                "{}",
                p.name
            );
            checked[family] += 1;
        }
        assert_eq!(checked, [8, 5]);
    }

    #[test]
    fn respray_shop_ids_and_labels() {
        use std::collections::BTreeSet;
        let rows = products();
        assert_eq!(
            rows.len(),
            rows.iter().map(|p| p.id).collect::<BTreeSet<_>>().len()
        );
        for (slot, n) in [(BODY, 250), (FINISH, 40), (TINT, 20), (BASIC, 5)] {
            assert_eq!(
                rows.iter()
                    .filter(|p| p.slot == slot)
                    .map(|p| p.name)
                    .collect::<BTreeSet<_>>()
                    .len(),
                n
            );
        }
        assert_eq!(
            FAMILIES.map(|f| rows
                .iter()
                .filter(|p| p.family == f)
                .map(|p| p.name)
                .collect::<BTreeSet<_>>()
                .len()),
            // Dynamite counts as red: that is its part name and how it looks in game.
            [13, 25, 5, 23, 52, 39, 18, 8, 10, 12, 29, 16]
        );
        assert_eq!(named("metal_chrome").unwrap().name, "Chrome");
        assert_eq!(["Standard", "Weathered", "Pop IOR", "Unidentified"].map(|group|
            rows.iter().filter(|p|p.slot == FINISH && p.finish_group() == group).count()
        ), [20, 9, 10, 1]);
        assert_eq!(named("torero_red").unwrap().name, "Torero");
        assert_eq!(find(TINT, 0xe056c07b).unwrap().name, "Front 50% Back 70%");
        assert!(find(BODY, 0xe056c07b).is_none());
    }
}
