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
/// Designs to offer, then designs only seen in this model's factory records. The second
/// group has no matching shop item, so it is named when fitted but never offered.
#[derive(Default)]
pub(super) struct List(HashMap<u32, Info>, HashMap<u32, &'static str>);

pub(super) fn resolve_sources(data: &mut Catalogue, sources: impl Iterator<Item = (u32, &'static str, &'static [u32], Option<u32>, bool)>) {
    let kind = data.slots.iter().position(|(s, _)| s == "livery").unwrap();
    let mut entries: HashMap<u32, List> = HashMap::new();
    for (&model, defs) in &data.models {
        if let Some(d) = defs.iter().find(|d| d.kind == kind) {
            let list = entries.entry(model).or_default();
            for &id in &d.options {
                list.0.entry(id).or_default();
            }
        }
    }
    let mut counts = std::collections::HashMap::new();
    for line in include_str!("../assets/sticker-counts.tsv").lines() {
        let mut fields = line.split('\t');
        let model = u32::from_str_radix(fields.next().unwrap(), 16).unwrap();
        let part = u32::from_str_radix(fields.next().unwrap(), 16).unwrap();
        let count = fields.next().unwrap().parse::<u8>().unwrap();
        assert!(counts.insert((model, part), count).is_none());
    }
    let mut build_names = HashMap::new();
    for line in include_str!("../assets/factory-design-titles.tsv").lines() {
        let mut fields = line.split('\t');
        let model = u32::from_str_radix(fields.next().unwrap(), 16).unwrap();
        let part = u32::from_str_radix(fields.next().unwrap(), 16).unwrap();
        assert!(build_names.insert((model, part), fields.next().unwrap()).is_none());
    }
    for line in include_str!("../assets/garage-liveries.tsv").lines() {
        let mut row = line.split('\t');
        let model = game_hash(row.next().unwrap());
        let word = u32::from_str_radix(row.next().unwrap(), 16).unwrap();
        let info = entries.entry(model).or_default().0.entry(word).or_default();
        assert!(info.stickers.is_none());
        // Shared records apply only to designs already listed for this model.
        let count = counts.get(&(model, word)).or_else(|| counts.get(&(0, word)));
        info.stickers = Some(*count.expect("missing livery sticker count"));
        if let Some(&title) = build_names.get(&(model, word)) {
            info.alias(title);
        }
        info.meshes = row.next().unwrap();
    }
    let mut allows_blank = HashSet::new();
    for (model, label, words, mount, curated) in sources {
        let mut found = words.iter().copied().filter(|id| {
            (!curated && data.component_slots.get(id) == Some(&kind))
                || (curated && data.loose.get(id) == Some(&kind))
                || entries
                    .get(&model)
                    .is_some_and(|list| list.0.contains_key(id))
        });
        let Some(word) = found.next() else {
            if curated && mount.is_none() {
                allows_blank.insert(model);
            }
            continue;
        };
        if found.next().is_some() {
            continue;
        }
        if !curated && (!data.models.contains_key(&model)
            || !mount.is_some_and(|item| data.component_slots.get(&word) == Some(&kind)
                && shared_livery::factory_product(model, word, item))) {
            if let Some(list) = entries.get_mut(&model).filter(|list| !list.0.contains_key(&word)) {
                list.1.entry(word).or_insert(label);
            }
            continue;
        }
        let info = entries.entry(model).or_default().0.entry(word).or_default();
        info.factory = true;
        info.record_only |= mount.is_none();
        info.alias(label);
    }
    for (model, title, words) in stock::detached_emergency_appearance() {
        let Some(List(known, _)) = entries.get_mut(&model) else { continue };
        let mut candidates = words.iter().filter(|word| known.contains_key(word));
        let Some(word) = candidates.next() else { continue };
        if candidates.next().is_some() { continue; }
        if let Some(info) = known.get_mut(word) { info.alias(title); }
    }
    // The title table ties a design to one model's factory build. Some of those have no
    // shop item, so they are not in the lists above.
    for ((model, word), title) in build_names {
        if data.component_slots.get(&word) == Some(&kind)
            && let Some(list) = entries.get_mut(&model).filter(|list| !list.0.contains_key(&word))
        {
            list.1.insert(word, title);
        }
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
    /// The factory build a fitted design comes from, when it can't be offered as a choice.
    pub(super) fn factory_only(&self, id: u32) -> Option<&'static str> {
        self.livery.as_ref().filter(|list| !list.0.contains_key(&id))?.1.get(&id).copied()
    }
    fn info(&self, id: u32) -> Option<&Info> {
        self.livery.as_ref()?.0.get(&id)
    }
    pub(in crate::garage) fn aliases(&self, id: u32) -> &[&'static str] {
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
        if let Some(build) = self.factory_only(id) {
            return format!("{build} · {id:08X}");
        }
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
            None if self.factory_only(id).is_some() => "Factory record",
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
        if choice.is_none() && let Some(build) = saved.word.and_then(|id| self.factory_only(id)) {
            ui.colored_label(AMBER, format!("Removes the {build} design. Not tested in game yet, so try a spare save."));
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
    query: String,
    page: usize,
}
impl Browser {
    fn choices(&self, def: &Definition, active: Option<u32>) -> Vec<u32> {
        let q = self.query.trim().to_lowercase();
        let mut ids: Vec<_> = def.options
            .iter()
            .copied()
            .filter(|&id| match self.group {
                1 => !def.aliases(id).is_empty(),
                2 => def.info(id).is_some_and(|i| i.stickers.unwrap_or(0) > 0),
                _ => true,
            })
            .collect();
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
            for (idx, title) in ["This model", "By car", "Stickers"]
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
        if let Some(id) = active && let Some(build) = def.factory_only(id) {
            ui.colored_label(ICE, format!("Fitted · {build} design"));
            ui.weak("Only seen on that factory build, so it isn’t in the list. After removing it, only Undo brings it back.");
        }
        if self.group == 1 {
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
                (Some(alias), Some(_)) => {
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

#[cfg(test)]
#[path = "appearance_join_tests.rs"]
mod independence_tests;

#[cfg(test)]
#[test]
fn loose_shop_labels_keep_the_matching_inventory_id() {
    let data = catalogue();
    let shop: serde_json::Value = serde_json::from_str(include_str!("../assets/vehicle-shop.json")).unwrap();
    let mut matched = 0;
    for word in data.loose.keys() {
        let key = word.to_string();
        if let (Some(item), Some(label)) = (shop["items"][&key].as_u64(), shop["names"][&key].as_str()) {
            assert_eq!(data.items.get(word).copied(), Some(item as u32));
            assert!(data.names.get(word).is_some_and(|s| !s.is_empty()), "{label}");
            matched += 1;
        }
    }
    assert!(matched > 0);
}
