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
    assert_eq!(counts, [2309, 5, 1477]);
    assert_eq!(checks, 32396);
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
    assert_eq!(counts[0], 2857 * 14);
    assert_eq!(counts[1], 13 * 14);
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

#[cfg(feature = "private-comparison-tests")]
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
    assert_eq!(cases, [43, 7, 171]);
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
    assert_eq!((layouts, checked), (2844, 398160));
}

#[test]
fn comet_retro_refuses_automatic_ties_and_mixes_the_selected_ordered_source() {
    let model = game_hash("cometretro");
    let base = stock::standard_parts(model).unwrap();
    let (save, guid) = stock::native_appearance_sample(model, base).unwrap();
    let before = snapshot(&save).unwrap();
    let car = before.car(guid).unwrap();
    let links = &car.appearance[shop::TINT];
    let rear = Shade::Color("Purple").word(1);
    let picks = [None, Some(rear), None];
    assert!(manufacturer::factory_film(&car.words, model).is_err());
    assert!(Request::from_base(car, picks, false, None).is_err());
    let options = film::pane_options(&car.words, model, links);
    assert!(options.len() >= 2);
    let wanted = [50, 50, 5].map(Shade::Black);
    let wanted = std::array::from_fn(|role| Some(wanted[role].word(role)));
    let starter = options.iter().copied().find(|source| {
        source.assemble(&car.words, model, links).ok()
            .and_then(|words| pane_words(&words).ok()) == Some(wanted)
    }).unwrap();
    let donor = stock::glass_sources().find(|(other, name, _)| *other == model && *name == starter.name).unwrap().2;
    let ordered: Vec<_> = donor.iter().copied().filter(|word| WORDS.contains_key(word)).map(|word| {
        if WORDS[&word].ch == 1 { rear } else { word }
    }).collect();
    assert_eq!(ordered.len(), 3);
    let mut exact = car.words.clone();
    let compact_at = exact.iter().position(|word| film::direct(&[*word]).is_some()).unwrap();
    exact.splice(compact_at..=compact_at, ordered);
    let request = Request::from_base(car, picks, false, Some(starter)).unwrap();
    assert_eq!(request.after, exact);
    assert!(starter.assemble(&car.words, game_hash("jubilee"), links).is_err());
    let original = save.bytes();
    let mut edited = save.clone();
    request.apply(&mut edited, car).unwrap();
    let expected = edited.bytes();
    let current = snapshot(&Save::load(&expected).unwrap()).unwrap();
    let updated = current.car(guid).unwrap();
    assert_eq!(updated.words, exact);
    assert_eq!(pane_words(&updated.words).unwrap(), [wanted[0], Some(rear), wanted[2]]);
    assert!(updated.appearance[shop::TINT].is_empty());
    assert!(request.apply(&mut edited, car).is_err());
    assert_eq!(edited.bytes(), expected);
    assert_eq!(save.bytes(), original);
}


#[cfg(feature = "private-comparison-tests")]
#[test]
fn three_retired_emergency_tints_mix_and_restore_in_the_original_order() {
    for (model, title) in [
        (0x36F2D2CF, "Police '19 Buffalo"),
        (0x57A536C6, "Police Lowline"),
        (0x1044926F, "Police Tempesta"),
    ] {
        let mut save = stock::bridge_donor_fixture();
        let guid = stock::park_bridge_donor(&mut save, model, title).unwrap();
        let before = snapshot(&save).unwrap();
        let original = before.car(guid).unwrap();
        let first_three = indices(&original.words).unwrap();
        let initial = [20, if model == 0x1044926F { 50 } else { 70 }, 5];
        let original_panes = std::array::from_fn(|lane| Some(Shade::Black(initial[lane]).word(lane)));
        assert_eq!(pane_words(&original.words).unwrap(), original_panes);
        let alternate = std::array::from_fn(|lane| Some(Shade::Black([10, 30, 60][lane]).word(lane)));
        let mut exact = original.words.clone();
        for lane in 0..3 { exact[first_three[lane].unwrap()] = alternate[lane].unwrap(); }
        for neighbor in [0x83F17461, 0xDE6C6DB6] {
            assert_eq!(original.words.iter().filter(|&&word| word == neighbor).count(), 1);
        }
        let request = Request::from_base(original, alternate, false, None).unwrap();
        assert_eq!(request.after, exact);
        request.apply(&mut save, original).unwrap();
        let state = snapshot(&Save::load(&save.bytes()).unwrap()).unwrap();
        let fitted = state.car(guid).unwrap();
        assert_eq!(fitted.words, exact);
        assert_eq!(fitted.appearance, original.appearance);
        assert!(fitted.items == original.items);
        Request::from_base(fitted, original_panes, false, None).unwrap().apply(&mut save, fitted).unwrap();
        let current = snapshot(&Save::load(&save.bytes()).unwrap()).unwrap();
        let car = current.car(guid).unwrap();
        assert_eq!(car.raw, original.raw, "{title}");
        assert_eq!(car.appearance, original.appearance);
        assert!(car.items == original.items);
    }
}


#[cfg_attr(not(feature = "private-comparison-tests"), ignore = "requires external comparison data")]
#[test]
fn oracle_compare_imported_mix_starts_for_proven_residuals() {
    use crate::garage::equipment::tint::tint_oracle as oracle;
    let inputs = oracle::read("mix");
    let mut remaining = Vec::new();
    let mut counts = [0; 2];
    for row in oracle::read("mix-results") {
        let effect = &row["effect"];
        assert_eq!(effect["kind"],"starter");
        let name = row["name"].as_str().unwrap();
        let source = inputs.iter().find(|case| case["name"] == name).unwrap();
        let (save,guid) = oracle::load(source);
        let view = snapshot(&save).unwrap();
        let car = view.car(guid).unwrap();
        let model = car.model.unwrap();
        let wanted: Vec<u32> = serde_json::from_value(effect["expected"]["words"].clone()).unwrap();
        let picks: [Option<u32>;3] = serde_json::from_value(effect["picks"].clone()).unwrap();
        let words: [u32;3] = wanted.iter().copied().filter_map(|word| {
            let channel = WORDS.get(&word)?.ch;
            Some(if picks[channel] == Some(word) {
                let other = pane_id(channel,"black_05");
                if word == other { pane_id(channel,"black_10") } else { other }
            } else { word })
        }).collect::<Vec<_>>().try_into().unwrap();
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("ordered-native-panes.json");
        stock::write_oracle_pane_config(model,&words,&path).unwrap();
        let imported = film::Starter::configured(model,&path).unwrap();
        let request = Request::from_base(car,picks,false,Some(imported)).unwrap();
        let mut result = save.clone();
        let attempt = request.apply(&mut result,car);
        let exact = attempt.is_ok() && oracle::record(&result,guid)["slot"] == effect["expected"]["slot"];
        counts[0]+=1;
        counts[1]+=usize::from(exact);
        if !exact { remaining.push(json!({"name":name,"error":attempt.err()})); }
    }
    oracle::write("imported-mix-results",&remaining);
    println!("Imported starter [residual mixer cases, exact effects] {counts:?}");
    assert_eq!(counts[0],2);
}

