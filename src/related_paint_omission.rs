//! Optional typed omission evidence for the related paint layout comparison.
use super::*;

/// `donor_nonpaint` excludes fixed plates, all paint channels, and trim layers.
/// Only a word absent from the receiving native words can qualify. A native
/// receiving configuration must omit its typed role while retaining the roles
/// for every other unsupported donor word. Multiple candidates need review.
pub(in crate::garage) fn related_paint_omission(model: u32, donor_nonpaint: &[u32]) -> Option<u32> {
    let (menu, backing) = draft_bridge::backing().ok()?;
    let receiving = backing.models.get(&model)?;
    let slots = |word| {
        let first = menu.typed_parts.partition_point(|&(id, _)| id < word);
        let last = menu.typed_parts.partition_point(|&(id, _)| id <= word);
        &menu.typed_parts[first..last]
    };
    let mut unsupported = Vec::new();
    let mut roles = HashSet::new();
    for &word in donor_nonpaint {
        if receiving.installed_words.contains(&word) {
            continue;
        }
        let [(_, role)] = slots(word) else {
            return None;
        };
        if !roles.insert(*role) {
            return None;
        }
        unsupported.push((word, *role));
    }
    let configurations = &menu
        .models
        .iter()
        .find(|row| row.model == model)?
        .configurations;
    let mut witnessed = HashSet::new();
    for &(spec, config) in configurations {
        let row = backing.configurations.get(&(model, spec, config))?;
        let mut possible = HashSet::new();
        let mut certain = HashSet::new();
        for &word in &row.ordered_words {
            let typed = slots(word);
            possible.extend(typed.iter().map(|&(_, role)| role));
            if let [(_, role)] = typed {
                certain.insert(*role);
            }
        }
        for &(word, role) in &unsupported {
            if !possible.contains(&role)
                && roles
                    .iter()
                    .all(|other| *other == role || certain.contains(other))
            {
                witnessed.insert(word);
            }
        }
    }
    (witnessed.len() == 1).then(|| witnessed.into_iter().next().unwrap())
}
