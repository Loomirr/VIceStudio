//! Apply a shop selection to the mounted body channels and its inventory entry together.
use super::*;
use library::Sample;

#[path = "garage_respray_panel.rs"]
mod panel;
pub(super) use panel::Panel;
#[path = "garage_look.rs"]
mod look;
#[path = "garage_paint_links.rs"]
mod links;
#[path="garage_paint_restore.rs"]
mod restore;
#[path="garage_paint_history.rs"]
mod history;

const SLOTS: [&str; 3] = [shop::BODY, shop::FINISH, shop::BASIC];
const SLOT_LABELS: [&str; 3] = ["Color", "Finish", "Pay ’n’ Spray"];
const GRAY: u32 = 0x61a1131a;
const BASIC_COLORS: [(u32, &str); 5] = [
    (GRAY, "concrete_grey"),
    (0x13107ca7, "red"),
    (0x3777650f, "graphite_black"),
    (0xbf4e4cf5, "spinnaker_blue"),
    (0x04573b36, "sage_green"),
];
const FITTED: &str = "Already fitted.";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Choice {
    History(history::Request),
    Restore(restore::Request),
    Color(u32),
    Finish(u32),
    Pair(u32, u32),
    ExistingLayers(u32, u32),
    Basic(u32),
    Links(Purchases),
    Reveal,
    Factory,
}

impl Choice {
    fn title(self) -> &'static str {
        let product = match self {
            Self::History(request) => return request.title(),
            Self::Restore(request) => return request.title(),
            Self::Color(id) => shop::find(shop::BODY, id),
            Self::Finish(id) => shop::find(shop::FINISH, id),
            Self::Pair(_, _) => return "Color and finish",
            Self::ExistingLayers(_, _) => return "Existing paint layers",
            Self::Basic(id) => shop::find(shop::BASIC, id),
            Self::Links(_) => return "Review paint purchases",
            Self::Reveal => return "Restore manufacturer paint",
            Self::Factory => return "Restore factory paint",
        };
        product.map_or("Unknown paint", |p| p.name)
    }
}

type Purchases = [Option<u32>; 3];

struct Refinish {
    words: Vec<u32>,
    purchases: Purchases,
}

fn purchases(car: &Vehicle) -> Result<Purchases, String> {
    let mut purchases = [None; 3];
    for (i, slot) in SLOTS.into_iter().enumerate() {
        purchases[i] = match car.appearance.get(slot).ok_or(LAYOUT)?.as_slice() {
            [] => None,
            [id] if shop::find(slot, *id).is_some() => Some(*id),
            [_] => return Err(format!("Unrecognized {} purchase.", SLOT_LABELS[i])),
            _ => {
                return Err(format!(
                    "Multiple {} purchases use this mount.",
                    SLOT_LABELS[i]
                ));
            }
        };
    }
    Ok(purchases)
}

fn color_stem(p: &shop::Product) -> Option<&'static str> {
    p.stem.or_else(|| {
        shop::products()
            .iter()
            .find(|q| q.slot == p.slot && q.stem.is_some() && q.name == p.name && q.rgb == p.rgb)
            .and_then(|q| q.stem)
    })
}

fn basic_color(id: u32) -> Option<&'static str> {
    BASIC_COLORS
        .iter()
        .find(|(item, _)| *item == id)
        .map(|&(_, key)| key)
}

fn layered(key: &'static str, field: usize) -> Option<(Sample, bool)> {
    let (words, recorded) = paint::body_layers(key, field == 2)?;
    Some((Sample::read(&words, field)?, recorded))
}

fn shop_sample(id: u32, field: usize) -> Result<(Sample, bool), String> {
    let p = shop::find(FIELDS[field], id).ok_or("Unknown manufacturer paint.")?;
    let stem = if field == 1 { color_stem(p) } else { p.stem };
    Ok(stem
        .and_then(|key| layered(key, field))
        .unwrap_or((Sample::Direct(p.model), false)))
}

fn factory_available(model: u32) -> bool {
    stock::standard_parts(model)
        .is_some_and(|parts| (1..=2).all(|i| Sample::read(parts, i).is_some()))
}

fn underlying(model: u32, field: usize, purchase: Option<u32>) -> Result<Sample, String> {
    if let Some(id) = purchase {
        return Ok(shop_sample(id, field)?.0);
    }
    stock::standard_parts(model)
        .and_then(|words| Sample::read(words, field))
        .ok_or_else(|| {
            format!(
                "No factory {} recipe for this model.",
                SLOT_LABELS[field - 1]
            )
        })
}

// These factory layouts lack a complete same-model donor. Only replace
// identified roles. Never create a full shop purchase for partial paint.
fn existing_layers(words: &[u32], model: u32, old: Purchases, color: u32, finish: u32) -> Result<Refinish, String> {
    let apc = model == game_hash("apc");
    if (!apc && model != game_hash("transgressor")) || (color == 0 && finish == 0) {
        return Err(LAYOUT.into());
    }
    if old[2].is_some() || old[0].is_some() || (apc && old[1].is_some()) {
        return Err("A shop purchase conflicts with the partial paint layout.".into());
    }
    let [base, highlight] = first_channel::<2>(words, false).ok_or(LAYOUT)?;
    let mut next = Refinish { words: words.to_vec(), purchases: old };
    if color != 0 {
        let Sample::Body(ids) = shop_sample(color, 1)?.0 else { return Err(LAYOUT.into()); };
        next.words[base] = ids[0];
        next.words[highlight] = ids[1];
    }
    if apc {
        let [at] = first_channel::<1>(words, true).ok_or(LAYOUT)?;
        if finish != 0 {
            let Sample::Finish(ids) = shop_sample(finish, 2)?.0 else {
                return Err("This finish has no separate first layer. Choose another finish.".into());
            };
            next.words[at] = ids[0];
        }
    } else {
        group(words, 2)?;
        if finish != 0 {
            match plan(&next.words, model, old, Choice::Finish(finish)) {
                Ok(p) => next = p,
                Err(e) if e == FITTED => {}
                Err(e) => return Err(e),
            }
        }
    }
    if next.words == words && next.purchases == old { return Err(FITTED.into()); }
    if !paint::preserves_fields(words, &next.words, color != 0, finish != 0) {
        return Err("Unrelated parts would change.".into());
    }
    Ok(next)
}

fn plan(words: &[u32], model: u32, old: Purchases, choice: Choice) -> Result<Refinish, String> {
    let mut purchases = old;
    let mut changes = [None; 3];
    match choice {
        Choice::Links(next) => return links::plan_links(words, old, next),
        Choice::History(request) => return history::plan(words,model,old,request),
        Choice::Restore(request) => return restore::plan(words,model,old,request),
        Choice::ExistingLayers(c, f) => return existing_layers(words, model, old, c, f),
        Choice::Pair(color, finish) => {
            // A complete new pair does not depend on a previous purchase or
            // a missing factory layer beneath a basic respray.
            changes[1] = Some(Pick::Paint(shop_sample(color, 1)?.0));
            changes[2] = Some(Pick::Paint(shop_sample(finish, 2)?.0));
            purchases = [Some(color), Some(finish), None];
        }
        Choice::Color(id) | Choice::Finish(id) => {
            let field = if matches!(choice, Choice::Color(_)) {
                1
            } else {
                2
            };
            changes[field] = Some(Pick::Paint(shop_sample(id, field)?.0));
            purchases[field - 1] = Some(id);
            if purchases[2].take().is_some() {
                let other = 3 - field;
                changes[other] = Some(Pick::Paint(underlying(model, other, old[other - 1])?));
            }
        }
        Choice::Basic(id) => {
            let key = basic_color(id).ok_or("Unknown Pay ’n’ Spray color.")?;
            let color = layered(key, 1).ok_or("No complete Pay ’n’ Spray color recipe.")?;
            let finish = layered("bad_spray_gloss", 2).ok_or("No Pay ’n’ Spray finish recipe.")?;
            changes[1] = Some(Pick::Paint(color.0));
            changes[2] = Some(Pick::Paint(finish.0));
            purchases[2] = Some(id);
        }
        Choice::Reveal | Choice::Factory => {
            if choice == Choice::Factory {
                if !factory_available(model) {
                    return Err("No complete factory paint recipe for this vehicle.".into());
                }
                purchases = [None; 3];
            } else if purchases[2].take().is_none() {
                return Err("There is no Pay ’n’ Spray coat to remove.".into());
            }
            for field in 1..=2 {
                changes[field] = Some(Pick::Paint(underlying(model, field, purchases[field - 1])?));
            }
        }
    }
    // A distinct inventory ID can use the same mounted recipe.
    let words = match replace(words, model, changes, true) {
        Err(e) if e == FITTED && purchases != old => words.to_vec(),
        result => result?,
    };
    Ok(Refinish { words, purchases })
}

fn same_vehicle(a: &Vehicle, b: &Vehicle) -> bool {
    a.guid == b.guid
        && a.raw == b.raw
        && a.words == b.words
        && a.appearance == b.appearance
        && a.items == b.items
        && a.fields == b.fields
        && a.model == b.model
        && a.serial == b.serial
        && a.key == b.key
        && a.storage() == b.storage()
}

fn apply(save: &mut Save, view: &Vehicle, choice: Choice) -> Result<(), String> {
    let (inv, cars) = garage(save)?;
    let overview = Overview::read(save, &inv, &cars)?;
    let car = overview
        .car(view.guid)
        .filter(|car| car.appearance_editable() && same_vehicle(car, view))
        .ok_or("The vehicle changed. Review the paint again.")?;
    if let Choice::Restore(request) = choice {
        request.check_source(car, &overview)?;
    }
    let model = car.model.ok_or(LAYOUT)?;
    let links_only = matches!(choice, Choice::Links(_));
    let restoring=matches!(choice, Choice::Restore(_)|Choice::History(_));
    let old = if links_only || restoring {
        look::verify_inventory(car, model, Some(&inv))?
    } else {
        purchases(car)?
    };
    let edit = plan(&car.words, model, old, choice)?;
    let before = car.appearance_record(&cars).ok_or(LAYOUT)?;
    let mut record = before.clone();
    let mut staged = save.clone();
    if edit.words != car.words {
        record.set_words(&edit.words)?;
        if record.raw[4..30] != before.raw[4..30]
            || record.raw[34..38] != before.raw[34..38]
            || record.raw[42 + 4 * record.word_count..] != before.raw[42 + 4 * before.word_count..]
        {
            return Err("A field outside the parts list changed.".into());
        }
        record.write(&mut staged)?;
        verify_record_only(save, &staged, before, &record)?;
    }
    if edit.purchases != old {
        appearance_capture::set_body_purchases(&mut staged, car, edit.purchases)?;
    }
    let (inv, parked) = garage(&staged)?;
    let after = Overview::read(&staged, &inv, &parked)?;
    let updated = after.car(car.guid).ok_or(LAYOUT)?;
    if restoring && (look::verify_inventory(updated,model,Some(&inv))? != edit.purchases
        || (edit.purchases==old && staged.section_bytes(INV)!=save.section_bytes(INV))
        || save.section_bodies().any(|(id,b)| id!=INV && id!=VEH && staged.section_bytes(id)!=Some(b))) {
        return Err("Paint restoration changed an unrelated record.".into());
    }
    if links_only && (look::verify_inventory(updated, model, Some(&inv))? != edit.purchases
        || save.section_bodies().any(|(id, bytes)| id != INV && staged.section_bytes(id) != Some(bytes))) {
        return Err("A purchase-only edit changed unrelated data.".into());
    }
    let mut expected = car.appearance.clone();
    for (slot, item) in SLOTS.into_iter().zip(edit.purchases) {
        expected.insert(slot, item.into_iter().collect());
    }
    let (_, name) = models()
        .values()
        .find(|(id, _)| *id == model)
        .ok_or(LAYOUT)?;
    let edited_mounts: BTreeSet<_> = SLOTS
        .iter()
        .enumerate()
        .filter(|(i, _)| old[*i] != edit.purchases[*i])
        .map(|(_, suffix)| game_hash(&format!("slotid_vmod_{name}_base_{suffix}")))
        .collect();
    let unchanged_items = |v: &Vehicle| {
        v.items
            .iter()
            .filter(|(_, item)| !edited_mounts.contains(&item.slot))
            .map(|(&guid, item)| (guid, item.clone()))
            .collect::<BTreeMap<_, _>>()
    };
    if updated.words != edit.words
        || updated.raw.as_ref() != Some(&record.raw)
        || updated.fields != car.fields
        || updated.model != car.model
        || updated.key != car.key
        || updated.serial != car.serial
        || updated.storage() != car.storage()
        || updated.appearance != expected
        || unchanged_items(updated) != unchanged_items(car)
        || overview.vehicles.len() != after.vehicles.len()
        || overview
            .vehicles
            .iter()
            .filter(|v| v.guid != car.guid)
            .any(|v| after.car(v.guid).is_none_or(|got| !same_vehicle(v, got)))
    {
        return Err("Paint, purchase or vehicle read-back did not match.".into());
    }
    *save = staged;
    Ok(())
}

#[cfg(test)]
#[path = "garage_respray_tests.rs"]
mod tests;
