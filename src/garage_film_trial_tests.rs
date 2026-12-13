use super::*;

#[path="garage_film_custom_tests.rs"]
mod custom;

#[test]
fn compact_trial_factory() {
    let mut tested = 0;
    let mut classes = BTreeSet::new();
    for (title, original, guid) in stock::glass_examples(|m, w| trial::basis(m, w).is_some()) {
        let garage = mixer::snapshot(&original).unwrap();
        let car = garage.car(guid).unwrap();
        let m = car.model.unwrap();
        classes.insert(m);
        assert!(trial::basis(m, &car.words).is_some());
        assert!(manufacturer::film_base(&car.words, m).is_none());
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
    assert_eq!(classes.len(), 12);
    for (m, _, w) in stock::glass_sources() {
        if direct(w).is_some()
            || pane_words(w).unwrap() != [None; 3]
            || manufacturer::film_base(w, m).is_some()
        {
            assert!(plan(w, m, &[], Choice::Trial(DARK[0])).is_err());
        }
        assert!(plan(w, m, &[], Choice::RemoveTrial).is_err());
    }
}

#[test]
fn compact_trial_purchases() {
    let mut counts = [0; 2];
    for (title, original, guid) in stock::glass_examples(|m, w| {
        trial::basis(m, w).is_some() || manufacturer::film_base(w, m).is_some()
    }) {
        let garage = mixer::snapshot(&original).unwrap();
        let car = garage.car(guid).unwrap();
        let model = car.model.unwrap();
        let single = trial::basis(model, &car.words).is_some();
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
    assert_eq!(counts, [600, 280]);
}
