//! Recover factory options and recognize shop components before shared pools expand.
//! Native roof templates use separately selected commercial lamp pairs.
use super::{Catalogue, Definition};
use serde::Deserialize;
use std::collections::{HashMap, HashSet};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Source {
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
    fn resolve(self, kind: usize, extend: &[u32]) -> Option<Definition> {
        let mut options = self.options;
        if !options.windows(2).all(|p| p[0] < p[1])
            || self.stock.iter().any(|w| options.binary_search(w).is_err())
        {
            return None;
        }
        options.extend_from_slice(extend);
        options.sort_unstable();
        if options.first().copied().unwrap_or(0) == 0 || options.windows(2).any(|p| p[0] == p[1]) {
            return None;
        }
        Some(Definition {
            kind,
            options,
            stock: self.stock,
            nullable: self.nullable,
            livery: None,
        })
    }
}

pub(super) fn assemble(data: &mut Catalogue, native_overlap: HashMap<u32, usize>) {
    let mut src: Source =
        serde_json::from_str(include_str!("../assets/garage-fitment-sources.json"))
            .expect("garage factory and shop evidence");
    let livery = data.slots.iter().position(|s| s.0 == "livery").unwrap();
    let roof = data
        .slots
        .iter()
        .position(|s| s.0 == "lights_roof")
        .unwrap();
    for (model, template) in src.livery.drain() {
        let Some(rows) = data.models.get_mut(&model) else { continue };
        if rows.iter().any(|row| row.kind == livery) {
            continue;
        }
        let row = template.resolve(livery, &[]).expect("native livery template");
        rows.push(row);
    }
    let selected: [u32; 2] = serde_json::from_str(include_str!("../assets/roof-light-pairs.json"))
        .expect("two commercial roof-light pairs");
    assert!(selected[0] < selected[1], "distinct ordered roof-light pairs");
    let manual = selected.map(|group| src.pairs[&group]);
    let extra = manual.concat();
    assert!(
        extra.iter().all(|word| data.component_slots.get(word) == Some(&roof)),
        "manual products must use the native roof-light channel"
    );
    for (model, template) in src.lights_roof.drain() {
        let Some(rows) = data.models.get_mut(&model) else {
            continue;
        };
        if rows.iter().any(|row| row.kind == roof) {
            continue;
        }
        rows.push(template.resolve(roof, &extra).expect("distinct roof extensions"));
        data.manual_roof_groups.insert(model, manual);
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
    for (w, kind) in native_overlap {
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
    fn template_preserves_stock_and_removal() {
        let row = profile().resolve(1, &[]).unwrap();
        assert_eq!(row.options, [2, 3, 8, 9]);
        assert_eq!(row.stock, [2, 3]);
        assert!(!row.nullable);
    }

    #[test]
    fn separate_roof_group_preserves_stock() {
        let row = profile().resolve(1, &[7, 1]).unwrap();
        assert_eq!(row.options, [1, 2, 3, 7, 8, 9]);
        assert_eq!(row.stock, [2, 3]);
        assert!(!row.nullable);
    }

    #[test]
    fn reject_drift_and_overlapping_groups() {
        assert!(profile().resolve(1, &[9, 10]).is_none());
        assert!(profile().resolve(1, &[0]).is_none());
        assert!(Template { options: vec![], stock: vec![], nullable: false }.resolve(1, &[]).is_none());
    }
}
