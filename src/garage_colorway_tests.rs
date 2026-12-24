use super::*;

#[test]
fn colorway_factory_layouts() {
    assert_eq!(PRESETS.len(), 635);
    for area in 0..3 {
        assert_eq!(
            PRESETS
                .iter()
                .filter(|p| p.area == area && p.paint.is_some())
                .count(),
            if area < 2 { 250 } else { 0 }
        );
        let mut counts = BTreeMap::new();
        for (model, title, words) in stock::glass_sources() {
            let Ok(g) = group(words, area) else { continue };
            *counts
                .entry((g.direct.is_some(), g.sites.len()))
                .or_insert(0) += 1;
            if g.direct.is_some() || g.sites.len() == FULL[area] {
                let item = PRESETS
                    .iter()
                    .find(|p| {
                        p.area == area
                            && (area == 2 || p.paint.is_some())
                            && Some(p.word) != g.direct
                    })
                    .unwrap();
                let changed = plan(words, model, area, Pick::Preset(item.word), &[])
                    .unwrap_or_else(|e| panic!("{title} {e}"));
                assert_eq!(changed.words.len(), words.len() + 1 - g.sites.len());
                let kept = words
                    .iter()
                    .enumerate()
                    .filter_map(|(i, &w)| (!g.sites.contains(&i)).then_some(w))
                    .collect::<Vec<_>>();
                assert!(
                    changed
                        .words
                        .iter()
                        .copied()
                        .filter(|w| *w != item.word)
                        .eq(kept)
                );
            }
        }
        println!("Colorway factory {area}: {counts:?}");
    }
}


#[test]
fn colorway_layered_and_compact_choices() {
    let model = game_hash("italirsx");
    let baseline = stock::standard_parts(model).unwrap();
    for area in 0..3 {
        let original = group(baseline, area).unwrap();
        assert_eq!(original.sites.len(), FULL[area]);
        let mut counts = [0u32; 2];
        for p in PRESETS
            .iter()
            .filter(|p| p.area == area && (area == 2 || p.paint.is_some() || !p.builds.is_empty()))
        {
            let compact = plan(baseline, model, area, Pick::Preset(p.word), &[]).unwrap();
            let restore = plan(&compact.words, model, area, Pick::Factory, &[]).unwrap();
            assert_eq!(
                group(&restore.words, area)
                    .unwrap()
                    .sites
                    .iter()
                    .map(|&i| restore.words[i])
                    .collect::<Vec<_>>(),
                compact.old
            );
            counts[0] += 1;
            assert!(plan(&compact.words, model, area, Pick::Factory, &[p.item]).is_err());
            assert!(plan(baseline, model, area, Pick::Preset(p.word), &[0]).is_err());
            assert!(plan(baseline, model, (area + 1) % 3, Pick::Preset(p.word), &[]).is_err());
            let Some(token) = finish_key(p.word).or_else(|| p.paint?.stem) else {
                continue;
            };
            let layered = plan(baseline, model, area, Pick::Color(p.word, true), &[]);
            let mut expected = baseline.to_vec();
            for &i in &original.sites {
                let site = layer(baseline[i]).unwrap().0;
                let prefix = match area {
                    0 => format!(
                        "cmn_respray_wheel_rim{}_{}_",
                        1 + site / 3,
                        if site % 3 == 0 { "colour" } else { "specular" }
                    ),
                    1 => format!("cmn_respray_int_swatch{}_colour_", site - 8),
                    _ => format!("cmn_respray_wheel_rim{}_type_", 1 + site / 3),
                };
                expected[i] = game_hash(&format!("{prefix}{token}"));
            }
            if expected == baseline {
                assert!(layered.is_err());
            } else {
                assert_eq!(layered.unwrap().words, expected);
            }
            counts[1] += 1;
        }
        println!("Colorway RSX {area} {counts:?}");
        assert_eq!(counts[1], [250, 250, 7][area]);
        let mut bad = baseline.to_vec();
        bad.push(baseline[original.sites[0]]);
        assert!(group(&bad, area).is_err());
        let choice = PRESETS
            .iter()
            .find(|p| p.area == area && (area == 2 || p.paint.is_some_and(|c| c.stem.is_some())))
            .unwrap();
        let mut partial = baseline.to_vec();
        partial.remove(original.sites[0]);
        assert!(
            plan(
                &partial,
                model,
                area,
                Pick::Color(choice.word, true),
                &[choice.item]
            )
            .is_err()
        );
        assert!(plan(&partial, model, area, Pick::Preset(choice.word), &[]).is_err());
        assert!(
            plan(
                baseline,
                model,
                area,
                Pick::Color(choice.word, true),
                &[choice.item, choice.item]
            )
            .is_err()
        );
    }
}

#[test]
fn colorway_unlabelled_wheels_are_mount_specific() {
    let model = game_hash("italirsx");
    let baseline = stock::standard_parts(model).unwrap();
    for (word, item) in [(0xe530c734, 0x324d41a6), (0x94bbe9d5, 0x3d9a7f2f)] {
        let preset = BY_WORD[&word];
        assert_eq!((preset.area, preset.item), (0, item));
        assert!(preset.paint.is_none());
        assert!(plan(baseline, model, 1, Pick::Preset(word), &[]).is_err());
        let mut words = baseline.to_vec();
        let sites = group(baseline, 0).unwrap().sites;
        for &i in sites.iter().rev() { words.remove(i); }
        words.push(word);
        assert_eq!(group(&words, 0).unwrap().direct, Some(word));
        assert_eq!(group(&words, 1).unwrap().direct, group(baseline, 1).unwrap().direct);
    }
}
