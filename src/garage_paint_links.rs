//! Reverse lookup of all mounted paint roles, independent of vector order.
//! Never use the display name or approximate RGB to infer a purchase.
use super::*;

fn key(sample: Sample) -> Vec<u32> {
    let mut result = match sample {
        Sample::Direct(id) => vec![id],
        Sample::Body(values) => values.to_vec(),
        Sample::Finish(values) => values.to_vec(),
        Sample::Panes(_) => unreachable!("paint groups only"),
    };
    // IDs encode both channel and role. Sample::read rejects duplicate,
    // incomplete and overlapping groups before we sort.
    result.sort_unstable();
    result
}

pub(super) fn matches(words: &[u32], field: usize) -> Option<&'static [u32]> {
    type Recipes = [BTreeMap<Vec<u32>, Vec<u32>>; 2];
    static INDEX: LazyLock<Recipes> = LazyLock::new(|| {
        let mut tables = Recipes::default();
        for (i, table) in tables.iter_mut().enumerate() {
            for p in shop::products().iter().filter(|p| p.slot == SLOTS[i]) {
                // A direct product has its own model ID even when the same
                // item can also be expressed as a set of mounted layers.
                table.entry(vec![p.model]).or_default().push(p.id);
                if let Ok((sample, _)) = shop_sample(p.id, i + 1)
                    && !sample.is_direct()
                {
                    table.entry(key(sample)).or_default().push(p.id);
                }
            }
        }
        tables
    });
    let table = INDEX.get(field.checked_sub(1)?)?;
    let parts = key(Sample::read(words, field)?);
    Some(table.get(&parts).map_or(&[], Vec::as_slice))
}

pub(super) fn plan_links(
    words: &[u32],
    old: Purchases,
    next: Purchases,
) -> Result<Refinish, String> {
    if old == next {
        return Err(FITTED.into());
    }
    if next[2].is_some() {
        return Err(
            "Remove the Pay ’n’ Spray coat before changing its underlying purchases.".into(),
        );
    }
    if old[2].is_some() && next != [None; 3] && next[..2] != old[..2] {
        return Err("Review the underlying paint after clearing the basic coat.".into());
    }
    for i in 0..3 {
        if old[i].is_some_and(|id| shop::find(SLOTS[i], id).is_none()) {
            return Err("Unrecognized paint purchase.".into());
        }
    }
    for i in 0..2 {
        if old[i] == next[i] && old[2].is_none() {
            continue;
        }
        let candidates =
            matches(words, i + 1).ok_or("Incomplete or overlapping body paint layers.")?;
        if let Some(id) = next[i]
            && old[i] != Some(id)
            && !candidates.contains(&id)
        {
            return Err("That purchase does not match every fitted layer.".into());
        }
    }
    Ok(Refinish {
        words: words.to_vec(),
        purchases: next,
    })
}
