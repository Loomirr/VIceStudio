use super::*;

#[path="garage_film_trial_tests.rs"]
mod trial_checks;

#[test]
fn setup_films_factory() {
    let mut counts=[0;4];
    for (model,title,words) in stock::glass_sources() {
        let options=pane_options(words,model,&[]);
        let available=!options.is_empty() && direct(words).is_none();
        let Some((base,_))=manufacturer::film_base(words,model) else {
            assert!(!available,"{title}");
            assert!(plan(words,model,&[],Choice::StartFilm(DARK[0])).is_err());
            continue;
        };
        assert!(available,"{title}");
        assert!(base.starts_with(words));
        counts[0]+=1;
        assert!(plan(words,model,&[DARK[0]],Choice::StartFilm(DARK[1])).is_err());
        for id in (0..3).flat_map(films) {
            let p=plan(words,model,&[],Choice::StartFilm(id)).unwrap();
            assert_eq!(p.item,Some(id));
            assert_eq!(outside(&base),outside(&p.words));
            assert!(plan(&p.words,model,&[id],Choice::StartFilm(id)).is_err());
            if p.compact {
                counts[1]+=1;
                assert_eq!(direct(&p.words).unwrap().model,product(id).unwrap().model);
            } else {
                counts[2]+=1;
                assert_eq!(linked_source(&p.words,&[id]),Some(id));
            }
            // An alternate starter must never decide the result of a shop purchase.
            if manufacturer::film_base(words,model).unwrap().0.len()==words.len()+3 {
                for &row in options {
                    let staged=row.assemble(words,model,&[]).unwrap();
                    assert_eq!(plan(&staged,model,&[],Choice::Film(id)).unwrap().words,p.words,"{title}");
                    counts[3]+=1;
                }
            }
        }
    }
    println!("Film setup layouts/compact/expanded/alternate checks {counts:?}");
    assert_eq!(counts[0],30);
    assert_eq!(counts[1]+counts[2],600);
}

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
    assert_eq!(n,600);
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
    assert_eq!(ready, 425);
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
