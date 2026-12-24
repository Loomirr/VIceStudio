use super::*;

#[path="garage_film_custom_tests.rs"]
mod custom;

#[cfg_attr(not(feature = "private-comparison-tests"), ignore = "requires external comparison data")]
#[test]
fn compact_trial_factory() {
    let mut tested = 0;
    let mut automatic = 0;
    let mut classes = BTreeSet::new();
    for (title, original, guid) in exact_original_compact_inputs() {
        let garage = mixer::snapshot(&original).unwrap();
        let car = garage.car(guid).unwrap();
        let m = car.model.unwrap();
        classes.insert(m);
        assert!(trial::reviewed_basis(m, &car.words).is_some());
        automatic += usize::from(trial_available(m, &car.words));
        let mut changed = car.words.clone();
        changed.push(0xdeadbeef);
        assert!(plan(&changed, m, &[], Choice::Trial(DARK[0])).is_err());
        assert!(plan(&car.words, m, &[DARK[0]], Choice::Trial(DARK[1])).is_err());
        assert!(plan(&car.words, m, &[DARK[0], DARK[0]], Choice::Trial(DARK[0])).is_err());
        assert!(plan(&car.words, m, &[0xdeadbeef], Choice::Trial(DARK[0])).is_err());
        for id in (0..3).flat_map(films) {
            let mut draft = original.clone();
            apply(&mut draft, car, Choice::Trial(id))
                .unwrap_or_else(|e| panic!("{title} {id:08X} {e}"));
            let expected = product(id).unwrap().model;
            let mut decoded = Save::load(&draft.bytes()).unwrap();
            let reread = mixer::snapshot(&decoded).unwrap();
            let fitted = reread.car(guid).unwrap();
            assert_eq!(
                fitted.words.split_last(),
                Some((&expected, car.words.as_slice()))
            );
            assert_eq!(fitted.appearance[shop::TINT], [id]);
            assert!(plan(&fitted.words, m, &[id], Choice::Trial(id)).is_err());
            assert!(plan(&fitted.words, m, &[id ^ 1], Choice::RemoveTrial).is_err());
            assert!(apply(&mut decoded, car, Choice::Trial(id)).is_err());
            assert!(decoded.bytes() == draft.bytes());
            apply(&mut decoded, fitted, Choice::RemoveTrial).unwrap();
            let final_state = mixer::snapshot(&Save::load(&decoded.bytes()).unwrap()).unwrap();
            let restored = final_state.car(guid).unwrap();
            assert!(
                restored.raw == car.raw
                    && restored.appearance == car.appearance
                    && restored.items == car.items
            );
            tested += 1;
        }
        eprintln!("Compact trial {title} restored");
    }
    eprintln!("Compact trial {tested} writes on {} models", classes.len());
    assert_eq!(tested, 280);
    assert_eq!(automatic, 2);
    assert_eq!(classes.len(), 12);
    for (m, _, w) in stock::glass_sources() {
        if manufacturer::film_base(w, m).is_some() && trial::basis(m, w).is_none() {
            assert!(!trial_available(m, w));
        }
        if direct(w).is_some() || pane_words(w).unwrap() != [None; 3] {
            assert!(plan(w, m, &[], Choice::Trial(DARK[0])).is_err());
        }
        assert!(plan(w, m, &[], Choice::RemoveTrial).is_err());
    }
}

#[cfg(feature = "private-comparison-tests")]
#[test]
fn compact_trial_purchases() {
    let mut counts = [0; 2];
    let automatic = stock::glass_examples(|m, w| manufacturer::film_base(w, m).is_some())
        .map(|(title, save, guid)| (title.to_owned(), save, guid, false));
    let explicit = exact_original_compact_inputs().into_iter()
        .map(|(title, save, guid)| (title, save, guid, true));
    for (title, original, guid, single) in automatic.chain(explicit) {
        let garage = mixer::snapshot(&original).unwrap();
        let car = garage.car(guid).unwrap();
        let model = car.model.unwrap();
        for id in (0..3).flat_map(films) {
            let edit = if single {
                Choice::Trial(id)
            } else {
                Choice::StartFilm(id)
            };
            let want = plan(&car.words, model, &[], edit).unwrap();
            let mut paid = original.clone();
            appearance_capture::edit_inventory_tint(&mut paid, car, Some(id)).unwrap();
            let linked = mixer::snapshot(&paid).unwrap();
            let mut draft = paid.clone();
            apply(&mut draft, linked.car(guid).unwrap(), edit)
                .unwrap_or_else(|e| panic!("{title} {e}"));
            let reopened = Save::load(&draft.bytes()).unwrap();
            let current = mixer::snapshot(&reopened).unwrap();
            assert_eq!(current.car(guid).unwrap().words, want.words);
            assert!(reopened.section_bytes(INV) == paid.section_bytes(INV));
            counts[usize::from(single)] += 1;
        }
    }
    eprintln!("Compact trial purchase repairs {counts:?}");
    assert_eq!(counts, [860, 280]);
}

fn exact_original_compact_inputs() -> Vec<(String, Save, u64)> {
    use sha2::{Digest, Sha256};

    let root = std::path::PathBuf::from(std::env::var_os("COMPACT_TEST_ORACLE")
        .expect("COMPACT_TEST_ORACLE must point to the private compact247/oracle directory"));
    let index = std::fs::read(root.join("index.json")).unwrap();
    let records: Vec<Value> = serde_json::from_slice(&index).unwrap();
    assert_eq!(records.len(), 14);
    records.into_iter().map(|record| {
        let file = record["input"].as_str().unwrap();
        assert!(file.is_ascii() && !file.contains(['/', '\\', ':']));
        let bytes = std::fs::read(root.join(file)).unwrap();
        assert_eq!(format!("{:x}", Sha256::digest(&bytes)), record["input_sha256"].as_str().unwrap());
        let save = Save::load(&bytes).unwrap();
        let guid = record["guid"].as_u64().unwrap();
        let garage = mixer::snapshot(&save).unwrap();
        let car = garage.car(guid).unwrap();
        assert_eq!(u64::from(car.model.unwrap()), record["model"].as_u64().unwrap());
        assert_eq!(u64::from(car.key), record["record_key"].as_u64().unwrap());
        assert_eq!(u64::from(car.serial), record["serial"].as_u64().unwrap());
        let raw = car.raw.as_ref().unwrap();
        assert_eq!(format!("{:x}", Sha256::digest(raw)), record["record_sha256"].as_str().unwrap());
        (record["name"].as_str().unwrap().to_owned(), save, guid)
    }).collect()
}

#[test]
fn factory_film_guard_refuses_coquette_removal_and_hides_the_trial_action() {
    const MODEL: u32 = 0x98F65A5E;
    const ITEM: u32 = 0xE056C07B;
    let (_, _, _, words) = stock::native_trial_layouts()
        .find(|&(model, spec, config, _)| (model, spec, config) == (MODEL, 0xC5D61E8B, 0x2ADF61F5)).unwrap();
    let (mut save, guid) = stock::native_appearance_sample(MODEL, stock::standard_parts(MODEL).unwrap()).unwrap();
    let parked = mixer::snapshot(&save).unwrap();
    let (_, cars) = crate::garage::garage(&save).unwrap();
    let mut record = parked.car(guid).unwrap().appearance_record(&cars).unwrap().clone();
    record.set_words(words).unwrap();
    record.write(&mut save).unwrap();
    let save = Save::load(&save.bytes()).unwrap();
    assert_eq!(mixer::snapshot(&save).unwrap().car(guid).unwrap().words, words);
    let state = mixer::snapshot(&save).unwrap();
    let factory = state.car(guid).unwrap();
    let (film, prefix) = factory.words.split_last().unwrap();
    assert_eq!(*film, product(ITEM).unwrap().model);
    assert!(trial::reviewed_basis(MODEL, prefix).is_some());
    assert!(plan(prefix, MODEL, &[], Choice::Trial(ITEM)).is_err());
    assert!(plan(prefix, MODEL, &[], Choice::Trial(DARK[0])).is_ok());
    let labels = |car: &Vehicle| {
        let context = egui::Context::default();
        crate::studio_ui::configure(&context);
        let mut panel = Panel::default();
        let output = context.run(egui::RawInput::default(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                assert_eq!(panel.show(ui, car, true, false), None);
            });
        });
        output.shapes.into_iter().filter_map(|shape| match shape.shape {
            egui::Shape::Text(text) => Some(text.galley.text().to_owned()),
            _ => None,
        }).collect::<Vec<_>>()
    };
    assert!(!labels(factory).iter().any(|label| label == "Remove test film"));
    assert!(!can_remove_trial(MODEL, &factory.words, &[]));
    assert!(!can_remove_trial(MODEL, &factory.words, &[ITEM]));
    let original = save.bytes();
    let mut trial_save = save.clone();
    assert!(apply(&mut trial_save, factory, Choice::RemoveTrial).is_err());
    assert_eq!(trial_save.bytes(), original);

    // Create the test-only precursor directly, then use the real trial writer.
    appearance_capture::write_tint(&mut trial_save, factory, prefix.to_vec(), None).unwrap();
    let blank = mixer::snapshot(&trial_save).unwrap();
    apply(&mut trial_save, blank.car(guid).unwrap(), Choice::Trial(DARK[0])).unwrap();
    let fitted = mixer::snapshot(&trial_save).unwrap();
    let trial = fitted.car(guid).unwrap();
    assert!(can_remove_trial(MODEL, &trial.words, &trial.appearance[shop::TINT]));
    assert!(labels(trial).iter().any(|label| label == "Remove test film"));
    let foreign_model = game_hash("italirsx");
    let (mut foreign, _) = stock::native_appearance_sample(foreign_model, stock::standard_parts(foreign_model).unwrap()).unwrap();
    let foreign_before = foreign.bytes();
    assert!(apply(&mut foreign, trial, Choice::RemoveTrial).is_err());
    assert_eq!(foreign.bytes(), foreign_before);
    apply(&mut trial_save, trial, Choice::RemoveTrial).unwrap();
    let removed = trial_save.bytes();
    assert!(apply(&mut trial_save, trial, Choice::RemoveTrial).is_err());
    assert_eq!(trial_save.bytes(), removed);
    let after = mixer::snapshot(&trial_save).unwrap();
    assert_eq!(after.car(guid).unwrap().words, prefix);
}

#[cfg_attr(not(feature = "private-comparison-tests"), ignore = "requires external comparison data")]
#[test]
fn compact_film_duplicate_tier_guard_rejects_distinct_ids_in_one_slot() {
    let mut checked = [0; UPGRADES.len()];
    for (_, save, guid) in exact_original_compact_inputs() {
        let state = mixer::snapshot(&save).unwrap();
        let car = state.car(guid).unwrap();
        let model = car.model.unwrap();
        let Ok(fitted) = plan(&car.words, model, &[], Choice::Trial(DARK[0])) else { continue };
        for (slot, upgrade) in UPGRADES.iter().enumerate() {
            let Some(def) = body::definitions(model).iter().find(|def| def.suffix() == upgrade.1) else { continue };
            let installed: Vec<_> = car.words.iter().filter(|word| def.options.contains(word)).collect();
            if installed.len() != 1 { continue; }
            let Some(&next) = def.options.iter().find(|&&word| !car.words.contains(&word) && stock::native_trial_word(word)) else { continue };
            let mut duplicate = car.words.clone();
            duplicate.push(next);
            assert_ne!(next, *installed[0]);
            assert!(trial::reviewed_basis(model, &duplicate).is_none());
            assert!(plan(&duplicate, model, &[], Choice::Trial(DARK[0])).is_err());
            let mut ambiguous_removal = fitted.words.clone();
            ambiguous_removal.push(next);
            assert!(!can_remove_trial(model, &ambiguous_removal, &[DARK[0]]));
            checked[slot] += 1;
        }
    }
    eprintln!("Compact-film duplicate tier refusals by known upgrade slot: {checked:?}");
    assert!(checked.iter().sum::<usize>() > 0);
}

#[test]
fn factory_film_guard_censuses_prior_false_removal_choices() {
    let mut changed = BTreeSet::new();
    for (model, title, raw) in stock::glass_sources() {
        let words: Vec<_> = raw.iter().copied().filter(|word| !is_fixed_plate_id(*word)).collect();
        let Some(film) = direct(&words) else { continue };
        let site = words.iter().position(|&word| word == film.model).unwrap();
        let mut remaining = words.clone();
        remaining.remove(site);
        let would_have_allowed = trial::verified_trial_tail(model, &remaining, site)
            && trial::reviewed_basis(model, &remaining).is_some()
            && paint_context(&words).as_deref() == Some(remaining.as_slice());
        if would_have_allowed {
            changed.insert((model, title, film.id));
        }
        assert!(!can_remove_trial(model, &words, &[]), "{title}");
        assert!(!can_remove_trial(model, &words, &[film.id]), "{title}");
    }
    eprintln!("Formerly removable exact factory films: {changed:?}");
    assert!(changed.iter().any(|&(model, _, id)| (model, id) == (0x98F65A5E, 0xE056C07B)));
}
