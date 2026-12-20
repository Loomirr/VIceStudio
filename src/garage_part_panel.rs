use super::{PartEdit, body, observed, shared_livery};
use crate::studio_ui::{self, AMBER, ICE, Icon, PINK};
use eframe::egui;

#[derive(Clone, Copy, Default, PartialEq)]
enum Group {
    #[default]
    Saved,
    All,
    Body,
    Wheels,
    Interior,
    Finish,
    Lights,
    Performance,
    Plates,
}

impl Group {
    fn for_slot(suffix: &str) -> Self {
        match suffix {
            "rims" | "wheel_rim_size" | "brakediscs" | "tyre_presets" => Self::Wheels,
            "steering" | "seats" | "respray_int_stitching" => Self::Interior,
            "engine" | "transmission" | "boost" => Self::Performance,
            "plate_front_rear" | "plate_base" | "plate_position" => Self::Plates,
            "livery" | "exhaust_vfx" => Self::Finish,
            "light_tint_front" | "light_tint_rear" | "lightmod_headlights" | "indicator_tint_front" | "indicator_tint_rear" => Self::Lights,
            name if name.starts_with("respray_") => Self::Finish,
            _ => Self::Body,
        }
    }
}

#[derive(Default)]
pub(super) struct Panel {
    slot: usize,
    group: Group,
    query: String,
    slot_filter: String,
    zone: &'static str,
    threads: body::stitching::Browser,
    roofs: body::stitching::Browser,
    roof_group: (u64, u32, usize),
    finishes: body::materials::Browser,
    wraps: body::livery::Browser,
    shared_picker: shared_livery::Picker,
    shared_checked: Option<shared_livery::Proposal>,
    observed_checked: Option<observed::Proposal>,
    lamps: body::lights::Browser,
    colors: [Option<&'static str>;3],
}

impl Panel {
    #[cfg(feature = "ui-capture")]
    pub(super) fn preview_wheels(&mut self) {
        self.group = Group::Wheels;
        self.slot = match std::env::var("VICE_STUDIO_PREVIEW_PAGE").as_deref() {
            Ok("Garage brakes") => usize::MAX,
            Ok("Garage tires") => usize::MAX - 1,
            Ok("Headlights" | "Rear tint") => {
                self.group = Group::Lights;
                usize::MAX - 3
            }
            Ok("Caliper finishes" | "Spoiler finishes" | "Bumper finishes" | "Liveries" | "Emerus wraps" | "Door finishes" | "Cabin finishes" | "Roof colors") => {
                self.group = Group::Finish;
                usize::MAX - 3
            }
            Ok("Stitching") => {
                self.group = Group::Interior;
                usize::MAX - 2
            },
            _ => 0,
        };
    }

    pub(super) fn open_performance(&mut self) {
        self.group = Group::Performance;
        self.query.clear();
    }

    pub(super) fn show(
        &mut self,
        ui: &mut egui::Ui,
        revision: u64,
        guid: u64,
        model: u32,
        record: &super::Record,
        installed: &[body::Installed],
        pending: &mut Option<PartEdit>,
    ) -> Option<PartEdit> {
        let defs = body::definitions(model);
        self.colors = super::paint::paint_colors(record);
        #[cfg(feature = "ui-capture")]
        if self.slot >= usize::MAX - 3 {
            let suffix = if self.slot == usize::MAX - 3 {
                match std::env::var("VICE_STUDIO_PREVIEW_PAGE").as_deref() {
                    Ok("Liveries" | "Emerus wraps") => "livery",
                    Ok("Headlights") => "lightmod_headlights",
                    Ok("Rear tint") => "light_tint_rear",
                    Ok("Spoiler finishes") => "respray_ext_spoiler_body",
                    Ok("Bumper finishes") => "respray_ext_bumper_f",
                    Ok("Door finishes") => "respray_ext_doors",
                    Ok("Cabin finishes") => "respray_int_inlay2",
                    Ok("Roof colors") => {self.slot_filter="Roof color".into();super::paint::ROOF_COLOR_SLOT},
                    _ => "respray_wheel_brake_caliper",
                }
            } else if self.slot == usize::MAX - 2 {
                "respray_int_stitching"
            } else if self.slot == usize::MAX {
                "brakediscs"
            } else {
                "tyre_presets"
            };
            self.slot = defs.iter().position(|d| d.suffix() == suffix).unwrap_or(0);
            self.zone=match suffix {
                "respray_int_inlay2"=>"respray_int_",
                "respray_ext_doors"=>"respray_ext_",
                _=>"",
            };
        }
        if defs.is_empty() {
            ui.weak("This model has no mapped shop parts.");
            return None;
        }
        if let Some(PartEdit::SharedProposal(proposal)) = *pending {
            if !proposal.matches_target(revision, guid, model) {
                *pending = None;
                self.shared_checked = None;
                ui.label("The receiving vehicle changed. Choose the livery again.");
                return None;
            }
            let (index, _) = proposal.change();
            let Some(definition) = defs.get(index) else { *pending = None; return None; };
            return studio_ui::accent_card(ui, PINK, |ui| {
                ui.heading(definition.label());
                ui.label(format!("Saved · {}", installed[index].label(definition)));
                proposal.review(ui);
                let mut accepted = self.shared_checked == Some(proposal);
                ui.checkbox(&mut accepted, "I want to try this livery on this vehicle");
                self.shared_checked = accepted.then_some(proposal);
                if ui.button("Cancel").clicked() {
                    *pending = None;
                    self.shared_checked = None;
                } else if ui.add_enabled(accepted, egui::Button::new("Apply experimental livery to draft")).clicked() {
                    *pending = None;
                    self.shared_checked = None;
                    return proposal.confirm(accepted).map(PartEdit::SharedConfirmed);
                }
                None
            });
        }
        if let Some(PartEdit::ObservedProposal(proposal)) = *pending {
            let (index, choice) = proposal.change();
            if !proposal.matches_target(revision, guid, model) {
                *pending = None;
                self.observed_checked = None;
                ui.label("The receiving vehicle changed. Choose the saved part again.");
                return None;
            }
            let definition = defs.get(index)?;
            return studio_ui::accent_card(ui, PINK, |ui| {
                ui.heading(definition.label());
                ui.label(format!("Saved · {}", installed[index].label(definition)));
                ui.label(format!("Proposed · {}", definition.option_label(choice)));
                proposal.review(ui);
                let mut accepted = self.observed_checked == Some(proposal);
                ui.checkbox(&mut accepted, "I want to change this saved part");
                self.observed_checked = accepted.then_some(proposal);
                if ui.button("Cancel").clicked() {
                    *pending = None;
                    self.observed_checked = None;
                } else if ui.add_enabled(accepted, egui::Button::new("Apply part to draft")).clicked() {
                    *pending = None;
                    self.observed_checked = None;
                    return proposal.confirm(accepted).map(PartEdit::ObservedConfirmed);
                }
                None
            });
        }
        if let Some(PartEdit::Body(index, word)) = *pending {
            let def = &defs[index];
            return studio_ui::accent_card(ui, PINK, |ui| {
                ui.heading(def.label());
                ui.label(format!("Saved · {}", installed[index].label(def)));
                ui.label(format!("Proposed · {}", def.option_label(word)));
                if def.wraps() {def.review_wrap(ui,&installed[index],word);}
                if def.lamp() {self.lamps.review(ui,def,&installed[index],word);}
                if def.suffix() == "lights_roof"
                    && let Some(groups) = body::manual_roof_groups(model)
                    && word.is_some_and(|word| body::roof_group_for_word(groups, word) != 0)
                {
                    ui.colored_label(AMBER, "Manual roof-light option. These lights may not fit this vehicle.");
                }
                if def.roof_color() {
                    let part=&installed[index];
                    ui.colored_label(AMBER,"Experimental roof paint. Check a spare copy in-game.");
                    ui.label(match (part.word.is_some(),part.linked()) {
                        (false,false)=>"Adds a roof color to the vehicle record only.",
                        (false,true)=>"Changes the existing roof inventory item only.",
                        (true,false)=>"Replaces the roof color in the vehicle record only.",
                        (true,true)=>"Updates the roof color and its matching inventory item in place."
                    });
                }
                if def.material() && let Some(id)=word {
                    self.finishes.review(ui,def,&installed[index],id,self.colors);
                }
                if def.stitching() && let Some(id)=word {
                    if !def.options.contains(&id){
                        ui.colored_label(AMBER,"Shared stitching color. Check the result in-game on a spare save.");
                    }
                    if installed[index].word.is_some(){
                        ui.label(if installed[index].linked() {
                            "Updates the existing thread color and its inventory item together."
                        } else {
                            "Changes only the saved thread color. No inventory item will be added."
                        });
                    }
                }
                if def.fitting() {
                    ui.colored_label(
                        AMBER,
                        "Experimental fit. Check this on a spare save after reloading.",
                    );
                    if def.suffix() == "seats" {
                        ui.label("Both front seat records change together.");
                    }
                    if installed[index].linked()
                        && let Some(item) = word.and_then(body::shop_item)
                    {
                        if body::observed_item(item) {
                            ui.label("The part and inventory ID have been seen together.");
                        } else {
                            ui.colored_label(
                                AMBER,
                                "The linked inventory ID is inferred from the part name.",
                            );
                        }
                    } else {
                        ui.label("This change leaves the inventory untouched.");
                    }
                }
                ui.horizontal_wrapped(|ui| {
                    let apply = ui.add(studio_ui::primary("Apply part to draft")).clicked();
                    let action = apply.then_some(PartEdit::Body(index, word));
                    if ui.button("Discard part change").clicked() {
                        *pending = None;
                    }
                    action
                })
                .inner
            });
        }

        studio_ui::accent_card(ui, ICE, |ui| {
            ui.heading("Model-specific parts");
            let last_group = self.group;
            studio_ui::tabs(
                ui,
                &mut self.group,
                [
                    (Group::Saved, "Saved setup"),
                    (Group::All, "All slots"),
                    (Group::Body, "Body"),
                    (Group::Wheels, "Wheels"),
                    (Group::Interior, "Interior"),
                    (Group::Finish, "Paint & finishes"),
                    (Group::Lights, "Lighting"),
                    (Group::Performance, "Performance"),
                    (Group::Plates, "Plate trim"),
                ],
            );
            if self.group == Group::Saved {
                let surfaces=defs.iter().enumerate().filter(|(i,d)|d.packed_surface() && installed[*i].word.is_some()).count();
                if surfaces>0 && ui.button(format!("Explore {surfaces} saved surface finishes")).clicked(){
                    self.group=Group::Finish;
                    self.slot_filter.clear();
                    self.zone="";
                    self.slot=defs.iter().enumerate().position(|(i,d)|d.packed_surface() && installed[i].word.is_some()).unwrap_or(0);
                }
                let recorded: Vec<_> = defs
                    .iter()
                    .enumerate()
                    .filter(|(index, d)| installed[*index].is_recorded() && !d.packed_surface())
                    .collect();
                if recorded.is_empty() {
                    ui.weak("No mapped variants are recorded for this car.");
                }
                let columns = if ui.available_width() >= 560. { 2 } else { 1 };
                for row in recorded.chunks(columns) {
                    ui.columns(columns, |cols| {
                        for (ui, &(index, def)) in cols.iter_mut().zip(row) {
                            let installed = &installed[index];
                            if studio_ui::record_row(
                                ui,
                                def.label(),
                                &installed.label(def),
                                Icon::Car,
                                false,
                            )
                            .clicked()
                            {
                                self.group = Group::for_slot(def.suffix());
                                self.slot = index;
                                self.slot_filter.clear();
                                self.zone="";
                                self.query.clear();
                            }
                        }
                    });
                }
                return;
            }
            if self.group == Group::Finish {
                ui.weak("Search by surface or saved material. For a whole-body respray, open Customize.");
            }
            if self.group == Group::Lights {
                ui.weak("Bulbs change emitted light. Lens tint is a separate layer. Swatches approximate the colors.");
            }
            if last_group != self.group {self.slot_filter.clear();self.zone="";}
            if matches!(self.group,Group::Finish | Group::All) {
                ui.horizontal_wrapped(|ui|{
                    ui.add(egui::TextEdit::singleline(&mut self.slot_filter).hint_text("Find a part or finish…").desired_width(185.));
                    if let Some(i)=defs.iter().position(|d|d.roof_color()) && ui.button("Roof palette").clicked(){
                        self.slot=i; self.slot_filter="Roof color".into(); self.zone="";
                    }
                    for (label,term) in [("All",""),("Exterior","respray_ext_"),("Cabin","respray_int_"),("Engine","respray_eng_"),("Wheels","respray_wheel_"),("Suspension","respray_sus_"),("Chassis","respray_chs_")] {
                        if ui.selectable_label(self.zone==term,label).clicked(){
                            self.zone=term;
                            if term.is_empty(){self.slot_filter.clear();}
                        }
                    }
                });
            }else{self.slot_filter.clear();self.zone="";}
            let filter=self.slot_filter.trim().to_lowercase();
            let slots: Vec<_> = defs
                .iter()
                .enumerate()
                .filter(|(i, def)| {
                    (!def.fitting() || installed[*i].is_recorded())
                        && (!def.material() || !def.options.is_empty() || installed[*i].word.is_some())
                        && def.suffix().starts_with(self.zone)
                        && (filter.is_empty() || def.label().to_lowercase().contains(&filter) || def.suffix().contains(&filter)
                            || installed[*i].label(def).to_lowercase().contains(&filter))
                        && (self.group == Group::All || Group::for_slot(def.suffix()) == self.group
                            || (self.group == Group::Finish && def.stitching())
                            || (self.group == Group::Interior && def.suffix().starts_with("respray_int_"))
                            || (self.group == Group::Wheels && def.suffix().starts_with("respray_wheel_")))
                })
                .collect();
            let Some(&(first, _)) = slots.first() else {
                ui.weak(if !filter.is_empty() || !self.zone.is_empty() {
                    "No matching parts on this vehicle. Select All to clear the filter."
                } else if self.group == Group::Interior {
                    "No separate stitching, steering wheel or seat pair was identified on this vehicle."
                } else {
                    "This model has no mapped slots in this category."
                });
                return;
            };
            if self.group == Group::Lights && last_group != self.group {
                self.slot=slots.iter().find(|(_,d)|d.suffix()=="lightmod_headlights").map_or(first,|(i,_)|*i);
            }
            if !slots.iter().any(|(index, _)| *index == self.slot) {
                self.slot = first;
            }
            if last_group != self.group {
                self.query.clear();
            }
            let draw_slots = |ui: &mut egui::Ui, panel: &mut Self| {
                ui.strong(format!("Part slots  ·  {}",slots.len()));
                let area = egui::ScrollArea::vertical()
                    .id_salt(("parts-slots", guid, panel.group as u8, panel.zone, &filter))
                    .max_height(322.)
                    .min_scrolled_height(322.);
                studio_ui::vice_scroll(ui, area, |ui| {
                    for &(index, def) in &slots {
                        let saved = &installed[index];
                        if studio_ui::record_row(
                            ui,
                            def.label(),
                            &saved.label(def),
                            Icon::Car,
                            panel.slot == index,
                        )
                        .clicked()
                            && panel.slot != index
                        {
                            panel.slot = index;
                            panel.query.clear();
                        }
                    }
                });
            };
            if ui.available_width() >= 475. {
                let left = ui.available_width().min(760.) * 0.39;
                let gap = 14.;
                let right = ui.available_width() - left - gap;
                ui.horizontal_top(|ui| {
                    ui.spacing_mut().item_spacing.x = gap;
                    ui.allocate_ui_with_layout(
                        egui::vec2(left, 0.),
                        egui::Layout::top_down(egui::Align::Min),
                        |ui| {
                            ui.set_width(left);
                            draw_slots(ui, self);
                        },
                    );
                    ui.allocate_ui_with_layout(
                        egui::vec2(right, 0.),
                        egui::Layout::top_down(egui::Align::Min),
                        |ui| {
                            ui.set_width(right);
                            self.variants(ui, revision, guid, model, installed, defs, pending);
                        },
                    );
                });
            } else {
                draw_slots(ui, self);
                ui.separator();
                self.variants(ui, revision, guid, model, installed, defs, pending);
            }
        });
        None
    }

    fn variants(
        &mut self,
        ui: &mut egui::Ui,
        revision: u64,
        guid: u64,
        model: u32,
        installed: &[body::Installed],
        defs: &[body::Definition],
        pending: &mut Option<PartEdit>,
    ) {
        let def = &defs[self.slot];
        let saved = &installed[self.slot];
        ui.heading(def.label());
        ui.strong(format!("Saved · {}", saved.label(def)));
        ui.weak(saved.evidence());
        if let Some((word, _)) = saved.observed_part()
            && let Some(product) = observed::product(word)
            && product.2 != model
        {
            ui.weak("The native catalog lists this saved part for another model.");
        }
        let stage = |choice| observed::Proposal::new(revision, guid, model, self.slot, saved, choice)
            .map(PartEdit::ObservedProposal).unwrap_or(PartEdit::Body(self.slot, choice));
        if saved.locked {
            ui.colored_label(
                AMBER,
                if def.suffix() == "seats" {
                    "Incomplete or mismatched seat pair or inventory."
                } else {
                    "Conflicting or linked records"
                },
            );
            return;
        }
        if def.lamp() {
            if let Some(choice)=self.lamps.show(ui,def,saved,guid){
                *pending=Some(stage(choice));
            }
            return;
        }
        if def.wraps() {
            if let Some(choice)=self.wraps.show(ui,def,saved,guid,model){
                *pending=Some(stage(choice));
            }
            if let Some(proposal) = self.shared_picker.show(ui, revision, guid, model, self.slot, def) {
                *pending = Some(PartEdit::SharedProposal(proposal));
                self.shared_checked = None;
            }
            return;
        }
        if def.material() {
            if let Some(choice)=self.finishes.show(ui,def,saved,guid,self.colors) {
                *pending=Some(stage(choice));
            }
            return;
        }
        if def.roof_color() {
            if let Some(choice)=self.roofs.show(ui,def,saved,guid) {
                *pending=Some(stage(choice));
            }
            return;
        }
        if def.stitching() {
            if let Some(choice)=self.threads.show(ui,def,saved,guid) {
                *pending=Some(stage(choice));
            }
            return;
        }
        if def.fitting() {
            ui.colored_label(
                ICE,
                match def.suffix() {
                    "seats" => "Left and right seats change together.",
                    "tyre_presets" if saved.linked() => {
                        "Only treads with a matching saved preset are shown."
                    }
                    _ => "Existing part only. Fit varies by vehicle.",
                },
            );
        }
        if (self.roof_group.0, self.roof_group.1) != (guid, model) {
            self.roof_group = (guid, model, 0);
        }
        let roof_groups = (def.suffix() == "lights_roof")
            .then(|| body::manual_roof_groups(model))
            .flatten();
        let previous_group = self.roof_group.2;
        if roof_groups.is_some() {
            ui.horizontal_wrapped(|ui| {
                for (index, title) in ["Roof options", "Manual set 1", "Manual set 2"].into_iter().enumerate() {
                    ui.selectable_value(&mut self.roof_group.2, index, title);
                }
            });
            if self.roof_group.2 != 0 {
                ui.colored_label(AMBER, "These lights may not fit this vehicle.");
            }
        }
        let search = ui.add(
            egui::TextEdit::singleline(&mut self.query)
                .desired_width(ui.available_width().min(375.))
                .hint_text("Find a variant, wheel style or ID…"),
        );
        let needle = self.query.trim().to_lowercase();
        let mut choices = Vec::new();
        if def.nullable && (needle.is_empty() || "factory default unmodified".contains(&needle)) {
            choices.push((
                None,
                "Restore unmodified".to_owned(),
                "Factory configuration",
            ));
        }
        for &word in &def.options {
            let roof_group = roof_groups.map(|groups| body::roof_group_for_word(groups, word));
            if roof_group.is_some_and(|group| group != self.roof_group.2) || !def.available(saved, word) {
                continue;
            }
            let title = def.option_label(Some(word));
            let detail = if roof_group.is_some_and(|group| group != 0) {
                "Manual roof-light option"
            } else if def.fitting() {
                if def.is_factory(word) {
                    "Seen on this model"
                } else {
                    "Other vehicle · experimental"
                }
            } else {
                def.rim_group(word)
                    .unwrap_or(if body::is_technical_name(word) {
                        "Asset identifier"
                    } else if def.is_factory(word) {
                        "Factory variant"
                    } else {
                        "Shop variant"
                    })
            };
            if needle.is_empty()
                || title.to_lowercase().contains(&needle)
                || body::word_name(word).is_some_and(|key| key.to_lowercase().contains(&needle))
                || detail.to_lowercase().contains(&needle)
                || format!("{word:08x}").contains(&needle)
            {
                choices.push((Some(word), title, detail));
            }
        }
        if def.fitting() {
            let active = def.current(saved);
            let title = def.option_label(active);
            let family = title.rsplit_once(' ').map(|(f, _)| f);
            choices.sort_by_key(|(id, name, _)| {
                if *id == active {
                    0
                } else if id.is_some_and(|w| def.is_factory(w)) {
                    1
                } else if name.rsplit_once(' ').map(|(f, _)| f) == family {
                    2
                } else if name.starts_with("Aircraft")
                    || name.starts_with("Bicycle")
                    || name.starts_with("Motorbike")
                    || name.starts_with("Quad")
                {
                    4
                } else {
                    3
                }
            });
        }
        ui.weak(format!("{} available choices", choices.len()));
        let mut list = egui::ScrollArea::vertical()
            .id_salt(("vehicle-variants", guid, self.slot))
            .max_height(305.)
            .min_scrolled_height(305.);
        if search.changed() || previous_group != self.roof_group.2 {
            list = list.vertical_scroll_offset(0.);
        }
        studio_ui::vice_scroll(ui, list, |ui| {
            for (word, label, detail) in choices {
                let is_current =
                    word == def.current(saved) && (word.is_some() || !saved.is_recorded());
                let detail = if is_current { "Saved variant" } else { detail };
                let choose = if Group::for_slot(def.suffix()) == Group::Finish
                    && let Some(tone) = illustrative_swatch(&label)
                {
                    ui.horizontal(|ui| {
                        let (tile, _) =
                            ui.allocate_exact_size(egui::vec2(26., 26.), egui::Sense::hover());
                        ui.painter().rect(
                            tile,
                            5,
                            tone,
                            egui::Stroke::new(1., studio_ui::EDGE),
                            egui::StrokeKind::Inside,
                        );
                        studio_ui::record_row(ui, &label, detail, Icon::Sparkle, is_current)
                    })
                    .inner
                    .on_hover_text("Illustrative color swatch")
                } else {
                    studio_ui::record_row(ui, &label, detail, Icon::Car, is_current)
                };
                if let Some(w) = word
                    && def.fitting()
                    && let Some(key) = body::word_name(w)
                {
                    choose.clone().on_hover_text(format!("{key}  ·  {w:08X}"));
                }
                if choose.clicked() && !is_current {
                    *pending = Some(stage(word));
                }
            }
        });
    }
}

fn illustrative_swatch(label: &str) -> Option<egui::Color32> {
    let (r, g, b) = match label.trim().to_ascii_lowercase().as_str() {
        "red" => (214, 60, 75),
        "orange" => (238, 141, 59),
        "yellow" => (239, 203, 69),
        "green" => (71, 166, 116),
        "blue" => (68, 125, 211),
        "purple" => (147, 92, 198),
        "pink" => (229, 109, 169),
        "white" => (235, 235, 233),
        "black" => (34, 35, 40),
        "grey" | "gray" => (133, 136, 147),
        "silver" => (182, 190, 200),
        "gold" => (193, 161, 81),
        _ => return None,
    };
    Some(egui::Color32::from_rgb(r, g, b))
}
