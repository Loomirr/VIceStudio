use super::*;

#[test]
fn paint_links_require_exact_roles() {
    let empty = [None; 3];
    let mut total = [0; 2];
    let mut aliases = [0; 2];
    for i in 0..2 {
        for p in shop::products().iter().filter(|p| p.slot == SLOTS[i]) {
            let mut next = empty;
            next[i] = Some(p.id);
            let mut expanded = match shop_sample(p.id, i + 1).unwrap().0 {
                Sample::Body(values) => values.to_vec(),
                Sample::Finish(values) => values.to_vec(),
                Sample::Direct(id) => vec![id],
                _ => unreachable!(),
            };
            expanded.reverse();
            for words in [&expanded[..], &[p.model][..]] {
                let ids = links::matches(words, i + 1)
                    .unwrap_or_else(|| panic!("unrecognized {}", p.name));
                assert!(ids.contains(&p.id));
                let planned = plan(words, 0, empty, Choice::Links(next)).unwrap();
                assert_eq!(planned.words, words);
                assert!(plan(words, 0, next, Choice::Links(next)).is_err());
                assert!(plan(&words[..words.len() - 1], 0, empty, Choice::Links(next)).is_err());
                let mut duplicate = words.to_vec();
                duplicate.push(words[0]);
                assert!(links::matches(&duplicate, i + 1).is_none());
            }
            if links::matches(&expanded, i + 1).unwrap().len() > 1 {
                aliases[i] += 1;
            }
            total[i] += 1;
        }
    }
    assert_eq!(total, [314, 40]);
    let mut layouts = [0; 3];
    for (_, _, words) in stock::glass_sources() {
        layouts[0] += 1;
        for field in 1..=2 {
            if let Some(ids) = links::matches(words, field) {
                layouts[field] += 1;
                for id in ids {
                    let mut next = empty;
                    next[field - 1] = Some(*id);
                    assert_eq!(
                        plan(words, 0, empty, Choice::Links(next)).unwrap().words,
                        words
                    );
                }
            }
        }
    }
    println!(
        "Paint links products {total:?}, shared expanded recipes {aliases:?}, layouts total/color/finish {layouts:?}"
    );
}

#[test]
fn paint_links_dont_guess_highlights_or_expose_hidden_purchases() {
    let a = 0xb03a50ba;
    let b = 0xc72f2bb7;
    let Sample::Body(mut parts) = shop_sample(a, 1).unwrap().0 else {
        panic!()
    };
    let Sample::Body(other) = shop_sample(b, 1).unwrap().0 else {
        panic!()
    };
    let highlight = |w: &u32| paint::body_site(*w, false) == Some(1);
    parts[parts.iter().position(highlight).unwrap()] = other.into_iter().find(highlight).unwrap();
    assert_eq!(links::matches(&parts, 1), Some(&[][..]));
    let color = [Some(a), None, None];
    let empty = [None; 3];
    assert!(plan(&parts, 0, empty, Choice::Links(color)).is_err());
    assert!(plan(&parts, 0, color, Choice::Links(empty)).is_ok());
    let mut words = parts.to_vec();
    words.push(shop::find(shop::FINISH, 0x6bf3ff46).unwrap().model);
    let basic = [Some(a), None, Some(GRAY)];
    assert!(plan(&words, 0, basic, Choice::Links(color)).is_ok());
    assert!(plan(&words, 0, basic, Choice::Links(empty)).is_ok());
    assert!(plan(&words, 0, color, Choice::Links(basic)).is_err());
    assert!(plan(&words, 0, basic, Choice::Links([Some(b), None, None])).is_err());
    assert!(plan(&parts, 0, basic, Choice::Links(color)).is_err());
}

fn snapshot(save: &Save) -> Overview {
    let (inv, cars) = garage(save).unwrap();
    Overview::read(save, &inv, &cars).unwrap()
}
