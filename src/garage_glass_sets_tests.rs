use super::*;

const MODES: [Scope; 3] = [Scope::Complete, Scope::Adjacent, Scope::Shades];

#[test]
fn glass_sets_layouts() {
    let eligible = |m: u32, w: &[u32]| {
        positions(w).is_some_and(|at| examples(m).iter().any(|s| s.fields != at.map(|i| w[i])))
    };
    let total = stock::glass_sources()
        .filter(|(_, _, w)| positions(w).is_some())
        .count();
    let models = stock::glass_sources()
        .filter(|(m, _, w)| eligible(*m, w))
        .map(|(m, _, _)| m)
        .collect::<std::collections::HashSet<_>>();
    eprintln!(
        "Glass sets census {total} layouts, {} models with variants",
        models.len()
    );
    assert_eq!((total, models.len()), (322, 22));
    let mut counts = [0usize; 3];
    let mut supported = std::collections::HashSet::new();
    for (name, save, guid) in stock::glass_examples(eligible) {
        let data = mixer::snapshot(&save).unwrap();
        let car = data.car(guid).unwrap();
        let model = car.model.unwrap();
        for &source in examples(model) {
            for (k, scope) in MODES.into_iter().enumerate() {
                let Some(plan) = Review::new(car, source, scope, Purchase::Keep) else {
                    continue;
                };
                for (i, word) in car.words.iter().enumerate() {
                    let expected = match (
                        SERIES.iter().position(|s| s.contains(word)),
                        WORDS.get(word),
                    ) {
                        (Some(j), _) if scope != Scope::Shades => source.fields[j],
                        (_, Some(p)) if scope != Scope::Adjacent => source.panes.unwrap()[p.ch],
                        _ => *word,
                    };
                    assert_eq!(plan.after[i], expected);
                }
                let append =
                    scope != Scope::Adjacent && pane_words(&car.words).unwrap() == [None; 3];
                assert_eq!(
                    plan.after.len(),
                    car.words.len() + if append { 3 } else { 0 }
                );
                if scope != Scope::Adjacent {
                    assert_eq!(
                        pane_words(&plan.after).unwrap(),
                        source.panes.unwrap().map(Some)
                    );
                }
                let mut edited = save.clone();
                plan.apply(&mut edited, car)
                    .unwrap_or_else(|e| panic!("{name} -> {} {scope:?}: {e}", source.name));
                let decoded = Save::load(&edited.bytes()).unwrap();
                assert!(decoded.section_bytes(INV) == save.section_bytes(INV));
                assert_eq!(
                    mixer::snapshot(&decoded).unwrap().car(guid).unwrap().words,
                    plan.after
                );
                if counts[k] == 0 {
                    assert!(plan.apply(&mut edited, car).is_err());
                    assert!(edited.bytes() == decoded.bytes());
                    let mut bad = plan.clone();
                    bad.after[0] ^= 1;
                    assert!(bad.apply(&mut save.clone(), car).is_err());
                    let foreign = Set {
                        name: "Unrelated model",
                        ..source
                    };
                    assert!(Review::new(car, foreign, scope, Purchase::Keep).is_none());
                }
                counts[k] += 1;
                supported.insert(model);
            }
        }
    }
    eprintln!("Glass sets tests {counts:?} on {} models", supported.len());
    assert_eq!(supported, models);
    assert!(counts.into_iter().all(|n| n > 0));
    let valid = SERIES.map(|s| s[0]);
    assert!(positions(&valid).is_some());
    assert!(positions(&valid[..3]).is_none());
    let mut bad = valid.to_vec();
    bad.push(SERIES[0][1]);
    assert!(positions(&bad).is_none());
    bad.pop();
    bad[2] = SERIES[2][1];
    assert!(positions(&bad).is_none());
}
