//! Join per-model design IDs to the local roster and factory recipes.
//! A design is only the wrap component. The car's paint and body kit are separate.
use super::*;
use crate::studio_ui::{self, AMBER, ICE, Icon};
#[cfg(test)]
#[path = "garage_livery_tests.rs"]
mod tests;
#[derive(Default)]
struct Info {
    stickers: Option<u8>,
    meshes: &'static str,
    names: Vec<&'static str>,
    factory: bool,
    record_only: bool,
    added: bool,
}
impl Info {
    fn alias(&mut self, label: &'static str) {
        if !label.is_empty() && !self.names.contains(&label) {
            self.names.push(label);
        }
    }
}
#[derive(Default)]
pub(super) struct List(HashMap<u32, Info>);

pub(super) fn resolve(data: &mut Catalogue) {
    // Only use a shop label when both the packed word and inventory ID agree.
    for line in include_str!("../assets/garage-extra-labels.tsv").lines() {
        let mut cols = line.split('\t');
        let word = u32::from_str_radix(cols.next().unwrap(), 16).unwrap();
        let item = u32::from_str_radix(cols.next().unwrap(), 16).unwrap();
        assert_eq!(data.items.get(&word), Some(&item));
        assert!(
            data.names
                .insert(word, cols.next().unwrap().into())
                .is_none()
        );
    }
    let kind = data.slots.iter().position(|(s, _)| s == "livery").unwrap();
    data.shared_wraps = data
        .loose
        .iter()
        .filter_map(|(&word, &k)| (k == kind).then_some(word))
        .collect();
    data.shared_wraps.sort_unstable();
    let mut entries: HashMap<u32, List> = HashMap::new();
    for (&model, defs) in &data.models {
        if let Some(d) = defs.iter().find(|d| d.kind == kind) {
            let list = entries.entry(model).or_default();
            for &id in &d.options {
                list.0.entry(id).or_default();
            }
        }
    }
    for line in include_str!("../assets/garage-liveries.tsv").lines() {
        let mut row = line.split('\t');
        let model = game_hash(row.next().unwrap());
        let word = u32::from_str_radix(row.next().unwrap(), 16).unwrap();
        let info = entries.entry(model).or_default().0.entry(word).or_default();
        assert!(info.stickers.is_none());
        info.stickers = Some(row.next().unwrap().parse().unwrap());
        info.alias(row.next().unwrap());
        info.meshes = row.next().unwrap();
    }
    let mut allows_blank = HashSet::new();
    for (model, label, words, mount) in stock::livery_sources() {
        let mut found = words.iter().copied().filter(|id| {
            data.loose.get(id) == Some(&kind)
                || entries
                    .get(&model)
                    .is_some_and(|list| list.0.contains_key(id))
        });
        let Some(word) = found.next() else {
            if mount.is_none() {
                allows_blank.insert(model);
            }
            continue;
        };
        if found.next().is_some() {
            continue;
        }
        let info = entries.entry(model).or_default().0.entry(word).or_default();
        info.factory = true;
        info.record_only |= mount.is_none();
        info.alias(label);
    }
    for (model, mut list) in entries {
        let defs = data.models.entry(model).or_default();
        if !defs.iter().any(|d| d.kind == kind) {
            defs.push(Definition {
                kind,
                nullable: allows_blank.contains(&model),
                stock: vec![],
                options: vec![],
                livery: None,
            });
        }
        let def = defs.iter_mut().find(|d| d.kind == kind).unwrap();
        let mut extra = Vec::new();
        for (&word, info) in &mut list.0 {
            info.added = !def.options.contains(&word);
            if info.added {
                extra.push(word);
            }
            if info.factory && !def.stock.contains(&word) {
                def.stock.push(word);
            }
            for &name in &info.names {
                data.donor_names.entry(word).or_default().push(name);
            }
        }
        extra.sort_unstable();
        def.options.extend(extra);
        def.livery = Some(Box::new(list));
    }
    for names in data.donor_names.values_mut() {
        names.sort_unstable();
        names.dedup();
    }
}
impl Definition {
    pub(in crate::garage) fn wraps(&self) -> bool {
        self.livery.is_some()
    }
    fn info(&self, id: u32) -> Option<&Info> {
        self.livery.as_ref()?.0.get(&id)
    }
    fn aliases(&self, id: u32) -> &[&'static str] {
        self.info(id)
            .map(|x| x.names.as_slice())
            .or_else(|| catalogue().donor_names.get(&id).map(Vec::as_slice))
            .unwrap_or_default()
    }
    pub(super) fn edit_item(&self, id: u32) -> Option<u32> {
        if self.lamp_record_only() || self.roof_color() || self.info(id).is_some_and(|x| x.record_only) {
            None
        } else {
            shop_item(id)
        }
    }
    pub(super) fn wrap_title(&self, id: u32) -> String {
        if let Some(label) = catalogue().names.get(&id) {
            return format!("{label} · {id:08X}");
        }
        if let Some(name) = self.aliases(id).first() {
            return format!("{name} · {id:08X}");
        }
        match self.info(id).and_then(|x| x.stickers) {
            Some(0) => format!("Plain design · {id:08X}"),
            Some(1) => format!("1 sticker · {id:08X}"),
            Some(n) => format!("{n} stickers · {id:08X}"),
            None => format!("Livery · {id:08X}"),
        }
    }
    fn note(&self, id: u32) -> String {
        let class = match self.info(id) {
            None => "Shared · experimental",
            Some(info) if info.factory => "Factory record",
            Some(info) if info.added => "Model data · experimental",
            _ if self.is_factory(id) => "Factory option",
            _ if shop_item(id).is_some() => "Shop design",
            _ => "Model design",
        };
        let note = if let Some(n) = self.info(id).and_then(|x| x.stickers).filter(|&n| n > 0) {
            if n == 1 {
                "1 sticker".into()
            } else {
                format!("{n} stickers")
            }
        } else if self.edit_item(id).is_some() {
            "Shop item".into()
        } else {
            "Record only".into()
        };
        format!("{class}   /   {note}")
    }
    fn details(&self, ui: &mut egui::Ui, id: u32) {
        ui.strong(self.wrap_title(id));
        ui.label(self.note(id));
        let names = self.aliases(id);
        if !names.is_empty() {
            ui.colored_label(ICE, format!("Seen on {}", names.join(", ")));
        }
        if let Some(info) = self.info(id).filter(|x| !x.meshes.is_empty()) {
            ui.label(format!(
                "Referenced meshes · {}",
                info.meshes.split(',').collect::<Vec<_>>().join(", ")
            ));
        }
        ui.monospace(if let Some(item) = self.edit_item(id) {
            format!("Design {id:08X}  /  Item {item:08X}")
        } else {
            format!("Design {id:08X}")
        });
    }
    pub(in crate::garage) fn review_wrap(
        &self,
        ui: &mut egui::Ui,
        saved: &Installed,
        choice: Option<u32>,
    ) {
        if let Some(id) = choice {
            self.details(ui, id);
            if self.info(id).is_none_or(|x| x.added && !x.factory) {
                ui.colored_label(
                    AMBER,
                    "Experimental fit. Check the design in-game on a spare save.",
                );
            }
        }
        ui.label("Only the livery changes. Paint, wheels and body parts stay as saved.");
        match (
            saved.linked(),
            choice.and_then(|id| self.edit_item(id)).is_some(),
        ) {
            (true, false) => ui.colored_label(AMBER, "Removes the old livery’s shop entry."),
            (false, false) => ui.label("Inventory stays unchanged."),
            (true, true) => ui.label("Updates the linked livery item."),
            (false, true) => ui.label("Adds a matching livery item."),
        };
    }
}
#[derive(Default)]
pub(in crate::garage) struct Browser {
    target: Option<(u64, u32)>,
    group: usize,
    named_only: bool,
    query: String,
    page: usize,
}
impl Browser {
    fn choices(&self, def: &Definition, active: Option<u32>) -> Vec<u32> {
        let q = self.query.trim().to_lowercase();
        let mut ids: Vec<_> = if self.group == 3 {
            catalogue()
                .shared_wraps
                .iter()
                .copied()
                .filter(|&w| def.info(w).is_none())
                .filter(|&w| {
                    !self.named_only
                        || catalogue().names.contains_key(&w)
                        || !def.aliases(w).is_empty()
                })
                .collect()
        } else {
            def.options
                .iter()
                .copied()
                .filter(|&id| match self.group {
                    1 => !def.aliases(id).is_empty(),
                    2 => def.info(id).is_some_and(|i| i.stickers.unwrap_or(0) > 0),
                    _ => true,
                })
                .collect()
        };
        if !q.is_empty() {
            ids.retain(|&w| {
                def.wrap_title(w).to_lowercase().contains(&q)
                    || def
                        .aliases(w)
                        .iter()
                        .any(|name| name.to_lowercase().contains(&q))
                    || format!("{w:08x}").contains(&q)
                    || shop_item(w).is_some_and(|id| format!("{id:08x}").contains(&q))
                    || def.info(w).is_some_and(|x| x.meshes.contains(&q))
                    || def.note(w).to_lowercase().contains(&q)
            });
        }
        ids.sort_by_cached_key(|&w| {
            (
                active != Some(w),
                def.aliases(w).is_empty(),
                !catalogue().names.contains_key(&w),
                def.wrap_title(w),
                w,
            )
        });
        ids
    }
    pub(in crate::garage) fn show(
        &mut self,
        ui: &mut egui::Ui,
        def: &Definition,
        saved: &Installed,
        guid: u64,
        model: u32,
    ) -> Option<Option<u32>> {
        if self.target != Some((guid, model)) {
            *self = Self {
                target: Some((guid, model)),
                ..Default::default()
            };
        }
        let mut selected = None;
        let active = def.current(saved);
        let last = self.group;
        ui.horizontal_wrapped(|ui| {
            for (idx, title) in ["This model", "By car", "Stickers", "Shared"]
                .into_iter()
                .enumerate()
            {
                if idx == 1 && def.options.iter().all(|&id| def.aliases(id).is_empty()) {
                    continue;
                }
                if idx == 2
                    && def
                        .options
                        .iter()
                        .all(|&id| !def.info(id).is_some_and(|i| i.stickers.unwrap_or(0) > 0))
                {
                    continue;
                }
                ui.selectable_value(&mut self.group, idx, title);
            }
        });
        if self.group != last {
            self.page = 0;
            self.query.clear();
        }
        if self.group == 3 {
            ui.colored_label(
                AMBER,
                "Other shared shop designs. Fit and appearance are unverified.",
            );
            if ui
                .checkbox(&mut self.named_only, "Named designs only")
                .changed()
            {
                self.page = 0;
            }
        } else if self.group == 1 {
            ui.weak("Named builds with a matching design. Their paint and parts are separate.");
        }
        if ui
            .add(
                egui::TextEdit::singleline(&mut self.query)
                    .desired_width(ui.available_width())
                    .hint_text("Search design, build, mesh or ID…"),
            )
            .changed()
        {
            self.page = 0;
        }
        let ids = self.choices(def, active);
        let pages = ids.len().div_ceil(5).max(1);
        self.page = self.page.min(pages - 1);
        ui.horizontal_wrapped(|ui| {
            ui.weak(if ids.len() == 1 {
                "1 design".to_owned()
            } else {
                format!("{} designs", ids.len())
            });
            if pages > 1 {
                if ui
                    .add_enabled(self.page > 0, egui::Button::new("Back"))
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
            if def.nullable && saved.is_recorded() && ui.button("Remove livery").clicked() {
                selected = Some(None);
            }
        });
        for &id in ids.iter().skip(self.page * 5).take(5) {
            let on = active == Some(id);
            let (title, detail) = match (def.aliases(id).first(), catalogue().names.get(&id)) {
                (Some(alias), Some(label)) if self.group == 1 => {
                    (alias.to_string(), format!("{label}  /  {id:08X}"))
                }
                (Some(alias), Some(_)) if self.group != 3 => {
                    (def.wrap_title(id), format!("{alias}  /  {}", def.note(id)))
                }
                _ => (def.wrap_title(id), def.note(id)),
            };
            if studio_ui::record_row(
                ui,
                &title,
                &detail,
                if def.aliases(id).is_empty() {
                    Icon::Car
                } else {
                    Icon::Sparkle
                },
                on,
            )
            .on_hover_ui(|ui| def.details(ui, id))
            .clicked()
                && !on
            {
                selected = Some(Some(id));
            }
        }
        if ids.is_empty() {
            ui.weak("No matching designs in this group.");
        }
        selected
    }
}
