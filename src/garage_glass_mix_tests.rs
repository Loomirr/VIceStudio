use super::*;
#[path = "garage_glass_profile_tests.rs"]
mod completion;

fn opposite(pair: Pair) -> Pair {
    match pair { Pair::Standard => Pair::Color, Pair::Color => Pair::Standard }
}

#[test]
fn glass_profile_groups_and_products() {
    // Relative suffixes here, not names. Reversing the last hash step gives
    // adjacent values. The two outer states are seen on special vehicles.
    for (seed, ids) in [
        (0xf8ce5df3, [0x951d9c0c, 0x68db4388, 0xb370d8b2]),
        (0x2bbe81bf, [0x2b1c3691, 0x3d6b5b2b, 0x2fa4bf9e]),
        (0xb699d57c, [0x689dbdba, 0x59ac1fd7, 0x83f17461]),
        (0x5d61c0cc, [0xfcdfaa9c, 0x082dc138, 0xde6c6db6]),
    ] {
        assert_eq!(["0","1","2"].map(|s| shop::extend(seed, s)), ids);
    }
    let mut counts = [0; 3];
    let mut checks = 0;
    for (_, _, parts) in stock::glass_sources() {
        assert!(!parts.contains(&0x59ac1fd7));
        let Some(current) = Pair::read(parts) else {
            counts[2] += 1;
            assert!(Pair::Color.set(&mut parts.to_vec()).is_err());
            continue;
        };
        counts[current as usize] += 1;
        for id in (1..=2).flat_map(film::films) {
            let mut expected = linked_preview(parts,id).unwrap();
            assert_eq!(exact_film(&expected), Some(id));
            let original = expected.clone();
            let profile = Pair::read(&expected).unwrap();
            opposite(profile).set(&mut expected).unwrap();
            assert!(exact_film(&expected).is_none());
            assert_eq!(pane_words(&expected), pane_words(&original));
            profile.set(&mut expected).unwrap();
            assert_eq!(expected, original);
            checks += 1;
        }
        for extra in [current.words()[0], 0xb370d8b2, 0x2b1c3691, shop::find(shop::TINT,0xd2517b29).unwrap().model] {
            let mut bad = parts.to_vec();
            bad.push(extra);
            assert!(opposite(current).set(&mut bad).is_err());
        }
    }
    println!("Glass profile factory census {counts:?}, exact products {checks}");
    assert_eq!(counts, [330,3,192]);
    assert_eq!(checks,4662);
}

#[test]
fn setup_films_shades_preserve_unavailable() {
    let mut counts=[0;3];
    for (_,_,words) in stock::glass_sources() {
        let Ok(current)=pane_words(words) else {continue};
        if current==[None;3]{continue;}
        for id in (0..3).flat_map(film::films) {
            let Some(picks)=film_shades(current,id) else {
                assert!(linked(id).is_none());
                continue;
            };
            counts[0]+=1;
            if current.contains(&None) {counts[1]+=1;}
            let (values,_)=linked(id).unwrap();
            let mut expected=words.to_vec();
            for word in &mut expected {
                if let Some(p)=WORDS.get(word) {*word=values[p.ch];}
            }
            if expected==words {assert_eq!(picks,[None;3]);continue;}
            assert_eq!(change(words,Pick::Mix(picks)).unwrap(),expected);
            counts[2]+=1;
        }
    }
    println!("Film setup shade templates/partial/changed {counts:?}");
    assert_eq!(counts[0],419*14);
    assert_eq!(counts[1],14);
}

fn starter_rear(car: &Vehicle, source: film::Starter) -> (Request, Vec<u32>) {
    // Build an independent expected layout straight from the factory list.
    let model = car.model.unwrap();
    let donor = stock::glass_sources().find(|(m,name,_)| *m == model && *name == source.name).unwrap().2;
    let mut panes: Vec<_> = donor.iter().copied().filter(|id| WORDS.contains_key(id)).collect();
    assert_eq!(panes.len(),3);
    let at = panes.iter().position(|id| WORDS[id].ch == 1).unwrap();
    let cyan = game_hash("cmn_window_tint3_cyan_50");
    let shade = if panes[at] == cyan {game_hash("cmn_window_tint3_black_40")} else {cyan};
    panes[at] = shade;
    let mut wanted = car.words.clone();
    if let Some(film) = film::direct(&wanted) {
        let pos = wanted.iter().position(|&id|id==film.model).unwrap();
        wanted.splice(pos..=pos,panes);
    } else {
        wanted.extend(panes);
    }
    let mix = Request::from_base(car,[None,Some(shade),None],false,Some(source)).unwrap();
    assert_eq!(mix.after,wanted);
    assert!(Request::from_base(car,mix.choices,true,Some(source)).is_err());
    assert!(Request::from_base(car,[Some(shade),None,None],false,Some(source)).is_err());
    (mix,wanted)
}

#[test]
fn starter_mix_layouts() {
    let mut cases=[0;3];
    for (name,save,guid) in stock::glass_examples(|m,w|!film::pane_options(w,m,&[]).is_empty()) {
        let before = snapshot(&save).unwrap();
        let car = before.car(guid).unwrap();
        cases[usize::from(film::direct(&car.words).is_some())]+=1;
        for &source in film::pane_options(&car.words,car.model.unwrap(),&car.appearance[shop::TINT]) {
            let (request,wanted)=starter_rear(car,source);
            let mut output=save.clone();
            let mut stale=request.clone();
            stale.after[0]^=1;
            assert!(stale.apply(&mut output,car).is_err());
            assert!(output.bytes()==save.bytes());
            request.apply(&mut output,car).unwrap_or_else(|e|panic!("{name} {e}"));
            let after=snapshot(&Save::load(&output.bytes()).unwrap()).unwrap();
            let updated=after.car(guid).unwrap();
            assert_eq!(updated.words,wanted);
            assert!(updated.appearance[shop::TINT].is_empty());
            let bytes=output.bytes();
            assert!(request.apply(&mut output,car).is_err());
            assert!(output.bytes()==bytes);
            cases[2]+=1;
        }
    }
    println!("Starter mix layouts {cases:?}");
    assert_eq!(cases,[30,7,60]);
}

#[test]
fn glass_mix_each_target_and_shade() {
    let mut checked = 0;
    let mut layouts = 0;
    for (model, _, words) in stock::glass_sources() {
        let Ok(at) = indices(words) else { continue };
        if !at[..3].iter().all(Option::is_some) || film::direct(words).is_some() {
            continue;
        }
        layouts += 1;
        for mask in 1..=7 {
            for shade in Shade::choices() {
                let mut exact = words.to_vec();
                let picks = std::array::from_fn(|i| {
                    if mask & (1 << i) == 0 {
                        return None;
                    }
                    let word = shade.word(i);
                    exact[at[i].unwrap()] = word;
                    Some(word)
                });
                let result = plan_mix(words, model, &[], picks);
                if exact == words {
                    assert!(result.is_err());
                } else {
                    assert_eq!(result.unwrap(), exact);
                }
                checked += 1;
            }
        }
    }
    assert_eq!((layouts, checked), (418, 58520));
}
