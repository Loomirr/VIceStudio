//! Replace one owned parked vehicle, keeping every surviving inventory relationship.
use super::*;
use serde_json::value::RawValue;

struct Target {
    space: Space,
    rows: HashSet<u64>,
    builds: Vec<Build>,
    cargo: Option<Cargo>,
    unknown: Vec<String>,
}
struct Cargo {
    item: u32,
    roots: HashSet<u64>,
}

fn target(save: &Save, inv: &Inventory, car: &Car) -> Result<Target, String> {
    if !car.record.plate_only_layout() {
        return Err("This car’s extended record supports in-place edits. Replacing its full record is unverified.".into());
    }
    let row = inv.rows.get(&car.guid).ok_or(LAYOUT)?;
    if row.list != 1
        || inv.car_keys.get(row.pos) != Some(&car.key)
        || inv.keys.get(&car.key) != Some(&1)
    {
        return Err("The selected vehicle no longer has a unique record.".into());
    }
    let bay = inv.rows.get(&row.parent).ok_or(LAYOUT)?;
    let container = inv.rows.get(&bay.parent).ok_or(LAYOUT)?;
    let prop = inv.rows.get(&container.parent).ok_or(LAYOUT)?;
    let garage = shop()
        .properties
        .get(&prop.item)
        .ok_or("Replacement is available in standard owned garages.")?;
    if container.item != garage.container
        || container.slot != game_hash("slotid_garage_container")
        || bay.list != 0 || container.list != 0 || prop.list != 0
        || bay.slot != game_hash("slotid_garage")
        || prop.slot != game_hash("slotid_property")
        || !garage.writable_capacity(bay.item).is_some_and(|size| car.spot < size)
    {
        return Err("This garage storage layout is available for inspection only.".into());
    }
    let location = Space { property: prop.item, bay: bay.guid, bay_item: bay.item, index: car.spot };
    if !available_spaces(save, inv, Some(car.guid))?.spaces.contains(&location) {
        return Err("This parking space is reserved or its ownership could not be confirmed.".into());
    }
    let doc = save.section_json(INV)?;
    let owners = doc
        .pointer(INVENTORIES)
        .and_then(Value::as_array)
        .ok_or(LAYOUT)?;
    let vehicles = &owners[0][LISTS[1]];
    // A delivery reservation may reference a different site from the physical mount.
    // Never silently move that reservation during replacement.
    if array(vehicles, CAR_COLS[14])?.get(row.pos).and_then(id) != Some(prop.item)
        || array(vehicles, CAR_COLS[7])?.get(row.pos).and_then(id) != Some(row.slot)
    {
        return Err("This car has a separate parking reservation. Choose a car parked at its recorded spot.".into());
    }
    let serial = id(&array(vehicles, CAR_COLS[8])?[row.pos]).ok_or(LAYOUT)?;
    if save.section_bytes(TRACKING).is_some() {
        let mut tracked = HashSet::new();
        collect_numbers(&save.section_json(TRACKING)?, &mut tracked);
        if [car.key, serial]
            .iter()
            .any(|key| *key != 0 && tracked.contains(key))
        {
            return Err(
                "A game tracking record still refers to this vehicle. Choose another parked car."
                    .into(),
            );
        }
    }
    let mut rows = HashSet::from([car.guid]);
    let classifier = mounts::Classifier::new(car.model, car.name);
    let words = car.record.words();
    let mut cargo = None;
    let mut problems = Vec::new();
    for r in inv.rows.values().filter(|r| r.parent == car.guid) {
        if r.list != 0 || array(&owners[0][LISTS[0]], QTY)?[r.pos].as_u64() != Some(1) {
            return Err("A personal inventory item or stack is attached directly to this vehicle. Replacement is protected.".into());
        }
        if inv.parent_ids.contains(&r.guid) {
            if mounts::trunk(r.item, r.slot).is_none() || cargo.is_some() {
                return Err("This vehicle contains nested cargo outside a unique supported trunk. Replacement is protected.".into());
            }
            cargo = Some(Cargo {
                item: r.item,
                roots: inv
                    .rows
                    .values()
                    .filter(|c| c.parent == r.guid)
                    .map(|c| c.guid)
                    .collect(),
            });
        }
        if classifier.classify(r.item, r.slot, &words).is_none()
            && !recipe_has_mount(car.model, r.item, r.slot)
        {
            problems.push(format!("{:08X} / {:08X}", r.item, r.slot));
        }
        rows.insert(r.guid);
    }
    problems.sort();
    let mut touched = rows.clone();
    if let Some(cargo) = &cargo {
        let trunks = inv
            .rows
            .values()
            .filter(|r| r.parent == car.guid && r.slot == game_hash("slotid_trunk"))
            .count();
        if trunks != 1 {
            return Err(
                "More than one trunk occupies the cargo mount. Replacement is protected.".into(),
            );
        }
        let mut pending: Vec<_> = cargo.roots.iter().copied().collect();
        while let Some(guid) = pending.pop() {
            if !touched.insert(guid) || inv.rows[&guid].list == 1 {
                return Err("The trunk contains a nested vehicle or an ambiguous cargo link. Replacement is protected.".into());
            }
            pending.extend(
                inv.rows
                    .values()
                    .filter(|r| r.parent == guid)
                    .map(|r| r.guid),
            );
        }
    }
    for owner in owners.iter().skip(1) {
        for list in LISTS {
            if let Some(cols) = owner.get(list)
                && array(cols, GUID)?
                    .iter()
                    .filter_map(guid)
                    .any(|g| touched.contains(&g))
            {
                return Err("An identifier is shared with another inventory.".into());
            }
        }
        if owner.get(PARENTS).is_some()
            && array(owner, PARENTS)?
                .iter()
                .filter_map(guid)
                .any(|g| touched.contains(&g))
        {
            return Err("Another inventory refers to this vehicle or its equipment.".into());
        }
    }
    let builds = selectable_builds()
        .into_iter()
        .filter(|b| {
            cargo.as_ref().is_none_or(|c| {
                b.accepts_cargo(c.item)
            })
        })
        .collect();
    Ok(Target {
        space: Space {
            property: prop.item,
            bay: bay.guid,
            bay_item: bay.item,
            index: car.spot,
        },
        rows,
        builds,
        cargo,
        unknown: problems,
    })
}

fn update_inventory(
    save: &mut Save,
    inv: &Inventory,
    drop: &HashSet<u64>,
    moved: &HashMap<u64, u64>,
) -> Result<(), String> {
    let doc = save.section_json(INV)?;
    let root = format!("{INVENTORIES}/0");
    let owner = doc.pointer(&root).ok_or(LAYOUT)?;
    let used: HashSet<_> = inv
        .rows
        .values()
        .filter(|r| !drop.contains(&r.guid))
        .map(|r| *moved.get(&r.guid).unwrap_or(&r.parent))
        .collect();
    let mut parent_ids: Vec<_> = inv
        .parent_ids
        .iter()
        .copied()
        .filter(|g| used.contains(g))
        .collect();
    let mut extra: Vec<_> = used
        .iter()
        .filter(|g| !inv.parent_ids.contains(g))
        .copied()
        .collect();
    extra.sort_unstable();
    parent_ids.extend(&extra);
    let parents: HashMap<_, _> = parent_ids
        .iter()
        .copied()
        .enumerate()
        .map(|(i, g)| (g, i))
        .collect();
    let mut remap = HashMap::new();
    let mut edits = Vec::new();
    for (li, list) in LISTS.iter().enumerate() {
        let guids = array(&owner[*list], GUID)?;
        let keep: Vec<_> = guids
            .iter()
            .enumerate()
            .filter_map(|(i, v)| guid(v).filter(|g| !drop.contains(g)).map(|g| (i, g)))
            .collect();
        for (new, (old, _)) in keep.iter().enumerate() {
            remap.insert((old << 4) | (li + 1), (new << 4) | (li + 1));
        }
        let columns = owner[*list].as_object().ok_or(LAYOUT)?;
        for (key, col) in columns {
            let old = array(&owner[*list], key)?;
            let next: Vec<_> = keep
                .iter()
                .map(|&(i, g)| {
                    if key == PARENT {
                        json!(parents[moved.get(&g).unwrap_or(&inv.rows[&g].parent)])
                    } else {
                        old[i].clone()
                    }
                })
                .collect();
            if next.as_slice() != old {
                let suffix = if col.is_array() { "" } else { "/$data" };
                edits.push((format!("{root}/{list}/{key}{suffix}"), Value::Array(next)));
            }
        }
    }
    if inv.parent_ids != parent_ids {
        let mut kept: Vec<_> = array(owner, PARENTS)?
            .iter()
            .filter(|v| guid(v).is_some_and(|g| used.contains(&g)))
            .cloned()
            .collect();
        kept.extend(extra.iter().map(|g| json!(*g as i64)));
        edits.push((format!("{root}/{PARENTS}/$data"), Value::Array(kept)));
    }
    let registry: Vec<_> = array(owner, ITEMS)?
        .iter()
        .filter_map(|v| remap.get(&(v.as_u64()? as usize)).map(|n| json!(n)))
        .collect();
    edits.push((format!("{root}/{ITEMS}/$data"), Value::Array(registry)));
    let ops: Vec<_> = edits.iter().map(|(k, v)| (k.as_str(), v.clone())).collect();
    save.patch_section(INV, &ops)
}

fn remove_record(save: &mut Save, car: &Car) -> Result<(), String> {
    // Splice only this token and a separating comma. Sibling record spelling,
    // unknown fields, order, and even whitespace are retained.
    let body = save.section_bytes(VEH).ok_or(LAYOUT)?;
    let mut token: &RawValue = serde_json::from_slice(body).map_err(|_| LAYOUT)?;
    for key in RECORDS.split('/').skip(1) {
        let obj: HashMap<&str, &RawValue> =
            serde_json::from_str(token.get()).map_err(|_| LAYOUT)?;
        token = *obj.get(key).ok_or(LAYOUT)?;
    }
    let records: Vec<&RawValue> = serde_json::from_str(token.get()).map_err(|_| LAYOUT)?;
    let at = car.record.index;
    let selected = records.get(at).ok_or(LAYOUT)?;
    let value: Value = serde_json::from_str(selected.get()).map_err(|_| LAYOUT)?;
    if id(&value[REC_ID]) != Some(car.key) {
        return Err(LAYOUT.into());
    }
    let start = |v: &&RawValue| v.get().as_ptr() as usize - body.as_ptr() as usize;
    let selected_start = start(selected);
    let (first, last) = if let Some(next) = records.get(at + 1) {
        (selected_start, start(next))
    } else if at > 0 {
        (
            start(&records[at - 1]) + records[at - 1].get().len(),
            selected_start + selected.get().len(),
        )
    } else {
        (selected_start, selected_start + selected.get().len())
    };
    let mut out = body.to_vec();
    out.drain(first..last);
    save.replace_section(VEH, out)
}

#[cfg(test)]
fn replace(
    save: &mut Save,
    revision: u64,
    expected: &Car,
    build: Build,
    plate: &str,
) -> Result<u64, String> {
    let cargo = match build {
        Build::Stock(model) => Some(legacy_stock_cargo(model)),
        Build::NativeStock(_) => Some(CargoChoice::None),
        _ => None,
    };
    replace_with_confirmation(save, revision, expected, build, plate, false, cargo)
}

#[cfg(test)]
pub(in crate::garage) fn replace_sample(save: &mut Save, title: &str) -> u64 {
    let build = all_builds()
        .into_iter()
        .find(|b| b.label() == title)
        .unwrap();
    let (inv, cars) = garage(save).unwrap();
    let car = cars
        .iter()
        .find(|car| {
            target(save, &inv, car).is_ok_and(|t| t.builds.contains(&build) && t.cargo.is_none())
        })
        .unwrap();
    let cargo = match build {
        Build::Stock(model) => Some(legacy_stock_cargo(model)),
        _ => None,
    };
    replace_with_confirmation(save, save.revision(), car, build, "VIC 610", true, cargo).unwrap()
}

#[cfg(any(test, feature = "ui-capture"))]
fn replace_with_confirmation(
    save: &mut Save, revision: u64, expected: &Car, build: Build, plate: &str,
    remove_unidentified: bool, cargo: Option<CargoChoice>,
) -> Result<u64, String> {
    let inv = Inventory::parse(save)?;
    let destination = target(save, &inv, expected)?.space;
    replace_at_destination(save, Some(destination), revision, expected, build, plate, remove_unidentified, cargo)
}

fn replace_at_destination(
    save: &mut Save,
    destination: Option<Space>,
    revision: u64,
    expected: &Car,
    build: Build,
    plate: &str,
    remove_unidentified: bool,
    cargo: Option<CargoChoice>,
) -> Result<u64, String> {
    if save.revision() != revision {
        return Err("This preview belongs to an older draft. Select the vehicle again.".into());
    }
    let (inv, cars) = garage(save)?;
    let car = cars
        .iter()
        .find(|c| {
            c.guid == expected.guid
                && c.key == expected.key
                && c.model == expected.model
                && c.record.raw == expected.record.raw
        })
        .ok_or("The selected vehicle changed after the preview.")?;
    let target = target(save, &inv, car)?;
    if destination != Some(target.space) {
        return Err("Confirm the current garage and parking spot before replacing this car.".into());
    }
    if !target.unknown.is_empty() && !remove_unidentified {
        return Err(format!(
            "{} attached item(s) have no verified vehicle mount. Review them before replacing.",
            target.unknown.len()
        ));
    }
    if !target.builds.contains(&build) {
        return Err("This replacement is unavailable for this slot.".into());
    }
    if let Some(required) = &target.cargo {
        let recipe = build.recipe_for_cargo(cargo)?;
        let mount = (required.item, game_hash("slotid_trunk"));
        if recipe.children.iter().filter(|&&child| child == mount).count() != 1 {
            return Err("Choose the matching trunk for the existing cargo.".into());
        }
    }
    let mut staged = save.clone();
    let temporarily_parked = target
        .cargo
        .as_ref()
        .map(|c| c.roots.iter().map(|&g| (g, target.space.bay)).collect())
        .unwrap_or_default();
    update_inventory(&mut staged, &inv, &target.rows, &temporarily_parked)?;
    remove_record(&mut staged, car)?;
    let new_guid = create_build_with_cargo(&mut staged, target.space, build, plate, cargo)?;
    let mut moved = HashMap::new();
    if let Some(c) = &target.cargo {
        let intermediate = Inventory::parse(&staged)?;
        let mut trunks = intermediate
            .rows
            .values()
            .filter(|r| r.parent == new_guid && r.slot == game_hash("slotid_trunk"));
        let trunk = trunks
            .next()
            .filter(|r| r.list == 0 && r.item == c.item)
            .ok_or("Replacement trunk did not match the original.")?;
        if trunks.next().is_some() {
            return Err("Replacement has ambiguous trunk storage.".into());
        }
        moved.extend(c.roots.iter().map(|&g| (g, trunk.guid)));
        update_inventory(&mut staged, &intermediate, &HashSet::new(), &moved)?;
    }
    let (after, parked) = garage(&staged)?;
    if !inv
        .rows
        .values()
        .filter(|r| !target.rows.contains(&r.guid))
        .all(|r| {
            after.rows.get(&r.guid).is_some_and(|n| {
                (n.parent, n.slot, n.item, n.list)
                    == (
                        *moved.get(&r.guid).unwrap_or(&r.parent),
                        r.slot,
                        r.item,
                        r.list,
                    )
            })
        })
        || !cars.iter().filter(|c| c.guid != car.guid).all(|c| {
            parked
                .iter()
                .any(|n| n.guid == c.guid && n.key == c.key && n.record.raw == c.record.raw)
        })
        || parked.len() != cars.len()
    {
        return Err("A surviving vehicle or inventory link changed. Replacement discarded.".into());
    }
    // Replacing a heavily modified car can produce a shorter payload. Keep
    // the slot's preallocated NUL padding, as the reference writer does.
    let original_size = save.bytes().len();
    let mut finished = staged.bytes();
    if finished.len() < original_size {
        finished.resize(original_size, 0);
        staged = Save::load(&finished)?;
    }
    *save = staged;
    Ok(new_guid)
}

#[derive(Default)]
pub(in crate::garage) struct ReplacePanel {
    snapshot: Option<(u64, u64)>,
    target: Option<Result<Target, String>>,
    selection: Option<Build>,
    cargo: Option<CargoChoice>,
    remove_unidentified: bool,
    confirmed_space: bool,
    search: String,
    category: Option<&'static str>,
    plate: String,
    message: String,
}
impl ReplacePanel {
    pub(in crate::garage) fn show(
        &mut self,
        ui: &mut egui::Ui,
        save: &mut Save,
        car: &Car,
    ) -> Option<u64> {
        let snapshot = (save.revision(), car.guid);
        if self.snapshot != Some(snapshot) {
            self.snapshot = Some(snapshot);
            self.confirmed_space = false;
            self.target = Some(Inventory::parse(save).and_then(|inv| target(save, &inv, car)));
            self.selection = None;
            self.cargo = None;
            self.remove_unidentified = false;
            self.search.clear();
            self.category = None;
            self.message.clear();
            self.plate = car.record.plate();
            if plate_code(&self.plate).is_err() {
                self.plate = "VC1 001".into();
            }
        }
        let target = match self.target.as_ref()? {
            Ok(t) => t,
            Err(e) => {
                ui.label(e);
                return None;
            }
        };
        ui.heading("Replace parked vehicle");
        ui.label(format!(
            "{}  ·  {}  ·  spot {}",
            car.title,
            shop().properties[&target.space.property].title,
            target.space.index + 1
        ));
        ui.weak(format!("The replacement takes this space. Its own parts replace the selected car’s parts and {} attached items. Undo restores the previous draft.",target.rows.len()-1));
        if let Some(c) = &target.cargo {
            ui.label(format!(
                "{} direct cargo entries and their contents will move to a matching trunk.",
                c.roots.len()
            ));
        }
        if target.builds.is_empty() {
            ui.label(if target.cargo.is_some() {
                "No eligible replacement has the matching trunk for this cargo."
            } else {
                "No discovered, unowned replacement builds are available."
            });
            return None;
        }
        if !target.unknown.is_empty() {
            ui.collapsing(
                format!("{} unidentified direct attachments", target.unknown.len()),
                |ui| {
                    for entry in &target.unknown {
                        ui.monospace(entry);
                    }
                },
            );
            ui.checkbox(
                &mut self.remove_unidentified,
                "Remove these attachments with this vehicle",
            );
        }
        let previous = self.selection;
        build_picker(
            ui,
            "garage-replace-build",
            &target.builds,
            &mut self.search,
            &mut self.category,
            &mut self.selection,
        );
        if self.selection != previous {
            self.message.clear();
            self.cargo = None;
        }
        if let Some(build) = self.selection {
            let mut confirm = false;
            crate::studio_ui::surface(13).show(ui, |ui| {
                ui.set_min_width(ui.available_width());
                ui.weak("Replacement preview");
                ui.heading(build.picker_label());
                ui.label(format!("Replaces {} · {}", car.title, build.group()));
                if build.group() != "Stock models" {
                    ui.weak("Confirm this build’s appearance and persistence in story mode.");
                }
                let size = egui::vec2(144., 75.);
                if !catalog::item_art(ui, "Vehicles", &format!("{:08x}", build.model()), "", size) {
                    catalog::glyph_preview(ui, "Vehicles", size);
                }
                ui.horizontal_wrapped(|ui| {
                    ui.label("New plate");
                    if ui.add(
                        egui::TextEdit::singleline(&mut self.plate)
                            .desired_width(100.0)
                            .char_limit(12),
                    ).changed() { self.message.clear(); }
                });
                let valid = match plate_code(&self.plate) {
                    Ok(code) => {
                        ui.weak(format!(
                            "Stored plate  [{}]",
                            String::from_utf8_lossy(&code)
                        ));
                        true
                    }
                    Err(e) => {
                        ui.label(e);
                        false
                    }
                };
                if build.has_cargo_picker() {
                    if cargo_picker(ui, &mut self.cargo, target.cargo.as_ref().map(|c| c.item)) {
                        self.message.clear();
                    }
                }
                let cargo_ready = !build.has_cargo_picker() || self.cargo.is_some();
                ui.checkbox(&mut self.confirmed_space, format!(
                    "Replace {} in {} · spot {}", car.title,
                    shop().properties[&target.space.property].title, target.space.index + 1
                ));
                confirm = ui
                    .add_enabled(
                        self.confirmed_space && valid && cargo_ready && (target.unknown.is_empty() || self.remove_unidentified),
                        crate::studio_ui::primary("Replace in draft"),
                    )
                    .clicked();
            });
            if confirm {
                match replace_at_destination(
                    save,
                    self.confirmed_space.then_some(target.space),
                    snapshot.0,
                    car,
                    build,
                    &self.plate,
                    self.remove_unidentified,
                    self.cargo,
                ) {
                    Ok(id) => return Some(id),
                    Err(e) => self.message = e,
                }
            }
        }
        if !self.message.is_empty() {
            ui.label(&self.message);
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn sample() -> Save {
        Save::load(include_bytes!("../fixtures/garage-full.jsav")).unwrap()
    }
    #[test]
    fn full_garage_specials_and_stock_replace_only_the_selected_car() {
        let builds = (0..6).map(Build::Special).chain([Build::Stock(0xc189e231)]);
        let expected = &build_digests().replacement;
        assert_eq!(expected.len(), builds.clone().count());
        for (build, digest) in builds.zip(expected) {
            let mut save = sample();
            let original = save.clone();
            let (before, cars) = garage(&save).unwrap();
            assert_eq!(cars.len(), 3);
            assert!(choices(&save, &before).unwrap().spaces.is_empty());
            let old = &cars[0];
            let revision = save.revision();
            let guid = replace(&mut save, revision, old, build, "VC1 001").unwrap();
            digest.assert_save(&save, build.label());
            let (after, updated) = garage(&Save::load(&save.bytes()).unwrap()).unwrap();
            let new = updated.iter().find(|car| car.guid == guid).unwrap();
            assert_eq!(new.model, build.model());
            assert_eq!(new.record.plate(), "VC1  001");
            assert_eq!(
                (new.spot, after.rows[&new.guid].parent),
                (old.spot, before.rows[&old.guid].parent)
            );
            assert!(
                build
                    .recipe()
                    .parts
                    .iter()
                    .copied()
                    .filter(|&word| !is_fixed_plate_id(word))
                    .eq(new.record.words()),
                "{}",
                build.label()
            );
            assert_eq!(updated.len(), cars.len());
            assert!(cars[1..].iter().all(|sibling| {
                updated
                    .iter()
                    .any(|car| car.guid == sibling.guid && car.record.raw == sibling.record.raw)
            }));
            assert!(
                original
                    .section_bodies()
                    .all(|(id, content)| matches!(id, INV | VEH)
                        || save.section_bytes(id) == Some(content))
            );
            assert!(save.byte_len() >= original.byte_len());
        }
    }
    #[test]
    fn protected_cargo_active_references_stale_preview_and_duplicate_plate_are_atomic() {
        let mut s = sample();
        let original = s.bytes().to_vec();
        let (inv, cars) = garage(&s).unwrap();
        let old = &cars[0];
        let revision = s.revision();
        assert!(replace(&mut s, revision + 1, old, Build::Special(0), "VC1 001").is_err());
        assert!(
            replace(
                &mut s,
                revision,
                old,
                Build::Special(0),
                &cars[1].record.plate()
            )
            .is_err()
        );
        assert_eq!(s.bytes(), original);
        let mut unknown = s.clone();
        inv.add_part(
            &mut unknown,
            old.guid,
            game_hash("unmapped_slot"),
            game_hash("private_inventory_item"),
        )
        .unwrap();
        let baseline = unknown.bytes();
        let rev = unknown.revision();
        assert!(
            replace(&mut unknown, rev, old, Build::Special(0), "VC1 001")
                .unwrap_err()
                .contains("no verified vehicle mount")
        );
        assert_eq!(unknown.bytes(), baseline);
        let old = &cars[2];
        let child = inv
            .rows
            .values()
            .find(|r| r.parent == old.guid && r.slot != game_hash("slotid_trunk"))
            .unwrap();
        inv.add_part(
            &mut s,
            child.guid,
            game_hash("fixture_cargo_slot"),
            game_hash("fixture_cargo_item"),
        )
        .unwrap();
        let snapshot = s.bytes().to_vec();
        let rev = s.revision();
        let failure = replace(&mut s, rev, old, Build::Special(0), "VC1 001").unwrap_err();
        assert!(failure.contains("cargo"), "{failure}");
        assert_eq!(s.bytes(), snapshot);
        // This small fixture lacks a tracking section. Reuse its discovery
        // section entry as a synthetic tracking section for this rejection.
        let mut bytes = sample().bytes();
        let count = word(&bytes, 8).unwrap() as usize + word(&bytes, 12).unwrap() as usize;
        let entry = (0..count)
            .map(|n| 16 + 20 * n)
            .find(|&i| word(&bytes, i) == Some(DISCOVERY))
            .unwrap();
        bytes[entry..entry + 4].copy_from_slice(&TRACKING.to_le_bytes());
        let mut s = Save::load(&bytes).unwrap();
        let (_, cars) = garage(&s).unwrap();
        let old = &cars[0];
        s.replace_section(
            TRACKING,
            serde_json::to_vec(&json!({"vehicle":old.key})).unwrap(),
        )
        .unwrap();
        let snapshot = s.bytes().to_vec();
        let rev = s.revision();
        assert!(
            replace(&mut s, rev, old, Build::Special(0), "VC1 001")
                .unwrap_err()
                .contains("tracking")
        );
        assert_eq!(s.bytes(), snapshot);
    }
    #[test]
    fn trunk_cargo_keeps_identity_nested_contents_and_fields_or_refuses_an_incompatible_build() {
        let mut s = sample();
        let (inv, cars) = garage(&s).unwrap();
        let old = &cars[0];
        let other = cars[1].clone();
        let slot = game_hash("slotid_trunk");
        let trunk_item = game_hash("vehicle_trunk_storage_2");
        inv.add_part(&mut s, old.guid, slot, trunk_item).unwrap();
        let inv = Inventory::parse(&s).unwrap();
        let trunk = inv
            .rows
            .values()
            .find(|r| r.parent == old.guid && r.slot == slot)
            .unwrap()
            .guid;
        let stored = inv.free_guid().unwrap();
        inv.add_part(
            &mut s,
            trunk,
            game_hash("slotid_trunk_slot_1"),
            game_hash("test_personal_bag"),
        )
        .unwrap();
        let inv = Inventory::parse(&s).unwrap();
        let child = inv.free_guid().unwrap();
        inv.add_part(
            &mut s,
            stored,
            game_hash("test_inner"),
            game_hash("test_keepsake"),
        )
        .unwrap();
        let original = s.bytes();
        let rev = s.revision();
        assert!(replace(&mut s, rev, old, Build::Special(0), "VC1 001").is_err());
        assert_eq!(s.bytes(), original);
        let build = Build::Stock(game_hash("elegy"));
        let mut stock = s.clone();
        assert!(replace_with_confirmation(
            &mut stock, rev, old, build, "VC1 001", false, Some(CargoChoice::None)
        ).is_err());
        assert_eq!(stock.bytes(), original);
        let new = replace_with_confirmation(
            &mut stock, rev, old, build, "VC1 001", false, Some(CargoChoice::Capacity(2))
        ).unwrap();
        let restored = Save::load(&stock.bytes()).unwrap();
        let (stock_inv, stock_cars) = garage(&restored).unwrap();
        assert!(stock_cars.iter().any(|c| c.guid == new && c.model == build.model()));
        let stock_trunk = stock_inv.rows.values()
            .find(|r| r.parent == new && r.item == trunk_item && r.slot == slot)
            .unwrap();
        assert_eq!(stock_inv.rows[&stored].parent, stock_trunk.guid);
        assert_eq!(stock_inv.rows[&child].parent, stored);
        let mut duplicate = s.clone();
        Inventory::parse(&duplicate)
            .unwrap()
            .add_part(&mut duplicate, old.guid, slot, trunk_item)
            .unwrap();
        let duplicate_bytes = duplicate.bytes();
        let duplicate_rev = duplicate.revision();
        assert!(
            replace(
                &mut duplicate,
                duplicate_rev,
                old,
                Build::Special(2),
                "VC1 001"
            )
            .unwrap_err()
            .contains("More than one trunk")
        );
        assert_eq!(duplicate.bytes(), duplicate_bytes);
        let car = replace(&mut s, rev, old, Build::Special(2), "VC1 001").unwrap();
        let (after, parked) = garage(&s).unwrap();
        let dest = after
            .rows
            .values()
            .find(|r| r.parent == car && r.slot == slot && r.item == trunk_item)
            .unwrap();
        assert_eq!(after.rows[&stored].parent, dest.guid);
        assert_eq!(after.rows[&stored].item, game_hash("test_personal_bag"));
        assert_eq!(after.rows[&child].parent, stored);
        assert_eq!(after.rows[&child].item, game_hash("test_keepsake"));
        assert_eq!(
            parked
                .iter()
                .find(|c| c.guid == other.guid)
                .unwrap()
                .record
                .raw,
            other.record.raw
        );
        let restored = Save::load(&s.bytes()).unwrap();
        assert_eq!(
            Inventory::parse(&restored).unwrap().rows[&stored].parent,
            dest.guid
        );
    }

    #[test]
    fn replacement_picker_filters_builds_and_clears_a_hidden_choice() {
        let mut save = sample();
        let car = garage(&save).unwrap().1.remove(0);
        let mut panel = ReplacePanel::default();
        let ctx = egui::Context::default();
        let mut draw = |panel: &mut ReplacePanel| {
            let out = ctx.run(Default::default(), |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    assert!(panel.show(ui, &mut save, &car).is_none());
                });
            });
            out.shapes
                .iter()
                .filter_map(|s| match &s.shape {
                    egui::epaint::Shape::Text(t) => Some(t.galley.text().to_owned()),
                    _ => None,
                })
                .collect::<Vec<_>>()
        };
        draw(&mut panel);
        panel.search = "tEmPesTa".into();
        panel.selection = Some(Build::Special(2));
        draw(&mut panel);
        assert_eq!(panel.selection, Some(Build::Special(2)));
        panel.search = "no such car".into();
        let labels = draw(&mut panel);
        assert!(panel.selection.is_none());
        assert!(labels.iter().any(|s| s.contains("No matching builds")));
    }
}

#[cfg(test)]
mod location_tests {
    use super::*;

    #[test]
    fn every_regular_destination_round_trips_and_rechecks_bay_identity() {
        let sample = Save::load(include_bytes!("../fixtures/garage-story.jsav")).unwrap();
        let original = Inventory::parse(&sample).unwrap();
        let room = choices(&sample, &original).unwrap().spaces[0];
        let bay = &original.rows[&room.bay];
        let container = &original.rows[&bay.parent];
        let prop = &original.rows[&container.parent];
        let path = |pos: usize| format!("{INVENTORIES}/0/{}/{ITEM}/$data/{pos}", LISTS[0]);
        let mut tested = 0;
        for (&key, garage_info) in &shop().properties {
            if garage_info.ambient_twin { continue; }
            for name in ["garage_01", "garage_02"] {
                let item = game_hash(name);
                let Some(width) = garage_info.writable_capacity(item) else { continue };
                let mut base = sample.clone();
                // Move any existing fixture reservation out of this synthetic destination.
                for row in original.rows.values().filter(|r| r.list == 0 && r.parent == prop.parent && r.guid != prop.guid && r.item == key) {
                    base.patch_section(INV, &[(&path(row.pos), json!(12345))]).unwrap();
                }
                let doc = sample.section_json(INV).unwrap();
                let vehicles = doc.pointer(&format!("{INVENTORIES}/0/{}", LISTS[1])).unwrap();
                for row in original.rows.values().filter(|r| r.list == 1) {
                    if id(&array(vehicles, CAR_COLS[14]).unwrap()[row.pos]) == Some(key) {
                        let reference = format!("{INVENTORIES}/0/{}/{}/$data/{}", LISTS[1], CAR_COLS[14], row.pos);
                        base.patch_section(INV, &[(&reference, json!(12345))]).unwrap();
                    }
                }
                base.patch_section(INV, &[
                    (&path(prop.pos), json!(key as i32)),
                    (&path(container.pos), json!(garage_info.container as i32)),
                    (&path(bay.pos), json!(item as i32)),
                ]).unwrap();
                let (inv, prior) = garage(&base).unwrap();
                let positions = choices(&base, &inv).unwrap().spaces;
                assert_eq!(positions.len(), width, "{}", garage_info.title);
                for space in positions {
                    let mut draft = base.clone();
                    assert_eq!(space.property, key);
                    assert_eq!(space.bay_item, item);
                    let mut stale = space;
                    stale.bay_item = game_hash(if width == 1 { "garage_02" } else { "garage_01" });
                    assert!(create(&mut draft, stale, 0x08852855, "VC1 001").is_err());
                    assert_eq!(draft.bytes(), base.bytes());
                    let first = create(&mut draft, space, 0x08852855, "VC1 001").unwrap();
                    let mut reopened = Save::load(&draft.bytes()).unwrap();
                    let (inv, cars) = garage(&reopened).unwrap();
                    assert!(!choices(&reopened, &inv).unwrap().spaces.contains(&space));
                    let car = cars.iter().find(|c| c.guid == first).unwrap();
                    let revision = reopened.revision();
                    let before = reopened.bytes();
                    for invalid in [None, Some(stale)] {
                        assert!(replace_at_destination(&mut reopened, invalid, revision, car,
                            Build::Special(0), "VC1 002", false, None).is_err());
                        assert_eq!(reopened.bytes(), before);
                    }
                    let next = replace_at_destination(&mut reopened, Some(space), revision, car,
                        Build::Special(0), "VC1 002", false, None)
                        .unwrap_or_else(|e| panic!("{}: {e}", garage_info.title));
                    let final_copy = Save::load(&reopened.bytes()).unwrap();
                    let (after, cars) = garage(&final_copy).unwrap();
                    let replacement = cars.iter().find(|c| c.guid == next).unwrap();
                    assert_eq!(replacement.record.plate(), "VC1  002");
                    assert_eq!((after.rows[&next].parent, replacement.spot), (space.bay, space.index));
                    assert_eq!(cars.len(), prior.len() + 1);
                    for other in &prior {
                        assert!(cars.iter().any(|c| c.guid == other.guid && c.record.raw == other.record.raw));
                    }
                    tested += 1;
                }
            }
        }
        assert_eq!(tested, 33);
    }
}

#[cfg(test)]
mod ambient_tests {
use super::*;
// Append these tests inside garage_replace.rs's existing tests module.
const AMBIENT_PROPERTIES: [u32; 2] = [0x3a65_e599, 0x8239_8b06];

fn ambient_fixture(property: u32) -> (Save, Space, [u64; 5]) {
    let mut save = Save::load(include_bytes!("../fixtures/garage-story.jsav")).unwrap();
    let garage = &shop().properties[&property];
    assert!(garage.ambient_twin);
    let container_item = garage.container;
    let bay_item = game_hash("garage_01");
    let inv = Inventory::parse(&save).unwrap();
    let storage = inv
        .rows
        .values()
        .find(|row| row.list == 0 && row.item == game_hash("property_storage"))
        .unwrap()
        .guid;
    assert!(
        !inv.rows
            .values()
            .any(|row| row.parent == storage && row.item == property)
    );

    let append = |save: &mut Save, parent: u64, slot: &str, item: u32| {
        let inv = Inventory::parse(save).unwrap();
        let guid = inv.free_guid().unwrap();
        inv.add_part(save, parent, game_hash(slot), item).unwrap();
        guid
    };
    let property_row = append(&mut save, storage, "slotid_property", property);
    let regular = append(
        &mut save,
        property_row,
        "slotid_garage_container",
        container_item,
    );
    let bay = append(&mut save, regular, "slotid_garage", bay_item);
    let ambient = append(
        &mut save,
        property_row,
        "slotid_garage_container_ambient",
        container_item,
    );
    let ambient_room = append(&mut save, ambient, "slotid_garage", bay_item);
    let space = Space {
        property,
        bay,
        bay_item,
        index: 0,
    };
    (
        save,
        space,
        [property_row, regular, bay, ambient, ambient_room],
    )
}

fn assert_twin_rows(before: &Inventory, after: &Inventory, twin: [u64; 5]) {
    for guid in twin {
        let before = &before.rows[&guid];
        let after = &after.rows[&guid];
        assert_eq!(
            (after.item, after.slot, after.parent, after.list),
            (before.item, before.slot, before.parent, before.list),
        );
    }
    assert!(!after.rows.values().any(|row| row.parent == twin[4]));
}

#[test]
fn ambient_twin_garages_add_and_replace_only_in_the_ordinary_bay() {
    for property in AMBIENT_PROPERTIES {
        let (mut save, space, twin) = ambient_fixture(property);
        let baseline = save.clone();
        let (before, untouched) = garage(&save).unwrap();
        let spaces: Vec<_> = choices(&save, &before)
            .unwrap()
            .spaces
            .into_iter()
            .filter(|row| row.property == property)
            .collect();
        assert!(spaces.as_slice() == [space]);

        let build = Build::Stock(game_hash("elegy"));
        let added = create_build(&mut save, space, build, "AMB 001").unwrap();
        save = Save::load(&save.bytes()).unwrap();
        let (parked, cars) = garage(&save).unwrap();
        assert_twin_rows(&before, &parked, twin);
        assert_eq!(cars.len(), untouched.len() + 1);
        let old = cars.iter().find(|car| car.guid == added).unwrap();
        assert_eq!(old.model, build.model());
        assert_eq!(old.spot, space.index);
        assert_eq!(old.record.plate(), "AMB  001");
        assert_eq!(parked.rows[&added].parent, space.bay);
        assert!(
            choices(&save, &parked)
                .unwrap()
                .spaces
                .iter()
                .all(|row| row.property != property)
        );

        let build = Build::Stock(0xc189_e231);
        let revision = save.revision();
        let replacement = replace(&mut save, revision, old, build, "AMB 002").unwrap();
        let reopened = Save::load(&save.bytes()).unwrap();
        let (after, cars) = garage(&reopened).unwrap();
        assert_twin_rows(&before, &after, twin);
        assert!(
            !cars
                .iter()
                .any(|car| car.guid == added && car.record.raw == old.record.raw)
        );
        let new = cars.iter().find(|car| car.guid == replacement).unwrap();
        assert_eq!(new.model, build.model());
        assert_eq!(new.spot, space.index);
        assert_eq!(new.record.plate(), "AMB  002");
        assert_eq!(after.rows[&replacement].parent, space.bay);
        assert_eq!(cars.len(), untouched.len() + 1);
        assert!(untouched.iter().all(|original| cars.iter().any(|saved| {
            saved.guid == original.guid && saved.record.raw == original.record.raw
        })));
        for (section, bytes) in baseline
            .section_bodies()
            .filter(|(id, _)| !matches!(*id, INV | VEH))
        {
            assert_eq!(reopened.section_bytes(section), Some(bytes));
        }
    }
}

#[test]
fn malformed_ambient_twins_block_add_and_replace_without_changes() {
    for property in AMBIENT_PROPERTIES {
        let (valid, space, twin) = ambient_fixture(property);
        let mut occupied = valid.clone();
        let build = Build::Stock(game_hash("elegy"));
        let added = create_build(&mut occupied, space, build, "AMB 001").unwrap();

        for case in 0..5 {
            let break_twin = |save: &mut Save| {
                let inv = Inventory::parse(save).unwrap();
                if case == 3 {
                    inv.add_part(save, twin[3], game_hash("slotid_garage"), space.bay_item)
                        .unwrap();
                } else {
                    let (row, field, value) = match case {
                        0 => (twin[3], SLOT, game_hash("slotid_property")),
                        1 => (twin[3], ITEM, 12345),
                        2 => (twin[4], ITEM, game_hash("garage_02")),
                        4 => (
                            twin[4],
                            PARENT,
                            inv.parent_ids
                                .iter()
                                .position(|&guid| guid == twin[0])
                                .unwrap() as u32,
                        ),
                        _ => unreachable!(),
                    };
                    let path = format!(
                        "{INVENTORIES}/0/{}/{field}/$data/{}",
                        LISTS[0], inv.rows[&row].pos,
                    );
                    save.patch_section(INV, &[(&path, json!(value))]).unwrap();
                }
            };

            let mut empty = valid.clone();
            break_twin(&mut empty);
            // A broken parent can invalidate the whole inventory before enumeration.
            if let Ok(inv) = Inventory::parse(&empty) {
                assert!(choices(&empty, &inv).unwrap().spaces.iter().all(|row| row.property != property));
            }
            let before = empty.bytes();
            assert!(create_build(&mut empty, space, build, "AMB 003").is_err());
            assert_eq!(empty.bytes(), before);

            let mut parked = occupied.clone();
            break_twin(&mut parked);
            let (_, cars) = garage(&occupied).unwrap();
            let old = cars.iter().find(|car| car.guid == added).unwrap();
            if let Ok((inv, _)) = garage(&parked) {
                assert!(target(&parked, &inv, old).is_err());
            }
            let revision = parked.revision();
            let before = parked.bytes();
            assert!(
                replace(
                    &mut parked,
                    revision,
                    old,
                    Build::Stock(0xc189_e231),
                    "AMB 004",
                )
                .is_err()
            );
            assert_eq!(parked.bytes(), before);
        }
    }
}

}

#[cfg(test)]
mod reservation_tests {
    use super::*;

    #[test]
    fn separate_reservations_cannot_be_reassigned_on_replace() {
        let sample = Save::load(include_bytes!("../fixtures/garage-full.jsav")).unwrap();
        let (inv, cars) = garage(&sample).unwrap();
        let car = &cars[0];
        let current = target(&sample, &inv, car).unwrap().space;
        for (column, other) in [(14, current.property ^ 1), (7, spot_ids()[(current.index + 1) % 3])] {
            let mut altered = sample.clone();
            let path = format!("{INVENTORIES}/0/{}/{}/$data/{}", LISTS[1], CAR_COLS[column], inv.rows[&car.guid].pos);
            altered.patch_section(INV, &[(&path, json!(other as i32))]).unwrap();
            let revision = altered.revision();
            let before = altered.bytes();
            let result = replace_at_destination(&mut altered, Some(current), revision, car,
                Build::Special(0), "VC1 003", false, None);
            assert!(result.unwrap_err().contains("separate parking reservation"));
            assert_eq!(altered.bytes(), before);
        }
    }
}
