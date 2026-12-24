use super::*;

// Calculate expected word offsets independently of the editor's replacement path.
fn plan(record: &Record) -> (Layers, Vec<u8>, [usize; 5]) {
    let words = record.words();
    let mut staged = Layers::default();
    let mut wanted = record.raw.clone();
    let mut counts = [0; 5];
    for n in 1..=5 {
        for (field, token, keys) in [
            (Field::Color, "colour", ["bright_red", "pure_black"]),
            (Field::Specular, "specular", ["pure_black", "bright_red"]),
            (Field::Finish, "type", ["gloss", "metallic"]),
        ] {
            let mut sites = words.iter().enumerate().filter(|(_, id)| {
                catalogue()
                    .get(id)
                    .is_some_and(|p| p.channel == n as u8 && p.field == field)
            });
            let Some((at, &before)) = sites.next() else {
                continue;
            };
            if sites.next().is_some() {
                continue;
            }
            let [a, b] = keys.map(|k| (k, game_hash(&format!("cmn_paint{n}_{token}_{k}"))));
            let (key, id) = if a.1 == before { b } else { a };
            assert_ne!(before, id);
            staged.0[n][field as usize] = Some(key);
            let start = 42 + at * 4;
            wanted[start..start + 4].copy_from_slice(&id.to_le_bytes());
            counts[n - 1] += 1;
        }
    }
    (staged, wanted, counts)
}

#[cfg(feature = "private-comparison-tests")]
#[test]
fn channels_exact_fields_across_factory_cars() {
    let mut total = 0;
    let mut edited = 0;
    let mut per_channel = [0; 5];
    let mut fields = 0;
    for (name, record) in stock::paint_samples() {
        let (staged, wanted, counts) = plan(&record);
        let mut out = record.clone();
        assert_eq!(
            Operation::Layers(staged).apply(&mut out).unwrap(),
            staged.pending()
        );
        assert!(out.raw == wanted, "unexpected record in {name}");
        assert!(!Operation::Layers(staged).apply(&mut out).unwrap());
        for (i, n) in counts.into_iter().enumerate() {
            per_channel[i] += usize::from(n > 0);
            fields += n;
        }
        total += 1;
        edited += usize::from(staged.pending());
    }
    println!(
        "Channel survey {edited}/{total} records, {fields} fields, per channel {per_channel:?}"
    );
    assert_eq!(total, 525);
    assert_eq!(edited, 525);
    assert_eq!(per_channel, [518, 519, 518, 451, 3]);
    assert_eq!(fields, 5850);
}

#[cfg(feature = "private-comparison-tests")]
#[test]
fn channels_copy_uses_target_ids_and_refuses_ambiguous_writes() {
    let (_, mut record) = stock::paint_samples().into_iter().next().unwrap();
    let words = [
        "cmn_paint1_colour_bright_red",
        "cmn_paint2_colour_black",
        "cmn_paint1_specular_pure_black",
        "cmn_paint2_specular_black",
        "cmn_paint1_type_gloss",
        "cmn_paint2_type_metallic",
        "cmn_paint4_type_metallic",
    ]
    .map(game_hash);
    record.set_words(&words).unwrap();
    let mut picks = Layers::default();
    picks.0[1][0] = Some("tanker_pewter");
    let observed = picks.copy_from(&words, 1, 2, false);
    assert_eq!(observed[0], Some("tanker_pewter"));
    assert_eq!(observed[2], Some("gloss"));
    picks.0[2] = picks.copy_from(&words, 1, 2, true);
    picks.0[4] = picks.copy_from(&words, 1, 4, true);
    assert_eq!(picks.0[4], [None, None, Some("gloss")]);
    assert!(!picks.derived());
    let mut changed = record.clone();
    assert!(Operation::Layers(picks).apply(&mut changed).unwrap());
    let updated = changed.words();
    assert_eq!(updated[0], game_hash("cmn_paint1_colour_tanker_pewter"));
    assert_eq!(updated[1], game_hash("cmn_paint2_colour_tanker_pewter"));
    assert_eq!(updated[3], game_hash("cmn_paint2_specular_pure_black"));
    assert_eq!(updated[5], game_hash("cmn_paint2_type_gloss"));
    assert_eq!(updated[6], game_hash("cmn_paint4_type_gloss"));
    let mut violet = Layers::default();
    violet.0[1][0] = Some("pure_violet");
    violet.0[2][0] = Some("tanker_pewter");
    let restricted = violet.copy_from(&words, 1, 2, false);
    assert_eq!(restricted[0], Some("tanker_pewter"));
    let reviewed = violet.copy_from(&words, 1, 2, true);
    assert_eq!(reviewed[0], Some("pure_violet"));
    let mut violet_destination = Layers::default();
    violet_destination.0[2][0] = reviewed[0];
    assert!(violet_destination.derived());
    let mut changed = record.clone();
    assert!(Operation::Layers(violet_destination).apply(&mut changed).unwrap());
    let mut exact = words;
    exact[1] = 0xF22BC299;
    assert_eq!(changed.words(), exact);
    for invalid in [words[..6].to_vec(), [&words[..], &words[6..]].concat()] {
        record.set_words(&invalid).unwrap();
        let before = record.raw.clone();
        assert!(Operation::Layers(picks).apply(&mut record).is_err());
        assert!(before == record.raw);
    }
}

// Build expected output from raw component positions. A compact or duplicate
// field is never a destination. Unrelated words must remain byte-for-byte equal.
fn matched_plan(record: &Record, extras: bool, masks: Option<[u8; 3]>) -> (Layers, Vec<u8>, [usize; 5]) {
    let words = record.words();
    let mut wanted = record.raw.clone();
    let mut counts = [0; 5];
    let mut picks = [None; 3];
    let panel = Panel { include_extra:extras, custom_sites:masks, ..Default::default() };
    let coverage = panel.coverage(&words);
    for (field, token, candidates) in [
        (Field::Color, "colour", ["bright_red", "pure_black"]),
        (Field::Specular, "specular", ["pure_black", "bright_red"]),
        (Field::Finish, "type", ["gloss", "metallic"]),
    ] {
        let mut positions = std::collections::BTreeMap::new();
        let slot = if field == Field::Finish { shop::FINISH } else { shop::BODY };
        let mut blocked = false;
        for (offset,&word) in words.iter().enumerate() {
            blocked |= shop::mounted_product(word).is_some_and(|p|p.slot==slot);
            if let Some(p)=catalogue().get(&word)
                && p.field==field && (extras || p.channel <= 3)
                && positions.insert(p.channel,offset).is_some() { blocked = true; }
        }
        if blocked {
            let duplicate = positions.keys().any(|ch| words.iter().filter(|id|
                catalogue().get(id).is_some_and(|p|p.field==field && p.channel==*ch)
            ).count()>1);
            if duplicate {positions.clear();} else {positions.retain(|&ch,_|ch>3);}
        }
        if let Some(m)=masks {
            positions.retain(|&ch,_| m[field as usize] & (1 << (ch-1)) != 0);
        }
        assert_eq!(coverage.sites[field as usize], positions.keys().copied().collect::<Vec<_>>());
        if positions.is_empty() { continue; }
        let key = candidates.into_iter().find(|key| positions.iter().any(|(ch,i)|
            words[*i]!=game_hash(&format!("cmn_paint{ch}_{token}_{key}")))).unwrap();
        picks[field as usize]=Some(key);
        for (ch,offset) in positions {
            let id=game_hash(&format!("cmn_paint{ch}_{token}_{key}"));
            counts[ch as usize - 1]+=1;
            let start=42+offset*4;
            wanted[start..start+4].copy_from_slice(&id.to_le_bytes());
        }
    }
    (coverage.expand(picks,true).unwrap(),wanted,counts)
}

#[cfg(feature = "private-comparison-tests")]
#[test]
fn matched_respray_factory_and_sparse_layouts() {
    let mut runs=[0;2];
    let mut sparse=Vec::new();
    let mut fields=[0;2];
    for (title,record) in stock::paint_samples() {
        let coverage=Coverage::read(&record.words(),0,false);
        let finish=&coverage.sites[2];
        if !finish.is_empty() && finish.len()<3 {
            sparse.push((title.to_owned(),finish.clone()));
            let mut draft=record.clone();
            let plan=coverage.expand([None,None,Some("gloss")],false).unwrap();
            assert!(Operation::Layers(plan).apply(&mut draft).unwrap());
        }
        for extra in [false,true] {
            let (plan,wanted,counts)=matched_plan(&record,extra,None);
            let mut edited=record.clone();
            assert_eq!(Operation::Layers(plan).apply(&mut edited).unwrap(),wanted!=record.raw);
            assert!(edited.raw==wanted,"{title}");
            assert!(!Operation::Layers(plan).apply(&mut edited).unwrap());
            runs[extra as usize]+=usize::from(wanted!=record.raw);
            fields[extra as usize]+=counts.iter().sum::<usize>();
        }
    }
    sparse.sort();
    println!("Matched respray {runs:?} records, {fields:?} sites, {sparse:?}");
    assert_eq!(sparse.len(),4);
    for (name,sites) in sparse {
        if name.contains("Cliffhanger") { assert_eq!(sites,[2,3]); }
        else if name.contains("APC") {assert_eq!(sites,[1]);}
        else {assert!(name.contains("Stallion"));assert_eq!(sites,[1,2]);}
    }
    assert_eq!(runs,[520,525]);
    assert_eq!(fields,[4553,5850]);
}

#[test]
fn matched_respray_refuses_ambiguity_and_unverified_components() {
    let mut w = vec![game_hash("cmn_paint1_colour_pure_black"),game_hash("cmn_paint2_type_gloss"),
                     game_hash("cmn_paint4_type_gloss"),0x12345678];
    let c=Coverage::read(&w,0,true);
    assert!(c.expand([None,Some("pure_black"),None],true).is_none());
    assert!(c.expand([None,None,Some("ior_glits_10")],false).is_none());
    assert!(c.expand([None,None,Some("ior_glits_10")],true).is_some());
    assert!(c.expand([None,None,Some("unmapped")],true).is_none());
    w.push(w[1]);
    let c=Coverage::read(&w,0,true);
    assert!(c.expand([None,None,Some("metallic")],true).is_none());
    assert_eq!(c.sites[0],[1]);
    w.push(shop::named("torero_red").unwrap().model);
    assert!(Coverage::read(&w,0,true).expand([Some("pure_black"),None,None],true).is_none());
}

const SPLIT: [u8;3] = [0b10101, 0b01010, 0b10011];

#[cfg(feature = "private-comparison-tests")]
#[test]
fn custom_paint_independent_selections() {
    let mut checks=0usize;
    let mut partial=0;
    for (name,record) in stock::paint_samples() {
        for bits in 0..32u8 {
            // Each row runs through the full power set, including empty and all.
            let masks=[bits,31-bits,bits^0b01101];
            let (layers,wanted,counts)=matched_plan(&record,true,Some(masks));
            let mut out=record.clone();
            assert_eq!(Operation::Layers(layers).apply(&mut out).unwrap(),wanted!=record.raw);
            assert!(out.raw==wanted,"{name} {masks:?}");
            assert!(!Operation::Layers(layers).apply(&mut out).unwrap());
            if layers.pending() {
                let mut panel=Panel{custom_sites:Some(masks), ..Default::default()};
                panel.refine(layers);
                assert!((1..=5).contains(&panel.target));
                assert_eq!(panel.layers.0,layers.0);
                partial+=1;
            }
            checks+=counts.iter().sum::<usize>();
        }
    }
    println!("Custom paint {checks} matched fields, {partial} nonempty plans");
    assert_eq!(checks,5850*16);
}

#[test]
fn custom_paint_does_not_bypass_mounted_or_evidence_checks() {
    let words=["cmn_paint1_type_gloss","cmn_paint2_type_gloss","cmn_paint4_type_gloss"].map(game_hash);
    let mut panel=Panel{ custom_sites:Some([0,0,0b01010]),..Default::default() };
    panel.layers.0[0][2]=Some("metallic");
    assert_eq!(panel.preview(&words),(2,[None,None,Some("metallic")]));
    let c=panel.coverage(&words);
    assert!(c.grouped);
    let layers=c.expand(panel.layers.0[0],false).unwrap();
    assert_eq!(layers.0[1],[None;3]);
    assert_eq!(layers.0[2][2],Some("metallic"));
    assert_eq!(layers.0[4][2],Some("metallic"));
    assert!(c.expand([None,None,Some("ior_glits_10")],false).is_none());
    assert!(c.expand([None,None,Some("ior_glits_10")],true).is_some());
    let mut duplicate=words.to_vec();
    duplicate.push(words[1]);
    assert!(panel.coverage(&duplicate).expand(panel.layers.0[0],false).is_none());
    panel.custom_sites=Some([0;3]);
    assert!(panel.coverage(&words).expand(panel.layers.0[0],false).is_none());
}
