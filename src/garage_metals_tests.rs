use super::*;

#[test]
fn metals_all_rim_positions() {
    let recorded: std::collections::HashSet<_> = stock::glass_sources()
        .flat_map(|(_,_,w)| w.iter().copied()).collect();

    let mut n = 0;
    let mut hits = [[0; 3]; 7];
    for (_, _, words) in stock::glass_sources() {
        let sites = mounted(words);
        for (kind, keys) in [METALS.as_slice(), SURFACES.as_slice()]
            .into_iter()
            .enumerate()
        {
            for (rim, pos) in sites[kind].iter().copied().enumerate() {
                let Some(i) = pos else { continue };
                for (id, &key) in keys.iter().enumerate() {
                    let field = if kind == 0 { "colour" } else { "type" };
                    let name = format!("cmn_respray_wheel_rim{}_{field}_{key}", rim + 1);
                    let new = game_hash(&name);
                    let mut picks = [[None; 3]; 2];
                    picks[kind][rim] = Some(key);
                    n += 1;
                    if words[i] == new {
                        if kind == 0 || id < 2 {
                            hits[5 * kind + id][rim] += 1;
                        }
                        assert!(mix(words, picks).is_err());
                    } else {
                        let mut expected = words.to_vec();
                        expected[i] = new;
                        let (got, derived) = mix(words, picks).unwrap();
                        assert_eq!(got, expected);
                        assert_eq!(derived,usize::from(!recorded.contains(&new)));
                    }
                }
            }
        }
    }
    println!("RIM {n} {hits:?}");
    assert_eq!(n,175179);
    assert_eq!(hits,[[732,698,718],[48,64,51],[5,2,2],[3,0,0],[3,0,0],[799,772,793],[19,0,0]]);
    let w = 0x8c93750a;
    let mut picks = [[None; 3]; 2];
    picks[0][0] = Some("m_gold_18k");
    assert!(mix(&[w, w], picks).is_err());
    assert!(mix(&[0xd3a5c528, w], picks).is_err());
    assert!(mix(&[0xe27a9e34], picks).is_err());
    picks[0][0] = Some("chrome_polished");
    assert!(mix(&[w], picks).is_err());
}
