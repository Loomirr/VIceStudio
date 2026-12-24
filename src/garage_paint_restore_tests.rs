use super::*;

const SCOPES: [Scope; 4] = [Scope::Body, Scope::Base, Scope::Shine, Scope::Finish];
fn inspect(save: &Save) -> Overview {
    let (inv, cars) = garage(save).unwrap();
    Overview::read(save, &inv, &cars).unwrap()
}
fn rest(words: &[u32], scope: Scope) -> Vec<u32> {
    let f = scope.field();
    words
        .iter()
        .copied()
        .filter(|&word| {
            !shop::mounted_product(word).is_some_and(|p| p.slot == FIELDS[f])
                && !paint::body_site(word, f == 2).is_some_and(|site| scope.takes(site))
        })
        .collect()
}
#[cfg(feature = "private-comparison-tests")]
#[test]
fn prior_restore_layers_every_layout() {
    let mut counts = [0; 4];
    let mut total = 0;
    for (model, title, w) in stock::legacy_appearance_sources() {
        total += 1;
        for (i, scope) in SCOPES.into_iter().enumerate() {
            let req = Request {
                scope,
                origin: Origin::Parked(ParkedPaint::new(1,model,w).unwrap()),
            };
            let f = scope.field();
            let mut modified = w.to_vec();
            if let Some(Sample::Direct(_)) = Sample::read(w, f) {
                if !matches!(scope, Scope::Body | Scope::Finish) {
                    continue;
                }
                let mut selection = [None; 3];
                selection[f] = Some(Pick::Paint(
                    shop_sample(if f == 1 { 0x4bde6f53 } else { 0x6bf3ff46 }, f)
                        .unwrap()
                        .0,
                ));
                modified = replace(w, model, selection, true).unwrap();
            } else {
                let mut changed = false;
                for word in &mut modified {
                    if let Some(site) = paint::body_site(*word, f == 2)
                        && scope.takes(site)
                    {
                        let keys = if f == 1 {
                            ["medium_pink", "bright_blue"]
                        } else {
                            ["gloss", "colorshift"]
                        };
                        *word = keys
                            .into_iter()
                            .map(|k| paint::body_layers(k, f == 2).unwrap().0[site])
                            .find(|id| *id != *word)
                            .unwrap();
                        changed = true;
                    }
                }
                if !changed {
                    continue;
                }
            }
            let restored = plan(&modified, model, [None; 3], req)
                .unwrap_or_else(|e| panic!("{title} {scope:?}: {e}"));
            assert_eq!(rest(&restored.words, scope), rest(&modified, scope));
            assert_eq!(restored.purchases, [None; 3]);
            if Sample::read(w, f).is_some_and(|s| s.is_direct()) {
                assert_eq!(Sample::read(w, f), Sample::read(&restored.words, f));
            } else {
                assert_eq!(restored.words, w);
            }
            counts[i] += 1;
        }
    }
    eprintln!("Restore layout checks {counts:?} across {total} factory builds");
    assert_eq!(total, 525);
    assert!(counts.iter().all(|n| *n > 450));
}

#[test]
fn restore_layers_every_layout() {
    let mut counts = [0; 4];
    let mut total = 0;
    for (model, title, w) in stock::glass_sources() {
        total += 1;
        for (i, scope) in SCOPES.into_iter().enumerate() {
            let req = Request {
                scope,
                origin: Origin::Variant(title),
            };
            let f = scope.field();
            let mut modified = w.to_vec();
            if let Some(Sample::Direct(_)) = Sample::read(w, f) {
                if !matches!(scope, Scope::Body | Scope::Finish) {
                    continue;
                }
                let mut selection = [None; 3];
                selection[f] = Some(Pick::Paint(
                    shop_sample(if f == 1 { 0x4bde6f53 } else { 0x6bf3ff46 }, f)
                        .unwrap()
                        .0,
                ));
                modified = replace(w, model, selection, true).unwrap();
            } else {
                let mut changed = false;
                for word in &mut modified {
                    if let Some(site) = paint::body_site(*word, f == 2)
                        && scope.takes(site)
                    {
                        let keys = if f == 1 {
                            ["medium_pink", "bright_blue"]
                        } else {
                            ["gloss", "colorshift"]
                        };
                        *word = keys
                            .into_iter()
                            .map(|k| paint::body_layers(k, f == 2).unwrap().0[site])
                            .find(|id| *id != *word)
                            .unwrap();
                        changed = true;
                    }
                }
                if !changed {
                    continue;
                }
            }
            if Sample::read(w,f).is_none() && sites(w,f).is_err() {
                assert!(plan(&modified,model,[None;3],req).is_err(), "{title}");
                continue;
            }
            let restored = plan(&modified, model, [None; 3], req)
                .unwrap_or_else(|e| panic!("{title} {scope:?}: {e}"));
            assert_eq!(rest(&restored.words, scope), rest(&modified, scope));
            assert_eq!(restored.purchases, [None; 3]);
            if Sample::read(w, f).is_some_and(|s| s.is_direct()) {
                assert_eq!(Sample::read(w, f), Sample::read(&restored.words, f));
            } else {
                assert_eq!(restored.words, w);
            }
            counts[i] += 1;
        }
    }
    eprintln!("Restore layout checks {counts:?} across {total} factory builds");
    assert_eq!(total, 3791);
    assert_eq!(counts, [3702, 3632, 3618, 3773]);
    assert!(counts.iter().all(|n| *n > 450));
}

#[test]
fn restore_layers_compact_products() {
    let model = game_hash("italirsx");
    let original = stock::standard_parts(model).unwrap();
    let mut counts = [0; 4];
    for (i, scope) in [Scope::Body, Scope::Finish].into_iter().enumerate() {
        let field = scope.field();
        for p in shop::products().iter().filter(|p| p.slot == SLOTS[i]) {
            let mut old = [None; 3];
            old[i] = Some(p.id);
            let mut packed = vec![0xdeadbeef, p.model, 0x12];
            let recipe = shop_sample(p.id, field).unwrap().0;
            let r = Request {
                scope,
                origin: Origin::Expand,
            };
            let expected = plan(&packed, model, old, r);
            if recipe.is_direct() {
                assert!(expected.is_err());
                counts[i + 2] += 1;
                continue;
            }
            let expanded = expected.unwrap();
            assert_eq!(rest(&expanded.words, scope), [0xdeadbeef, 0x12]);
            assert_eq!(expanded.purchases, old);
            assert_eq!(Sample::read(&expanded.words, field), Some(recipe));
            let paid = plan(
                &packed,
                model,
                old,
                Request {
                    scope,
                    origin: Origin::Paid,
                },
            )
            .unwrap();
            assert_eq!(paid.words, expanded.words);
            assert_eq!(
                plan(&packed, model, [None; 3], r).unwrap().purchases,
                [None; 3]
            );
            packed.push(p.model);
            assert!(plan(&packed, model, old, r).is_err());
            counts[i] += 1;
        }
    }
    eprintln!("Restore compact expandable and unresolved {counts:?}");
    assert_eq!(counts[0] + counts[2], 314);
    assert_eq!(counts[1] + counts[3], 40);
    let req = Request {
        origin: Origin::Variant("Firebug Dominator"),
        scope: Scope::Body,
    };
    assert!(plan(original, model, [None; 3], req).is_err());
    let req = Request {
        origin: Origin::Standard,
        scope: Scope::Base,
    };
    assert!(plan(original, model, [None, None, Some(GRAY)], req).is_err());
    let mut duplicate = original.to_vec();
    duplicate.push(original[sites(original, 1).unwrap()[0].unwrap()]);
    assert!(plan(&duplicate, model, [None; 3], req).is_err());
}

#[cfg(feature = "private-comparison-tests")]
#[test]
fn prior_restore_layers_replacement_finishes() {
    let mut total = 0;
    let mut partial = 0;
    let mut overrides = 0;
    for (model, title, w) in stock::legacy_appearance_sources() {
        let channels = finish_channels(w).unwrap();
        if channels.len() < 3 {
            partial += 1;
        }
        let recorded = paint::replacement_finishes(&channels, false);
        for key in paint::replacement_finishes(&channels, true) {
            let derived = !recorded.contains(&key);
            let request = |derived| Request {
                origin: Origin::FinishLayers(key, derived),
                scope: Scope::Finish,
            };
            let result = plan(w, model, [None; 3], request(derived));
            if matches!(&result,Err(e) if e==FITTED) {
                continue;
            }
            let edit = result.unwrap_or_else(|e| panic!("{title} {key} {e}"));
            if derived {
                assert!(plan(w, model, [None; 3], request(false)).is_err());
            }
            assert_eq!(rest(w, Scope::Finish), rest(&edit.words, Scope::Finish));
            assert_eq!(finish_channels(&edit.words).unwrap(), channels);
            let at = sites(&edit.words, 2).unwrap();
            for &ch in &channels {
                let id = edit.words[at[usize::from(ch - 1)].unwrap()];
                assert_eq!(paint::paint_key(id), Some(key));
            }
            total += 1;
        }
    }
    for p in shop::products().iter().filter(|p| p.slot == shop::FINISH) {
        let w = [0x12345, p.model, 0x67890];
        let req = Request {
            origin: Origin::FinishLayers("ior_glitm_05", false),
            scope: Scope::Finish,
        };
        let after = plan(&w, game_hash("italirsx"), [None, Some(p.id), None], req).unwrap();
        assert_eq!(rest(&after.words, Scope::Finish), [0x12345, 0x67890]);
        assert_eq!(after.purchases, [None; 3]);
        overrides += 1;
    }
    eprintln!(
        "Restore replacement checks {total}, partial {partial}, compact {overrides}, recorded {} of {}",
        paint::replacement_finishes(&[1, 2, 3], false).len(),
        paint::replacement_finishes(&[1, 2, 3], true).len()
    );
    assert_eq!((partial, overrides), (4, 40));
}
#[test]
fn restore_layers_replacement_finishes() {
    let mut total = 0;
    let mut partial = 0;
    let mut overrides = 0;
    for (model, title, w) in stock::glass_sources() {
        let Ok(channels) = finish_channels(w) else {
            let req = Request { origin: Origin::FinishLayers("gloss", false), scope: Scope::Finish };
            assert!(plan(w, model, [None; 3], req).is_err(), "{title}");
            continue;
        };
        if channels.len() < 3 {
            partial += 1;
        }
        let recorded = paint::replacement_finishes(&channels, false);
        for key in paint::replacement_finishes(&channels, true) {
            let derived = !recorded.contains(&key);
            let request = |derived| Request {
                origin: Origin::FinishLayers(key, derived),
                scope: Scope::Finish,
            };
            let result = plan(w, model, [None; 3], request(derived));
            if matches!(&result,Err(e) if e==FITTED) {
                continue;
            }
            let edit = result.unwrap_or_else(|e| panic!("{title} {key} {e}"));
            if derived {
                assert!(plan(w, model, [None; 3], request(false)).is_err());
            }
            assert_eq!(rest(w, Scope::Finish), rest(&edit.words, Scope::Finish));
            assert_eq!(finish_channels(&edit.words).unwrap(), channels);
            let at = sites(&edit.words, 2).unwrap();
            for &ch in &channels {
                let id = edit.words[at[usize::from(ch - 1)].unwrap()];
                assert_eq!(paint::paint_key(id), Some(key));
            }
            total += 1;
        }
    }
    for p in shop::products().iter().filter(|p| p.slot == shop::FINISH) {
        let w = [0x12345, p.model, 0x67890];
        let req = Request {
            origin: Origin::FinishLayers("ior_glitm_05", false),
            scope: Scope::Finish,
        };
        let after = plan(&w, game_hash("italirsx"), [None, Some(p.id), None], req).unwrap();
        assert_eq!(rest(&after.words, Scope::Finish), [0x12345, 0x67890]);
        assert_eq!(after.purchases, [None; 3]);
        overrides += 1;
    }
    eprintln!(
        "Restore replacement checks {total}, partial {partial}, compact {overrides}, recorded {} of {}",
        paint::replacement_finishes(&[1, 2, 3], false).len(),
        paint::replacement_finishes(&[1, 2, 3], true).len()
    );
    assert_eq!(overrides, 40);
}
