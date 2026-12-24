use super::*;
use crate::studio_ui::{self, ICE, MUTED, PINK, WHITE};

const PAGE: usize = 12;

#[derive(Default)]
pub(in super::super) struct Panel {
    studio: look::Studio,
    tab: usize,
    restore_picker: restore::Picker,
    history: history::Browser,
    family: Option<&'static str>,
    finish_filter: &'static str,
    query: String,
    page: usize,
    review: Option<Review>,
    #[cfg(feature = "ui-capture")]
    capture_initialized: bool,
}

struct Review {
    guid: u64,
    key: u32,
    serial: u32,
    original: Vec<u32>,
    purchases: Purchases,
    choice: Choice,
    result: Result<Refinish, String>,
    scroll_to_review: bool,
}

impl Review {
    fn new(car: &Vehicle, model: u32, purchases: Purchases, choice: Choice) -> Self {
        Self {
            guid: car.guid,
            key: car.key,
            serial: car.serial,
            original: car.words.clone(),
            purchases,
            choice,
            result: plan(&car.words, model, purchases, choice),
            scroll_to_review: true,
        }
    }

    fn matches(&self, car: &Vehicle, current: Purchases) -> bool {
        self.guid == car.guid
            && self.key == car.key
            && self.serial == car.serial
            && self.original == car.words
            && self.purchases == current
    }
}

fn purchase_name(i: usize, id: Option<u32>) -> &'static str {
    id.and_then(|id| shop::find(SLOTS[i], id))
        .map_or("None", |p| p.name)
}

fn description(words: &[u32], field: usize) -> String {
    restore::summary(words,field)
}

fn recipe_note(choice: Choice) -> &'static str {
    match choice {
        Choice::Restore(request) => request.note(),
        Choice::History(request) => request.note(),
        Choice::Links(_) => "Changes shop records only. The fitted paint and all parts stay in place. Check persistence in game on a copy.",
        Choice::Basic(GRAY) => "Coat recorded in story saves.",
        Choice::Pair(_, _) => "Replaces both body purchases and clears any basic respray.",
        Choice::ExistingLayers(_, _) => "Changes only existing layers. Partial groups keep their purchase history.",
        Choice::Basic(_) => {
            "Coat inferred from factory colors and the recorded Pay ’n’ Spray finish."
        }
        Choice::Color(id) | Choice::Finish(id) => {
            let field = if matches!(choice, Choice::Color(_)) {
                1
            } else {
                2
            };
            match shop_sample(id, field) {
                Ok((Sample::Direct(_), _)) => {
                    "Compact preset. Check the appearance in game on a test copy."
                }
                Ok((_, true)) => "All selected body layers are recorded.",
                _ => "Some selected body layers use derived IDs.",
            }
        }
        Choice::Reveal => {
            "Rebuilds the stored color and finish. Any unpurchased setting uses the factory recipe."
        }
        Choice::Factory => {
            "Uses the model’s standard color and finish and clears all three paint purchases."
        }
    }
}

impl Panel {
    pub(in super::super) fn after_revision(&mut self) -> Self {
        // Only carry over the navigation state, never an edit or its review.
        if matches!(self.tab,4|5) && !self.pending() {
            Self { tab: self.tab, history: std::mem::take(&mut self.history), restore_picker: std::mem::take(&mut self.restore_picker), ..Self::default() }
        } else {
            Self::default()
        }
    }

    pub(in super::super) fn reviewing_tint(&self) -> bool {
        self.history.glass_pending()
    }

    pub(in super::super) fn pending(&self) -> bool {
        self.review.is_some() || self.studio.pending() || self.history.glass_pending()
    }

    pub(in super::super) fn preview(&self, original: &[u32]) -> Option<Vec<u32>> {
        if self.studio.pending() {
            return self.studio.preview(original);
        }
        if self.history.glass_pending() {return self.history.glass_preview(original);}
        let review = self.review.as_ref()?;
        (review.original == original).then_some(())?;
        Some(review.result.as_ref().ok()?.words.clone())
    }

    pub(in super::super) fn show(
        &mut self,
        ui: &mut egui::Ui,
        save: &mut Save,
        car: &Vehicle,
        overview: &Overview,
        source: Option<(&crate::package::Package,usize)>,
        task: Option<crate::garage::PaintTask>,
    ) -> Option<Result<(), String>> {
        let model = car.model?;
        if self.history.glass_pending() {
            return self.history.review_glass(ui,save,car,source);
        }
        if self.review.is_none() && task!=Some(crate::garage::PaintTask::Body) {
            let result = self.studio.show(ui, save, car,task.is_some());
            if task.is_some() || result.is_some() || self.studio.pending() {
                return result;
            }
        }
        let current = purchases(car);
        #[allow(unused_mut)]
        let mut header = egui::CollapsingHeader::new("Body shop").id_salt(("body-shop", car.guid));
        #[cfg(feature = "ui-capture")]
        if let Ok(page) = std::env::var("VICE_STUDIO_PREVIEW_PAGE")
            && matches!(
                page.as_str(),
                "Body shop" | "Body review" | "Basic shop" | "Restore paint" | "Paint links" | "Restore layers" | "Replacement finish" | "Save history"
            )
        {
            header = header.default_open(true);
            if !self.capture_initialized {
                self.capture_initialized = true;
                if page == "Save history" {
                    self.tab=5;
                    if std::env::var_os("VICE_PREVIEW_GLASS_HISTORY").is_some() {self.history.preview_glass_tab();}
                    if std::env::var_os("VICE_PREVIEW_LAYER_HISTORY").is_some() {self.history.preview_layers();}
                } else if matches!(page.as_str(),"Restore layers"|"Replacement finish") {
                    self.tab=4;
                } else if page == "Basic shop" {
                    self.tab = 2;
                } else if page == "Paint links" {
                    self.tab = 3;
                } else if let Ok(items) = current {
                    let choice = match page.as_str() {
                        "Body review" => shop::named("torero_red").map(|p| Choice::Color(p.id)),
                        "Restore paint" => Some(Choice::Factory),
                        _ => None,
                    };
                    self.review = choice.map(|choice| Review::new(car, model, items, choice));
                }
            }
        }
        if let Some(review) = &mut self.review {
            let mut result = None;
            let mut discard = false;
            studio_ui::accent_card(ui, ICE, |ui| {
                let heading = ui.label(
                    egui::RichText::new(review.choice.title())
                        .font(studio_ui::display(22.))
                        .color(WHITE),
                );
                if review.scroll_to_review {
                    heading.scroll_to_me(Some(egui::Align::Min));
                    review.scroll_to_review = false;
                }
                if current
                    .as_ref()
                    .is_ok_and(|&items| review.matches(car, items))
                {
                    match &review.result {
                        Ok(next) => {
                            let links = matches!(review.choice, Choice::Links(_));
                            let approved = match review.choice {
                                Choice::History(request) => self.history.review(ui,request,&car.words),
                                _ => true,
                            };
                            if let Choice::Restore(request)=review.choice {
                                ui.colored_label(ICE,format!("Source  ·  {}",request.origin()));
                            }
                            let individual=matches!(review.choice,Choice::History(request) if request.is_layers());
                            if !individual && matches!(review.choice,Choice::Restore(_)|Choice::History(_)) {
                                ui.columns(2,|cols|{
                                    for (col,(name,words)) in cols.iter_mut().zip([("Fitted",&car.words),("After",&next.words)]) {
                                        if let Some(sample)=Sample::read(words,1){
                                            col.weak(name);
                                            sample.colors(col);
                                        }
                                    }
                                });
                            }
                            if !individual {for field in 1..=2 {
                                ui.horizontal_wrapped(|ui| {
                                    ui.colored_label(MUTED, SLOT_LABELS[field - 1]);
                                    ui.label(description(&car.words, field));
                                    if !links {
                                        ui.colored_label(ICE, "→");
                                        ui.strong(description(&next.words, field));
                                    }
                                });
                            }
                            }
                            ui.separator();
                            for (i, (&old, &new)) in
                                review.purchases.iter().zip(&next.purchases).enumerate()
                            {
                                ui.horizontal_wrapped(|ui| {
                                    ui.weak(format!("{} purchase", SLOT_LABELS[i]));
                                    ui.label(purchase_label(i, old, links));
                                    if old != new {
                                        ui.colored_label(ICE, "→");
                                        ui.strong(purchase_label(i, new, links));
                                    }
                                });
                            }
                            ui.weak(recipe_note(review.choice));
                            ui.weak("Undo restores the previous paint. Export a copy when ready.");
                            let action = if links { "Apply purchases to draft" } else { "Apply paint to draft" };
                            if ui.add_enabled(approved,studio_ui::primary(action)).clicked() {
                                let verified = match review.choice {
                                    Choice::History(request) => self.history.verify(source,request),
                                    _ => Ok(()),
                                };
                                result = Some(verified.and_then(|_| apply(save, car, review.choice)));
                            }
                        }
                        Err(e) => {
                            ui.colored_label(PINK, e);
                        }
                    }
                } else {
                    ui.colored_label(
                        PINK,
                        "The vehicle changed. Discard this review and select again.",
                    );
                }
                discard = ui.button("Discard review").clicked();
            });
            if discard || result.as_ref().is_some_and(Result::is_ok) {
                self.review = None;
            }
            return result;
        }
        #[cfg(feature="ui-capture")]
        if matches!(std::env::var("VICE_STUDIO_PREVIEW_PAGE").as_deref(),Ok("Restore layers"|"Replacement finish"|"Save history")){
            ui.scroll_to_cursor_animation(Some(egui::Align::TOP),egui::style::ScrollAnimation::none());
        }
        #[cfg(feature="ui-capture")]
        if std::env::var("VICE_STUDIO_PREVIEW_PAGE").as_deref()==Ok("Paint links") {
            ui.scroll_to_cursor(Some(egui::Align::TOP));
        }
        let body = |ui:&mut egui::Ui| {
            let items = match current {
                Ok(items) => items,
                Err(error) => {
                    ui.colored_label(PINK, error);
                    return;
                }
            };
            ui.horizontal_wrapped(|ui| {
                for (i, label) in ["Body colors", "Finishes", "Pay ’n’ Spray", "Paint links", "Restore layers", "Save history"]
                    .into_iter()
                    .enumerate()
                {
                    if ui.selectable_value(&mut self.tab, i, label).changed() {
                        self.page = 0;
                        self.query.clear();
                    }
                }
            });
            if self.tab == 5 {
                if let Some(choice)=self.history.show(ui,car,items,source){
                    self.review=Some(Review::new(car,model,items,choice));
                }
                return;
            }
            if self.tab == 4 {
                if let Some(choice)=restore::show(ui,car,overview,items,&mut self.restore_picker){
                    self.review=Some(Review::new(car,model,items,choice));
                }
                return;
            }
            if self.tab == 3 {
                if let Some(choice) = paint_links(ui, car, items) {
                    self.review = Some(Review::new(car, model, items, choice));
                }
                return;
            }
            if self.tab < 2 {
                let hint = ["Find a color", "Find a finish"][self.tab];
                if studio_ui::search_field(ui, &mut self.query, hint, 300.).changed() {
                    self.page = 0;
                }
            }
            if self.tab == 0 {
                ui.horizontal_wrapped(|ui| {
                    for family in std::iter::once(None).chain(shop::FAMILIES.into_iter().map(Some)) {
                        if ui.selectable_value(&mut self.family, family, family.unwrap_or("All colors")).changed() {
                            self.page = 0;
                        }
                    }
                });
            }
            if let Some(id) = items[2] {
                ui.colored_label(
                    ICE,
                    format!("Pay ’n’ Spray coat · {}", purchase_name(2, Some(id))),
                );
            }
            if self.tab == 1 && finish_filters(ui, &mut self.finish_filter) {
                self.page = 0;
            }
            let query = self.query.trim().to_ascii_lowercase();
            let choices = shop::products()
                .iter()
                .filter(|p| p.slot == SLOTS[self.tab])
                .filter(|p| self.tab != 0 || self.family.is_none_or(|f| f == p.family))
                .filter(|p| self.tab != 1 || self.finish_filter.is_empty() || p.finish_group() == self.finish_filter)
                .filter(|p| {
                    p.name.to_ascii_lowercase().contains(&query)
                        || p.stem.is_some_and(|stem| stem.contains(&query))
                        || format!("{:08x} {:08x}", p.id, p.model).contains(query.trim_start_matches("0x"))
                })
                .collect::<Vec<_>>();
            let pages = choices.len().div_ceil(PAGE).max(1);
            ui.horizontal_wrapped(|ui| {
                studio_ui::pager(ui, &mut self.page, pages);
                if self.tab < 2 {
                    ui.weak(format!("Mounted · {}", description(&car.words, self.tab + 1)));
                }
            });
            if choices.is_empty() {
                ui.weak("No matching options.");
            }
            use studio_ui::paint_sample::{Sample as Ball, coat, finish};
            let body = coat(Sample::read(&car.words, 1).and_then(|s| s.rgb()));
            let shown = &choices[self.page * PAGE..choices.len().min((self.page + 1) * PAGE)];
            studio_ui::tile_rows(ui, shown, 215., 3, |ui, p, width| {
                let choice = match self.tab {
                    0 => Choice::Color(p.id),
                    1 => Choice::Finish(p.id),
                    _ => Choice::Basic(p.id),
                };
                let indexed = self.tab == 0 && p.stem.is_none() && color_stem(p).is_some();
                let rgb = if self.tab == 0 {
                    Some(p.rgb)
                } else {
                    basic_color(p.id).and_then(|key| shop::named(key).map(|color| color.rgb))
                };
                let detail = match self.tab {
                    0 if indexed => format!("{} · {:04X}", p.family, p.id & 0xffff),
                    0 => p.family.to_owned(),
                    1 => p.finish_group().to_owned(),
                    _ => "Basic coat".to_owned(),
                };
                let sample = match (self.tab, rgb) {
                    (1, _) => Ball::Paint(body, finish(p.name)),
                    (_, Some([r, g, b])) => Ball::Paint(egui::Color32::from_rgb(r, g, b), finish("Gloss")),
                    _ => Ball::Paint(coat(None), finish("Matte")),
                };
                let fitted = items[self.tab] == Some(p.id);
                if studio_ui::paint_tile(ui, width, p.name, &detail, if fitted { "Bought" } else { "" }, sample, fitted)
                    .on_hover_text(format!("{} · {:08X}\n{}", p.name, p.id, recipe_note(choice)))
                    .clicked()
                {
                    self.review = Some(Review::new(car, model, items, choice));
                }
            });
            ui.separator();
            ui.horizontal_wrapped(|ui| {
                if items[2].is_some() && ui.button("Restore manufacturer paint").clicked() {
                    self.review = Some(Review::new(car, model, items, Choice::Reveal));
                }
                if ui.add_enabled(factory_available(model),egui::Button::new("Restore factory paint"))
                    .on_disabled_hover_text("No complete factory paint recipe for this vehicle. Undo can still restore your last edit.").clicked() {
                    self.review = Some(Review::new(car, model, items, Choice::Factory));
                }
            });
        };
        if task.is_some() {ui.scope(body);} else {header.show(ui,body);}
        None
    }
}

pub(super) fn purchase_label(i: usize, id: Option<u32>, show_id: bool) -> String {
    let name = purchase_name(i, id);
    match id {
        Some(id) if show_id => format!("{name} · {id:08X}"),
        _ => name.to_owned(),
    }
}

fn paint_links(ui: &mut egui::Ui, car: &Vehicle, items: Purchases) -> Option<Choice> {
    let mut selected = None;
    let groups = [1, 2].map(|field| links::matches(&car.words, field));
    let covered = items[2].is_some();
    ui.label("Update shop records without repainting the car.");
    if covered {
        ui.colored_label(PINK, format!("Pay ’n’ Spray · {}", purchase_name(2, items[2])));
        ui.label("The basic coat covers both purchases. Unlink it first to review them separately.");
    }
    for (i, group) in groups.into_iter().enumerate() {
        studio_ui::item_card(ui, |ui| {
            let (tone, status) = match (covered, group, items[i]) {
                (_, None, _) => (PINK, "Incomplete layers"),
                (true, _, _) => (MUTED, "Under basic coat"),
                (_, Some(ids), Some(id)) if ids.contains(&id) => (ICE, "Matches"),
                (_, _, Some(_)) => (PINK, "Different purchase"),
                (_, Some([]), None) => (MUTED, "No exact shop match"),
                _ => (ICE, "Unlinked"),
            };
            ui.horizontal_wrapped(|ui| {
                ui.label(egui::RichText::new(SLOT_LABELS[i]).font(studio_ui::display(18.)).color(WHITE));
                ui.colored_label(tone, status);
            });
            if i == 0 && let Some(sample) = Sample::read(&car.words, 1) {
                sample.colors(ui);
            }
            ui.label(format!("Fitted  ·  {}", description(&car.words, i+1)));
            let shared = group.is_some_and(|ids| ids.len() > 1);
            ui.colored_label(MUTED, format!("Purchase  ·  {}", purchase_label(i, items[i], shared)));
            let Some(ids) = group.filter(|_| !covered) else { return };
            if ids.is_empty() && items[i].is_none() {
                ui.weak("Keep this custom mix unlinked.");
                return;
            }
            if ids.is_empty() {
                ui.weak("No single shop product matches all fitted layers.");
            }
            if ids.len() > 1 {
                ui.weak("Several shop IDs use these layers. Choose the one to keep.");
            }
            ui.horizontal_wrapped(|ui| {
                for &id in ids {
                    if Some(id) == items[i] { continue; }
                    let label = purchase_label(i, Some(id), ids.len() > 1);
                    if ui.button(format!("Link {label}")).clicked() {
                        let mut next = items;
                        next[i] = Some(id);
                        selected = Some(Choice::Links(next));
                    }
                }
                if items[i].is_some() && ui.button(["Unlink color", "Unlink finish"][i]).clicked() {
                    let mut next = items;
                    next[i] = None;
                    selected = Some(Choice::Links(next));
                }
            });
        });
    }
    if groups.iter().all(Option::is_some) {
        ui.horizontal_wrapped(|ui| {
            if covered {
                if ui.button("Unlink basic coat").clicked() {
                    selected = Some(Choice::Links([items[0], items[1], None]));
                }
            } else if let [Some([color]), Some([finish])] = groups {
                let both = [Some(*color), Some(*finish), None];
                if items[0] != both[0] && items[1] != both[1] && ui.button("Match both purchases").clicked() {
                    selected = Some(Choice::Links(both));
                }
            }
            if items.iter().flatten().count() > 1 && ui.button("Unlink all paint purchases").clicked() {
                selected = Some(Choice::Links([None; 3]));
            }
        });
    }
    ui.weak("Experimental · Test a separate copy before using these changes on a main save.");
    selected
}
