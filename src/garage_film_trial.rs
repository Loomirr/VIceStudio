//! Compact film experiments for factory road vehicles, including resprays.
//! Compendium class is a UI scope, never evidence of a working tint.
use super::*;

#[derive(Clone, PartialEq, Eq, Debug)]
pub(super) enum Match {
    Factory,
    Repainted,
    Customized(Vec<&'static str>),
}

type NativeLayout = (u32, u32, &'static [u32]);

fn native_layouts(model: u32) -> &'static [NativeLayout] {
    static NATIVE: LazyLock<HashMap<u32, Vec<NativeLayout>>> = LazyLock::new(|| {
        let mut layouts = HashMap::<u32, Vec<NativeLayout>>::new();
        for (model, spec, configuration, words) in stock::native_trial_layouts() {
            if road_vehicle(model) {
                layouts.entry(model).or_default().push((spec, configuration, words));
            }
        }
        for rows in layouts.values_mut() {
            rows.sort_unstable_by_key(|&(spec, configuration, _)| (spec, configuration));
        }
        layouts
    });
    NATIVE.get(&model).map_or(&[], Vec::as_slice)
}

pub(super) fn basis(model: u32, words: &[u32]) -> Option<Match> {
    if !blank(words) { return None; }
    let rows = native_layouts(model);
    if !rows.iter().all(|&(_, _, base)| blank(base)) { return None; }
    if rows.iter().any(|&(_, _, base)| blank(base) && (base == words
        || base.iter().copied().filter(|word| !is_fixed_plate_id(*word)).eq(words.iter().copied()))) {
        return Some(Match::Factory);
    }
    if rows.iter().any(|&(_, _, base)| manufacturer::same_except_respray(base, words)) {
        return Some(Match::Repainted);
    }
    rows.iter().find_map(|&(_, _, base)| {
        let verified = body::replay::compare(model, base, words)?;
        manufacturer::same_except_respray(&verified.reference, &words[..verified.core_len])
            .then_some(Match::Customized(verified.labels))
    })
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(in crate::garage::equipment::tint) enum Reviewed {
    Exact,
    Native { spec: u32, configuration: u32 },
}

pub(in crate::garage::equipment::tint) fn reviewed_basis(model: u32, words: &[u32]) -> Option<Reviewed> {
    // Two tiers can have different IDs but occupy the same upgrade slot.
    for def in body::definitions(model) {
        if UPGRADES.iter().any(|entry| entry.1 == def.suffix())
            && words.iter().filter(|id| def.options.contains(id)).nth(1).is_some() {
            return None;
        }
    }
    if basis(model, words).is_some() { return Some(Reviewed::Exact); }
    let mut unique = HashSet::new();
    if !blank(words) || words.iter().any(|&word| !stock::native_trial_word(word) || !unique.insert(word)) {
        return None;
    }
    let rows = native_layouts(model);
    let &(spec, configuration, _) = rows.iter().find(|&&(spec, configuration, candidate)| blank(candidate)
        && rows.iter().filter(|&&(owner, key, _)| owner == spec && key == configuration).count() == 1)?;
    Some(Reviewed::Native { spec, configuration })
}

fn road_vehicle(model: u32) -> bool {
    matches!(crate::vehicle_compendium::vehicle_class(model), Some("Coupes" | "Sports" | "Supercars"
        | "Muscle Cars" | "Sedans" | "SUVs" | "Vans" | "Trucks" | "Pickups" | "Emergency"))
}

fn blank(parts: &[u32]) -> bool {
    (1..65535).contains(&parts.len()) && direct(parts).is_none() && indices(parts) == Ok([None; 5])
        && !parts.iter().any(|word| RELATED.contains(word) || *word == 0x59ac1fd7)
}

pub(super) fn plan_trial(
    words: &[u32],
    model: u32,
    old: Option<u32>,
    choice: Choice,
) -> Result<Plan, String> {
    let factory = |packed: &[u32]| stock::model_appearance(model).iter().map(|row| row.2)
        .chain(stock::native_trial_layouts().filter(|row| row.0 == model).map(|row| row.3))
        .any(|base|
        base == packed || base.iter().copied().filter(|&id| !is_fixed_plate_id(id)).eq(packed.iter().copied()));
    let mut next = words.to_vec();
    let item = match choice {
        Choice::Trial(id) => {
            reviewed_basis(model, words).ok_or(LAYOUT)?;
            if old.is_some_and(|x| x != id) {
                return Err("Fit the current purchase first.".into());
            }
            let film = product(id)?;
            next.push(film.model);
            if factory(&next) || direct(&next).map(|p| p.id) != Some(id)
                || paint_context(&next).as_deref() != Some(words)
            {
                return Err(LAYOUT.into());
            }
            Some(id)
        }
        Choice::RemoveTrial => {
            if factory(words) { return Err(LAYOUT.into()); }
            let film = direct(words).ok_or(LAYOUT)?;
            let at = words.iter().position(|&w| w == film.model).ok_or(LAYOUT)?;
            next.remove(at);
            // A film starts at the end. Only recognized later additions can
            // follow it. Validate both the prefix and the entire remaining car.
            if old.is_some_and(|x| x != film.id)
                || !verified_trial_tail(model, &next, at)
                || reviewed_basis(model, &next).is_none()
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

pub(in crate::garage::equipment::tint) fn verified_trial_tail(model: u32, words: &[u32], site: usize) -> bool {
    if site == words.len() { return true; }
    let Some(prefix) = words.get(..site) else { return false };
    if prefix.is_empty() { return false; }
    if basis(model, prefix).is_some() && basis(model, words).is_some() { return true; }
    body::replay::compare(model, prefix, words).is_some_and(|compared| {
        compared.core_len == site && compared.reference == prefix
    })
}
