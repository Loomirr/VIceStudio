use super::*;
use std::collections::BTreeSet;

#[cfg(feature = "private-comparison-tests")]
#[test]
fn ordinary_and_shared_livery_routes_retain_the_existing_choices() {
    let historical = catalogue_with_livery(stock::legacy_livery_sources());
    let native = catalogue();
    let initial = base_catalogue();
    let mut ordinary = 0;
    let mut shared = 0;
    let mut unresolved = Vec::new();
    let mut added_factory = Vec::new();
    let mut extra = Vec::new();
    for (&model, definitions) in &historical.models {
        let Some(old) = definitions.iter().find(|d| d.wraps()) else { continue };
        let updated = native.models.get(&model).into_iter().flatten().find(|d| d.wraps());
        for &word in &old.options {
            if updated.is_some_and(|def| def.options.contains(&word)) {
                ordinary += 1;
            } else if updated.is_some() && shared_livery::item(word).is_some() {
                shared += 1;
            } else {
                unresolved.push((model, word));
            }
        }
        if let Some(updated) = updated {
            for &word in &updated.options {
                if !old.options.contains(&word) {
                    extra.push((model, word));
                }
                if updated.info(word).is_some_and(|info| info.factory) && !old.info(word).is_some_and(|info| info.factory) {
                    added_factory.push((model, word));
                }
            }
        }
    }
    for (&model, definitions) in &initial.models {
        let Some(previous) = definitions.iter().find(|row| initial.slots[row.kind].0 == "livery") else { continue };
        let next = native.models[&model].iter().find(|row| row.wraps()).unwrap();
        assert!(next.options.starts_with(&previous.options), "Normal native livery prefix changed on {model:08X}");
        assert_eq!(next.nullable, previous.nullable, "Normal native livery removal changed on {model:08X}");
    }
    // The three bison900 designs are bound to bison4 in the vehicle packs and stay reachable
    // only through the confirmed Shared route.
    assert_eq!(ordinary + shared + unresolved.len(), 2560);
    let bison900 = game_hash("bison900");
    for word in [0x36c2da0d, 0x492f7ee6, 0xdfdfdb58] {
        assert!(!historical.models[&bison900].iter().any(|d| d.wraps() && d.options.contains(&word)));
        assert!(shared_livery::item(word).is_some());
    }
    println!("Ordinary livery conservation: {ordinary} ordinary, {shared} approved Shared, {} unresolved", unresolved.len());
    println!("Unresolved ordinary livery pairs: {unresolved:08X?}");
    println!("Additional typed ordinary livery pairs: {}", extra.len());
    println!("Additional independent factory observations inside named ordinary choices: {}", added_factory.len());
    assert!(ordinary > 2400);
    assert!(unresolved.is_empty());
}

#[test]
fn independent_native_reference_does_not_bypass_shared_confirmation() {
    let data = catalogue();
    let model = game_hash("italirsx");
    let def = data.models[&model].iter().find(|entry| entry.wraps()).unwrap();
    let cheetah = 0x7516ec78;
    assert!(!def.options.contains(&cheetah));
    assert!(shared_livery::item(cheetah).is_some());
    let model = game_hash("emerus");
    let def = data.models[&model].iter().find(|entry| entry.wraps()).unwrap();
    let purple = 0xd79833e4;
    assert!(!def.options.contains(&purple));
    assert_eq!(shared_livery::item(purple), Some(0xb4847c89));
}

#[test]
fn same_model_named_kits_recover_the_two_boomazoom_options_and_honeycomb_label() {
    let data = catalogue();
    let boomazoom = &data.models[&0xa9cd7aa5].iter().find(|def| def.wraps()).unwrap();
    for (word, item, label) in [
        (0x29009e01, 0xeed807af, "Spec Ops Boomazoom"),
        (0x2efb3c97, 0xc9ea4d64, "Lowrider Boomazoom"),
    ] {
        assert!(boomazoom.options.contains(&word));
        assert_eq!(boomazoom.edit_item(word), Some(item));
        assert!(boomazoom.aliases(word).contains(&label));
    }
    let emerus = &data.models[&0x4ee74355].iter().find(|def| def.wraps()).unwrap();
    assert!(emerus.aliases(0x7c65e924).contains(&"Honeycomb Emerus"));
}
