use super::*;

#[test]
fn glass_trial_evidence() {
    let mut counts = [0; 2];
    let mut donors = vec![];
    for (_, title, w) in stock::glass_sources() {
        if let Some(at) = trio(w) {
            counts[usize::from(WORDS[&w[at]].ch == 1)] += 1;
        }
        if title == "'80 Yankee" {
            let (edit, expanded) = yankee(w).unwrap();
            assert_eq!(edit, Edit::Rear);
            assert_eq!(yankee(&expanded), Some((Edit::RemoveRear, w.to_vec())));
            for (_, other, parts) in stock::glass_sources() {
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
#[test]
fn glass_trial_factory() {
    let mut tests = 0;
    for (name, save, guid) in
        stock::glass_examples(|m, w| film::trial_available(m, w) || m == game_hash("towtruck"))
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
