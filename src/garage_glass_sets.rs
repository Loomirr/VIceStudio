//! Compare complete, same-model groups. Four candidate fields occupy
//! different positions across recipes. Never copy a range between vehicles.
use super::*;
use studio_ui::{AMBER, MUTED, WHITE};

#[cfg(test)]
#[path = "garage_glass_sets_tests.rs"]
mod tests;

// Relative hash series, not physical labels. C's middle member has no sample.
const SERIES: [[u32; 3]; 4] = [
    [0x951d9c0c, 0x68db4388, 0xb370d8b2],
    [0x2b1c3691, 0x3d6b5b2b, 0x2fa4bf9e],
    [0x689dbdba, 0x59ac1fd7, 0x83f17461],
    [0xfcdfaa9c, 0x082dc138, 0xde6c6db6],
];

fn positions(words: &[u32]) -> Option<[usize; 4]> {
    if film::direct(words).is_some() {
        return None;
    }
    let mut slots = [None; 4];
    for (i, w) in words.iter().enumerate() {
        if *w == SERIES[2][1] {
            return None;
        }
        if let Some(at) = SERIES.iter().position(|s| s.contains(w))
            && slots[at].replace(i).is_some()
        {
            return None;
        }
    }
    let [a, b, c, d] = slots;
    Some([a?, b?, c?, d?])
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
struct Set {
    name: &'static str,
    fields: [u32; 4],
    panes: Option<[u32; 3]>,
}

fn examples(model: u32) -> &'static [Set] {
    static TABLE: LazyLock<HashMap<u32, Vec<Set>>> = LazyLock::new(|| {
        let mut map = HashMap::<u32, Vec<Set>>::new();
        for (model, name, parts) in stock::glass_sources() {
            let Some(at) = positions(parts) else { continue };
            let panes = match pane_words(parts) {
                Ok([Some(f), Some(r), Some(third)]) => Some([f, r, third]),
                Ok([None, None, None]) => None,
                _ => continue,
            };
            map.entry(model).or_default().push(Set {
                name,
                fields: at.map(|i| parts[i]),
                panes,
            });
        }
        for rows in map.values_mut() {
            rows.sort_by_key(|s| (s.fields, s.panes, s.name));
            rows.dedup_by_key(|s| (s.fields, s.panes));
            rows.sort_by_key(|s| s.name);
        }
        map
    });
    TABLE.get(&model).map_or(&[], Vec::as_slice)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Scope {
    Complete,
    Adjacent,
    Shades,
}

impl Scope {
    fn label(self) -> &'static str {
        match self {
            Self::Complete => "Complete set",
            Self::Adjacent => "Adjacent settings only",
            Self::Shades => "Shades only",
        }
    }
}

struct Layout {
    positions: [usize; 4],
    fields: [u32; 4],
    shades: Option<[usize; 3]>,
    rows: &'static [Set],
}

impl Layout {
    fn read(car: &Vehicle) -> Option<Self> {
        Self::read_layout(car, false)
    }

    fn read_layout(car: &Vehicle, parked: bool) -> Option<Self> {
        if !car.appearance_editable() {
            return None;
        }
        let words = &car.words;
        let at = positions(words)?;
        let rows = examples(car.model?);
        let fields = at.map(|i| words[i]);
        // Permit earlier mixer edits of the first two fields only on a
        // matching recorded second pair. No cross-model profile inference.
        let supported = rows.iter().any(|s| {
            s.fields == fields
                || (s.fields[2..] == fields[2..]
                    && PAIRS.contains(&[s.fields[0], s.fields[1]])
                    && PAIRS.contains(&[fields[0], fields[1]]))
        });
        let shades = match indices(words).ok()? {
            [Some(f), Some(r), Some(other), ..] => Some([f, r, other]),
            [None, None, None, ..] => None,
            _ => return None,
        };
        if !supported && !(parked && shades.is_some()) {
            return None;
        }
        Some(Self {
            positions: at,
            fields,
            shades,
            rows,
        })
    }

    fn render(&self, car: &Vehicle, source: Set, scope: Scope) -> Option<Vec<u32>> {
        if !self.rows.contains(&source) {
            return None;
        }
        self.render_effect(car, source, scope)
    }

    fn render_effect(&self, car: &Vehicle, source: Set, scope: Scope) -> Option<Vec<u32>> {
        let mut out = car.words.clone();
        if scope != Scope::Adjacent {
            let panes = source.panes?;
            if let Some(at) = self.shades {
                for (i, id) in at.into_iter().zip(panes) {
                    out[i] = id;
                }
            } else {
                // Existing pane setup validates the model, tint mount and
                // surviving auxiliary layout. Never fill a partial set.
                let links = car.appearance.get(shop::TINT)?;
                out = film::pane_options(&car.words, car.model?, links)
                    .iter()
                    .filter_map(|s| s.assemble(&car.words, car.model?, links).ok())
                    .find(|next| pane_words(next).ok() == Some(panes.map(Some)))?;
                if !out.starts_with(&car.words) || out.len() != car.words.len() + 3 {
                    return None;
                }
            }
        }
        if scope != Scope::Shades {
            for (i, id) in self.positions.into_iter().zip(source.fields) {
                out[i] = id;
            }
        }
        if positions(&out) != Some(self.positions) || out == car.words {
            return None;
        }
        if scope != Scope::Adjacent && pane_words(&out).ok()? != source.panes?.map(Some) {
            return None;
        }
        Some(out)
    }
}

pub(super) fn available(car: &Vehicle, overview: &Overview) -> bool {
    Layout::read(car).is_some_and(|layout| layout.rows.iter().any(|source| source.fields != layout.fields))
        || overview.vehicles.iter().any(|donor| [Scope::Complete, Scope::Adjacent, Scope::Shades].into_iter()
            .any(|scope| Review::from_parked(car, donor, scope, Purchase::Keep).is_some()))
}

fn parked_source(car: &Vehicle, donor: &Vehicle) -> Option<Set> {
    if car.guid == donor.guid || car.model? != donor.model? || !donor.appearance_editable() {
        return None;
    }
    let at = positions(&donor.words)?;
    let panes = match pane_words(&donor.words).ok()? {
        [Some(front), Some(rear), Some(extra)] => Some([front, rear, extra]),
        [None, None, None] => None,
        _ => return None,
    };
    Some(Set { name: "Parked same-model vehicle", fields: at.map(|i| donor.words[i]), panes })
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
enum Purchase {
    #[default]
    Keep,
    Clear,
    Match,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Review {
    guid: u64,
    model: u32,
    before: Vec<u32>,
    after: Vec<u32>,
    source: Set,
    donor: Option<u64>,
    scope: Scope,
    old: Option<u32>,
    matched: Option<u32>,
    purchase: Purchase,
    fields: [u32; 4],
    changed: usize,
}

impl Review {
    fn new(car: &Vehicle, source: Set, scope: Scope, purchase: Purchase) -> Option<Self> {
        Self::from_source(car, source, None, scope, purchase)
    }

    fn from_parked(car: &Vehicle, donor: &Vehicle, scope: Scope, purchase: Purchase) -> Option<Self> {
        Self::from_source(car, parked_source(car, donor)?, Some(donor.guid), scope, purchase)
    }

    fn from_source(car: &Vehicle, source: Set, donor: Option<u64>, scope: Scope, purchase: Purchase) -> Option<Self> {
        let layout = Layout::read_layout(car, donor.is_some())?;
        let old = film::previous(car.appearance.get(shop::TINT)?).ok()?;
        let after = if donor.is_some() { layout.render_effect(car, source, scope)? }
            else { layout.render(car, source, scope)? };
        let matched = mixer::exact_film(&after);
        match purchase {
            Purchase::Match if matched.is_none() || old == matched => return None,
            Purchase::Clear if old.is_none() || old == matched => return None,
            _ => (),
        }
        let changed = layout
            .positions
            .iter()
            .filter(|&&i| car.words[i] != after[i])
            .count();
        Some(Self {
            guid: car.guid,
            model: car.model?,
            before: car.words.clone(),
            after,
            source,
            donor,
            scope,
            old,
            matched,
            purchase,
            fields: layout.fields,
            changed,
        })
    }
    fn apply(&self, save: &mut Save, view: &Vehicle) -> Result<(), String> {
        let live = if let Some(guid) = self.donor {
            let snapshot = mixer::snapshot(save)?;
            snapshot.car(guid).and_then(|donor| Self::from_parked(view, donor, self.scope, self.purchase))
        } else {
            Self::new(view, self.source, self.scope, self.purchase)
        };
        if live.as_ref() != Some(self) {
            return Err("This vehicle changed. Review the set again.".into());
        }
        let sync = if self.purchase == Purchase::Match {
            self.matched
        } else {
            None
        };
        mixer::write_verified(
            save,
            view,
            &self.after,
            self.purchase == Purchase::Clear,
            sync,
        )
    }
}

#[derive(Default)]
pub(super) struct Browser {
    review: Option<Review>,
    approved: bool,
}

impl Browser {
    pub(super) fn pending(&self) -> bool {
        self.review.is_some()
    }

    pub(super) fn show(
        &mut self,
        ui: &mut egui::Ui,
        save: &mut Save,
        car: &Vehicle,
        overview: &Overview,
        enabled: bool,
    ) -> Option<Result<(), String>> {
        let ordinary = Layout::read(car);
        let has_factory_sets = ordinary.is_some();
        let layout = ordinary.or_else(|| Layout::read_layout(car, true))?;
        #[cfg(feature = "ui-capture")]
        if self.review.is_none()
            && std::env::var("VICE_STUDIO_PREVIEW_PAGE").as_deref() == Ok("Factory sets")
            && let Some(s) = layout.rows.iter().find(|s| s.name == "Itali RSX")
        {
            self.review = Review::new(car, *s, Scope::Complete, Purchase::Keep);
        }
        let Some(plan) = self.review.as_ref() else {
            ui.label("Compare factory versions of this model. Start with a preview.");
            ui.label("Four extra settings sit alongside the pane shades. Choose Shades only to leave these experimental settings untouched.");
            if film::previous(&car.appearance[shop::TINT]).is_err() {
                ui.colored_label(
                    AMBER,
                    "Resolve the unknown or duplicate tint purchase first.",
                );
                return None;
            }
            for &source in if has_factory_sets { layout.rows } else { &[] } {
                ui.push_id(source.name,|ui|studio_ui::surface(10).show(ui,|ui|{
                    ui.set_min_width(ui.available_width());
                    let count=source.fields.iter().zip(layout.fields).filter(|(a,b)|**a!=*b).count();
                    ui.horizontal_wrapped(|ui|{
                        ui.label(egui::RichText::new(source.name).font(studio_ui::display(18.)).color(WHITE));
                        ui.colored_label(ICE,format!("Adjacent settings  ·  {count} of 4 differ"));
                    });
                    if let Some(panes)=source.panes {ui.label(glass_summary(panes.map(Some)));}
                    else {ui.weak("This version has no recorded shades. Your panes will stay in place.");}
                    let shades=layout.render(car,source,Scope::Shades).is_some();
                    ui.horizontal_wrapped(|ui|{
                        let mut offered=false;
                        for scope in [Scope::Complete,Scope::Shades,Scope::Adjacent]{
                            if scope==Scope::Complete && (!shades||count==0){continue;}
                            let Some(preview)=Review::new(car,source,scope,Purchase::Keep) else{continue};
                            offered=true;
                            if ui.add_enabled(enabled,egui::Button::new(format!("Review {}",scope.label().to_lowercase()))).clicked(){
                                self.review=Some(preview);
                                self.approved=false;
                            }
                        }
                        if !offered {
                            if count == 0 && source.panes.is_some_and(|p|pane_words(&car.words).ok()==Some(p.map(Some))){
                                ui.colored_label(ICE,"Matches fitted glass");
                            }else{ui.weak("No compatible changes");}
                        }
                    });
                }));
            }
            let donors: Vec<_> = overview.vehicles.iter().filter(|donor| parked_source(car, donor).is_some()).collect();
            if !donors.is_empty() {
                ui.collapsing("Parked same-model vehicles", |ui| {
                    for donor in donors {
                        ui.push_id(donor.guid, |ui| {
                            ui.label(&donor.title);
                            ui.horizontal_wrapped(|ui| {
                                for scope in [Scope::Complete, Scope::Shades, Scope::Adjacent] {
                                    let Some(review) = Review::from_parked(car, donor, scope, Purchase::Keep) else { continue };
                                    if ui.add_enabled(enabled, egui::Button::new(scope.label())).clicked() {
                                        self.review = Some(review);
                                        self.approved = false;
                                    }
                                }
                            });
                        });
                    }
                });
            }
            return None;
        };
        let mut next = plan.clone();
        let mut result = None;
        let mut close = false;
        studio_ui::surface(12).show(ui,|ui|{
            ui.set_min_width(ui.available_width());
            ui.horizontal_wrapped(|ui|{
                ui.label(egui::RichText::new(plan.source.name).font(studio_ui::display(23.)).color(WHITE));
                ui.colored_label(ICE,plan.scope.label());
            });
            ui.columns(2,|cols|{
                for (col,(title,parts)) in cols.iter_mut().zip([("Fitted",&plan.before),("Preview",&plan.after)]){
                    col.strong(title);
                    if let Ok([Some(_),Some(_),Some(_)])=pane_words(parts){
                        mixer::show_film(col,parts);
                    }else{col.weak("No recorded panes");}
                }
            });
            if plan.after.len()>plan.before.len(){ui.colored_label(AMBER,"Adds three pane values from this model.");}
            ui.separator();
            ui.strong(format!("Adjacent settings  ·  {} of 4 change",plan.changed));
            if plan.changed>0 {
                for (i,(a,b)) in plan.fields.into_iter().zip(plan.source.fields).enumerate(){
                    if a==b {continue;}
                    ui.horizontal_wrapped(|ui|{
                        ui.colored_label(MUTED,format!("Field {}",['A','B','C','D'][i]));
                        ui.monospace(format!("{a:08X}"));
                        ui.colored_label(ICE,"→");
                        ui.monospace(format!("{b:08X}"));
                    });
                }
                ui.weak("These IDs occur together on the selected variant. Their visual effects are unverified.");
            }
            let name=|id:Option<u32>|id.and_then(|id|shop::find(shop::TINT,id)).map_or("None",|p|p.name);
            ui.separator();
            ui.horizontal_wrapped(|ui|{
                ui.label(format!("Tint purchase  ·  {}",name(plan.old)));
                if plan.old!=plan.matched{
                    ui.selectable_value(&mut next.purchase,Purchase::Keep,"Keep as is");
                    if plan.old.is_some(){ui.selectable_value(&mut next.purchase,Purchase::Clear,"Unlink");}
                    if plan.matched.is_some(){ui.selectable_value(&mut next.purchase,Purchase::Match,format!("Link {}",name(plan.matched)));}
                }
            });
            if next.purchase!=plan.purchase {self.approved=false;}
            if next.old.is_some() && next.old!=next.matched && next.purchase==Purchase::Keep{
                ui.colored_label(AMBER,"The current purchase may override your changes in game.");
            }
            let experimental=next.changed>0 || next.before.len()!=next.after.len();
            if experimental{ui.checkbox(&mut self.approved,"Test this experimental set on a spare copy");}
            ui.horizontal_wrapped(|ui|{
                if ui.add_enabled(enabled && (!experimental||self.approved),studio_ui::primary("Apply set to draft")).clicked(){
                    result=Some(next.apply(save,car));
                }
                close=ui.button("Back to sets").clicked();
            });
        });
        self.review = (!close && !result.as_ref().is_some_and(Result::is_ok)).then_some(next);
        result
    }
}
