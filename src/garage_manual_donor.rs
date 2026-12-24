use super::*;
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct SavedBuildSource {
    revision: u64,
    guid: u64,
    record_key: u32,
    model: u32,
}

impl SavedBuildSource {
    fn selected(save: &Save, car: &Car) -> Self {
        Self {
            revision: save.revision(),
            guid: car.guid,
            record_key: car.key,
            model: car.model,
        }
    }

    fn recipe(self, save: &Save, expected: &Car, title: &str) -> Result<Recipe, String> {
        if self.revision != save.revision() {
            return Err("Choose the saved donor again after changing the save.".into());
        }
        let (inventory, cars) = garage(save)?;
        let car = cars
            .iter()
            .find(|car| (car.guid, car.key, car.model) == (self.guid, self.record_key, self.model))
            .ok_or("The selected saved donor is unavailable.")?;
        if car.record.raw != expected.record.raw {
            return Err("The selected parked vehicle changed. Choose it again.".into());
        }
        let parent = inventory.rows.get(&car.guid).ok_or(LAYOUT)?;
        let base = saved_build_base(car)?;
        if parent.list != 1 || parent.item != base {
            return Err("The donor does not use the supported native base inventory item.".into());
        }
        if !car.record.plate_only_layout() {
            return Err("The donor includes additional record sections.".into());
        }
        if title.trim().is_empty() || title.trim() != title || title.chars().any(char::is_control) {
            return Err("Enter a local build name.".into());
        }

        let document = save.section_json(INV)?;
        let owners = document
            .pointer(INVENTORIES)
            .and_then(Value::as_array)
            .ok_or(LAYOUT)?;
        let owner = owners.first().ok_or(LAYOUT)?;
        let observed_ids: HashSet<_> = inventory
            .rows
            .values()
            .filter(|row| row.parent == car.guid)
            .map(|row| row.guid)
            .chain([car.guid])
            .collect();
        for sibling in owners.iter().skip(1) {
            for list in LISTS {
                if let Some(cols) = sibling.get(list)
                    && array(cols, GUID)?
                        .iter()
                        .filter_map(guid)
                        .any(|guid| observed_ids.contains(&guid))
                {
                    return Err("The donor has an identifier shared with another inventory.".into());
                }
            }
            if sibling.get(PARENTS).is_some()
                && array(sibling, PARENTS)?
                    .iter()
                    .filter_map(guid)
                    .any(|guid| observed_ids.contains(&guid))
            {
                return Err("Another inventory refers to the donor or its equipment.".into());
            }
        }
        let vehicle = owner.get(LISTS[1]).ok_or(LAYOUT)?;
        let main = owner.get(LISTS[0]).ok_or(LAYOUT)?;
        let preset = array(vehicle, CAR_COLS[16])?
            .get(parent.pos)
            .and_then(id)
            .ok_or(LAYOUT)?;
        if array(vehicle, QTY)?.get(parent.pos).and_then(Value::as_u64) != Some(1) {
            return Err("The donor vehicle quantity is unsupported.".into());
        }
        if preset != 0 {
            return Err(
                "This donor has a nonzero preset that the manual builder cannot recreate.".into(),
            );
        }
        let flags = array(main, FLAG)?;
        let quantities = array(main, QTY)?;
        let mut rows: Vec<_> = inventory
            .rows
            .values()
            .filter(|row| row.parent == car.guid)
            .collect();
        rows.sort_unstable_by_key(|row| row.pos);
        let mut children = Vec::new();
        let mut offsets = Vec::new();
        let mut equipped = Vec::new();
        let mut mounts = HashSet::new();
        for child in rows {
            let offset = child
                .guid
                .checked_sub(car.guid)
                .filter(|value| (1..32).contains(value))
                .ok_or("The donor has a child outside the supported identifier block.")?;
            if offsets
                .last()
                .is_some_and(|&previous| previous >= offset as usize)
            {
                return Err(
                    "The donor attachment order is unsupported for a reusable draft.".into(),
                );
            }
            if child.list != 0
                || quantities.get(child.pos).and_then(Value::as_u64) != Some(1)
                || fitted_label(car.name, child.item, child.slot).is_none()
                || !mounts.insert(child.slot)
                || inventory
                    .rows
                    .values()
                    .any(|nested| nested.parent == child.guid)
            {
                return Err("The donor has an unsupported, ambiguous or nested attachment.".into());
            }
            if flags
                .get(child.pos)
                .and_then(Value::as_bool)
                .ok_or(LAYOUT)?
            {
                equipped.push(children.len());
            }
            children.push((child.item, child.slot));
            offsets.push(offset as usize);
        }

        let parts = car.record.words();
        if parts.is_empty()
            || parts
                .iter()
                .any(|&part| part == 0 || is_fixed_plate_id(part))
            || parts.iter().collect::<HashSet<_>>().len() != parts.len()
        {
            return Err("The donor has an unsupported component word sequence.".into());
        }
        let recipe = Recipe {
            title: title.to_owned(),
            name: car.name.to_owned(),
            item: base,
            #[cfg(test)]
            listed: car.model,
            preset,
            parts,
            children,
            offsets,
            equipped,
            group: String::new(),
        };

        // Round-trip the normal record format before offering the recipe. Use
        // the donor's current plate and footer for this readback comparison only.
        let record = &car.record;
        let plate = record.raw[record.plate_at..record.plate_at + 8]
            .try_into()
            .map_err(|_| LAYOUT)?;
        let footer_at = record.raw.len().checked_sub(8).ok_or(LAYOUT)?;
        let existing_footer = word(&record.raw, footer_at).ok_or(LAYOUT)?;
        let generated = vehicle_record(car.model, &recipe, car.key, plate, existing_footer);
        let readback = Record::parse(0, &generated, car.model, car.name).ok_or(LAYOUT)?;
        if record.raw != readback.raw {
            return Err("The donor record contains fields this recipe cannot replay.".into());
        }
        Ok(recipe)
    }
}

fn saved_build_base(car: &Car) -> Result<u32, String> {
    static BASES: OnceLock<HashMap<u32, (u32, &str, u32)>> = OnceLock::new();
    let bases = BASES.get_or_init(|| {
        serde_json::from_str(include_str!("../assets/garage-model-bases.json"))
            .expect("native vehicle bases")
    });
    let spec = word(&car.record.raw, 16).ok_or(LAYOUT)?;
    let &(model, name, item) = bases.get(&spec).ok_or("Unknown native donor base.")?;
    if model != car.model
        || name != car.name
        || item == 0
        || game_hash(name) != model
        || game_hash(&format!("{name}_base_spec")) != spec
    {
        return Err("The donor has inconsistent native model identity.".into());
    }
    Ok(item)
}

pub(super) fn import(save: &Save, car: &Car, title: &str) -> Result<BuildDraft, String> {
    SavedBuildSource::selected(save, car).draft(save, car, title)
}

impl SavedBuildSource {
    fn draft(self, save: &Save, expected: &Car, title: &str) -> Result<BuildDraft, String> {
        let model =
            model(self.model).ok_or("This vehicle has no native Manual Special catalog.")?;
        let observed = self.recipe(save, expected, title)?;
        if model.base_item != observed.item || model.name != observed.name {
            return Err(
                "The donor and native build catalog use different vehicle identities.".into(),
            );
        }
        let wanted: HashSet<_> = observed.parts.iter().copied().collect();
        let native = model
            .configurations
            .iter()
            .min_by_key(|source| {
                let words: Vec<_> = source
                    .words
                    .iter()
                    .copied()
                    .filter(|&word| !is_fixed_plate_id(word))
                    .collect();
                let source_words: HashSet<_> = words.iter().copied().collect();
                let unsupported = wanted
                    .difference(&source_words)
                    .filter(|word| !natives().parts.contains_key(word))
                    .count();
                let missing = wanted.difference(&source_words).count();
                let extra = source_words.difference(&wanted).count();
                (
                    unsupported,
                    words != observed.parts,
                    missing,
                    extra,
                    source.spec,
                    source.config,
                )
            })
            .ok_or("The receiving model has no exact native starting configuration.")?;
        let mut draft = BuildDraft::from_native(model, native);
        draft.title = observed.title;
        draft.parts = observed.parts;
        draft.equipment = observed
            .children
            .iter()
            .enumerate()
            .map(|(index, &(item, _))| Attachment {
                offset: observed.offsets[index],
                item,
                equipped: observed.equipped.contains(&index),
            })
            .collect();
        let checked = draft.inspect()?;
        if checked.recipe.children != observed.children
            || checked.recipe.offsets != observed.offsets
            || checked.recipe.equipped != observed.equipped
            || checked.recipe.preset != observed.preset
        {
            return Err("The draft cannot recreate the donor's fitted inventory.".into());
        }
        Ok(draft)
    }
}
