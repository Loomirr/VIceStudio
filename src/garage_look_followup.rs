//! Reproduce an earlier purchase on a matching factory layout to establish
//! which roles are still absent. Only the suffix for the other group is added.
use super::*;

pub(in super::super) fn verify_inventory(
    car: &Vehicle,
    model: u32,
    raw: Option<&Inventory>,
) -> Result<Purchases, String> {
    let old = purchases(car)?;
    let (_, name) = models().values().find(|(id, _)| *id == model).ok_or(LAYOUT)?;
    for (suffix, expected) in SLOTS.into_iter().zip(old) {
        let slot = game_hash(&format!("slotid_vmod_{name}_base_{suffix}"));
        let seen = appearance_capture::captured_item(car, slot, suffix)?;
        if seen.map(|(_, id)| id) != expected {
            return Err("The paint purchase does not match the inventory.".into());
        }
        if let Some(inv) = raw {
            let mut rows = inv.rows.values().filter(|r| r.parent == car.guid && r.slot == slot);
            if rows.next().map(|r| (r.guid, r.item, r.list)) != seen.map(|(guid,id)| (guid,id,0))
                || rows.next().is_some()
            {
                return Err("An extra or changed paint item prevents this repair.".into());
            }
        }
    }
    Ok(old)
}

pub(super) fn bases(
    car: &Vehicle,
    model: u32,
    color: bool,
    finish: bool,
) -> Result<Vec<Vec<u32>>, String> {
    let old = verify_inventory(car, model, None)?;
    let (previous, field) = match old {
        [None, None, None] => {
            return Ok(paint::fill::look_bases(model, &car.words, color, finish).collect());
        }
        [Some(id), None, None] if finish && !color => (Choice::Color(id), 1),
        [None, Some(id), None] if color && !finish => (Choice::Finish(id), 2),
        _ => return Err("A purchase overlaps the missing paint layers.".into()),
    };

    // Compare the mounted values as well as the purchase. Having the right
    // part count is insufficient if a layer has since been hand-edited.
    if !matches!(plan(&car.words, model, old, previous), Err(e) if e == FITTED) {
        return Err("The fitted paint differs from its shop entry.".into());
    }
    let mut bases = Vec::new();
    let related = paint::fill::related_before_purchase(model, &car.words,field);
    let native = stock::model_appearance(model).iter().map(|row|row.2);
    for parts in native.chain(related.iter().map(Vec::as_slice)) {
        let factory: Vec<_> = parts.iter().copied().filter(|&id| !is_fixed_plate_id(id)).collect();
        if group(&factory, 3 - field).is_ok() {
            continue;
        }
        let first = if group(&factory, field).is_ok() {
            factory.clone()
        } else {
            let Some(start) = paint::fill::look_bases(model, &factory, field == 1, field == 2).next() else {
                continue;
            };
            start
        };
        let Ok(applied) = plan(&first, model, [None; 3], previous) else { continue };
        if applied.purchases != old || !paint::fill::compatible(model, &applied.words, &car.words) {
            continue;
        }
        for prepared in paint::fill::look_bases(model, &factory, color, finish) {
            // Never write the reconstructed vehicle, even if it is identical.
            // The original car is the sole source for all existing fields.
            let mut base = car.words.clone();
            base.extend_from_slice(&prepared[factory.len()..]);
            if !bases.contains(&base) {
                bases.push(base);
            }
        }
    }
    if bases.is_empty() {
        return Err("No matching factory layout reproduced the existing purchase.".into());
    }
    Ok(bases)
}
