use super::*;

fn trials() -> impl Iterator<Item = (&'static str, Save, u64)> {
    stock::glass_examples(|m, w| group(w, 0).is_err() && film_base(w, m).is_none()).filter(
        |(_, save, guid)| {
            let ov = snapshot(save).unwrap();
            matches!(
                tint::Setup::for_car(ov.car(*guid).unwrap(), PRESETS[0].1.0[2]),
                Some(tint::Setup::Compact(_))
            )
        },
    )
}

#[test]
fn painted_film_catalogue() {
    let mut counts = [0; 3];
    for (title, save, guid) in trials() {
        let data = snapshot(&save).unwrap();
        let car = data.car(guid).unwrap();
        let model = car.model.unwrap();
        let original = &car.words;
        let partial = title == "'67 Transgressor";
        let body = |look: Look| {
            if partial {
                Choice::ExistingLayers(look.0[0], look.0[1])
            } else {
                look.body().unwrap()
            }
        };
        for item in shop::products().iter().filter(|p| SLOTS.contains(&p.slot)) {
            let mut look = PRESETS[0].1;
            let index = SLOTS.iter().position(|&key| key == item.slot).unwrap();
            let choice = if index < 2 {
                look.0[index] = item.id;
                body(look)
            } else if partial {
                assert!(plan(original, model, [None; 3], Choice::Basic(item.id)).is_err());
                continue;
            } else {
                Choice::Basic(item.id)
            };
            let painted = plan(original, model, [None; 3], choice)
                .unwrap_or_else(|e| panic!("{title} {} {e}", item.name));
            assert!(
                same_except_respray(original, &painted.words),
                "{title} {}",
                item.name
            );
            let setup = tint::Setup::for_car(car, look.0[2]).unwrap();
            let after = setup.preview(&painted.words, model, &[]).unwrap();
            assert_eq!(
                after.split_last(),
                Some((&look.product(2).unwrap().model, painted.words.as_slice()))
            );
            let initial = setup.preview(original, model, &[]).unwrap();
            assert_eq!(
                plan(&initial, model, [None; 3], choice).unwrap().words,
                after
            );
            if index < 2 {
                assert_eq!(
                    Reconstruction::propose(car, look).unwrap().change.words,
                    after
                );
            }
            counts[index] += 1;
        }
        // A round trip through compact paint can bring formerly interleaved
        // roles together. Reject unrelated words, moving roles and duplicates.
        // A compact color can still be read even when every catalog
        // color now resolves to an expanded recipe.
        let direct = |slot, id| Pick::Paint(Sample::Direct(shop::find(slot, id).unwrap().model));
        let small = replace(
            original,
            model,
            [
                None,
                (!partial).then(|| direct(shop::BODY, PRESETS[0].1.0[0])),
                Some(direct(shop::FINISH, 0x66376b0e)),
            ],
            true,
        )
        .unwrap();
        let expanded = plan(&small, model, [None; 3], body(PRESETS[1].1)).unwrap();
        assert!(same_except_respray(original, &expanded.words));
        let mut bad = expanded.words.clone();
        let free = bad
            .iter()
            .position(|w| {
                paint::body_site(*w, false).is_none() && paint::body_site(*w, true).is_none()
            })
            .unwrap();
        let at = bad
            .iter()
            .position(|&w| paint::body_site(w, false) == Some(0))
            .unwrap();
        bad[free] = 0xdee1abba;
        assert!(!same_except_respray(original, &bad));
        bad.clone_from(&expanded.words);
        bad.push(bad[at]);
        assert!(!same_except_respray(original, &bad));
        bad.clone_from(&expanded.words);
        bad.remove(at);
        assert!(!same_except_respray(original, &bad));
        bad.clone_from(&expanded.words);
        bad.swap(free, at);
        assert!(!same_except_respray(original, &bad));
    }
    eprintln!("Painted film catalog {counts:?}");
    assert_eq!(counts, [14 * 314, 14 * 40, 13 * 5]);
}

#[test]
fn painted_film_single_channel() {
    let (_, save, guid) = stock::glass_examples(|m, _| m == game_hash("apc"))
        .next()
        .unwrap();
    let initial = snapshot(&save).unwrap();
    let car = initial.car(guid).unwrap();
    let mut counts = [0, 0];
    for (i, p) in shop::products()
        .iter()
        .filter(|p| p.slot == shop::FINISH)
        .enumerate()
    {
        let look = Look([PRESETS[i % PRESETS.len()].1.0[0], p.id, 0]);
        if shop_sample(p.id, 2).unwrap().0.is_direct() {
            assert!(Reconstruction::propose(car, look).is_err());
            counts[1] += 1;
            continue;
        }
        counts[0] += 1;
        let review =
            Reconstruction::propose(car, look).unwrap_or_else(|e| panic!("{} {e}", p.name));
        assert!(review.partial());
        let mut copy = save.clone();
        review.apply(&mut copy, car, look).unwrap();
        let reopened = Save::load(&copy.bytes()).unwrap();
        assert!(reopened.section_bytes(INV) == save.section_bytes(INV));
        let data = snapshot(&reopened).unwrap();
        let after = data.car(guid).unwrap();
        assert_eq!(after.words.len(), car.words.len());
        let Sample::Body(c) = shop_sample(look.0[0], 1).unwrap().0 else {
            panic!()
        };
        let Sample::Finish(f) = shop_sample(look.0[1], 2).unwrap().0 else {
            panic!()
        };
        for (&old, &new) in car.words.iter().zip(&after.words) {
            let id = paint::body_site(old, false)
                .map(|i| c[i])
                .or_else(|| paint::body_site(old, true).map(|i| f[i]))
                .unwrap_or(old);
            assert_eq!(new, id);
        }
        let choice = review.change.body.unwrap();
        let mut bad = car.words.clone();
        bad.push(c[1]);
        assert!(plan(&bad, game_hash("apc"), [None; 3], choice).is_err());
        assert!(
            plan(
                &car.words,
                game_hash("apc"),
                [Some(look.0[0]), None, None],
                choice
            )
            .is_err()
        );
    }
    assert!(Reconstruction::propose(car, Look([0, 0x66376b0e, 0])).is_err());
    assert_eq!(counts, [16, 24]);
    for p in shop::products().iter().filter(|p| p.slot == shop::BODY) {
        let edit = plan(
            &car.words,
            game_hash("apc"),
            [None; 3],
            Choice::ExistingLayers(p.id, 0),
        );
        match edit {
            Ok(r) => {
                let Sample::Body(c) = shop_sample(p.id, 1).unwrap().0 else {
                    panic!()
                };
                let [a, b] = first_channel::<2>(&car.words, false).unwrap();
                let mut expected = car.words.clone();
                expected[a] = c[0];
                expected[b] = c[1];
                assert_eq!(expected, r.words);
                assert_eq!(r.purchases, [None; 3]);
            }
            Err(e) => assert_eq!(e, FITTED),
        }
    }
}

#[test]
fn painted_film_edits() {
    let mut count = 0;
    for (title, save, guid) in trials() {
        let initial = snapshot(&save).unwrap();
        let car = initial.car(guid).unwrap();
        for (_, look) in PRESETS {
            assert!(preview(car, look).is_err());
            let review = Reconstruction::propose(car, Look::decode(&look.encode()).unwrap())
                .unwrap_or_else(|e| panic!("{title} {e}"));
            let mut staged = save.clone();
            review
                .apply(&mut staged, car, look)
                .unwrap_or_else(|e| panic!("{title} {e}"));
            let mut reread = Save::load(&staged.bytes()).unwrap();
            let data = snapshot(&reread).unwrap();
            let edited = data.car(guid).unwrap();
            assert_eq!(edited.words, review.change.words);
            assert!(review.apply(&mut reread, car, look).is_err());
            assert!(reread.bytes() == staged.bytes());
            let mut reverse = save.clone();
            let only = Look([0, 0, look.0[2]]);
            Reconstruction::propose(car, only)
                .unwrap()
                .apply(&mut reverse, car, only)
                .unwrap();
            let mid = snapshot(&reverse).unwrap();
            apply(
                &mut reverse,
                mid.car(guid).unwrap(),
                review.change.body.unwrap(),
            )
            .unwrap();
            let reversed = snapshot(&reverse).unwrap();
            assert_eq!(reversed.car(guid).unwrap().words, edited.words);
            assert_eq!(reversed.car(guid).unwrap().appearance, edited.appearance);
            tint::remove_test_film(&mut reread, edited).unwrap();
            let removed = snapshot(&reread).unwrap();
            let clean = removed.car(guid).unwrap();
            let mut body = save.clone();
            apply(&mut body, car, review.change.body.unwrap()).unwrap();
            let body_data = snapshot(&body).unwrap();
            let paint = body_data.car(guid).unwrap();
            assert_eq!(paint.words, clean.words);
            assert_eq!(paint.appearance, clean.appearance);
            Reconstruction::propose(paint, only)
                .unwrap()
                .apply(&mut body, paint, only)
                .unwrap();
            assert_eq!(
                snapshot(&body).unwrap().car(guid).unwrap().words,
                edited.words
            );
            count += 1;
        }
    }
    eprintln!("Painted film reverse order and removal {count}");
    assert_eq!(count, 56);
}
