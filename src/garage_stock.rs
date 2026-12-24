//! Stock garage-form builders. Catalogue and row identities come from native vehicle
//! data and parked cars in game-written saves.
use super::*;
use serde::Deserialize;
use std::{borrow::Cow, collections::BTreeMap};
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
#[path = "garage_manual_special.rs"]
mod manual_special;
pub(super) use assembly::{fitted_label, native_equipment_identity, native_model_names};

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
#[serde(try_from = "assembly::SpecialSource")]
struct Special {
    model: u32,
    title: String,
    recipe: Recipe,
}
#[cfg(test)]
#[derive(Deserialize)]
#[serde(try_from = "assembly::ExpandedSource")]
struct Expanded {
    models: HashMap<u32, Recipe>,
    specials: Vec<Special>,
}
#[cfg(test)]
fn private_comparison_fixture(name: &str) -> String {
    let directory = std::env::var_os("VICE_PRIVATE_COMPARISON_FIXTURES")
        .expect("set VICE_PRIVATE_COMPARISON_FIXTURES to the private comparison fixture directory");
    let path = std::path::PathBuf::from(directory).join(name);
    std::fs::read_to_string(&path)
        .unwrap_or_else(|error| panic!("could not read comparison fixture {}: {error}", path.display()))
}

#[cfg(test)]
fn expanded() -> &'static Expanded {
    static DATA: OnceLock<Expanded> = OnceLock::new();
    DATA.get_or_init(|| {
        serde_json::from_str(&private_comparison_fixture("legacy-expanded.json"))
            .expect("bundled expanded vehicle recipes")
    })
}

fn specials() -> &'static [Special] {
    static SPECIALS: OnceLock<Vec<Special>> = OnceLock::new();
    SPECIALS.get_or_init(|| {
        assembly::native_emergency_ready()
    })
}
#[cfg(test)]
fn legacy_specials() -> &'static [Special] {
    static SPECIALS: OnceLock<Vec<Special>> = OnceLock::new();
    SPECIALS.get_or_init(|| {
        let mut rows = serde_json::from_str(&private_comparison_fixture("legacy-garage-special.json"))
            .expect("archived emergency recipe controls");
        assembly::append_factory_emergency(&mut rows);
        rows
    })
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
enum Build {
    Stock(u32),
    Special(usize),
    #[cfg(test)]
    LegacySpecial(usize),
    #[cfg(test)]
    ExpandedStock(u32),
    #[cfg(test)]
    ExpandedSpecial(usize),
    NativeStock(usize),
}
impl Build {
    fn model(self) -> u32 {
        match self {
            Self::Stock(m) => m,
            #[cfg(test)]
            Self::ExpandedStock(m) => m,
            Self::Special(i) => specials()[i].model,
            #[cfg(test)]
            Self::LegacySpecial(i) => legacy_specials()[i].model,
            #[cfg(test)]
            Self::ExpandedSpecial(i) => expanded().specials[i].model,
            Self::NativeStock(i) => native_stock()[i].model,
        }
    }
    fn recipe(self) -> &'static Recipe {
        match self {
            Self::Stock(m) => &stock_choices().models[&m],
            Self::Special(i) => &specials()[i].recipe,
            #[cfg(test)]
            Self::LegacySpecial(i) => &legacy_specials()[i].recipe,
            #[cfg(test)]
            Self::ExpandedStock(m) => &expanded().models[&m],
            #[cfg(test)]
            Self::ExpandedSpecial(i) => &expanded().specials[i].recipe,
            Self::NativeStock(i) => &native_stock()[i].recipe,
        }
    }
    fn label(self) -> &'static str {
        match self {
            Self::Stock(m) => &stock_choices().models[&m].title,
            Self::Special(i) => &specials()[i].title,
            #[cfg(test)]
            Self::LegacySpecial(i) => &legacy_specials()[i].title,
            #[cfg(test)]
            Self::ExpandedStock(m) => &expanded().models[&m].title,
            #[cfg(test)]
            Self::ExpandedSpecial(i) => &expanded().specials[i].title,
            Self::NativeStock(i) => &native_stock()[i].recipe.title,
        }
    }
    fn group(self) -> &'static str {
        match self {
            Self::Stock(_) => "Stock models",
            Self::Special(_) => "Police and emergency",
            #[cfg(test)]
            Self::LegacySpecial(_) => "Police and emergency",
            Self::NativeStock(_) => "Native stock configurations",
            _ => &self.recipe().group,
        }
    }
    fn picker_label(self) -> &'static str {
        &picker_entries()[&self].label
    }

    fn matches(self, terms: &[SearchTerm<'_>]) -> bool {
        terms.is_empty() || picker_entries()[&self].matches(terms)
    }
}

struct SearchTerm<'a> {
    text: &'a str,
    config: Option<u32>,
    config_only: bool,
}

impl<'a> SearchTerm<'a> {
    fn new(text: &'a str) -> Self {
        if let Some(hex) = text.strip_prefix("0x") {
            return Self {
                text,
                config: u32::from_str_radix(hex, 16).ok(),
                config_only: true,
            };
        }
        Self { text, config: text.parse().ok(), config_only: false }
    }
}

struct PickerEntry {
    label: Cow<'static, str>,
    search: String,
    config: Option<u32>,
}

impl PickerEntry {
    fn matches(&self, terms: &[SearchTerm<'_>]) -> bool {
        terms.iter().all(|term| {
            (term.config.is_some() && self.config == term.config)
                || (!term.config_only && self.search.contains(term.text))
        })
    }
}

fn normalize_search(text: &str) -> String {
    text.replace('’', "'").to_lowercase()
}

fn picker_entries() -> &'static HashMap<Build, PickerEntry> {
    static ENTRIES: OnceLock<HashMap<Build, PickerEntry>> = OnceLock::new();
    ENTRIES.get_or_init(|| {
        let builds = selectable_builds();
        let mut counts = HashMap::new();
        for build in &builds {
            *counts.entry(build.label()).or_insert(0usize) += 1;
        }
        let base_labels: HashMap<_, _> = include_str!("../assets/garage-kit-labels.tsv")
            .lines()
            .filter_map(|line| line.split_once('\t'))
            .map(|(spec, title)| (u32::from_str_radix(spec, 16).expect("base kit spec"), title))
            .collect();
        builds.into_iter().map(|build| {
            let name = &build.recipe().name;
            let title = build.label();
            let label = if counts[title] > 1 {
                Cow::Owned(format!("{title} · {name}"))
            } else {
                Cow::Borrowed(title)
            };
            let alias = if matches!(build, Build::Stock(_) | Build::NativeStock(_)) {
                let spec = game_hash(&format!("{name}_base_spec"));
                base_labels.get(&spec).copied().unwrap_or_default()
            } else {
                ""
            };
            let config = match build {
                Build::NativeStock(i) => Some(native_stock()[i].config),
                _ => None,
            };
            let search = normalize_search(&format!("{label} {name} {} {alias}", build.group()));
            (build, PickerEntry { label, search, config })
        }).collect()
    })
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
    config: u32,
    recipe: Recipe,
}


#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct StockSource {
    #[serde(deserialize_with = "assembly::native_choices")]
    models: HashMap<u32, Recipe>,
    cargo_templates: BTreeMap<u32, (u32, u32)>,
}

struct StockChoices {
    models: HashMap<u32, Recipe>,
    cargo_templates: BTreeMap<u32, (u32, u32)>,
}

fn stock_choices() -> &'static StockChoices {
    static CHOICES: OnceLock<StockChoices> = OnceLock::new();
    CHOICES.get_or_init(|| {
        let source: StockSource =
            serde_json::from_str(include_str!("../assets/native-stock-choices.json"))
                .expect("bundled native stock choices");
        StockChoices {
            models: source.models,
            cargo_templates: source.cargo_templates,
        }
    })
}

// The new base templates are available for parking. Appearance editors still
// use the separately validated reference builds for both models.
fn new_stock_base(recipe: &Recipe) -> bool {
    matches!(recipe.name.as_str(), "elegy" | "lowline")
}

fn stock_appearance_recipe(model: u32) -> Option<&'static Recipe> {
    stock_choices().models.get(&model).filter(|recipe| !new_stock_base(recipe))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum CargoChoice {
    None,
    Capacity(u32),
}

impl CargoChoice {
    fn label(self) -> String {
        match self {
            Self::None => "No cargo storage".into(),
            Self::Capacity(capacity) => format!("{capacity} cargo slots"),
        }
    }
}

impl Build {
    fn has_cargo_picker(self) -> bool {
        matches!(self, Self::Stock(_) | Self::NativeStock(_))
    }

    fn accepts_cargo(self, item: u32) -> bool {
        let mount = (item, game_hash("slotid_trunk"));
        if self.has_cargo_picker() {
            stock_choices().cargo_templates.values().any(|&template| template == mount)
        } else {
            self.recipe().children.iter().filter(|&&child| child == mount).count() == 1
        }
    }

    fn recipe_for_cargo(self, choice: Option<CargoChoice>) -> Result<Cow<'static, Recipe>, String> {
        let recipe = self.recipe();
        match (self.has_cargo_picker(), choice) {
            (false, None) | (true, Some(CargoChoice::None)) => Ok(Cow::Borrowed(recipe)),
            (true, Some(CargoChoice::Capacity(capacity))) => {
                let &(item, slot) = stock_choices().cargo_templates.get(&capacity)
                    .ok_or("Unknown cargo capacity.")?;
                if recipe.children.iter().any(|&(_, mount)| mount == slot) {
                    return Err("This build already has a cargo mount.".into());
                }
                let mut recipe = recipe.clone();
                recipe.offsets = (0..recipe.children.len())
                    .map(|i| recipe.child_offset(i) as usize)
                    .collect();
                let offset = recipe.offsets.iter().copied().max().unwrap_or(0);
                recipe.offsets.push(offset.checked_add(1).ok_or("Invalid cargo offset.")?);
                recipe.children.push((item, slot));
                Ok(Cow::Owned(recipe))
            }
            _ => Err("Choose cargo storage for this stock build.".into()),
        }
    }
}

fn cargo_picker(
    ui: &mut egui::Ui,
    choice: &mut Option<CargoChoice>,
    required_item: Option<u32>,
) -> bool {
    let before = *choice;
    let templates = &stock_choices().cargo_templates;
    if let Some(required) = required_item {
        *choice = templates.iter().find_map(|(&capacity, &(item, _))|
            (item == required).then_some(CargoChoice::Capacity(capacity)));
        match *choice {
            Some(value) => { ui.label(format!("Keep loaded trunk  ·  {}", value.label())); }
            None => { ui.label("This build can’t keep the loaded trunk."); }
        }
    } else {
        ui.horizontal_wrapped(|ui| {
            ui.label("Trunk space");
            ui.selectable_value(choice, Some(CargoChoice::None), "None");
            for &capacity in templates.keys() {
                let option = CargoChoice::Capacity(capacity);
                ui.selectable_value(choice, Some(option), format!("{capacity} slots"));
            }
        });
        if choice.is_none() {
            ui.weak("Choose trunk space to continue. In-game capacity is unverified.");
        }
    }
    before != *choice
}

fn native_stock() -> &'static [NativeStock] {
    static DATA: OnceLock<Vec<NativeStock>> = OnceLock::new();
    DATA.get_or_init(|| {
        let data = assembly::configurations();
        let mut builds = Vec::new();
        for (&model, rows) in data {
            let Some(base) = stock_choices().models.get(&model) else {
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
                builds.push(NativeStock { model, config: config.config, recipe });
            }
        }
        builds.sort_unstable_by(|a, b| a.recipe.title.cmp(&b.recipe.title));
        builds
    })
}

fn selectable_builds() -> Vec<Build> {
    let mut builds = all_builds();
    builds.extend(stock_choices().models.iter()
        .filter_map(|(&model, recipe)| new_stock_base(recipe).then_some(Build::Stock(model))));
    builds.extend((0..native_stock().len()).map(Build::NativeStock));
    builds.sort_unstable_by_key(|build| (build.group(), build.label(), build.recipe().name.as_str()));
    builds
}

fn all_builds() -> Vec<Build> {
    let mut builds: Vec<_> = stock_choices()
        .models
        .iter()
        .filter_map(|(&model, recipe)| (!new_stock_base(recipe)).then_some(Build::Stock(model)))
        .chain((0..specials().len()).map(Build::Special))
        .collect();
    builds.sort_unstable_by_key(|b| (b.group(), b.label()));
    builds
}
type AppearanceRow = (u32, &'static str, &'static [u32]);

fn appearance_rows() -> &'static [AppearanceRow] {
    static ROWS: OnceLock<Vec<AppearanceRow>> = OnceLock::new();
    ROWS.get_or_init(|| {
        let builds = all_builds();
        let names: HashSet<_> = builds.iter().map(|build| (build.model(), build.label())).chain(detached_emergency_appearance().map(|(m,n,_)| (m,n))).collect();
        builds.into_iter().map(|build| (build.model(), build.label(), build.recipe().parts.as_slice()))
            .chain(detached_emergency_appearance())
            .chain(native_appearance::configurations().filter(|(model, name, _)| !names.contains(&(*model, *name))))
            .collect()
    })
}

pub(super) fn glass_sources() -> impl Iterator<Item = AppearanceRow> {
    appearance_rows().iter().copied()
}

pub(super) fn model_appearance(model: u32) -> &'static [AppearanceRow] {
    static BY_MODEL: OnceLock<HashMap<u32, Vec<AppearanceRow>>> = OnceLock::new();
    BY_MODEL.get_or_init(|| {
        let mut index = HashMap::<u32, Vec<AppearanceRow>>::new();
        for row in glass_sources() {
            index.entry(row.0).or_default().push(row);
        }
        index
    }).get(&model).map(Vec::as_slice).unwrap_or_default()
}

#[test]
fn indexed_appearance_keeps_every_reference_in_order() {
    let builds = all_builds();
    let expected: Vec<_> = builds.iter().map(|b| (b.model(), b.label(), b.recipe().parts.as_slice()))
        .chain(detached_emergency_appearance())
        .chain(native_appearance::configurations().filter(|(model, name, _)| {
            !detached_emergency_appearance().any(|(m,n,_)|m==*model && n==*name) && !builds.iter().any(|b| b.model() == *model && b.label() == *name)
        })).collect();
    assert!(glass_sources().eq(expected.iter().copied()));
    for model in expected.iter().map(|row| row.0).collect::<HashSet<_>>() {
        assert!(model_appearance(model).iter().eq(expected.iter().filter(|row| row.0 == model)));
    }
}

pub(super) fn livery_sources()
-> impl Iterator<Item = (u32, &'static str, &'static [u32], Option<u32>)> {
    let builds = all_builds();
    let names: HashSet<_> = builds.iter().map(|build| (build.model(), build.label())).chain(detached_emergency_appearance().map(|(m,n,_)| (m,n))).collect();
    builds.into_iter().map(|build| {
        let recipe = build.recipe();
        let slot = game_hash(&format!("slotid_vmod_{}_base_livery", recipe.name));
        let item = recipe.children.iter().find(|(_, mount)| *mount == slot).map(|(item, _)| *item);
        (build.model(), build.label(), recipe.parts.as_slice(), item)
    }).chain(native_appearance::liveries().filter(move |(model, name, _, _)| !names.contains(&(*model, *name))))
}

#[cfg(any(test, feature = "ui-capture"))]
pub(super) fn glass_examples(
    eligible: impl Fn(u32, &[u32]) -> bool,
) -> impl Iterator<Item = (&'static str, Save, u64)> {
    #[cfg(all(test, feature = "private-comparison-tests"))]
    let builds = legacy_appearance_builds();
    #[cfg(not(all(test, feature = "private-comparison-tests")))]
    let builds = all_builds();
    builds.into_iter().filter_map(move |b| {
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
    legacy_appearance_builds().into_iter().filter_map(|b| {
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
    native_appearance::standard(model)
        .or_else(|| stock_appearance_recipe(model).map(|recipe| recipe.parts.as_slice()))
}

#[cfg(test)]
pub(super) fn paint_samples() -> impl Iterator<Item = (&'static str, Record)> {
    legacy_appearance_builds().into_iter().map(|build| {
        let recipe = build.recipe();
        let value = vehicle_record(build.model(), recipe, 101, *b"VC1  001", 2);
        (
            build.label(),
            Record::parse(0, &value, build.model(), &recipe.name).unwrap(),
        )
    })
}

pub(super) fn recipe_has_mount(model: u32, item: u32, slot: u32) -> bool {
    native_appearance::has_mount(model, item, slot)
        || all_builds().into_iter().any(|build| build.model() == model && build.recipe().children.contains(&(item, slot)))
}

pub(super) fn recipe_has_word(model: u32, word: u32) -> bool {
    native_appearance::has_word(model, word)
        || stock_appearance_recipe(model).is_some_and(|recipe| recipe.parts.contains(&word))
        || specials().iter().chain(assembly::native_emergency_appearance())
            .any(|entry| entry.model == model && entry.recipe.parts.contains(&word))
}

pub(super) fn mounted_recipe_items(model: u32, slot: u32) -> impl Iterator<Item = (u32, &'static str)> {
    native_appearance::mounted_items(model, slot).chain(all_builds().into_iter()
        .filter(move |build| build.model() == model).flat_map(move |build| {
            build.recipe().children.iter().filter_map(move |&(item, mount)| (mount == slot).then_some((item, build.label())))
        }))
}

fn build_picker(
    ui: &mut egui::Ui,
    id: &str,
    builds: &[Build],
    search: &mut String,
    category: &mut Option<&'static str>,
    selection: &mut Option<Build>,
    shared_search: bool,
) {
    use crate::studio_ui as skin;
    ui.push_id(id, |ui| {
        ui.horizontal_wrapped(|ui| {
            if !shared_search {
                skin::search_field(ui, search, "Search vehicles and special builds…", 330.);
            }
            let groups: std::collections::BTreeSet<_> = builds.iter().map(|build| build.group()).collect();
            if skin::pill(ui, category.is_none(), "All build types", "").clicked() {
                *category = None;
            }
            for group in groups {
                if skin::pill(ui, *category == Some(group), group, "").clicked() {
                    *category = Some(group);
                }
            }
        });
        let query = normalize_search(search);
        let terms: Vec<_> = query.split_whitespace().map(SearchTerm::new).collect();
        let matches: Vec<_> = builds
            .iter()
            .copied()
            .filter(|b| category.is_none_or(|group| group == b.group()) && b.matches(&terms))
            .collect();
        if selection.is_some_and(|b| !matches.contains(&b)) {
            *selection = None;
        }
        if matches.is_empty() {
            ui.weak(if shared_search && !query.trim().is_empty() && draft_picker::has_match(&query) {
                "No ready builds. Choose Configurations above to build this model."
            } else {
                "No matching builds. Try another model or clear the search."
            });
            return;
        }
        ui.label(format!("{} matching builds", matches.len()));
        let room = (ui.available_height() - 12.).clamp(150., 520.);
        skin::tile_grid(ui, "builds", matches.len(), 268., skin::VEHICLE_HEIGHT, room, |ui, i, width| {
            let build = matches[i];
            if skin::vehicle_tile(ui, width, build.model(), build.picker_label(), build.group(), *selection == Some(build)).clicked() {
                *selection = Some(build);
            }
        });
    });
}

pub(super) fn special_paint_reference(
    model: u32, parts: &[u32],
) -> Option<(&'static str, &'static [u32])> {
    native_appearance::special_reference(model, parts)
}

#[path = "garage_parking.rs"]
mod parking;

struct Shop {
    properties: HashMap<u32, parking::Property>,
}
fn shop() -> &'static Shop {
    static SHOP: OnceLock<Shop> = OnceLock::new();
    SHOP.get_or_init(|| Shop { properties: parking::catalogue() })
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Space {
    property: u32,
    bay: u64,
    bay_item: u32,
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
    available_spaces(save, inv, None)
}

// A replacement may reclaim only the selected vehicle's own reservation.
// The ordinary Add writer checks the space again after the staged removal.
fn available_spaces(save: &Save, inv: &Inventory, replacing: Option<u64>) -> Result<Choices, String> {
    #[cfg(test)]
    let models = (|| -> Result<_, String> {
        let discovered = listed(save).unwrap_or_default();
        let owned: HashSet<_> = inv
            .rows
            .values()
            .filter(|r| r.list == 1)
            .map(|r| r.item)
            .collect();
        let mut models: Vec<_> = stock_choices()
            .models
            .iter()
            .filter(|(_, r)| discovered.contains(&r.listed) && !owned.contains(&r.item))
            .map(|(&m, _)| m)
            .collect();
        models.sort_unstable_by_key(|m| (&stock_choices().models[m].title, *m));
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
    for row in inv.rows.values().filter(|r| r.list == 1 && Some(r.guid) != replacing) {
        let prop = id(&props[row.pos]).ok_or(LAYOUT)?;
        let spot = id(&parked[row.pos]).ok_or(LAYOUT)?;
        // Also reserve a delivery/edition car parked here from outside this bay.
        reserved.insert((prop, spot));
    }
    let mut storage_rows = inv.rows.values()
        .filter(|r| r.list == 0 && r.item == game_hash("property_storage"));
    let storage = storage_rows.next().ok_or(LAYOUT)?;
    if storage_rows.next().is_some() {
        return Err("Multiple property inventories were found.".into());
    }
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
                    r.list == 0 && garage.writable_capacity(r.item).is_some() && r.slot == game_hash("slotid_garage")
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
        if bays.next().is_some() || bay.slot != game_hash("slotid_garage") {
            continue;
        }
        let Some(capacity) = garage.writable_capacity(bay.item) else {
            continue;
        };
        for (index, spot) in spot_ids().into_iter().take(capacity).enumerate() {
            if !reserved.contains(&(prop.item, spot))
                && !inv
                    .rows
                    .values()
                    .any(|r| r.parent == bay.guid && r.slot == spot && Some(r.guid) != replacing)
            {
                spaces.push(Space {
                    property: prop.item,
                    bay: bay.guid,
                    bay_item: bay.item,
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
    if !stock_choices().models.contains_key(&model) {
        return Err("No verified stock recipe.".into());
    }
    if !listed(save)?.contains(&stock_choices().models[&model].listed) {
        return Err("Unlisted model.".into());
    }
    create_build_with_cargo(save, space, Build::Stock(model), plate, Some(legacy_stock_cargo(model)))
}
#[cfg(any(test, feature = "ui-capture"))]
fn create_build(save: &mut Save, space: Space, build: Build, plate: &str) -> Result<u64, String> {
    #[cfg(test)]
    let cargo = match build {
        Build::Stock(model) => Some(legacy_stock_cargo(model)),
        Build::NativeStock(_) => Some(CargoChoice::None),
        _ => None,
    };
    #[cfg(not(test))]
    let cargo = build.has_cargo_picker().then_some(CargoChoice::None);
    create_build_with_cargo(save, space, build, plate, cargo)
}

fn create_build_with_cargo(
    save: &mut Save,
    space: Space,
    build: Build,
    plate: &str,
    cargo: Option<CargoChoice>,
) -> Result<u64, String> {
    let source = draft_bridge::WriterChoice::Catalogue(build, cargo);
    create_with_recipe(save, space, source.model(), plate, || source.materialize())
}

#[cfg(test)]
fn create_with_draft(save: &mut Save, space: Space, draft: &draft_bridge::PreparedDraft, plate: &str) -> Result<u64, String> {
    create_bound_draft(save, space, 0, draft, plate)
}

fn create_bound_draft(
    save: &mut Save, space: Space, document: u64, draft: &draft_bridge::PreparedDraft, plate: &str,
) -> Result<u64, String> {
    let source = draft_bridge::WriterChoice::Draft(draft, document);
    source.authorize(save)?;
    create_with_recipe(save, space, source.model(), plate, || source.materialize())
}

fn occupied_identifier_block(used: &HashSet<u64>, first: u64, last: u64) -> bool {
    let interval = first..=last;
    used.iter().any(|id| interval.contains(id))
}

fn create_with_recipe<'a>(
    save: &mut Save, space: Space, model: u32, plate: &str,
    materialize: impl FnOnce() -> Result<Cow<'a, Recipe>, String>,
) -> Result<u64, String> {
    let (inv, before) = garage(save)?;
    let options = choices(save, &inv)?;
    if !options.spaces.contains(&space) {
        return Err("This parking space is occupied or unavailable.".into());
    }
    let rec = materialize()?;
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
    if occupied_identifier_block(&inv.used_guids, guid, last) {
        return Err("The new vehicle identifiers overlap an existing item.".into());
    }
    let mut tracked = HashSet::new();
    if save.section_bytes(TRACKING).is_some() {
        collect_numbers(&save.section_json(TRACKING)?, &mut tracked);
    }
    let mut serials = tracked.clone();
    serials.extend(super::shop_links::reserved_items());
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
    let record = vehicle_record(model, &rec, key, plate, footer);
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
    cargo: Option<CargoChoice>,
    search: String,
    category: Option<&'static str>,
    builds: Vec<Build>,
    space: Option<Space>,
    tab: draft_picker::BuildTab,
    manual: manual_special::Panel,
    emergency: manual_special::native_emergency::Picker,
    draft_picker: draft_picker::Picker,
    composed: bool,
    message: String,
}
impl Panel {
    pub(super) fn added_composed(&self) -> bool { self.composed }
    pub(super) fn show(&mut self, ui: &mut egui::Ui, save: &mut Save, cars: &[Car], document: Option<u64>) -> Option<u64> {
        self.composed = false;
        let mut created = None;
        ui.collapsing("Add a vehicle", |ui| {
            if self.revision != Some(save.revision()) {
                self.revision = Some(save.revision());
                self.options = Some(Inventory::parse(save).and_then(|inv| choices(save, &inv)));
                self.build = None;
                self.cargo = None;
                self.tab = draft_picker::BuildTab::Ready;
                self.search.clear();
                self.category = None;
                self.builds = selectable_builds();
                self.space = None;
                self.message.clear();
            }
            draft_picker::search_bar(ui, &mut self.search, &mut self.tab, document.is_some());
            if self.tab == draft_picker::BuildTab::Local {
                created = self.manual.show_add(ui, save, cars, &mut self.search);
                self.composed = created.is_some();
                return;
            }
            let opts = match &self.options {
                Some(Ok(opts)) => opts,
                Some(Err(e)) => {
                    ui.label(e);
                    return;
                }
                None => return,
            };
            if opts.spaces.is_empty() && self.tab != draft_picker::BuildTab::Emergency {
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
            if !opts.spaces.is_empty() {
                ui.label("Parking space");
                let parking = egui::ComboBox::from_id_salt("garage-add-space")
                .width(ui.available_width().clamp(80.0, 345.0))
                .truncate()
                .selected_text(self.space.map(space_label).unwrap_or_else(|| "Choose a parking space".into()))
                .show_ui(ui, |ui| {
                    for &s in &opts.spaces {
                        if ui.selectable_value(&mut self.space, Some(s), space_label(s)).changed() { self.message.clear(); }
                    }
                });
                if let Some(destination) = self.space {
                    parking.response.on_hover_text(space_label(destination));
                }
            }
            if self.tab == draft_picker::BuildTab::Emergency {
                use manual_special::native_emergency::Outcome;
                match self.emergency.show_add(ui, save, self.space, cars, &self.search, &mut self.manual) {
                    Outcome::Pending => {}
                    Outcome::Local => {
                        self.tab = draft_picker::BuildTab::Local;
                        self.search.clear();
                    }
                    Outcome::Staged(guid) => { self.composed = true; created = Some(guid); }
                }
                return;
            }
            let Some(destination) = self.space else { return };
            if let Some(document) = document {
                if self.tab == draft_picker::BuildTab::Configuration {
                    ui.push_id("compose-add", |ui| {
                        let location = draft_picker::Destination::Add(destination);
                        self.draft_picker.show_filtered(ui, save, document, location, &mut self.search);
                        let Some(draft) = self.draft_picker.prepared(save, document, location) else { return };
                        let plates: HashSet<_> = cars.iter().map(|car| car.record.plate()).collect();
                        let Some(plate) = (1..1000).map(|number| format!("VC1  {number:03}")).find(|plate| !plates.contains(plate)) else { return };
                        ui.weak(format!("Parking space: {} · plate {plate}", space_label(destination)));
                        if ui.button("Add composed vehicle").clicked() {
                            match create_bound_draft(save, destination, document, draft, &plate) {
                                Ok(guid) => { self.composed = true; created = Some(guid); }
                                Err(error) => self.message = error,
                            }
                        }
                        if !self.message.is_empty() { ui.label(&self.message); }
                    });
                    return;
                }
            }
            let previous = self.build;
            build_picker(
                ui,
                "garage-add-build",
                &self.builds,
                &mut self.search,
                &mut self.category,
                &mut self.build,
                true,
            );
            if self.build != previous {
                self.message.clear();
                self.cargo = None;
            }
            let Some(build) = self.build else { return };
            if build.has_cargo_picker() {
                if cargo_picker(ui, &mut self.cargo, None) { self.message.clear(); }
            }
            if build.group() != "Stock models" || new_stock_base(build.recipe()) {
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
                let ready = !build.has_cargo_picker() || self.cargo.is_some();
                if ui.add_enabled(ready, egui::Button::new("Add to parking space")).clicked() {
                    match create_build_with_cargo(save, destination, build, &plate, self.cargo) {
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
fn legacy_stock_cargo(model: u32) -> CargoChoice {
    match stock_choices().models[&model].name.as_str() {
        "impaler6" => CargoChoice::Capacity(4),
        "vivanite" => CargoChoice::Capacity(6),
        _ => CargoChoice::None,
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
    fn search_builds(text: &str) -> Vec<Build> {
        let query = normalize_search(text);
        let terms: Vec<_> = query.split_whitespace().map(SearchTerm::new).collect();
        selectable_builds().into_iter().filter(|b| b.matches(&terms)).collect()
    }

    #[test]
    fn picker_search_distinguishes_model_keys_and_preserves_the_legacy_dorado_alias() {
        let (menu, backing) = draft_bridge::backing().unwrap();
        let find = |query| draft_picker::matching_models(query, menu, backing);
        let vans: Vec<_> = find("Ambulance").into_iter().filter(|key| backing.models[key].title.as_deref() == Some("Ambulance")).collect();
        assert_eq!(vans.len(), 2);
        assert_ne!(draft_picker::model_label(&backing.models[&vans[0]]), draft_picker::model_label(&backing.models[&vans[1]]));
        for key in &vans {
            assert!(draft_picker::model_label(&backing.models[key]).ends_with(&backing.models[key].name));
        }
        assert_eq!(find("ambulance2"), vec![game_hash("ambulance2")]);
        let dorado = Build::Stock(game_hash("dorado"));
        assert_eq!(dorado.picker_label(), "Dorado");
        assert!(search_builds("Dorado '00").contains(&dorado));
        assert!(search_builds("DORADO ’00").contains(&dorado));
    }

    #[test]
    fn picker_search_matches_native_configuration_ids_in_each_radix() {
        let index = native_stock().iter().position(|row| row.recipe.name == "elegy").unwrap();
        let build = Build::NativeStock(index);
        let config = native_stock()[index].config;
        for id in [format!("{config:08X}"), format!("0X{config:08X}"), config.to_string()] {
            assert!(search_builds(&format!("elegy {id}")).contains(&build), "{id}");
        }
        assert!(!search_builds(&format!("elegy 0x{:08X}", config ^ 1)).contains(&build));
        assert!(!search_builds("elegy 0xnot-a-number").contains(&build));
    }

    #[test]
    fn native_stock_choices_form_checksummed_records_and_park_in_the_practice_garage() {
        let native = native_stock();
        let prior = |b: &NativeStock| build_digests().stock.contains_key(&b.model) || new_stock_base(&b.recipe);
        assert_eq!(native.len(), 2106);
        assert_eq!(native.iter().filter(|b| prior(b)).count(), 956);
        assert_eq!(
            native
                .iter()
                .filter(|b| prior(b))
                .map(|build| build.model)
                .collect::<HashSet<_>>()
                .len(),
            76
        );
        let mut names = HashSet::new();
        let mut coordinates = HashSet::new();
        for (index, choice) in native.iter().enumerate() {
            assert!(names.insert(&choice.recipe.title));
            assert!(coordinates.insert((choice.model, choice.config)));
            let build = Build::NativeStock(index);
            let recipe = build.recipe();
            let base = game_hash(&format!("{}_base_spec", recipe.name));
            let sources: Vec<_> = assembly::configurations()[&choice.model]
                .iter()
                .filter(|row| row.spec == base && row.config == choice.config)
                .collect();
            assert_eq!(sources.len(), 1, "{}", recipe.title);
            assert_eq!(sources[0].item, recipe.item, "{}", recipe.title);
            assert_eq!(sources[0].parts, recipe.parts, "{}", recipe.title);
            assert_eq!(models().get(&recipe.item).map(|&(model, _)| model), Some(choice.model));
            let value = vehicle_record(choice.model, recipe, 101, *b"VC1  001", 2);
            let record = Record::parse(0, &value, choice.model, &recipe.name).unwrap();
            assert!(sources[0].parts.iter().copied().filter(|&part| !is_fixed_plate_id(part)).eq(record.words()),
                "{}", recipe.title);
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
    fn additional_stock_models_require_an_explicit_cargo_choice() {
        for name in ["elegy", "lowline"] {
            let model = game_hash(name);
            let build = Build::Stock(model);
            let base = build.recipe();
            assert_eq!(base.name, name);
            let mut save = sample();
            let (inv, _) = garage(&save).unwrap();
            let space = choices(&save, &inv).unwrap().spaces[0];
            let original = save.bytes();
            assert!(create_build_with_cargo(&mut save, space, build, "VC1 001", None).is_err());
            assert!(create_build_with_cargo(
                &mut save, space, build, "VC1 001", Some(CargoChoice::Capacity(u32::MAX))
            ).is_err());
            assert_eq!(save.bytes(), original);
            for choice in std::iter::once(CargoChoice::None).chain(
                stock_choices().cargo_templates.keys().copied().map(CargoChoice::Capacity)
            ) {
                let mut with_cargo = save.clone();
                let guid = create_build_with_cargo(&mut with_cargo, space, build, "VC1 001", Some(choice)).unwrap();
                let (after, cars) = garage(&Save::load(&with_cargo.bytes()).unwrap()).unwrap();
                assert!(cars.iter().any(|c| c.guid == guid && c.model == model));
                let trunks: Vec<_> = after.rows.values()
                    .filter(|r| r.parent == guid && r.slot == game_hash("slotid_trunk"))
                    .map(|r| (r.item, r.slot))
                    .collect();
                match choice {
                    CargoChoice::None => assert!(trunks.is_empty()),
                    CargoChoice::Capacity(size) => assert_eq!(trunks, vec![stock_choices().cargo_templates[&size]]),
                }
            }
        }
    }

    #[test]
    fn all_offered_builds_form_checksummed_records() {
        let ready = selectable_builds();
        assert_eq!(ready.iter().copied().collect::<HashSet<_>>().len(), ready.len());
        let stock: HashSet<_> = ready.iter().filter_map(|&build| match build {
            Build::Stock(model) => Some(model),
            _ => None,
        }).collect();
        assert_eq!(stock, stock_choices().models.keys().copied().collect::<HashSet<_>>());
        let configurations: HashSet<_> = ready.iter().filter_map(|&build| match build {
            Build::NativeStock(index) => Some(index),
            _ => None,
        }).collect();
        assert_eq!(configurations, (0..native_stock().len()).collect::<HashSet<_>>());
        // The native configuration test separately checks every packed vector.
        for build in ready.into_iter().filter(|build| !matches!(build, Build::NativeStock(_))) {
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
        assert_eq!(stock_choices().models.len(), 149);
        assert_eq!(expected.len(), 75);
        for &model in expected.keys() {
            let rec = Build::Stock(model).recipe_for_cargo(Some(legacy_stock_cargo(model))).unwrap();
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
            let recipe = &stock_choices().models[&model];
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

#[cfg(test)]
fn legacy_source_add(
    save: &mut Save,
    space: Space,
    build: Build,
    plate: &str,
    cargo: Option<CargoChoice>,
) -> Result<u64, String> {
    let model = build.model();
    let (inv, before) = garage(save)?;
    let options = choices(save, &inv)?;
    if !options.spaces.contains(&space) {
        return Err("This parking space is occupied or unavailable.".into());
    }
    let rec = build.recipe_for_cargo(cargo)?;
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
    if occupied_identifier_block(&inv.used_guids, guid, last) {
        return Err("The new vehicle identifiers overlap an existing item.".into());
    }
    let mut tracked = HashSet::new();
    if save.section_bytes(TRACKING).is_some() {
        collect_numbers(&save.section_json(TRACKING)?, &mut tracked);
    }
    let mut serials = tracked.clone();
    serials.extend(super::shop_links::reserved_items());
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
    let record = vehicle_record(model, &rec, key, plate, footer);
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


#[path = "draft_bridge.rs"]
mod draft_bridge;

#[cfg(test)]
#[path = "bridge_writer_tests.rs"]
mod bridge_writer_tests;

#[path = "draft_picker.rs"]
mod draft_picker;

#[cfg(test)]
#[path = "document_tests.rs"]
mod document_tests;

#[path = "native_appearance.rs"]
mod native_appearance;
#[cfg(test)]
#[path = "retirement_tests.rs"]
mod retirement_tests;

pub(super) fn ordinary_livery_sources()
-> impl Iterator<Item = (u32, &'static str, &'static [u32], Option<u32>, bool)> {
    all_builds().into_iter().map(|build| {
        let recipe = build.recipe();
        let mount = game_hash(&format!("slotid_vmod_{}_base_livery", recipe.name));
        let item = recipe.children.iter().find(|(_, slot)| *slot == mount).map(|(item, _)| *item);
        (build.model(), build.label(), recipe.parts.as_slice(), item, true)
    }).chain(native_appearance::named_liveries().map(|(model, label, parts, item)| (model, label, parts, item, false)))
}

#[cfg(test)]
pub(super) fn legacy_appearance_builds() -> Vec<Build> {
    let mut builds: Vec<_> = stock_choices().models.iter().filter(|(model, recipe)| !new_stock_base(recipe) && !expanded().models.contains_key(model))
        .map(|(&model, _)| Build::Stock(model))
        .chain((0..legacy_specials().len()).map(Build::LegacySpecial))
        .chain(expanded().models.keys().copied().map(Build::ExpandedStock))
        .chain((0..expanded().specials.len()).map(Build::ExpandedSpecial)).collect();
    builds.sort_unstable_by_key(|build| (build.group(), build.label()));
    builds
}

#[cfg(test)]
pub(super) fn legacy_appearance_sources() -> impl Iterator<Item = (u32, &'static str, &'static [u32])> {
    legacy_appearance_builds().into_iter().map(|build| (build.model(), build.label(), build.recipe().parts.as_slice()))
}

#[cfg(test)]
pub(super) fn legacy_livery_sources() -> impl Iterator<Item = (u32, &'static str, &'static [u32], Option<u32>, bool)> {
    legacy_appearance_builds().into_iter().map(|build| {
        let recipe = build.recipe();
        let mount = game_hash(&format!("slotid_vmod_{}_base_livery", recipe.name));
        let item = recipe.children.iter().find(|(_, slot)| *slot == mount).map(|(item, _)| *item);
        (build.model(), build.label(), recipe.parts.as_slice(), item, true)
    })
}

#[cfg(test)]
pub(super) fn native_appearance_sample(model: u32, words: &[u32]) -> Option<(Save, u64)> {
    let mut save = Save::load(include_bytes!("../fixtures/garage-story.jsav")).ok()?;
    let guid = park_native_appearance_sample(&mut save, model, words, "AP 232")?;
    Some((save, guid))
}

#[cfg(test)]
pub(super) fn park_native_appearance_sample(save: &mut Save, model: u32, words: &[u32], plate: &str) -> Option<u64> {
    let space = *choices(save, &Inventory::parse(save).ok()?).ok()?.spaces.first()?;
    if let Some(build) = all_builds().into_iter().find(|build| build.model() == model && build.recipe().parts == words) {
        let cargo = build.has_cargo_picker().then_some(CargoChoice::None);
        return create_build_with_cargo(save, space, build, plate, cargo).ok();
    }
    let (_, backing) = draft_bridge::backing().ok()?;
    let ((_, _, _), native) = backing.configurations.range((model, 0, 0)..=(model, u32::MAX, u32::MAX))
        .find(|(_, row)| row.ordered_words == words)?;
    let recipe = Recipe {
        title: "Native appearance test vehicle".into(), name: backing.models[&model].name.clone(),
        item: native.item, listed: model, preset: native.preset, parts: words.to_vec(), children: vec![],
        offsets: vec![], equipped: vec![], group: String::new(),
    };
    let mut recipe = recipe;
    for item in std::iter::once(native.item).chain(backing.models[&model].item_choices.iter().copied().filter(|id| *id != native.item)) {
        recipe.item = item;
        if let Ok(guid) = create_with_recipe(save, space, model, plate, || Ok(Cow::Borrowed(&recipe))) {
            return Some(guid);
        }
    }
    None
}

#[cfg(test)]
#[path = "garage_manual_roof_tests.rs"]
mod manual_roof_tests;

#[cfg(test)]
pub(super) fn park_bridge_donor(save: &mut Save, model: u32, title: &str) -> Option<u64> {
    let build = legacy_appearance_builds().into_iter().find(|build| build.model() == model && build.label() == title)?;
    let space = *choices(save, &Inventory::parse(save).ok()?).ok()?.spaces.first()?;
    legacy_source_add(save, space, build, "AP DNR", None).ok()
}

#[cfg(test)]
pub(super) fn bridge_donor_fixture() -> Save { replacement::bridge_donor_fixture() }

pub(super) fn packed_source(path: &std::path::Path, model: u32) -> Result<Vec<u32>, String> {
    draft_picker::packed_source(path, model)
}

pub(super) fn native_trial_layouts() -> impl Iterator<Item = (u32, u32, u32, &'static [u32])> {
    assembly::native_trial_layouts().map(|(model, row)| (model, row.spec, row.config, row.parts.as_slice()))
}

pub(super) fn native_trial_word(word: u32) -> bool {
    static KNOWN: OnceLock<HashSet<u32>> = OnceLock::new();
    KNOWN.get_or_init(|| {
        let mut words: HashSet<_> = native_trial_layouts().flat_map(|(_, _, _, parts)| parts.iter().copied()).collect();
        if let Ok((menu, _)) = draft_bridge::backing() {
            words.extend(menu.typed_parts.iter().map(|&(part, _)| part));
        }
        words
    }).contains(&word)
}

#[cfg(test)]
#[path = "garage_lost_factory_body_tests.rs"]
mod lost_factory_body_tests;

pub(super) use assembly::related_paint_layouts;

#[cfg(test)]
#[path = "garage_cargo_ui_tests.rs"]
mod cargo_ui_tests;
pub(super) use manual_special::{LocalAppearance, local_appearance};

pub(super) fn detached_emergency_appearance() -> impl Iterator<Item = (u32, &'static str, &'static [u32])> {
    assembly::native_emergency_appearance().iter()
        .map(|row| (row.model, row.title.as_str(), row.recipe.parts.as_slice()))
}

#[cfg(test)]
#[path = "emergency_candidate_tests.rs"]
mod emergency_candidate_tests;

#[cfg(test)]
pub(super) fn write_oracle_pane_config(model: u32, words: &[u32], path: &std::path::Path) -> Result<(), String> {
    draft_picker::write_oracle_pane_config(model,words,path)
}

#[cfg(test)]
pub(super) fn add_oracle_glass_donor_room(save: &mut Save) -> Result<(), String> {
    let property = 0x3a65_e599;
    let garage = shop().properties.get(&property).ok_or(LAYOUT)?;
    let bay_item = game_hash("garage_01");
    let inventory = Inventory::parse(save)?;
    let storage = inventory.rows.values().find(|row| row.list == 0 && row.item == game_hash("property_storage"))
        .ok_or(LAYOUT)?.guid;
    if inventory.rows.values().any(|row| row.parent == storage && row.item == property) {
        return Err(LAYOUT.into());
    }
    let append = |save: &mut Save, parent: u64, slot: &str, item: u32| -> Result<u64, String> {
        let inv = Inventory::parse(save)?;
        let guid = inv.free_guid()?;
        inv.add_part(save,parent,game_hash(slot),item)?;
        Ok(guid)
    };
    let root = append(save,storage,"slotid_property",property)?;
    let regular = append(save,root,"slotid_garage_container",garage.container)?;
    append(save,regular,"slotid_garage",bay_item)?;
    let ambient = append(save,root,"slotid_garage_container_ambient",garage.container)?;
    append(save,ambient,"slotid_garage",bay_item)?;
    Ok(())
}

#[cfg(test)]
pub(super) fn park_oracle_glass_donor(save: &mut Save, model: u32, title: &str) -> Result<u64, String> {
    let build = legacy_appearance_builds().into_iter().find(|build| build.model() == model && build.label() == title)
        .ok_or_else(|| format!("Missing historical witness {title}"))?;
    let space = *choices(save, &Inventory::parse(save)?)?.spaces.first().ok_or("Missing synthetic donor bay")?;
    let cargo = build.has_cargo_picker().then_some(CargoChoice::None);
    legacy_source_add(save, space, build, "AP DNR", cargo)
}

#[cfg(test)]
#[path = "garage_stock_appearance_tests.rs"]
mod stock_appearance_255;

#[cfg(test)]
#[path = "garage_buffalo_lowline_ui_tests.rs"]
mod buffalo_lowline_ui_tests;

#[path = "related_paint_omission.rs"]
mod related_paint_omission;
pub(super) use related_paint_omission::related_paint_omission;

#[cfg(test)]
#[test]
fn occupied_identifier_block_checks_occupied_items_and_keeps_inclusive_boundaries() {
    let used = HashSet::from([8, 12, 40]);
    assert!(!occupied_identifier_block(&used, 13, 39));
    assert!(occupied_identifier_block(&used, 12, 39));
    assert!(occupied_identifier_block(&used, 13, 40));
    assert!(occupied_identifier_block(&used, 9, 13));
    assert!(!occupied_identifier_block(&used, 41, u64::MAX));
}

pub(super) fn native_component_slot(word: u32) -> Option<u32> {
    manual_special::component_slot(word)
}
