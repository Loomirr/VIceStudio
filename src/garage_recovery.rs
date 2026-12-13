//! Explicit experimental staging for sparse and special-edition record layouts.
//! Append known components. An unidentified word is never consumed as a part ID.
use super::*;

pub(super) struct LayoutChange {
    replacement: Vec<u32>,
    pub title: &'static str,
    pub evidence: &'static str,
}

impl LayoutChange {
    pub fn apply(&self, words: &[u32], field: usize) -> Result<Vec<u32>, String> {
        if field != 0 { return Err(LAYOUT.into()); }
        let mut next = words.to_vec();
        next.extend_from_slice(&self.replacement);
        if !next.starts_with(words) || next == words || next.len() > 65535 {
            return Err(LAYOUT.into());
        }
        let after = group(&next, field)?;
        if after.direct.is_some() || !(words.len()..next.len()).all(|i| after.sites.contains(&i)) {
            return Err("The rebuilt channels could not be verified.".into());
        }
        Ok(next)
    }

    pub fn summary(&self) -> String {
        tint::mounted_summary(&self.replacement).unwrap_or_default()
    }
}

pub(super) fn unlinked(car: &Vehicle, field: usize) -> bool {
    car.appearance.get(FIELDS[field]).is_some_and(Vec::is_empty)
        && (field == 0 || car.appearance.get(shop::BASIC).is_some_and(Vec::is_empty))
}

pub(super) fn layout(words: &[u32], model: u32, field: usize) -> Option<LayoutChange> {
    if group(words, field).is_ok()
        || words
            .iter()
            .any(|&w| shop::mounted_product(w).is_some_and(|p| p.slot == FIELDS[field]))
    {
        return None;
    }
    match field {
        0 => {
            // Require no panes and no conflicting auxiliary pair. When one
            // recognized neutral auxiliary exists, add only the panes.
            if !tint::group_sites(words).ok()?.is_empty()
                || group(words, 1).is_err()
                || group(words, 2).is_err()
            {
                return None;
            }
            let police = tint::police_glass(words);
            let replacement = model_channels(words, model, 0)?;
            if !matches!(replacement.len(), 3 | 5) || replacement.iter().any(|w| words.contains(w))
            {
                return None;
            }
            let panes_only = replacement.len() == 3;
            Some(LayoutChange {
                replacement,
                title: "Add factory glass",
                evidence: if police {
                    "Adds three panes from the same model. Keeps the four existing police settings. Visibility needs a console test."
                } else if panes_only {
                    "Adds three panes from this model’s standard build and keeps any separate glass settings. Unidentified glass may override the new panes."
                } else {
                    "Adds three panes and their paired settings from this model’s standard build. All existing parts stay in place. Unidentified glass may override these settings."
                },
            })
        }
        _ => None,
    }
}
