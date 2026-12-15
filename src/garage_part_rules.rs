//! Recover factory options and recognize shop components before shared pools expand.
//! Only additional recognition and exceptions to native menus use the legacy policy.
use super::{Catalogue, Definition};
use serde::Deserialize;
use std::collections::{HashMap, HashSet};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Policy {
    exclusions: HashMap<u32, Vec<u32>>,
    lamp_groups: HashMap<u32, Vec<u32>>,
    recognition: Vec<u32>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Source {
    retail: Vec<u32>,
    geometry: HashMap<u32, u32>,
    livery: HashMap<u32, Template>,
    lights_roof: HashMap<u32, Template>,
    pairs: HashMap<u32, [u32; 2]>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Template {
    options: Vec<u32>,
    stock: Vec<u32>,
    nullable: bool,
}

impl Template {
    fn resolve(self, kind: usize, exclude: &[u32], extend: &[u32]) -> Option<Definition> {
        let mut options = self.options;
        if !options.windows(2).all(|p| p[0] < p[1])
            || self.stock.iter().any(|w| options.binary_search(w).is_err())
        {
            return None;
        }
        for w in exclude {
            options.remove(options.binary_search(w).ok()?);
        }
        options.extend_from_slice(extend);
        options.sort_unstable();
        if options.first().copied().unwrap_or(0) == 0 || options.windows(2).any(|p| p[0] == p[1]) {
            return None;
        }
        let mut stock = self.stock;
        stock.retain(|w| options.binary_search(w).is_ok());
        Some(Definition {
            kind,
            options,
            stock,
            nullable: self.nullable,
            livery: None,
        })
    }
}

pub(super) fn assemble(data: &mut Catalogue, native_overlap: HashMap<u32, usize>) {
    let policy: Policy = serde_json::from_str(include_str!("../assets/garage-fitments.json"))
        .expect("garage exceptions");
    let mut src: Source =
        serde_json::from_str(include_str!("../assets/garage-fitment-sources.json"))
            .expect("garage factory and shop evidence");
    let livery = data.slots.iter().position(|s| s.0 == "livery").unwrap();
    let roof = data
        .slots
        .iter()
        .position(|s| s.0 == "lights_roof")
        .unwrap();
    for (model, exclusions) in policy.exclusions {
        let base = src.livery.remove(&model).expect("native wrap options");
        let row = base
            .resolve(livery, &exclusions, &[])
            .expect("matching livery exclusions");
        data.models.get_mut(&model).unwrap().push(row);
    }
    for (model, groups) in policy.lamp_groups {
        let base = src.lights_roof.remove(&model).expect("native roof lights");
        let extra: Vec<_> = groups.iter().flat_map(|g| src.pairs[g]).collect();
        assert!(
            extra
                .iter()
                .all(|w| data.component_slots.get(w) == Some(&roof))
        );
        let row = base
            .resolve(roof, &[], &extra)
            .expect("distinct roof extensions");
        data.models.get_mut(&model).unwrap().push(row);
    }
    let mut listed = HashSet::new();
    for rows in data.models.values_mut() {
        rows.sort_unstable_by_key(|row| row.kind);
        for row in rows {
            listed.extend(row.options.iter().copied());
        }
    }
    // Geometry needs an existing channel on the owning vehicle. An unattached
    // store product may be recognized on read without adding a picker option.
    for w in src
        .retail
        .into_iter()
        .chain(src.geometry.into_iter().filter_map(|(w, owner)| {
            let kind = data.component_slots[&w];
            data.models
                .get(&owner)?
                .iter()
                .any(|r| r.kind == kind)
                .then_some(w)
        }))
    {
        if !listed.contains(&w) {
            assert!(data.loose.insert(w, data.component_slots[&w]).is_none());
        }
    }
    // The specification explicitly uses the same part on another model.
    // Recognize it on read without expanding the model-specific picker.
    for (word, owner) in super::super::shop_links::shared_components() {
        let kind = data.component_slots[&word];
        assert!(
            data.models[&owner]
                .iter()
                .any(|row| row.kind == kind && row.options.contains(&word))
        );
        assert!(data.loose.insert(word, kind).is_none());
    }
    for (w, kind) in native_overlap.into_iter().chain(
        policy
            .recognition
            .into_iter()
            .map(|w| (w, data.component_slots[&w])),
    ) {
        assert!(listed.contains(&w));
        assert_eq!(data.component_slots[&w], kind);
        assert!(data.loose.insert(w, kind).is_none());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn profile() -> Template {
        Template {
            options: vec![2, 3, 8, 9],
            stock: vec![2, 3],
            nullable: false,
        }
    }

    #[test]
    fn hidden_fitted_option_does_not_allow_removal() {
        let row = profile().resolve(1, &[2, 8], &[]).unwrap();
        assert_eq!(row.options, [3, 9]);
        assert_eq!(row.stock, [3]);
        assert!(!row.nullable);
    }

    #[test]
    fn separate_roof_group_preserves_stock() {
        let row = profile().resolve(1, &[], &[7, 1]).unwrap();
        assert_eq!(row.options, [1, 2, 3, 7, 8, 9]);
        assert_eq!(row.stock, [2, 3]);
        assert!(!row.nullable);
    }

    #[test]
    fn reject_drift_and_overlapping_groups() {
        assert!(profile().resolve(1, &[2, 2], &[]).is_none());
        assert!(profile().resolve(1, &[8, 14], &[]).is_none());
        assert!(profile().resolve(1, &[], &[9, 10]).is_none());
        assert!(profile().resolve(1, &[], &[0]).is_none());
        assert!(profile().resolve(1, &[2, 3, 8, 9], &[]).is_none());
    }
}
