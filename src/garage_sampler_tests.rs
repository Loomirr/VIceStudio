use super::*;

fn inspect(save: &Save) -> Overview {
    let (inv, cars) = garage(save).unwrap();
    Overview::read(save, &inv, &cars).unwrap()
}

fn check(before: &[u32], after: &[u32], from: Paint, mix: Mix) {
    assert_eq!(before.len(), after.len());
    let mut count = 0;
    for (&a, &b) in before.iter().zip(after) {
        if let Some(dst) = paint::layer_slot(a)
            && let Some(src) = mix.assignments[dst]
        {
            assert_ne!(a, b);
            assert_eq!(paint::layer_slot(b), Some(dst));
            let id = from.layers.0[src as usize].unwrap();
            assert_eq!(paint::paint_key(b), paint::paint_key(id));
            if src as usize != dst {
                assert_ne!(b, id);
            }
            count += 1;
        } else {
            assert_eq!(a, b);
        }
    }
    assert_eq!(count, mix.assignments.iter().flatten().count());
}

#[test]
fn sampler_factory() {
    let mut totals = [0; 4];
    let mut cars = 0;
    for (model, _, words) in stock::glass_sources() {
        let current = Snapshot::read(words);
        let from = Paint {
            model,
            guid: 1,
            slot: 0,
            paid: [None; 3],
            samples: [1, 2].map(|f| Sample::read(words, f)),
            layers: current,
        };
        let mut edited = false;
        for src in 0..N {
            for dst in 0..N {
                let Some((new, recorded)) = translate(from, src as u8, dst) else {
                    continue;
                };
                if current.0[dst].is_none_or(|o| o == new) {
                    continue;
                }
                assert_eq!(dst % 3 == 2, src % 3 == 2);
                let mut mix = Mix::default();
                mix.assignments[dst] = Some(src as u8);
                if !recorded {
                    assert!(mix.plan(words, [None; 3], from).is_err());
                    mix.derived = true;
                }
                let result = mix.plan(words, [None; 3], from).unwrap();
                check(words, &result.words, from, mix);
                assert!(mix.plan(&result.words, [None; 3], from).is_err());
                let mut covered = from;
                covered.paid[2] = Some(GRAY);
                assert_eq!(mix.plan(words, [None; 3], covered).is_ok(), src >= 9);
                assert_eq!(mix.plan(words, covered.paid, from).is_ok(), dst >= 9);
                totals[if !recorded {
                    3
                } else if dst % 3 == 2 {
                    2
                } else if dst % 3 != src % 3 {
                    1
                } else {
                    0
                }] += 1;
                edited = true;
            }
        }
        cars += usize::from(edited);
    }
    eprintln!(
        "Sampler factory {cars} cars · same role / base↔highlight / finish / derived {totals:?}"
    );
    assert!(totals.iter().all(|&n| n > 0));
    let (m, _, w) = stock::glass_sources()
        .find(|(_, _, w)| Snapshot::read(w).0[..3].iter().all(Option::is_some))
        .unwrap();
    let from = Paint {
        model: m,
        guid: 1,
        slot: 0,
        paid: [None; 3],
        samples: [None; 2],
        layers: Snapshot::read(w),
    };
    for (src, dst) in [(0, 2), (2, 0), (2, 1), (1, 2), (255, 0)] {
        assert!(translate(from, src, dst).is_none());
    }
    assert!(Mix::default().plan(w, [None; 3], from).is_err());
}
