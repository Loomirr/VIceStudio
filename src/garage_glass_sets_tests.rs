use super::*;

const MODES: [Scope; 3] = [Scope::Complete, Scope::Adjacent, Scope::Shades];

#[cfg(feature = "private-comparison-tests")]
#[test]
fn glass_sets_layouts() {
    let eligible = |m: u32, w: &[u32]| {
        positions(w).is_some_and(|at| examples(m).iter().any(|s| s.fields != at.map(|i| w[i])))
    };
    let total = stock::glass_sources()
        .filter(|(_, _, w)| positions(w).is_some())
        .count();
    let models = stock::glass_sources()
        .filter(|(m, _, w)| eligible(*m, w))
        .map(|(m, _, _)| m)
        .collect::<std::collections::HashSet<_>>();
    eprintln!(
        "Glass sets census {total} layouts, {} models with variants",
        models.len()
    );
    let old = stock::legacy_appearance_sources().filter_map(|(model, _, words)| {
        let at = positions(words)?;
        let panes = pane_words(words).ok()?;
        Some((model, at.map(|i| words[i]), panes))
    }).collect::<Vec<_>>();
    let old_effects: std::collections::BTreeSet<_> = old.iter().copied().collect();
    let mut native_matches = 0;
    for &(model, fields, panes) in &old_effects {
        native_matches += usize::from(examples(model).iter().any(|set| set.fields == fields
            && set.panes.map(|p| p.map(Some)).unwrap_or([None; 3]) == panes));
    }
    eprintln!("Glass retained coverage: {native_matches}/{} historical distinct model/field/pane choices", old_effects.len());
    assert!(total >= 322 && models.len() >= 22 && native_matches > 0);
    let mut counts = [0usize; 3];
    let mut supported = std::collections::HashSet::new();
    let mut fixtures = std::collections::BTreeMap::new();
    for (model, name, words) in stock::glass_sources() {
        if !eligible(model, words) || fixtures.contains_key(&model) { continue; }
        if let Some((save, guid)) = stock::native_appearance_sample(model, words) {
            fixtures.insert(model, (name, save, guid));
        }
    }
    for (name, save, guid) in fixtures.into_values() {
        let data = mixer::snapshot(&save).unwrap();
        let car = data.car(guid).unwrap();
        let model = car.model.unwrap();
        for &source in examples(model) {
            for (k, scope) in MODES.into_iter().enumerate() {
                let Some(plan) = Review::new(car, source, scope, Purchase::Keep) else {
                    continue;
                };
                for (i, word) in car.words.iter().enumerate() {
                    let expected = match (
                        SERIES.iter().position(|s| s.contains(word)),
                        WORDS.get(word),
                    ) {
                        (Some(j), _) if scope != Scope::Shades => source.fields[j],
                        (_, Some(p)) if scope != Scope::Adjacent => source.panes.unwrap()[p.ch],
                        _ => *word,
                    };
                    assert_eq!(plan.after[i], expected);
                }
                let append =
                    scope != Scope::Adjacent && pane_words(&car.words).unwrap() == [None; 3];
                assert_eq!(
                    plan.after.len(),
                    car.words.len() + if append { 3 } else { 0 }
                );
                if scope != Scope::Adjacent {
                    assert_eq!(
                        pane_words(&plan.after).unwrap(),
                        source.panes.unwrap().map(Some)
                    );
                }
                let mut edited = save.clone();
                plan.apply(&mut edited, car)
                    .unwrap_or_else(|e| panic!("{name} -> {} {scope:?}: {e}", source.name));
                let decoded = Save::load(&edited.bytes()).unwrap();
                assert!(decoded.section_bytes(INV) == save.section_bytes(INV));
                assert_eq!(
                    mixer::snapshot(&decoded).unwrap().car(guid).unwrap().words,
                    plan.after
                );
                if counts[k] == 0 {
                    assert!(plan.apply(&mut edited, car).is_err());
                    assert!(edited.bytes() == decoded.bytes());
                    let mut bad = plan.clone();
                    bad.after[0] ^= 1;
                    assert!(bad.apply(&mut save.clone(), car).is_err());
                    let foreign = Set {
                        name: "Unrelated model",
                        ..source
                    };
                    assert!(Review::new(car, foreign, scope, Purchase::Keep).is_none());
                }
                counts[k] += 1;
                supported.insert(model);
            }
        }
    }
    eprintln!("Glass sets tests {counts:?} on {} models", supported.len());
    assert!(supported.is_subset(&models));
    assert!(supported.len() >= 22);
    assert!(examples(*supported.iter().next().unwrap()).windows(2).all(|rows| rows[0].name <= rows[1].name));
    assert!(counts.into_iter().all(|n| n > 0));
    let valid = SERIES.map(|s| s[0]);
    assert!(positions(&valid).is_some());
    assert!(positions(&valid[..3]).is_none());
    let mut bad = valid.to_vec();
    bad.push(SERIES[0][1]);
    assert!(positions(&bad).is_none());
    bad.pop();
    bad[2] = SERIES[2][1];
    assert!(positions(&bad).is_none());
}

#[cfg(feature = "private-comparison-tests")]
#[test]
fn remaining_factory_sets_can_be_compared_with_pane_and_pair_mix() {
    let effect = |parts: &[u32]| Some((positions(parts)?.map(|index| parts[index]), pane_words(parts).ok()?));
    let mut absent = std::collections::BTreeMap::new();
    for (model, name, words) in stock::legacy_appearance_sources() {
        let Some((fields, panes)) = effect(words) else { continue };
        if examples(model).iter().any(|set| set.fields == fields
            && set.panes.map(|p| p.map(Some)).unwrap_or([None; 3]) == panes) {
            continue;
        }
        absent.entry((model, fields, panes)).or_insert(name);
    }
    let native: Vec<_> = stock::glass_sources().collect();
    let mut mixed = 0;
    let mut blocked = Vec::new();
    for ((model, fields, panes), name) in absent {
        let mut seen = std::collections::BTreeSet::new();
        let candidates = native.iter().filter(|&&(owner, _, words)| owner == model && effect(words).is_some());
        let mut matches = false;
        for &(_, _, words) in candidates {
            let (starting_fields, starting_panes) = effect(words).unwrap();
            if starting_fields[2..] != fields[2..] || !seen.insert((starting_fields, starting_panes)) {
                continue;
            }
            let Some((mut save, guid)) = stock::native_appearance_sample(model, words) else { continue };
            let view = mixer::snapshot(&save).unwrap();
            let car = view.car(guid).unwrap();
            let Ok(request) = mixer::prove_factory_mix(car, panes, [fields[0], fields[1]]) else { continue };
            if request.apply(&mut save, car).is_err() {
                continue;
            }
            let updated = mixer::snapshot(&save).unwrap();
            if updated.car(guid).and_then(|car| effect(&car.words)) == Some((fields, panes)) {
                matches = true;
                break;
            }
        }
        if matches {
            mixed += 1;
        } else {
            blocked.push((model, name));
        }
    }
    println!("Existing Mix panes recreates {mixed}/{} missing parked glass effects", mixed + blocked.len());
    println!("Parked glass effects with no matched stock starting route: {blocked:08X?}");
    assert_eq!(mixed, 24);
    assert_eq!(blocked, [(0x65BCA221, "Pumper"), (0x898ECCEA, "Boxville (mission version b0fa08f4, config 0)")]);
}

#[cfg(feature = "private-comparison-tests")]
#[test]
fn parked_boxville_donor_recreates_the_exact_missing_glass_and_rechecks_source() {
    let model = game_hash("boxville");
    let donor_title = "Boxville (mission version b0fa08f4, config 0)";
    let mut save = stock::bridge_donor_fixture();
    let receiving = stock::glass_sources().filter(|&(owner, _, _)| owner == model)
        .filter(|&(_, _, words)| positions(words).is_some_and(|_| matches!(pane_words(words), Ok([Some(_), Some(_), Some(_)]))))
        .find_map(|(_, _, words)| stock::park_native_appearance_sample(&mut save, model, words, "AP REC")).unwrap();
    let supplying = stock::park_bridge_donor(&mut save, model, donor_title).unwrap();
    let overview = mixer::snapshot(&save).unwrap();
    let car = overview.car(receiving).unwrap();
    let donor = overview.car(supplying).unwrap();
    assert!(parked_source(car, car).is_none());
    assert!(available(car, &overview));
    let plan = Review::from_parked(car, donor, Scope::Complete, Purchase::Keep).unwrap();
    let mut different = donor.words.clone();
    let front = indices(&different).unwrap()[0].unwrap();
    let first = pane_id(0, "black_00");
    different[front] = if different[front] == first { pane_id(0, "black_05") } else { first };
    let mut stale_donor = save.clone();
    mixer::write_verified(&mut stale_donor, donor, &different, false, None).unwrap();
    let unchanged = stale_donor.bytes();
    assert!(plan.apply(&mut stale_donor, car).is_err());
    assert_eq!(stale_donor.bytes(), unchanged);
    let inventory = save.section_bytes(INV).unwrap().to_vec();
    plan.apply(&mut save, car).unwrap();
    let checkout = Save::load(&save.bytes()).unwrap();
    let after = mixer::snapshot(&checkout).unwrap();
    let updated = after.car(receiving).unwrap();
    assert_eq!(positions(&updated.words).unwrap().map(|pos| updated.words[pos]), plan.source.fields);
    assert_eq!(pane_words(&updated.words).unwrap(), pane_words(&donor.words).unwrap());
    assert_eq!(after.car(supplying).unwrap().raw, donor.raw);
    assert_eq!(checkout.section_bytes(INV).unwrap(), inventory);
}

#[cfg(feature = "private-comparison-tests")]
#[test]
fn oracle_compare_explicit_boxville_sources_on_original_receiver_records() {
    use crate::garage::equipment::tint::tint_oracle as oracle;
    let mut results = Vec::new();
    let mut count = [0;3];
    for case in oracle::read("sets") {
        let (prior,guid) = oracle::load(&case);
        let reports = case["cases"].as_array().unwrap();
        for effect in reports {
            let mut save = prior.clone();
            let scope = [Scope::Complete,Scope::Adjacent,Scope::Shades][effect["scope"].as_u64().unwrap() as usize];
            let model = case["model"].as_u64().unwrap() as u32;
            let donor_title = effect["name"].as_str().unwrap();
            stock::add_oracle_glass_donor_room(&mut save).unwrap();
            let donor_guid = stock::park_oracle_glass_donor(&mut save,model,donor_title)
                .unwrap_or_else(|error| panic!("{} <- {donor_title}: {error}",case["name"]));
            let view = mixer::snapshot(&save).unwrap();
            let car = view.car(guid).unwrap();
            let donor = view.car(donor_guid).unwrap();
            assert_eq!(oracle::digest(car.raw.as_ref().unwrap()),case["record_hash"].as_str().unwrap());
            let Some(plan) = Review::from_parked(car,donor,scope,Purchase::Keep) else {
                results.push(json!({"receiver":case["name"],"donor":donor_title,"scope":effect["scope"],"unavailable":true}));
                count[0]+=1;
                continue;
            };
            let inv = save.section_bytes(INV).unwrap().to_vec();
            let donor_byte = donor.raw.clone();
            plan.apply(&mut save,car).unwrap();
            let reopened = Save::load(&save.bytes()).unwrap();
            let read = mixer::snapshot(&reopened).unwrap();
            assert_eq!(read.car(donor_guid).unwrap().raw,donor_byte);
            assert_eq!(reopened.section_bytes(INV).unwrap(),inv);
            let found = oracle::record(&reopened,guid);
            let exact = oracle::same_effect(&found,&effect["expected"]);
            count[0]+=1;
            count[1]+=usize::from(exact);
            count[2]+=usize::from(found["words"] == effect["expected"]["words"]);
            if !exact { results.push(json!({"receiver":case["name"],"donor":donor_title,"scope":effect["scope"],"unavailable":false})); }
        }
    }
    oracle::write("parked-sets-results",&results);
    println!("Boxville parked transfers [prior, exact target slots and fields, exact words] {count:?}");
    assert_eq!(count[0],22);
}
