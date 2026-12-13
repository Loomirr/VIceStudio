//! Recognize the effects of the existing garage writers for film eligibility.
//! The replay is an in-memory comparison, never a source of replacement parts.
use super::*;

pub(in crate::garage) struct Compared {
    pub reference: Vec<u32>,
    pub core_len: usize,
    pub labels: Vec<&'static str>,
}

fn changed_slot(def: &Definition, ids: &HashSet<u32>) -> Option<Option<u32>> {
    let mut matches = ids.iter().copied().filter(|&w| def.accepts_saved(w));
    let first = matches.next();
    matches.next().is_none().then_some(first)
}

// Optional additions are appended by edit(), so they may not displace
// an opaque factory word. Replacements must remain at the original site.
pub(in crate::garage) fn compare(model: u32, base: &[u32], actual: &[u32]) -> Option<Compared> {
    let factory: HashSet<_> = base.iter().copied().collect();
    let mounted: HashSet<_> = actual.iter().copied().collect();
    let removed: HashSet<_> = factory.difference(&mounted).copied().collect();
    let added: HashSet<_> = mounted.difference(&factory).copied().collect();
    let mut edits = HashMap::new();
    let mut tail = HashSet::new();
    let mut used = HashSet::new();
    let mut labels = Vec::new();
    // Record::install appends to an empty slot. A performance change
    // that displaced a model-specific tier instead uses its original site.
    let mut body_added = added.clone();
    for (label, suffix, _, word) in UPGRADES {
        if !added.contains(&word) {
            continue;
        }
        if let Some(d) = definitions(model)
            .iter()
            .find(|d| d.suffix() == suffix && d.accepts_saved(word))
        {
            if factory.intersection(&mounted).any(|&w| d.accepts_saved(w)) {
                return None;
            }
            if removed.iter().any(|&w| d.accepts_saved(w)) {
                continue;
            }
        }
        if body_added.remove(&word) {
            tail.insert(word);
            labels.push(label);
        }
    }
    let mut swap = |old: u32, new: Option<u32>| -> Option<()> {
        if base.iter().filter(|&&w| w == old).count() != 1
            || !removed.contains(&old)
            || edits.insert(old, new).is_some()
        {
            return None;
        }
        if let Some(id) = new
            && (!added.contains(&id)
                || !used.insert(id)
                || actual.iter().filter(|&&w| w == id).count() != 1)
        {
            return None;
        }
        Some(())
    };
    for def in definitions(model) {
        let old = changed_slot(def, &removed)?;
        let new = changed_slot(def, &body_added)?;
        if old.is_none() && new.is_none() {
            continue;
        }
        if factory
            .intersection(&mounted)
            .any(|&w| def.accepts_saved(w))
        {
            return None;
        }
        if let Some(id) = new
            && !(def.options.contains(&id)
                || (def.wraps() && catalogue().shared_wraps.binary_search(&id).is_ok())
                || (old.is_some()
                    && ((def.stitching() && stitching::tone(id).is_some())
                        || (def.material() && def.shared_finishes().contains(&id)))))
        {
            return None;
        }
        match (old, new) {
            (Some(a), Some(b)) => {
                swap(a, Some(b))?;
                if def.suffix() == "seats" {
                    let partners = &catalogue().partners;
                    swap(*partners.get(&a)?, Some(*partners.get(&b)?))?;
                }
            }
            (Some(a), None) if def.nullable && !def.fitting() => swap(a, None)?,
            (None, Some(b)) if !def.fitting() && !def.packed_surface() && tail.insert(b) => {}
            _ => return None,
        }
        labels.push(def.label());
    }
    if removed.iter().any(|&w| is_fixed_plate_id(w)) {
        if mounted.iter().any(|&w| is_fixed_plate_id(w)) {
            return None;
        }
        for &word in removed.iter().filter(|&&w| is_fixed_plate_id(w)) {
            swap(word, None)?;
        }
        labels.push("Plate");
    }
    if labels.is_empty() || !tail.is_disjoint(&used) {
        return None;
    }
    let core_len = actual.len().checked_sub(tail.len())?;
    if actual[core_len..].iter().copied().collect::<HashSet<_>>() != tail
        || actual[..core_len].iter().any(|w| tail.contains(w))
    {
        return None;
    }
    let reference = base
        .iter()
        .filter_map(|w| edits.get(w).copied().unwrap_or(Some(*w)))
        .collect();
    Some(Compared {
        reference,
        core_len,
        labels,
    })
}
