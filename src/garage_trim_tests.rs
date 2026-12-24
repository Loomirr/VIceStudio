use super::*;

#[cfg(feature = "private-comparison-tests")]
#[test]
fn numbered_components_are_observed_highlights_only() {
    let factory: BTreeSet<_> = stock::glass_sources().flat_map(|(_,_,words)|words.iter().copied()).collect();
    let mut ids = BTreeSet::new();
    let mut counts = [0,0];
    let mut occurrences = [0,0];
    for (id,name) in numbered_highlights() {
        assert!(ids.insert(id) && factory.contains(&id),"{name}");
        let (_,key)=name.split_once("_specular_").unwrap();
        assert!(crate::paint_palette::numbered(key).is_some());
        assert!(!color_keys().any(|k| k==key));
        if let Some(body) = catalogue().get(&id) {
            counts[0]+=1;
            assert!(body.field==Field::Specular);
            assert_eq!(body.evidence,Evidence::Recorded);
            let ch = body.channel;
            let black = component_id(ch, Field::Specular, "black").unwrap();
            let mut values=[0,black,0xdeadbeef];
            assert!(options(&[&catalogue()[&black]],&[ch],Field::Specular,false).contains(key));
            Edit {channels:TARGETS[ch as usize],field:Field::Specular,selection:key}.replace(&mut values).unwrap();
            assert_eq!(values,[0,id,0xdeadbeef]);
        } else {
            let rim = lookup(id).unwrap();
            counts[1]+=1;
            assert!(matches!(rim.site,1|4|7));
            assert_eq!(rim.evidence,Evidence::Recorded);
            assert_eq!(layer_word(rim.site,key),Some((id,true)));
        }
    }
    for (_,record) in stock::paint_samples() {
        for word in record.words() {
            if ids.contains(&word) {occurrences[usize::from(lookup(word).is_some())]+=1;}
        }
    }
    assert_eq!(counts,[47,43]);
    assert_eq!(occurrences,[23,864]);
    assert_eq!(pretty("silver02"),"Silver 02");
    assert_eq!(pretty("white03"),"White 03");
}

impl Plan {
    pub(in crate::garage) fn expected_bytes(&self, words: &[u32], dest: &mut [u8]) {
        for (site, change) in self.0.iter().enumerate() {
            let Some((old, new)) = *change else { continue };
            let at = 42 + 4 * words.iter().position(|&w| w == old).unwrap();
            assert_eq!(lookup(new).unwrap().site, site);
            assert_eq!(game_hash(&lookup(new).unwrap().name), new);
            dest[at..at + 4].copy_from_slice(&new.to_le_bytes());
        }
    }
}

#[test]
fn trim_sample_rare_finishes_and_conflicts() {
    let rsx = game_hash("italirsx");
    let record = stock::standard_parts(rsx).unwrap();
    let dest = Sample::read(record);
    // Class Act's native configuration still supplies the exact rim-1 finish.
    for (model, title, site, word, other, parallel_site, parallel_word) in [
        (0xC189E231, "'88 Comet · Configuration 24A93B08", 2, 0x2b860506, 0x630f4da7, 5, 0xdd2b41e1),
        (0xE5BA6858, "Chrome Street Blazer", 5, 0x630f4da7, 0x2b860506, 8, 0xaf82767e),
    ] {
        let src = stock::glass_sources()
            .find(|(id, n, _)| *id == model && *n == title)
            .unwrap()
            .2;
        let p = lookup(word).unwrap();
        assert_eq!(p.evidence, Evidence::Recorded);
        assert_eq!(p.site, site);
        assert!(src.contains(&word));
        let inferred = game_hash(&format!("{}{}", prefix(parallel_site), p.key));
        assert_eq!(inferred, parallel_word);
        let parallel = lookup(inferred).unwrap();
        assert_eq!(parallel.site, parallel_site);
        assert_eq!(parallel.evidence, Evidence::Parallel);
        for skipped in [vec![word, word], vec![inferred], vec![]] {
            assert_eq!(dest.borrow(Sample::read(&skipped), Area::Both).count(), 0);
        }
        assert_eq!(
            Sample::read(&[word, word]).borrow(dest, Area::Both).count(),
            0
        );
        assert_eq!(
            dest.borrow(Sample::read(&[word, other]), Area::Colors)
                .count(),
            0
        );
        assert_eq!(
            dest.borrow(Sample::read(src), Area::Finishes).0[site]
                .unwrap()
                .1,
            word
        );
    }

    // The rim-1 counterpart to the Blazer's rim-2 IOR 01 now has its own
    // native witnesses. Rim 3 above remains an unsupported parallel target.
    let recorded = 0x93e655bd;
    assert_eq!(part(2, "ior_01").unwrap().evidence, Evidence::Recorded);
    assert_eq!(game_hash(&format!("{}ior_01", prefix(2))), recorded);
    for (model, title) in [
        (0x6882FA73, "'72 Enduro · Configuration 833D3488"),
        (0xA91F52D1, "Nimbe"),
    ] {
        let src = stock::glass_sources()
            .find(|(id, name, _)| *id == model && *name == title)
            .unwrap()
            .2;
        assert_eq!(Sample::read(src).0[2], Some(recorded));
    }
    let proved = dest.borrow(Sample::read(&[recorded]), Area::Finishes);
    assert_eq!(proved.count(), 1);
    assert_eq!(proved.0[2], Some((dest.0[2].unwrap(), recorded)));
}

#[test]
fn trim_sample_all_factory_combinations() {
    let builds = stock::glass_sources()
        .map(|(_, _, words)| Sample::read(words))
        .collect::<Vec<_>>();
    let mut counts = [0; 6];
    for &to in &builds {
        for &from in &builds {
            let full = to.borrow(from, Area::Both);
            for (n, area) in [
                Area::Both,
                Area::Wheels,
                Area::Colors,
                Area::Highlights,
                Area::Finishes,
                Area::Cabin,
            ]
            .into_iter()
            .enumerate()
            {
                let plan = to.borrow(from, area);
                counts[n] += usize::from(plan.count() != 0);
                for (site, change) in plan.0.into_iter().enumerate() {
                    let allowed = match n {
                        0 => true,
                        1 => site < 9,
                        2 => [0, 3, 6].contains(&site),
                        3 => [1, 4, 7].contains(&site),
                        4 => [2, 5, 8].contains(&site),
                        _ => site >= 9,
                    };
                    let expected = to.0[site]
                        .zip(from.0[site])
                        .filter(|(a, b)| allowed && a != b);
                    assert_eq!(change, expected);
                    if change.is_some() {
                        assert_eq!(change, full.0[site]);
                    }
                }
            }
        }
    }
    println!(
        "Trim sample {} builds, pairs with changes {counts:?}",
        builds.len()
    );
    // Independently counted from the native menu, factory rows and same-site matches.
    assert_eq!(builds.len(), 3791);
    assert_eq!(counts, [13_526_882, 10_289_050, 9_770_400, 8_038_116, 7_099_844, 12_247_202]);
}

pub(in crate::garage::paint) fn sample(record: &Record) -> (Plan, Vec<u8>, [usize; N]) {
    let mut plan = Plan::default();
    let mut expected = record.raw.clone();
    let mut counts = [0; N];
    for (at, word) in record.words().into_iter().enumerate() {
        let Some(p) = lookup(word) else { continue };
        let i = p.site;
        assert_eq!(counts[i], 0);
        counts[i] = 1;
        let new = index().keys[i]
            .iter()
            .find_map(|k| {
                let target = part(i, k)?;
                (p.key != target.key && target.evidence == Evidence::Recorded).then_some(target)
            })
            .unwrap();
        let prefix = if i >= 9 {
            format!("int_swatch{}_colour", i - 8)
        } else {
            format!(
                "wheel_rim{}_{}",
                i / 3 + 1,
                ["colour", "specular", "type"][i % 3]
            )
        };
        let id = game_hash(&format!("cmn_respray_{prefix}_{}", new.key));
        assert_eq!(game_hash(&p.name), word);
        plan.0[i] = Some((word, id));
        let offset = 42 + at * 4;
        expected[offset..offset + 4].copy_from_slice(&id.to_le_bytes());
    }
    (plan, expected, counts)
}
#[cfg(feature = "private-comparison-tests")]
#[test]
fn trim_factory() {
    let mut count = 0;
    let mut fields = [0; N];
    for (_, mut rec) in stock::paint_samples() {
        let (plan, expected, sites) = sample(&rec);
        for i in 0..N {
            fields[i] += sites[i];
        }
        if plan.count() == 0 {
            continue;
        }
        count += 1;
        assert!(plan.apply(&mut rec).unwrap());
        assert!(rec.raw == expected);
        assert!(plan.apply(&mut rec).is_err());
        assert!(rec.raw == expected);
    }
    let mut evidence = [0; 3];
    let mut recorded_sites = [0; N];
    for part in index().map.values() {
        match part.evidence {
            Evidence::Recorded => {
                evidence[0] += 1;
                recorded_sites[part.site] += 1;
            }
            Evidence::Parallel => evidence[1] += 1,
            Evidence::ShopOnly => evidence[2] += 1,
        }
    }
    let options = evidence[0];
    println!(
        "Trim factory {count} records, {} fields {fields:?}, {options} recorded choices",
        fields.iter().sum::<usize>()
    );
    assert_eq!(count, 524);
    assert_eq!(
        fields,
        [
            506, 491, 503, 501, 482, 500, 502, 484, 501, 507, 506, 507, 507
        ]
    );
    // Recorded words appear in factory rows only; the retired observation list no longer
    // promotes any word. Matches the separate Python recount (trim_audit.catalogue).
    assert_eq!(evidence, [1473, 440, 698]);
    assert_eq!(
        recorded_sites,
        [135, 122, 13, 128, 119, 11, 129, 115, 9, 166, 195, 173, 158]
    );
}
#[cfg(feature = "private-comparison-tests")]
#[test]
fn trim_guard() {
    let (_, mut rec) = stock::paint_samples().next().unwrap();
    let [a, b, c, d] = [
        "wheel_rim1_colour_white",
        "wheel_rim1_colour_black",
        "int_swatch1_colour_white",
        "int_swatch1_colour_black",
    ]
    .map(|s| game_hash(&format!("cmn_respray_{s}")));
    let mut op = Plan::default();
    op.0[0] = Some((a, b));
    op.0[9] = Some((c, d));
    for words in [vec![a, c, c], vec![a, c, d], vec![a, d], vec![a]] {
        rec.set_words(&words).unwrap();
        let before = rec.raw.clone();
        assert!(op.apply(&mut rec).is_err());
        assert!(rec.raw == before);
    }
    rec.set_words(&[a, c]).unwrap();
    op.0[9] = Some((c, b));
    assert!(op.apply(&mut rec).is_err());
    assert_eq!(rec.words(), [a, c]);
}
