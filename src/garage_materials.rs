//! Per-slot material IDs. A bumper and a mirror never use each other's ID,
//! even when the two finishes have the same name.
use super::*;
use crate::respray_catalog::extend;
use crate::studio_ui::{AMBER, BG, EDGE, ICE, MUTED, PINK, WHITE, display};
#[path = "garage_material_browser.rs"]
mod browser;
#[path = "garage_surfaces.rs"]
mod surfaces;
pub(in crate::garage) use browser::Browser;

const FRAME: &str = "respray_chs_frame";
const SECOND: &str = "respray_ext_trim2";
const BRAKE: &str = "respray_wheel_brake_caliper";
const ROOF: &str = "respray_ext_roof";
const UNRESOLVED: u32 = 0xb0390d60;
const EXTRA: &[(&str, &str)] = &[
    ("paint1", "Body paint 1"),
    ("paint2", "Body paint 2"),
    ("paint3", "Body paint 3"),
    ("metal_aluminium", "Aluminum"),
    ("metal_stainless", "Stainless Steel"),
    ("metal_steel", "Plain Steel"),
    ("metal_chrome", "Chrome"),
    ("metal_painted_black", "Black Painted Metal"),
    ("metal_painted_red", "Red Painted Metal"),
    ("metal_painted_white", "White Painted Metal"),
    ("metal_chrome_satin", "Satin Chrome"),
    ("plastic_shiny_black", "Shiny Black Plastic"),
    ("plastic_black", "Black Plastic"),
    ("carbon_matte", "Twill Weave Matte Carbon"),
    ("carbon_glossy", "Twill Weave Gloss Carbon"),
    ("metal_cast_black", "Cast Black"),
    ("paint_satin_black", "Satin Black"),
];
pub(super) fn resolve(data: &mut Catalogue) {
    let mut names: Vec<_> = EXTRA
        .iter()
        .map(|(k, v)| (k.to_string(), v.to_string()))
        .collect();
    for shade in [
        "Black", "Red", "Blue", "Purple", "Pink", "Green", "Lime", "Yellow", "Orange",
    ] {
        names.push((
            format!("metal_anodized_{}", shade.to_lowercase()),
            format!("Anodized {shade}"),
        ));
    }
    for k in [12, 18, 22, 24] {
        names.push((format!("metal_gold_{k}k"), format!("{k}K Gold")));
    }
    let recipes: HashSet<_> = stock::glass_sources()
        .flat_map(|(_, _, words)| words.iter().copied())
        .collect();
    for (suffix, label) in [(FRAME, "Chassis finish"), (SECOND, "Secondary trim finish")] {
        data.slots.push((suffix.into(), label.into()));
    }
    for (kind, (s, _)) in data.slots.iter().enumerate() {
        let slot = s.as_str();
        if !slot.starts_with("respray_") || slot == "respray_int_stitching" {
            continue;
        }
        for (stem, label) in &names {
            let stem = if slot == BRAKE && matches!(stem.as_str(), "paint1" | "paint2" | "paint3") {
                format!("painted_{stem}")
            } else {
                stem.clone()
            };
            let prefix = if slot == BRAKE {
                "respray_brake_caliper"
            } else {
                slot
            };
            let name = format!("cmn_{prefix}_{stem}");
            // Roof tokens share a pair of independently recovered prefix states.
            // These reproduce paint1 and shiny plastic in the existing catalogue.
            let (id, item) = if slot == ROOF {
                (extend(0x98de1ad6, &stem), extend(0x87da8e84, &stem))
            } else {
                (game_hash(&name), game_hash(&format!("vehiclemod_{name}")))
            };
            if matches!(slot, FRAME | SECOND) && recipes.contains(&id) {
                assert!(data.loose.insert(id, kind).is_none());
                assert!(data.items.insert(id, item).is_none());
            }
            if data.loose.get(&id) != Some(&kind) || data.items.get(&id) != Some(&item) {
                continue;
            }
            if slot != ROOF {
                data.technical_names.insert(id, name);
            }
            if label.starts_with("Body paint ") || !data.names.contains_key(&id) {
                data.names.insert(id, label.clone());
            }
        }
        let mut options: Vec<_> = data
            .loose
            .iter()
            .filter_map(|(&id, &site)| {
                (site == kind
                    && id != UNRESOLVED
                    && data.items.contains_key(&id)
                    && data.names.contains_key(&id))
                .then_some(id)
            })
            .collect();
        options.sort_unstable();
        // Different roof finishes can have the exact same translated label.
        let mut labels: HashMap<String, Vec<u32>> = HashMap::new();
        for &id in &options {
            labels.entry(data.names[&id].clone()).or_default().push(id);
        }
        for (label, ids) in labels {
            if ids.len() > 1 {
                for id in ids {
                    data.names.insert(id, format!("{label} · {:04X}", id >> 16));
                }
            }
        }
        data.finishes.insert(kind, options);
        for defs in data.models.values_mut() {
            if !defs.iter().any(|d| d.kind == kind) {
                // Zero model choices: only expose if a matching mounted word exists.
                defs.push(Definition {
                    livery:None,
                    kind,
                    options: Vec::new(),
                    stock: Vec::new(),
                    nullable: false,
                });
            }
        }
    }
    surfaces::extend_catalogue(data);
}
pub(super) fn known_slot(id: u32) -> bool {
    let data = catalogue();
    data.loose
        .get(&id)
        .is_some_and(|k| data.finishes.contains_key(k))
}
impl Definition {
    pub(in crate::garage) fn material(&self) -> bool {
        catalogue().finishes.contains_key(&self.kind)
    }
    pub(in crate::garage) fn shared_finishes(&self) -> &'static [u32] {
        catalogue()
            .finishes
            .get(&self.kind)
            .map(Vec::as_slice)
            .unwrap_or_default()
    }
}
#[cfg(test)]
#[path = "garage_material_tests.rs"]
mod tests;
#[cfg(test)]
#[path = "garage_surface_tests.rs"]
mod surface_tests;
