use super::*;

fn layers(car: &Vehicle, starter: Option<film::Starter>) -> Option<(Vec<u32>, Profile)> {
    let base = profile::starting_parts(car, starter)
        .ok()?
        .unwrap_or_else(|| car.words.clone());
    let p = Profile::read(&base, car.model?)?;
    Some((base, p))
}

fn film_request(car: &Vehicle, starter: Option<film::Starter>, id: u32) -> Request {
    let (base, profile) = layers(car, starter).unwrap();
    let shades = film_shades(pane_words(&base).unwrap(), id).unwrap();
    let (wanted, _) = linked(id).unwrap();
    let pair = Pair::read(&wanted).unwrap();
    let change_pair = (profile.current() != Some(pair)).then_some(pair);
    let req = Request::plan(car, shades, false, starter, change_pair, Some(id)).unwrap();
    let after = indices(&req.after).unwrap().map(|i| req.after[i.unwrap()]);
    assert_eq!(after, wanted);
    assert!(Request::plan(car, shades, false, starter, change_pair, Some(0x499284a2)).is_err());
    req
}

#[cfg(feature = "private-comparison-tests")]
#[test]
fn glass_completion_additions_and_guards() {
    let mut counts = [0; 5];
    let mut checked = 0;
    for (name, save, guid) in stock::glass_examples(|_, parts| Pair::read(parts).is_none()) {
        let data = snapshot(&save).unwrap();
        let car = data.car(guid).unwrap();
        let model = car.model.unwrap();
        let mut covered = false;
        for starter in std::iter::once(None).chain(
            film::pane_options(&car.words, model, &car.appearance[shop::TINT])
                .iter()
                .copied()
                .map(Some),
        ) {
            let Some((base, profile)) = layers(car, starter) else {
                assert!(
                    Request::plan(car, [None; 3], false, starter, Some(Pair::Color), None).is_err()
                );
                continue;
            };
            let selected = profile.current().map_or(Pair::Standard, opposite);
            let request =
                Request::plan(car, [None; 3], false, starter, Some(selected), None).unwrap();
            assert_eq!(pane_words(&base), pane_words(&request.after));
            assert_eq!(Pair::read(&request.after), Some(selected));
            if let Profile::Add { example, .. } = profile {
                let donor = stock::glass_sources()
                    .find(|&(m, title, _)| m == model && title == example)
                    .unwrap()
                    .2;
                let [_, _, _, Some(a), Some(b)] = indices(donor).unwrap() else {
                    panic!()
                };
                let mut pair = selected.words();
                if a > b {
                    pair.reverse();
                }
                assert_eq!(request.after, [base.as_slice(), &pair].concat());
                assert!(Profile::read(&base, 0).is_none());
                for extra in RELATED
                    .into_iter()
                    .chain(PAIRS.into_iter().flatten())
                    .chain([base[indices(&base).unwrap()[0].unwrap()], 0x59ac1fd7])
                {
                    let mut invalid = base.clone();
                    invalid.push(extra);
                    assert!(Profile::read(&invalid, model).is_none());
                }
            }
            if !covered {
                counts[if film::direct(&car.words).is_some() {
                    0
                } else if pane_words(&car.words).unwrap() == [None; 3] {
                    1
                } else {
                    2
                }] += 1;
                counts[if profile.current().is_some() { 3 } else { 4 }] += 1;
                covered = true;
            }
            let mut edited = save.clone();
            request
                .apply(&mut edited, car)
                .unwrap_or_else(|e| panic!("{name}: {e}"));
            let bytes = edited.bytes();
            assert!(request.apply(&mut edited, car).is_err());
            assert!(bytes == edited.bytes());
            let reloaded = snapshot(&Save::load(&bytes).unwrap()).unwrap();
            assert_eq!(reloaded.car(guid).unwrap().words, request.after);
            let shades = pane_words(&base).unwrap();
            for id in (1..=2).flat_map(film::films) {
                if film_shades(shades, id) == Some([None; 3])
                    && profile.current() == Pair::read(&linked(id).unwrap().0)
                {
                    continue;
                }
                let req = film_request(car, starter, id);
                let mut staged = save.clone();
                req.apply(&mut staged, car)
                    .unwrap_or_else(|e| panic!("{name} {id:08X} {e}"));
                let loaded = snapshot(&Save::load(&staged.bytes()).unwrap()).unwrap();
                let result = loaded.car(guid).unwrap();
                assert_eq!(result.words, req.after);
                assert_eq!(result.appearance[shop::TINT], [id]);
                checked += 1;
            }
        }
        if covered {
            println!("Supported profile {name}");
        }
    }
    println!(
        "Glass completion layouts compact/missing/panes/full/add {counts:?}, shop writes {checked}"
    );
    assert_eq!(counts, [4, 35, 8, 20, 27]);
    assert_eq!(checked, 1956);
}
