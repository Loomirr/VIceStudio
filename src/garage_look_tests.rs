use super::*;

fn outside(words: &[u32]) -> Vec<u32> {
    outside_fields(words, 0..3)
}

fn outside_fields(words: &[u32], fields: impl IntoIterator<Item = usize>) -> Vec<u32> {
    let mut mounts = BTreeSet::new();
    for i in fields {
        for at in group(words, i).unwrap().sites {
            assert!(mounts.insert(at));
        }
    }
    words
        .iter()
        .enumerate()
        .filter_map(|(i, &v)| (!mounts.contains(&i)).then_some(v))
        .collect()
}

#[cfg(feature = "private-comparison-tests")]
#[test]
fn layer_look_shop_options() {
    let mut totals = [0; 3];
    for (title, record) in stock::paint_samples() {
        if paint::fill::choices(&record).is_empty() { continue; }
        let model = word(&record.raw, 20).unwrap();
        let original = record.words();
        let bases = paint::fill::look_bases(model, &original, true, true).collect::<Vec<_>>();
        assert!(!bases.is_empty());
        totals[0] += 1;
        for item in shop::products().iter().filter(|p| p.slot == shop::BODY || p.slot == shop::FINISH) {
            let index = usize::from(item.slot == shop::FINISH);
            let mut look = PRESETS[0].1;
            look.0[2] = 0;
            look.0[index] = item.id;
            let mut first = None;
            for base in &bases {
                let result = plan(base, model, [None; 3], look.body().unwrap())
                    .unwrap_or_else(|e| panic!("{title} {} {e}", item.name));
                assert_eq!(result.purchases, [Some(look.0[0]), Some(look.0[1]), None]);
                assert_eq!(outside_fields(base, 1..=2), outside_fields(&result.words, 1..=2));
                if let Some(ref prior) = first {
                    assert_eq!(prior, &result.words, "{title} {}", item.name);
                } else {
                    first = Some(result.words);
                }
            }
            totals[1 + index] += 1;
        }
    }
    println!("Layer looks shop layouts/colors/finishes {totals:?}");
    assert_eq!(totals, [26, 26 * (250 + 64), 26 * 40]);
}

#[cfg(feature = "private-comparison-tests")]
#[test]
fn layer_look_factory() {
    fn by_role(mut sample: Sample) -> Sample {
        match &mut sample {
            Sample::Body(values) => values.sort_by_key(|&id| paint::body_site(id, false)),
            Sample::Finish(values) => values.sort_by_key(|&id| paint::body_site(id, true)),
            _ => {}
        }
        sample
    }
    let mut counts = [0; 6];
    for (title, save, guid) in stock::glass_examples(|m, w| {
        if matches!(m, x if x==game_hash("transgressor") || x==game_hash("apc")) {return false;}
        let live = w.iter().copied().filter(|&id| !is_fixed_plate_id(id)).collect::<Vec<_>>();
        (1..=2).any(|f| group(&live, f).is_err()) && paint::fill::look_bases(m, &live, true, true).next().is_some()
    }) {
        let mut before = snapshot(&save).unwrap();
        let car = before.car(guid).unwrap();
        let panes = group(&car.words, 0).is_ok();
        let missing = [1, 2].map(|f| group(&car.words, f).is_err());
        counts[0] += 1;
        println!("Layer look {title} gaps {missing:?} glass {panes}");
        for (_, Look([c, f, t])) in PRESETS {
            for (n, look) in [Look([c, 0, 0]), Look([0, f, 0]), Look([c, f, 0]), Look([c, f, t])].into_iter().enumerate() {
                if n == 3 && !panes {
                    assert!(Reconstruction::propose(car, look).is_err());
                    continue;
                }
                if n < 2 && !missing[n] {
                    assert!(Reconstruction::propose(car, look).is_err());
                    assert!(preview(car, look).is_ok());
                    continue;
                }
                assert!(preview(car, look).is_err());
                let plan = Reconstruction::propose(car, look).unwrap_or_else(|e|panic!("{title} {look:?} {e}"));
                let mut tmp = save.clone();
                plan.apply(&mut tmp, car, look).unwrap_or_else(|e|panic!("{title} {look:?} {e}"));
                let after = snapshot(&Save::load(&tmp.bytes()).unwrap()).unwrap();
                let got = after.car(guid).unwrap();
                assert_eq!(got.words, plan.change.words);
                assert!(paint::preserves_fields(&car.words, &got.words, look.0[0]!=0, look.0[1]!=0));
                for (i, id) in look.0.into_iter().enumerate() {
                    if id == 0 {
                        assert_eq!(got.appearance[KEYS[i]], car.appearance[KEYS[i]]);
                        continue;
                    }
                    assert_eq!(got.appearance[KEYS[i]], [id]);
                    if i < 2 {
                        let actual = Sample::read(&got.words, i+1).unwrap();
                        let wanted = shop_sample(id, i+1).unwrap().0;
                        assert_eq!(by_role(actual), by_role(wanted));
                    }
                }
                if n != 3 {
                    let unrelated = |w:&[u32]| w.iter().copied().filter(|&id|
                        !(look.0[0]!=0 && paint::body_site(id,false).is_some()
                        ||look.0[1]!=0 && paint::body_site(id,true).is_some()
                        ||shop::mounted_product(id).is_some_and(|p|p.slot==shop::BODY||p.slot==shop::FINISH))
                    ).collect::<Vec<_>>();
                    assert_eq!(unrelated(&car.words),unrelated(&got.words));
                }
                counts[n+1] += 1;
            }
        }
        let car = before.vehicles.iter_mut().find(|v|v.guid == guid).unwrap();
        car.appearance.get_mut(shop::BODY).unwrap().push(PRESETS[0].1.0[0]);
        assert!(Reconstruction::propose(car,Look([PRESETS[0].1.0[0],PRESETS[0].1.0[1],0])).is_err());
        counts[5]+=1;
    }
    println!("Layer looks layouts/color/finish/pair/full/conflicts {counts:?}");
    assert_eq!(counts[0],25);
    assert_eq!(counts[3],100);
}

#[cfg(feature = "private-comparison-tests")]
#[test]
fn setup_films_reviewed_looks() {
    let mut counts=[0;3];
    for (title,save,guid) in stock::glass_examples(|m,w|film_base(w,m).is_some()) {
        let before=snapshot(&save).unwrap();
        let car=before.car(guid).unwrap();
        let complete=(1..=2).all(|field|group(&car.words,field).is_ok());
        for (_,look) in PRESETS {
            let selected=if complete {look} else {Look([0,0,look.0[2]])};
            let plan=Reconstruction::propose(car,selected).unwrap_or_else(|e|panic!("{title}: {e}"));
            assert_eq!(plan.field,0);
            let mut tmp=save.clone();
            plan.apply(&mut tmp,car,selected).unwrap_or_else(|e|panic!("{title}: {e}"));
            let out=Save::load(&tmp.bytes()).unwrap();
            let after=snapshot(&out).unwrap();
            let checked=after.car(guid).unwrap();
            assert_eq!(checked.words,plan.change.words);
            assert_eq!(checked.appearance[shop::TINT],[selected.0[2]]);
            counts[usize::from(complete)]+=1;
            if recovery::layout(&car.words,car.model.unwrap(),0).is_none(){counts[2]+=1;}
        }
    }
    println!("Film setup glass only/full looks/new cases {counts:?}");
    assert_eq!(counts,[4,168,84]);
}

#[test]
fn paints_marked_as_seen_in_game_exist() {
    let (colors, finishes) = crate::seen_in_game::names();
    let has = |i: usize, name| shop::products().iter().any(|p| p.slot == KEYS[i] && p.name == name);
    for name in colors {
        assert!(has(0, name), "{name}");
    }
    for name in finishes {
        assert!(has(1, name), "{name}");
    }
}

#[test]
fn look_codes_only_carry_valid_shop_choices() {
    let mut count = 0;
    for (field, key) in KEYS.into_iter().enumerate() {
        for item in shop::products().iter().filter(|p| p.slot == key) {
            let mut look = Look::default();
            look.0[field] = item.id;
            let direct = fitted::Fitted::from_parts(&[item.model], &BTreeMap::new());
            assert_eq!(direct.selection([true; 3]), look, "{}", item.name);
            let code = look.encode();
            assert_eq!(look, Look::decode(&code.to_lowercase()).unwrap());
            assert!(Look::decode(&code[..38]).is_err());
            let mut swapped = look;
            swapped.0.swap(field, (field + 1) % 3);
            assert!(Look::decode(&swapped.encode()).is_err());
            count += 1;
        }
    }
    assert_eq!(count, 374);
    for (_, look) in PRESETS {
        assert_eq!(Look::decode(&look.encode()).unwrap(), look);
        let mut bad = look.encode();
        bad.replace_range(5..7, "FF");
        assert!(Look::decode(&bad).is_err());
    }
    assert!(Look::decode(&Look::default().encode()).is_err());
    assert!(Look::decode("test").is_err());
}

#[test]
fn look_full_pair_replaces_basic_even_without_a_factory_recipe() {
    let rsx = stock::standard_parts(game_hash("italirsx")).unwrap();
    assert!(factory_available(game_hash("stanier55")));
    let absent = game_hash("fixture_without_factory_recipe");
    assert!(!factory_available(absent));
    let first = plan(rsx, absent, [None; 3], Choice::Basic(GRAY)).unwrap();
    assert!(
        plan(
            &first.words,
            absent,
            first.purchases,
            Choice::Color(PRESETS[0].1.0[0])
        )
        .is_err()
    );
    let changed = plan(
        &first.words,
        absent,
        first.purchases,
        PRESETS[0].1.body().unwrap(),
    )
    .unwrap();
    assert!(changed.purchases[2].is_none());
    assert_eq!(outside(rsx), outside(&changed.words));
}

#[cfg(feature = "private-comparison-tests")]
#[test]
fn fitted_code_round_trip_between_parked_cars() {
    use crate::session::{Draft, Source};
    let mut examples = stock::glass_examples(|_, words| (0..3).all(|i| group(words, i).is_ok()));
    let (_, mut first, donor) = examples.next().unwrap();
    let original = snapshot(&first).unwrap();
    let donor = original.car(donor).unwrap();
    let target = PRESETS[0].1;
    commit(&mut first, donor, target).unwrap();
    let updated = snapshot(&Save::load(&first.bytes()).unwrap()).unwrap();
    let copied = fitted::Fitted::read(updated.car(donor.guid).unwrap()).selection([true; 3]);
    assert_eq!(copied, target);
    let plan = Look::decode(&copied.encode()).unwrap();

    let (_, second, recipient) = examples.find(|(_, s, g)| {
        snapshot(s).unwrap().car(*g).unwrap().model != donor.model
    }).unwrap();
    let source = Source::sample("Garage", &second.bytes()).unwrap();
    let mut draft = Draft::load(&source, 0).unwrap();
    let cars = snapshot(&draft.save).unwrap();
    commit(&mut draft.save, cars.car(recipient).unwrap(), plan).unwrap();
    draft.changed();
    let tmp = tempfile::tempdir().unwrap();
    let out = tmp.path().join("edited.jsav");
    draft.export(&source, out.clone()).unwrap();
    let reopened = Draft::load(&Source::open(&out).unwrap(), 0).unwrap();
    let final_cars = snapshot(&reopened.save).unwrap();
    assert_eq!(fitted::Fitted::read(final_cars.car(recipient).unwrap()).selection([true; 3]), target);
    for other in cars.vehicles.iter().filter(|v| v.guid != recipient) {
        assert!(same_vehicle(final_cars.car(other.guid).unwrap(), other));
    }
    draft.undo().unwrap();
    assert!(draft.save.bytes() == draft.original);
    assert!(source.package.read_slot(0).unwrap() == draft.original);
}

#[test]
fn look_sweep_preserves_unrelated_factory_words() {
    let mut counts = [0; 4];
    for (model, title, words) in stock::glass_sources() {
        if (0..3).any(|i| group(words, i).is_err()) {
            continue;
        }
        for (index, (_, look)) in PRESETS.into_iter().enumerate() {
            let body = plan(words, model, [None; 3], look.body().unwrap())
                .unwrap_or_else(|e| panic!("{title} {e}"));
            let glass = tint::plan_film(&body.words, model, &[], look.0[2])
                .unwrap_or_else(|e| panic!("{title} {e}"));
            let purchases = BTreeMap::from(KEYS.map(|key| {
                let i = KEYS.iter().position(|v| *v == key).unwrap();
                (key, vec![look.0[i]])
            }));
            let mut reversed = glass.clone();
            reversed.reverse();
            let fitted = fitted::Fitted::from_parts(&reversed, &purchases);
            assert_eq!(fitted.selection([true; 3]), look, "{title}");
            assert_eq!(fitted.selection([false, true, false]), Look([0, look.0[1], 0]));
            assert_eq!(outside(words), outside(&glass), "{title}");
            for i in 1..=2 {
                assert_eq!(Sample::read(&glass, i), Sample::read(&body.words, i));
            }
            assert_eq!(body.purchases, [Some(look.0[0]), Some(look.0[1]), None]);
            counts[index] += 1;
        }
    }
    println!("Look recipes {counts:?}");
    assert_eq!(counts, [2772; 4]);
}
