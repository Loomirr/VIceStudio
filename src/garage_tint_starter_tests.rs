use super::*;

fn overview(save: &Save) -> Overview {
    let (inventory, cars) = garage(save).unwrap();
    Overview::read(save, &inventory, &cars).unwrap()
}

#[test]
fn pane_starter_survey() {
    let mut missing = 0;
    let mut compact = 0;
    let mut count = 0;
    let mut films_tested = 0;
    for (model, title, words) in stock::glass_sources() {
        let items = choices(words, model, &[]);
        if items.is_empty() {
            continue;
        }
        if direct(words).is_some() {
            compact += 1;
        } else {
            missing += 1;
        }
        for &entry in items {
            let pick = Choice::Panes(entry);
            let next = plan(words, model, &[], pick).unwrap().words;
            let preserved = words
                .iter()
                .copied()
                .filter(|&w| direct(&[w]).is_none())
                .collect::<Vec<_>>();
            assert_eq!(
                next.iter()
                    .copied()
                    .filter(|w| !WORDS.contains_key(w))
                    .collect::<Vec<_>>(),
                preserved
            );
            if direct(words).is_none() {
                assert!(next.starts_with(words));
            }
            assert!(stock::glass_sources().any(|(m, name, origin)| {
                m == model
                    && name == entry.name
                    && origin
                        .iter()
                        .copied()
                        .filter(|w| WORDS.contains_key(w))
                        .eq(entry.parts)
            }));
            assert!(plan(&next, model, &[], pick).is_err());
            assert!(plan(words, model ^ 1, &[], pick).is_err());
            for id in (0..3).flat_map(films) {
                let film = plan(&next, model, &[], Choice::Film(id))
                    .unwrap_or_else(|e| panic!("{title} {id:08X} {e}"));
                assert_eq!(film.item, Some(id));
                if film.compact {
                    let restored = plan(&film.words, model, &[id], pick).unwrap();
                    assert_eq!(restored.item, None);
                    assert_eq!(pane_words(&restored.words), pane_words(&next));
                    assert!(plan(&film.words, model, &[id, id], pick).is_err());
                }
                films_tested += 1;
            }
            count += 1;
        }
    }
    println!(
        "Pane starters {missing} missing, {compact} compact, {count} options, {films_tested} film combinations"
    );
    assert_eq!((missing, compact, count), (253, 23, 999));
    assert_eq!(films_tested, count * 20);
}

#[test]
fn pane_starter_reject_conflicts() {
    let model = game_hash("italirsx");
    let film = product(DARK[0]).unwrap().model;
    for words in [
        vec![],
        vec![film, film],
        vec![PAIRS[1][0]],
        vec![PAIRS[0][0], PAIRS[1][1]],
        vec![Shade::Black(5).word(1)],
        vec![film, Shade::Black(5).word(2)],
    ] {
        assert!(choices(&words, model, &[]).is_empty());
    }
    let raw = [0xaa124567, 0xbb567890];
    assert!(choices(&raw, model, &[DARK[0]]).is_empty());
    assert!(choices(&[film], model, &[DARK[1]]).is_empty());
    assert!(!choices(&[film], model, &[DARK[0]]).is_empty());
    assert!(choices(&raw, 0, &[]).is_empty());
}

#[cfg(feature = "private-comparison-tests")]
#[test]
fn pane_starter_factory_writes() {
    let mut counts = [0; 3];
    for (name, mut save, guid) in
        stock::glass_examples(|m, words| !choices(words, m, &[]).is_empty())
    {
        let before = overview(&save);
        let car = before.car(guid).unwrap();
        let model = car.model.unwrap();
        let options = choices(&car.words, model, &car.appearance[shop::TINT]);
        assert!(
            !options.is_empty(),
            "{name} links {:?}",
            car.appearance[shop::TINT]
        );
        counts[usize::from(direct(&car.words).is_some())] += 1;
        for &entry in options {
            let mut tmp = save.clone();
            let choice = Choice::Panes(entry);
            apply(&mut tmp, car, choice).unwrap_or_else(|e| panic!("{name}: {e}"));
            let reloaded = Save::load(&tmp.bytes()).unwrap();
            let after = overview(&reloaded);
            let got = after.car(guid).unwrap();
            assert_eq!(pane_words(&got.words), pane_words(&entry.parts));
            assert!(got.appearance[shop::TINT].is_empty());
            if car.appearance[shop::TINT].is_empty() {
                assert!(save.section_bytes(INV) == reloaded.section_bytes(INV));
            }
            assert!(apply(&mut tmp, car, choice).is_err());
            assert!(tmp.bytes() == reloaded.bytes());
            counts[2] += 1;
        }
        let choice = Choice::Panes(options[0]);
        apply(&mut save, car, choice).unwrap();
        let after = overview(&save);
        let view = after.car(guid).unwrap();
        let front = pane_words(&view.words).unwrap()[0];
        let want = Shade::Color("Purple").word(0);
        let shade = if front == Some(want) {
            Shade::Black(30).word(0)
        } else {
            want
        };
        apply_mix(&mut save, view, [Some(shade), None, None]).unwrap();
        assert_eq!(
            pane_words(&overview(&save).car(guid).unwrap().words).unwrap()[0],
            Some(shade)
        );
    }
    println!("Pane starters factory writes {counts:?}");
    assert_eq!(counts, [43, 7, 171]);
}
