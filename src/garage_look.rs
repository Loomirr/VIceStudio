//! Portable selections contain only catalog IDs. Resolve each against the receiving
//! vehicle rather than copying a donor record, its part order or inventory rows.
use super::*;
#[path = "garage_fitted_look.rs"]
mod fitted;
#[path = "garage_look_panel.rs"]
mod controls;
#[path = "garage_look_followup.rs"]
mod followup;
pub(super) use followup::verify_inventory;
pub(super) use controls::Studio;

const KEYS: [&str; 3] = [shop::BODY, shop::FINISH, shop::TINT];
const LABELS: [&str; 3] = ["Color", "Finish", "Glass"];
const PRESETS: [(&str, Look); 4] = [
    ("Blue Hour", Look([0xb03a50ba, 0x6bf3ff46, 0xcc268890])),
    ("Ocean Drive", Look([0xee89ecc8, 0xf98f5243, 0xd2517b29])),
    ("Pink Slip", Look([0xc72f2bb7, 0x10222876, 0x57fdbaee])),
    ("Night Run", Look([0x00f59f65, 0xf7ba48ed, 0x499284a2])),
];

#[derive(Debug, Default, Clone, Copy, Eq, PartialEq)]
struct Look([u32; 3]);

impl Look {
    fn product(self, i: usize) -> Option<&'static shop::Product> {
        shop::find(KEYS[i], self.0[i])
    }
    fn label(self, i: usize) -> &'static str {
        self.product(i).map_or("Keep current", |p| p.name)
    }
    fn validate(self) -> Result<(), String> {
        if self == Self::default() {
            return Err("Select at least one setting.".into());
        }
        for (i, id) in self.0.iter().enumerate() {
            if *id != 0 && self.product(i).is_none() {
                return Err(format!("Unknown {} ID.", LABELS[i].to_lowercase()));
            }
        }
        Ok(())
    }
    fn encode(self) -> String {
        let [a, b, c] = self.0;
        let payload = format!("VI1-{a:08X}-{b:08X}-{c:08X}");
        format!("{payload}-{:08X}", game_hash(&payload))
    }
    fn decode(text: &str) -> Result<Self, String> {
        const BAD: &str = "Use a complete VI1 look code copied from VIce.";
        let text = text.trim();
        if text.len() != 39 || !text.is_ascii() {
            return Err(BAD.into());
        }
        let mut parts = text.split('-');
        if !parts.next().is_some_and(|s| s.eq_ignore_ascii_case("VI1")) {
            return Err(BAD.into());
        }
        let mut ids = [0; 3];
        for id in &mut ids {
            let s = parts.next().ok_or(BAD)?;
            if s.len() != 8 || !s.bytes().all(|b| b.is_ascii_hexdigit()) {
                return Err(BAD.into());
            }
            *id = u32::from_str_radix(s, 16).map_err(|_| BAD)?;
        }
        let look = Self(ids);
        if !look.encode().eq_ignore_ascii_case(text) {
            return Err("Look code has changed. Copy the full code again.".into());
        }
        look.validate()?;
        Ok(look)
    }
    fn body(self) -> Option<Choice> {
        match self.0 {
            [0, 0, _] => None,
            [0, f, _] => Some(Choice::Finish(f)),
            [c, 0, _] => Some(Choice::Color(c)),
            [c, f, _] => Some(Choice::Pair(c, f)),
        }
    }
}

#[derive(Debug, PartialEq, Eq)]
struct Change {
    words: Vec<u32>,
    items: BTreeMap<&'static str, Vec<u32>>,
    body: Option<Choice>,
    glass: Option<u32>,
}

fn preview(car: &Vehicle, look: Look) -> Result<Change, String> {
    preview_on(car, look, &car.words)
}

fn preview_on(car: &Vehicle, look: Look, words: &[u32]) -> Result<Change, String> {
    preview_with_setup(car,look,words,None,look.body())
}

fn preview_with_setup(car: &Vehicle, look: Look, words: &[u32], setup:Option<tint::Setup>, body:Option<Choice>) -> Result<Change, String> {
    look.validate()?;
    let model = car
        .model
        .filter(|_| car.appearance_editable())
        .ok_or(LAYOUT)?;
    let mut change = Change {
        words: words.to_vec(),
        items: car.appearance.clone(),
        body: None,
        glass: None,
    };
    if let Some(choice) = body {
        match plan(words, model, purchases(car)?, choice) {
            Ok(p) => {
                change.words = p.words;
                change.body = Some(choice);
                for (mount, value) in SLOTS.into_iter().zip(p.purchases) {
                    change.items.insert(mount, value.into_iter().collect());
                }
            }
            Err(e) if e == FITTED => {}
            Err(e) => return Err(format!("Body paint · {e}")),
        }
    }
    if let Some(film) = look.product(2) {
        let links = car.appearance.get(shop::TINT).ok_or(LAYOUT)?;
        let proposed=match setup {
            Some(s)=>s.preview(&change.words,model,links),
            None=>tint::plan_film(&change.words,model,links,film.id),
        };
        match proposed {
            Ok(words) => {
                change.words = words;
                change.glass = Some(film.id);
                change.items.insert(shop::TINT, vec![film.id]);
            }
            Err(e) if e == FITTED => {}
            Err(e) => return Err(format!("Window tint · {e}")),
        }
    }
    if change.words == words && change.items == car.appearance {
        return Err(FITTED.into());
    }
    Ok(change)
}

// The code contains no permission to fill in missing parts. Recalculate the
// proposed reconstruction on the destination, and bind approval to this preview.
#[derive(Debug, PartialEq, Eq)]
struct Reconstruction {
    field: usize,
    setup: Option<tint::Setup>,
    added: Vec<u32>,
    evidence: &'static str,
    change: Change,
}

impl Reconstruction {
    fn partial(&self) -> bool {
        self.field != 0 && self.added.is_empty()
    }

    fn linked_paint(&self, car: &Vehicle) -> Option<(usize, &'static shop::Product)> {
        if self.field == 0 || self.partial() { return None; }
        let i = 2 - self.field;
        shop::find(KEYS[i], purchases(car).ok()?[i]?).map(|p| (i, p))
    }

    fn needs_both(&self) -> bool {
        self.field == 1 && self.added.iter().any(|&id| paint::body_site(id, true).is_some())
    }

    fn label(&self) -> &'static str {
        if self.partial() { return "Existing paint layers"; }
        if self.needs_both() { "Body paint" } else { NAMES[self.field] }
    }

    fn skip(&self, mut look: Look) -> (Look, &'static str) {
        let tab = [2, 0, 1][self.field];
        look.0[tab] = 0;
        if self.needs_both() {
            look.0[1] = 0;
            (look, "paint")
        } else {
            (look, LABELS[tab])
        }
    }

    fn propose(car: &Vehicle, look: Look) -> Result<Self, String> {
        look.validate()?;
        let model = car
            .model
            .filter(|_| car.appearance_editable())
            .ok_or(LAYOUT)?;
        let missing = |i: usize| look.0[i] != 0 && group(&car.words, [1, 2, 0][i]).is_err();
        let [color, finish, glass] = [0, 1, 2].map(missing);
        if !color && !finish && !glass { return Err(LAYOUT.into()); }
        let field = if color { 1 } else if finish { 2 } else { 0 };
        if (color || finish) && (model == game_hash("transgressor") || model == game_hash("apc")) {
            let setup = if glass { Some(tint::Setup::for_car(car,look.0[2]).ok_or(LAYOUT)?) } else { None };
            let body = Choice::ExistingLayers(look.0[0], look.0[1]);
            let change = preview_with_setup(car, look, &car.words, setup, Some(body))?;
            let evidence = if model == game_hash("apc") {
                "Only the first paint channel exists. Changes its saved layers in place without adding a shop purchase."
            } else {
                "Color affects only the first channel. The finish uses the full set of layers. Any added film is experimental."
            };
            return Ok(Self { field, setup, added: Vec::new(), evidence, change });
        }
        if glass && !color && !finish && let Some(setup)=tint::Setup::for_car(car,look.0[2]) {
            let change=preview_with_setup(car,look,&car.words,Some(setup),look.body())?;
            let evidence=match setup {
                tint::Setup::Compact(_)=>"Adds one film preset after painting. Individual pane shades stay unset.",
                tint::Setup::Purchased(_)=>"Fits the film you already bought using this model’s glass layout. Keeps the original tint purchase.",
            };
            return Ok(Self{field,setup:Some(setup),added:Vec::new(),evidence,change});
        }
        if (glass && (color || finish)) || !recovery::unlinked(car, field) {
            return Err("Overlapping or purchased parts prevent a layout repair.".into());
        }
        let (words, evidence, change) = if glass {
            let (words, evidence) = film_base(&car.words, model).ok_or(LAYOUT)?;
            let change = preview_on(car, look, &words)?;
            (words, evidence, change)
        } else {
            let mut bases = followup::bases(car, model, color, finish)?.into_iter();
            let words = bases.next().ok_or(LAYOUT)?;
            let change = preview_on(car, look, &words)?;
            for alternate in bases {
                if preview_on(car, look, &alternate)? != change {
                    return Err("Factory layouts disagree. Pick a starting set in Packed paint.".into());
                }
            }
            (words, "Adds the missing layers from this model before applying the look. Keeps unidentified parts.", change)
        };
        let evidence=if field==0 && group(&change.words,0)?.direct.is_some() {
            "The same-model glass layout is temporary. This look stores a single film preset and its purchase."
        } else {evidence};
        let added = words[car.words.len()..].to_vec();
        // All words outside the explicitly selected groups must survive in
        // order, including unidentified parts next to the missing field.
        let outside = |input: &[u32]| -> Result<Vec<u32>, String> {
            let mut excluded = BTreeSet::new();
            for (f, id) in [1, 2, 0].into_iter().zip(look.0) {
                if id != 0 {
                    for at in group(input, f)?.sites {
                        if !excluded.insert(at) {
                            return Err(LAYOUT.into());
                        }
                    }
                }
            }
            Ok(input
                .iter()
                .enumerate()
                .filter_map(|(i, &w)| (!excluded.contains(&i)).then_some(w))
                .collect())
        };
        if outside(&words)? != outside(&change.words)?
            || !paint::preserves_fields(&car.words, &change.words, look.0[0] != 0, look.0[1] != 0)
        {
            return Err("An unrelated part would change during repair.".into());
        }
        Ok(Self {
            field,
            setup: None,
            added,
            evidence,
            change,
        })
    }

    fn layouts(car:&Vehicle, look:Look) -> Result<Vec<(&'static str, Self)>,String> {
        let default = Self::propose(car, look)?;
        let model = car.model.ok_or(LAYOUT)?;
        let mut choices = Vec::new();
        let start = car.words.len();
        if default.field != 0 && default.change.words.len() == start + default.added.len() {
            for (name, order) in paint::fill::layout_orders(model,&car.words,&default.added) {
                let added: Vec<_> = order.iter().map(|&i| default.added[i]).collect();
                let words = [car.words.as_slice(), added.as_slice()].concat();
                let Ok(change) = preview_on(car, look, &words) else { continue };
                if change.body != default.change.body || change.glass != default.change.glass || change.items != default.change.items || change.words.len() != words.len() || change.words[..start] != default.change.words[..start]
                    || order.iter().enumerate().any(|(i,&j)| change.words[start+i] != default.change.words[start+j]) {
                    continue;
                }
                choices.push((name, Self { added, change, ..default }));
            }
        }
        choices.insert(0, ("Standard", default));
        Ok(choices)
    }

    fn apply(&self, save: &mut Save, view: &Vehicle, look: Look) -> Result<(), String> {
        let before = snapshot(save)?;
        let car = before
            .car(view.guid)
            .filter(|v| same_vehicle(view, v))
            .ok_or(LAYOUT)?;
        if !Self::layouts(car, look)?.iter().any(|(_,plan)| plan == self) {
            return Err("Layout changed since review. Select the look again.".into());
        }
        let mut staged = save.clone();
        // Write only to the private clone. Offsets can move after each resize.
        if self.setup.is_some() || self.partial() {
            if let Some(body)=self.change.body {apply(&mut staged,car,body)?;}
            if let Some(item) = self.change.glass {
                let painted=snapshot(&staged)?;
                let next=painted.car(car.guid).ok_or(LAYOUT)?;
                match self.setup {
                    Some(setup) => setup.apply(&mut staged,next)?,
                    None => tint::apply_film(&mut staged,next,item)?,
                }
            }
            check_result(save,&staged,&before,car,&self.change)?;
            *save=staged;
            return Ok(());
        }
        if self.field==0 {
            let (words,_)=film_base(&car.words,car.model.ok_or(LAYOUT)?).ok_or(LAYOUT)?;
            appearance_capture::write_tint(&mut staged,car,words,None)?;
        } else {
            let (inv, parked) = garage(save)?;
            let original = car.appearance_record(&parked).ok_or(LAYOUT)?;
            let model = car.model.ok_or(LAYOUT)?;
            followup::verify_inventory(car, model, Some(&inv))?;
            let mut record = original.clone();
            record.set_words(&[car.words.as_slice(), self.added.as_slice()].concat())?;
            record.write(&mut staged)?;
            verify_record_only(save, &staged, original, &record)?;
        }
        let repaired = snapshot(&staged)?;
        let expanded = repaired.car(car.guid).ok_or(LAYOUT)?;
        if !expanded.words.starts_with(&car.words)
            || expanded.words[car.words.len()..] != self.added
            || expanded.items != car.items
            || expanded.appearance != car.appearance
            || preview(expanded, look)? != self.change
        {
            return Err("Repair did not match the proposed parts.".into());
        }
        commit(&mut staged, expanded, look)?;
        check_result(save, &staged, &before, car, &self.change)?;
        *save = staged;
        Ok(())
    }
}

fn snapshot(save: &Save) -> Result<Overview, String> {
    let (inv, parked) = garage(save)?;
    Overview::read(save, &inv, &parked)
}

fn commit(save: &mut Save, view: &Vehicle, look: Look) -> Result<(), String> {
    let before = snapshot(save)?;
    let car = before
        .car(view.guid)
        .filter(|car| same_vehicle(car, view))
        .ok_or("The vehicle changed. Review your selections again.")?;
    let expected = preview(car, look)?;
    let mut staged = save.clone();
    if let Some(paint) = expected.body {
        apply(&mut staged, car, paint)?;
    }
    if let Some(item) = expected.glass {
        // The first operation can resize the packed record and shift inventory rows.
        let intermediate = snapshot(&staged)?;
        tint::apply_film(&mut staged, intermediate.car(car.guid).ok_or(LAYOUT)?, item)?;
    }
    check_result(save, &staged, &before, car, &expected)?;
    *save = staged;
    Ok(())
}

fn check_result(
    save: &Save,
    staged: &Save,
    before: &Overview,
    car: &Vehicle,
    expected: &Change,
) -> Result<(), String> {
    let after = snapshot(staged)?;
    let got = after.car(car.guid).ok_or(LAYOUT)?;
    if got.words != expected.words
        || got.appearance != expected.items
        || got.key != car.key
        || got.serial != car.serial
        || got.model != car.model
        || got.storage() != car.storage()
        || got.fields != car.fields
        || before.vehicles.len() != after.vehicles.len()
        || before
            .vehicles
            .iter()
            .filter(|v| v.guid != car.guid)
            .any(|v| !after.car(v.guid).is_some_and(|w| same_vehicle(v, w)))
        || save
            .section_bodies()
            .filter(|(id, _)| *id != INV && *id != VEH)
            .any(|(id, b)| staged.section_bytes(id) != Some(b))
    {
        return Err("The finished look did not match the preview. No changes were kept.".into());
    }
    Ok(())
}

#[cfg(test)]
#[path = "garage_look_tests.rs"]
mod tests;
#[cfg(test)]
#[path = "garage_look_followup_tests.rs"]
mod followup_tests;
#[cfg(test)]
#[path = "garage_look_film_tests.rs"]
mod film_tests;

#[cfg(test)]
#[path = "garage_look_route_tests.rs"]
mod route_tests;

#[cfg(test)]
#[path = "garage_followup_boundary_tests.rs"]
mod followup_boundary;
