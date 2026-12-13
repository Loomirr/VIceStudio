//! Recover the fitted paint AND the associated shop rows from one story vehicle.
//! Source files are read-only. A saved association is never a global shop recipe.
use super::*;
#[path="garage_layer_history.rs"]
mod layers;
use crate::{
    package::{Package, SlotInfo},
    session::Source,
    studio_ui::{self, ICE, MUTED, PINK},
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Paint {
    layers: layers::Snapshot,
    slot: usize,
    guid: u64,
    model: u32,
    samples: [Option<Sample>; 2],
    paid: Purchases,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Scope {
    Sampler(layers::Mix),
    Layers(u16),
    Color,
    Finish,
    Both,
}
impl Scope {
    fn includes(self, i: usize) -> bool {
        if matches!(self,Self::Layers(_) | Self::Sampler(_)){return false;}
        self == Self::Both || (i == 0) == (self == Self::Color)
    }
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Request {
    from: Paint,
    scope: Scope,
}
impl Request {
    pub(super) fn title(self) -> &'static str {
        match self.scope {
            Scope::Sampler(_) => "Review sampled paint",
            Scope::Layers(_) => "Recover selected paint layers",
            Scope::Color => "Recover body color",
            Scope::Finish => "Recover finish",
            Scope::Both => "Recover both paint groups",
        }
    }
    pub(super) fn note(self) -> &'static str {
        if self.is_layers(){return "Only selected values change. A body purchase is removed if the new layers no longer match it. The source vehicle keeps its purchases.";}
        if self.observed() {
            "Experimental. These finish layers and purchase occur together in this source. The exact shop mapping is unknown. Test a spare copy."
        } else {
            "Copies only the chosen paint and its purchase state. An empty source purchase clears the matching target purchase. Check on a spare copy."
        }
    }
    pub(super) fn is_layers(self)->bool{matches!(self.scope,Scope::Layers(_) | Scope::Sampler(_))}
    fn observed(self) -> bool {
        self.scope.includes(1)
            && self.from.paid[2].is_none()
            && matches!(self.from.samples[1], Some(Sample::Finish(_)))
            && self.from.paid[1]
                .is_some_and(|id| matches!(shop_sample(id, 2), Ok((Sample::Direct(_), _))))
    }
}

fn same_roles(a: Sample, b: Sample, field: usize) -> bool {
    let mut x = a.words().to_vec();
    let mut y = b.words().to_vec();
    if Sample::read(&x, field) != Some(a) || Sample::read(&y, field) != Some(b) {
        return false;
    }
    x.sort_unstable();
    y.sort_unstable();
    x == y
}

pub(super) fn plan(
    words: &[u32],
    model: u32,
    old: Purchases,
    request: Request,
) -> Result<Refinish, String> {
    let Request { from, scope } = request;
    if let Scope::Sampler(mix) = scope {
        return mix.plan(words,old,from);
    }
    if let Scope::Layers(mask)=scope {
        return layers::plan(words,old,from,mask);
    }
    let mut paid = old;
    let mut changes = [None; 3];
    if scope != Scope::Both && (from.paid[2].is_some() || old[2].is_some()) {
        return Err(
            "A basic respray covers both groups. Use Both or remove the coat first.".into(),
        );
    }
    if scope == Scope::Both {
        paid[2] = from.paid[2];
    }
    for i in 0..2 {
        if !scope.includes(i) {
            continue;
        }
        let field = i + 1;
        let sample =
            from.samples[i].ok_or("The source has incomplete or overlapping paint layers.")?;
        if let Some(id) = from.paid[i]
            && shop::find(SLOTS[i], id).is_none()
        {
            return Err("Unknown source purchase.".into());
        }
        if let Some(id) = from.paid[2] {
            let key = if i == 0 {
                basic_color(id).ok_or(LAYOUT)?
            } else {
                "bad_spray_gloss"
            };
            if !same_roles(sample, layered(key, field).ok_or(LAYOUT)?.0, field) {
                return Err("The basic coat and fitted layers disagree.".into());
            }
        } else if let Some(id) = from.paid[i] {
            let matches =
                links::matches(sample.words(), field).is_some_and(|ids| ids.contains(&id));
            if !matches && !(i == 1 && request.observed() && from.model == model) {
                return Err("The source purchase and paint don’t match a known recipe. Unmapped pairs require the same vehicle model.".into());
            }
        }
        changes[field] = Some(Pick::Paint(sample));
        paid[i] = from.paid[i];
    }
    let after = match replace(words, model, changes, true) {
        Err(e) if e == FITTED && paid != old => words.to_vec(),
        result => result?,
    };
    if after.len() > 65535 {
        return Err(LAYOUT.into());
    }
    for i in 0..2 {
        if scope.includes(i)
            && !same_roles(
                Sample::read(&after, i + 1).ok_or(LAYOUT)?,
                from.samples[i].ok_or(LAYOUT)?,
                i + 1,
            )
        {
            return Err(LAYOUT.into());
        }
    }
    // Explicitly preserve every opaque word, wheel, tint and unselected layer, in order.
    let rest = |parts: &[u32]| -> Result<Vec<u32>, String> {
        let mut except = BTreeSet::new();
        for i in 0..2 {
            if scope.includes(i) {
                except.extend(group(parts, i + 1)?.sites);
            }
        }
        Ok(parts
            .iter()
            .enumerate()
            .filter_map(|(i, &w)| (!except.contains(&i)).then_some(w))
            .collect())
    };
    if rest(words)? != rest(&after)? {
        return Err("A part outside the requested paint group changed.".into());
    }
    Ok(Refinish {
        words: after,
        purchases: paid,
    })
}

struct Row {
    glass: Option<tint::SavedGlass>,
    source: Paint,
    title: String,
    plate: String,
    slot: String,
    search: String,
}
fn label(slot: &SlotInfo) -> String {
    let time = slot
        .timestamp
        .and_then(|t| chrono::DateTime::from_timestamp(t, 0))
        .map(|t| {
            t.with_timezone(&chrono::Local)
                .format("%b %d, %Y  %H:%M:%S")
                .to_string()
        })
        .unwrap_or_else(|| "Time unknown".into());
    format!(
        "{}  ·  {}  ·  {time}",
        crate::privacy::slot(&slot.name),
        slot.mission.as_deref().unwrap_or("Story save")
    )
}
fn read(package: &Package, index: usize) -> Result<(Vec<Row>, usize), String> {
    let name = label(package.slots.get(index).ok_or(LAYOUT)?);
    let save = Save::load(&package.read_slot(index)?)?;
    let (inv, cars) = garage(&save)?;
    let ov = Overview::read(&save, &inv, &cars)?;
    let mut skipped = 0;
    let mut rows = vec![];
    for car in &ov.vehicles {
        let Some((model, record)) = car.model.zip(car.appearance_record(&cars)) else {
            skipped += 1;
            continue;
        };
        let Ok(paid) = look::verify_inventory(car, model, Some(&inv)) else {
            skipped += 1;
            continue;
        };
        let samples = [1, 2].map(|f| Sample::read(&car.words, f));
        let layers=layers::Snapshot::read(&car.words);
        if samples == [None, None] && layers.is_empty() {
            skipped += 1;
            continue;
        }
        let plate = record.plate();
        let title = match car.storage() {
            Some(place) => format!("{}  ·  {place}",car.title),
            None => car.title.clone(),
        };
        let source = Paint {
            layers,
            slot: index,
            guid: car.guid,
            model,
            samples,
            paid,
        };
        let purchase = paid
            .iter()
            .enumerate()
            .filter_map(|(i, &item)| shop::find(SLOTS[i], item?).map(|p| p.name))
            .collect::<Vec<_>>()
            .join(" ");
        let glass = tint::SavedGlass::read(car);
        let search = format!(
            "{} {} {} {} {} {} {} {} {}",
            layers.search(),
            glass.as_ref().map_or_else(String::new,tint::SavedGlass::label),
            tint::mounted_summary(&car.words).unwrap_or_default(),
            title,
            plate,
            name,
            purchase,
            restore::summary(&car.words, 1),
            restore::summary(&car.words, 2)
        )
        .to_lowercase();
        rows.push(Row {
            glass,
            source,
            title,
            plate,
            slot: name.clone(),
            search,
        });
    }
    Ok((rows, skipped))
}

#[derive(Default)]
pub(super) struct Browser {
    external: Option<Source>,
    rows: Vec<Row>,
    scanned: usize,
    skipped: usize,
    errors: Vec<String>,
    query: String,
    all_models: bool,
    glass_models: bool,
    page: usize,
    confirmed: bool,
    glass_review: Option<glass_review::Review>,
    mode: Mode,
    layer_picker: layers::Picker,
    sampler: layers::Sampler,
}
#[derive(Clone, Copy, Default, PartialEq, Eq)]
enum Mode {
    #[default]
    Paint,
    Layers,
    Sampler,
    Glass,
}
#[path="garage_glass_review.rs"]
mod glass_review;
type Input<'a> = Option<(&'a Package, usize)>;
impl Browser {
    fn input<'a>(&'a self, current: Input<'a>) -> Option<&'a Package> {
        self.external
            .as_ref()
            .map(|s| &s.package)
            .or_else(|| current.map(|(p, _)| p))
    }
    fn scan_next(&mut self, current: Input<'_>) {
        let Some(package) = self.input(current) else {
            return;
        };
        if self.scanned >= package.slots.len() {
            return;
        }
        match read(package, self.scanned) {
            Ok((more, skipped)) => {
                self.rows.extend(more);
                self.skipped += skipped;
            }
            Err(e) => self
                .errors
                .push(format!("Slot {} · {}", self.scanned+1, crate::privacy::message(&e))),
        }
        self.scanned += 1;
    }
    pub(super) fn verify(&self, current: Input<'_>, request: Request) -> Result<(), String> {
        if request.observed() && !self.confirmed {
            return Err("Confirm this experimental pair first.".into());
        }
        let (rows, _) = read(self.input(current).ok_or(LAYOUT)?, request.from.slot)?;
        if rows.iter().filter(|row| row.source == request.from).count() != 1 {
            return Err("The source paint changed. Reopen the reference save.".into());
        }
        Ok(())
    }
    pub(super) fn review(&mut self, ui: &mut egui::Ui, request: Request, before:&[u32]) -> bool {
        let Some(row) = self.rows.iter().find(|r| r.source == request.from) else {
            return false;
        };
        ui.colored_label(
            ICE,
            format!("{}  ·  {}  /  {}", row.title, row.plate, row.slot),
        );
        if let Scope::Layers(mask)=request.scope {
            layers::comparison(ui,before,request.from.layers,mask);
        }
        if let Scope::Sampler(mix)=request.scope {
            return mix.review(ui,before,request.from);
        }
        if request.observed() {
            ui.colored_label(
                PINK,
                "Saved together on this model. No verified finish recipe.",
            );
            ui.checkbox(
                &mut self.confirmed,
                "Test this saved pairing on a spare copy",
            );
            self.confirmed
        } else {
            true
        }
    }
}
impl Browser {
    pub(super) fn show(
        &mut self,
        ui: &mut egui::Ui,
        car: &Vehicle,
        old: Purchases,
        current: Input<'_>,
    ) -> Option<Choice> {
        let model = car.model?;
        ui.horizontal_wrapped(|ui| {
            if ui.button("Open reference…").clicked()
                && let Some(path) = rfd::FileDialog::new().pick_file()
            {
                match Source::open(&path) {
                    Ok(src) => {
                        *self = Self {
                            external: Some(src),
                            mode: self.mode,
                            ..Self::default()
                        }
                    }
                    Err(e) => self.errors.push(format!("Couldn’t switch files. {e}")),
                }
            }
            if self.external.is_some() && ui.button("Use open save").clicked() {
                *self = Self { mode: self.mode, ..Self::default() };
            }
            ui.colored_label(
                ICE,
                self.external
                    .as_ref()
                    .map_or("Original slots", |s| s.visible_name()),
            );
        });
        ui.horizontal_wrapped(|ui| {
            for (tab,name) in [(Mode::Paint,"Paint"),(Mode::Layers,"Individual layers"),(Mode::Sampler,"Sampler"),(Mode::Glass,"Window tint")] {
                if ui.selectable_value(&mut self.mode,tab,name).changed() { self.page=0; self.layer_picker=Default::default(); self.sampler=Default::default(); }
            }
        });
        let glass_only=self.mode==Mode::Glass;
        ui.weak(match self.mode {
            Mode::Glass=>"Choose a car to compare its tint with yours.",
            Mode::Layers=>"Select saved values to copy. Paint numbers match the save. Panel locations vary by model.",
            Mode::Sampler=>"Pick a saved color or finish, then choose where to apply it. Panel locations vary by car.",
            Mode::Paint=>"Recover paint from an original slot or another decrypted save."
        });
        let total = self.input(current).map_or(0, |p| p.slots.len());
        if self.scanned < total {
            self.scan_next(current);
            ui.ctx().request_repaint();
        }
        if !self.errors.is_empty() {
            ui.colored_label(PINK, &self.errors[0])
                .on_hover_text(self.errors.join("\n"));
        }
        if total == 0 {
            ui.label("Open a decrypted ZIP or story file to see its vehicles.");
            return None;
        }
        if self.scanned < total {
            ui.label(format!("Reading slots  ·  {} / {total}", self.scanned));
            return None;
        }
        ui.horizontal_wrapped(|ui| {
            if ui
                .add(
                    egui::TextEdit::singleline(&mut self.query)
                        .desired_width(220.)
                        .hint_text(if glass_only {"Car, plate, mission or shade"} else {"Car, plate, mission or paint"}),
                )
                .changed()
            {
                self.page = 0;
            }
            if ui
                .checkbox(if glass_only { &mut self.glass_models } else { &mut self.all_models }, "Include other models")
                .changed()
            {
                self.page = 0;
            }
        });
        let q = self.query.trim().to_lowercase();
        if glass_only && self.glass_models {
            ui.weak("Other models appear only when their tint is compatible.");
        }
        let mut rows: Vec<_> = self
            .rows
            .iter()
            .filter(|r| r.search.contains(&q) && (r.source.model == model || if glass_only {
                self.glass_models && r.glass.as_ref().and_then(|g| g.for_vehicle(car))
                    .is_some_and(|g| g.plan(car).is_ok())
            } else { self.all_models }))
            .collect();
        let fitted = matches!(self.mode, Mode::Layers | Mode::Sampler).then(|| layers::Snapshot::read(&car.words));
        if self.mode == Mode::Sampler {
            self.sampler.settings(ui);
        }
        rows.sort_by_cached_key(|r| {
            (
                fitted.is_some_and(|s| if self.mode == Mode::Sampler {
                    !self.sampler.compatible(s,old,r.source)
                } else {s.available(r.source.layers,old[2].is_some() || r.source.paid[2].is_some()) == 0}),
                r.source.model != model,
                r.source.guid != car.guid,
                !(self.external.is_none() && current.is_some_and(|(_, ix)| ix == r.source.slot)),
            )
        });
        const COUNT: usize = 3;
        let pages = rows.len().div_ceil(COUNT).max(1);
        self.page = self.page.min(pages - 1);
        ui.horizontal_wrapped(|ui| {
            let noun = if total == 1 { "slot" } else { "slots" };
            ui.colored_label(
                MUTED,
                format!("{} matching  ·  {total} {noun} scanned", rows.len()),
            );
            if self.skipped > 0 {
                ui.weak(format!("{} skipped", self.skipped)).on_hover_text(
                    "These cars lack a linked vehicle record, readable inventory or mapped paint.",
                );
            }
            if pages > 1 {
                if ui
                    .add_enabled(self.page > 0, egui::Button::new("Previous"))
                    .clicked()
                {
                    self.page -= 1;
                }
                ui.label(format!("{} / {pages}", self.page + 1));
                if ui
                    .add_enabled(self.page + 1 < pages, egui::Button::new("Next"))
                    .clicked()
                {
                    self.page += 1;
                }
            }
        });
        if rows.is_empty() {
            ui.label(if glass_only {"No matching tint. Clear the search or open another save."} else {"No matches. Clear the search or include other models."});
        }
        let mut selected = None;
        for row in rows.into_iter().skip(COUNT * self.page).take(COUNT) {
            let from = row.source;
            ui.push_id((from.slot, from.guid), |ui| {
                studio_ui::accent_card(ui, if from.model == model { ICE } else { PINK }, |ui| {
                    ui.horizontal_wrapped(|ui| {
                        ui.strong(&row.title);
                        ui.colored_label(ICE, &row.plate);
                        ui.colored_label(MUTED, &row.slot);
                    });
                    if self.mode==Mode::Layers {
                        if let Some(request)=self.layer_picker.card(ui,car,from,old){selected=Some(Choice::History(request));}
                        return;
                    }
                    if self.mode==Mode::Sampler {
                        if let Some(request)=self.sampler.card(ui,car,from,old){selected=Some(Choice::History(request));}
                        return;
                    }
                    if glass_only {
                        glass_review::card(ui,row,car,&mut self.glass_review);
                        return;
                    }
                    if let Some(s) = from.samples[0] {
                        s.colors(ui);
                    }
                    ui.horizontal_wrapped(|ui| {
                        for (i, s) in from.samples.iter().enumerate() {
                            ui.colored_label(MUTED, SLOT_LABELS[i]);
                            ui.label(s.map_or_else(|| "Unavailable".into(), |s| s.label(i + 1)));
                        }
                    });
                    let paired = Request {
                        from,
                        scope: Scope::Finish,
                    }
                    .observed();
                    if from.paid.iter().any(Option::is_some) {
                        ui.horizontal_wrapped(|ui| {
                            ui.weak("Purchases");
                            for (i, &id) in from.paid.iter().enumerate() {
                                if id.is_some() {
                                    ui.label(panel::purchase_label(i, id, paired));
                                }
                            }
                        });
                    }
                    if paired {
                        ui.colored_label(PINK, "Experimental finish pairing  ·  same model only");
                    }
                    if from.paid[2].is_some() || old[2].is_some() {
                        ui.weak("Basic respray covers both groups.");
                    }
                    let mut available = false;
                    let mut reason = None;
                    ui.horizontal_wrapped(|ui| {
                        for (scope, name) in [
                            (Scope::Color, "Color only"),
                            (Scope::Finish, "Finish only"),
                            (Scope::Both, "Both"),
                        ] {
                            let request = Request { from, scope };
                            let check = plan(&car.words, model, old, request);
                            available |= check.is_ok();
                            let response = ui.add_enabled(check.is_ok(), egui::Button::new(name));
                            if let Err(e) = check {
                                response.on_disabled_hover_text(&e);
                                reason = Some(e);
                            } else if response.clicked() {
                                selected = Some(Choice::History(request));
                            }
                        }
                    });
                    if !available && let Some(reason) = reason {
                        ui.colored_label(ICE, reason);
                    }
                })
            });
        }
        if selected.is_some() {
            self.confirmed = false;
        }
        #[cfg(feature="ui-capture")]
        if glass_only && matches!(std::env::var("VICE_PREVIEW_GLASS_HISTORY").as_deref(),Ok("review"|"original"|"sample"|"single")) {
            let cross = matches!(std::env::var("VICE_PREVIEW_GLASS_HISTORY").as_deref(),Ok("sample"|"single"));
            self.glass_models = cross;
            self.glass_review=self.rows.iter().filter(|r| (r.source.model != model)==cross)
                .find_map(|row|glass_review::Review::open(row,car));
            if std::env::var("VICE_PREVIEW_GLASS_HISTORY").as_deref()==Ok("single")
                && let Some(review) = self.glass_review.as_mut() {let _ = review.choose(car, 2);}
            if self.glass_review.is_some(){ui.ctx().request_repaint();}
        }
        selected
    }
}
#[cfg(test)]
#[path = "garage_paint_history_tests.rs"]
mod tests;
