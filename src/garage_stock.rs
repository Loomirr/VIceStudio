//! Stock garage-form builders. Catalogue and row identities follow Save Garage 1.52.0,
//! garage.py, garagestock.py and vehicles_compendium.py. See the project NOTICE.
use super::*;
use serde::Deserialize;
#[path = "garage_replace.rs"]
mod replacement;
pub(super) use replacement::ReplacePanel;

#[cfg(test)]
const DISCOVERY: u32 = 0xdbf71c51;
const TRACKING: u32 = 0x39f9d084;
const CAR_COLS: [&str; 19] = [
    GUID,
    PARENT,
    ITEM,
    SLOT,
    QTY,
    FLAG,
    "$0x3ac987de",
    "$0xc63eb2eb",
    "$0x851442d9",
    "$0xb3d46c50",
    "$0xa5a2cfed",
    KEY,
    "$0x28ce0fff",
    "$0xfb1eff6a",
    "$0xb4ca9f4d",
    "$0xa0481ea1",
    "$0xcba9e511",
    "$0x953769aa",
    "$0x6a775761",
];

#[path = "garage_assembly.rs"]
mod assembly;
pub(super) use assembly::{fitted_label, native_equipment_identity};

#[derive(Clone, Deserialize)]
#[serde(try_from = "assembly::Plan")]
struct Recipe {
    title: String,
    name: String,
    item: u32,
    #[cfg(test)]
    listed: u32,
    preset: u32,
    parts: Vec<u32>,
    children: Vec<(u32, u32)>,
    #[serde(default)]
    offsets: Vec<usize>,
    #[serde(default)]
    equipped: Vec<usize>,
    #[serde(default)]
    group: String,
}
impl Recipe {
    fn child_offset(&self, i: usize) -> u64 {
        self.offsets.get(i).copied().unwrap_or(i + 1) as u64
    }
}
#[derive(Deserialize)]
struct Special {
    model: u32,
    title: String,
    recipe: Recipe,
}
#[derive(Deserialize)]
#[serde(try_from = "assembly::ExpandedSource")]
struct Expanded {
    models: HashMap<u32, Recipe>,
    specials: Vec<Special>,
}
fn expanded() -> &'static Expanded {
    static DATA: OnceLock<Expanded> = OnceLock::new();
    DATA.get_or_init(|| {
        serde_json::from_str(include_str!("../assets/garage-expanded.json"))
            .expect("bundled expanded vehicle recipes")
    })
}

fn specials() -> &'static [Special] {
    static SPECIALS: OnceLock<Vec<Special>> = OnceLock::new();
    SPECIALS.get_or_init(|| {
        serde_json::from_str(include_str!("../assets/garage-special.json"))
            .expect("bundled special vehicle recipes")
    })
}
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Build {
    Stock(u32),
    Special(usize),
    ExpandedStock(u32),
    ExpandedSpecial(usize),
    NativeStock(usize),
}
impl Build {
    fn model(self) -> u32 {
        match self {
            Self::Stock(m) | Self::ExpandedStock(m) => m,
            Self::Special(i) => specials()[i].model,
            Self::ExpandedSpecial(i) => expanded().specials[i].model,
            Self::NativeStock(i) => native_stock()[i].model,
        }
    }
    fn recipe(self) -> &'static Recipe {
        match self {
            Self::Stock(m) => &shop().models[&m],
            Self::Special(i) => &specials()[i].recipe,
            Self::ExpandedStock(m) => &expanded().models[&m],
            Self::ExpandedSpecial(i) => &expanded().specials[i].recipe,
            Self::NativeStock(i) => &native_stock()[i].recipe,
        }
    }
    fn label(self) -> &'static str {
        match self {
            Self::Stock(m) => &shop().models[&m].title,
            Self::Special(i) => &specials()[i].title,
            Self::ExpandedStock(m) => &expanded().models[&m].title,
            Self::ExpandedSpecial(i) => &expanded().specials[i].title,
            Self::NativeStock(i) => &native_stock()[i].recipe.title,
        }
    }
    fn group(self) -> &'static str {
        match self {
            Self::Stock(_) => "Stock models",
            Self::Special(_) => "Police and emergency",
            Self::NativeStock(_) => "Native stock configurations",
            _ => &self.recipe().group,
        }
    }
    fn matches(self, terms: &[String]) -> bool {
        let name =
            format!("{} {} {}", self.label(), self.recipe().name, self.group()).to_lowercase();
        terms.iter().all(|term| name.contains(term))
    }
}

#[derive(Deserialize)]
struct NativeConfiguration {
    colour: Option<u32>,
    spec: u32,
    config: u32,
    item: u32,
    parts: Vec<u32>,
}

struct NativeStock {
    model: u32,
    recipe: Recipe,
}

fn native_stock() -> &'static [NativeStock] {
    static DATA: OnceLock<Vec<NativeStock>> = OnceLock::new();
    DATA.get_or_init(|| {
        let data = assembly::configurations();
        let mut builds = Vec::new();
        for (&model, rows) in data {
            let Some(base) = shop().models.get(&model) else {
                continue;
            };
            let spec = game_hash(&format!("{}_base_spec", base.name));
            let mut counts = HashMap::new();
            for row in rows {
                *counts.entry((row.spec, row.config)).or_insert(0) += 1;
            }
            for config in rows {
                if config.spec != spec
                    || config.item != base.item
                    || config.parts == base.parts
                    || counts[&(config.spec, config.config)] != 1
                {
                    continue;
                }
                let title = format!("{} · Configuration {:08X}", base.title, config.config);
                let recipe = Recipe {
                    title,
                    parts: config.parts.clone(),
                    ..base.clone()
                };
                builds.push(NativeStock { model, recipe });
            }
        }
        builds.sort_unstable_by(|a, b| a.recipe.title.cmp(&b.recipe.title));
        builds
    })
}

fn selectable_builds() -> Vec<Build> {
    let mut builds = all_builds();
    builds.extend((0..native_stock().len()).map(Build::NativeStock));
    builds.sort_unstable_by_key(|build| (build.group(), build.label()));
    builds
}

fn all_builds() -> Vec<Build> {
    let mut builds: Vec<_> = shop()
        .models
        .keys()
        .copied()
        .map(Build::Stock)
        .chain((0..specials().len()).map(Build::Special))
        .chain(expanded().models.keys().copied().map(Build::ExpandedStock))
        .chain((0..expanded().specials.len()).map(Build::ExpandedSpecial))
        .collect();
    builds.sort_unstable_by_key(|b| (b.group(), b.label()));
    builds
}
pub(super) fn glass_sources() -> impl Iterator<Item = (u32, &'static str, &'static [u32])> {
    all_builds()
        .into_iter()
        .map(|b| (b.model(), b.label(), b.recipe().parts.as_slice()))
}
pub(super) fn livery_sources()
-> impl Iterator<Item = (u32, &'static str, &'static [u32], Option<u32>)> {
    all_builds().into_iter().map(|b| {
        let r = b.recipe();
        let slot = game_hash(&format!("slotid_vmod_{}_base_livery", r.name));
        let item = r.children.iter().find(|(_, s)| *s == slot).map(|(i, _)| *i);
        (b.model(), b.label(), r.parts.as_slice(), item)
    })
}

#[cfg(any(test, feature = "ui-capture"))]
pub(super) fn glass_examples(
    eligible: impl Fn(u32, &[u32]) -> bool,
) -> impl Iterator<Item = (&'static str, Save, u64)> {
    all_builds().into_iter().filter_map(move |b| {
        if !eligible(b.model(), &b.recipe().parts) {
            return None;
        }
        let mut save = Save::load(include_bytes!("../fixtures/garage-story.jsav")).unwrap();
        let space = choices(&save, &Inventory::parse(&save).unwrap())
            .unwrap()
            .spaces[0];
        let guid = create_build(&mut save, space, b, "VIC 164").unwrap();
        Some((b.label(), save, guid))
    })
}

#[cfg(test)]
pub(super) fn light_examples() -> impl Iterator<Item = (u32, Save, u64)> {
    all_builds().into_iter().filter_map(|b| {
        let model = b.model();
        let r = b.recipe();
        if !body::definitions(model)
            .iter()
            .any(|d| d.lamp() && r.parts.iter().any(|w| d.accepts_saved(*w)))
        {
            return None;
        }
        let mut save = Save::load(include_bytes!("../fixtures/garage-story.jsav")).unwrap();
        let space = choices(&save, &Inventory::parse(&save).unwrap())
            .unwrap()
            .spaces[0];
        let guid = create_build(&mut save, space, b, "VIC 150").unwrap();
        Some((model, save, guid))
    })
}

#[cfg(test)]
pub(super) fn livery_examples() -> impl Iterator<Item = (u32, Save, u64)> {
    let mut seen = HashSet::new();
    all_builds().into_iter().filter_map(move |b| {
        let model = b.model();
        if !seen.insert(model) || !body::definitions(model).iter().any(|d| d.wraps()) {
            return None;
        }
        let mut save = Save::load(include_bytes!("../fixtures/garage-story.jsav")).unwrap();
        let space = choices(&save, &Inventory::parse(&save).unwrap())
            .unwrap()
            .spaces[0];
        let guid = create_build(&mut save, space, b, "VIC 149").unwrap();
        Some((model, save, guid))
    })
}

pub(super) fn standard_parts(model: u32) -> Option<&'static [u32]> {
    Some(
        &shop()
            .models
            .get(&model)
            .or_else(|| expanded().models.get(&model))?
            .parts,
    )
}

#[cfg(test)]
pub(super) fn paint_samples() -> impl Iterator<Item = (&'static str, Record)> {
    all_builds().into_iter().map(|build| {
        let recipe = build.recipe();
        let value = vehicle_record(build.model(), recipe, 101, *b"VC1  001", 2);
        (
            build.label(),
            Record::parse(0, &value, build.model(), &recipe.name).unwrap(),
        )
    })
}

pub(super) fn recipe_has_mount(model: u32, item: u32, slot: u32) -> bool {
    expanded()
        .models
        .get(&model)
        .is_some_and(|r| r.children.contains(&(item, slot)))
        || expanded()
            .specials
            .iter()
            .any(|s| s.model == model && s.recipe.children.contains(&(item, slot)))
}

pub(super) fn recipe_has_word(model: u32, word: u32) -> bool {
    expanded()
        .models
        .get(&model)
        .into_iter()
        .chain(shop().models.get(&model))
        .any(|recipe| recipe.parts.contains(&word))
        || expanded()
            .specials
            .iter()
            .chain(specials())
            .any(|entry| entry.model == model && entry.recipe.parts.contains(&word))
}
pub(super) fn mounted_recipe_items(
    model: u32,
    slot: u32,
) -> impl Iterator<Item = (u32, &'static str)> {
    expanded()
        .models
        .get(&model)
        .into_iter()
        .map(|recipe| (recipe, recipe.title.as_str()))
        .chain(expanded().specials.iter().filter_map(move |entry| {
            (entry.model == model).then_some((&entry.recipe, entry.title.as_str()))
        }))
        .flat_map(move |(recipe, name)| {
            recipe
                .children
                .iter()
                .filter_map(move |&(item, mount)| (mount == slot).then_some((item, name)))
        })
}
fn build_picker(
    ui: &mut egui::Ui,
    id: &str,
    builds: &[Build],
    search: &mut String,
    category: &mut Option<&'static str>,
    selection: &mut Option<Build>,
) {
    crate::studio_ui::surface(13).show(ui, |ui| {
        ui.set_min_width(ui.available_width());
        ui.heading("Find a build");
        ui.horizontal_wrapped(|ui| {
            ui.add(
                egui::TextEdit::singleline(search)
                    .hint_text("Search vehicles and special builds…")
                    .desired_width(ui.available_width().min(330.)),
            );
            egui::ComboBox::from_id_salt((id, "category"))
                .width((ui.available_width() - 24.).clamp(95., 180.))
                .truncate()
                .selected_text(category.unwrap_or("All build types"))
                .show_ui(ui, |ui| {
                    ui.selectable_value(category, None, "All build types");
                    let groups: std::collections::BTreeSet<_> =
                        builds.iter().map(|build| build.group()).collect();
                    for group in groups {
                        ui.selectable_value(category, Some(group), group);
                    }
                });
        });
        let terms: Vec<_> = search.split_whitespace().map(str::to_lowercase).collect();
        let matches: Vec<_> = builds
            .iter()
            .copied()
            .filter(|b| category.is_none_or(|group| group == b.group()) && b.matches(&terms))
            .collect();
        if selection.is_some_and(|b| !matches.contains(&b)) {
            *selection = None;
        }
        if matches.is_empty() {
            ui.weak("No matching builds. Try another model or clear the search.");
            return;
        }
        ui.label(format!("{} matching builds", matches.len()));
        egui::ComboBox::from_id_salt(id)
            .width((ui.available_width() - 24.).clamp(90., 390.))
            .height(320.)
            .truncate()
            .selected_text(selection.map_or("Choose a vehicle…", Build::label))
            .show_ui(ui, |ui| {
                let mut group = "";
                for build in matches {
                    if group != build.group() {
                        group = build.group();
                        ui.strong(group);
                    }
                    ui.selectable_value(selection, Some(build), build.label())
                        .on_hover_text(build.label());
                }
            });
    });
}

pub(super) fn special_paint_reference(
    model: u32,
    parts: &[u32],
) -> Option<(&'static str, &'static [u32])> {
    let mut variants = expanded()
        .specials
        .iter()
        .filter(|special| special.model == model && special.recipe.parts == parts);
    let variant = variants.next()?;
    if variants.next().is_some() {
        return None;
    }
    let factory = expanded().models.get(&model)?;
    Some((&variant.title, &factory.parts))
}

#[path = "garage_parking.rs"]
mod parking;

#[derive(Deserialize)]
struct Shop {
    #[serde(deserialize_with = "assembly::stock_models")]
    models: HashMap<u32, Recipe>,
    #[serde(deserialize_with = "parking::properties")]
    properties: HashMap<u32, parking::Garage>,
    reserved_serials: Vec<u32>,
}
fn shop() -> &'static Shop {
    static SHOP: OnceLock<Shop> = OnceLock::new();
    SHOP.get_or_init(|| {
        serde_json::from_str(include_str!("../assets/garage-stock.json"))
            .expect("bundled stock recipes")
    })
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Space {
    property: u32,
    bay: u64,
    index: usize,
}
#[derive(Default)]
struct Choices {
    #[cfg(test)]
    models: Vec<u32>,
    spaces: Vec<Space>,
}

#[cfg(test)]
fn listed(save: &Save) -> Result<HashSet<u32>, String> {
    let doc = save.section_json(DISCOVERY)?;
    let entries = doc
        .pointer("/$0x7a47cb05/$0xdbf71c51/$0x1b02caf4")
        .and_then(Value::as_array)
        .ok_or(LAYOUT)?;
    let mut entries = entries.iter().filter(|e| e["$0x53786a88"] == 3);
    let Some(entry) = entries.next() else {
        return Ok(HashSet::new());
    };
    let names = array(entry, "$0x872289a1")?;
    let flags = array(entry, "$0x4b621302")?;
    if entries.next().is_some() || names.len() != flags.len() {
        return Err(LAYOUT.into());
    }
    names
        .iter()
        .zip(flags)
        .filter_map(|(n, f)| match f.as_u64() {
            Some(0) => None,
            Some(_) => Some(id(n).ok_or_else(|| LAYOUT.to_owned())),
            None => Some(Err(LAYOUT.into())),
        })
        .collect()
}
fn spot_ids() -> [u32; 3] {
    ["slotid_vehicle_0", "slotid_vehicle_1", "slotid_vehicle_2"].map(game_hash)
}

fn choices(save: &Save, inv: &Inventory) -> Result<Choices, String> {
    #[cfg(test)]
    let models = (|| -> Result<_, String> {
        let discovered = listed(save).unwrap_or_default();
        let owned: HashSet<_> = inv
            .rows
            .values()
            .filter(|r| r.list == 1)
            .map(|r| r.item)
            .collect();
        let mut models: Vec<_> = shop()
            .models
            .iter()
            .filter(|(_, r)| discovered.contains(&r.listed) && !owned.contains(&r.item))
            .map(|(&m, _)| m)
            .collect();
        models.sort_unstable_by_key(|m| (&shop().models[m].title, *m));
        Ok(models)
    })()?;
    let doc = save.section_json(INV)?;
    let vehicles = doc
        .pointer(&format!("{INVENTORIES}/0/{}", LISTS[1]))
        .ok_or(LAYOUT)?;
    if vehicles
        .as_object()
        .ok_or(LAYOUT)?
        .keys()
        .map(String::as_str)
        .ne(CAR_COLS)
    {
        return Err(LAYOUT.into());
    }
    let parked = array(vehicles, CAR_COLS[7])?;
    let props = array(vehicles, CAR_COLS[14])?;
    let mut reserved = HashSet::new();
    for row in inv.rows.values().filter(|r| r.list == 1) {
        let prop = id(&props[row.pos]).ok_or(LAYOUT)?;
        let spot = id(&parked[row.pos]).ok_or(LAYOUT)?;
        // Also reserve a delivery/edition car parked here from outside this bay.
        reserved.insert((prop, spot));
    }
    let storage = inv
        .rows
        .values()
        .find(|r| r.list == 0 && r.item == game_hash("property_storage"))
        .ok_or(LAYOUT)?;
    let mut spaces = vec![];
    for prop in inv.rows.values().filter(|r| {
        r.list == 0 && r.parent == storage.guid && r.slot == game_hash("slotid_property")
    }) {
        let Some(garage) = shop().properties.get(&prop.item) else {
            continue;
        };
        let container_slot = game_hash("slotid_garage_container");
        if inv
            .rows
            .values()
            .filter(|r| r.parent == storage.guid && r.item == prop.item)
            .count()
            != 1
        {
            continue;
        }
        let children: Vec<_> = inv
            .rows
            .values()
            .filter(|r| r.parent == prop.guid)
            .collect();
        let mut containers = children
            .iter()
            .copied()
            .filter(|r| r.slot == container_slot);
        let Some(cont) = containers.next() else {
            continue;
        };
        if garage.ambient_twin {
            let Some(ambient) = children.iter().find(|r| {
                r.list == 0
                    && r.item == garage.container
                    && r.slot == game_hash("slotid_garage_container_ambient")
            }) else {
                continue;
            };
            let mut rooms = inv.rows.values().filter(|r| r.parent == ambient.guid);
            if children.len() != 2
                || !rooms.next().is_some_and(|r| {
                    r.list == 0 && r.item == garage.bay && r.slot == game_hash("slotid_garage")
                })
                || rooms.next().is_some()
            {
                continue;
            }
        } else if children.len() != 1 {
            continue;
        }
        if containers.next().is_some()
            || cont.list != 0
            || cont.item != garage.container
            || cont.slot != container_slot
        {
            continue;
        }
        let mut bays = inv
            .rows
            .values()
            .filter(|r| r.parent == cont.guid && r.list == 0);
        let Some(bay) = bays.next() else {
            continue;
        };
        if bays.next().is_some() || bay.item != garage.bay || bay.slot != game_hash("slotid_garage")
        {
            continue;
        }
        for (index, spot) in spot_ids().into_iter().take(garage.capacity).enumerate() {
            if !reserved.contains(&(prop.item, spot))
                && !inv
                    .rows
                    .values()
                    .any(|r| r.parent == bay.guid && r.slot == spot)
            {
                spaces.push(Space {
                    property: prop.item,
                    bay: bay.guid,
                    index,
                });
            }
        }
    }
    spaces.sort_unstable_by_key(|s| (&shop().properties[&s.property].title, s.index));
    Ok(Choices {
        #[cfg(test)]
        models,
        spaces,
    })
}

fn collect_numbers(value: &Value, out: &mut HashSet<u32>) {
    match value {
        Value::Object(obj) => obj.values().for_each(|v| collect_numbers(v, out)),
        Value::Array(a) => a.iter().for_each(|v| collect_numbers(v, out)),
        Value::Number(n) => {
            if let Some(bits) = n.as_u64().or_else(|| n.as_i64().map(|i| i as u64)) {
                out.insert(bits as u32);
            }
        }
        _ => {}
    }
}

fn fresh_id(kind: &str, model: u32, guid: u64, used: &HashSet<u32>) -> Result<u32, String> {
    for salt in 0..u32::MAX {
        let id = game_hash(&format!(
            "sgarage/{kind}/{model:08x}/{}:{salt}",
            guid as u32
        ));
        if id != 0 && id != u32::MAX && !used.contains(&id) {
            return Ok(id);
        }
    }
    Err("No free vehicle identifier.".into())
}

fn footer(entry: &Value) -> Option<u32> {
    let raw: Vec<_> = array(entry, RAW)
        .ok()?
        .iter()
        .map(|x| u8::try_from(x.as_u64()?).ok())
        .collect::<Option<_>>()?;
    if word(&raw, 0)? as usize != raw.len()
        || word(&raw, 4)? != 0
        || word(&raw, 8)? != 10
        || word(&raw, 12)? != 1
        || id(&entry[CRC])? != crc32(&raw)
    {
        return None;
    }
    let mut p = 42 + 4 * (word(&raw, 38)? as u16 as usize);
    loop {
        let tag = word(&raw, p)?;
        let length = word(&raw, p + 4)?;
        if tag == u32::MAX {
            return (p + 12 == raw.len() && word(&raw, p + 8)? == 0).then_some(length);
        }
        if !(1..=9).contains(&tag) {
            return None;
        }
        p = p.checked_add(12 + length as usize)?;
    }
}

fn vehicle_record(model: u32, rec: &Recipe, key: u32, plate: [u8; 8], footer: u32) -> Value {
    let parts: Vec<_> = rec
        .parts
        .iter()
        .copied()
        .filter(|&id| !is_fixed_plate_id(id))
        .collect();
    let n = parts.len() as u32;
    let mut bytes = Vec::with_capacity((74 + 4 * n) as usize);
    for w in [
        74 + 4 * n,
        0,
        10,
        1,
        game_hash(&format!("{}_base_spec", rec.name)),
        model,
    ] {
        bytes.extend(w.to_le_bytes());
    }
    bytes.extend((((key ^ (key >> 16)) as u16).max(1)).to_le_bytes());
    for w in [1, 4 * n + 4, 0, n].iter().chain(&parts).chain(&[7, 8, 0]) {
        bytes.extend(w.to_le_bytes());
    }
    bytes.extend(plate);
    for w in [u32::MAX, footer, 0] {
        bytes.extend(w.to_le_bytes());
    }
    json!({(REC_ID):key,"$0x68c27e33":1,(CRC):crc32(&bytes),(RAW):{"$content":"char_array","$data":bytes}})
}

fn add_row(
    save: &mut Save,
    list: usize,
    pos: usize,
    fields: &[&str],
    values: Vec<Value>,
    parents: &mut Vec<u64>,
    owner: u64,
) -> Result<(), String> {
    let prefix = format!("{INVENTORIES}/0");
    let base = format!("{prefix}/{}", LISTS[list]);
    let parent = parents.iter().position(|&p| p == owner);
    let mut changes: Vec<_> = fields
        .iter()
        .zip(values)
        .map(|(&field, v)| {
            let tail = if field == FLAG || field == CAR_COLS[17] {
                ""
            } else {
                "/$data"
            };
            (
                format!("{base}/{field}{tail}"),
                if field == PARENT {
                    json!(parent.unwrap_or(parents.len()))
                } else {
                    v
                },
            )
        })
        .collect();
    if parent.is_none() {
        parents.push(owner);
        changes.push((format!("{prefix}/{PARENTS}/$data"), json!(owner as i64)));
    }
    changes.push((
        format!("{prefix}/{ITEMS}/$data"),
        json!((pos << 4) | (list + 1)),
    ));
    save.append_columns(INV, &changes)
}

#[cfg(test)]
fn create(save: &mut Save, space: Space, model: u32, plate: &str) -> Result<u64, String> {
    if !shop().models.contains_key(&model) {
        return Err("No verified stock recipe.".into());
    }
    if !listed(save)?.contains(&shop().models[&model].listed) {
        return Err("Unlisted model.".into());
    }
    create_build(save, space, Build::Stock(model), plate)
}
fn create_build(save: &mut Save, space: Space, build: Build, plate: &str) -> Result<u64, String> {
    let model = build.model();
    let (inv, before) = garage(save)?;
    let options = choices(save, &inv)?;
    if !options.spaces.contains(&space) {
        return Err("This parking space is occupied or unavailable.".into());
    }
    let rec = build.recipe();
    let plate = plate_code(plate)?;
    if before
        .iter()
        .any(|c| c.record.raw[c.record.plate_at..c.record.plate_at + 8] == plate)
    {
        return Err("This plate is already parked in this garage collection.".into());
    }
    if inv.car_keys.len() >= 40 || inv.rows.len() + 1 + rec.children.len() > 5328 {
        return Err("No vehicle or inventory capacity remains.".into());
    }
    let guid = inv.free_guid()?;
    let last = guid
        .checked_add(
            (0..rec.children.len())
                .map(|i| rec.child_offset(i))
                .max()
                .unwrap_or(0),
        )
        .filter(|id| id >> 32 == inv.own_hi)
        .ok_or("No free identifier block.")?;
    if (guid..=last).any(|id| inv.used_guids.contains(&id)) {
        return Err("The new vehicle identifiers overlap an existing item.".into());
    }
    let mut tracked = HashSet::new();
    if save.section_bytes(TRACKING).is_some() {
        collect_numbers(&save.section_json(TRACKING)?, &mut tracked);
    }
    let mut serials = tracked.clone();
    serials.extend(&shop().reserved_serials);
    let inventory = save.section_json(INV)?;
    for owner in inventory
        .pointer(INVENTORIES)
        .and_then(Value::as_array)
        .ok_or(LAYOUT)?
    {
        if let Some(vehicles) = owner.get(LISTS[1]) {
            for v in array(vehicles, CAR_COLS[8])? {
                serials.insert(id(v).ok_or(LAYOUT)?);
            }
        }
    }
    let records_doc = save.section_json(VEH)?;
    let records = records_doc
        .pointer(RECORDS)
        .and_then(Value::as_array)
        .ok_or(LAYOUT)?;
    let mut keys = tracked;
    keys.extend(inv.keys.keys().copied());
    for r in records {
        keys.insert(id(&r[REC_ID]).ok_or(LAYOUT)?);
    }
    let serial = fresh_id("serial", model, guid, &serials)?;
    let key = fresh_id("record", model, guid, &keys)?;
    let footer = if records.is_empty() {
        2
    } else {
        records
            .iter()
            .rev()
            .find_map(footer)
            .ok_or("Unsupported vehicle record footer.")?
    };
    let record = vehicle_record(model, rec, key, plate, footer);
    let new_record = Record::parse(records.len(), &record, model, &rec.name).ok_or(LAYOUT)?;
    let bay_slot = spot_ids()[space.index];
    let car = vec![
        json!(guid as i64),
        Value::Null,
        json!(rec.item),
        json!(bay_slot),
        json!(1),
        json!(false),
        json!(0),
        json!(bay_slot as i32),
        json!(serial as i32),
        json!(0),
        json!(0),
        json!(key as i32),
        json!(32),
        json!(0),
        json!(space.property as i32),
        json!(0),
        json!(rec.preset as i32),
        json!(true),
        json!(0),
    ];
    let mut staged = save.clone();
    // Empty typed vehicle columns may omit $data in a previously unused garage.
    let prefix = format!("{INVENTORIES}/0/{}", LISTS[1]);
    let columns = inventory.pointer(&prefix).ok_or(LAYOUT)?;
    let mut empty = vec![];
    for field in CAR_COLS {
        let col = &columns[field];
        if col.is_object() && col.get("$data").is_none() {
            if col["$content"].as_str().is_none() || col.as_object().is_none_or(|o| o.len() != 1) {
                return Err(LAYOUT.into());
            }
            empty.push((
                format!("{prefix}/{field}"),
                json!({"$content":col["$content"],"$data":[]}),
            ));
        }
    }
    if !empty.is_empty() {
        staged.patch_section(
            INV,
            &empty
                .iter()
                .map(|(p, v)| (p.as_str(), v.clone()))
                .collect::<Vec<_>>(),
        )?;
    }
    let mut parents = inv.parent_ids.clone();
    add_row(
        &mut staged,
        1,
        inv.car_keys.len(),
        &CAR_COLS,
        car,
        &mut parents,
        space.bay,
    )?;
    let main_len = inv.rows.values().filter(|r| r.list == 0).count();
    for (i, (item, slot)) in rec.children.iter().enumerate() {
        let row = vec![
            json!((guid + rec.child_offset(i)) as i64),
            Value::Null,
            json!(item),
            json!(slot),
            json!(1),
            json!(rec.equipped.contains(&i)),
        ];
        add_row(
            &mut staged,
            0,
            main_len + i,
            &CAR_COLS[..6],
            row,
            &mut parents,
            guid,
        )?;
    }
    staged.append_columns(VEH, &[(RECORDS.into(), record)])?;
    crate::stats::mark_vehicle_owned(&mut staged, game_hash(&format!("{}_base_spec", rec.name)))?;
    let (updated, cars) = garage(&staged)?;
    let added = cars
        .iter()
        .find(|c| c.guid == guid && c.key == key && c.model == model && c.spot == space.index)
        .ok_or(LAYOUT)?;
    if added.record.raw != new_record.raw
        || updated.rows[&guid].parent != space.bay
        || updated.rows.len() != inv.rows.len() + 1 + rec.children.len()
        || before.iter().any(|old| {
            !cars.iter().any(|c| {
                c.guid == old.guid
                    && c.key == old.key
                    && c.record.raw == old.record.raw
                    && c.body == old.body
            })
        })
        || rec.children.iter().enumerate().any(|(i, &(item, slot))| {
            !updated
                .rows
                .get(&(guid + rec.child_offset(i)))
                .is_some_and(|r| r.parent == guid && r.item == item && r.slot == slot)
        })
    {
        return Err("The new vehicle failed read-back.".into());
    }
    *save = staged;
    Ok(guid)
}

#[derive(Default)]
pub(super) struct Panel {
    revision: Option<u64>,
    options: Option<Result<Choices, String>>,
    build: Option<Build>,
    search: String,
    category: Option<&'static str>,
    builds: Vec<Build>,
    space: usize,
    message: String,
}
impl Panel {
    pub(super) fn show(&mut self, ui: &mut egui::Ui, save: &mut Save, cars: &[Car]) -> Option<u64> {
        let mut created = None;
        ui.collapsing("Add a vehicle", |ui| {
            if self.revision != Some(save.revision()) {
                self.revision = Some(save.revision());
                self.options = Some(Inventory::parse(save).and_then(|inv| choices(save, &inv)));
                self.build = None;
                self.search.clear();
                self.category = None;
                self.builds = selectable_builds();
                self.space = 0;
                self.message.clear();
            }
            let opts = match &self.options {
                Some(Ok(opts)) => opts,
                Some(Err(e)) => {
                    ui.label(e);
                    return;
                }
                None => return,
            };
            if opts.spaces.is_empty() {
                ui.weak("No free parking space in a supported owned garage.");
                return;
            }
            let space_label = |s: Space| {
                format!(
                    "{} · spot {}",
                    shop().properties[&s.property].title,
                    s.index + 1
                )
            };
            egui::ComboBox::from_label("Parking space")
                .width(265.)
                .truncate()
                .selected_text(space_label(opts.spaces[self.space]))
                .show_ui(ui, |ui| {
                    for (i, &s) in opts.spaces.iter().enumerate() {
                        ui.selectable_value(&mut self.space, i, space_label(s));
                    }
                });
            build_picker(
                ui,
                "garage-add-build",
                &self.builds,
                &mut self.search,
                &mut self.category,
                &mut self.build,
            );
            let Some(build) = self.build else { return };
            if build.group() != "Stock models" {
                ui.weak(
                    "Check this build’s appearance and persistence after loading it in story mode.",
                );
            }
            let plates: HashSet<_> = cars.iter().map(|c| c.record.plate()).collect();
            let plate = (1..1000)
                .map(|n| format!("VC1  {n:03}"))
                .find(|p| !plates.contains(p));
            if let Some(plate) = plate {
                ui.weak(format!(
                    "Adds the selected build with plate {plate} to this draft."
                ));
                if ui.button("Add to parking space").clicked() {
                    match create_build(save, opts.spaces[self.space], build, &plate) {
                        Ok(guid) => created = Some(guid),
                        Err(e) => self.message = e,
                    }
                }
            }
            if !self.message.is_empty() {
                ui.label(&self.message);
            }
        });
        created
    }
}

#[cfg(test)]
#[derive(Deserialize)]
struct BuildDigest {
    inventory: String,
    vehicles: String,
    save: String,
}
#[cfg(test)]
impl BuildDigest {
    fn assert_save(&self, save: &Save, label: &str) {
        use sha2::{Digest, Sha256};
        for (id, expected) in [(INV, &self.inventory), (VEH, &self.vehicles)] {
            let actual = Sha256::digest(save.section_bytes(id).unwrap());
            assert_eq!(&format!("{actual:x}"), expected, "{label} section {id:08x}");
        }
        let actual = Sha256::digest(save.bytes());
        assert_eq!(format!("{actual:x}"), self.save, "{label} full slot");
    }
}
#[cfg(test)]
#[derive(Deserialize)]
struct BuildDigests {
    stock: HashMap<u32, BuildDigest>,
    replacement: Vec<BuildDigest>,
}
#[cfg(test)]
fn build_digests() -> &'static BuildDigests {
    static DIGESTS: OnceLock<BuildDigests> = OnceLock::new();
    DIGESTS.get_or_init(|| {
        serde_json::from_str(include_str!("../fixtures/garage-build-digests.json")).unwrap()
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    fn sample() -> Save {
        Save::load(include_bytes!("../fixtures/garage-story.jsav")).unwrap()
    }
    #[test]
    fn native_stock_choices_form_checksummed_records_and_park_in_the_practice_garage() {
        let native = native_stock();
        assert_eq!(native.len(), 931);
        assert_eq!(
            native
                .iter()
                .map(|build| build.model)
                .collect::<HashSet<_>>()
                .len(),
            74
        );
        let mut seen = HashSet::new();
        for (index, choice) in native.iter().enumerate() {
            assert!(seen.insert(&choice.recipe.title));
            let build = Build::NativeStock(index);
            let value = vehicle_record(build.model(), build.recipe(), 101, *b"VC1  001", 2);
            let record = Record::parse(0, &value, build.model(), &build.recipe().name).unwrap();
            assert_eq!(record.plate(), "VC1  001");
        }
        let mut save = sample();
        let (before, cars) = garage(&save).unwrap();
        let space = choices(&save, &before).unwrap().spaces[0];
        let index = native
            .iter()
            .position(|build| build.model == game_hash("baller2"))
            .unwrap();
        let guid = create_build(&mut save, space, Build::NativeStock(index), "VC1 001").unwrap();
        let (_, after) = garage(&Save::load(&save.bytes()).unwrap()).unwrap();
        assert!(
            after
                .iter()
                .any(|c| c.guid == guid && c.model == game_hash("baller2"))
        );
        assert!(cars.iter().all(|c| {
            after
                .iter()
                .any(|a| a.guid == c.guid && a.record.raw == c.record.raw)
        }));
    }

    #[test]
    fn all_offered_builds_form_checksummed_records() {
        for build in all_builds() {
            let recipe = build.recipe();
            assert_eq!(
                models().get(&recipe.item).map(|&(model, _)| model),
                Some(build.model()),
                "{}",
                build.label()
            );
            assert!(!recipe.parts.is_empty(), "{}", build.label());
            let record = vehicle_record(build.model(), recipe, 101, *b"VC1  001", 2);
            let parsed = Record::parse(0, &record, build.model(), &recipe.name).unwrap();
            assert!(
                recipe
                    .parts
                    .iter()
                    .copied()
                    .filter(|&id| !is_fixed_plate_id(id))
                    .eq(parsed.words())
            );
            assert_eq!(parsed.plate(), "VC1  001");
        }
    }

    #[test]
    fn all_stock_recipes_add_a_complete_vehicle_to_the_practice_garage() {
        let expected = &build_digests().stock;
        assert_eq!(expected.len(), shop().models.len());
        for (&model, rec) in &shop().models {
            let mut save = sample();
            save.patch_section(
                DISCOVERY,
                &[(
                    "/$0x7a47cb05/$0xdbf71c51/$0x1b02caf4/0/$0x872289a1/$data/0",
                    json!(rec.listed),
                )],
            )
            .unwrap();
            let (before, baseline) = garage(&save).unwrap();
            let space = choices(&save, &before).unwrap().spaces[0];
            let guid = create(&mut save, space, model, "VC1 001").unwrap();
            expected[&model].assert_save(&save, &rec.name);
            let (after, cars) = garage(&Save::load(&save.bytes()).unwrap()).unwrap();
            let new = cars.iter().find(|car| car.guid == guid).unwrap();
            assert_eq!(new.model, model);
            assert_eq!(new.record.plate(), "VC1  001");
            assert_eq!(
                (after.rows[&guid].parent, new.spot),
                (space.bay, space.index)
            );
            assert!(
                rec.parts
                    .iter()
                    .copied()
                    .filter(|&word| !is_fixed_plate_id(word))
                    .eq(new.record.words())
            );
            assert_eq!(cars.len(), baseline.len() + 1);
            assert!(baseline.iter().all(|old| {
                cars.iter()
                    .any(|car| car.guid == old.guid && car.record.raw == old.record.raw)
            }));
            assert!(rec.children.iter().enumerate().all(|(i, &(item, slot))| {
                let child = &after.rows[&(guid + rec.child_offset(i))];
                (child.parent, child.item, child.slot) == (guid, item, slot)
            }));
        }
    }

    #[test]
    fn externally_reserved_space_and_changed_property_shape_are_excluded() {
        let mut save = sample();
        let base = format!("{INVENTORIES}/0/{}", LISTS[1]);
        save.patch_section(
            INV,
            &[
                (
                    &format!("{base}/{}/$data/0", CAR_COLS[7]),
                    json!(spot_ids()[0] as i32),
                ),
                (
                    &format!("{base}/{}/$data/0", CAR_COLS[14]),
                    json!(0x3ce76600u32),
                ),
            ],
        )
        .unwrap();
        assert!(
            choices(&save, &Inventory::parse(&save).unwrap())
                .unwrap()
                .spaces
                .is_empty()
        );
        let mut save = sample();
        let inv = Inventory::parse(&save).unwrap();
        let bay = choices(&save, &inv).unwrap().spaces[0].bay;
        let container = &inv.rows[&inv.rows[&bay].parent];
        save.patch_section(
            INV,
            &[(
                &format!(
                    "{INVENTORIES}/0/{}/{ITEM}/$data/{}",
                    LISTS[0], container.pos
                ),
                json!(12345),
            )],
        )
        .unwrap();
        assert!(
            choices(&save, &Inventory::parse(&save).unwrap())
                .unwrap()
                .spaces
                .is_empty()
        );
    }
    #[test]
    fn discovered_baller_fills_the_only_open_space() {
        let mut save = sample();
        let inv = Inventory::parse(&save).unwrap();
        let opts = choices(&save, &inv).unwrap();
        assert_eq!(opts.models, vec![0x08852855]);
        assert_eq!(opts.spaces.len(), 1);
        let space = opts.spaces[0];
        assert_eq!(space.property, 0x3ce76600);
        let original = save.clone();
        let guid = create(&mut save, space, 0x08852855, "VC1 001").unwrap();
        build_digests().stock[&0x08852855].assert_save(&save, "Baller");
        let (after, cars) = garage(&save).unwrap();
        assert!(choices(&save, &after).unwrap().spaces.is_empty());
        let added = cars.iter().find(|car| car.guid == guid).unwrap();
        assert_eq!(added.record.plate(), "VC1  001");
        let stats = save.section_json(0x0635cbd9).unwrap();
        assert_eq!(
            stats["$0x7a47cb05"]["$0x0635cbd9"]["$0x77096582"]["$0x450ce2f0"][0],
            true
        );
        assert!(original.section_bodies().all(|(id, content)| matches!(
            id,
            INV | VEH | 0x0635cbd9
        ) || save.section_bytes(id)
            == Some(content)));
        let same = save.bytes();
        assert!(create(&mut save, space, 0x08852855, "VC1 002").is_err());
        assert_eq!(same, save.bytes());
    }
    #[test]
    fn stock_child_policy_keeps_condition_rows_and_the_model_specific_trunk() {
        for (name, trunk_size) in [("impaler6", 4), ("vivanite", 6)] {
            let model = game_hash(name);
            let recipe = &shop().models[&model];
            let mut save = sample();
            save.patch_section(
                DISCOVERY,
                &[(
                    "/$0x7a47cb05/$0xdbf71c51/$0x1b02caf4/0/$0x872289a1/$data/0",
                    json!(recipe.listed),
                )],
            )
            .unwrap();
            let before = Inventory::parse(&save).unwrap();
            let space = choices(&save, &before).unwrap().spaces[0];
            let guid = create(&mut save, space, model, "VC1 001").unwrap();
            let restored = Save::load(&save.bytes()).unwrap();
            let (after, cars) = garage(&restored).unwrap();
            assert!(
                cars.iter()
                    .any(|car| car.guid == guid && car.model == model)
            );
            let linked: HashSet<_> = after
                .rows
                .values()
                .filter(|row| row.parent == guid)
                .map(|row| (row.item, row.slot))
                .collect();
            for area in ["bodywork", "engine", "interior", "wheels", "tires"] {
                let item = game_hash(&format!("vehiclemod_cmn_wearstate_{area}_clean"));
                let slot = game_hash(&format!("slotid_vmod_{name}_base_wear_{area}"));
                assert!(linked.contains(&(item, slot)), "{name} {area}");
            }
            let trunk_item = game_hash(&format!("vehicle_trunk_storage_{trunk_size}"));
            assert!(linked.contains(&(trunk_item, game_hash("slotid_trunk"))));
            assert_eq!(linked.len(), 6);
        }
    }

    #[test]
    fn serial_selection_skips_occupied_and_reserved_candidates() {
        let model = game_hash("baller2");
        let guid = 0x41230000_00004321u64;
        let mut unavailable = HashSet::new();
        let first = fresh_id("serial", model, guid, &unavailable).unwrap();
        unavailable.insert(first);
        let second = fresh_id("serial", model, guid, &unavailable).unwrap();
        unavailable.insert(second);
        let third = fresh_id("serial", model, guid, &unavailable).unwrap();
        assert!(!unavailable.contains(&third));
        assert_eq!(
            fresh_id("serial", model, guid, &unavailable).unwrap(),
            third
        );
    }

    #[test]
    fn unlisted_model_occupied_spot_and_bad_plate_leave_slot_intact() {
        let mut save = sample();
        let spaces = choices(&save, &Inventory::parse(&save).unwrap())
            .unwrap()
            .spaces;
        let mut full = spaces[0];
        full.property = 0x72254fb4;
        let before = save.bytes();
        for (spot, model, plate) in [
            (full, 0x08852855, "VC1 001"),
            (spaces[0], 0xabcd1234, "VC1 001"),
            (spaces[0], 0x08852855, "TOOLONG"),
        ] {
            assert!(create(&mut save, spot, model, plate).is_err());
            assert_eq!(save.bytes(), before);
        }
    }
}
