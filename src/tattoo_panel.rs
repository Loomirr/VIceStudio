// UI and inventory-row removal for the story tattoo editor.
fn values_mut(value: &mut Value) -> Result<&mut Vec<Value>, String> {
    if value.is_array() {
        return value.as_array_mut().ok_or_else(|| LAYOUT.into());
    }
    value
        .get_mut("$data")
        .and_then(Value::as_array_mut)
        .ok_or_else(|| LAYOUT.into())
}

/// Remove a wardrobe leaf and compact the shared parent table if this was its last child.
fn remove_leaf(inv: &mut Value, wardrobe: u64, item: u32) -> Result<(), String> {
    let rows = armory::inventory_rows(inv, 0)?;
    let mut matches = rows
        .iter()
        .filter(|r| r.parent == wardrobe && r.slot == TATTOO_SLOT && r.item == item);
    let row = matches.next().ok_or(LAYOUT)?;
    if matches.next().is_some() || row.quantity != 1 {
        return Err(LAYOUT.into());
    }
    let i = row.index;
    let lists = [
        "$0xfc8f2620",
        "$0x6ebbccb1",
        "$0xc500ddf4",
        "$0x9098d12e",
        "$0x1085013f",
    ];
    let mut users = 0;
    for n in 0..lists.len() {
        users += armory::inventory_rows(inv, n)?
            .iter()
            .filter(|r| r.parent == wardrobe)
            .count();
    }
    let parent_column = "$0xc5730137";
    let parent_index = values_mut(&mut inv[lists[0]][parent_column])?
        .get(i)
        .and_then(Value::as_u64)
        .ok_or(LAYOUT)?;
    let registry = values_mut(inv.get_mut("$0xabb1e011").ok_or(LAYOUT)?)?;
    let mut found = false;
    let mut next = Vec::with_capacity(registry.len());
    for token in registry.iter() {
        let v = token.as_u64().ok_or(LAYOUT)?;
        if v & 15 == 1 {
            let index = usize::try_from(v >> 4).map_err(|_| LAYOUT)?;
            if index >= rows.len() {
                return Err(LAYOUT.into());
            }
            if index == i {
                if found {
                    return Err(LAYOUT.into());
                }
                found = true;
                continue;
            }
            if index > i {
                next.push(json!(v - 16));
                continue;
            }
        }
        next.push(token.clone());
    }
    if !found {
        return Err(LAYOUT.into());
    }
    *registry = next;
    for column in inv["$0xfc8f2620"]
        .as_object_mut()
        .ok_or(LAYOUT)?
        .values_mut()
    {
        let a = values_mut(column)?;
        if a.len() != rows.len() {
            return Err(LAYOUT.into());
        }
        a.remove(i);
    }
    if users == 1 {
        let parents = values_mut(&mut inv["$0xd558e4da"])?;
        if parent_index >= parents.len() as u64 {
            return Err(LAYOUT.into());
        }
        parents.remove(parent_index as usize);
        for list in lists {
            let column = &mut inv[list][parent_column];
            if column.is_object() && column.get("$data").is_none() {
                continue;
            }
            for v in values_mut(column)? {
                let old = v.as_u64().ok_or(LAYOUT)?;
                if old == parent_index {
                    return Err(LAYOUT.into());
                }
                if old > parent_index {
                    *v = json!(old - 1);
                }
            }
        }
    }
    Ok(())
}

fn insert_tattoo(inv: &mut Value, guid: u64, wardrobe: u64, item: u32) -> Result<(), String> {
    const MAIN: &str = "$0xfc8f2620";
    const ITEMS: &str = "$0xabb1e011";
    let rows: Vec<_> = (0..5).map(|list| armory::inventory_rows(inv, list)).collect::<Result<_, _>>()?;
    let end = rows[0].len();
    let parent = rows[0].iter().position(|row| row.guid == wardrobe).ok_or(LAYOUT)?;
    let row_at = rows[0].iter().rposition(|row| row.parent == wardrobe).unwrap_or(parent) + 1;
    let entries = values_mut(&mut inv[ITEMS])?;
    let mut insert_at = None;
    for (i, entry) in entries.iter().enumerate() {
        let id = entry.as_u64().ok_or(LAYOUT)?;
        let list = (id & 15).checked_sub(1).ok_or(LAYOUT)? as usize;
        let position = (id >> 4) as usize;
        let row = rows.get(list).and_then(|rows| rows.get(position)).ok_or(LAYOUT)?;
        if row.parent == wardrobe {
            insert_at = Some(i + 1);
        }
    }
    let insert_at = insert_at.unwrap_or(entries.len());
    armory::main_inventory_child(inv, guid, wardrobe, item, TATTOO_SLOT)?;
    for col in inv[MAIN].as_object_mut().ok_or(LAYOUT)?.values_mut() {
        let data = values_mut(col)?;
        if data.len() != end + 1 {
            return Err(LAYOUT.into());
        }
        data[row_at..].rotate_right(1);
    }
    let entries = values_mut(&mut inv[ITEMS])?;
    if entries.pop().and_then(|entry| entry.as_u64()) != Some((end as u64) << 4 | 1) {
        return Err(LAYOUT.into());
    }
    for entry in entries.iter_mut() {
        let id = entry.as_u64().ok_or(LAYOUT)?;
        if id & 15 == 1 && id >> 4 >= row_at as u64 {
            *entry = json!(id + 16);
        }
    }
    entries.insert(insert_at, json!((row_at << 4) | 1));
    Ok(())
}

fn mark_latest_tattoo(inv: &mut Value, wardrobe: u64) -> Result<(), String> {
    let rows = armory::inventory_rows(inv, 0)?;
    let positions: Vec<_> = rows.iter().filter(|row| row.parent == wardrobe && row.slot == TATTOO_SLOT)
        .map(|row| row.index).collect();
    let flags = values_mut(&mut inv["$0xfc8f2620"]["$0x63b44f39"])?;
    if let Some((&last, earlier)) = positions.split_last() {
        for &i in earlier {
            flags[i] = json!(false);
        }
        flags[last] = json!(true);
    }
    Ok(())
}

#[derive(Default)]
pub(crate) struct Panel {
    owner: usize,
    selected: Option<u32>,
    search: String,
    only_owned: bool,
    cached: Option<(u64, usize, Result<Snapshot, String>)>,
    learned: [BTreeSet<u32>; 2],
    message: String,
}
impl Panel {
    fn learn(&mut self, path: &std::path::Path) -> Result<(), String> {
        let p = crate::package::Package::open(path)?;
        if p.slots.len() != 1 || p.is_synthetic() {
            return Err("Choose an export containing one readable story slot.".into());
        }
        let donor = Save::load(&p.read_slot(0)?)?;
        let view = Snapshot::read(
            &donor.section_json(INVENTORY)?,
            &donor.section_json(APPEARANCE)?,
            self.owner,
        )?;
        let mut count = 0;
        for &id in &view.owned {
            if view.state(id).1 == view.population() && self.learned[self.owner].insert(id) {
                count += 1;
            }
        }
        self.message = format!(
            "Recognized {count} additional ownership and wear records from {} for this session.",
            crate::privacy::slot(&p.slots[0].name)
        );
        Ok(())
    }
    pub(crate) fn show(&mut self, ui: &mut egui::Ui, save: &mut Save) -> Result<bool, String> {
        use crate::studio_ui as skin;
        let previous = self.owner;
        ui.horizontal_wrapped(|ui| {
            for (i, name) in ["Lucia", "Jason"].iter().enumerate() {
                if skin::pill(ui, self.owner == i, name, "").clicked() {
                    self.owner = i;
                }
            }
        });
        if previous != self.owner {
            self.selected = None;
            self.message.clear();
        }
        if self.cached.as_ref().map(|(rev, who, _)| (*rev, *who))
            != Some((save.revision(), self.owner))
        {
            let read = save
                .section_json(INVENTORY)
                .and_then(|inv| Snapshot::read(&inv, &save.section_json(APPEARANCE)?, self.owner));
            self.cached = Some((save.revision(), self.owner, read));
        }
        if !self.message.is_empty() {
            ui.weak(&self.message);
        }
        let state = match &self.cached.as_ref().unwrap().2 {
            Ok(v) => v,
            Err(e) => {
                ui.weak(e);
                return Ok(false);
            }
        };
        let mut ids: BTreeSet<_> = DESIGNS
            .keys()
            .copied()
            .filter(|&id| supports(id, self.owner))
            .collect();
        ids.extend(&self.learned[self.owner]);
        ids.extend(&state.owned);
        let known = ids.len();
        ui.horizontal_wrapped(|ui| {
            skin::search_field(ui, &mut self.search, "Search tattoos, shops or body parts", 330.);
            if skin::pill(ui, !self.only_owned, "All", &known.to_string()).clicked() {
                self.only_owned = false;
            }
            if skin::pill(ui, self.only_owned, "Owned", &state.owned.len().to_string()).clicked() {
                self.only_owned = true;
            }
        });
        let term = self.search.trim().to_lowercase();
        let mut options: Vec<_> = ids
            .into_iter()
            .filter_map(|id| {
                let name = title(id);
                if self.only_owned && !state.owned.contains(&id) {
                    return None;
                }
                let location = DESIGNS.get(&id).and_then(|d| d.location);
                let matches_location = location.is_some_and(|(_, shop, zone)| {
                    shop.to_lowercase().contains(&term) || zone.to_lowercase().contains(&term)
                });
                if !matches_location
                    && !name.to_lowercase().contains(&term)
                    && !format!("{id:08x}").contains(&term)
                {
                    return None;
                }
                Some((!state.owned.contains(&id), name, id))
            })
            .collect();
        options.sort();
        if options.is_empty() {
            skin::empty(ui, skin::Icon::Search, "No matching tattoos", "Try another word or show all of them.");
            return Ok(false);
        }
        if !options.iter().any(|x| Some(x.2) == self.selected) {
            self.selected = Some(options[0].2);
        }
        let room = (ui.available_height() - 178.).clamp(120., 470.);
        skin::tile_grid(ui, ("tattoo-designs", self.owner), options.len(), 236., skin::CHOICE_HEIGHT, room, |ui, i, width| {
            let (unowned, name, id) = &options[i];
            let design = DESIGNS.get(id);
            let zone = design.and_then(|d| d.location).map_or("", |(_, _, zone)| zone);
            let style = design.map_or("", |d| d.style);
            let detail: Vec<_> = [zone, style].into_iter().filter(|s| !s.is_empty()).collect();
            let detail = if detail.is_empty() { format!("{id:08X}") } else { detail.join(" · ") };
            let mark = if *unowned { "" } else { "Owned" };
            if skin::choice_tile(ui, width, name, &detail, mark, self.selected == Some(*id)).on_hover_text(format!("{id:08X}")).clicked() {
                self.selected = Some(*id);
            }
        });
        ui.add_space(6.);
        let item = self.selected.unwrap();
        let (owned, worn) = state.state(item);
        let total = state.population();
        ui.label(egui::RichText::new(title(item)).font(skin::display(18.)).color(skin::WHITE));
        if let Some((key, shop, zone)) = DESIGNS.get(&item).and_then(|d| d.location) {
            let parts: Vec<_> = [zone, shop].into_iter().filter(|s| !s.is_empty()).collect();
            let mut caption = parts.join(" · ");
            if let Some((_, variant)) = key.rsplit_once('_') {
                caption.push_str(&format!(" · variant {variant}"));
            }
            ui.colored_label(skin::ICE, caption);
        }
        let evidence = if owned {
            "Read from this character’s wardrobe"
        } else if self.learned[self.owner].contains(&item) {
            "Observed on this character in the other slot"
        } else {
            match DESIGNS.get(&item).map(|d| d.evidence) {
                Some("observed") => "Observed in a story save",
                Some("shop") => "Matched to a shop variant",
                Some("native") => "Matched to a character-specific game kit",
                _ => "Recorded in the edited-save catalogue",
            }
        };
        ui.weak(format!(
            "{evidence} · present in {worn} of {total} populated looks"
        ));
        let locked = state.elsewhere.contains(&item);
        let (mut add, mut remove) = (false, false);
        let mut learn = None;
        ui.horizontal_wrapped(|ui| {
            add = ui.add_enabled(!owned || worn != total, skin::primary("Apply tattoo to draft")).clicked();
            remove = ui
                .add_enabled((owned || worn != 0) && !locked, egui::Button::new("Remove tattoo from draft"))
                .on_disabled_hover_text("Another saved look or outfit references this item.")
                .clicked();
            if ui.button("Learn tattoos from another slot…").on_hover_text("Read this character’s owned tattoos that appear in every populated story look in a single-slot export.").clicked() {
                learn = rfd::FileDialog::new().set_title("Choose one readable story slot or single-slot ZIP").pick_file();
            }
        });
        if let Some(path) = learn {
            if let Err(e) = self.learn(&path) {
                self.message = e;
            }
            return Ok(false);
        }
        if add || remove {
            return Ok(self.apply_selection(save, item, add));
        }
        Ok(false)
    }
    fn apply_selection(&mut self, save: &mut Save, item: u32, add: bool) -> bool {
        match edit(save, self.owner, item, &self.learned[self.owner], add) {
            Ok(changed) => {
                self.message.clear();
                changed
            }
            Err(e) => {
                self.message = e;
                false
            }
        }
    }
}
