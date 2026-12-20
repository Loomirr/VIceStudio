//! Native inventory grants are independent of the named outfit editor.
use super::*;
use std::collections::{BTreeMap, BTreeSet};
use wardrobe::npc_clothing::{self, KODAK_PENDANT};
#[path = "npc_compare.rs"]
mod comparison;
#[path = "wardrobe_probe.rs"]
mod probe;

struct Choice {
    id: u32,
    label: String,
    category: &'static str,
    terms: String,
    foreign: bool,
    inferred: bool,
}

#[cfg(test)]
#[test]
fn exact_inventory_picker_uses_original_ids_and_fits() {
    use wardrobe::Owner;
    let mut seen = BTreeSet::new();
    let original = Save::load(include_bytes!("../fixtures/wardrobe-story.jsav")).unwrap();
    for body in [Owner::Jason, Owner::Lucia] {
        let mut picker = Picker::default();
        picker.load(body);
        for r in picker
            .rows
            .iter()
            .filter(|r| npc_clothing::shared().contains_key(&r.id))
        {
            assert!(npc_clothing::player_item(body, r.id) && seen.insert(r.id));
            let wearer = npc_clothing::shared()[&r.id].split(", ").next().unwrap();
            assert!(r.terms.contains(&wearer.to_lowercase()) && !r.label.starts_with("Garment "));
            let mut draft = original.clone();
            let view = Wardrobe::read(&draft, body).unwrap();
            if !view.owned.contains_key(&r.id) {
                clothing::grant(&mut draft, body, r.id).unwrap();
            }
            let reopened = Save::load(&draft.bytes()).unwrap();
            assert_eq!(
                Wardrobe::read(&reopened, body).unwrap().owned[&r.id],
                clothing::catalogue()[&r.id].slot
            );
            assert!(
                original.section_bytes(wardrobe::APPEARANCE)
                    == reopened.section_bytes(wardrobe::APPEARANCE)
            );
        }
    }
    assert_eq!(seen.len(), 51);
    for id in [KODAK_PENDANT, 0xc3eec7e4, 0x4928ba55, 0x5cab126b] {
        assert!(!seen.contains(&id));
    }
}
#[derive(Default)]
pub(super) struct Picker {
    rows: Vec<Choice>,
    visibility: Option<(u64, Result<clothing::VisibilityIndex, String>)>,
    links: Vec<clothing::OutfitLinks>,
    reviewing: Option<usize>,
    query: String,
    group: Option<&'static str>,
    cross: bool,
    confirm_wear: Option<(u32, u32)>,
    hidden: wardrobe::npc_wear::layers::Hidden,
    confirm_record: Option<u32>,
    body: Option<wardrobe::Owner>,
    matches_only: bool,
    exact_only: bool,
    versions: Option<u32>,
    version_pages: Pager,
    compare: comparison::Panel,
    probe: probe::Panel,
    pub(super) alternatives: Option<(u32, String)>,
    pager: Pager,
}

impl Picker {
    pub(super) fn launch_compare(&mut self, ui: &mut egui::Ui, view: &Wardrobe, save: &Save) {
        if self.body != Some(view.owner) {
            let probe = std::mem::take(&mut self.probe);
            *self = Self::default();
            self.probe = probe;
            self.body = Some(view.owner);
            self.load(view.owner);
            #[cfg(feature="ui-capture")]
            if std::env::var_os("VICE_STUDIO_PREVIEW_POOLS").is_some() {
                self.probe.preview();
            }
        }
        if self.reviewing.is_none() && self.versions.is_none() {
            if !self.probe.open && !self.compare.active() && ui.button("Appearance check").on_hover_text("Compare your saved pieces with NPC presets and built-in texture IDs. No game files needed.").clicked() {
                self.probe.open = true;
            }
            if !self.probe.open {self.compare.launch(ui, view, save);}
        }
    }

    fn load(&mut self, who: wardrobe::Owner) {
        let mut names: BTreeMap<u32, BTreeSet<&str>> = BTreeMap::new();
        for outfit in npc_clothing::outfits().iter().filter(|o| o.body == who) {
            for p in outfit.pieces() {
                names.entry(p.garment).or_default().insert(&outfit.name);
            }
        }
        let mut jewelry = BTreeMap::new();
        for j in npc_clothing::jewelry() {
            jewelry.entry(j.piece.garment).or_insert(j);
        }
        for (id, g) in npc_clothing::inventory_candidates(who) {
            let jewel = jewelry.get(&id);
            let mut terms = format!("{id:08x} {} {} ", g.name, garment_category(id, who));
            if let Some(j) = jewel {
                terms.push_str(&j.terms);
            }
            if let Some(who) = names.get(&id) {
                for name in who {
                    terms.push(' ');
                    terms.push_str(name);
                }
            }
            self.rows.push(Choice {
                id,
                label: garment_name(id, who),
                category: jewel.map_or_else(|| garment_category(id, who), |j| j.category),
                terms: terms.to_lowercase(),
                foreign: jewel.is_some_and(|j| j.body != who),
                inferred: jewel.is_some_and(|j| j.inferred),
            });
        }
        for (&id, &wearers) in npc_clothing::shared() {
            if !npc_clothing::player_item(who, id) {
                continue;
            }
            if let Some(existing) = self.rows.iter_mut().find(|r| r.id == id) {
                existing
                    .terms
                    .push_str(&format!(" {wearers} {}", existing.label).to_lowercase());
                continue;
            }
            let label = garment_name(id, who);
            let category = garment_category(id, who);
            self.rows.push(Choice {
                id,
                category,
                terms: format!("{id:08x} {label} {category} {wearers}").to_lowercase(),
                label,
                foreign: false,
                inferred: false,
            });
        }
        self.rows
            .sort_by_cached_key(|r| (r.id != KODAK_PENDANT, r.label.to_lowercase(), r.id));
    }
    pub(super) fn show(&mut self, ui: &mut egui::Ui, view: &Wardrobe, save: &mut Save) -> Action {
        use crate::studio_ui::{AMBER, ICE};
        if self.visibility.as_ref().map(|(rev,_)| *rev) != Some(save.revision()) {
            self.visibility = Some((save.revision(), clothing::VisibilityIndex::read(save)));
            self.links = clothing::OutfitLinks::available(save, view);
            self.reviewing = None;
            self.confirm_record = None;
            self.confirm_wear = None;
            self.hidden.clear();
        }
        if let Some(links) = self.reviewing.and_then(|index| self.links.get(index)) {
            if ui.button("← NPC pieces").clicked() {
                self.reviewing = None;
                return None;
            }
            ui.heading(format!("Outfit {}  ·  Missing inventory records", links.number));
            ui.label("Add these exact pieces to the inventory. Your saved outfits and current look stay the same.");
            ui.add_space(6.);
            for piece in &links.pieces {
                crate::studio_ui::surface(9).show(ui, |ui| {
                    ui.set_min_width(ui.available_width());
                    catalog::stills::piece(ui,piece.garment,None,72.);
                    ui.strong(garment_name(piece.garment, view.owner));
                    ui.colored_label(ICE, state_name(piece.state))
                        .on_hover_text(format!("Item {:08X} · State {:08X}", piece.garment, piece.state));
                });
            }
            ui.add_space(6.);
            ui.colored_label(AMBER,"Experimental. The game may still hide these items in the closet.");
            let mut result = None;
            ui.horizontal_wrapped(|ui| {
                if ui.button("Add missing records").clicked() {
                    result = Some(links.apply(save));
                    self.reviewing = None;
                }
                if ui.button("Cancel").clicked() {
                    self.reviewing = None;
                }
            });
            return result;
        }
        if let Some(id) = self.versions {
            if ui.button("← NPC collection").clicked() {
                self.versions = None;
                return None;
            }
            ui.heading(garment_name(id, view.owner));
            ui.label("Same model and fit. Pick a player version by its in-game name. Colors and details can differ.");
            let versions = npc_clothing::player_versions(view.owner, id);
            let mut action = None;
            for i in self.version_pages.range(
                ui,
                versions.len(),
                6,
                ("player-versions", view.owner.name(), id),
            ) {
                let choice = versions[i];
                let title = garment_name(choice, view.owner);
                ui.push_id(choice, |ui| {
                    crate::studio_ui::surface(10).show(ui, |ui| {
                        ui.set_min_width(ui.available_width());
                        ui.horizontal_wrapped(|ui| {
                            if let Some(photo) =
                                catalog::garment_texture(ui.ctx(), choice, view.owner.name())
                            {
                                ui.image((photo.id(), egui::vec2(58., 58.)));
                            }
                            ui.strong(&title).on_hover_text(format!("{choice:08X}"));
                        });
                        if view.owned.contains_key(&choice) {
                            ui.colored_label(ICE, "In inventory");
                        } else {
                            let b = ui.add_enabled(
                                action.is_none(),
                                egui::Button::new("Add player version"),
                            );
                            self.version_pages.track(&b);
                            if b.clicked() {
                                action =
                                    Some(clothing::grant(save, view.owner, choice).map(|_| {
                                        format!(
                                            "Added {title} to the inventory. Outfits unchanged."
                                        )
                                    }));
                            }
                        }
                    });
                });
                ui.add_space(4.);
            }
            return action;
        }
        if self.probe.open {
            self.probe.show(ui, view, save);
            return None;
        }
        if self.compare.show(ui, view, save) {
            return None;
        }
        if !self.links.is_empty() {
            ui.horizontal_wrapped(|ui| {
                ui.strong("Missing from inventory");
                for (i, plan) in self.links.iter().enumerate() {
                    if ui.button(format!("Review outfit {} ({})", plan.number, plan.pieces.len())).clicked() {
                        self.reviewing = Some(i);
                    }
                }
            });
        }
        let mut scope = if self.exact_only {2} else if self.matches_only {1} else {0};
        crate::ocean::tabs(ui, &mut scope, [(0,"All pieces"), (1,"Player styles"), (2,"Exact matches")]);
        self.matches_only = scope == 1;
        self.exact_only = scope == 2;
        ui.add_space(4.);
        ui.horizontal_wrapped(|ui| {
            ui.add(egui::TextEdit::singleline(&mut self.query)
                .hint_text("Character, piece, or ID").desired_width(185.));
            if ui.button("Kodak’s pendant").clicked() {
                self.matches_only = false;
                self.exact_only = false;
                self.query = "kodak 1800".into();
                self.cross = view.owner == wardrobe::Owner::Lucia;
                self.group = None;
            }
            if ui.button("Clear filters").clicked() {
                self.query.clear();
                self.group = None;
                self.cross = false;
                self.matches_only = false;
                self.exact_only = false;
            }
            ui.checkbox(&mut self.cross, "Include other fits");
        });
        ui.horizontal_wrapped(|ui| {
            super::super::menu(ui, "npc-wardrobe-type")
                .selected_text(self.group.unwrap_or("All categories"))
                .show_ui(ui, |ui| {
                    ui.selectable_value(&mut self.group, None, "All categories");
                    for group in self
                        .rows
                        .iter()
                        .map(|r| r.category)
                        .collect::<BTreeSet<_>>()
                    {
                        ui.selectable_value(&mut self.group, Some(group), group);
                    }
                });
            ui.weak("Player styles can differ in color and details.");
        });
        let query = self.query.trim().to_lowercase();
        let matches: Vec<_> = self
            .rows
            .iter()
            .filter(|r| {
                (self.cross || !r.foreign || view.owned.contains_key(&r.id))
                    && (!self.exact_only
                        || npc_clothing::shared().contains_key(&r.id)
                            && npc_clothing::player_item(view.owner, r.id))
                    && (!self.matches_only
                        || npc_clothing::player_item(view.owner, r.id)
                        || !npc_clothing::player_versions(view.owner, r.id).is_empty())
                    && self.group.is_none_or(|g| g == r.category)
                    && query
                        .split_whitespace()
                        .all(|t| r.terms.contains(t.trim_start_matches("0x")))
            })
            .collect();
        if matches.is_empty() {
            ui.weak(
                "No mapped inventory slots match. For Lucia’s Kodak test, enable Include other fits.",
            );
            return None;
        }
        let closet = matches
            .iter()
            .filter(|r| npc_clothing::player_item(view.owner, r.id))
            .count();
        let variants = matches
            .iter()
            .filter(|r| !npc_clothing::player_versions(view.owner, r.id).is_empty())
            .count();
        ui.weak(format!("{} results   ·   {closet} exact   ·   {variants} with player styles",matches.len()))
            .on_hover_text("An exact match uses the same item ID. Player styles share the model but can differ in color or details.");
        let mut result = None;
        for i in self.pager.range(
            ui,
            matches.len(),
            6,
            (
                "npc-inventory",
                view.owner.name(),
                self.group,
                self.cross,
                self.matches_only,
                self.exact_only,
                &query,
            ),
        ) {
            let r = matches[i];
            ui.push_id(r.id, |ui| {
                crate::studio_ui::surface(10).show(ui, |ui| {
                    ui.set_min_width(ui.available_width());
                    let owned = view.owned.contains_key(&r.id);
                    let normal = npc_clothing::player_item(view.owner, r.id);
                    let versions=npc_clothing::player_versions(view.owner,r.id);
                    if r.id==KODAK_PENDANT {
                        ui.colored_label(AMBER,"Use a saved outfit for this chain. Adding it to inventory alone didn’t work.")
                            .on_hover_text("The chain appeared on Jason in Mall Rats. Permanent wardrobe ownership is unconfirmed.");
                    }
                    ui.horizontal_wrapped(|ui| {
                        catalog::stills::piece(ui,r.id,None,72.);
                        ui.strong(&r.label)
                            .on_hover_text({
                                use clothing::Visibility;
                                let status = match self.visibility.as_ref().and_then(|(_, v)| v.as_ref().ok()).map(|v| v.get(r.id)) {
                                    Some(Visibility::State(n)) => format!("Unlock value {n}"),
                                    Some(Visibility::Missing) => "No unlock entry. Many ordinary clothes also have none.".into(),
                                    Some(Visibility::NoTable) => "This save has no unlock table.".into(),
                                    _ => "Unlock status unclear.".into(),
                                };
                                format!("Item {:08X} · {status}", r.id)
                            });
                        ui.colored_label(ICE, r.category);
                    });
                    if let Some(&names)=npc_clothing::shared().get(&r.id){
                        let mut split=names.split(", ");
                        if let Some(first)=split.next(){
                            let others=split.count();
                            let who=if others==0 {first.to_string()}else{format!("{first} + {others} others")};
                            ui.label(format!("Worn by {who}")).on_hover_text(names);
                        }
                    }
                    ui.horizontal_wrapped(|ui| {
                        ui.colored_label(
                            if normal { ICE } else { AMBER },
                            if normal {
                                "Exact match"
                            } else if !versions.is_empty() {
                                "Same model"
                            } else if r.foreign {
                                "Different body fit"
                            } else if r.inferred {
                                "NPC only · guessed fit"
                            } else {
                                "NPC only"
                            },
                        );
                        if owned {
                            ui.label(if normal {
                                "In inventory"
                            } else {
                                "Record stored"
                            });
                        }
                        if !versions.is_empty() {
                            if ui.button(format!("Player versions ({})",versions.len())).clicked(){
                                self.versions=Some(r.id);
                            }
                        } else if !normal
                            && let Some(slot) = npc_clothing::inventory_slot(view.owner, r.id)
                            && ui.button("Find alternatives").clicked()
                        {
                            self.alternatives = Some((slot, r.label.clone()));
                        }
                        let states = wardrobe::npc_wear::render_states(view.owner, r.id);
                        if !states.is_empty() {
                            for &state in &states {
                                let confirming = self.confirm_wear == Some((r.id, state));
                                let piece = Piece {garment:r.id, state};
                                if confirming {
                                    wardrobe::npc_wear::layers::toggles(ui, view.owner, piece, &mut self.hidden);
                                }
                                let label=if confirming { format!("Confirm wear · {}",state_name(state)) } else if states.len()==1 {"Wear now".to_string()} else {format!("Wear · {}",state_name(state))};
                                let action=ui.add_enabled(result.is_none(),egui::Button::new(label))
                                    .on_hover_text("Experimental: changes the current look and stores the item. Saved outfits stay unchanged; the game may hide it.");
                                if action.clicked(){
                                    if confirming {
                                        result=Some(wardrobe::npc_wear::wear_with_layers(save,view.owner,piece,&self.hidden)
                                            .map(|_|format!("{} staged on the current look. In-game visibility is unverified.",r.label)));
                                        self.confirm_wear=None;
                                    } else {
                                        self.confirm_wear=Some((r.id,state));
                                        self.hidden=wardrobe::npc_wear::layers::read(save,view,&wardrobe::Outfit{
                                            label:wardrobe::GENERIC,flag:0,pieces:vec![piece]
                                        });
                                    }
                                }
                                if confirming { ui.colored_label(AMBER,wardrobe::npc_wear::NPC_LAYER_NOTE); if ui.small_button("Cancel wear test").clicked(){self.confirm_wear=None;} }
                            }
                        }
                        if !owned {
                            let confirming = self.confirm_record == Some(r.id);
                            let b = ui.add_enabled(
                                result.is_none(),
                                egui::Button::new(if normal {
                                    "Add to wardrobe"
                                } else if confirming {
                                    "Confirm test record"
                                } else {
                                    "Test inventory record"
                                }),
                            );
                            self.pager.track(&b);
                            if b.clicked() && normal {
                                result = Some(
                                    clothing::grant(save, view.owner, r.id)
                                        .map(|_| format!("Added {} to the inventory.", r.label)));
                            } else if b.clicked() && confirming {
                                result = Some(clothing::grant_npc(save, view.owner, r.id).map(|_| {
                                        "Test record stored. No closet unlock or outfit change."
                                            .into()
                                    }));
                                self.confirm_record=None;
                            } else if b.clicked() {
                                self.confirm_record=Some(r.id);
                            }
                            if confirming && !normal { ui.colored_label(AMBER,"Experimental inventory write. This does not unlock the closet or change the outfit. Continue?"); if ui.small_button("Cancel test").clicked(){self.confirm_record=None;} }
                        }
                    });
                });
                ui.add_space(4.);
            });
        }
        result
    }
}
