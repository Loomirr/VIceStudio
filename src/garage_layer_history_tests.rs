use super::*;

fn inspect(save: &Save) -> Overview {
    let (inv, cars) = garage(save).unwrap();
    Overview::read(save, &inv, &cars).unwrap()
}

#[test]
fn layer_history_factory_checks() {
    let donors: Vec<_> = stock::glass_sources()
        .map(|(model, _, w)| {
            let mut reversed = w.to_vec();
            reversed.reverse();
            (
                w,
                Paint {
                    model,
                    slot: 0,
                    guid: 1,
                    paid: [None; 3],
                    samples: [1, 2].map(|f| Sample::read(&reversed, f)),
                    layers: Snapshot::read(&reversed),
                },
            )
        })
        .collect();
    let mut count = 0;
    let mut tested = 0;
    let mut extra = 0;
    for &(w, current) in &donors {
        let mut seen = 0;
        for &(_, source) in &donors {
            let available = current.layers.available(source.layers, false) & !seen;
            if available == 0 {
                continue;
            }
            for i in 0..N {
                let mask = 1 << i;
                if available & mask == 0 {
                    continue;
                }
                let next = plan(w, [None; 3], source, mask).unwrap();
                let changed: Vec<_> = w
                    .iter()
                    .copied()
                    .zip(next.words.iter().copied())
                    .filter(|(a, b)| a != b)
                    .collect();
                assert_eq!(
                    changed,
                    vec![(current.layers.0[i].unwrap(), source.layers.0[i].unwrap())]
                );
                assert!(plan(&next.words, [None; 3], source, mask).is_err());
                let mut duplicate = w.to_vec();
                duplicate.push(changed[0].0);
                assert!(plan(&duplicate, [None; 3], source, mask).is_err());
                let mut absent = source;
                absent.layers.0[i] = None;
                assert!(plan(w, [None; 3], absent, mask).is_err());
                assert_eq!(
                    plan(w, [None, None, Some(GRAY)], source, mask).is_ok(),
                    i >= 9
                );
                if i >= 9 {
                    extra += 1;
                }
                count += 1;
            }
            seen |= available;
            if seen.count_ones() as usize == current.layers.0.iter().flatten().count() {
                break;
            }
        }
        tested += usize::from(seen != 0);
    }
    eprintln!(
        "Layer history factory {tested}/{} · {count} individual changes including {extra} beyond Paint 3",
        donors.len()
    );
    assert!(tested > 0 && count > 0);
}
