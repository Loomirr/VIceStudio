use super::*;

#[cfg(feature = "private-comparison-tests")]
#[test]
fn surface_ids_match_factory_and_do_not_alias() {
    let data = catalogue();
    let mut observed = HashSet::new();
    let mut ids = HashSet::new();
    assert_eq!(data.packed_surfaces.len(), 112);
    for &k in &data.packed_surfaces {
        let mut labels = HashSet::new();
        assert!(data.finishes[&k].len() >= 2);
        for &word in &data.finishes[&k] {
            assert!(ids.insert(word));
            assert!(labels.insert(&data.names[&word]));
            assert_eq!(data.loose[&word], k);
            assert_eq!(game_hash(&data.technical_names[&word]), word);
            assert_eq!(shop_item(word), None);
        }
    }
    for defs in data.models.values() {
        let mut types = HashSet::new();
        for d in defs {
            if d.packed_surface() {
                assert!(types.insert(d.kind));
                assert!(!d.nullable && d.options.is_empty());
            }
            assert!(d.options.iter().all(|w| !ids.contains(w)));
        }
    }
    let fixture = Save::load(include_bytes!("../fixtures/garage-story.jsav")).unwrap();
    let (inv, cars) = garage(&fixture).unwrap();
    let mut duplicates = 0;
    for (model, _, words) in stock::legacy_appearance_sources() {
        let mut unique = HashSet::new();
        for &word in words.iter().filter(|w| ids.contains(w)) {
            let d = definitions(model)
                .iter()
                .find(|d| d.packed_surface() && d.accepts_saved(word))
                .unwrap();
            if !unique.insert(d.kind) {
                assert_eq!(model, game_hash("chino"));
                assert_eq!(d.suffix(), "respray_eng_airfilter_case");
                let mut record = cars[0].record.clone();
                record.set_words(words).unwrap();
                let i = definitions(model)
                    .iter()
                    .position(|x| x.kind == d.kind)
                    .unwrap();
                let body = inventory(&inv, u64::MAX, model, "chino", &record);
                assert!(body[i].locked);
                duplicates += 1;
            }
            observed.insert(word);
        }
    }
    assert_eq!(ids.len(), 741);
    assert_eq!(duplicates, 2);
    assert_eq!(observed, ids);
    println!(
        "Surface {} IDs, {} slots, {} models",
        ids.len(),
        data.packed_surfaces.len(),
        data.models
            .values()
            .filter(|defs| defs.iter().any(Definition::packed_surface))
            .count()
    );
}

#[test]
fn native_paint_and_trim_preserve_model_boundaries() {
    let data = catalogue();
    let fixture = Save::load(include_bytes!("../fixtures/garage-story.jsav")).unwrap();
    let (inv, cars) = garage(&fixture).unwrap();
    let mut totals = [0usize; 6];
    for (model, name, words) in stock::glass_sources() {
        let defs = definitions(model);
        let mut sites = std::collections::BTreeMap::<usize, Vec<u32>>::new();
        for &w in words {
            if let Some(&k) = data.loose.get(&w) {
                if data.packed_surfaces.contains(&k) || data.threads.contains_key(&w) {
                    sites.entry(k).or_default().push(w);
                }
            }
        }
        for (kind, ids) in sites {
            let stitch = data.threads.contains_key(&ids[0]);
            totals[usize::from(stitch)] += 1;
            let matching: Vec<_> = defs.iter().enumerate().filter(|(_,d)| d.kind == kind).collect();
            if matching.is_empty() {
                totals[2+usize::from(stitch)] += 1;
                assert!(ids.iter().all(|&w| !defs.iter().any(|d| d.accepts_saved(w))),"{name}");
                continue;
            }
            assert_eq!(matching.len(), 1, "{name}");
            let (index, def) = matching[0];
            assert!(ids.iter().all(|&w| def.accepts_saved(w)), "{name}");
            if ids.len() > 1 {
                totals[4+usize::from(stitch)] += 1;
                let mut record = cars[0].record.clone();
                record.set_words(words).unwrap();
                let fitted = inventory(&inv, u64::MAX, model, name, &record);
                assert!(fitted[index].locked, "{name} {}", def.suffix());
            }
        }
    }
    println!("Native surface and stitching groups, outside model, duplicate locked {totals:?}");
    assert_eq!(totals, [73411, 2949, 1000, 0, 0, 2]);
    assert!(totals[0] > 0 && totals[2] > 0);
}

#[test]
fn surfaces_have_unique_names_refuse_unsupported_targets_and_change_only_the_finish() {
    use crate::garage::{apply, garage, stock, Change};
    let data = catalogue();
    let (mut suffixes, mut titles) = (HashSet::new(), HashSet::new());
    for &kind in &data.packed_surfaces {
        let (suffix, title) = &data.slots[kind];
        assert!(suffixes.insert(suffix.clone()) && titles.insert(title.clone()), "{suffix}");
        let mut labels = HashSet::new();
        assert!(data.finishes[&kind].iter().all(|w| labels.insert(&data.names[w])), "{suffix}");
    }
    assert_eq!(suffixes.len(), 112);

    // A native recipe car with one saved surface finish and another surface slot left empty.
    let surface = |w: &u32| data.loose.get(w).is_some_and(|k| data.packed_surfaces.contains(k));
    let (source, guid) = stock::glass_examples(|_, parts| parts.iter().any(|w| surface(w)))
        .find_map(|(_, save, guid)| {
            let car = garage(&save).unwrap().1.into_iter().find(|c| c.guid == guid)?;
            let defs = definitions(car.model);
            let saved = defs.iter().enumerate().any(|(i, d)| d.packed_surface() && car.body[i].word.is_some() && !car.body[i].locked);
            let empty = defs.iter().enumerate().any(|(i, d)| d.packed_surface() && car.body[i].word.is_none());
            (saved && empty).then_some((save, guid))
        })
        .expect("a recipe car with a saved and an empty surface slot");
    let find = |s: &Save| garage(s).unwrap().1.into_iter().find(|c| c.guid == guid).unwrap();
    let car = find(&source);
    let defs = definitions(car.model);
    let (slot, def) = defs.iter().enumerate()
        .find(|(i, d)| d.packed_surface() && car.body[*i].word.is_some() && !car.body[*i].locked).unwrap();
    let old = car.body[slot].word.unwrap();
    let new = *data.finishes[&def.kind].iter().find(|&&w| w != old && !car.record.has_word(w)).unwrap();

    let mut edited = source.clone();
    assert_eq!(apply(&mut edited, &car, Change::Body(slot, Some(new))), Ok(true));
    let reopened = Save::load(&edited.bytes()).unwrap();
    let after = find(&reopened);
    let expected: Vec<_> = car.record.words().into_iter().map(|w| if w == old { new } else { w }).collect();
    assert_eq!(after.record.words(), expected);
    for (id, body) in source.section_bodies().filter(|(id, _)| *id != crate::garage::VEH) {
        assert_eq!(reopened.section_bytes(id), Some(body), "{id:08x}");
    }
    let bytes = edited.bytes();
    assert_eq!(apply(&mut edited, &after, Change::Body(slot, Some(new))), Ok(false));
    assert_eq!(edited.bytes(), bytes);

    let (empty, empty_def) = defs.iter().enumerate()
        .find(|(i, d)| d.packed_surface() && car.body[*i].word.is_none()).unwrap();
    let mut refused = source.clone();
    let before = refused.bytes();
    assert!(apply(&mut refused, &car, Change::Body(empty, Some(data.finishes[&empty_def.kind][0]))).is_err());
    let foreign = *data.finishes[&empty_def.kind].iter().find(|w| !data.finishes[&def.kind].contains(w)).unwrap();
    assert!(apply(&mut refused, &car, Change::Body(slot, Some(foreign))).is_err());
    assert_eq!(refused.bytes(), before);
}
