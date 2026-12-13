//! Shared components recovered from local vehicle records. Keep the original
//! representation (record, attached item, or both) and paired seat indices.
use super::*;

const FAMILIES: [(&str, &str, &str); 4] = [
    ("brakediscs", "Brake discs", "brakedisc_"),
    ("tyre_presets", "Tires", "tyre_"),
    ("steering", "Steering wheel", "cmn_stwheel_"),
    ("seats", "Front seats", "cmn_seat_lf_"),
];

// Only these tire presets have been seen together with their mounted tread.
// The item IDs are not hashes of vehiclemod_ + the packed component name.
fn preset(name: &str) -> Option<u32> {
    Some(match name {
        "tyre_lowpro_001" => 0x47a9bb87,
        "tyre_drift_002" => 0xb5d3fd7b,
        "tyre_dump_001" => 0x2f525892,
        "tyre_rally_001" => 0xc6e888b5,
        _ => return None,
    })
}

// Observed packed component + mounted item pairs across the local archive
// survey and factory recipes. A formula match alone is weaker evidence.
pub(in crate::garage) fn observed_item(item: u32) -> bool {
    matches!(
        item,
        0x2ab90bcf
            | 0x4b8259f1
            | 0x83dc4aa8
            | 0x241c61f0
            | 0x5d3ffd6c
            | 0x2f525892
            | 0xb5d3fd7b
            | 0x47a9bb87
            | 0xc6e888b5
            | 0xfa7f108a
            | 0x9539d898
            | 0xe7d92149
            | 0x03ca8984
            | 0x53c52828
            | 0x7ce63cc6
            | 0x31a6386e
            | 0xbd30a889
            | 0x83d45cc9
            | 0x20301582
            | 0xfc7aa384
            | 0xf9372978
            | 0x8ccbed3f
            | 0xe5783042
    )
}

fn display(s: &str) -> String {
    let (style, number) = s.rsplit_once('_').unwrap();
    let style = match style {
        "std" => "Standard",
        "lowpro" => "Low profile",
        "hiend" => "High end",
        "offr" | "offroad" => "Off-road",
        "hr" => "Hot rod",
        "lr" => "Lowrider",
        "mu" => "Muscle",
        "car" => "Road",
        "muhr" => "Muscle / hot rod",
        "lrdonk" => "Lowrider / donk",
        "offroad2d" => "Off-road 2D",
        "quad_offroad" => "Quad off-road",
        other => other,
    };
    let mut label = style.replace('_', " ");
    label[..1].make_ascii_uppercase();
    format!("{label} {}", number.trim_start_matches('0'))
}

pub(super) fn extend(data: &mut Catalogue) {
    // Additional verified game identifiers absent from the main name index.
    for name in [
        "brakedisc_drum_001",
        "brakedisc_drum_002",
        "tyre_quad_offroad_005",
        "cmn_stwheel_street_09",
        "cmn_stwheel_retro_11",
        "cmn_stwheel_hiend_08",
        "cmn_stwheel_street_06",
        "cmn_seat_lf_street_03",
        "cmn_seat_rf_street_03",
        "cmn_seat_lf_lrdonk_01",
        "cmn_seat_rf_lrdonk_01",
    ] {
        data.technical_names
            .insert(game_hash(name), name.to_owned());
    }
    let mut factory: HashMap<u32, HashSet<u32>> = HashMap::new();
    for (model, _, parts) in stock::glass_sources() {
        data.models.entry(model).or_default();
        factory.entry(model).or_default().extend(parts);
    }
    for &(model, _) in models().values() {
        data.models.entry(model).or_default();
    }
    for (suffix, label, prefix) in FAMILIES {
        let kind = data.slots.len();
        data.slots.push((suffix.into(), label.into()));
        let mut options = Vec::new();
        for (&word, key) in &data.technical_names {
            let Some(style) = key.strip_prefix(prefix) else {
                continue;
            };
            assert_eq!(game_hash(key), word);
            let item = match suffix {
                "tyre_presets" => preset(key),
                "seats" => {
                    let partner = game_hash(&format!("cmn_seat_rf_{style}"));
                    assert!(data.technical_names.contains_key(&partner));
                    data.partners.insert(word, partner);
                    Some(game_hash(&format!("vehiclemod_cmn_seats_{style}")))
                }
                _ => Some(game_hash(&format!("vehiclemod_{key}"))),
            };
            if let Some(item) = item {
                assert!(data.items.insert(word, item).is_none());
            }
            data.fitting_labels.insert(word, display(style));
            options.push(word);
        }
        options.sort_by_key(|k| (&data.fitting_labels[k], *k));
        for (&model, defs) in &mut data.models {
            let stock: Vec<_> = options
                .iter()
                .copied()
                .filter(|k| factory.get(&model).is_some_and(|s| s.contains(k)))
                .collect();
            let mut choices = options.clone();
            choices.sort_by_key(|k| !stock.contains(k));
            defs.push(Definition {
                livery:None,
                kind,
                options: choices,
                stock,
                nullable: false,
            });
        }
    }
}

impl Definition {
    pub(in crate::garage) fn fitting(&self) -> bool {
        FAMILIES.iter().any(|f| f.0 == self.suffix())
    }
    pub(in crate::garage) fn available(&self, saved: &Installed, word: u32) -> bool {
        !self.fitting() || saved.row.is_none() || shop_item(word).is_some()
    }
    pub(in crate::garage) fn current(&self, saved: &Installed) -> Option<u32> {
        saved.word.or_else(|| {
            let (_, item) = saved.row?;
            self.options
                .iter()
                .copied()
                .find(|&w| shop_item(w) == Some(item))
        })
    }
}

pub(super) fn conflict(def: &Definition, word: Option<u32>, words: &[u32], attached: bool) -> bool {
    if !def.fitting() {
        return false;
    }
    if word.is_none() && (!attached || def.suffix() != "brakediscs") {
        return true;
    }
    if def.suffix() != "seats" {
        return false;
    }
    let partners = &catalogue().partners;
    let expected = word.and_then(|w| partners.get(&w));
    let mut found = words
        .iter()
        .filter(|w| partners.values().any(|right| right == *w));
    expected.is_none() || found.next() != expected || found.next().is_some()
}

pub(super) fn edit(
    save: &mut Save,
    inv: &Inventory,
    guid: u64,
    record: &mut Record,
    def: &Definition,
    current: &Installed,
    new: u32,
) -> Result<bool, String> {
    if !def.available(current, new) {
        return Err("No matching tire preset is known for this tread.".into());
    }
    if def.current(current) == Some(new) {
        return Ok(false);
    }
    let mut words = record.words();
    if let Some(old) = current.word {
        let mut replace = |old: u32, next: u32| -> Result<(), String> {
            if words.contains(&next) {
                return Err("Duplicate component on this vehicle.".into());
            }
            let pos = words.iter().position(|&k| k == old).ok_or(LAYOUT)?;
            words[pos] = next;
            Ok(())
        };
        replace(old, new)?;
        if let Some(&right) = catalogue().partners.get(&old) {
            replace(right, *catalogue().partners.get(&new).ok_or(LAYOUT)?)?;
        }
        record.set_words(&words)?;
    }
    if let Some((id, old_item)) = current.row {
        let row = inv
            .rows
            .get(&id)
            .filter(|r| {
                r.parent == guid && r.item == old_item && r.slot == current.slot && r.list == 0
            })
            .ok_or(LAYOUT)?;
        let item = shop_item(new).ok_or(LAYOUT)?;
        let path = format!("{INVENTORIES}/0/{}/{ITEM}/$data/{}", LISTS[0], row.pos);
        save.patch_section(INV, &[(&path, json!(item))])?;
    }
    Ok(true)
}

pub(super) fn verify(previous: &Installed, next: &Installed, word: u32) -> bool {
    let expected = match previous.row {
        Some((guid, _)) => {
            let Some(item) = shop_item(word) else {
                return false;
            };
            Some((guid, item))
        }
        None => None,
    };
    !next.locked
        && previous.slot == next.slot
        && next.word == previous.word.map(|_| word)
        && next.row == expected
}
