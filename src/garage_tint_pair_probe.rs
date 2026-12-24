// Test-only evidence route. Files are read-only; output omits save identity.
use super::*;

fn select(save: &Save, model: u32) -> Result<(Car, Vehicle, u64), String> {
    let (inventory, parked) = garage(save)?;
    let overview = Overview::read(save, &inventory, &parked)?;
    let mut found = parked.into_iter().filter(|car| car.model == model);
    let car = found.next().ok_or("The model is not in a supported garage bay.")?;
    if found.next().is_some() {
        return Err("Multiple parked copies; no vehicle identity inferred.".into());
    }
    let parent = inventory.rows.get(&car.guid).ok_or(LAYOUT)?.parent;
    let entry = overview.vehicles.into_iter().find(|v| v.guid == car.guid).ok_or(LAYOUT)?;
    if entry.raw.is_none() || entry.words != car.record.words() {
        return Err("Vehicle record views do not agree.".into());
    }
    Ok((car, entry, parent))
}

fn tracked(word: u32) -> bool {
    !tint::preserved(&[word], &[])
}

fn tracked_words(vehicle: &Vehicle) -> Vec<Value> {
    vehicle.words.iter().copied().enumerate().filter(|&(_, word)| tracked(word))
        .map(|(position, word)| json!({"position": position, "word": format!("{word:08X}")}))
        .collect()
}

fn purchases(vehicle: &Vehicle) -> Result<Vec<String>, String> {
    let links = vehicle.appearance.get(shop::TINT).ok_or(LAYOUT)?;
    if links.len() > 1 {
        return Err("Conflicting linked tint purchases.".into());
    }
    Ok(links.iter().map(|item| format!("{item:08X}")).collect())
}

fn same_instance(a: &(Car, Vehicle, u64), b: &(Car, Vehicle, u64)) -> bool {
    a.0.guid == b.0.guid && a.0.key == b.0.key && a.0.spot == b.0.spot
        && a.1.serial == b.1.serial && a.2 == b.2
}

fn evidence(before: &Save, after: &Save, model: u32, reload: Option<&Save>) -> Result<Value, String> {
    let a = select(before, model)?;
    let b = select(after, model)?;
    if !same_instance(&a, &b) {
        return Err("Parked vehicle or bay identity differs; no pair inferred.".into());
    }
    let before_words = tracked_words(&a.1);
    let after_words = tracked_words(&b.1);
    let before_purchase = purchases(&a.1)?;
    let after_purchase = purchases(&b.1)?;
    let other_words = |v: &Vehicle| v.words.iter().copied().filter(|&w| !tracked(w)).collect::<Vec<_>>();
    let other_appearance_equal = a.1.appearance.iter().filter(|(k, _)| **k != shop::TINT)
        .eq(b.1.appearance.iter().filter(|(k, _)| **k != shop::TINT));
    let reopened = reload.map(|save| -> Result<Value, String> {
        let c = select(save, model)?;
        if !same_instance(&b, &c) {
            return Err("Reload does not preserve parked vehicle and bay identity.".into());
        }
        let words = tracked_words(&c.1);
        let purchased = purchases(&c.1)?;
        Ok(json!({
            "tracked_words": words,
            "linked_purchase": purchased,
            "same_tracked_words_and_purchase": words == after_words && purchased == after_purchase,
        }))
    }).transpose()?;
    Ok(json!({
        "model": format!("{model:08X}"),
        "before": { "tracked_words": before_words, "linked_purchase": before_purchase },
        "after": { "tracked_words": after_words, "linked_purchase": after_purchase },
        "trackable_packed_words_changed": before_words != after_words,
        "linked_purchase_changed": before_purchase != after_purchase,
        "other_ordered_words_unchanged": other_words(&a.1) == other_words(&b.1),
        "other_appearance_links_unchanged": other_appearance_equal,
        "plate_unchanged": a.0.record.plate() == b.0.record.plate(),
        "reload": reopened,
        "scope": "Recognized editor tint words and linked item only; not proof of rendered panes, other save fields, or game persistence without a real reload.",
    }))
}

#[cfg(feature = "private-comparison-tests")]
#[test]
fn tint_pair_evidence_distinguishes_synthetic_purchase_only() {
    let start = Save::load(&profile_sample()).unwrap();
    let end = Save::load(&paid_glass_sample()).unwrap();
    let info = evidence(&start, &end, game_hash("penumbra"), Some(&end)).unwrap();
    assert_eq!(info["trackable_packed_words_changed"], false);
    assert_eq!(info["linked_purchase_changed"], true);
    assert_eq!(info["other_ordered_words_unchanged"], true);
    assert_eq!(info["other_appearance_links_unchanged"], true);
    assert_eq!(info["plate_unchanged"], true);
    assert_eq!(info["reload"]["same_tracked_words_and_purchase"], true);
    let failure = evidence(&start, &end, game_hash("penumbra"), Some(&start)).unwrap();
    assert_eq!(failure["reload"]["same_tracked_words_and_purchase"], false);
}

#[test]
#[ignore = "optional read-only probe for user-owned already-readable local observations"]
fn local_parked_tint_pair_probe() {
    use std::{env, fs, io::Read};
    fn open(path: std::ffi::OsString) -> Save {
        let file = fs::File::open(path).expect("Cannot open selected JSAV.");
        let mut bytes = Vec::new();
        file.take(32 * 1024 * 1024 + 1).read_to_end(&mut bytes).expect("Cannot read selected JSAV.");
        assert!(bytes.len() <= 32 * 1024 * 1024, "Selected slot exceeds the 32 MiB audit limit.");
        Save::load(&bytes).expect("Selected slot is not a supported readable JSAV.")
    }
    let before = open(env::var_os("VICE_TINT_BEFORE").expect("Set VICE_TINT_BEFORE."));
    let after = open(env::var_os("VICE_TINT_AFTER").expect("Set VICE_TINT_AFTER."));
    let reload = env::var_os("VICE_TINT_RELOAD").map(open);
    let model = env::var("VICE_TINT_MODEL").expect("Set VICE_TINT_MODEL.");
    assert!(model.len() == 8 && model.bytes().all(|c| c.is_ascii_hexdigit()), "Use an eight-digit model ID.");
    let model = u32::from_str_radix(&model, 16).unwrap();
    let report = evidence(&before, &after, model, reload.as_ref()).expect("Pair was not unambiguous.");
    println!("{}", serde_json::to_string_pretty(&report).unwrap());
}
