use super::{Outfit, Owner, Slot, Wardrobe, npc_clothing, presets};
use crate::{catalog, save::Save};
use eframe::egui::{self, Color32, RichText};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::OnceLock;

#[path = "wardrobe_browser.rs"]
mod browser;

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

fn preset_preview(ui: &mut egui::Ui, preset: &super::Preset) {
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
            ui.strong(preset.name);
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
    let preset = presets().iter().find(|p| p.id == "j-9dc7a0b3").unwrap();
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

fn garment_name(id: u32, owner: Owner) -> String {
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
    key: u32,
    original: Outfit,
    edit: Outfit,
    template: Option<u32>,
    grants: BTreeSet<u32>,
}

impl Draft {
    fn new(slot: &Slot) -> Self {
        Self {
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
    fn dirty(&self) -> bool {
        self.edit != self.original && !(self.original.empty() && self.edit == Outfit::blank())
    }
}

#[derive(Default)]
struct NpcBrowser {
    individual: bool,
    cast_id: Option<&'static str>,
    piece_category: Option<&'static str>,
    search: String,
    kind: Option<npc_clothing::Kind>,
    replace: Option<u32>,
    pages: browser::Pager,
}

impl NpcBrowser {
    fn piece_control(&mut self, ui: &mut egui::Ui, view: &Wardrobe, draft: &mut Draft, notice: &mut String, piece: super::Piece) {
        let named = garment_name(piece.garment, view.owner);
        let slot_known = view.garment_slot(piece.garment).is_some();
        let entry = npc_clothing::details(view.owner, piece.garment);
        let mut preview = draft.edit.clone();
        let effect = view.stage_npc_piece(&mut preview, piece, self.replace);
        ui.horizontal_wrapped(|ui| {
            let action = if self.replace.is_some() || slot_known {
                "Stage piece"
            } else {
                "Add experimental piece"
            };
            if ui.add_enabled(effect.is_ok(), egui::Button::new(action).small()).clicked() {
                match view.stage_npc_piece(&mut draft.edit, piece, self.replace)
                {
                    Ok(replaced) => {
                        if let Some(previous) = replaced {
                            draft.grants.remove(&previous);
                        }
                        draft.template = None;
                        self.replace = None;
                        *notice = format!("Staged {named} in this outfit.");
                    }
                    Err(error) => *notice = error,
                }
            }
            ui.label(RichText::new(&named).strong());
            if let Some(entry) = entry {
                Self::palette(ui, entry);
            }
            ui.colored_label(crate::studio_ui::MUTED, state_name(piece.state))
                .on_hover_text(format!("Garment {:08X} · Wearing state {:08X}", piece.garment, piece.state));
        });
        if self.individual || entry.is_some_and(|e| e.category.is_some()) || effect.is_err() {
            let (message, color) = match effect {
                Ok(Some(id)) if id == piece.garment => ("Already in outfit · update state".to_owned(), Color32::LIGHT_GRAY),
                Ok(Some(id)) => (format!("Replaces {}", garment_name(id, view.owner)), Color32::from_rgb(255, 166, 207)),
                Ok(None) if slot_known => ("Adds a layer".to_owned(), Color32::from_rgb(129, 222, 250)),
                Ok(None) => ("Adds a layer · slot unknown".to_owned(), Color32::LIGHT_GRAY),
                Err(error) => (error, Color32::from_rgb(255, 192, 137)),
            };
            ui.label(RichText::new(format!("{}   /   {message}", garment_category(piece.garment, view.owner))).color(color).small());
            ui.add_space(4.);
        }
    }

    fn palette(ui: &mut egui::Ui, garment: &npc_clothing::Garment) {
        if garment.swatches.is_empty() {
            return;
        }
        let (rect, response) = ui.allocate_exact_size(
            egui::vec2(14. * garment.swatches.len() as f32, 16.), egui::Sense::hover(),
        );
        for (i, &[r, g, b]) in garment.swatches.iter().enumerate() {
            let center = egui::pos2(rect.left() + 7. + 14. * i as f32, rect.center().y);
            ui.painter().circle(center, 5.5, Color32::from_rgb(r, g, b),
                egui::Stroke::new(0.8, Color32::from_white_alpha(110)));
        }
        response.on_hover_text("Reference colors from GTA VI Explorer. Lighting may vary in game.");
    }

    fn show(&mut self, ui: &mut egui::Ui, view: &Wardrobe, draft: &mut Draft, notice: &mut String) {
        use npc_clothing::Kind;

        ui.horizontal_wrapped(|ui| {
            ui.strong(if view.owner == Owner::Jason { "Jason’s wardrobe" } else { "Lucia’s wardrobe" });
            ui.selectable_value(&mut self.individual, false, "By outfit");
            ui.selectable_value(&mut self.individual, true, "Individual pieces");
            ui.separator();
            let cast: &[(&str, &str)] = match view.owner {
                Owner::Jason => &[("Dook", "dook"), ("Boobie", "boobie_ike"), ("Cal", "cal"),
                    ("Dre'Quan", "drequan"), ("Andrés", "andres_deleon"), ("Raul", "raul")],
                Owner::Lucia => &[("Andrea", "andrea"), ("Camila", "camila_fuentes"), ("Kat", "kat"),
                    ("Baelux", "nastydimez_baelux"), ("Roxy", "nastydimez_roxyrashad"), ("Vicki", "vicki")],
            };
            if self.cast_id.is_some_and(|id| !cast.iter().any(|&(_, key)| key == id)) {
                self.cast_id = None;
                self.replace = None;
            }
            for &(name, id) in cast {
                let selected = self.cast_id == Some(id);
                if ui.selectable_label(selected, name).clicked() {
                    self.cast_id = (!selected).then_some(id);
                    self.kind = self.cast_id.map(|_| Kind::Cast);
                    self.replace = None;
                }
            }
            if (!self.search.is_empty() || self.cast_id.is_some() || self.piece_category.is_some())
                && ui.small_button("Clear search").clicked() {
                self.cast_id = None;
                self.search.clear();
                self.piece_category = None;
                self.kind = None;
                self.replace = None;
            }
        });
        ui.add(
            egui::TextEdit::singleline(&mut self.search)
                .desired_width(ui.available_width())
                .hint_text("Search NPC, garment name, or ID"),
        );
        ui.horizontal_wrapped(|ui| {
            ui.selectable_value(&mut self.kind, None, "All NPCs");
            ui.selectable_value(&mut self.kind, Some(Kind::Cast), "Story cast");
            ui.selectable_value(&mut self.kind, Some(Kind::People), "Ambient NPCs");
            if self.kind != Some(Kind::Cast) {
                self.cast_id = None;
            }
        });
        let query = self.search.trim().to_lowercase();
        if self
            .replace
            .is_some_and(|id| !draft.edit.pieces.iter().any(|piece| piece.garment == id))
        {
            self.replace = None;
        }
        ui.horizontal_wrapped(|ui| {
            ui.label("Replace a garment");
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
        });
        ui.weak("NPC clothing is experimental. Check the suggested layer before applying. Colors are approximate.");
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
                    if !outfit.pick_only && ui.button("Stage whole NPC outfit").clicked() {
                        draft.edit.pieces = outfit.pieces().collect();
                        draft.template = None;
                        draft.grants.clear();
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

fn recipe_buttons(
    ui: &mut egui::Ui,
    save: &Save,
    view: &Wardrobe,
    draft: &mut Draft,
    notice: &mut String,
) {
    use super::recipe;
    ui.horizontal_wrapped(|ui|{
        if ui.add_enabled(!draft.edit.pieces.is_empty(),egui::Button::new("Export outfit recipe…")).clicked(){
            match recipe::encode(save,view,draft.key,&draft.original,&draft.edit,&draft.grants){
                Ok(raw)=>{
                    if let Some(path)=rfd::FileDialog::new().set_title("Export outfit recipe").add_filter("Outfit JSON",&["json"]).set_file_name(format!("{}-outfit.json",view.owner.name())).save_file(){
                        *notice=match recipe::write_new(&path,&raw){Ok(())=>"Outfit recipe exported.".into(),Err(e)=>e};
                    }
                }
                Err(e)=>*notice=e,
            }
        }
        if ui.add_enabled(!draft.dirty() && draft.key!=view.active,egui::Button::new("Import outfit recipe…")).on_disabled_hover_text("Select an unworn destination and finish any staged outfit edit first.").clicked()
            && let Some(path)=rfd::FileDialog::new().set_title("Import outfit recipe into selected outfit slot").add_filter("Outfit JSON",&["json"]).pick_file(){
            match recipe::read_file(&path).and_then(|raw|recipe::preview(save,view,draft.key,&draft.original,&raw)){
                Ok((outfit,grants))=>{
                    let n=outfit.pieces.len();draft.edit=outfit;draft.template=None;draft.grants=grants;
                    let num=view.slots.iter().find(|s|s.key==draft.key).unwrap().number;
                    *notice=if draft.dirty(){format!("Recipe preview · {n} pieces for outfit slot {num}. Review the draft, then apply.")}else{format!("Outfit slot {num} already matches this recipe.")};
                }
                Err(e)=>*notice=e,
            }
        }
    });
}

#[derive(Default)]
pub struct WardrobePanel {
    who: Owner,
    cached: Option<Result<Wardrobe, String>>,
    revision: u64,
    draft: Option<Draft>,
    notice: String,
    choices: Vec<(u32, String)>,
    additions: Vec<(u32, String)>,
    builder: browser::Builder,
    npc_clothes: NpcBrowser,
    remembered_slots: [Option<u32>; 2],
    preset_id: Option<&'static str>,
    browse_presets: bool,
    story_presets: bool,
    preset_query: String,
    clothes: clothes_ui::ClothesPanel,
    vest: super::vest::Panel,
    view: usize,
}

impl WardrobePanel {
    #[cfg(feature = "ui-capture")]
    pub fn preview_streetwear(&mut self) {
        self.who = Owner::Lucia;
        self.npc_clothes.individual = true;
        self.npc_clothes.piece_category = Some("Jackets");
        self.npc_clothes.cast_id = Some("andrea");
        self.npc_clothes.kind = Some(npc_clothing::Kind::Cast);
        self.browse_presets = false;
    }

    pub fn has_pending(&self) -> bool {
        self.draft.as_ref().is_some_and(Draft::dirty) || (self.view == 1 && self.clothes.pending())
    }

    /// Select the gallery preset without replacing a staged edit or changing save bytes.
    pub fn focus_mascot(&mut self) -> bool {
        self.focus_preset("j-9dc7a0b3")
    }

    pub fn has_preset(id: &str) -> bool {
        presets().iter().any(|p| p.id == id)
    }

    pub fn focus_preset(&mut self, id: &str) -> bool {
        let Some(preset) = presets().iter().find(|p| p.id == id) else {
            return false;
        };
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
        self.preset_id = Some(&preset.id);
        self.story_presets = preset.id.contains("-look-");
        self.preset_query.clear();
        self.browse_presets = true;
        true
    }

    /// Reset the panel when opening a different story slot. True signals a committed local edit.
    pub fn show(&mut self, ui: &mut egui::Ui, save: &mut Save) -> bool {
        let dirty = self.has_pending();
        let previous = self.who;
        ui.horizontal(|ui| {
            ui.add_enabled_ui(!dirty, |ui| {
                crate::studio_ui::tabs(
                    ui,
                    &mut self.who,
                    [(Owner::Lucia, "Lucia"), (Owner::Jason, "Jason")],
                );
            });
        });
        if self.who != previous {
            self.cached = None;
            self.draft = None;
            self.notice.clear();
            self.clothes = clothes_ui::ClothesPanel::default();
        }
        ui.add_enabled_ui(!dirty, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.selectable_value(&mut self.view, 0, "Saved outfits");
                ui.selectable_value(&mut self.view, 1, "Current look");
                ui.selectable_value(&mut self.view, 2, "Clothing inventory");
                ui.selectable_value(&mut self.view, 3, "Body armour");
            });
        });
        if self.view == 3 {
            return self.vest.show(ui, save, self.who);
        }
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
        let draft = self.draft.get_or_insert_with(|| {
            Draft::new(
                view.slots
                    .iter()
                    .find(|s| {
                        Some(s.key)
                            == self.remembered_slots[if self.who == Owner::Lucia { 0 } else { 1 }]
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
        let old_key = draft.key;
        let mut key = old_key;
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
        if key != old_key {
            *draft = Draft::new(view.slots.iter().find(|s| s.key == key).unwrap());
            self.notice.clear();
        }
        self.remembered_slots[if self.who == Owner::Lucia { 0 } else { 1 }] = Some(draft.key);
        let worn = draft.key == view.active;
        if worn {
            ui.label("This outfit is currently worn. Choose another slot to edit.");
            recipe_buttons(ui, save, view, draft, &mut self.notice);
            if !self.notice.is_empty() {
                ui.label(&self.notice);
            }
            return false;
        }
        crate::studio_ui::tabs(
            ui,
            &mut self.browse_presets,
            [(false, "Build outfit"), (true, "Browse presets")],
        );
        if self.browse_presets {
            ui.horizontal_wrapped(|ui| {
                ui.selectable_value(&mut self.story_presets, false, "Costume presets");
                ui.selectable_value(&mut self.story_presets, true, "Mission and story looks");
            });
            ui.add(
                egui::TextEdit::singleline(&mut self.preset_query)
                    .desired_width(ui.available_width().min(380.))
                    .hint_text("Find a mission or look…"),
            );
            let query = self.preset_query.trim().to_lowercase();
            let offered: Vec<_> = presets()
                .iter()
                .filter(|p| {
                    p.owner == view.owner
                        && (self.story_presets == p.id.contains("-look-"))
                        && p.name.to_lowercase().contains(&query)
                })
                .collect();
            if offered.is_empty() {
                ui.weak("No presets match the search.");
            }
            if !offered.is_empty() {
                let default = offered
                    .iter()
                    .find(|p| p.id == "j-9dc7a0b3")
                    .copied()
                    .unwrap_or(offered[0]);
                let mut chosen = offered
                    .iter()
                    .find(|p| Some(p.id) == self.preset_id)
                    .map_or(default.id, |p| p.id);
                ui.horizontal_wrapped(|ui| {
                    ui.label("Preset");
                    menu(ui, "costume-preset")
                        .selected_text(offered.iter().find(|p| p.id == chosen).unwrap().name)
                        .show_ui(ui, |ui| {
                            for p in &offered {
                                ui.selectable_value(&mut chosen, p.id, p.name);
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
        ui.collapsing("Outfit templates and recipe files", |ui| {
            recipe_buttons(ui, save, view, draft, &mut self.notice);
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
        });
        ui.horizontal_wrapped(|ui| {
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
        let npc_header = egui::CollapsingHeader::new("NPC clothing");
        #[cfg(feature = "ui-capture")]
        let npc_header = npc_header.default_open(std::env::var("VICE_STUDIO_PREVIEW_PAGE").as_deref() == Ok("Streetwear"));
        npc_header.show(ui, |ui| {
            self.npc_clothes.show(ui, view, draft, &mut self.notice);
        });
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
        let mut applied = None;
        if draft.dirty() {
            crate::studio_ui::surface(12).show(ui, |ui| {
                ui.set_min_width(ui.available_width());
                ui.strong(format!(
                    "Review outfit · {} pieces → {}",
                    draft.original.pieces.len(),
                    draft.edit.pieces.len()
                ));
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
                        ui.label(format!("Remove {}", garment_name(piece.garment, owner)));
                    }
                    for piece in new {
                        let prior = old.iter().find(|prior| prior.garment == piece.garment);
                        match prior {
                            None => {
                                ui.label(format!(
                                    "Add {} · {}",
                                    garment_name(piece.garment, owner),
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
                    if ui
                        .add_enabled(
                            changed && !draft.edit.pieces.is_empty(),
                            crate::studio_ui::primary("Apply outfit to draft"),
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
                        match Wardrobe::apply_composition(
                            save,
                            self.who,
                            draft.key,
                            &draft.original,
                            &edit,
                            &draft.grants,
                        ) {
                            Ok(()) => {
                                self.notice = "Outfit applied to this save draft.".into();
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
            draft.original = edit;
            draft.edit = draft.original.clone();
            draft.template = None;
            draft.grants.clear();
            self.cached = None;
            self.revision = save.revision();
            return true;
        }
        self.builder.show(
            ui,
            view,
            draft,
            &self.choices,
            &self.additions,
            &mut self.notice,
        );
        false
    }
}
