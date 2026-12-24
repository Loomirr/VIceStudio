//! Compiled game facts only. Rendering and draft assembly are native to VIce.
use super::*;
use crate::appearance::{barber, face_kits};
use crate::seen_in_game;
#[path = "npc_names.rs"]
mod names;
use names::{Age, Kind};
#[derive(Deserialize)]
struct Persona {
    name: String,
    model: String,
    jason: bool,
    crowd: bool,
    head: u32,
    groups: [Vec<Part>; 3],
    render: Vec<usize>,
    #[serde(skip)]
    street: Option<(Kind, Option<Age>)>,
}
#[derive(Deserialize)]
struct Index {
    choices: Vec<Persona>,
    own: [BTreeMap<u32, String>; 2],
    roles: BTreeMap<u32, String>,
    render: Vec<Box<RawValue>>,
    #[serde(skip)]
    heads: BTreeMap<u32, usize>,
    #[serde(skip)]
    ids: Vec<u32>,
}
static DATA: LazyLock<Index> = LazyLock::new(|| {
    let mut lib: Index =
        serde_json::from_slice(include_bytes!("../assets/native-story-npcs.json")).expect("NPC data");
    for p in &mut lib.choices {
        if p.crowd {
            let (name, kind, age) = names::describe(&p.model, p.jason);
            p.name = name;
            p.street = Some((kind, age));
        } else if let Some((name, _)) = p.name.split_once(" \u{b7} ") {
            p.name = name.into();
        }
    }
    lib.choices
        .sort_by_cached_key(|p| (p.crowd, p.name.to_lowercase(), p.model.clone(), p.head));
    // Looks that share a name get a number, in a fixed order.
    let mut count: BTreeMap<String, usize> = BTreeMap::new();
    for p in &lib.choices {
        *count.entry(p.name.clone()).or_default() += 1;
    }
    let mut nth: BTreeMap<String, usize> = BTreeMap::new();
    for p in &mut lib.choices {
        if count[&p.name] > 1 {
            let n = nth.entry(p.name.clone()).or_default();
            *n += 1;
            p.name = format!("{} #{n}", p.name);
        }
    }
    for (i, p) in lib.choices.iter().enumerate() {
        lib.heads.entry(p.head).or_insert(i);
    }
    lib.ids = lib
        .render
        .iter()
        .map(|v| id(v.get()).expect("Render kit"))
        .collect();
    lib
});
/// Scalp hair of any character, including styles only NPCs wear.
pub(in crate::appearance) fn is_hair(k: u32) -> bool {
    face_kits::is_scalp_style(k) || role_name(k) == "hair"
}
pub(in crate::appearance::character_looks) fn identify(k: u32) -> Option<(Body, &'static str)> {
    let p = &DATA.choices[*DATA.heads.get(&k)?];
    Some((p.owner(), &p.name))
}
pub(in crate::appearance::character_looks) fn has_rendered_head(cache: &[Value], kit: u32) -> bool {
    DATA.heads.contains_key(&kit) && cache.iter().any(|r| hash(&r[KIT]["$data"]) == Some(kit))
}
pub(in crate::appearance::character_looks) fn hitman(cache: &[Value]) -> bool {
    let Some(p) = DATA.choices.iter().find(|p| p.model == "cs_hitman") else {
        return false;
    };
    p.render.iter().filter(|&&i| DATA.ids[i] == p.head).any(|&i| {
        serde_json::from_str::<Value>(DATA.render[i].get()).is_ok_and(|mut expected| {
            // Older exports used the Kodak ID for the alternate face.
            expected[KIT]["$data"] = Value::String(format!("0x{KB:08x}"));
            cache
                .iter()
                .filter(|r| hash(&r[KIT]["$data"]) == Some(KB))
                .eq([&expected])
        })
    })
}
fn role_name(k: u32) -> &'static str {
    DATA.roles.get(&k).map_or("", String::as_str)
}
impl Persona {
    fn owner(&self) -> Body {
        if self.jason { Body::Jason } else { Body::Lucia }
    }
    fn native(&self) -> bool {
        self.groups[2].iter().any(|p| role_name(p[0]) == "hands")
    }
    fn style(&self) -> Style {
        let pair = |&i: &usize| {
            *self
                .groups
                .iter()
                .flatten()
                .find(|r| r[0] == DATA.ids[i])
                .unwrap()
        };
        let mut worn: Vec<_> = self.render.iter().map(pair).collect();
        let priority = |order: &[&str], k| {
            order
                .iter()
                .position(|v| *v == role_name(k))
                .unwrap_or(order.len())
        };
        let wear: &[&str] = if self.jason {
            &[
                "hair",
                "brows",
                "feet",
                "hands",
                "head",
                "eyes",
                "bodydecal",
                "lashes",
                "eyecaps",
                "teeth",
                "overlay",
                "decal",
                "tattoo",
            ]
        } else {
            &[
                "head", "eyes", "hands", "feet", "lashes", "hair", "eyecaps", "teeth", "overlay",
                "decal", "tattoo",
            ]
        };
        worn.sort_by_key(|p| priority(wear, p[0]));
        let order: &[&str] = if self.jason {
            &[
                "hair",
                "brows",
                "head",
                "eyes",
                "feet",
                "hands",
                "bodydecal",
                "lashes",
                "eyecaps",
                "teeth",
            ]
        } else {
            &[
                "head", "eyes", "hair", "hands", "feet", "lashes", "eyecaps", "teeth",
            ]
        };
        let mut render = self.render.clone();
        render.sort_by_key(|&i| priority(order, DATA.ids[i]));
        let lead = render
            .iter()
            .take_while(|&&i| priority(order, DATA.ids[i]) < order.len())
            .count()
            .min(10);
        Style {
            head: self.head,
            groups: self.groups.clone(),
            worn,
            render,
            clothing: vec![],
            lead,
        }
    }
    fn assemble(&self, base: &Look) -> Result<Look, String> {
        let mut new = base.clone();
        new.head = self.head;
        new.name = face(self.head).ok_or("Unrecognized character.")?.1;
        let style = self.style();
        let own = &DATA.own[usize::from(base.owner == Body::Jason)];
        let used: BTreeSet<u32> = self.groups.iter().flatten().map(|p| p[0]).collect();
        for (&key, (_, raw)) in &mut new.fields {
            if key == 0 {
                (*raw, new.cache) = cache(raw, &style, false, &DATA.render)?;
                continue;
            }
            let mut keep = vec![];
            for row in rows(raw)? {
                let k = id(row.get())?;
                let remove = match own.get(&k).map(String::as_str) {
                    Some("keep") => false,
                    Some("feet" | "hands" | "build" | "shape") => self.native(),
                    Some(_) => true,
                    None => face_kits::is_scalp_style(k) || face_kits::facial_hair_or_lashes(k),
                };
                if !remove && !used.contains(&k) {
                    keep.push(row.get().to_owned())
                }
            }
            if key == WORN {
                keep.extend(style.worn.iter().copied().map(part));
                new.pieces = keep.len()
            } else {
                keep.extend(self.groups.iter().flatten().copied().map(part))
            }
            if keep.len() > 256 {
                return Err("This combination exceeds the record capacity.".into());
            }
            *raw = format!("[{}]", keep.join(","))
        }
        Ok(new)
    }
    fn stage(&self, save: &mut Save, before: &Look) -> Result<(), String> {
        if !matches!(before.head, 0x1ffa54dc | 0x144e6ee3) {
            return Err("Undo this protagonist’s existing swap first, or start from an original appearance.".into());
        }
        if self.model == "cs_tal_kb" && before.owner == Body::Jason {
            return jason::stage(save, before);
        }
        if inspect(save, before.owner)? != *before {
            return Err("This appearance changed. Reopen the picker.".into());
        }
        let next = self.assemble(before)?;
        let mut trial = save.clone();
        if self.groups[1]
            .iter()
            .any(|p| role_name(p[0]) == "hair" || face_kits::is_scalp_style(p[0]))
        {
            barber::clear_scalp_for_look(&mut trial, before.owner)?;
        }
        apply_with_size(&mut trial, &next, save.byte_len())?;
        *save = trial;
        Ok(())
    }
}
/// `VICE_LOOK_SHARD=2/6` checks every sixth look from the third on, so a real slot
/// can be covered by several test runs side by side.
#[cfg(test)]
pub(crate) fn shard() -> (usize, usize) {
    std::env::var("VICE_LOOK_SHARD").ok().and_then(|v| {
        let (part, parts) = v.split_once('/')?;
        Some((part.parse().ok()?, parts.parse().ok()?))
    }).unwrap_or((0, 1))
}
#[cfg(test)]
pub(in crate::appearance::character_looks) fn each_stage(base: &Save, look: &Look, mut check: impl FnMut(&Save)) {
    let (part, parts) = shard();
    for persona in DATA.choices.iter().filter(|p| p.owner() == look.owner).skip(part).step_by(parts) {
        let mut save = base.clone();
        persona.stage(&mut save, look).unwrap_or_else(|e| panic!("{}: {e}", persona.model));
        check(&save);
    }
}
#[cfg(test)]
mod tests {
    use super::*;

    fn find(model: &str) -> &'static Persona {
        DATA.choices.iter().find(|p| p.model == model).unwrap()
    }
    #[test]
    fn every_look_has_its_own_readable_name() {
        let mut seen = BTreeSet::new();
        for p in &DATA.choices {
            assert!(seen.insert(p.name.to_lowercase()), "{} twice", p.name);
            assert!(!p.name.contains('_') && !p.name.contains(" Aa "), "{}", p.name);
            assert_eq!(p.crowd, p.street.is_some());
        }
        let street = |k| DATA.choices.iter().filter(|p| p.street.is_some_and(|s| s.0 == k)).count();
        for k in Kind::ALL {
            assert!(street(k) > 0, "{}", k.label());
        }
        assert_eq!(street(Kind::Unnamed), 483);
        for head in [0x6bb7365f, 0x5e2c6b2e] {
            let p = DATA.choices.iter().find(|p| p.head == head).unwrap();
            assert!(p.name.starts_with("Tourist, older ") && seen_in_game::look(head).is_some(), "{}", p.name);
        }
    }
    #[test]
    fn npc_all_render_lists() {
        assert_eq!(DATA.choices.len(), 1582);
        for p in &DATA.choices {
            let s = p.style();
            assert!(s.worn.iter().any(|[k, _]| *k == p.head), "{}", p.model);
            assert!(s.lead <= 10);
            assert!(s.render.iter().all(|&i| i < DATA.render.len()));
            assert_eq!(s.worn.len(), s.render.len());
            assert!(face(p.head).is_some());
        }
    }

}

#[derive(Default)]
pub(in crate::appearance::character_looks) struct Browser {
    query: String,
    all: bool,
    crowd: Option<bool>,
    kind: Option<Kind>,
    age: Option<Age>,
    seen: bool,
    chosen: Option<usize>,
    error: String,
}
impl Browser {
    pub(in crate::appearance::character_looks) fn show(
        &mut self,
        ui: &mut egui::Ui,
        body: Body,
        target: Option<(&mut Save, &Look)>,
        msg: &mut String,
    ) -> bool {
        let mut changed = false;
        #[cfg(feature = "ui-capture")]
        if let Ok(v) = std::env::var("VICE_PREVIEW_LOOK_FILTER") {
            self.kind = Kind::ALL.into_iter().find(|k| k.label() == v);
            self.seen = v == "seen";
            self.crowd = Some(true);
        }
        ui.add_space(3.);
        if let Some((_, current)) = &target
            && !matches!(current.head, 0x1ffa54dc | 0x144e6ee3)
        {
            ui.colored_label(
                ICE,
                format!(
                    "{} is active. Undo the swap or open an original copy to try another.",
                    current.name
                ),
            );
            self.error.clear();
        }
        let previous = (self.all, self.crowd, self.kind, self.age, self.seen);
        let width = ui.available_width();
        ui.horizontal_wrapped(|ui| {
            let search = if width >= 650. {
                (width - 420.).min(450.)
            } else {
                (width - 88.).clamp(170., 320.)
            };
            if ui
                .add(
                    egui::TextEdit::singleline(&mut self.query)
                        .hint_text("Find a character or model…")
                        .desired_width(search),
                )
                .changed()
            {
                self.chosen = None;
                self.error.clear();
            }
            if !self.query.is_empty() && ui.button("Clear").clicked() {
                self.query.clear();
                self.chosen = None;
                self.error.clear();
            }
            ui.selectable_value(&mut self.crowd, None, "All");
            ui.selectable_value(&mut self.crowd, Some(false), "Cast");
            ui.selectable_value(&mut self.crowd, Some(true), "Street");
            ui.checkbox(&mut self.all, "Other body type").on_hover_text(
                "Include models built for the other protagonist. Clothing may not fit.",
            );
        });
        ui.horizontal_wrapped(|ui| {
            // Type and age come from the street codes, so the cast has neither.
            if self.crowd == Some(false) {
                self.kind = None;
                self.age = None;
            } else {
                egui::ComboBox::from_id_salt("npc-kind")
                    .selected_text(self.kind.map_or("Any type", Kind::label))
                    .width(150.)
                    .show_ui(ui, |ui| {
                        ui.selectable_value(&mut self.kind, None, "Any type");
                        for k in Kind::ALL {
                            ui.selectable_value(&mut self.kind, Some(k), k.label());
                        }
                    });
                egui::ComboBox::from_id_salt("npc-age")
                    .selected_text(self.age.map_or("Any age", Age::label))
                    .width(120.)
                    .show_ui(ui, |ui| {
                        ui.selectable_value(&mut self.age, None, "Any age");
                        for a in Age::ALL {
                            ui.selectable_value(&mut self.age, Some(a), a.label());
                        }
                    })
                    .response
                    .on_hover_text("Many street models have no age. They only show under Any age.");
            }
            ui.checkbox(&mut self.seen, "Seen in game").on_hover_text("Only looks that worked on a PS5.");
        });
        if previous != (self.all, self.crowd, self.kind, self.age, self.seen) {
            self.chosen = None;
            self.error.clear();
        }
        let q = self.query.trim().to_lowercase();
        let filter = if q == "duke" { "dook" } else { &q };
        let matches: Vec<_> = DATA
            .choices
            .iter()
            .enumerate()
            .filter(|(_, p)| {
                (self.all || p.owner() == body)
                    && self.crowd.is_none_or(|c| c == p.crowd)
                    && self.kind.is_none_or(|k| p.street.is_some_and(|s| s.0 == k))
                    && self.age.is_none_or(|a| p.street.is_some_and(|s| s.1 == Some(a)))
                    && (!self.seen || seen_in_game::look(p.head).is_some())
                    && (filter.is_empty()
                        || names::matches(&p.name, filter)
                        || p.model.contains(filter)
                        || format!("{:08x}", p.head) == filter)
            })
            .collect();
        if matches.is_empty() {
            ui.label("No matches. Try another name or remove a filter.");
            if ui.button("Reset filters").clicked() {
                *self = Self::default();
            }
            return false;
        }
        // Page by selected index so resizing keeps the current choice in view.
        let columns = ((width + 8.) / 198.).floor().clamp(1., 4.) as usize;
        let height = ui.ctx().screen_rect().height();
        let rows = if height < 630. { 2 } else if height < 790. { 3 } else { 4 };
        let per_page = columns * rows;
        let pages = matches.len().div_ceil(per_page);
        let mut page = matches
            .iter()
            .position(|(i, _)| Some(*i) == self.chosen)
            .unwrap_or(0)
            / per_page;
        let original_page = page;
        ui.horizontal_wrapped(|ui| {
            ui.colored_label(studio_ui::SKY, format!("{} look{}", matches.len(), if matches.len() == 1 { "" } else { "s" }));
            if pages > 1 {
                ui.separator();
                if ui
                    .add_enabled(page > 0, egui::Button::new("Previous"))
                    .clicked()
                {
                    page -= 1;
                }
                let mut number = page + 1;
                if ui
                    .add(
                        egui::DragValue::new(&mut number)
                            .range(1..=pages)
                            .prefix("Page "),
                    )
                    .on_hover_text("Drag or type a page number")
                    .changed()
                {
                    page = number.saturating_sub(1).min(pages - 1);
                }
                ui.weak(format!("of {pages}"));
                if ui
                    .add_enabled(page + 1 < pages, egui::Button::new("Next"))
                    .clicked()
                {
                    page += 1;
                }
            }
        });
        let start = page * per_page;
        let visible = &matches[start..matches.len().min(start + per_page)];
        if original_page != page || !visible.iter().any(|(i, _)| Some(*i) == self.chosen) {
            self.chosen = Some(visible[0].0);
            self.error.clear();
        }
        let gap = ui.spacing().item_spacing.x;
        let cell = (width - gap * (columns - 1) as f32) / columns as f32;
        for row in visible.chunks(columns) {
            ui.horizontal(|ui| {
                for &(i, p) in row {
                    let selected = self.chosen == Some(i);
                    let color = if selected {
                        studio_ui::ICE
                    } else {
                        studio_ui::WHITE
                    };
                    let image = crate::catalog::stills::persona(ui.ctx(), &p.model, p.head);
                    // Street names are long: type on top, the rest below it.
                    let (top, rest) = match p.name.split_once(", ") {
                        Some((a, b)) if p.crowd => (a, b),
                        _ => (p.name.as_str(), ""),
                    };
                    let mut label = egui::text::LayoutJob::simple(top.into(), egui::FontId::proportional(14.), color, 0.);
                    if !rest.is_empty() {
                        let font_id = egui::FontId::proportional(12.);
                        label.append(&format!("\n{rest}"), 0., egui::TextFormat { font_id, color: studio_ui::MUTED, ..Default::default() });
                    }
                    let mut button = match &image {
                        Some(tex) => egui::Button::image_and_text(egui::Image::new((tex.id(),egui::Vec2::splat(44.))).max_size(egui::Vec2::splat(44.)),label),
                        None => egui::Button::new(label),
                    }.stroke(egui::Stroke::new(1., studio_ui::EDGE))
                            .corner_radius(7);
                    button = if rest.is_empty() { button.truncate() } else { button.wrap() };
                    if selected {
                        button = button
                            .fill(egui::Color32::from_rgb(54, 53, 78))
                            .stroke(egui::Stroke::new(1., studio_ui::ICE));
                    }
                    let response =
                        ui.add_sized([cell, 60.], button);
                    if seen_in_game::look(p.head).is_some() {
                        studio_ui::Console::PlayStation.tick(ui.painter(), response.rect.right_top() + egui::vec2(-12., 12.));
                    }
                    if response.on_hover_ui(|ui| {
                        if let Some(tex) = image { ui.image((tex.id(),egui::Vec2::splat(252.))); }
                        ui.label(&p.name);
                    }).clicked() {
                        self.chosen = Some(i);
                        self.error.clear();
                    }
                }
            });
        }
        let p = &DATA.choices[self.chosen.unwrap()];
        ui.separator();
        if let Some(tex)=crate::catalog::stills::persona(ui.ctx(), &p.model, p.head) {
            ui.horizontal(|ui|{
                ui.image((tex.id(),egui::Vec2::splat(146.)));
                ui.vertical(|ui|{ui.strong(&p.name);ui.weak("Character reference · keeps your outfit");});
            });
        }
        if p.owner() != body {
            ui.colored_label(
                PINK,
                "Other body type. Possible missing parts, clothing issues or a failed load.",
            );
        }
        if p.model == "cs_hitman" {
            ui.colored_label(
                PINK,
                "Uses a different cache with Kodak’s kits. Reloading may show Kodak instead.",
            );
        }
        ui.horizontal_wrapped(|ui| {
            let ready = target
                .as_ref()
                .is_some_and(|(_, look)| matches!(look.head, 0x1ffa54dc | 0x144e6ee3));
            if ui
                .add_enabled(
                    ready,
                    studio_ui::primary(&if p.crowd { format!("Stage this look on {}", body.name()) } else { format!("Stage {} on {}", p.name, body.name()) }),
                )
                .clicked()
                && let Some((save, base)) = target
            {
                match p.stage(save, base) {
                    Ok(()) => {
                        self.error.clear();
                        *msg = format!(
                            "{} staged on {}. Undo restores the original.",
                            p.name,
                            body.name()
                        );
                        changed = true
                    }
                    Err(e) => self.error = e,
                }
            }
            ui.label(if p.native() {
                "Body + face"
            } else {
                "Face + hair"
            })
            .on_hover_text(format!(
                "{} · {:08X} · {} render entries",
                p.model,
                p.head,
                p.render.len()
            ));
            ui.weak("Keeps current clothes");
            match seen_in_game::look(p.head) {
                Some(note) => studio_ui::Console::PlayStation.confirmed(ui, note),
                None => {
                    ui.weak("Not seen in game yet");
                }
            }
        });
        ui.colored_label(PINK, "Use a spare manual save. If the look only partly changes, load the same slot again.");
        if !self.error.is_empty() {
            ui.colored_label(PINK, &self.error);
        }
        changed
    }
}
#[cfg(test)]
pub(in crate::appearance::character_looks) fn stage_head(save: &mut Save, look: &Look, head: u32) {
    DATA.choices.iter().find(|p| p.owner() == look.owner && p.head == head).expect("look").stage(save, look).unwrap();
}
