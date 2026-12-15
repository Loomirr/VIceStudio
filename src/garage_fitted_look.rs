//! Resolve the installed parts before looking at receipts. A purchase can
//! distinguish identical recipes, but cannot fill in missing mounted parts.
use super::*;

pub(super) struct Channel {
    pub(super) name: String,
    equivalent: Option<u32>,
    pub(super) detail: String,
    id: u32,
}

impl Channel {
    fn unavailable(name: impl Into<String>, detail: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            equivalent: None,
            detail: detail.into(),
            id: 0,
        }
    }
}

// Indexed paints can be physically indistinguishable from the ordinary
// shop color. Only offer the standard product if every possible reading
// agrees and the standard product itself is one of the exact matches.
fn shared_color(matches: &[u32]) -> Option<Channel> {
    let mut standard = matches
        .iter()
        .filter_map(|&id| shop::find(shop::BODY, id))
        .filter(|p| p.stem.is_some());
    let p = standard.next()?;
    if standard.next().is_some()
        || matches.len() < 2
        || !matches.iter().all(|&id| {
            shop::find(shop::BODY, id).is_some_and(|q| q.name == p.name && q.rgb == p.rgb)
        })
    {
        return None;
    }
    Some(Channel {
        name: p.name.into(),
        id: 0,
        equivalent: Some(p.id),
        detail: format!(
            "{} · {} matching products\nThe original purchase is unclear. You can choose the standard shop color for the same layers.",
            p.name,
            matches.len()
        ),
    })
}

fn resolve(matches: &[u32], bought: &[u32]) -> Option<u32> {
    match (matches, bought) {
        ([id], _) => Some(*id),
        (_, [id]) if matches.contains(id) => Some(*id),
        _ => None,
    }
}

pub(super) struct Fitted(pub(super) [Channel; 3]);

impl Fitted {
    pub(super) fn read(car: &Vehicle) -> Self {
        Self::from_parts(&car.words, &car.appearance)
    }

    pub(super) fn from_parts(words: &[u32], items: &BTreeMap<&'static str, Vec<u32>>) -> Self {
        Self(std::array::from_fn(|i| {
            let bought = items.get(KEYS[i]).map_or(&[][..], Vec::as_slice);
            let field = [1, 2, 0][i];
            if i != 2 && items.get(shop::BASIC).is_some_and(|v| !v.is_empty()) {
                return Channel::unavailable(
                    "Basic coat",
                    "A basic spray is on record. Its underlying paint is excluded from look codes.",
                );
            }
            let layout = match group(words, field) {
                Ok(g) => g,
                Err(e) => return Channel::unavailable("Unresolved", e),
            };
            let (id, evidence) = if let Some(product) = layout.direct {
                (product.id, "Direct match")
            } else if i == 2 {
                let Some((id, recorded)) = tint::fitted_film(words) else {
                    return Channel::unavailable(
                        tint::fitted_shades(words).unwrap_or_else(|| "Custom glass".to_owned()),
                        format!(
                            "{}\nCopy individual shades in Window tint → Mix panes.",
                            tint::mounted_summary(words)
                                .unwrap_or_else(|| "No matching film.".into())
                        ),
                    );
                };
                (
                    id,
                    if recorded {
                        "Matched film"
                    } else {
                        "Derived film"
                    },
                )
            } else {
                let matches = links::matches(words, field).unwrap_or_default();
                let Some(id) = resolve(matches, bought) else {
                    if i == 0
                        && let Some(shared) = shared_color(matches)
                    {
                        return shared;
                    }
                    if !matches.is_empty() {
                        return Channel::unavailable(
                            "Shared recipe",
                            "Several products match these layers. No single matching purchase was found.",
                        );
                    }
                    if let Some(summary) = paint::mounted_summary(words, i == 1) {
                        let short = if summary.contains(" / ") {
                            if i == 0 {
                                "Mixed colors"
                            } else {
                                "Mixed finishes"
                            }
                        } else {
                            summary.split("   ·   ").next().unwrap_or("Custom layers")
                        };
                        return Channel::unavailable(
                            short,
                            format!("{summary}\nCustom layers. No unique shop product."),
                        );
                    }
                    return Channel::unavailable("Custom layers", "No matching shop recipe.");
                };
                let evidence = match shop_sample(id, field) {
                    Ok((_, true)) => "Matched layers",
                    Ok((_, false)) => "Derived layers",
                    Err(_) => return Channel::unavailable("Unresolved", "Recipe unavailable."),
                };
                (id, evidence)
            };
            let Some(p) = shop::find(KEYS[i], id) else {
                return Channel::unavailable("Unresolved", "Unknown catalog entry.");
            };
            let receipt = match bought {
                [] => "No purchase recorded",
                [value] if *value == id => "Purchase matches",
                [_] => "Purchase differs from fitted parts",
                _ => "Multiple purchases recorded",
            };
            Channel {
                name: p.name.into(),
                equivalent: None,
                id,
                detail: format!("{} · {evidence}\n{receipt}", p.name),
            }
        }))
    }

    pub(super) fn copyable(&self, include: [bool; 3]) -> Look {
        let mut result = self.selection(include);
        if include[0]
            && let Some(id) = self.0[0].equivalent
        {
            result.0[0] = id;
        }
        result
    }

    pub(super) fn selection(&self, include: [bool; 3]) -> Look {
        Look(std::array::from_fn(|i| {
            if include[i] { self.0[i].id } else { 0 }
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn fitted_shared_color_only_offers_an_explicit_standard_equivalent() {
        let mut count = 0;
        let mut recipes = std::collections::BTreeSet::new();
        for p in shop::products().iter().filter(|p| p.slot == shop::BODY) {
            let Sample::Body(mut words) = shop_sample(p.id, 1).unwrap().0 else {
                panic!("missing color")
            };
            words.reverse();
            let ids = links::matches(&words, 1).unwrap();
            if ids.len() < 2 {
                continue;
            }
            let unknown = Fitted::from_parts(&words, &BTreeMap::new());
            assert_eq!(unknown.0[0].name, p.name);
            assert_eq!(unknown.selection([true; 3]), Look::default());
            assert_eq!(unknown.copyable([false, true, true]), Look::default());
            let pick = unknown.copyable([true, false, false]);
            let standard = pick.product(0).unwrap();
            assert!(standard.stem.is_some());
            assert_eq!(standard.name, p.name);
            assert_eq!(
                shop_sample(p.id, 1).unwrap().0,
                shop_sample(standard.id, 1).unwrap().0
            );
            assert_eq!(Look::decode(&pick.encode()).unwrap(), pick);
            let paid = Fitted::from_parts(&words, &BTreeMap::from([(shop::BODY, vec![p.id])]));
            assert_eq!(paid.selection([true; 3]).0[0], p.id);
            assert_eq!(paid.copyable([true; 3]).0[0], p.id);
            recipes.insert(standard.id);
            count += 1;
        }
        assert_eq!((count, recipes.len()), (127, 63));
        assert!(shared_color(&[0, PRESETS[0].1.0[0]]).is_none());
    }
    #[test]
    fn fitted_custom_glass_uses_saved_fields_without_a_shop_claim() {
        let mut glass = [
            "cmn_window_tint1_black_00",
            "cmn_window_tint3_cyan_50",
            "cmn_window_tint2_black_20",
        ]
        .map(game_hash);
        let custom = Fitted::from_parts(&glass, &BTreeMap::new());
        assert_eq!(custom.0[2].name, "20% / Cyan / 0%");
        assert_eq!(custom.copyable([true; 3]), Look::default());
        glass[1] = game_hash("cmn_window_tint3_black_50");
        assert_eq!(
            Fitted::from_parts(&glass, &BTreeMap::new()).0[2].name,
            "20% / 50% / 0%"
        );
    }

    #[test]
    fn fitted_cannot_infer_from_receipts_alone() {
        assert_eq!(resolve(&[], &[42]), None);
        assert_eq!(resolve(&[31, 42], &[]), None);
        assert_eq!(resolve(&[31, 42], &[42, 31]), None);
        assert_eq!(resolve(&[31, 42], &[42]), Some(42));
        assert_eq!(resolve(&[31], &[42]), Some(31));
        let look = PRESETS[0].1;
        let mut receipts = BTreeMap::from(std::array::from_fn::<_, 3, _>(|i| {
            (KEYS[i], vec![look.0[i]])
        }));
        let mut words = [0, 1, 2].map(|i| look.product(i).unwrap().model).to_vec();
        let read = |w: &[u32], r: &BTreeMap<_, _>| Fitted::from_parts(w, r).selection([true; 3]);
        assert_eq!(read(&[], &receipts), Look::default());
        assert_eq!(read(&words, &receipts), look);
        words.push(words[2]);
        assert_eq!(read(&words, &receipts), Look([look.0[0], look.0[1], 0]));
        words.pop();
        receipts.insert(shop::BASIC, vec![1]);
        assert_eq!(read(&words, &receipts), Look([0, 0, look.0[2]]));
    }
}
