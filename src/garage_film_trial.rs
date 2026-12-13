//! Compact film experiments for factory road vehicles, including resprays.
//! Compendium class is a UI scope, never evidence of a working tint.
use super::*;

#[derive(Clone, PartialEq, Eq, Debug)]
pub(super) enum Match {
    Factory,
    Repainted,
    Customized(Vec<&'static str>),
}

pub(super) fn basis(model: u32, words: &[u32]) -> Option<Match> {
    static BLANK: LazyLock<HashMap<u32, Vec<(&'static str, &'static [u32])>>> =
        LazyLock::new(|| {
            let mut by_model = HashMap::<_, Vec<_>>::new();
            for (m, title, parts) in stock::glass_sources() {
                if matches!(
                    crate::vehicle_compendium::vehicle_class(m),
                    Some(
                        "Coupes"
                            | "Sports"
                            | "Supercars"
                            | "Muscle Cars"
                            | "Sedans"
                            | "SUVs"
                            | "Vans"
                            | "Trucks"
                            | "Pickups"
                            | "Emergency"
                    )
                ) {
                    by_model.entry(m).or_default().push((title, parts));
                }
            }
            // A complete, partial or compact example on any variant takes precedence.
            by_model.retain(|_, rows| {
                rows.iter().all(|(_, parts)| {
                    !parts.is_empty()
                        && parts.len() < 65535
                        && direct(parts).is_none()
                        && indices(parts) == Ok([None; 5])
                        && !parts
                            .iter()
                            .any(|w| RELATED.contains(w) || *w == 0x59ac1fd7)
                })
            });
            by_model
        });
    let rows = BLANK.get(&model)?;
    if words.len() >= 65535 || direct(words).is_some() || indices(words) != Ok([None; 5]) {
        return None;
    }
    if rows.iter().any(|(_, base)| *base == words) {
        return Some(Match::Factory);
    }
    if rows
        .iter()
        .any(|(_, base)| manufacturer::same_except_respray(base, words))
    {
        return Some(Match::Repainted);
    }
    rows.iter().find_map(|(_, base)| {
        let verified = body::replay::compare(model, base, words)?;
        manufacturer::same_except_respray(&verified.reference, &words[..verified.core_len])
            .then_some(Match::Customized(verified.labels))
    })
}

pub(super) fn plan_trial(
    words: &[u32],
    model: u32,
    old: Option<u32>,
    choice: Choice,
) -> Result<Plan, String> {
    let mut next = words.to_vec();
    let item = match choice {
        Choice::Trial(id) => {
            basis(model, words).ok_or(LAYOUT)?;
            if old.is_some_and(|x| x != id) {
                return Err("Fit the current purchase first.".into());
            }
            let film = product(id)?;
            next.push(film.model);
            if direct(&next).map(|p| p.id) != Some(id)
                || paint_context(&next).as_deref() != Some(words)
            {
                return Err(LAYOUT.into());
            }
            Some(id)
        }
        Choice::RemoveTrial => {
            let film = direct(words).ok_or(LAYOUT)?;
            let at = words.iter().position(|&w| w == film.model).ok_or(LAYOUT)?;
            next.remove(at);
            // A film starts at the end. Only recognized later additions can
            // follow it. Validate both the prefix and the entire remaining car.
            if old.is_some_and(|x| x != film.id)
                || (at < next.len() && basis(model, &next[..at]).is_none())
                || basis(model, &next).is_none()
                || paint_context(words) != Some(next.clone())
            {
                return Err(LAYOUT.into());
            }
            None
        }
        _ => return Err(LAYOUT.into()),
    };
    Ok(Plan {
        words: next,
        item,
        old,
        compact: item.is_some(),
        conversion: true,
    })
}
