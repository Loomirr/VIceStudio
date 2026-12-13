//! Refit one paint group without borrowing the rest of a car or its inventory.
use super::*;
use crate::studio_ui::{self, ICE, MUTED, PINK};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub(super) enum Origin {
    #[default]
    Standard,
    Variant(&'static str),
    Paid,
    Expand,
    FinishLayers(&'static str, bool),
}
impl Origin {
    fn title(self) -> &'static str {
        match self {
            Self::Standard => "Standard model",
            Self::Variant(title) => title,
            Self::Paid => "Saved purchases",
            Self::Expand => "Fitted presets",
            Self::FinishLayers(_, _) => "Replacement finish",
        }
    }
    fn source(self, model: u32) -> Result<&'static [u32], String> {
        match self {
            Self::Standard => {
                stock::standard_parts(model).ok_or_else(|| "No standard paint on file.".into())
            }
            Self::Variant(name) => {
                let mut matches =
                    stock::glass_sources().filter(|(m, t, _)| *m == model && *t == name);
                let (_, _, parts) = matches.next().ok_or(LAYOUT)?;
                if matches.next().is_some() {
                    return Err("Ambiguous factory variant.".into());
                }
                Ok(parts)
            }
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
        Origin::Standard | Origin::Variant(_) => {
            let source = req.origin.source(model)?;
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
    family: usize,
    derived: bool,
}

pub(super) fn show(
    ui: &mut egui::Ui,
    car: &Vehicle,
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
    let mut options = vec![Origin::Standard];
    let standard = stock::standard_parts(model);
    for (m, title, parts) in stock::glass_sources() {
        if m == model && Some(parts) != standard {
            options.push(Origin::Variant(title));
        }
    }
    if old[..2].iter().any(Option::is_some) {
        options.push(Origin::Paid);
    }
    if (1..=2).any(|field| group(&car.words, field).is_ok_and(|g| g.direct.is_some())) {
        options.push(Origin::Expand);
    }
    if !options.contains(origin) {
        *origin = Origin::Standard;
    }
    ui.add_space(6.);
    ui.horizontal_wrapped(|ui| {
        ui.colored_label(ICE, "Paint source");
        egui::ComboBox::from_id_salt("paint-origin")
            .width(224.)
            .selected_text(origin.title())
            .show_ui(ui, |ui| {
                for option in options {
                    ui.selectable_value(origin, option, option.title());
                }
            });
    });
    ui.weak(match origin {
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
        let main = plan(&car.words, model, old, req);
        studio_ui::accent_card(ui, if field == 1 { ICE } else { PINK }, |ui| {
            ui.label(
                egui::RichText::new(["Body color", "Finish"][field - 1])
                    .font(studio_ui::display(20.)),
            );
            ui.columns(2, |cols| {
                for (i, col) in cols.iter_mut().enumerate() {
                    col.colored_label(
                        if i == 0 { MUTED } else { ICE },
                        if i == 0 { "Fitted" } else { origin.title() },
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
                    let result = plan(&car.words, model, old, r);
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
            paint::Panel::finish_picker(ui,&mut picker.family,true,&channels,&options,&mut selected);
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
