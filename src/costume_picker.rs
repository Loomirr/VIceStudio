//! Source-derived native costume choices and the explicit outfit picker.
use super::*;
use eframe::egui;

struct Design {
    base: Preset,
    names: BTreeSet<u32>,
    second: Option<u32>,
    fitted: bool,
}
#[derive(Default)]
struct Catalog {
    designs: BTreeMap<(Owner, Vec<Piece>), Design>,
    fitted: BTreeMap<(Owner, Vec<Piece>), Design>,
    names: BTreeMap<u32, &'static str>,
    manual: BTreeSet<u32>,
    labels: BTreeMap<Owner, BTreeSet<u32>>,
}
fn word(s: &str) -> u32 {
    u32::from_str_radix(s, 16).expect("costume picker word")
}
fn catalog() -> &'static Catalog {
    static DATA: OnceLock<Catalog> = OnceLock::new();
    DATA.get_or_init(|| {
        let mut c = Catalog::default();
        for row in include_str!("../assets/costume-picker-titles.tsv").lines() {
            let [key, manual, name]: [&str; 3] = row
                .split('\t')
                .collect::<Vec<_>>()
                .try_into()
                .expect("title columns");
            let key = word(key);
            assert!(c.names.insert(key, name).is_none());
            if manual == "1" {
                c.manual.insert(key);
            }
        }
        for row in include_str!("../assets/costume-picker-choices.tsv").lines() {
            let [id, owner, parts, required, labels, second, kind]: [&str; 7] = row
                .split('\t')
                .collect::<Vec<_>>()
                .try_into()
                .expect("choice columns");
            let owner = match owner {
                "jason" => Owner::Jason,
                "lucia" => Owner::Lucia,
                _ => panic!("owner"),
            };
            let pieces = parts
                .split(',')
                .map(|p| {
                    let (g, s) = p.split_once(':').expect("piece pair");
                    Piece {
                        garment: word(g),
                        state: word(s),
                    }
                })
                .collect::<Vec<_>>();
            assert!(!pieces.is_empty() && pieces.len() <= 60);
            let required = required
                .split(',')
                .filter(|s| !s.is_empty())
                .map(word)
                .collect::<Vec<_>>();
            let names = labels
                .split(',')
                .filter(|s| !s.is_empty())
                .map(word)
                .collect::<BTreeSet<_>>();
            assert!(names.iter().all(|n| c.names.contains_key(n)));
            let second = (!second.is_empty()).then(|| word(second));
            assert!(second.is_none_or(|s| names.contains(&s)));
            let fitted = kind == "fit";
            assert!(fitted || kind == "source");
            let mut key = pieces.clone();
            if fitted {
                key.sort_unstable();
                assert_eq!(owner, Owner::Lucia);
            }
            let required = costume_requirements(owner, &pieces, &required);
            let base = Preset {
                id,
                owner,
                name: String::new(),
                outfit: Outfit {
                    pieces,
                    label: GENERIC,
                    flag: 0,
                },
                required,
            };
            let design = Design {
                base,
                names,
                second,
                fitted,
            };
            let map = if fitted {
                &mut c.fitted
            } else {
                &mut c.designs
            };
            assert!(map.insert((owner, key), design).is_none());
        }
        for (&id, _) in &c.names {
            if c.manual.contains(&id) {
                for owner in [Owner::Jason, Owner::Lucia] {
                    c.labels.entry(owner).or_default().insert(id);
                }
            }
        }
        for owner in [Owner::Jason, Owner::Lucia] {
            let labels = c.labels.entry(owner).or_default();
            labels.extend(super::story_titles().keys().copied());
            labels.extend(
                c.designs
                    .values()
                    .chain(c.fitted.values())
                    .filter(|d| d.base.owner == owner)
                    .flat_map(|d| d.names.iter().copied()),
            );
        }
        c
    })
}

pub(super) fn title(label: u32) -> Option<&'static str> {
    catalog()
        .names
        .get(&label)
        .copied()
        .or_else(|| super::story_titles().get(&label).copied())
}
pub(super) fn labels(owner: Owner) -> impl Iterator<Item = u32> + 'static {
    catalog().labels[&owner].iter().copied()
}

pub(super) fn find(owner: Owner, edit: &Outfit) -> Option<&'static Preset> {
    let c = catalog();
    let mut key = (owner, edit.pieces.clone());
    let d = c.designs.get(&key).or_else(|| {
        key.1.sort_unstable();
        c.fitted.get(&key)
    })?;
    if edit.flag != 0 && !(edit.flag == 1 && d.second == Some(edit.label)) {
        return None;
    }
    if !d.names.contains(&edit.label)
        && (d.fitted
            || !(c.manual.contains(&edit.label) || super::story_titles().contains_key(&edit.label)))
    {
        return None;
    }
    Some(&d.base)
}

pub(super) fn select(owner: Owner, pieces: &[Piece], label: u32, flag: u64) -> Option<Preset> {
    let requested = Outfit {
        pieces: pieces.to_vec(),
        label,
        flag,
    };
    let base = find(owner, &requested)?;
    let name = title(label)?;
    let selected = if base.outfit.pieces == pieces {
        pieces.to_vec()
    } else {
        pieces
            .iter()
            .map(|p| base.outfit.pieces.iter().copied().find(|q| q == p).unwrap())
            .collect()
    };
    Some(Preset {
        id: base.id,
        owner,
        name: name.to_owned(),
        outfit: Outfit {
            pieces: selected,
            label,
            flag,
        },
        required: base.required.clone(),
    })
}

// Gallery rows lack states. Exact-order native matches are safe to preview;
// fitted matches return the source order with `false` so the caller requires an explicit choice.
pub(super) fn matches_gallery(
    owner: Owner,
    garments: &[u32],
    caption: &str,
) -> Vec<(Preset, bool)> {
    let mut out = Vec::new();
    let caption_labels = labels(owner)
        .filter(|&id| title(id) == Some(caption))
        .collect::<Vec<_>>();
    for d in catalog()
        .designs
        .values()
        .chain(catalog().fitted.values())
        .filter(|d| d.base.owner == owner)
    {
        for &label in &caption_labels {
            let permitted = d.names.contains(&label)
                || (!d.fitted
                    && (catalog().manual.contains(&label)
                        || super::story_titles().contains_key(&label)));
            if !permitted {
                continue;
            }
            let source = &d.base.outfit.pieces;
            let exact = source
                .iter()
                .map(|p| p.garment)
                .eq(garments.iter().copied());
            let match_set = source.len() == garments.len() && {
                let mut a = source.iter().map(|p| p.garment).collect::<Vec<_>>();
                a.sort_unstable();
                let mut b = garments.to_vec();
                b.sort_unstable();
                a == b
            };
            if (d.fitted && match_set) || (!d.fitted && exact) {
                if let Some(p) = select(owner, source, label, 0) {
                    out.push((p, exact));
                }
            }
        }
    }
    out.sort_by(|a, b| (a.0.id, a.0.outfit.label).cmp(&(b.0.id, b.0.outfit.label)));
    out.dedup_by(|a, b| a.0.id == b.0.id && a.0.outfit.label == b.0.outfit.label);
    out
}

#[derive(Default)]
pub(super) struct Browser {
    query: String,
    filter: String,
    owner: Option<Owner>,
    name: Option<u32>,
    selected: Option<&'static Design>,
    layers: Vec<Piece>,
    gallery_titles: Vec<u32>,
    second: bool,
}
impl Browser {
    pub(super) fn focus_card(&mut self, choices: &[Preset]) {
        if let Some(first) = choices.first() {
            self.focus(first);
            if choices.len() > 1 {
                self.gallery_titles = choices.iter().map(|p| p.outfit.label).collect();
                self.name = None;
            }
        }
    }

    pub(super) fn focus(&mut self, p: &Preset) {
        let mut key = (p.owner, p.outfit.pieces.clone());
        let d = catalog().designs.get(&key).or_else(|| {
            key.1.sort_unstable();
            catalog().fitted.get(&key)
        });
        if let Some(d) = d {
            self.owner = Some(p.owner);
            self.name = Some(p.outfit.label);
            self.selected = Some(d);
            self.layers = p.outfit.pieces.clone();
            self.second = p.outfit.flag == 1;
            self.gallery_titles.clear();
            self.filter.clear();
            self.query.clear();
        }
    }
    fn choose(&mut self, d: &'static Design) {
        self.selected = Some(d);
        self.layers = d.base.outfit.pieces.clone();
        self.second = false;
    }
    pub(super) fn selected(&self) -> Option<Preset> {
        let d = self.selected?;
        if self.owner != Some(d.base.owner) || self.layers.len() != d.base.outfit.pieces.len() {
            return None;
        }
        if !d.fitted && self.layers != d.base.outfit.pieces {
            return None;
        }
        select(
            self.owner?,
            &self.layers,
            self.name?,
            u64::from(self.second),
        )
        .filter(|p| p.id == d.base.id)
    }
    fn piece_name(&self, p: Piece, fitted: bool) -> String {
        if fitted {
            static LABELS: std::sync::OnceLock<BTreeMap<String, String>> =
                std::sync::OnceLock::new();
            let labels = LABELS.get_or_init(|| {
                serde_json::from_str(include_str!("../assets/costume-picker-labels.json"))
                    .expect("verified picker labels")
            });
            labels
                .get(&format!("{:08x}", p.garment))
                .cloned()
                .unwrap_or_else(|| super::ui::garment_name(p.garment, self.owner.unwrap()))
        } else {
            super::ui::garment_name(p.garment, self.owner.unwrap())
        }
    }
    pub(super) fn show(&mut self, ui: &mut egui::Ui, view: &Wardrobe) -> Option<Preset> {
        if self.owner != Some(view.owner) {
            *self = Self {
                owner: Some(view.owner),
                ..Self::default()
            };
        }
        let c = catalog();
        if !self.gallery_titles.is_empty() {
            ui.label(
                "These names look the same in game. Choose the name ID to keep with this costume.",
            );
            ui.horizontal_wrapped(|ui| {
                for &key in &self.gallery_titles {
                    let name = title(key).unwrap_or("Game name");
                    ui.selectable_value(&mut self.name, Some(key), format!("{name}  ·  {key:08X}"));
                }
                if ui.button("All costumes").clicked() {
                    *self = Self {
                        owner: Some(view.owner),
                        ..Self::default()
                    };
                }
            });
            self.name?;
        }
        if self.name.is_none() {
            if let Some(mascot) = super::mascot::preset().filter(|m| m.owner == view.owner) {
                let ready = mascot.required.iter().all(|id| view.owned.contains_key(id));
                let stage = ui.horizontal_wrapped(|ui| {
                    let clicked = ui
                        .add_enabled(ready, egui::Button::new("Stage Mascot outfit"))
                        .on_disabled_hover_text("Preview the outfit to see missing pieces.")
                        .clicked();
                    if ui.button("Preview Mascot").clicked() {
                        self.focus(mascot);
                    }
                    clicked
                });
                if stage.inner {
                    self.focus(mascot);
                    return self.selected();
                }
            }
            crate::studio_ui::search_field(ui, &mut self.query, "Find a costume by its title…", 420.);
            let q = self.query.trim().to_lowercase();
            let mut options = labels(view.owner)
                .filter_map(|id| title(id).map(|t| (id, t)))
                .filter(|(id, t)| t.to_lowercase().contains(&q) || format!("{id:08x}").contains(&q))
                .collect::<Vec<_>>();
            // Many costumes carry a mission's name, which can give the story away.
            if q.is_empty() && !crate::studio_ui::spoilers(ui.ctx()) {
                let all = options.len();
                options.retain(|(_, t)| crate::studio_ui::mission_code(t).is_none());
                let hidden = all - options.len();
                if hidden > 0 {
                    ui.horizontal_wrapped(|ui| {
                        ui.weak(format!("{hidden} costumes are named after missions. Search for one, or"));
                        crate::studio_ui::spoiler_switch(ui);
                    });
                }
            }
            if options.is_empty() {
                crate::studio_ui::empty(ui, crate::studio_ui::Icon::Search, "No costume with that title", "Try another word.");
            }
            let room = (ui.available_height() - 12.).clamp(170., 640.);
            crate::studio_ui::tile_grid(ui, "costume-picker-titles", options.len(), 236., crate::studio_ui::CHOICE_HEIGHT, room, |ui, i, width| {
                let (id, t) = options[i];
                let duplicate = labels(view.owner)
                    .filter(|&x| title(x) == Some(t))
                    .take(2)
                    .count()
                    > 1;
                // The same title twice needs its ID to tell them apart.
                let text = if duplicate {
                    format!("{t} · {id:08x}")
                } else {
                    t.to_owned()
                };
                if crate::studio_ui::choice_tile(ui, width, &text, "", "", false).clicked() {
                    self.name = Some(id);
                    self.selected = None;
                    self.filter.clear();
                }
            });
            return None;
        }
        let label = self.name.unwrap();
        ui.horizontal_wrapped(|ui| {
            ui.strong(title(label).unwrap_or("Costume"));
            if ui.button("Change caption").clicked() {
                self.name = None;
                self.gallery_titles.clear();
                self.selected = None;
            }
        });
        self.name?;
        if self.selected.is_none() {
            ui.add(
                egui::TextEdit::singleline(&mut self.filter)
                    .hint_text("Filter by piece or design ID…")
                    .desired_width(ui.available_width()),
            );
            let q = self.filter.trim().to_lowercase();
            let design_id = q.strip_prefix("0x").unwrap_or(&q);
            let options = c
                .designs
                .values()
                .chain(c.fitted.values())
                .filter(|d| {
                    d.base.owner == view.owner
                        && (d.names.contains(&label)
                            || (!d.fitted
                                && (c.manual.contains(&label)
                                    || super::story_titles().contains_key(&label))))
                        && (q.is_empty()
                            || d.base.id == design_id
                            || d.base.outfit.pieces.iter().any(|p| {
                                self.piece_name(*p, d.fitted).to_lowercase().contains(&q)
                                    || format!("{:08x}", p.garment).contains(&q)
                            }))
                })
                .collect::<Vec<_>>();
            let mut options = options;
            options.sort_by_key(|d| (!d.names.contains(&label), d.base.id));
            ui.label(format!("{} native combinations", options.len()));
            egui::ScrollArea::vertical()
                .id_salt(("costume-picker-options", label, &q))
                .max_height(245.)
                .show_rows(
                    ui,
                    ui.spacing().interact_size.y,
                    options.len(),
                    |ui, range| {
                        for d in &options[range] {
                            let pieces = &d.base.outfit.pieces;
                            let summary = pieces
                                .iter()
                                .take(3)
                                .map(|p| self.piece_name(*p, d.fitted))
                                .collect::<Vec<_>>()
                                .join(" · ");
                            let caption = format!("{} pieces · {} · {summary}", pieces.len(), d.base.id);
                            if ui
                                .add(egui::Button::new(caption.as_str()).truncate())
                                .on_hover_text(caption)
                                .clicked()
                            {
                                self.choose(d);
                            }
                        }
                    },
                );
            return None;
        }
        let d = self.selected?;
        if ui.button("Change combination").clicked() {
            self.gallery_titles.clear();
            self.selected = None;
            return None;
        }
        if d.second == Some(label) {
            ui.checkbox(&mut self.second, "Second edition");
        }
        if d.fitted {
            ui.label("Arrange these layers in the order you want. In-game fit is unverified.");
        }
        let preview = self.selected();
        if let Some(p) = &preview {
            super::ui::preset_preview(ui, p);
        }
        egui::ScrollArea::vertical()
            .id_salt(("costume-picker-layers", d.base.id))
            .max_height(260.)
            .show(ui, |ui| {
                for i in 0..self.layers.len() {
                    ui.horizontal(|ui| {
                        if d.fitted {
                            if ui.add_enabled(i > 0, egui::Button::new("↑")).clicked() {
                                self.layers.swap(i - 1, i);
                            }
                            if ui
                                .add_enabled(i + 1 < self.layers.len(), egui::Button::new("↓"))
                                .clicked()
                            {
                                self.layers.swap(i, i + 1);
                            }
                        }
                        ui.label(self.piece_name(self.layers[i], d.fitted));
                    });
                }
            });
        let missing = d
            .base
            .required
            .iter()
            .filter(|g| !view.owned.contains_key(g))
            .count();
        if missing > 0 {
            ui.label(format!("{missing} required items missing"));
        }
        if ui
            .add_enabled(
                missing == 0 && preview.is_some(),
                egui::Button::new("Use this costume"),
            )
            .clicked()
        {
            return preview;
        }
        None
    }
}
