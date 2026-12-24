//! Refit one paint group without borrowing the rest of a car or its inventory.
use super::*;
use crate::studio_ui::{self, ICE, MUTED, PINK};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub(super) enum Origin {
    #[default]
    Standard,
    Variant(&'static str),
    Manual([u8; 32]),
    Parked(ParkedPaint),
    File(ParkedPaint),
    Paid,
    Expand,
    FinishLayers(&'static str, bool),
}
impl Origin {
    fn title(self) -> &'static str {
        match self {
            Self::Standard => "Standard model",
            Self::Variant(title) => title,
            Self::Manual(_) => "Local build",
            Self::File(_) => "Imported paint",
            Self::Parked(_) => "Parked same-model vehicle",
            Self::Paid => "Saved purchases",
            Self::Expand => "Fitted presets",
            Self::FinishLayers(_, _) => "Replacement finish",
        }
    }
    fn source(&self, model: u32) -> Result<&[u32], String> {
        match *self {
            Self::Standard => {
                stock::standard_parts(model).ok_or_else(|| "No standard paint on file.".into())
            }
            Self::Variant(name) => {
                let mut matches =
                    stock::model_appearance(model).iter().copied().filter(|(_, t, _)| *t == name);
                let (_, _, parts) = matches.next().ok_or(LAYOUT)?;
                if matches.next().is_some() {
                    return Err("Ambiguous factory variant.".into());
                }
                Ok(parts)
            }
            Self::Parked(ref donor) | Self::File(ref donor) if donor.model == model => Ok(donor.projection()),
            _ => Err(LAYOUT.into()),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Scope {
    Body,
    Base,
    Shine,
    Finish,
}
impl Scope {
    fn field(self) -> usize {
        if self == Self::Finish { 2 } else { 1 }
    }
    fn takes(self, site: usize) -> bool {
        match self {
            Self::Base => site % 2 == 0,
            Self::Shine => site % 2 == 1,
            _ => true,
        }
    }
    fn title(self) -> &'static str {
        match self {
            Self::Body => "Color + highlights",
            Self::Base => "Base only",
            Self::Shine => "Highlights only",
            Self::Finish => "Finish only",
        }
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Request {
    origin: Origin,
    scope: Scope,
}
impl Request {
    pub(super) fn check_source(self, car: &Vehicle, overview: &Overview) -> Result<(), String> {
        if let Origin::File(source) = self.origin
            && (source.guid != car.guid || Some(source.model) != car.model) {
            return Err("Choose the paint again for this vehicle.".into());
        }
        if let Origin::Parked(expected) = self.origin
            && overview.car(expected.guid).and_then(|donor| ParkedPaint::read(car, donor)) != Some(expected) {
            return Err("The paint donor changed. Review the selection again.".into());
        }
        Ok(())
    }

    pub(super) fn title(self) -> &'static str {
        self.scope.title()
    }
    pub(super) fn origin(self) -> &'static str {
        self.origin.title()
    }
    pub(super) fn note(self) -> &'static str {
        match self.origin {
            Origin::FinishLayers(_, true) => {
                "Experimental replacement with derived values. This may unlink the previous purchase. Test on a copy."
            }
            Origin::FinishLayers(_, false) => {
                "Replacement using recorded layers. This may unlink the previous purchase. Check the result on a copy."
            }
            Origin::Expand => {
                "Replaces a single preset with its editable recipe. Some values are inferred. Check the result on a spare copy."
            }
            Origin::Paid => {
                "Reapplies the saved shop recipe. Some values are inferred. The other paint group stays fitted."
            }
            _ => {
                "Only the selected paint layers change. A purchase is unlinked if the new layers no longer match it. Trim, tint and other parts stay fitted."
            }
        }
    }
}

fn sites(words: &[u32], field: usize) -> Result<[Option<usize>; 6], String> {
    let mut slots = [None; 6];
    for (at, &id) in words.iter().enumerate() {
        if shop::mounted_product(id).is_some_and(|p| p.slot == FIELDS[field]) {
            return Err("Separate layers are unavailable on this preset.".into());
        }
        if let Some(site) = paint::body_site(id, field == 2)
            && slots[site].replace(at).is_some()
        {
            return Err("Duplicate paint layer.".into());
        }
    }
    Ok(slots)
}

// A partial configuration can supply only the roles it actually stores.
// Require every selected target role and never append a missing role.
fn project(current: &[u32], source: &[u32], scope: Scope) -> Result<Vec<u32>, String> {
    let field = scope.field();
    let src = sites(source, field)?;
    let dst = sites(current, field)?;
    let mut after = current.to_vec();
    let mut count = 0;
    for (i, site) in dst.iter().enumerate() {
        if let Some(at) = site
            && scope.takes(i)
        {
            after[*at] = source[src[i].ok_or("The source lacks a selected paint layer.")?];
            count += 1;
        }
    }
    if count == 0 {
        return Err("No matching paint layers.".into());
    }
    Ok(after)
}

pub(super) fn plan(
    words: &[u32],
    model: u32,
    old: Purchases,
    req: Request,
) -> Result<Refinish, String> {
    plan_with_source(words, model, old, req, None)
}

fn plan_with_source(
    words: &[u32], model: u32, old: Purchases, req: Request,
    local: Option<&[stock::LocalAppearance]>,
) -> Result<Refinish, String> {
    if old[2].is_some() {
        return Err("Remove the Pay ’n’ Spray coat first.".into());
    }
    let field = req.scope.field();
    let idx = field - 1;
    let mut purchases = old;
    let mut proposal = [None; 3];
    let mut sample = None;
    let mut partial = None;
    match req.origin {
        Origin::FinishLayers(key, derived) => {
            if req.scope != Scope::Finish {
                return Err(LAYOUT.into());
            }
            let channels = finish_channels(words)?;
            if !paint::replacement_finishes(&channels, derived).contains(&key) {
                return Err("This finish needs unavailable or derived layers.".into());
            }
            let (parts, _) = paint::body_layers(key, true).ok_or(LAYOUT)?;
            if channels.len() == 3 {
                sample = Some(Sample::read(&parts, field).ok_or(LAYOUT)?);
            } else {
                partial = Some(project(words, &parts, req.scope)?);
            }
        }
        Origin::Expand | Origin::Paid => {
            if matches!(req.scope, Scope::Base | Scope::Shine) {
                return Err(LAYOUT.into());
            }
            let id = if req.origin == Origin::Expand {
                let p = group(words, field)?
                    .direct
                    .ok_or("Already using separate layers.")?;
                if old[idx].is_some_and(|id| id != p.id) {
                    return Err("The purchase differs from the fitted preset.".into());
                }
                p.id
            } else {
                old[idx].ok_or("No saved purchase for this group.")?
            };
            let recipe = shop_sample(id, field)?.0;
            if req.origin == Origin::Expand && recipe.is_direct() {
                return Err("No matching layer recipe for this preset.".into());
            }
            sample = Some(recipe);
        }
        Origin::Standard | Origin::Variant(_) | Origin::Parked(_) | Origin::File(_) | Origin::Manual(_) => {
            let owned;
            let source = if let Origin::Manual(key) = req.origin {
                let drafts = match local {
                    Some(rows) => rows,
                    None => {
                        owned = stock::local_appearance()?;
                        &owned
                    }
                };
                &drafts.iter().find(|row| row.model == model && row.key == key)
                    .ok_or("The local paint draft changed. Load local builds again.")?.words[..]
            } else {
                req.origin.source(model)?
            };
            if matches!(req.scope, Scope::Body | Scope::Finish)
                && Sample::read(words, field).is_some()
            {
                sample = Some(
                    Sample::read(source, field)
                        .ok_or("The selected source has an incomplete paint group.")?,
                );
            } else {
                partial = Some(project(words, source, req.scope)?);
            }
        }
    }
    let after = if let Some(s) = sample {
        proposal[field] = Some(Pick::Paint(s));
        replace(words, model, proposal, true)?
    } else {
        partial.ok_or(LAYOUT)?
    };
    if after == words {
        return Err(FITTED.into());
    }
    if after.len() > 65535 {
        return Err(LAYOUT.into());
    }
    if let Some(id) = old[idx]
        && !links::matches(&after, field).is_some_and(|ids| ids.contains(&id))
    {
        if matches!(req.origin, Origin::Paid | Origin::Expand) {
            return Err(LAYOUT.into());
        }
        purchases[idx] = None;
    }
    Ok(Refinish {
        words: after,
        purchases,
    })
}

pub(super) fn summary(words: &[u32], field: usize) -> String {
    if let Some(sample) = Sample::read(words, field) {
        return sample.label(field);
    }
    let Ok(s) = sites(words, field) else {
        return "Conflicting layers".into();
    };
    let parts = s
        .iter()
        .enumerate()
        .filter_map(|(i, at)| {
            let key = paint::paint_key(words[(*at)?])?;
            let name = if field == 2 {
                "Finish"
            } else if i % 2 == 0 {
                "Base"
            } else {
                "Highlight"
            };
            let channel = if field == 2 { i + 1 } else { i / 2 + 1 };
            Some(format!("{name} {channel} · {}", paint::pretty(key)))
        })
        .collect::<Vec<_>>();
    if parts.is_empty() {
        "No mapped layers".into()
    } else {
        parts.join(" / ")
    }
}

fn finish_channels(words: &[u32]) -> Result<Vec<u8>, String> {
    if let Some(Sample::Direct(_)) = Sample::read(words, 2) {
        return Ok(vec![1, 2, 3]);
    }
    let channels: Vec<_> = sites(words, 2)?
        .iter()
        .enumerate()
        .filter_map(|(i, at)| at.map(|_| (i + 1) as u8))
        .collect();
    if channels.is_empty() {
        return Err("No recognized finish on this vehicle.".into());
    }
    Ok(channels)
}

#[derive(Default)]
pub(super) struct Picker {
    origin: Origin,
    imported: Option<(u64, ParkedPaint)>,
    import_failed: bool,
    family: usize,
    derived: bool,
    manual: Vec<stock::LocalAppearance>,
}

pub(super) fn show(
    ui: &mut egui::Ui,
    car: &Vehicle,
    overview: &Overview,
    old: Purchases,
    picker: &mut Picker,
) -> Option<Choice> {
    let origin = &mut picker.origin;
    let model = car.model?;
    if old[2].is_some() {
        ui.label("A Pay ’n’ Spray coat covers both groups. Review the underlying paint first.");
        return ui
            .button("Restore manufacturer paint")
            .clicked()
            .then_some(Choice::Reveal);
    }
    if ui.small_button("Load local paint sources").clicked() {
        match stock::local_appearance() {
            Ok(drafts) => picker.manual = drafts,
            Err(error) => { picker.manual.clear(); ui.label(error); }
        }
    }
    let mut options = vec![Origin::Standard];
    let mut shown = Vec::new();
    if let Some(standard) = stock::standard_parts(model) {
        shown.push(restore_projection(standard));
    }
    for &(_, title, parts) in stock::model_appearance(model) {
        let projection = restore_projection(parts);
        if !shown.contains(&projection) {
            shown.push(projection);
            options.push(Origin::Variant(title));
        }
    }
    options.extend(picker.manual.iter().filter(|row| row.model == model).map(|row| Origin::Manual(row.key)));
    let label = |source: Origin| {
        if let Origin::Manual(key) = source {
            picker.manual.iter().find(|row| row.model == model && row.key == key)
                .map_or("Local build", |row| row.title.as_str())
        } else {
            source.title()
        }
    };
    options.extend(overview.vehicles.iter().filter_map(|donor| ParkedPaint::read(car, donor))
        .map(Origin::Parked));
    if old[..2].iter().any(Option::is_some) {
        options.push(Origin::Paid);
    }
    if (1..=2).any(|field| group(&car.words, field).is_ok_and(|g| g.direct.is_some())) {
        options.push(Origin::Expand);
    }
    if ui.button("Load paint from configuration…")
        .on_hover_text("Choose a packed configuration saved in the garage for this model.")
        .clicked() && let Some(path) = rfd::FileDialog::new()
        .add_filter("Packed configuration", &["json"]).pick_file() {
        picker.imported = stock::packed_source(&path, model).ok()
            .and_then(|words| ParkedPaint::new(car.guid, model, &words)).map(|data| (car.guid, data));
        picker.import_failed = picker.imported.is_none();
        if let Some((_, data)) = picker.imported {
            *origin = Origin::File(data);
        }
    }
    if picker.import_failed {
        ui.colored_label(PINK, "Choose a valid configuration with paint for this model.");
        if ui.button("Back to standard paint").clicked() {
            *origin = Origin::Standard;
            picker.import_failed = false;
        }
        return None;
    }
    if let Some((guid, data)) = picker.imported
        && guid == car.guid && data.model == model {
        options.push(Origin::File(data));
    }
    if !options.contains(origin) {
        *origin = Origin::Standard;
    }
    ui.add_space(6.);
    let sources: Vec<_> = options.into_iter().filter_map(|option| {
        let title = if let Origin::Parked(donor) = option {
            format!("Parked · {}", overview.car(donor.guid)?.title)
        } else {
            label(option).to_owned()
        };
        Some((option, title))
    }).collect();
    let now = sources.iter().find(|(option, _)| option == origin).map_or_else(|| label(*origin).to_owned(), |(_, title)| title.clone());
    studio_ui::chooser(ui, ("paint-origin", car.guid), &now, "Paint source", false, |ui| {
        let mut done = false;
        studio_ui::tile_grid(ui, ("paint-origins", car.guid), sources.len(), 260., studio_ui::CHOICE_HEIGHT, 200., |ui, i, width| {
            let (option, title) = &sources[i];
            if studio_ui::choice_tile(ui, width, title, "", "", origin == option).on_hover_text(title).clicked() {
                *origin = *option;
                done = true;
            }
        });
        done
    });
    ui.weak(match origin {
        Origin::File(_) => "Uses the paint loaded from your file. Reload it to pick up later changes.",
        Origin::Paid => "Refit a purchased color or finish without changing the other group.",
        Origin::Expand => {
            "Open a fitted preset as individual layers, then customize it in Packed paint."
        }
        _ => "Restore just the layers you want from this model. Every change has a review step.",
    });
    let mut picked = None;
    for (field, scopes) in [
        (1, &[Scope::Body, Scope::Base, Scope::Shine][..]),
        (2, &[Scope::Finish][..]),
    ] {
        if matches!(origin, Origin::Expand)
            && !group(&car.words, field).is_ok_and(|g| g.direct.is_some())
        {
            continue;
        }
        if matches!(origin, Origin::Paid) && old[field - 1].is_none() {
            continue;
        }
        let req = Request {
            origin: *origin,
            scope: scopes[0],
        };
        let main = plan_with_source(&car.words, model, old, req, Some(&picker.manual));
        studio_ui::accent_card(ui, if field == 1 { ICE } else { PINK }, |ui| {
            ui.label(
                egui::RichText::new(["Body color", "Finish"][field - 1])
                    .font(studio_ui::display(20.)),
            );
            ui.columns(2, |cols| {
                for (i, col) in cols.iter_mut().enumerate() {
                    col.colored_label(
                        if i == 0 { MUTED } else { ICE },
                        if i == 0 { "Fitted" } else { label(*origin) },
                    );
                    let w = if i == 0 {
                        &car.words
                    } else {
                        match &main {
                            Ok(result) => &result.words,
                            Err(e) => {
                                col.weak(e);
                                continue;
                            }
                        }
                    };
                    if field == 1
                        && let Some(sample) = Sample::read(w, 1)
                    {
                        sample.colors(col);
                    }
                    col.label(summary(w, field));
                }
            });
            ui.horizontal_wrapped(|ui| {
                for &scope in scopes {
                    if matches!(origin, Origin::Paid | Origin::Expand) && scope != scopes[0] {
                        continue;
                    }
                    let r = Request {
                        origin: *origin,
                        scope,
                    };
                    let result = plan_with_source(&car.words, model, old, r, Some(&picker.manual));
                    let b = ui.add_enabled(result.is_ok(), egui::Button::new(scope.title()));
                    if b.clicked() {
                        picked = Some(Choice::Restore(r));
                    }
                    if let Err(e) = result {
                        b.on_disabled_hover_text(e);
                    }
                }
            });
        });
    }
    if let Ok(channels) = finish_channels(&car.words) {
        let header = egui::CollapsingHeader::new("Choose a replacement finish")
            .id_salt(("replacement-finish", car.guid));
        #[cfg(feature = "ui-capture")]
        let header =
            if std::env::var("VICE_STUDIO_PREVIEW_PAGE").as_deref() == Ok("Replacement finish") {
                picker.family = 1;
                header.default_open(true)
            } else {
                header
            };
        header.show(ui,|ui|{
            ui.label("Replace the finish and keep the body colors. The review shows any purchase that will be unlinked.");
            ui.checkbox(&mut picker.derived,"Include derived layers · experimental");
            let options=paint::replacement_finishes(&channels,picker.derived);
            let mut selected=None;
            paint::Panel::finish_picker(ui,&mut picker.family,true,&channels,&options,&mut selected,Sample::read(&car.words,1).and_then(|s|s.rgb()));
            if let Some(key)=selected {
                let derived=!paint::replacement_finishes(&channels,false).contains(&key);
                picked=Some(Choice::Restore(Request{origin:Origin::FinishLayers(key,derived),scope:Scope::Finish}));
            }
            if picker.derived{ui.weak("* Some values are inferred. In-game appearance is unverified.");}
        });
    }
    picked
}

#[cfg(test)]
#[path = "garage_paint_restore_tests.rs"]
mod tests;

// Capture both compact products and each ordered paint layer. The donor's
// unrelated parts do not affect any of the four restore operations.
fn restore_projection(words: &[u32]) -> Vec<u32> {
    words.iter().copied().filter(|word| {
        paint::body_site(*word, false).is_some() || paint::body_site(*word, true).is_some()
            || shop::mounted_product(*word).is_some_and(|product| matches!(product.slot, shop::BODY | shop::FINISH))
    }).collect()
}

#[cfg(feature = "private-comparison-tests")]
#[test]
fn paint_restore_native_donors_cover_the_prior_ordered_effects() {
    use std::collections::{BTreeMap, BTreeSet};

    let color_or_finish = |word: u32, finish: bool| {
        paint::body_site(word, finish).is_some() || shop::mounted_product(word)
            .is_some_and(|product| product.slot == if finish { shop::FINISH } else { shop::BODY })
    };
    let mut native = BTreeMap::<u32, Vec<(&'static str, &'static [u32], Vec<u32>)>>::new();
    for (model, name, words) in stock::glass_sources() {
        native.entry(model).or_default().push((name, words, restore_projection(words)));
    }
    let prior = stock::legacy_appearance_sources().collect::<Vec<_>>();
    let mut seen = BTreeSet::new();
    let mut matched = [0; 3];
    let mut counts = [0; 3];
    let mut write_cases = 0;
    let mut parked_cases = 0;
    for (model, _, old) in prior {
        let projection = restore_projection(old);
        for (i, finish) in [None, Some(false), Some(true)].into_iter().enumerate() {
            let wanted: Vec<_> = projection.iter().copied()
                .filter(|&word| finish.is_none_or(|finish| color_or_finish(word, finish))).collect();
            if wanted.is_empty() || !seen.insert((model, i, wanted.clone())) { continue; }
            counts[i] += 1;
            let result = native.get(&model).into_iter().flatten().find(|(_, _, candidate)| candidate.iter().copied()
                .filter(|&word| finish.is_none_or(|finish| color_or_finish(word, finish))).eq(wanted.iter().copied()));
            let Some((name, source, _)) = result else {
                if i != 0 { continue; }
                let donor = ParkedPaint::new(77, model, old).unwrap();
                assert_eq!(donor.projection(), wanted);
                if let Some(current) = stock::standard_parts(model) {
                    for scope in [Scope::Base, Scope::Shine] {
                        if let Ok(expected) = project(current, old, scope)
                            && expected != current {
                            let request = Request { origin: Origin::Parked(donor), scope };
                            assert_eq!(plan(current, model, [None; 3], request).unwrap().words, expected);
                            parked_cases += 1;
                        }
                    }
                }
                continue;
            };
            matched[i] += 1;
            if i != 0 { continue; }
            let Some(current) = stock::standard_parts(model) else { continue; };
            for scope in [Scope::Body, Scope::Base, Scope::Shine, Scope::Finish] {
                if let Ok(expected) = project(current, old, scope) {
                    assert_eq!(project(current, source, scope).unwrap(), expected, "{model:08X} {name}");
                    if expected != current && matches!(scope, Scope::Base | Scope::Shine) {
                        let result = plan(current, model, [None; 3], Request { origin: Origin::Variant(name), scope });
                        assert_eq!(result.unwrap().words, expected, "{model:08X} {name}");
                        write_cases += 1;
                    }
                }
            }
        }
    }
    println!("Native paint projection coverage (all, body, finish): {matched:?} of {counts:?}, {write_cases} exact restore plans, {parked_cases} more via explicit parked sources");
    assert!(write_cases > 0 && parked_cases > 0);
}

#[cfg(feature = "private-comparison-tests")]
#[test]
fn parked_paint_donor_applies_only_the_reviewed_scope() {
    let model = game_hash("boxville");
    let mut save = stock::bridge_donor_fixture();
    let supplying = stock::park_bridge_donor(&mut save, model, "Boxville (mission version b0fa08f4, config 0)").unwrap();
    let before = |save: &Save| {
        let (inv, cars) = garage(save).unwrap();
        Overview::read(save, &inv, &cars).unwrap()
    };
    let original = before(&save);
    let donor_words = &original.car(supplying).unwrap().words;
    let (receiving, scope, mut expected) = stock::glass_sources().filter(|&(owner, _, _)| owner == model)
        .filter_map(|(_, _, candidate)| [Scope::Base, Scope::Shine, Scope::Finish].into_iter()
            .find_map(|scope| project(candidate, donor_words, scope).ok().filter(|next| next != candidate)
                .map(|next| (candidate, scope, next))))
        .find_map(|(candidate, scope, expected)| stock::park_native_appearance_sample(&mut save, model, candidate, "AP REC")
            .map(|guid| (guid, scope, expected))).unwrap();
    expected.retain(|word| !is_fixed_plate_id(*word));
    let overview = before(&save);
    let car = overview.car(receiving).unwrap();
    let donor = overview.car(supplying).unwrap();
    let donor_raw = donor.raw.clone();
    let request = Request { origin: Origin::Parked(ParkedPaint::read(car, donor).unwrap()), scope };
    let inventory = save.section_bytes(INV).unwrap().to_vec();
    super::apply(&mut save, car, Choice::Restore(request)).unwrap();
    let checkout = Save::load(&save.bytes()).unwrap();
    let after = before(&checkout);
    assert_eq!(after.car(receiving).unwrap().words, expected);
    assert_eq!(after.car(supplying).unwrap().raw, donor_raw);
    assert_eq!(checkout.section_bytes(INV).unwrap(), inventory);
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct ParkedPaint {
    guid: u64,
    model: u32,
    words: [u32; 11],
    count: u8,
}

impl ParkedPaint {
    fn read(car: &Vehicle, donor: &Vehicle) -> Option<Self> {
        let model = car.model?;
        if car.guid == donor.guid || donor.model != Some(model) || !donor.appearance_editable() {
            return None;
        }
        Self::new(donor.guid, model, &donor.words)
    }

    fn new(guid: u64, model: u32, words: &[u32]) -> Option<Self> {
        let projection = restore_projection(words);
        let mut result = Self { guid, model, words: [0; 11], count: projection.len().try_into().ok()? };
        if projection.is_empty() { return None; }
        result.words.get_mut(..projection.len())?.copy_from_slice(&projection);
        Some(result)
    }

    fn projection(&self) -> &[u32] {
        &self.words[..usize::from(self.count)]
    }
}

#[cfg_attr(not(feature = "private-comparison-tests"), ignore = "requires external comparison data")]
#[test]
fn paint_from_file_round_trip() {
    let bytes = std::fs::read(std::env::var_os("RANGE_WITNESSES").unwrap()).unwrap();
    let cases = serde_json::from_slice::<serde_json::Value>(&bytes).unwrap();
    let root = tempfile::tempdir().unwrap();
    let path = root.path().join("paint.json");
    let mut counts = [0; 4];
    let mut models = std::collections::BTreeSet::new();
    let mut unmatched = 0;
    for case in cases["cases"].as_array().unwrap() {
        let selected=&case["packed_selection"];
        let model = selected["model"].as_u64().unwrap() as u32;
        let file=serde_json::json!({"version":1,"label":"Paint","packed":selected});
        std::fs::write(&path,serde_json::to_vec(&file).unwrap()).unwrap();
        let source=stock::packed_source(&path,model).unwrap();
        let projected=restore_projection(&source);
        if !stock::glass_sources().any(|(owner,_,v)|owner==model && restore_projection(v)==projected){unmatched+=1;}
        let mut done=[false;4];
        for (_,_,candidate) in stock::glass_sources().filter(|(owner,_,_)|*owner==model) {
            if done.iter().all(|x|*x){break}
            let Some((base,guid))=stock::native_appearance_sample(model,candidate) else {continue};
            let before=|s:&Save| {
                let (inv,cars)=garage(s).unwrap();
                Overview::read(s,&inv,&cars).unwrap()
            };
            let mut base=base;
            let overview=before(&base);
            let car=overview.car(guid).unwrap();
            let mut words=car.words.clone();
            for word in &mut words {
                for (finish, keys) in [(false, ["medium_pink","bright_blue"]), (true, ["gloss","colorshift"])] {
                    if let Some(site)=paint::body_site(*word,finish) {
                        *word=keys.into_iter().map(|k|paint::body_layers(k,finish).unwrap().0[site])
                            .find(|v|!source.contains(v)).unwrap_or(*word);
                    }
                }
            }
            let (_,cars)=garage(&base).unwrap();
            let mut record=car.appearance_record(&cars).unwrap().clone();
            record.set_words(&words).unwrap();
            record.write(&mut base).unwrap();
            let overview=before(&base);
            let car=overview.car(guid).unwrap();
            let Some(data)=ParkedPaint::new(guid,model,&source) else {continue};
            for (i,scope) in [Scope::Body,Scope::Base,Scope::Shine,Scope::Finish].into_iter().enumerate(){
                if done[i]{continue}
                let req=Request{origin:Origin::File(data),scope};
                let result=plan(&car.words,model,[None;3],req);
                let Ok(expected)=result else {continue};
                let parked=plan(&car.words,model,[None;3],Request{origin:Origin::Parked(data),scope}).unwrap();
                assert_eq!(parked.words,expected.words);
                assert_eq!(parked.purchases,expected.purchases);
                if matches!(scope, Scope::Base | Scope::Shine) {
                    assert_eq!(expected.words,project(&car.words,&source,scope).unwrap());
                }else{
                    let f=scope.field();
                    if let Ok(src)=sites(&source,f){
                        let dst=sites(&expected.words,f).unwrap();
                        for (i,slot) in dst.into_iter().enumerate(){
                            if let Some(at)=slot {assert_eq!(expected.words[at],source[src[i].unwrap()]);}
                        }
                    }else{
                        assert_eq!(Sample::read(&expected.words,f), Sample::read(&source,f));
                    }
                }
                let mut bad=data;
                bad.guid ^= 1;
                let wrong=Request{origin:Origin::File(bad),scope};
                let mut save=base.clone();
                assert!(super::apply(&mut save, car, Choice::Restore(wrong)).is_err());
                assert_eq!(save.bytes(),base.bytes());
                super::apply(&mut save, car, Choice::Restore(req)).unwrap();
                let reopened=Save::load(&save.bytes()).unwrap();
                let after=before(&reopened);
                assert_eq!(after.car(guid).unwrap().words,expected.words);
                for other in overview.vehicles.iter().filter(|c|c.guid!=guid){
                    assert_eq!(after.car(other.guid).unwrap().raw,other.raw);
                }
                assert_eq!(reopened.section_bytes(INV).unwrap(),base.section_bytes(INV).unwrap());
                counts[i]+=1;
                models.insert(model);
                done[i]=true;
            }
        }
        if !done.iter().all(|v|*v){
            println!("incomplete {model:08x}: {done:?}, {} source paint words, {} model sources",projected.len(),stock::glass_sources().filter(|(m,_,_)|*m==model).count());
            assert_eq!(model,game_hash("apc"));
        }
    }
    println!("file paint edits {:?}, {} model IDs, {} source profiles outside default menu",counts,models.len(),unmatched);
    assert_eq!(counts,[56;4]);
}


#[cfg(test)]
#[test]
fn emergency_candidate_local_restore_reloads_a_matching_native_model_and_fingerprint() {
    let name = "Valiant Tempesta";
    let (model, _, words) = stock::glass_sources().find(|(_, title, _)| *title == name).unwrap();
    let local = stock::LocalAppearance::read(model, name.to_owned(), words.to_vec());
    let key = local.key;
    let rows = [local];
    let current = stock::standard_parts(model).unwrap();
    for scope in [Scope::Body, Scope::Base, Scope::Shine, Scope::Finish] {
        let manual = Request { origin: Origin::Manual(key), scope };
        let factory = Request { origin: Origin::Variant(name), scope };
        let state = |result: Result<Refinish, String>| result.map(|out| (out.words, out.purchases));
        assert_eq!(
            state(plan_with_source(current, model, [None; 3], manual, Some(&rows))),
            state(plan(current, model, [None; 3], factory))
        );
        assert!(plan_with_source(current, model, [None; 3], manual, Some(&[]))
            .is_err_and(|error| error.contains("changed")));
        assert!(plan_with_source(current, model.wrapping_add(1), [None; 3], manual, Some(&rows))
            .is_err_and(|error| error.contains("changed")));
    }
}
