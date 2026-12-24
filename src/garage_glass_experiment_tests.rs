use super::*;

#[cfg(feature = "private-comparison-tests")]
#[test]
fn glass_trial_evidence() {
    let mut counts = [0; 2];
    let mut donors = vec![];
    for (_, title, w) in stock::legacy_appearance_sources() {
        if let Some(at) = trio(w) {
            counts[usize::from(WORDS[&w[at]].ch == 1)] += 1;
        }
        if title == "'80 Yankee" {
            let (edit, expanded) = yankee(w).unwrap();
            assert_eq!(edit, Edit::Rear);
            assert_eq!(yankee(&expanded), Some((Edit::RemoveRear, w.to_vec())));
            for (_, other, parts) in stock::legacy_appearance_sources() {
                if parts.windows(9).any(|run| {
                    run[..3] == PREFIX
                        && run[3..6]
                            == [
                                pane_id(1, "black_05"),
                                pane_id(0, "black_05"),
                                pane_id(2, "black_05"),
                            ]
                        && run[6..] == SUFFIX
                }) {
                    donors.push(other);
                }
            }
            let mut bad = expanded.clone();
            bad[indices(&expanded).unwrap()[1].unwrap() - 1] ^= 1;
            assert!(yankee(&bad).is_none());
        }
    }
    donors.sort_unstable();
    assert_eq!(
        donors,
        [
            "'70 Reclaimer Tow (config 0)",
            "'70 Reclaimer Tow (config 2)"
        ]
    );
    assert_eq!(counts, [28, 3]);
    for i in 0..2 {
        assert_eq!(trio(&template(i).unwrap()), Some(0));
    }
}
#[cfg(feature = "private-comparison-tests")]
#[test]
fn glass_trial_factory() {
    let mut tests = 0;
    for (name, save, guid) in
        stock::glass_examples(|m, w| legacy_trial(m, w) || m == game_hash("towtruck"))
    {
        let base = mixer::snapshot(&save).unwrap();
        let v = base.car(guid).unwrap();
        let rear = name == "'80 Yankee";
        for which in 0..if rear { 1 } else { 2 } {
            let mut draft = save.clone();
            let plan = Plan::new(v, which).unwrap_or_else(|| panic!("{name}"));
            let mut invalid = plan.clone();
            invalid.after.push(0xbad);
            assert!(invalid.apply(&mut draft, v).is_err());
            assert!(draft.bytes() == save.bytes());
            plan.apply(&mut draft, v).unwrap();
            let mut reopened = Save::load(&draft.bytes()).unwrap();
            let current = mixer::snapshot(&reopened).unwrap();
            let car = current.car(guid).unwrap();
            assert!(plan.apply(&mut reopened, car).is_err());
            let mut expected = pane_words(&car.words).unwrap();
            for ch in if rear { vec![1] } else { vec![0, 1, 2] } {
                let view = mixer::snapshot(&reopened).unwrap();
                let mut choices = [None; 3];
                choices[ch] = Some(pane_id(ch, "black_50"));
                expected[ch] = choices[ch];
                apply_mix(&mut reopened, view.car(guid).unwrap(), choices).unwrap();
                let mixed = mixer::snapshot(&reopened).unwrap();
                assert_eq!(
                    pane_words(&mixed.car(guid).unwrap().words).unwrap(),
                    expected
                );
            }
            let view = mixer::snapshot(&reopened).unwrap();
            let car = view.car(guid).unwrap();
            Plan::new(car, 0)
                .unwrap()
                .apply(&mut reopened, car)
                .unwrap();
            let restored = mixer::snapshot(&reopened).unwrap();
            assert!(restored.car(guid).unwrap().raw == v.raw);
            assert!(reopened.section_bytes(INV) == save.section_bytes(INV));
            if !rear {
                let mut paid = save.clone();
                film::apply(&mut paid, v, film::Choice::Trial(0x57fdbaee)).unwrap();
                let view = mixer::snapshot(&paid).unwrap();
                let car = view.car(guid).unwrap();
                let convert = Plan::new(car, which).unwrap();
                assert_eq!(convert.links, [0x57fdbaee]);
                assert_eq!(convert.after, plan.after);
                convert.apply(&mut paid, car).unwrap();
                let loaded = mixer::snapshot(&paid).unwrap();
                assert!(loaded.car(guid).unwrap().appearance[shop::TINT].is_empty());
            }
            tests += 1;
        }
    }
    assert_eq!(tests, 29);
    eprintln!("Pane experiment {tests} round trips");
}

fn legacy_trial(model: u32, words: &[u32]) -> bool {
    let blank = |parts: &[u32]| !parts.is_empty() && parts.len() < 65535 && film::direct(parts).is_none()
        && indices(parts) == Ok([None; 5]) && !parts.iter().any(|word| RELATED.contains(word) || *word == 0x59ac1fd7);
    matches!(crate::vehicle_compendium::vehicle_class(model), Some("Coupes" | "Sports" | "Supercars"
        | "Muscle Cars" | "Sedans" | "SUVs" | "Vans" | "Trucks" | "Pickups" | "Emergency"))
        && blank(words) && stock::legacy_appearance_sources().filter(|(owner, _, _)| *owner == model).all(|(_, _, parts)| blank(parts))
}

#[cfg(feature = "private-comparison-tests")]
#[test]
fn coupled_native_trial_paths_restore_the_six_missing_presets() {
    let targets = ["Dominator", "Firebug Dominator", "Coquette", "Granger 3600LX", "'20 Impaler", "Greta"];
    let mut tested = std::collections::BTreeSet::new();
    for (name, save, guid) in stock::glass_examples(legacy_trial) {
        if !targets.contains(&name) { continue; }
        let before = mixer::snapshot(&save).unwrap();
        let car = before.car(guid).unwrap();
        let model = car.model.unwrap();
        assert!(matches!(film::trial::reviewed_basis(model, &car.words), Some(film::trial::Reviewed::Native { .. })), "{name}");
        let mut wrong = car.words.clone();
        wrong.push(pane_id(0, "black_05"));
        assert!(film::trial::reviewed_basis(model, &wrong).is_none());
        let mut compact = save.clone();
        film::apply(&mut compact, car, film::Choice::Trial(0x57fdbaee)).unwrap();
        let viewed = mixer::snapshot(&compact).unwrap();
        let coated = viewed.car(guid).unwrap();
        assert!(coated.words.starts_with(&car.words));
        assert_eq!(coated.words.len(), car.words.len() + 1);
        for which in 0..2 {
            let bare = Plan::new(car, which).unwrap();
            let convert = Plan::new(coated, which).unwrap();
            assert_eq!(bare.after, convert.after);
            assert_eq!(bare.after[..car.words.len()], car.words);
            assert_eq!(bare.after[car.words.len()..], template(which).unwrap());
            let mut applied = compact.clone();
            convert.apply(&mut applied, coated).unwrap();
            let reopened = Save::load(&applied.bytes()).unwrap();
            let readback = mixer::snapshot(&reopened).unwrap();
            assert_eq!(readback.car(guid).unwrap().words, bare.after);
            assert!(readback.car(guid).unwrap().appearance[shop::TINT].is_empty());
            tested.insert((name, which));
        }
    }
    assert_eq!(tested.len(), 12);
    eprintln!("Twelve same-model native trial routes preserve the prior ordered effect");
}
