use super::npc_wear::layers;
use super::{Outfit, Owner, Slot, Wardrobe, npc_clothing, presets};
use crate::{catalog, save::Save};
use eframe::egui::{self, Color32, RichText};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::OnceLock;

#[path = "wardrobe_browser.rs"]
mod browser;

#[path = "jewelry_ui.rs"]
mod jewelry_ui;
#[path = "npc_pieces_ui.rs"]
mod npc_pieces_ui;

fn menu(ui: &egui::Ui, id: &str) -> egui::ComboBox {
    let width = (ui.available_width() - 22.).clamp(62., 225.);
    let height = (ui.ctx().screen_rect().height() * 0.45).clamp(84., 280.);
    egui::ComboBox::from_id_salt(id)
        .width(width)
        .height(height)
        .truncate()
}

#[path = "wardrobe_clothing_ui.rs"]
mod clothes_ui;

// A mission script can reuse a variation from a different cutscene. Keep this
// index out of the saved outfit label, item list and eligibility calculation.
fn scene_title(id: &str) -> Option<&'static str> {
    static TITLES: OnceLock<BTreeMap<&str, &str>> = OnceLock::new();
    TITLES.get_or_init(|| {
        include_str!("../assets/story-search.tsv")
            .lines()
            .map(|r| r.split_once('\t').expect("story search columns"))
            .collect()
    }).get(id).copied()
}

fn matches_look(p: &super::Preset, query: &str, item: Option<u32>) -> bool {
    p.name.to_lowercase().contains(query)
        || p.id.contains(query)
        || scene_title(p.id).is_some_and(|title| title.to_lowercase().contains(query))
        || item.is_some_and(|id| p.outfit.pieces.iter().any(|piece| piece.garment == id))
}

#[cfg(test)]
#[test]
fn script_titles_are_secondary_and_scoped_to_existing_story_looks() {
    let mut count = 0;
    for p in presets() {
        if let Some(title) = scene_title(p.id) {
            count += 1;
            assert!(p.id.contains("-look-"));
            assert!(!p.name.contains(title));
            assert!(matches_look(p, &title.to_lowercase(), None));
            assert!(matches_look(p, &p.name.to_lowercase(), None));
            assert!(matches_look(p, "unused", Some(p.outfit.pieces[0].garment)));
        }
    }
    assert_eq!(count, 12);
    assert_eq!(scene_title("l-look-5d750263"), Some("What's in the Bag?"));
    assert_eq!(scene_title("j-look-5d750263"), None);
    assert_eq!(scene_title("l-get-the-chop-ps5"), None);
}

pub(super) fn preset_preview(ui: &mut egui::Ui, preset: &super::Preset) {
    let pieces = &preset.outfit.pieces;
    let shown = pieces.len().min(5);
    crate::studio_ui::surface(11).show(ui, |ui| {
        ui.set_min_width(ui.available_width());
        ui.horizontal_wrapped(|ui| {
            ui.label(
                RichText::new("Preset preview")
                    .small()
                    .color(Color32::from_rgb(125, 219, 221)),
            );
            ui.strong(preset.name.as_str());
            if let Some(title) = scene_title(preset.id) {
                ui.label(RichText::new(format!("Scene \u{b7} {title}")).color(Color32::from_rgb(154, 220, 241)));
            }
            ui.weak(format!("{} pieces", pieces.len()));
            if pieces.len() > shown {
                ui.label(format!("+{} more", pieces.len() - shown))
                    .on_hover_ui(|ui| {
                        for piece in &pieces[shown..] {
                            ui.label(garment_name(piece.garment, preset.owner));
                        }
                    });
            }
        });
        ui.add_space(3.0);
        let gutter = ui.spacing().item_spacing.x;
        let capacity = (((ui.available_width() + gutter) / (73. + gutter)).floor() as usize)
            .clamp(1, shown.max(1));
        let width = ((ui.available_width() - gutter * capacity.saturating_sub(1) as f32)
            / capacity as f32)
            .clamp(50.0, 128.0);
        for group in pieces[..shown].chunks(capacity) {
            ui.horizontal_top(|ui| {
                for piece in group {
                    ui.allocate_ui_with_layout(
                        egui::vec2(width, (width * 0.70).min(77.0) + 28.0),
                        egui::Layout::top_down(egui::Align::Center),
                        |ui| {
                            ui.set_width(width);
                            let ident = format!("{:08x}", piece.garment);
                            let name = garment_name(piece.garment, preset.owner);
                            let caption = name.split(" (Mascot costume)").next().unwrap_or(&name);
                            let size = egui::vec2(width, (width * 0.70).min(77.0));
                            if !catalog::item_art(ui, "Clothing", &ident, preset.owner.name(), size)
                            {
                                catalog::glyph_preview(ui, "Clothing", size);
                            }
                            ui.add(egui::Label::new(RichText::new(caption).size(12.0)).truncate())
                                .on_hover_text(name);
                        },
                    );
                }
            });
        }
    });
}

#[cfg(test)]
#[test]
fn mascot_preview_lists_costume_pieces_before_staging() {
    let context = egui::Context::default();
    let preset = super::mascot::preset().unwrap();
    let frame = context.run(
        egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(860.0, 420.0),
            )),
            ..Default::default()
        },
        |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| preset_preview(ui, preset));
        },
    );
    let text = frame
        .shapes
        .iter()
        .filter_map(|s| match &s.shape {
            egui::Shape::Text(t) => Some(t.galley.job.text.as_str()),
            _ => None,
        })
        .collect::<Vec<_>>();
    assert!(text.contains(&"Preset preview"));
    assert!(text.contains(&"Animal suit"));
    assert!(text.iter().any(|label| label.contains("5 pieces")));
}

pub(super) fn outfit_name(key: u32) -> String {
    static NAMES: OnceLock<BTreeMap<u32, &'static str>> = OnceLock::new();
    let names = NAMES.get_or_init(|| {
        include_str!("../assets/outfit-labels.tsv")
            .lines()
            .map(|l| {
                let (h, name) = l.split_once('\t').unwrap();
                (u32::from_str_radix(h, 16).unwrap(), name)
            })
            .collect()
    });
    names
        .get(&key)
        .or_else(|| super::story_titles().get(&key))
        .copied()
        .or_else(|| super::costume_picker::title(key))
        .map(|s| s.to_string())
        .unwrap_or_else(|| format!("Game label {key:08X}"))
}

fn display_slot(slot: &Slot) -> String {
    format!(
        "{:02}   {}",
        slot.number,
        if slot.record.empty() {
            "Empty".into()
        } else {
            outfit_name(slot.record.label)
        }
    )
}

fn garment_entry(id: u32, owner: Owner) -> Option<&'static catalog::Item> {
    static NAMES: OnceLock<BTreeMap<(u32, &'static str), &'static catalog::Item>> = OnceLock::new();
    let map = NAMES.get_or_init(|| {
        let mut map = BTreeMap::new();
        for entry in catalog::items().iter().filter(|e| e.group == "Clothing") {
            if let Ok(id) = u32::from_str_radix(&entry.id, 16) {
                for body in ["lucia", "jason"] {
                    if entry.owners.is_empty()
                        || entry.owners.iter().any(|n| n.eq_ignore_ascii_case(body))
                    {
                        map.entry((id, body)).or_insert(entry);
                    }
                }
            }
        }
        map
    });
    map.get(&(id, owner.name())).copied()
}

fn outfit_piece_name(view:&Wardrobe,id:u32)->String {
    view.recovered.get(&id).map(|a|format!("Stolen {} {}",a.name.to_lowercase(),a.number))
        .unwrap_or_else(||garment_name(id,view.owner))
}

pub(super) fn garment_name(id: u32, owner: Owner) -> String {
    if id == npc_clothing::KODAK_PENDANT {
        return "Kodak’s chain".into();
    }
    if id == 0xc3eec7e4 {
        return "Dook’s blue loose-fit jeans · Black cross patches".into();
    }
    garment_entry(id, owner)
        .map(|entry| entry.title.clone())
        .or_else(|| npc_clothing::details(owner, id).map(|entry| entry.name.clone()))
        .unwrap_or_else(|| format!("Garment {id:08X}"))
}

fn garment_category(id: u32, owner: Owner) -> &'static str {
    garment_entry(id, owner)
        .map(|entry| entry.category.as_str())
        .or_else(|| npc_clothing::details(owner, id)?.category.as_deref())
        .unwrap_or("Unidentified")
}

fn category_filter(ui: &mut egui::Ui, selected: &mut Option<&'static str>) {
    static LIST: OnceLock<BTreeSet<&'static str>> = OnceLock::new();
    let categories = LIST.get_or_init(|| {
        catalog::items()
            .iter()
            .filter(|e| e.group == "Clothing")
            .map(|e| e.category.as_str())
            .chain(["Unidentified"])
            .collect()
    });
    menu(ui, "garment-category")
        .selected_text(selected.unwrap_or("All categories"))
        .show_ui(ui, |ui| {
            ui.selectable_value(selected, None, "All categories");
            for &name in categories {
                ui.selectable_value(selected, Some(name), name);
            }
        });
}

fn state_name(id: u32) -> String {
    let named = [
        ("Base", "base"),
        ("Base 2", "base_2"),
        ("Left", "left"),
        ("Down", "down"),
        ("Raised", "raised"),
        ("Open", "open"),
        ("Hood down", "hooddown"),
        ("Hood up", "hoodup"),
        ("Cap backwards", "hatcapbackwards"),
        ("Without belt", "no_belt"),
        ("Short shirt tucked", "tucked_short_tshirt"),
        ("Long shirt tucked", "tucked_long_tshirt"),
        ("Mid shirt tucked", "tucked_mid_tshirt"),
        ("Right holster", "holster_right_alt"),
        ("Alternative gloves", "gloves_alt"),
        ("Variation 1", "var_001"),
        ("Variation 2", "var_002"),
        ("Variation 3", "var_003"),
        ("Variation 7", "var_007"),
        ("State 2", "state_002"),
        ("Helmet raised", "up_helmet"),
    ];
    named
        .iter()
        .find(|(_, word)| {
            let mut h = 0u32;
            for b in word.bytes() {
                h = h.wrapping_add(b as u32);
                h = h.wrapping_add(h << 10);
                h ^= h >> 6;
            }
            h = h.wrapping_add(h << 3);
            h ^= h >> 11;
            h.wrapping_add(h << 15) == id
        })
        .map(|(s, _)| s.to_string())
        .unwrap_or_else(|| format!("State {id:08X}"))
}

struct Draft {
    hidden: layers::Hidden,
    prior_hidden: Option<layers::Hidden>,
    layer_pieces: Vec<super::Piece>,
    key: u32,
    original: Outfit,
    edit: Outfit,
    template: Option<u32>,
    grants: BTreeSet<u32>,
}

impl Draft {
    fn new(slot: &Slot) -> Self {
        Self {
            hidden: layers::Hidden::new(),
            prior_hidden: None,
            layer_pieces: Vec::new(),
            key: slot.key,
            original: slot.record.clone(),
            edit: if slot.record.empty() {
                Outfit::blank()
            } else {
                slot.record.clone()
            },
            template: None,
            grants: BTreeSet::new(),
        }
    }
    fn load_layers(&mut self, save: &Save, view: &Wardrobe) {
        if self.prior_hidden.is_some() && self.layer_pieces == self.edit.pieces {
            return;
        }
        let mut baseline = layers::read(save, view, &self.edit);
        let mut selected = layers::Hidden::new();
        for &piece in &self.edit.pieces {
            let id = piece.garment;
            let previous = self.layer_pieces.iter().find(|old| old.garment == id);
            let available = if baseline.contains_key(&id) || self.hidden.contains_key(&id) {
                layers::ids(view.owner, piece)
            } else {
                BTreeSet::new()
            };
            if let Some(marks) = baseline.get_mut(&id) {
                marks.retain(|mark| available.contains(mark));
                if marks.is_empty() {
                    baseline.remove(&id);
                }
            }
            let mut marks = self.hidden.remove(&id).unwrap_or_default();
            marks.retain(|mark| available.contains(mark));
            if let Some(inherited) = baseline.get(&id) {
                match previous {
                    None => marks.clone_from(inherited),
                    Some(old) if *old != piece => {
                        let old_options = layers::ids(view.owner, *old);
                        marks.extend(inherited.difference(&old_options).copied());
                    }
                    Some(_) => {}
                }
            }
            if !marks.is_empty() {
                selected.insert(id, marks);
            }
        }
        self.hidden = selected;
        self.prior_hidden = Some(baseline);
        self.layer_pieces.clone_from(&self.edit.pieces);
    }

    fn decoration_controls(&mut self, ui: &mut egui::Ui, view: &Wardrobe) {
        let mut titled = false;
        for &piece in &self.edit.pieces {
            if !super::npc_wear::named_visual(view.owner, piece)
                || layers::ids(view.owner, piece).is_empty()
            {
                continue;
            }
            if !titled {
                ui.strong("Outfit decorations");
                ui.weak("Uncheck a print to hide it. Changes are experimental. A garment shared with another look keeps its existing decorations.");
                titled = true;
            }
            ui.push_id(("marks", piece.garment), |ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.label(garment_name(piece.garment, view.owner));
                    layers::toggles(ui, view.owner, piece, &mut self.hidden);
                });
            });
        }
    }

    fn layers_changed(&self) -> bool {
        self.prior_hidden.as_ref().is_some_and(|prior| {
            self.edit.pieces.iter().any(|piece| {
                prior.get(&piece.garment) != self.hidden.get(&piece.garment)
            })
        })
    }
    fn dirty(&self) -> bool {
        self.layers_changed() || self.edit != self.original && !(self.original.empty() && self.edit == Outfit::blank())
    }
}

#[derive(Default)]
struct NpcBrowser {
    chosen_piece: Option<super::Piece>,
    pictures_only: bool,
    individual: bool,
    printed_only: bool,
    ready_only: bool,
    cast_id: Option<&'static str>,
    piece_category: Option<&'static str>,
    search: String,
    kind: Option<npc_clothing::Kind>,
    replace: Option<u32>,
    confirm_wear: Option<Vec<super::Piece>>,
    pages: browser::Pager,
}

impl NpcBrowser {
    fn piece_control(
        &mut self,
        ui: &mut egui::Ui,
        view: &Wardrobe,
        draft: &mut Draft,
        notice: &mut String,
        piece: super::Piece,
    ) {
        let named = garment_name(piece.garment, view.owner);
        let slot_known = view.garment_slot(piece.garment).is_some();
        let ready = super::npc_wear::named_visual(view.owner, piece);
        let entry = npc_clothing::details(view.owner, piece.garment);
        let mut preview = draft.edit.clone();
        let effect = view.stage_npc_piece(&mut preview, piece, self.replace);
        let ordinary = npc_clothing::player_item(view.owner, piece.garment);
        let same = draft.edit.pieces.contains(&piece);
        let details = format!(
            "Garment {:08X} · Wearing state {:08X}",
            piece.garment, piece.state
        );
        let status = match &effect {
            Ok(Some(id)) if *id == piece.garment => {
                if same {
                    "Already in outfit".into()
                } else {
                    "Changes fit".into()
                }
            }
            Ok(Some(id)) => format!("Replaces {}", garment_name(*id, view.owner)),
            Ok(None) if slot_known => "Adds a layer".into(),
            Ok(None) => "Layer unknown".into(),
            Err(msg) => msg.clone(),
        };
        ui.horizontal_wrapped(|ui| {
            crate::catalog::stills::piece(ui,piece.garment,npc_clothing::archived(piece).map(|a|a.model),86.);
            let action = if self.individual { "Add to outfit" } else if ordinary { "Stage piece" } else { "Test piece" };
            if ui
                .add_enabled(effect.is_ok() && !same, egui::Button::new(action))
                .on_hover_text(if ordinary {
                    "Use this player item and add it to inventory if needed."
                } else {
                    if ready { "Include this piece and its appearance when applying the outfit." }
                    else { "Only the outfit entry is available. The game may skip this piece." }
                })
                .clicked()
                && let Ok(previous) = effect
            {
                if let Some(id) = previous {
                    draft.grants.remove(&id);
                }
                if ordinary && !view.owned.contains_key(&piece.garment) {
                    draft.grants.insert(piece.garment);
                }
                draft.edit = preview;
                draft.template = None;
                self.replace = None;
                *notice = if ordinary {
                    format!("Staged {named}.")
                } else {
                    if ready { format!("Staged {named} with matching visuals.") }
                    else { format!("Staged {named} without visuals.") }
                };
            }
            ui.strong(&named).on_hover_text(&details);
            if let Some(entry) = entry {
                Self::palette(ui, entry);
            }
        });
        ui.horizontal_wrapped(|ui| {
            if ordinary {
                ui.colored_label(crate::studio_ui::ICE, "Player item");
            } else {
                let tested = view.owner == Owner::Jason && super::npc_wear::MALL_RATS.contains(&piece);
                if tested && ready {
                    crate::studio_ui::Console::PlayStation.confirmed(ui, "Seen on Jason in the saved Mall Rats outfit. Other combinations and wardrobe ownership are unverified.");
                } else {
                    let badge = if !ready { "Entry only" } else if !slot_known { "Visual only" } else { "NPC · matched" };
                    ui.colored_label(if ready {crate::studio_ui::ICE} else {crate::studio_ui::AMBER}, badge);
                }
                if !layers::ids(view.owner,piece).is_empty() {
                    ui.label("Decoration");
                }
            }
            ui.label(status);
            let state = state_name(piece.state);
            if state != "Base" {
                ui.colored_label(crate::studio_ui::ICE, state)
                    .on_hover_text(details);
            }
        });
        ui.add_space(5.);
    }

    fn palette(ui: &mut egui::Ui, garment: &npc_clothing::Garment) {
        if garment.swatches.is_empty() {
            return;
        }
        let (rect, response) = ui.allocate_exact_size(
            egui::vec2(14. * garment.swatches.len() as f32, 16.),
            egui::Sense::hover(),
        );
        for (i, &[r, g, b]) in garment.swatches.iter().enumerate() {
            let center = egui::pos2(rect.left() + 7. + 14. * i as f32, rect.center().y);
            ui.painter().circle(
                center,
                5.5,
                Color32::from_rgb(r, g, b),
                egui::Stroke::new(0.8, Color32::from_white_alpha(110)),
            );
        }
        response.on_hover_text("Reference colors from GTA VI Explorer. Lighting may vary in game.");
    }

    fn show(&mut self, ui: &mut egui::Ui, view: &Wardrobe, draft: &mut Draft, notice: &mut String, mut side: Option<&mut egui::Ui>) {
        use npc_clothing::Kind;

        ui.horizontal_wrapped(|ui| {
            ui.add(egui::TextEdit::singleline(&mut self.search)
                .desired_width((ui.available_width()-595.).clamp(190.,380.))
                .hint_text("Search NPC, garment name, or ID"));
            ui.selectable_value(&mut self.individual, false, "By outfit");
            ui.selectable_value(&mut self.individual, true, "Individual pieces");

            let cast: &[(&str, &str)] = match view.owner {
                Owner::Jason => &[
                    ("Dook", "dook"),
                    ("Boobie", "boobie_ike"),
                    ("Cal", "cal"),
                    ("Dre'Quan", "drequan"),
                    ("Andrés", "andres_deleon"),
                    ("Raul", "raul"),
                ],
                Owner::Lucia => &[
                    ("Andrea", "andrea"),
                    ("Camila", "camila_fuentes"),
                    ("Kat", "kat"),
                    ("Baelux", "nastydimez_baelux"),
                    ("Roxy", "nastydimez_roxyrashad"),
                    ("Vicki", "vicki"),
                ],
            };
            if self
                .cast_id
                .is_some_and(|id| !cast.iter().any(|&(_, key)| key == id))
            {
                self.cast_id = None;
                self.replace = None;
            }
            let selected = cast
                .iter()
                .find(|(_, id)| Some(*id) == self.cast_id)
                .map(|(name, _)| *name)
                .unwrap_or("Featured characters");
            menu(ui, "npc-featured-cast")
                .selected_text(selected)
                .show_ui(ui, |ui| {
                    if ui
                        .selectable_value(&mut self.cast_id, None, "All characters")
                        .clicked()
                    {
                        self.kind = None;
                        self.replace = None;
                    }
                    for &(name, id) in cast {
                        if ui
                            .selectable_value(&mut self.cast_id, Some(id), name)
                            .clicked()
                        {
                            self.kind = Some(Kind::Cast);
                            self.replace = None;
                        }
                    }
                });
            if (!self.search.is_empty() || self.cast_id.is_some() || self.piece_category.is_some() || self.printed_only || self.ready_only)
                && ui.small_button("Clear search").clicked()
            {
                self.cast_id = None;
                self.search.clear();
                self.piece_category = None;
                self.printed_only = false;
                self.ready_only = false;
                self.kind = None;
                self.replace = None;
            }
        });
        ui.horizontal_wrapped(|ui| {
            ui.selectable_value(&mut self.kind, None, "All NPCs");
            ui.selectable_value(&mut self.kind, Some(Kind::Cast), "Story cast");
            ui.selectable_value(&mut self.kind, Some(Kind::People), "Ambient NPCs");
            if self.kind != Some(Kind::Cast) {
                self.cast_id = None;
            }
        if self
            .replace
            .is_some_and(|id| !draft.edit.pieces.iter().any(|piece| piece.garment == id))
        {
            self.replace = None;
        }
        if !draft.edit.pieces.is_empty(){
            ui.label("Replace");
            menu(ui, "npc-piece-replacement")
                .selected_text(
                    self.replace
                        .map(|id| garment_name(id, view.owner))
                        .unwrap_or_else(|| "Automatic by clothing slot".into()),
                )
                .show_ui(ui, |ui| {
                    ui.selectable_value(&mut self.replace, None, "Automatic by clothing slot");
                    for piece in &draft.edit.pieces {
                        ui.selectable_value(
                            &mut self.replace,
                            Some(piece.garment),
                            garment_name(piece.garment, view.owner),
                        );
                    }
                });
        }
        });
        let query = self.search.trim().to_lowercase();
        if view.owner == Owner::Jason {
            side.as_deref_mut().unwrap_or(ui).horizontal_wrapped(|ui| {
                if ui.button("Stage Mall Rats").on_hover_text("Replace this outfit draft with five pieces. Apply to confirm.").clicked() {
                    match super::npc_wear::mall_rats(view) {
                        Ok(edit) => {
                            draft.edit = edit;
                            draft.grants.clear();
                            draft.template = None;
                            self.replace = None;
                            self.confirm_wear = None;
                            *notice = "Five pieces staged. Apply to update just this outfit.".into();
                        }
                        Err(error) => *notice = error,
                    }
                }
                crate::studio_ui::Console::PlayStation.confirmed(ui, "All five pieces appeared together on Jason in a saved outfit. This does not unlock them in the wardrobe.");
                ui.weak("5-piece outfit").on_hover_text("Tank, cross jeans, chain, bracelet and white shoes");
            });
        }
        side.as_deref_mut().unwrap_or(ui).weak("NPC pieces sit over player clothes and may clip. They stay with this outfit.");
        if self.individual {
            self.show_pieces(ui, view, draft, notice, &query);
            return;
        }
        let matches: Vec<_> = npc_clothing::outfits()
            .iter()
            .filter(|outfit| {
                outfit.body == view.owner
                    && self.cast_id.is_none_or(|id| outfit.id == id)
                    && self.kind.is_none_or(|kind| outfit.kind == kind)
                    && outfit.matches(&query)
            })
            .collect();
        if matches.is_empty() {
            ui.weak("No matching NPC clothing for this body.");
            return;
        }
        let range = self.pages.range(
            ui,
            matches.len(),
            6,
            (
                "npc-outfits",
                self.cast_id,
                view.owner.name(),
                self.kind.map(|kind| kind as u8),
                &query,
            ),
        );
        for i in range {
            let outfit = matches[i];
            let title = match &outfit.label {
                Some(label) => format!("{} · {label}", outfit.name),
                None => outfit.name.clone(),
            };
            egui::CollapsingHeader::new(title)
                .id_salt(("npc-outfit", &outfit.id, outfit.outfit, !query.is_empty()))
                .default_open(matches.len() == 1 || outfit.pick_only && outfit.outfit < 1000 && !query.is_empty())
                .show(ui, |ui| {
                    if outfit.outfit >= 1000 && outfit.pick_only {
                        ui.weak("Partial look. Choose individual pieces to keep your other layers.");
                    }
                    if outfit.outfit >= 100 && !outfit.pick_only {
                        ui.weak("Replaces all staged clothing in this outfit. Keeps your character’s face and hair.");
                    }
                    if !outfit.pick_only && ui.button("Test whole NPC outfit").clicked() {
                        draft.edit.pieces = outfit.pieces().collect();
                        draft.template = None;
                        draft.grants=draft.edit.pieces.iter().map(|p|p.garment).filter(|id|npc_clothing::player_item(view.owner,*id)&&!view.owned.contains_key(id)).collect();
                        self.replace = None;
                        *notice =
                            format!("Staged {}’s clothing for this saved outfit.", outfit.name);
                    }
                    for piece in outfit.display_pieces(&query) {
                        ui.push_id(piece.garment, |ui| {
                            self.piece_control(ui, view, draft, notice, piece);
                        });
                    }
                });
        }
    }
}

#[path = "outfit_sharing.rs"]
mod sharing;

#[derive(Default)]
pub struct WardrobePanel {
    #[cfg(feature="ui-capture")]
    stage_example: bool,
    who: Owner,
    cached: Option<Result<Wardrobe, String>>,
    revision: u64,
    draft: Option<Draft>,
    notice: String,
    choices: Vec<(u32, String)>,
    additions: Vec<(u32, String)>,
    outfit_task: usize,
    builder: browser::Builder,
    npc_clothes: NpcBrowser,
    jewelry: jewelry_ui::Browser,
    remembered_slots: [Option<u32>; 2],
    costumes: super::costume_picker::Browser,
    preset_id: Option<&'static str>,
    browse_presets: bool,
    story_presets: bool,
    preset_query: String,
    sharing: sharing::Sharing,
    clothes: clothes_ui::ClothesPanel,
    vest: super::vest::Panel,
    view: usize,
}

#[path="outfit_board.rs"]
mod board;
use board::backdrop;
impl WardrobePanel {
    #[cfg(feature = "ui-capture")]
    pub fn preview_npc_closet(&mut self) {
        self.who = Owner::Jason;
        self.view = 2;
        self.clothes.npc_mode = true;
    }

    #[cfg(feature = "ui-capture")]
    pub fn preview_streetwear(&mut self, mall_rats: bool) {
        self.stage_example = true;
        self.who = if mall_rats { Owner::Jason } else { Owner::Lucia };
        self.outfit_task = 2;
        self.npc_clothes.individual = true;
        self.npc_clothes.piece_category = (!mall_rats).then_some("Jackets");
        self.npc_clothes.cast_id = Some(if mall_rats { "dook" } else { "andrea" });
        self.npc_clothes.search.clear();
        self.npc_clothes.pictures_only = mall_rats;
        self.npc_clothes.kind = Some(npc_clothing::Kind::Cast);
        self.browse_presets = false;
    }

    pub fn has_pending(&self) -> bool {
        self.draft.as_ref().is_some_and(Draft::dirty) || (self.view == 1 && self.clothes.pending())
    }

    /// Select the gallery preset without replacing a staged edit or changing save bytes.
    pub fn focus_mascot(&mut self) -> bool {
        super::mascot::preset().is_some_and(|p| self.focus_costume(std::slice::from_ref(p)))
    }

    pub fn has_preset(id: &str) -> bool {
        super::costume_gallery::resolve(id).is_some()
    }

    pub fn focus_preset(&mut self, id: &str) -> bool {
        super::costume_gallery::options(id).is_some_and(|p| self.focus_costume(&p))
    }

    fn focus_costume(&mut self, choices: &[super::Preset]) -> bool {
        let Some(preset) = choices.first() else { return false; };
        if self.has_pending() {
            return false;
        }
        if self.who != preset.owner {
            *self = Self {
                who: preset.owner,
                ..Self::default()
            };
        }
        self.view = 0;
        self.sharing = sharing::Sharing::default();
        self.costumes.focus_card(choices);
        self.story_presets = false;
        self.preset_query.clear();
        self.browse_presets = true;
        true
    }

    /// Reset the panel when opening a different story slot. True signals a committed local edit.
    pub fn show(&mut self, ui: &mut egui::Ui, save: &mut Save) -> bool {
        self.contents(ui,save,false,None)
    }

    fn prepare(&mut self, save: &Save) {
        let dirty = self.has_pending();
        if !dirty && self.revision != save.revision() {
            self.cached = None;
            self.draft = None;
        }
        if self.cached.is_none() {
            self.revision = save.revision();
            self.cached = Some(Wardrobe::read(save, self.who));
            if let Some(Ok(view)) = &self.cached {
                self.choices = view
                    .owned
                    .keys()
                    .filter(|id| view.states.contains_key(*id))
                    .map(|&id| (id, garment_name(id, self.who)))
                    .collect();
                self.choices
                    .sort_by_cached_key(|(id, name)| (name.to_lowercase(), *id));
                self.additions = super::clothing::catalogue()
                    .iter()
                    .filter(|(id, g)| {
                        g.ordinary
                            && g.fits(self.who)
                            && !view.owned.contains_key(*id)
                            && view.states.contains_key(*id)
                    })
                    .map(|(&id, _)| (id, garment_name(id, self.who)))
                    .collect();
                self.additions
                    .sort_by_cached_key(|(id, name)| (name.to_lowercase(), *id));
            }
        }
        if self.view == 0
            && let Some(Ok(view)) = &self.cached
        {
            self.draft.get_or_insert_with(|| {
                Draft::new(
                    view.slots
                        .iter()
                        .find(|s| {
                            Some(s.key)
                                == self.remembered_slots
                                    [if self.who == Owner::Lucia { 0 } else { 1 }]
                        })
                        .or_else(|| {
                            view.slots
                                .iter()
                                .find(|s| s.record.empty() && s.key != view.active)
                        })
                        .or_else(|| view.slots.iter().find(|s| s.key != view.active))
                        .unwrap_or(&view.slots[0]),
                )
            });
        }
    }

    pub(crate) fn ocean(&mut self, ui: &mut egui::Ui, save: &mut Save) -> bool {
        use crate::ocean;
        if self.view != 3 {
            self.prepare(save);
        }
        #[cfg(feature="ui-capture")]
        if std::mem::take(&mut self.stage_example)
            && let (Some(Ok(view)), Some(draft)) = (&self.cached, &mut self.draft) {
            if self.who==Owner::Jason {
                if let Ok(edit)=super::npc_wear::mall_rats(view){draft.edit=edit;}
            }else if let Some(slot)=view.slots.iter().find(|s| !s.record.empty() && s.key!=view.active){
                *draft=Draft::new(slot);
            }
        }
        let builder = !self.sharing.open && self.view == 0
            && !self.browse_presets
            && self.outfit_task == 0
            && matches!((&self.cached,&self.draft),(Some(Ok(v)),Some(d)) if v.active!=d.key);
        let (scene, dock) = ocean::layout(ui, self.builder.dock.expanded, builder);
        if builder && let (Some(Ok(view)), Some(draft)) = (&self.cached, &mut self.draft) {
            self.builder.inventory(
                ui,
                dock,
                view,
                draft,
                &self.choices,
                &self.additions,
                &mut self.notice,
            );
        }
        if !scene.is_positive() {
            return false;
        }
        let (name, bytes) = match self.who {
            Owner::Lucia => (
                "Lucia",
                include_bytes!("../assets/art/lucia-screenshot.jpg").as_slice(),
            ),
            Owner::Jason => (
                "Jason",
                include_bytes!("../assets/art/jason-screenshot.jpg").as_slice(),
            ),
        };
        let photo = (!crate::studio_ui::focus_mode(ui.ctx()))
            .then(|| backdrop(ui.ctx(), name, bytes))
            .flatten();
        let label = match self.view {
            0 => self
                .draft
                .as_ref()
                .and_then(|d| {
                    self.cached
                        .as_ref()?
                        .as_ref()
                        .ok()?
                        .slots
                        .iter()
                        .find(|s| s.key == d.key)
                        .map(|s| {
                            format!(
                                "Outfit {:02}    /    {} pieces",
                                s.number,
                                d.edit.pieces.len()
                            )
                        })
                })
                .unwrap_or_default(),
            1 => "Current look".into(),
            2 => "Clothing inventory".into(),
            _ => "Body armour".into(),
        };
        let key = (
            "outfit",
            self.who.name(),
            self.view,
            self.outfit_task,
            self.browse_presets,
            self.sharing.open,
            self.draft.as_ref().map(|d| d.key),
        );
        if scene.width() >= 1100. && scene.height() >= 560. && !crate::studio_ui::focus_mode(ui.ctx()) {
            return ocean::closet(ui, scene, photo, name, key, |ui,side,board| {
                let changed=self.contents(ui,save,true,Some(side));
                if name.eq_ignore_ascii_case(self.who.name()) {self.outfit_board(board);}
                changed
            });
        }
        ocean::scene(
            ui,
            scene,
            photo,
            Some(match self.who { Owner::Jason => 0.39, Owner::Lucia => 0.54 }),
            "CHARACTER",
            name,
            &label,
            key,
            !builder,
            |ui| self.contents(ui, save, true,None),
        )
    }

    fn contents(&mut self, ui: &mut egui::Ui, save: &mut Save, ocean: bool, mut side: Option<&mut egui::Ui>) -> bool {
        let dirty = self.has_pending();
        let previous = self.who;
        if let Some(rail)=side.as_deref_mut(){
            ui.label(RichText::new("Wardrobe").font(egui::FontId::new(50.,egui::FontFamily::Name("ocean".into()))).color(egui::Color32::from_rgb(255,246,234)));
            rail.horizontal_wrapped(|ui|{
                ui.label(RichText::new(if self.who == Owner::Jason {"Jason"}else{"Lucia"}).font(crate::studio_ui::display(23.)).color(crate::studio_ui::PINK));
                ui.add_enabled_ui(!dirty,|ui|{
                    let (other, caption)=if self.who==Owner::Jason{(Owner::Lucia,"Switch to Lucia")}else{(Owner::Jason,"Switch to Jason")};
                    if ui.button(caption).clicked(){self.who=other;}
                });
            });
        }else{
        ui.horizontal(|ui| {
            if ocean {
                ui.label(RichText::new("Wardrobe").font(crate::studio_ui::display(25.)));
                ui.add_space((ui.available_width() - 149.).max(0.));
            }
            ui.add_enabled_ui(!dirty, |ui| {
                crate::studio_ui::tabs(
                    ui,
                    &mut self.who,
                    [(Owner::Lucia, "Lucia"), (Owner::Jason, "Jason")],
                );
            });
        });
        }
        if self.who != previous {
            self.sharing.message.clear();
            self.npc_clothes.confirm_wear = None;
            self.cached = None;
            self.draft = None;
            self.notice.clear();
            self.clothes = clothes_ui::ClothesPanel::default();
        }
        side.as_deref_mut().unwrap_or(ui).add_enabled_ui(!dirty, |ui| {
            if ocean {
                crate::ocean::tabs(
                    ui,
                    &mut self.view,
                    [
                        (0, "Saved outfits"),
                        (1, "Current look"),
                        (2, "Clothing inventory"),
                        (3, "Body armour"),
                    ],
                );
                return;
            }
            ui.horizontal_wrapped(|ui| {
                ui.selectable_value(&mut self.view, 0, "Saved outfits");
                ui.selectable_value(&mut self.view, 1, "Current look");
                ui.selectable_value(&mut self.view, 2, "Clothing inventory");
                ui.selectable_value(&mut self.view, 3, "Body armour");
            });
        });
        if self.view != 0 {
            self.sharing = sharing::Sharing::default();
        }
        if self.view == 3 {
            return self.vest.show(ui, save, self.who);
        }
        self.prepare(save);
        let view = match self.cached.as_ref().unwrap() {
            Ok(view) => view,
            Err(message) => {
                ui.label(message);
                return false;
            }
        };
        if self.view != 0 {
            let result = if self.view == 1 {
                self.clothes.current(ui, view, save)
            } else {
                self.clothes.inventory(ui, view, save)
            };
            match result {
                Some(Ok(message)) => {
                    self.notice = message;
                    self.cached = None;
                    self.draft = None;
                    return true;
                }
                Some(Err(message)) => self.notice = message,
                None => {}
            }
            if !self.notice.is_empty() {
                ui.label(&self.notice);
            }
            return false;
        }
        let draft = self.draft.as_mut().unwrap();
        let old_key = draft.key;
        let mut key = old_key;
        if ocean {
            side.as_deref_mut().unwrap_or(ui).add_enabled_ui(!dirty, |ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing.x = 4.;
                    ui.spacing_mut().button_padding.x = 9.;
                    ui.strong("Outfit");
                    for slot in &view.slots {
                        let title = if slot.key == view.active {
                            format!("{:02} •", slot.number)
                        } else {
                            format!("{:02}", slot.number)
                        };
                        ui.selectable_value(&mut key, slot.key, title)
                            .on_hover_text(display_slot(slot));
                    }
                    if let Some(slot) = view.slots.iter().find(|s| s.key == key) {
                        ui.colored_label(
                            crate::studio_ui::ICE,
                            if slot.record.empty() {
                                "Empty".into()
                            } else {
                                outfit_name(slot.record.label)
                            },
                        );
                    }
                });
            });
        } else {
            crate::studio_ui::surface(13).show(ui, |ui| {
                ui.set_min_width(ui.available_width());
                ui.horizontal_wrapped(|ui| {
                    ui.label("Outfit slot");
                    ui.add_enabled_ui(!dirty, |ui| {
                        menu(ui, "outfit-target")
                            .selected_text(display_slot(
                                view.slots.iter().find(|s| s.key == old_key).unwrap(),
                            ))
                            .show_ui(ui, |ui| {
                                for slot in &view.slots {
                                    let label = if slot.key == view.active {
                                        format!("{} · wearing", display_slot(slot))
                                    } else {
                                        display_slot(slot)
                                    };
                                    ui.selectable_value(&mut key, slot.key, label);
                                }
                            });
                    });
                });
            });
        }
        if key != old_key {
            self.sharing.message.clear();
            self.npc_clothes.confirm_wear = None;
            *draft = Draft::new(view.slots.iter().find(|s| s.key == key).unwrap());
            self.notice.clear();
        }
        draft.load_layers(save,view);
        self.remembered_slots[if self.who == Owner::Lucia { 0 } else { 1 }] = Some(draft.key);
        let share_ui=if self.sharing.open {&mut *ui} else {side.as_deref_mut().unwrap_or(ui)};
        if self.sharing.show(share_ui, save, view, draft) {
            let number = view.slots.iter().find(|s| s.key == draft.key).unwrap().number;
            self.notice = format!("Recipe applied to outfit slot {number}. Current look unchanged.");
            self.cached = None;
            self.draft = None;
            self.npc_clothes.confirm_wear = None;
            self.browse_presets = false;
            return true;
        }
        if self.sharing.open && draft.key != view.active && !draft.dirty() {
            return false;
        }
        let missing = draft
            .edit
            .pieces
            .iter()
            .filter(|p| {
                npc_clothing::contains(view.owner, **p)
                    && !npc_clothing::player_item(view.owner, p.garment)
            })
            .count();
        if missing > 0 && draft.key != view.active && !self.browse_presets {
            draft.decoration_controls(ui, view);
        }
        if missing > 0 {
            ui.label(format!("NPC pieces · {missing}"));
            let ready = draft.edit.pieces.iter().filter(|&&p| super::npc_wear::named_visual(view.owner,p)).count();
            if !super::npc_wear::has_visual_cache(save,view) {
                ui.weak("This file has no visual cache. Only outfit entries can be staged.");
            } else if ready < missing {
                ui.weak(format!("{ready} of {missing} NPC pieces have visuals. Remove entry-only pieces to include visuals."));
            } else if draft.dirty() {
                ui.weak("Apply with visuals to prepare this outfit without changing your current look.");
            }
            if !draft.dirty() && draft.key!=view.active {
                let pieces:Vec<_>=draft.edit.pieces.iter().copied().filter(|piece|
                    super::npc_wear::render_states(view.owner,piece.garment)
                        .contains(&piece.state)).collect();
                if ready == missing && super::npc_wear::has_visual_cache(save,view) {
                        ui.strong(format!("Saved outfit · {}", outfit_name(draft.edit.label)));
                        ui.label("Adds visuals and known clothing layers. Your current look stays the same.");
                        if ui.button("Prepare NPC pieces for this outfit").clicked() {
                            match super::npc_wear::prepare_named(save, view.owner, draft.key, &draft.edit) {
                                Ok(n) => {
                                    self.notice = format!("Prepared {n} NPC pieces for {}. Current look unchanged.", outfit_name(draft.edit.label));
                                    self.cached = None;
                                    self.draft = None;
                                    self.npc_clothes.confirm_wear = None;
                                    return true;
                                }
                                Err(reason) => self.notice = reason,
                            }
                        }
                        ui.separator();
                }
                if !pieces.is_empty() {
                    ui.strong("Wear on current look");
                    ui.label("Applies to this character in this save. Your saved outfits stay the same.");
                    if pieces.len() < missing {
                        ui.weak(format!("{} of {missing} have matching appearance data. Only the pieces below can be applied.", pieces.len()));
                    }
                    ui.horizontal_wrapped(|ui|{
                        if pieces.len() > 1 && ui.button(format!("Wear {} listed pieces", pieces.len())).clicked() {
                            self.npc_clothes.confirm_wear = Some(pieces.clone());
                        }
                        for &piece in &pieces{
                            let label = format!("{} · {}", garment_name(piece.garment,view.owner), state_name(piece.state));
                            if ui.button(label).on_hover_text(format!("Garment {:08X} · State {:08X}", piece.garment, piece.state)).clicked(){self.npc_clothes.confirm_wear=Some(vec![piece]);}
                        }
                    });
                    if let Some(selected) = self.npc_clothes.confirm_wear.as_deref()
                        .filter(|list| list.iter().all(|p| pieces.contains(p))) {
                        let names = selected.iter().map(|p| garment_name(p.garment, view.owner)).collect::<Vec<_>>().join(", ");
                        ui.label(format!("Selected · {names}"));
                        ui.colored_label(crate::studio_ui::AMBER, super::npc_wear::NPC_LAYER_NOTE);
                        if ui.button("Apply to current look").clicked(){
                            match super::npc_wear::wear_from_outfit(save,view.owner,draft.key,selected){
                                Ok(())=>{self.notice=format!("Staged on the current look · {names}. Saved outfits unchanged.");self.cached=None;self.draft=None;self.npc_clothes.confirm_wear=None;return true;}
                                Err(reason)=>self.notice=reason,
                            }
                        }
                        if ui.small_button("Cancel").clicked(){self.npc_clothes.confirm_wear=None;}
                    }
                }
            }
        }
        let worn = draft.key == view.active;
        if worn {
            ui.label("This outfit is currently worn. Choose another slot to edit.");
            if !self.notice.is_empty() {
                ui.label(&self.notice);
            }
            return false;
        }
        if ocean {
            let mut tab=if self.browse_presets{4}else{self.outfit_task};
            crate::ocean::tabs(ui,&mut tab,[(0,"Build outfit"),(4,"Browse presets"),(1,"NPC jewelry"),(2,"NPC clothing"),(3,"Copy pieces")]);
            self.browse_presets=tab==4;
            if !self.browse_presets{self.outfit_task=tab;}
        }else{
        crate::studio_ui::tabs(
            ui,
            &mut self.browse_presets,
            [(false, "Build outfit"), (true, "Browse presets")],
        );
        }
        if self.browse_presets {
            ui.horizontal_wrapped(|ui| {
                ui.selectable_value(&mut self.story_presets, false, "Costume presets");
                ui.selectable_value(&mut self.story_presets, true, "Mission and story looks");
            });
            if !self.story_presets {
                if let Some(preset) = self.costumes.show(ui, view) {
                    draft.template = None;
                    draft.grants.clear();
                    draft.edit = preset.outfit;
                    self.browse_presets = false;
                    self.notice = format!("Staged {} in slot {}. Review before applying.",
                        preset.name, view.slots.iter().find(|s| s.key == draft.key).unwrap().number);
                }
                return false;
            }
            ui.add(
                egui::TextEdit::singleline(&mut self.preset_query)
                    .desired_width(ui.available_width().min(380.))
                    .hint_text("Find a mission or look…"),
            );
            let query = self.preset_query.trim().to_lowercase();
            let search_item = u32::from_str_radix(query.trim_start_matches("0x"), 16).ok();
            let offered: Vec<_> = presets()
                .iter()
                .filter(|p| {
                    p.owner == view.owner
                        && matches_look(p, &query, search_item)
                })
                .collect();
            if offered.is_empty() {
                ui.weak("No presets match the search.");
            }
            if !offered.is_empty() {
                let default = offered[0];
                let mut chosen = offered
                    .iter()
                    .find(|p| Some(p.id) == self.preset_id)
                    .map_or(default.id, |p| p.id);
                ui.horizontal_wrapped(|ui| {
                    ui.label("Preset");
                    menu(ui, "costume-preset")
                        .selected_text(offered.iter().find(|p| p.id == chosen).unwrap().name.as_str())
                        .show_ui(ui, |ui| {
                            for p in &offered {
                                ui.selectable_value(&mut chosen, p.id, p.name.as_str());
                            }
                        });
                    self.preset_id = Some(chosen);
                    let preset = offered.iter().find(|p| p.id == chosen).unwrap();
                    let missing: Vec<_> = preset
                        .required
                        .iter()
                        .filter(|id| !view.owned.contains_key(id))
                        .collect();
                    let (grantable, blocked): (Vec<&u32>, Vec<&u32>) =
                        missing.into_iter().partition(|id| {
                            self.story_presets
                                && super::clothing::catalogue()
                                    .get(id)
                                    .is_some_and(|p| p.ordinary && p.fits(view.owner))
                        });
                    let destination = if draft.original.empty() {
                        "in empty slot"
                    } else {
                        "over this outfit"
                    };
                    let caption = format!("Stage {} {destination}", preset.name);
                    if ui
                        .add_enabled(blocked.is_empty(), egui::Button::new(caption).wrap())
                        .clicked()
                    {
                        draft.template = None;
                        draft.grants = grantable.iter().map(|id| **id).collect();
                        draft.edit = preset.outfit.clone();
                        self.browse_presets = false;
                        self.notice = format!(
                            "{} staged with {} pieces.",
                            preset.name,
                            preset.outfit.pieces.len()
                        );
                    }
                    if !blocked.is_empty() {
                        ui.weak(format!(
                            "Requires {}",
                            blocked
                                .iter()
                                .map(|id| garment_name(**id, view.owner))
                                .collect::<Vec<_>>()
                                .join(", ")
                        ));
                    }
                });
                preset_preview(ui, offered.iter().find(|p| p.id == chosen).unwrap());
            }
            return false;
        }
        if !self.notice.is_empty() {
            ui.label(RichText::new(&self.notice).color(crate::studio_ui::ICE));
        }
        if !ocean {
            crate::studio_ui::tabs(ui, &mut self.outfit_task, [
                (0, "Player clothing"), (1, "NPC jewelry"), (2, "NPC clothing"), (3, "Copy pieces")
            ]);
        }
        if self.outfit_task == 3 {
            if !view.recovered.is_empty() {
                ui.strong("Stolen hats & glasses");
                ui.weak("From this character’s save. Pick a piece to replace just that layer in this outfit.");
                ui.horizontal_wrapped(|ui| {
                    let mut options=view.recovered.iter().collect::<Vec<_>>();
                    options.sort_by_key(|(_,e)|(e.slot,e.number));
                    for (&id,entry) in options {
                        let current=draft.edit.pieces.iter().any(|p|p.garment==id);
                        let label=format!("{} {}",entry.name,entry.number);
                        if ui.add_enabled(!current,egui::Button::new(&label).selected(current))
                            .on_hover_text(format!("Item {id:08X} · {} recorded styles",entry.states.len())).clicked(){
                            match view.stage_recovered(&mut draft.edit,id) {
                                Ok(old)=>{
                                    if let Some(prior)=old {draft.grants.remove(&prior);}
                                    draft.template=None;
                                    self.notice=format!("{label} staged. Your inventory stays unchanged.");
                                }
                                Err(msg)=>self.notice=msg,
                            }
                        }
                    }
                });
                for p in &mut draft.edit.pieces {
                    if let Some(entry)=view.recovered.get(&p.garment){
                        ui.horizontal_wrapped(|ui|{
                            ui.label(format!("{} {} · Style",entry.name,entry.number));
                            for (index,&value) in entry.states.iter().enumerate(){
                                let name=if value==0x44e21c90 {"Base".to_owned()}else{format!("{}",index+1)};
                                if ui.selectable_value(&mut p.state,value,name).on_hover_text(state_name(value)).changed(){
                                    draft.template=None;
                                    self.notice="Style staged for this outfit.".into();
                                }
                            }
                        });
                    }
                }
                ui.separator();
            }
            let old_template = draft.template;
            ui.horizontal_wrapped(|ui| {
                ui.label("Copy outfit pieces");
                menu(ui, "outfit-template")
                    .selected_text(
                        view.slots
                            .iter()
                            .find(|s| Some(s.key) == draft.template)
                            .map(display_slot)
                            .unwrap_or_else(|| "Choose a saved outfit".into()),
                    )
                    .show_ui(ui, |ui| {
                        for slot in &view.slots {
                            if !slot.record.pieces.is_empty() {
                                ui.selectable_value(
                                    &mut draft.template,
                                    Some(slot.key),
                                    display_slot(slot),
                                );
                            }
                        }
                    });
            });
            if old_template != draft.template {
                draft.edit = view
                    .slots
                    .iter()
                    .find(|s| Some(s.key) == draft.template)
                    .map(|s| s.record.clone())
                    .unwrap_or_else(Outfit::blank);
                draft.grants.clear();
            }
            ui.horizontal_wrapped(|ui| {
                if ui.button("Copy current look").clicked() {
                    match view.current_template(draft.edit.label) {
                        Ok(edit) => {
                            draft.edit = edit;
                            draft.grants.clear();
                            draft.template = None;
                            self.notice =
                                "Staged the active outfit’s recorded pieces and wearing states."
                                    .into();
                        }
                        Err(e) => self.notice = e,
                    }
                }
                if ui.button("Start a blank outfit").clicked() {
                    draft.edit = Outfit::blank();
                    draft.template = None;
                    draft.grants.clear();
                }
            });
        }
        side.as_deref_mut().unwrap_or(ui).horizontal_wrapped(|ui| {
            ui.label("In-game name");
            menu(ui, "outfit-name")
                .selected_text(outfit_name(draft.edit.label))
                .show_ui(ui, |ui| {
                    let mut labels: Vec<_> = view
                        .labels
                        .iter()
                        .map(|&id| (id, outfit_name(id)))
                        .collect();
                    labels.sort_by_cached_key(|(id, name)| (name.to_lowercase(), *id));
                    for (id, name) in labels {
                        ui.selectable_value(&mut draft.edit.label, id, name);
                    }
                });
        });
        ui.add_space(8.0);
        let owner = view.owner;
        let additions: Vec<_> = draft
            .edit
            .pieces
            .iter()
            .filter(|p| draft.grants.contains(&p.garment) && !view.owned.contains_key(&p.garment))
            .map(|p| garment_name(p.garment, owner))
            .collect();
        if !additions.is_empty() {
            ui.collapsing(
                format!("{} additions to wardrobe inventory", additions.len()),
                |ui| {
                    for name in &additions {
                        ui.label(name);
                    }
                },
            );
        }
        draft.load_layers(save, view);
        let mut applied = None;
        if draft.dirty() {
            crate::studio_ui::surface(12).show(ui, |ui| {
                ui.set_min_width(ui.available_width());
                ui.strong(format!(
                    "Review outfit · {} pieces → {}",
                    draft.original.pieces.len(),
                    draft.edit.pieces.len()
                ));
                if draft.layers_changed() {
                    ui.label(format!("Decoration changes · {} hidden",draft.hidden.values().map(|s|s.len()).sum::<usize>()));
                }
                ui.collapsing("Show garment changes", |ui| {
                    let old = &draft.original.pieces;
                    let new = &draft.edit.pieces;
                    if draft.original.label != draft.edit.label {
                        ui.label(format!(
                            "Name: {} → {}",
                            outfit_name(draft.original.label),
                            outfit_name(draft.edit.label)
                        ));
                    }
                    for piece in old
                        .iter()
                        .filter(|p| !new.iter().any(|other| other.garment == p.garment))
                    {
                        ui.label(format!("Remove {}", outfit_piece_name(view,piece.garment)));
                    }
                    for piece in new {
                        let prior = old.iter().find(|prior| prior.garment == piece.garment);
                        match prior {
                            None => {
                                ui.label(format!(
                                    "Add {} · {}",
                                    outfit_piece_name(view,piece.garment),
                                    state_name(piece.state)
                                ));
                            }
                            Some(prior) if prior.state != piece.state => {
                                ui.label(format!(
                                    "{}: {} → {}",
                                    garment_name(piece.garment, owner),
                                    state_name(prior.state),
                                    state_name(piece.state)
                                ));
                            }
                            _ => {}
                        }
                    }
                });
                ui.horizontal_wrapped(|ui| {
                    let changed = draft.dirty();
                    let prepare = super::recipe::prepare_visuals(save, view, &draft.edit, missing);
                    if ui
                        .add_enabled(
                            changed && !draft.edit.pieces.is_empty() && (prepare || draft.hidden.is_empty() && !draft.layers_changed()),
                            crate::studio_ui::primary(if prepare { "Apply outfit with visuals" } else { "Apply outfit to draft" }),
                        )
                        .clicked()
                    {
                        let mut edit = draft.edit.clone();
                        if draft.original.empty()
                            && edit.flag != 0
                            && !view.slots.iter().any(|s| s.record == edit)
                            && view.preset_for(&edit).is_none()
                        {
                            edit.flag = 0;
                        }
                        let result = if prepare {
                            layers::apply(save,self.who,draft.key,&draft.original,&edit,&draft.grants,&draft.hidden)
                        } else {
                            Wardrobe::apply_composition(save,self.who,draft.key,&draft.original,&edit,&draft.grants)
                        };
                        match result {
                            Ok(()) => {
                                self.notice = if prepare { "Outfit and NPC visuals applied. Current look unchanged." } else { "Outfit applied to this save draft." }.into();
                                applied = Some(edit);
                            }
                            Err(e) => self.notice = e,
                        }
                    }
                    if ui
                        .add_enabled(changed, egui::Button::new("Discard outfit changes"))
                        .clicked()
                    {
                        *draft =
                            Draft::new(view.slots.iter().find(|s| s.key == draft.key).unwrap());
                        self.notice.clear();
                    }
                });
            });
        }
        if let Some(edit) = applied {
            draft.prior_hidden = Some(draft.hidden.clone());
            draft.original = edit;
            draft.edit = draft.original.clone();
            draft.template = None;
            draft.grants.clear();
            self.cached = None;
            self.revision = save.revision();
            return true;
        }
        match self.outfit_task {
            1 => {self.jewelry.show(ui, view, draft, &mut self.notice);}
            2 => {self.npc_clothes.show(ui, view, draft, &mut self.notice,side);}
            0 if ocean => {
                self.builder.pieces(ui,view,draft);
                crate::model_view::show(ui, ("outfit-mesh", view.owner.name(), draft.key), None);
            }
            _ => self.builder.show(ui, view, draft, &self.choices, &self.additions, &mut self.notice),
        }
        false
    }
}

#[cfg(test)]
mod visible_recipe_draft_regression {
    use super::*;
    use crate::{
        session,
        wardrobe::{APPEARANCE, GARMENT, PLAYERS, npc_wear, recipe},
    };
    use egui::{Event, Modifiers, PointerButton, Pos2, RawInput, Rect, Vec2};
    use serde_json::{Value, json};

    #[test]
    fn edit_first_keeps_vso1_restore_dirty_until_apply_and_one_undo_restores_hidden() {
        let owner = Owner::Jason;
        let jeans = npc_wear::MALL_RATS[0];
        let hidden = layers::Hidden::from([(jeans.garment, BTreeSet::from([0x6d48fc16]))]);
        let mut save =
            Save::load(include_bytes!("../fixtures/wardrobe-equipped-story.jsav")).unwrap();
        let view = Wardrobe::read(&save, owner).unwrap();
        let cache = format!("{PLAYERS}/{}/$0xcabbe057", view.player_index);
        let blank = json!({(GARMENT): {"$data": "0x00000000"}});
        save.patch_section(APPEARANCE, &[(&cache, Value::Array(vec![blank; 23]))])
            .unwrap();
        let slot = view.slots.iter().find(|slot| slot.record.empty()).unwrap();
        let mut outfit = Outfit::blank();
        view.stage_npc_piece(&mut outfit, jeans, None).unwrap();
        layers::apply(
            &mut save,
            owner,
            slot.key,
            &slot.record,
            &outfit,
            &BTreeSet::new(),
            &hidden,
        )
        .unwrap();

        let before = save.bytes();
        let sample = session::Source::sample("decoration-undo-fixture", &before).unwrap();
        let mut history = session::Draft::load(&sample, 0).unwrap();
        let view = Wardrobe::read(&history.save, owner).unwrap();
        let slot = view.slots.iter().find(|row| row.key == slot.key).unwrap();
        let mut draft = Draft::new(slot);
        draft.load_layers(&history.save, &view);
        assert_eq!(draft.hidden, hidden);
        assert!(!draft.dirty());
        let clean = layers::Hidden::new();
        let raw = recipe::encode_layers(
            &history.save,
            &view,
            slot.key,
            &outfit,
            &outfit,
            &BTreeSet::new(),
            &clean,
        )
        .unwrap();
        let code = recipe::share_code(&raw, owner).unwrap();
        assert!(code.starts_with("VSO1-J-"));
        let preview = recipe::review(&history.save, &view, slot.key, code.as_bytes()).unwrap();
        let mut sharing = sharing::Sharing::default();
        sharing.open = true;
        sharing.pending = Some(preview);

        let ctx = egui::Context::default();
        let bounds = Rect::from_min_size(Pos2::ZERO, Vec2::new(520., 600.));
        let mut frame = |events| {
            ctx.run(
                RawInput {
                    screen_rect: Some(bounds),
                    events,
                    ..Default::default()
                },
                |ctx| {
                    egui::CentralPanel::default().show(ctx, |ui| {
                        assert!(!sharing.show(ui, &mut history.save, &view, &mut draft));
                    });
                },
            )
        };
        let out = frame(vec![]);
        let pos = out
            .shapes
            .iter()
            .find_map(|shape| match &shape.shape {
                egui::Shape::Text(text) if text.galley.job.text == "Edit first" => {
                    Some(Rect::from_min_size(text.pos, text.galley.size()).center())
                }
                _ => None,
            })
            .expect("Edit first");
        assert!(bounds.contains(pos));
        for pressed in [true, false] {
            frame(vec![
                Event::PointerMoved(pos),
                Event::PointerButton {
                    pos,
                    button: PointerButton::Primary,
                    pressed,
                    modifiers: Modifiers::NONE,
                },
            ]);
        }
        drop(frame);
        assert_eq!(draft.original, draft.edit);
        assert!(draft.hidden.is_empty());
        assert!(draft.dirty());
        assert!(!history.can_undo());
        assert_eq!(history.save.bytes(), before);
        let stale = recipe::review(&history.save, &view, slot.key, code.as_bytes()).unwrap();

        layers::apply(
            &mut history.save,
            owner,
            draft.key,
            &draft.original,
            &draft.edit,
            &draft.grants,
            &draft.hidden,
        )
        .unwrap();
        history.changed();
        assert!(history.can_undo());
        assert!(history.needs_export);
        let revised = Wardrobe::read(&history.save, owner).unwrap();
        assert_eq!(revised.active_record, view.active_record);
        assert!(layers::read(&history.save, &revised, &outfit).is_empty());
        history.undo().unwrap();
        assert_eq!(history.save.bytes(), before);
        assert!(!history.can_undo());
        assert!(!history.needs_export);
        let error = stale.apply(&mut history.save).unwrap_err();
        assert!(error.contains("save changed"), "{error}");
        assert_eq!(history.save.bytes(), before);
        let restored = Wardrobe::read(&history.save, owner).unwrap();
        let restored_slot = restored
            .slots
            .iter()
            .find(|row| row.key == slot.key)
            .unwrap();
        let mut restored_draft = Draft::new(restored_slot);
        restored_draft.load_layers(&history.save, &restored);
        assert_eq!(restored_draft.hidden, hidden);
        assert!(!restored_draft.dirty());
    }
}
