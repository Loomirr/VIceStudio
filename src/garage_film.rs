//! Single-operation tint and inventory changes. A named compact film does
//! not imply that we know which three shade values the game expands it to.
use super::*;
use studio_ui::{MUTED, WHITE};
#[path="garage_tint_starters.rs"]
mod starter;
pub(super) use starter::choices as pane_options;
pub(super) use starter::Starter;
#[path="garage_film_trial.rs"]
pub(super) mod trial;
pub(super) fn trial_available(model:u32, words:&[u32])->bool{
    trial::basis(model,words).is_some()
}
pub(super) fn can_remove_trial(model:u32, words:&[u32], links:&[u32])->bool{
    plan(words,model,links,Choice::RemoveTrial).is_ok()
}
fn retained_parts(ui:&mut egui::Ui, labels:&[&str]){
    ui.horizontal_wrapped(|ui|{
        ui.colored_label(MUTED, "Keeping");
        for &name in labels {
            egui::Frame::new().fill(studio_ui::BG).corner_radius(6).inner_margin(egui::Margin::symmetric(8,4))
                .show(ui,|ui|ui.colored_label(ICE,name));
        }
    });
}
pub(super) fn preview_setup(words:&[u32],model:u32,links:&[u32],choice:Choice)->Result<Vec<u32>,String>{
    plan(words,model,links,choice).map(|p|p.words)
}

const DARK: [u32; 6] = [
    0x95d46bff, 0x5f1f94a7, 0xdcf8fc6d, 0x57fdbaee, 0xb5ad8a1d, 0x499284a2,
];
const GROUPS: [&str; 3] = ["Smoke & blackout", "Front & rear", "Colors"];
pub(super) fn films(group: usize) -> impl Iterator<Item = u32> {
    DARK.into_iter()
        .filter(move |_| group == 0)
        .chain(
            PRESETS
                .into_iter()
                .map(|(id, _)| id)
                .filter(move |_| group == 1),
        )
        .chain(
            COLORS
                .into_iter()
                .map(|(_, id)| id)
                .filter(move |_| group == 2),
        )
}
fn product(id: u32) -> Result<&'static shop::Product, String> {
    shop::find(shop::TINT, id).ok_or_else(|| "Unknown shop film.".into())
}
pub(super) fn direct(words: &[u32]) -> Option<&'static shop::Product> {
    words
        .iter()
        .filter_map(|&w| shop::mounted_product(w))
        .find(|p| p.slot == shop::TINT)
}
fn description(words: &[u32]) -> String {
    if let Some(p) = direct(words) {
        return format!("{} · preset {:08X}", p.name, p.model);
    }
    if matches!(pane_words(words), Ok([None,None,None])) {
        return "No recognized pane values".into();
    }
    pane_words(words)
        .map(glass_summary)
        .unwrap_or_else(|_| "Ambiguous panes".into())
}
pub(super) fn previous(links: &[u32]) -> Result<Option<u32>, String> {
    match links {
        [] => Ok(None),
        [id] => Ok(Some(product(*id)?.id)),
        _ => Err("More than one purchase occupies the tint slot.".into()),
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Choice {
    Film(u32),
    StartFilm(u32),
    Trial(u32),
    RemoveTrial,
    Factory,
    Panes(starter::Starter),
}
struct Plan {
    words: Vec<u32>,
    item: Option<u32>,
    old: Option<u32>,
    compact: bool,
    conversion: bool,
}
fn plan(words: &[u32], model: u32, links: &[u32], choice: Choice) -> Result<Plan, String> {
    let old = previous(links)?;
    if matches!(choice,Choice::Trial(_)|Choice::RemoveTrial){
        return trial::plan_trial(words,model,old,choice);
    }
    if let Choice::StartFilm(id)=choice {
        if old.is_some_and(|item|item!=id) {return Err("Fit the current purchase first or unlink it in Tint purchase.".into());}
        let (base,_)=manufacturer::film_base(words,model).ok_or("No verified starting panes on this model.")?;
        // The temporary pane recipe can itself match the paid-for film.
        // Compare against the original missing glass, not that intermediate state.
        let mut result=plan(&base,model,&[],Choice::Film(id))?;
        result.old=old;
        // The normal film plan may consume an existing neutral pair. No
        // unknown word, unrelated part or separate auxiliary may be lost.
        if result.words.len()>65535 || paint_context(&base).ok_or(LAYOUT)? != paint_context(&result.words).ok_or(LAYOUT)? {
            return Err(LAYOUT.into());
        }
        return Ok(result);
    }
    // A neutral pair may remain even when the panes are absent (Diamond Jubilee).
    // Only the same-model starter can supply the missing triplet in that case.
    let sites = if matches!(choice,Choice::Panes(_)) && !pane_options(words,model,links).is_empty(){
        Vec::new()
    }else{group_sites(words)?};
    let packed = direct(words);
    if packed.is_some()
        && (!sites.is_empty()
            || words
                .iter()
                .filter(|&&w| shop::mounted_product(w).is_some_and(|p| p.slot == shop::TINT))
                .count()
                != 1)
    {
        return Err("Overlapping glass layouts.".into());
    }
    let (after, item) = match choice {
        Choice::StartFilm(_) | Choice::Trial(_) | Choice::RemoveTrial => unreachable!("handled before checking mounted sites"),
        Choice::Panes(row) => (row.assemble(words,model,links)?, None),
        Choice::Factory => (manufacturer::factory_film(words, model)?, None),
        Choice::Film(id) => {
            let selected = product(id)?;
            // A repeat selection must keep a compact film compact, including
            // when the vehicle's factory recipe has more panes than this save.
            let next = if packed.is_some_and(|p| p.id == id) {
                words.to_vec()
            } else if linked(id).is_some() && sites.len() == 5 {
                linked_preview(words, id)?
            } else if linked(id).is_some()
                && packed.is_some()
                && let Ok(base) = manufacturer::factory_film(words, model)
                && group_sites(&base)?.len() == 5
            {
                linked_preview(&base, id)?
            } else {
                manufacturer::compact_film(words, model, selected.model)?
            };
            (next, Some(id))
        }
    };
    if after == words && old == item {
        return Err("Already fitted.".into());
    }
    let compact = direct(&after).is_some();
    if let Some(id) = item {
        if compact {
            if direct(&after).map(|p| p.id) != Some(id) || !group_sites(&after)?.is_empty() {
                return Err("Compact film verification failed.".into());
            }
        } else if linked_source(&after, &[id]) != Some(id) {
            return Err("Unexpected glass combination.".into());
        }
    }
    Ok(Plan {
        words: after,
        item,
        old,
        compact,
        conversion: packed.is_some() != compact,
    })
}

pub(super) fn preview_for_look(words:&[u32],model:u32,links:&[u32],id:u32)->Result<Vec<u32>,String>{
    plan(words,model,links,Choice::Film(id)).map(|p|p.words)
}
pub(super) fn apply(save: &mut Save, v: &Vehicle, choice: Choice) -> Result<(), String> {
    let (inv, cars) = garage(save)?;
    let ov = Overview::read(save, &inv, &cars)?;
    let car = ov
        .car(v.guid)
        .filter(|a| {
            a.appearance_editable()
                && a.model == v.model
                && a.raw == v.raw
                && a.fields == v.fields
                && a.appearance == v.appearance
                && a.words == v.words
                && a.items == v.items
                && a.key == v.key
                && a.serial == v.serial
                && a.storage() == v.storage()
        })
        .ok_or("This car changed. Review the film again.")?;
    let p = plan(
        &car.words,
        car.model.ok_or(LAYOUT)?,
        &car.appearance[shop::TINT],
        choice,
    )?;
    let mut staged = save.clone();
    if p.words != car.words {
        appearance_capture::write_tint(&mut staged, car, p.words.clone(), p.item)?;
    }
    if p.old != p.item && (p.words == car.words || p.item.is_none()) {
        let (i, c) = garage(&staged)?;
        let snapshot = Overview::read(&staged, &i, &c)?;
        appearance_capture::edit_inventory_tint(
            &mut staged,
            snapshot.car(car.guid).ok_or(LAYOUT)?,
            p.item,
        )?;
    }
    let (i, c) = garage(&staged)?;
    let snapshot = Overview::read(&staged, &i, &c)?;
    let got = snapshot.car(v.guid).ok_or(LAYOUT)?;
    let mut expected = car.appearance.clone();
    expected.insert(shop::TINT, p.item.into_iter().collect());
    if got.words != p.words
        || (p.old == p.item && (got.items != car.items || staged.section_bytes(INV) != save.section_bytes(INV)))
        || save.section_bodies().filter(|(id,_)|*id!=INV && *id!=VEH)
            .any(|(id,b)|staged.section_bytes(id)!=Some(b))
        || got.appearance != expected
        || got.fields != car.fields
        || got.serial != car.serial
        || got.model != car.model
        || got.key != car.key
        || got.storage() != car.storage()
        || ov.vehicles.len() != snapshot.vehicles.len()
        || ov.vehicles.iter().filter(|u| u.guid != v.guid).any(|u| {
            snapshot.car(u.guid).is_none_or(|a| {
                a.raw != u.raw || a.items != u.items || a.appearance != u.appearance
            })
        })
    {
        return Err("The glass, inventory or another vehicle failed read-back.".into());
    }
    *save = staged;
    Ok(())
}

#[derive(Default)]
pub(super) struct Panel {
    family: usize,
    pub(super) review: Option<Choice>,
    approved_trial: bool,
}
impl Panel {
    pub(super) fn show(&mut self, ui: &mut egui::Ui, v: &Vehicle, enabled: bool, starters_only:bool) -> Option<Choice> {
        let model = v.model?;
        let links = &v.appearance[shop::TINT];
        let missing=direct(&v.words).is_none() && pane_words(&v.words)==Ok([None;3]);
        let blank=trial::basis(model,&v.words);
        let choice_for=|id| if blank.is_some(){Choice::Trial(id)}
            else if missing{Choice::StartFilm(id)}else{Choice::Film(id)};
        let proposed = |choice| plan(&v.words, model, links, choice);
        let name = |i: Option<u32>| i.and_then(|id| product(id).ok()).map_or("None", |p| p.name);
        let mut commit = None;
        studio_ui::accent_card(ui, ICE, |ui| {
            if let Some(choice) = self.review {
                ui.label(
                    egui::RichText::new(match choice {
                        Choice::Film(id) | Choice::StartFilm(id) | Choice::Trial(id) => name(Some(id)),
                        Choice::RemoveTrial => "Remove test film",
                        Choice::Factory => "Factory glass",
                        Choice::Panes(row) => row.name,
                    })
                    .font(studio_ui::display(21.))
                    .color(WHITE),
                );
                match proposed(choice) {
                    Err(e) => {
                        ui.colored_label(PINK, e);
                    }
                    Ok(p) => {
                        ui.colored_label(MUTED, "Current glass");
                        ui.label(description(&v.words));
                        ui.colored_label(ICE, "After applying");
                        if choice==Choice::RemoveTrial {ui.label("Current parts without the added film");}
                        else if p.compact {ui.label(description(&p.words));}
                        else {mixer::show_film(ui,&p.words);}
                        ui.separator();
                        ui.horizontal_wrapped(|ui| {
                            ui.label("Shop entry");
                            ui.label(name(p.old));
                            ui.colored_label(PINK, "→");
                            ui.strong(name(p.item));
                        });
                        let trial=matches!(choice,Choice::Trial(_));
                        if trial || choice==Choice::RemoveTrial {
                            let parts=if trial{&v.words}else{&p.words};
                            if let Some(trial::Match::Customized(labels))=trial::basis(model,parts){
                                retained_parts(ui,&labels);
                            }
                        }
                        if trial {
                            ui.colored_label(studio_ui::AMBER,"No pane layout recorded on this model");
                            ui.label("Adds one shop preset at the end of the parts list. The game may ignore it. No individual panes are created.");
                            if let Some(film)=direct(&p.words){
                                let example=stock::glass_sources().find(|(_,_,parts)|parts.contains(&film.model));
                                if let Some((_,title,_))=example{
                                    ui.label(format!("This preset appears on another vehicle  ·  {title}"));
                                }else{
                                    ui.label("Shop catalog only. No factory example of this preset was found.");
                                }
                            }
                            ui.checkbox(&mut self.approved_trial,"Test a compact film on a spare copy");
                        } else if choice==Choice::RemoveTrial{
                            ui.label("Removes only the film and its matching shop entry. Your respray and later upgrades stay in place.");
                        } else if matches!(choice,Choice::StartFilm(_)){
                            ui.label(if p.compact {
                                "Fits one preset. The game determines the shade."
                            } else {
                                "Adds three editable panes and matches the paired settings to this purchase."
                            });
                            ui.weak("Uses a factory layout from the same model. Unknown parts may override the tint. One Undo restores the previous setup.");
                        } else if matches!(choice,Choice::Panes(_)){
                            ui.label(if p.conversion{
                                "Replace the compact film with these three panes and clear its linked tint purchase if present."
                            }else{
                                "Append three panes. Unknown parts stay in place and may override the new shades in game."
                            });
                        } else if choice == Choice::Factory {
                            ui.label("Restore this model’s standard panes. This removes the tint purchase if present. Undo restores your previous glass.");
                        } else if p.compact {
                            ui.colored_label(PINK,if p.conversion && !missing {"One preset replaces the current pane settings. The game determines the shade."}else{"Uses one preset. The game determines the shade."});
                        } else {
                            if p.conversion {
                                ui.label(
                                    "Replaces the preset with this model’s editable glass layout.",
                                );
                            }
                            ui.label("Matches three panes and the two related settings to the shop entry.");
                        }
                        if missing && p.item.is_some() && p.item==p.old{
                            ui.colored_label(ICE,"Keeps your original tint purchase unchanged.");
                        }
                        if !p.compact && p.item.and_then(linked).is_some_and(|(_,recorded)|!recorded) {
                            ui.colored_label(studio_ui::AMBER,"Derived settings. This combination has no recorded example.");
                        }
                        ui.weak("Experimental. Check the result on a spare manual copy.");
                        if ui
                            .add_enabled(enabled && (!trial || self.approved_trial), studio_ui::primary(match choice{
                                Choice::Panes(_)=>"Apply panes to draft",
                                Choice::RemoveTrial=>"Remove film from draft",
                                _=>"Apply film to draft"
                            }))
                            .clicked()
                        {
                            commit = Some(choice);
                            self.approved_trial=false;
                        }
                    }
                }
                if ui.button(if matches!(choice,Choice::Panes(_)){"Back to choices"}else{"Back to films"}).clicked() {
                    self.review = None;
                    self.approved_trial=false;
                }
                return;
            }
            let old = match previous(links) {
                Ok(x) => x,
                Err(e) => {
                    ui.colored_label(PINK, e);
                    return;
                }
            };
            let options = pane_options(&v.words,model,links);
            if !options.is_empty(){
                if starters_only {
                    starter::show(ui,options,enabled,&mut self.review);
                    return;
                }
                if !missing {ui.collapsing("Replace film with editable panes",|ui| starter::show(ui,options,enabled,&mut self.review));}
            }
            ui.horizontal_wrapped(|ui| {
                ui.label(
                    egui::RichText::new("Window films")
                        .font(studio_ui::display(20.))
                        .color(WHITE),
                );
                ui.colored_label(ICE, format!("Shop  /  {}", name(old)));
                if proposed(Choice::RemoveTrial).is_ok() && ui.add_enabled(enabled,egui::Button::new("Remove test film")).clicked(){
                    self.review=Some(Choice::RemoveTrial);
                }
                if proposed(Choice::Factory).is_ok()
                    && ui
                        .add_enabled(enabled, egui::Button::new("Restore factory glass"))
                        .clicked()
                {
                    self.review = Some(Choice::Factory);
                }
            });
            if let Some(kind)=&blank {
                ui.colored_label(studio_ui::AMBER,match kind {
                    trial::Match::Factory=>"Compact film test  ·  Matches factory parts",
                    trial::Match::Repainted=>"Compact film test  ·  Keeps your respray",
                    trial::Match::Customized(_)=>"Compact film test  ·  Keeps your custom parts",
                });
                ui.label("No factory version of this model has mapped panes. These single presets are experimental. Start on a spare save.");
            }
            if missing && let Some(id)=old {
                ui.label("This vehicle has a tint purchase without a mounted film. Fit it without replacing the purchase.");
                let choice=choice_for(id);
                match proposed(choice) {
                    Ok(_)=>if ui.add_enabled(enabled,studio_ui::primary(&format!("Review saved {}",name(old)))).clicked(){
                        self.approved_trial=false;
                        self.review=Some(choice);
                    },
                    Err(err)=>{ui.colored_label(PINK,err);}
                }
                return;
            }
            if missing && blank.is_none() {ui.label("Review a film to set up the missing glass and its shop entry together.");}
            if let Some(id) = old
                && direct(&v.words).map(|p| p.id) != Some(id)
                && linked_source(&v.words, links) != Some(id)
            {
                ui.colored_label(
                    PINK,
                    "The current glass and shop selection could not be matched.",
                );
            }
            ui.horizontal_wrapped(|ui| {
                for (i, title) in GROUPS.into_iter().enumerate() {
                    ui.selectable_value(&mut self.family, i, title);
                }
            });
            ui.weak(if self.family==0{"These films use a single preset. No pane percentages are assumed. Review before applying."}else{"Select a film to review both the glass and the purchase. The extra shade has no confirmed window."});
            let cols = if ui.available_width() >= 420. { 2 } else { 1 };
            for row in films(self.family).collect::<Vec<_>>().chunks(cols) {
                ui.columns(cols, |columns| {
                    for (ui, &id) in columns.iter_mut().zip(row) {
                        let Ok(film) = product(id) else { continue };
                        let choice = choice_for(id);
                        let change = proposed(choice);
                        let fitted = change.as_ref().is_err_and(|s| s == "Already fitted.");
                        let available = change.is_ok() && enabled;
                        let (rect, r) = ui.allocate_exact_size(
                            egui::vec2(ui.available_width(), 64.),
                            egui::Sense::click(),
                        );
                        let paint = ui.painter_at(rect);
                        let hot = available && (r.hovered() || r.has_focus());
                        let ink = if fitted {
                            ICE
                        } else if hot {
                            PINK
                        } else {
                            studio_ui::EDGE
                        };
                        paint.rect(
                            rect,
                            8,
                            studio_ui::BG,
                            egui::Stroke::new(1., ink),
                            egui::StrokeKind::Inside,
                        );
                        let strip = egui::Rect::from_min_size(
                            rect.min + egui::vec2(9., 10.),
                            egui::vec2(6., 44.),
                        );
                        let rgb = if let Some((values, _)) = linked(id) {
                            let (rgb, _) = tint_preview(values[0]);
                            if self.family == 2 {
                                egui::Color32::from_rgb(rgb[0], rgb[1], rgb[2])
                            } else {
                                ICE
                            }
                        } else {
                            PINK
                        };
                        paint.rect_filled(strip, 3, rgb);
                        let left = rect.min + egui::vec2(24., 19.);
                        paint.text(
                            left,
                            egui::Align2::LEFT_CENTER,
                            film.name,
                            studio_ui::display(15.),
                            if available || fitted { WHITE } else { MUTED },
                        );
                        let caption = match &change {
                            Err(_) if fitted => "Fitted".into(),
                            Err(_) => "Unavailable".into(),
                            Ok(_) if blank.is_some() => {
                                if stock::glass_sources().any(|(_,_,parts)|parts.contains(&film.model)){
                                    "Seen on another car".into()
                                }else{"Shop catalog only".into()}
                            }
                            Ok(p) if p.compact => {
                                if stock::glass_sources().any(|(_, _, w)| w.contains(&film.model)) {
                                    "Factory example".into()
                                } else {
                                    "Shop preset".into()
                                }
                            }
                            Ok(_) => {
                                let (values, seen) = linked(id).unwrap();
                                format!(
                                    "{}  ·  {} / {}",
                                    if seen { "Recorded" } else { "Derived" },
                                    glass_label(Some(values[0])),
                                    glass_label(Some(values[1]))
                                )
                            }
                        };
                        paint.text(
                            left + egui::vec2(0., 24.),
                            egui::Align2::LEFT_CENTER,
                            caption,
                            egui::FontId::proportional(13.),
                            if fitted { ICE } else { MUTED },
                        );
                        r.widget_info(|| {
                            egui::WidgetInfo::labeled(
                                egui::WidgetType::Button,
                                available,
                                film.name,
                            )
                        });
                        let tip = change
                            .as_ref()
                            .map(|p| description(&p.words))
                            .unwrap_or_else(|e| e.to_string());
                        let r = r.on_hover_text(tip);
                        if available && r.on_hover_cursor(egui::CursorIcon::PointingHand).clicked()
                        {
                            self.approved_trial=false;
                            self.review = Some(choice);
                        }
                    }
                });
            }
        });
        commit
    }
}
#[cfg(test)]
#[path = "garage_film_tests.rs"]
mod tests;
