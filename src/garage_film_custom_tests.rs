use super::*;
use crate::garage::{self as editor, Change};

#[cfg(feature = "private-comparison-tests")]
#[test]
fn performance_shortcuts_replace_fitted_tiers() {
    let mut checked = [0; 3];
    let mut factory = 0;
    let mut transgressor = false;
    for (title, source, guid) in stock::glass_examples(|m, _| {
        body::definitions(m)
            .iter()
            .any(|d| matches!(d.suffix(), "transmission" | "boost"))
    }) {
        let base = car(&source, guid);
        for (i, (_, suffix, _, word)) in UPGRADES.into_iter().enumerate() {
            let Some((slot, def)) = body::definitions(base.model)
                .iter()
                .enumerate()
                .find(|(_, d)| d.suffix() == suffix)
            else {
                continue;
            };
            if !def.options.contains(&word) || base.body[slot].locked {
                continue;
            }
            let mut mounted = source.clone();
            let actual = matches!(base.parts[i], editor::Part::Replace(_, _));
            if actual {
                factory += 1;
            } else {
                let Some(&tier) = def
                    .options
                    .iter()
                    .find(|&&w| w != word && body::shop_item(w).is_some())
                else {
                    continue;
                };
                assert!(
                    editor::apply(&mut mounted, &base, Change::Body(slot, Some(tier))).unwrap()
                );
            }
            let mut fresh = Save::load(&mounted.bytes()).unwrap();
            let current = car(&fresh, guid);
            let old = current.body[slot].word.unwrap();
            assert_eq!(
                current.parts[i],
                editor::Part::Replace(slot, old),
                "{title} {suffix}"
            );
            if title == "'67 Transgressor" && i == 1 && actual {
                transgressor = true;
            }
            let mut desired = current.record.words();
            let pos = desired.iter().position(|&id| id == old).unwrap();
            desired[pos] = word;
            assert!(editor::apply(&mut fresh, &current, Change::Upgrade(i)).unwrap());
            let reopened = Save::load(&fresh.bytes()).unwrap();
            let now = car(&reopened, guid);
            assert_eq!(now.parts[i], editor::Part::Installed);
            assert_eq!(now.record.words(), desired);
            assert!(body::verified(
                def,
                &current.body,
                &now.body,
                slot,
                Some(word)
            ));
            assert!(editor::apply(&mut fresh, &current, Change::Upgrade(i)).is_err());
            assert!(fresh.bytes() == reopened.bytes());
            checked[i] += 1;
        }
    }
    eprintln!("Performance replacements {checked:?}, {factory} factory tiers");
    assert!(transgressor && checked[1] >= 510 && checked[2] >= 510 && factory >= 49);
}

fn car(s: &Save, guid: u64) -> editor::Car {
    garage(s)
        .unwrap()
        .1
        .into_iter()
        .find(|v| v.guid == guid)
        .unwrap()
}

#[cfg_attr(not(feature = "private-comparison-tests"), ignore = "requires external comparison data")]
#[test]
fn compact_trial_custom_parts() {
    let mut tested = 0;
    let mut layouts = 0;
    let mut missing = Vec::new();
    let mut labels = BTreeSet::new();
    for (title, source, guid) in exact_original_compact_inputs() {
        layouts += 1;
        let c = car(&source, guid);
        let mut count = 0;
        for (i, (def, part)) in body::definitions(c.model).iter().zip(&c.body).enumerate() {
            if part.locked {
                continue;
            }
            let examples = def
                .options
                .iter()
                .copied()
                .filter(|&w| Some(w) != part.word && !c.record.has_word(w))
                .take(2)
                .map(Some)
                .chain((def.nullable && part.word.is_some()).then_some(None));
            for opt in examples {
                let mut edited = source.clone();
                if editor::apply(&mut edited, &c, Change::Body(i, opt)) != Ok(true) {
                    continue;
                }
                let mounted = car(&edited, guid).record.words();
                if mounted == c.record.words() {
                    continue;
                }
                labels.insert(def.label());
                let Ok(fitted) = plan(&mounted, c.model, &[], Choice::Trial(DARK[0])) else {
                    missing.push((title.clone(), def.label(), part.word, opt));
                    continue;
                };
                assert_eq!(
                    plan(&fitted.words, c.model, &[DARK[0]], Choice::RemoveTrial)
                        .unwrap()
                        .words,
                    mounted
                );
                let mut bad = mounted.clone();
                bad.push(0xdeadbeef);
                assert!(trial::reviewed_basis(c.model, &bad).is_none());
                if let Some(w) = opt {
                    let mut duplicate = mounted.clone();
                    duplicate.push(w);
                    assert!(trial::reviewed_basis(c.model, &duplicate).is_none());
                }
                if count == 0 {
                    let mut before = source.clone();
                    let ov = mixer::snapshot(&before).unwrap();
                    apply(&mut before, ov.car(guid).unwrap(), Choice::Trial(DARK[0])).unwrap();
                    let live = car(&before, guid);
                    assert!(editor::apply(&mut before, &live, Change::Body(i, opt)).unwrap());
                    let mut copy = Save::load(&before.bytes()).unwrap();
                    let before_removal = car(&copy, guid);
                    let ov = mixer::snapshot(&copy).unwrap();
                    apply(&mut copy, ov.car(guid).unwrap(), Choice::RemoveTrial).unwrap();
                    let actual = car(&copy, guid);
                    assert_eq!(actual.record.words(), mounted);
                    // Distinct orders allocate different row GUIDs. Require the
                    // exact same identifiers immediately before and after removal.
                    assert_eq!(actual.body, before_removal.body);
                }
                count += 1;
            }
        }
        eprintln!("Custom parts {title} {count}");
        tested += count;
    }
    eprintln!(
        "Custom parts total {tested} on {layouts} layouts, {} slots, {} misses: {:?}",
        labels.len(),
        missing.len(),
        &missing[..missing.len().min(10)]
    );
    assert_eq!(layouts, 14);
    assert!(tested >= 864 && missing.is_empty());
}

#[cfg_attr(not(feature = "private-comparison-tests"), ignore = "requires external comparison data")]
#[test]
fn compact_trial_upgrade_order() {
    let mut checked = 0;
    for (title, source, guid) in exact_original_compact_inputs() {
        let base = car(&source, guid);
        for (i, (_, _, _, part)) in UPGRADES.iter().enumerate() {
            let mut upgraded = source.clone();
            if matches!(base.parts[i], editor::Part::Replace(_, _)) {
                let mut duplicate = base.record.words();
                duplicate.push(*part);
                assert!(trial::reviewed_basis(base.model, &duplicate).is_none());
            }
            if editor::apply(&mut upgraded, &base, Change::Upgrade(i)) != Ok(true) {
                continue;
            }
            let mut a = source.clone();
            let before = mixer::snapshot(&a).unwrap();
            apply(&mut a, before.car(guid).unwrap(), Choice::Trial(DARK[0])).unwrap();
            let now = car(&a, guid);
            assert!(editor::apply(&mut a, &now, Change::Upgrade(i)).unwrap());
            let mut live = Save::load(&a.bytes()).unwrap();
            let reloaded = mixer::snapshot(&live).unwrap();
            let v = reloaded.car(guid).unwrap();
            assert_eq!(v.words.iter().filter(|&w| w == part).count(), 1);
            let film = v
                .words
                .iter()
                .position(|&w| w == product(DARK[0]).unwrap().model)
                .unwrap();
            let mut clean = v.words.clone();
            clean.remove(film);
            assert!(
                trial::reviewed_basis(base.model, &clean).is_some(),
                "{title} {i} eligibility"
            );
            assert!(
                plan(&v.words, base.model, &[DARK[0]], Choice::RemoveTrial).is_ok(),
                "{title} {i} removal"
            );
            let mut moved = v.words.clone();
            moved.swap(0, film);
            assert!(plan(&moved, base.model, &[DARK[0]], Choice::RemoveTrial).is_err());
            let mut extra = v.words.clone();
            extra.push(*part);
            assert!(plan(&extra, base.model, &[DARK[0]], Choice::RemoveTrial).is_err());
            apply(&mut live, v, Choice::RemoveTrial).unwrap_or_else(|e| panic!("{title} {i} {e}"));
            let end = car(&live, guid);
            assert_eq!(end.record.words(), car(&upgraded, guid).record.words());
            assert!(end.parts == car(&upgraded, guid).parts);
            let painted = mixer::snapshot(&live).unwrap();
            apply(
                &mut live,
                painted.car(guid).unwrap(),
                Choice::Trial(DARK[0]),
            )
            .unwrap();
            checked += 1;
        }
    }
    eprintln!("Custom upgrades {checked}");
    assert!(checked >= 38);
}
