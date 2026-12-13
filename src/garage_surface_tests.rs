use super::*;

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
    for (model, _, words) in stock::glass_sources() {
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
