use super::*;

#[path="garage_film_trial_tests.rs"]
mod trial_checks;

#[test]
fn setup_films_factory() {
    let mut automatic = 0;
    let mut explicit = 0;
    let mut alternatives = 0;
    for (model, title, words) in stock::glass_sources() {
        let base = manufacturer::film_base(words, model);
        if let Some((base, _)) = &base {
            assert!(direct(words).is_none(), "{title}");
            assert!(base.starts_with(words), "{title}");
            automatic += 1;
            assert!(plan(words, model, &[DARK[0]], Choice::StartFilm(DARK[1])).is_err());
        }
        let options = starter::ordered_choices(words, model, &[]);
        for id in (0..3).flat_map(films) {
            let selected = Choice::StartFilm(id);
            if let Some((base, _)) = &base {
                let fitted = plan(words, model, &[], selected).unwrap();
                assert_eq!(fitted.item, Some(id));
                assert_eq!(outside(base), outside(&fitted.words));
                if fitted.compact {
                    assert_eq!(direct(&fitted.words).unwrap().model, product(id).unwrap().model);
                } else {
                    assert_eq!(linked_source(&fitted.words, &[id]), Some(id));
                }
                assert!(plan(&fitted.words, model, &[id], selected).is_err());
            } else {
                assert!(plan(words, model, &[], selected).is_err());
            }
            if direct(words).is_some() {
                continue;
            }
            for &row in options {
                let staged = row.assemble(words, model, &[]).unwrap();
                let from_source = plan(words, model, &[], Choice::StartFilmFrom(id, row));
                let after_staging = plan(&staged, model, &[], Choice::Film(id));
                match (from_source, after_staging) {
                    (Ok(fitted), Ok(expected)) => {
                        assert_eq!(fitted.item, Some(id));
                        assert_eq!(fitted.words, expected.words, "{title} · {}", row.name);
                        assert_eq!(outside(&fitted.words), outside(&staged));
                        explicit += 1;
                    }
                    (Err(first), Err(second)) => assert_eq!(first, second),
                    _ => panic!("Explicit setup diverged from the selected pane source on {title}"),
                }
                alternatives += 1;
            }
        }
    }
    eprintln!("Film setup: {automatic} automatic layouts, {explicit} explicit writes, {alternatives} explicit cases");
    assert!(automatic >= 253);
    assert!(explicit >= automatic * 20);
    assert!(alternatives >= explicit);
}

#[cfg(feature = "private-comparison-tests")]
#[test]
fn setup_films_writes() {
    let mut n=0;
    for (title,save,guid) in stock::glass_examples(|model,words|manufacturer::film_base(words,model).is_some()) {
        let before=mixer::snapshot(&save).unwrap();
        let car=before.car(guid).unwrap();
        for id in (0..3).flat_map(films) {
            let mut tmp=save.clone();
            let choice=Choice::StartFilm(id);
            let expected=plan(&car.words,car.model.unwrap(),&[],choice).unwrap();
            apply(&mut tmp,car,choice).unwrap_or_else(|e|panic!("{title} {id:08x} {e}"));
            let bytes=tmp.bytes();
            let rebuilt=Save::load(&bytes).unwrap();
            let checked=mixer::snapshot(&rebuilt).unwrap();
            let got=checked.car(guid).unwrap();
            assert_eq!(got.words,expected.words);
            assert_eq!(got.appearance[shop::TINT],[id]);
            if id==DARK[0] {
                assert!(apply(&mut tmp,car,choice).is_err());
                assert!(tmp.bytes()==bytes);
            }
            n+=1;
        }
    }
    println!("Film setup factory writes {n}");
    assert_eq!(n, 860);
}

fn outside(words: &[u32]) -> Vec<u32> {
    let sites = group_sites(words).unwrap();
    words
        .iter()
        .enumerate()
        .filter_map(|(at, &w)| (!sites.contains(&at) && direct(&[w]).is_none()).then_some(w))
        .collect()
}
#[test]
fn film_gallery_factory_sweep() {
    let ids = (0..3).flat_map(films).collect::<BTreeSet<_>>();
    assert_eq!(ids.len(), 20);
    let mut ready = 0;
    let mut expanded = 0;
    for (model, title, words) in stock::glass_sources() {
        let eligible = group_sites(words).is_ok_and(|s| !s.is_empty() || direct(words).is_some());
        if !eligible {
            continue;
        }
        ready += 1;
        let orig = outside(words);
        for &id in &ids {
            let p = plan(words, model, &[], Choice::Film(id))
                .unwrap_or_else(|e| panic!("{title} {id:08x} {e}"));
            assert_eq!(p.item, Some(id));
            assert_eq!(outside(&p.words), orig);
            if p.compact {
                assert!(p.words.contains(&product(id).unwrap().model));
                if let Ok(reset) = plan(&p.words, model, &[id], Choice::Factory) {
                    assert_eq!(orig, outside(&reset.words));
                    assert_eq!(reset.item, None);
                    expanded += 1;
                }
            } else {
                assert_eq!(linked_source(&p.words, &[id]), Some(id));
            }
            assert!(plan(&p.words, model, &[id], Choice::Film(id)).is_err());
        }
    }
    println!(
        "Film gallery {ready} layouts, {} choices, {expanded} resets",
        20 * ready
    );
    assert_eq!(ready, 2867);
    let car = game_hash("italirsx");
    let words = stock::standard_parts(car).unwrap();
    let choice = Choice::Film(DARK[1]);
    for links in [&[0][..], &[DARK[0], DARK[1]][..]] {
        assert!(plan(words, car, links, choice).is_err());
    }
    for malformed in [
        &[][..],
        &[Shade::Black(10).word(0)][..],
        &[
            product(DARK[0]).unwrap().model,
            product(DARK[1]).unwrap().model,
        ][..],
    ] {
        assert!(plan(malformed, car, &[], choice).is_err());
    }
    assert!(plan(words, car, &[], Choice::Film(0)).is_err());
}

#[cfg(feature = "private-comparison-tests")]
#[test]
fn legacy_comet_and_jubilee_effects_use_explicit_native_pane_sources() {
    let comet = game_hash("cometretro");
    let base = stock::standard_parts(comet).unwrap();
    let (mut source, guid) = stock::native_appearance_sample(comet, base).unwrap();
    let view = mixer::snapshot(&source).unwrap();
    let car = view.car(guid).unwrap();
    let wanted = [50, 50, 5].into_iter().enumerate().map(|(ch, pct)| pane_id(ch, &format!("black_{pct:02}")))
        .collect::<Vec<_>>();
    let options = pane_options(&car.words, comet, &[]);
    assert!(options.len() >= 2);
    let start = options.iter().copied().find(|source| source.assemble(&car.words, comet, &[]).ok().is_some_and(|words|
        pane_words(&words).ok().is_some_and(|values| values.into_iter().flatten().eq(wanted.iter().copied())))).unwrap();
    let expected = plan(&car.words, comet, &[], Choice::Panes(start)).unwrap();
    apply(&mut source, car, Choice::Panes(start)).unwrap();
    let reopened = Save::load(&source.bytes()).unwrap();
    assert_eq!(mixer::snapshot(&reopened).unwrap().car(guid).unwrap().words, expected.words);

    let jubilee = game_hash("jubilee");
    let (_, _, original) = stock::legacy_appearance_sources().find(|&(model, title, _)| model == jubilee && title == "Diamond Jubilee").unwrap();
    let mut save = stock::bridge_donor_fixture();
    let guid = stock::park_bridge_donor(&mut save, jubilee, "Diamond Jubilee").unwrap();
    let view = mixer::snapshot(&save).unwrap();
    let car = view.car(guid).unwrap();
    let wanted = [pane_id(1, "black_40"), pane_id(0, "black_10"), pane_id(2, "black_05")];
    let alternatives = starter::ordered_choices(&car.words, jubilee, &[]);
    let mut expected = original.to_vec();
    expected.retain(|word| !is_fixed_plate_id(*word));
    assert_eq!(expected.as_slice(), car.words);
    let reverse = [wanted[2], wanted[1], wanted[0]];
    let automatic = plan(&car.words, jubilee, &[], Choice::StartFilm(0x012d648b)).unwrap();
    assert!(automatic.words.ends_with(&wanted) || automatic.words.ends_with(&reverse));
    let original_bytes = save.bytes();
    for ordered in [wanted, reverse] {
        let exact = [expected.as_slice(), ordered.as_slice()].concat();
        let source = alternatives.iter().copied().find(|&source| {
            plan(&car.words, jubilee, &[], Choice::StartFilmFrom(0x012d648b, source))
                .is_ok_and(|trial| trial.words == exact)
        }).unwrap();
        assert!(source.assemble(&car.words, comet, &[]).is_err());
        let choice = Choice::StartFilmFrom(0x012d648b, source);
        let mut edited = save.clone();
        apply(&mut edited, car, choice).unwrap();
        let bytes = edited.bytes();
        let reopened = Save::load(&bytes).unwrap();
        let view = mixer::snapshot(&reopened).unwrap();
        let styled = view.car(guid).unwrap();
        assert_eq!(styled.words, exact);
        assert_eq!(styled.appearance[shop::TINT], [0x012d648b]);
        assert!(apply(&mut edited, car, choice).is_err());
        assert_eq!(edited.bytes(), bytes);
    }
    assert_eq!(save.bytes(), original_bytes);
}


#[cfg_attr(not(feature = "private-comparison-tests"), ignore = "requires external comparison data")]
#[test]
fn oracle_compare_imported_starts_for_proven_residuals() {
    use crate::garage::equipment::tint::tint_oracle as oracle;
    let inputs = oracle::read("setup");
    let mut remaining = Vec::new();
    let mut counts = [0; 2];
    for row in oracle::read("setup-results") {
        let name = row["name"].as_str().unwrap();
        let unresolved: Vec<_> = row["cases"].as_array().unwrap().iter().filter(|case| case["explicit"].is_null()).collect();
        if unresolved.is_empty() { continue; }
        let source = inputs.iter().find(|case| case["name"] == name).unwrap();
        let (save,guid) = oracle::load(source);
        let view = mixer::snapshot(&save).unwrap();
        let car = view.car(guid).unwrap();
        let model = car.model.unwrap();
        let source_words = source["cases"].as_array().unwrap().iter().find_map(|effect| {
            let words: Vec<u32> = serde_json::from_value(effect["expected"]["words"].clone()).unwrap();
            let ordered: Vec<_> = words.into_iter().filter(|word| WORDS.contains_key(word)
                || PAIRS.iter().flatten().any(|part| part == word)).collect();
            (ordered.len() == 5).then_some(ordered)
        }).expect("a previous linked film gives a complete typed source");
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("ordered-native-panes.json");
        stock::write_oracle_pane_config(model,&source_words,&path).unwrap();
        assert!(starter::Starter::configured(model ^ 1,&path).is_err());
        let imported = starter::Starter::configured(model,&path).unwrap();
        for failed in unresolved {
            let id = failed["item"].as_u64().unwrap() as u32;
            let effect = source["cases"].as_array().unwrap().iter().find(|effect| effect["item"] == id).unwrap();
            let mut result = save.clone();
            let choice = choice_for_start(id,true,true,Some(imported));
            assert_eq!(choice,Choice::StartFilmFrom(id,imported));
            let attempt = apply(&mut result,car,choice);
            let exact = attempt.as_ref().is_ok_and(|_| oracle::record(&result,guid)["slot"] == effect["expected"]["slot"]);
            counts[0] += 1;
            counts[1] += usize::from(exact);
            if !exact { remaining.push(json!({"name":name,"item":id,"error":attempt.err()})); }
        }
    }
    oracle::write("imported-setup-results",&remaining);
    println!("Imported starter [residual setup cases, exact effects] {counts:?}");
    assert_eq!(counts[0],34);
}

