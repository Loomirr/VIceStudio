//! Resolve each catalogue choice against its own model, specification and configuration.
//! Selections and unverified fields remain explicit in the three compatibility tables.
use super::{HashMap, NativeConfiguration, OnceLock, Recipe, game_hash, is_fixed_plate_id};
use serde::Deserialize;

// The base spec is a game key. Look up the engine name and inventory item
// together so a preset cannot inject a different name for generated mounts.
#[derive(Clone, Copy)]
struct ModelBase {
    spec: u32,
    model: u32,
    name: &'static str,
    item: u32,
}

fn model_bases() -> &'static HashMap<u32, ModelBase> {
    static BASES: OnceLock<HashMap<u32, ModelBase>> = OnceLock::new();
    BASES.get_or_init(|| {
        let rows: HashMap<u32, (u32, &'static str, u32)> =
            serde_json::from_str(include_str!("../assets/garage-model-bases.json"))
                .expect("native vehicle bases");
        rows.into_iter()
            .map(|(spec, (model, name, item))| {
                assert_eq!(game_hash(name), model);
                assert_eq!(game_hash(&format!("{name}_base_spec")), spec);
                assert_ne!(item, 0);
                (spec, ModelBase { spec, model, name, item })
            })
            .collect()
    })
}

pub(in super::super) fn native_model_names() -> impl Iterator<Item = &'static str> {
    model_bases().values().map(|base| base.name)
}

// The base kit may have a more specific name than the factory model.
// Never apply this to emergency builds, named variants or mission presets.
fn base_kit_label(base: ModelBase) -> Option<String> {
    static LABELS: OnceLock<HashMap<u32, &'static str>> = OnceLock::new();
    let labels = LABELS.get_or_init(|| {
        let mut names = HashMap::new();
        for row in include_str!("../assets/garage-kit-labels.tsv").lines() {
            let (id, title) = row.split_once('\t').expect("base kit label");
            let spec = u32::from_str_radix(id, 16).expect("base kit specification");
            assert!(model_bases().contains_key(&spec));
            assert!(!title.is_empty() && title.trim() == title && !title.contains('\t'));
            assert!(names.insert(spec, title).is_none(), "duplicate base label");
        }
        names
    });
    labels.get(&base.spec).map(|s| (*s).to_owned())
}

pub(in super::super) fn native_equipment_identity(
    item: u32,
    record: &super::Value,
) -> Option<(u32, &'static str)> {
    let mut matches = model_bases().values().filter(|b| b.item == item);
    let base = matches.next()?;
    if matches.next().is_some() || super::super::models().contains_key(&item) {
        return None;
    }
    super::Record::parse(0, record, base.model, base.name)?;
    Some((base.model, base.name))
}

impl<'de> Deserialize<'de> for ModelBase {
    fn deserialize<D: serde::Deserializer<'de>>(input: D) -> Result<Self, D::Error> {
        let spec = u32::deserialize(input)?;
        model_bases().get(&spec).copied()
            .ok_or_else(|| serde::de::Error::custom("unknown vehicle base"))
    }
}

#[derive(Deserialize)]
struct Additions {
    extra: HashMap<u32, Vec<NativeConfiguration>>,
    police: HashMap<u32, u32>,
    names: HashMap<u32, String>,
    kits: HashMap<u32, Vec<(u32, u32, String)>>,
}

fn additions() -> &'static Additions {
    static CATALOGUE: OnceLock<Additions> = OnceLock::new();
    CATALOGUE.get_or_init(|| {
        serde_json::from_str(include_str!("../assets/factory-additions.json"))
            .expect("vehicle configuration supplements")
    })
}

// This must never call shop(). It is shared by the stock loader and alternate builds.
pub(super) fn configurations() -> &'static HashMap<u32, Vec<NativeConfiguration>> {
    static STOCK: OnceLock<HashMap<u32, Vec<NativeConfiguration>>> = OnceLock::new();
    STOCK.get_or_init(|| {
        serde_json::from_str(include_str!("../assets/native-stock-configurations.json"))
            .expect("native stock vehicle configurations")
    })
}

// A custom build can share the complete ordering of its surviving parts
// with a native base configuration. Keep its preset and inventory policy
// separate from the factory row. Insertions use final, zero-based positions.
#[derive(Deserialize)]
#[cfg_attr(test, derive(serde::Serialize))]
#[serde(untagged)]
enum CustomParts {
    Explicit(Vec<u32>),
    Trim(Trim),
}

#[derive(Deserialize)]
#[cfg_attr(test, derive(serde::Serialize))]
#[serde(deny_unknown_fields)]
struct Trim {
    #[serde(default)]
    #[cfg_attr(test, serde(skip_serializing_if = "std::ops::Not::not"))]
    police: bool,
    config: u32,
    sha256: String,
    omit: Vec<u32>,
    insert: Vec<(usize, u32)>,
    #[serde(default)]
    #[cfg_attr(test, serde(skip_serializing_if = "Vec::is_empty"))]
    move_to_end: Vec<u32>,
}

impl Trim {
    fn resolve(&self, base: ModelBase) -> Result<Vec<u32>, &'static str> {
        use sha2::{Digest, Sha256};
        use std::collections::HashSet;

        // A service configuration supplies parts only. The destination model,
        // inventory identity, child mounts and preset still belong to this build.
        let spec = if self.police {
            game_hash(&format!("{}_police_spec", base.name))
        } else {
            base.spec
        };
        let mut rows = configurations()
            .get(&base.model)
            .into_iter()
            .chain(additions().extra.get(&base.model))
            .flatten()
            .filter(|row| (row.spec, row.config) == (spec, self.config));
        let row = rows.next().ok_or("missing base for custom build")?;
        if rows.next().is_some() {
            return Err("ambiguous base for custom build");
        }
        let mut parts = Vec::with_capacity(row.parts.len() + self.insert.len());
        let mut used = HashSet::new();
        let mut hash = Sha256::new();
        for word in row.parts.iter().copied().filter(|id| !is_fixed_plate_id(*id)) {
            if !used.insert(word) {
                return Err("duplicate factory component");
            }
            hash.update(word.to_le_bytes());
            parts.push(word);
        }
        if format!("{:x}", hash.finalize()) != self.sha256 {
            return Err("factory parts changed for custom build");
        }
        let omit: HashSet<_> = self.omit.iter().copied().collect();
        if omit.len() != self.omit.len() || !omit.is_subset(&used) || omit.len() == used.len() {
            return Err("invalid factory exclusions");
        }
        let moved: HashSet<_> = self.move_to_end.iter().copied().collect();
        if moved.len() != self.move_to_end.len() || !moved.is_subset(&used)
            || !moved.is_disjoint(&omit)
        {
            return Err("invalid factory part movement");
        }
        parts.retain(|w| !omit.contains(w) && !moved.contains(w));
        parts.extend_from_slice(&self.move_to_end);
        let mut previous = None;
        for &(pos, word) in &self.insert {
            if previous.is_some_and(|p| pos <= p)
                || pos > parts.len()
                || is_fixed_plate_id(word)
                || !used.insert(word)
            {
                return Err("invalid custom part placement");
            }
            parts.insert(pos, word);
            previous = Some(pos);
        }
        Ok(parts)
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Plan {
    base: ModelBase,
    title: Option<String>,
    item: Option<u32>,
    listed: Option<u32>,
    preset: Option<u32>,
    parts: Option<CustomParts>,
    factory: Option<(u32, u32)>,
    #[serde(default)]
    prefer_base: bool,
    #[serde(default)]
    kit_title: bool,
    wear_at: Option<usize>,
    children: Vec<u32>,
    #[serde(default)]
    offsets: Vec<usize>,
    #[serde(default)]
    equipped: Option<Vec<usize>>,
    #[serde(default)]
    group: String,
}

/// A base car has no mission preset or numbered kit. Its mounts start with
/// the five clean wear records, followed by the optional cargo container.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct StockChoice {
    base: ModelBase,
    trunk: Option<u32>,
}

// VIce's selection preference, independent of archive iteration order.
// This is a choice among complete builds, never a paint edit.
pub(super) fn default_configuration(rows: &[NativeConfiguration], spec: u32) -> Result<u32, &'static str> {
    let mut selected = None;
    let mut seen = std::collections::HashSet::new();
    for row in rows.iter().filter(|row| row.spec == spec) {
        if !seen.insert(row.config) {
            return Err("ambiguous base configuration");
        }
        let colour = row.colour.ok_or("missing base configuration colour")?;
        let rank = (colour != 0xff020202, row.config);
        selected = Some(selected.map_or(rank, |best| rank.min(best)));
    }
    selected.map(|(_, id)| id).ok_or("no base configuration")
}

// An item's native slot type is a read-only identity. It says nothing about
// whether this model offers the part, nor whether the player owns it.
fn mount_types() -> &'static HashMap<u32, &'static str> {
    static INDEX: OnceLock<HashMap<u32, &'static str>> = OnceLock::new();
    INDEX.get_or_init(|| {
        let groups: HashMap<&'static str, Vec<u32>> =
            serde_json::from_str(include_str!("../assets/garage-item-mounts.json"))
                .expect("native inventory mount types");
        let mut result = HashMap::new();
        for (suffix, items) in groups {
            assert!(matches!(suffix, "@registration" | "@trunk")
                || !suffix.is_empty() && suffix.bytes().all(|c| c.is_ascii_lowercase()
                    || c.is_ascii_digit() || c == b'_'));
            assert!(!items.is_empty());
            for item in items {
                assert!(item != 0 && result.insert(item, suffix).is_none());
            }
        }
        result
    })
}

fn inventory_mount(model: &str, item: u32) -> Result<u32, &'static str> {
    let suffix = *mount_types().get(&item).ok_or("no unique native vehicle mount")?;
    Ok(match suffix {
        "@registration" => game_hash("slotid_registration"),
        "@trunk" => game_hash("slotid_trunk"),
        _ => game_hash(&format!("slotid_vmod_{model}_base_{suffix}")),
    })
}

// Expanded menus equip the native registration child at its final position.
fn registration_equipped(children: &[(u32, u32)]) -> Vec<usize> {
    let registration_mount = game_hash("slotid_registration");
    children.iter().enumerate().filter_map(|(index, &(item, mount))| {
        (mount == registration_mount && mount_types().get(&item) == Some(&"@registration"))
            .then_some(index)
    }).collect()
}

pub(in super::super) fn fitted_label(model: &str, item: u32, mount: u32) -> Option<String> {
    if inventory_mount(model, item).ok()? != mount {
        return None;
    }
    Some(match *mount_types().get(&item)? {
        "@registration" => "Vehicle registration".into(),
        "@trunk" => "Trunk".into(),
        "stickers_windscreen_sunstrip" => "Windshield sun strip".into(),
        "lightmod_neonlight_side" => "Side neon lights".into(),
        "lightmod_neonlight_front" => "Front neon lights".into(),
        "lightmod_neonlight_back" => "Rear neon lights".into(),
        "livery_layer_2" => "Second livery layer".into(),
        "kits" => "Vehicle kit".into(),
        other => {
            let mut words = other.replace('_', " ");
            words[..1].make_ascii_uppercase();
            words
        }
    })
}

impl StockChoice {
    fn resolve(self, model: u32) -> Result<Recipe, &'static str> {
        if self.base.model != model {
            return Err("wrong model in base selection");
        }
        if self.trunk.is_some_and(|i| mount_types().get(&i) != Some(&"@trunk")) {
            return Err("invalid cargo mount");
        }
        let base = self.base.spec;
        let rows = configurations().get(&model).ok_or("missing base model")?;
        let config = default_configuration(rows, base)?;
        Recipe::try_from(Plan {
            base: self.base,
            title: base_kit_label(self.base),
            item: None,
            listed: Some(model),
            preset: Some(0),
            parts: None,
            factory: Some((base, config)),
            prefer_base: false,
            kit_title: false,
            wear_at: Some(0),
            children: self.trunk.into_iter().collect(),
            offsets: vec![],
            equipped: None,
            group: String::new(),
        })
    }
}

// Bind only the spec and its display name. Resolve all inventory and component
// records using the same validated game configuration as the other menus.
pub(super) fn native_choices<'de, D: serde::Deserializer<'de>>(
    input: D,
) -> Result<HashMap<u32, Recipe>, D::Error> {
    let entries = HashMap::<u32, (ModelBase, String)>::deserialize(input)?;
    entries.into_iter().map(|(model, (base, title))| {
        if title.trim().is_empty() {
            return Err(serde::de::Error::custom("missing stock model name"));
        }
        let mut recipe = StockChoice { base, trunk: None }.resolve(model)
            .map_err(serde::de::Error::custom)?;
        recipe.title = title;
        Ok((model, recipe))
    }).collect()
}

#[cfg(test)]
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct ExpandedSource {
    #[serde(deserialize_with = "expanded_models")]
    models: HashMap<u32, Plan>,
    specials: Vec<Variant>,
}

fn unique_model_base(
    model: u32,
    entries: impl IntoIterator<Item = ModelBase>,
) -> Result<ModelBase, &'static str> {
    let mut matches = entries.into_iter().filter(|base| base.model == model);
    let base = matches.next().ok_or("missing native model base")?;
    if matches.next().is_some() {
        return Err("ambiguous native model base");
    }
    Ok(base)
}

fn plan_for_model(model: u32, mut raw: serde_json::Value) -> Result<Plan, String> {
    let base = unique_model_base(model, model_bases().values().copied())?;
    let fields = raw.as_object_mut().ok_or("expected model plan object")?;
    if fields.contains_key("base") {
        return Err("model plan cannot override its native base".into());
    }
    fields.insert("base".into(), serde_json::json!(base.spec));
    serde_json::from_value(raw).map_err(|error| error.to_string())
}

#[cfg(test)]
fn expanded_models<'de, D: serde::Deserializer<'de>>(
    input: D,
) -> Result<HashMap<u32, Plan>, D::Error> {
    HashMap::<u32, serde_json::Value>::deserialize(input)?
        .into_iter()
        .map(|(model, raw)| {
            let plan = plan_for_model(model, raw).map_err(serde::de::Error::custom)?;
            Ok((model, plan))
        })
        .collect()
}

#[derive(Deserialize)]
pub(super) struct SpecialSource {
    model: u32,
    title: String,
    recipe: serde_json::Value,
}

impl TryFrom<SpecialSource> for super::Special {
    type Error = String;

    fn try_from(source: SpecialSource) -> Result<Self, Self::Error> {
        let plan = plan_for_model(source.model, source.recipe)?;
        if plan.listed != Some(source.model) {
            return Err("dedicated build has wrong listed model".into());
        }
        let recipe = Recipe::try_from(plan)?;
        Ok(Self { model: source.model, title: source.title, recipe })
    }
}

#[cfg(test)]
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Variant {
    recipe: Plan,
    kit: Option<u32>,
    #[serde(default)]
    emergency: bool,
}

#[cfg(test)]
impl Variant {
    // A configuration key identifies the named build, even when the parked
    // car has custom parts. Never substitute a factory list for those parts.
    fn resolve(self) -> Result<(u32, Plan), &'static str> {
        let mut plan = self.recipe;
        let model = plan.base.model;
        let base = plan.base.spec;
        if plan.kit_title || !plan.group.is_empty() || plan.prefer_base {
            return Err("conflicting variant metadata");
        }
        let spec = if let Some(key) = self.kit {
            if self.emergency || plan.factory.is_some() || plan.title.is_some()
                || plan.preset.is_some() || plan.item.is_some() || plan.listed.is_some()
            {
                return Err("conflicting native kit selection");
            }
            let mut matches = additions().kits.get(&model).into_iter().flatten()
                .filter(|(_, id, _)| *id == key);
            let (spec, _, title) = matches.next().ok_or("unknown vehicle kit")?;
            if matches.next().is_some() {
                return Err("ambiguous vehicle kit");
            }
            if let Some(parts) = &plan.parts {
                if *spec != base || matches!(parts, CustomParts::Explicit(words) if words.is_empty()) {
                    return Err("invalid custom kit parts");
                }
                plan.preset = Some(key);
                plan.title = Some(title.clone());
            } else {
                plan.factory = Some((*spec, key));
                plan.kit_title = true;
            }
            *spec
        } else {
            if plan.title.as_ref().is_none_or(|t| t.trim().is_empty()) {
                return Err("missing custom variant name");
            }
            plan.factory.map_or(base, |pair| pair.0)
        };
        if self.emergency && (spec != base || plan.factory.is_none()) {
            return Err("unexpected emergency override");
        }
        plan.group = if spec == base && !self.emergency {
            "Mission and standout builds"
        } else if self.emergency || spec == game_hash(&format!("{}_police_spec", plan.base.name)) {
            "Police and emergency"
        } else {
            return Err("unrecognized vehicle variant specification");
        }.to_owned();
        Ok((model, plan))
    }
}

#[cfg(test)]
impl TryFrom<ExpandedSource> for super::Expanded {
    type Error = &'static str;

    fn try_from(input: ExpandedSource) -> Result<Self, Self::Error> {
        let models = input
            .models
            .into_iter()
            .map(|(model, plan)| Ok((model, plan.expanded_recipe(model, true)?)))
            .collect::<Result<_, Self::Error>>()?;
        let specials = input
            .specials
            .into_iter()
            .map(|entry| {
                let (model, plan) = entry.resolve()?;
                let recipe = plan.expanded_recipe(model, false)?;
                Ok(super::Special {
                    model,
                    title: recipe.title.clone(),
                    recipe,
                })
            })
            .collect::<Result<_, Self::Error>>()?;
        Ok(Self { models, specials })
    }
}

impl Plan {
    #[cfg(test)]
    fn expanded_recipe(mut self, model: u32, is_base: bool) -> Result<Recipe, &'static str> {
        if self.base.model != model {
            return Err("expanded build has wrong model");
        }
        if is_base {
            if self.title.is_some() || self.kit_title {
                return Err("unexpected title on base vehicle");
            }
            self.title = base_kit_label(self.base);
        }
        if self.equipped.is_some() {
            return Err("expanded equipment must derive from registration");
        }
        if self.prefer_base {
            if !is_base || self.factory.is_some() || self.parts.is_some() || self.kit_title {
                return Err("base choice conflicts with explicit build");
            }
            let spec = self.base.spec;
            let rows = configurations().get(&model).ok_or("missing base model")?;
            self.factory = Some((spec, default_configuration(rows, spec)?));
            self.prefer_base = false;
        }
        let factory = self.factory.is_some();
        let mut recipe = Recipe::try_from(self)?;
        recipe.equipped = registration_equipped(&recipe.children);
        // Expanded builds receive the plate from the editor. Stock recipes
        // and the separate emergency list retain their original semantics.
        if factory {
            recipe.parts.retain(|id| !is_fixed_plate_id(*id));
            if recipe.parts.is_empty() {
                return Err("factory build contains only plates");
            }
        }
        Ok(recipe)
    }
}

impl TryFrom<Plan> for Recipe {
    type Error = &'static str;

    fn try_from(plan: Plan) -> Result<Self, Self::Error> {
        if plan.prefer_base {
            return Err("base preference outside expanded model list");
        }
        let model = plan.base.model;
        let base = plan.base.spec;
        let extra = additions();
        let mut kit = None;
        let (parts, item, preset) = match (plan.factory, plan.parts) {
            (Some((spec, config)), None) => {
                let mut rows = configurations()
                    .get(&model)
                    .into_iter()
                    .chain(extra.extra.get(&model))
                    .flatten()
                    .filter(|r| (r.spec, r.config) == (spec, config));
                let row = rows.next().ok_or("missing factory configuration")?;
                if rows.next().is_some() {
                    return Err("ambiguous factory configuration");
                }
                let words = row.parts.clone();
                kit = extra
                    .kits
                    .get(&model)
                    .into_iter()
                    .flatten()
                    .find(|(s, c, _)| (*s, *c) == (spec, config))
                    .map(|(_, _, title)| title);
                // Police configurations can use the civilian inventory item.
                let inventory = if spec == game_hash(&format!("{}_police_spec", plan.base.name)) {
                    extra.police.get(&model).copied().unwrap_or(row.item)
                } else {
                    row.item
                };
                let default = if kit.is_some() && spec == base {
                    config
                } else {
                    0
                };
                (
                    words,
                    plan.item.unwrap_or(inventory),
                    plan.preset.unwrap_or(default),
                )
            }
            (None, Some(source)) if !plan.kit_title => {
                let words = match source {
                    CustomParts::Explicit(words) => words,
                    CustomParts::Trim(trim) => trim.resolve(plan.base)?,
                };
                let item = plan.item.unwrap_or(plan.base.item);
                if super::super::models().get(&item).map(|pair| pair.0) != Some(model) {
                    return Err("custom inventory item belongs to another vehicle");
                }
                (words, item, plan.preset.ok_or("missing preset")?)
            }
            _ => return Err("expected exactly one vehicle parts source"),
        };
        let title = match (plan.title, plan.kit_title) {
            (Some(title), false) => title,
            (None, true) => kit.ok_or("missing kit title")?.clone(),
            (None, false) => extra.names.get(&model).ok_or("missing model name")?.clone(),
            _ => return Err("conflicting kit title"),
        };
        let mut children = plan.children.into_iter()
            .map(|item| inventory_mount(plan.base.name, item).map(|mount| (item, mount)))
            .collect::<Result<Vec<_>, _>>()?;
        if let Some(at) = plan.wear_at {
            if at > children.len() {
                return Err("invalid wear insertion point");
            }
            // Preserve the order of unrelated mounts and the original GUID offsets.
            let mounts = ["bodywork", "engine", "interior", "wheels", "tires"].map(|region| {
                (
                    game_hash(&format!("vehiclemod_cmn_wearstate_{region}_clean")),
                    game_hash(&format!("slotid_vmod_{}_base_wear_{region}", plan.base.name)),
                )
            });
            children.splice(at..at, mounts);
        }
        #[cfg(not(test))]
        let _ = plan.listed;
        Ok(Recipe {
            title,
            name: plan.base.name.to_owned(),
            item,
            preset,
            parts,
            children,
            #[cfg(test)]
            listed: plan.listed.unwrap_or(base),
            offsets: plan.offsets,
            equipped: plan.equipped.unwrap_or_default(),
            group: plan.group,
        })
    }
}

include!("garage_emergency_factory.rs");

#[cfg(test)]
mod tests {
    #[cfg(feature = "private-comparison-tests")]
    #[test]
    fn expanded_registration_uses_final_wear_positions() {
        let registration = 0x1b0f3a0e;
        let mount = game_hash("slotid_registration");
        assert_eq!(mount, 0x7c8b37cc);
        assert_eq!(
            registration_equipped(&[(registration, mount ^ 1), (0, mount), (registration, mount)]),
            vec![2],
        );

        let asset: serde_json::Value =
            serde_json::from_str(&super::super::private_comparison_fixture("legacy-expanded.json")).unwrap();
        let (model, row) = asset["models"].as_object().unwrap().iter()
            .find(|(_, row)| row["prefer_base"] == true).unwrap();
        let model = model.parse().unwrap();
        for (wear_at, expected) in [(0, 5), (1, 0)] {
            let mut row = row.clone();
            row["children"] = serde_json::json!([registration]);
            row["wear_at"] = serde_json::json!(wear_at);
            let recipe = plan_for_model(model, row.clone()).unwrap()
                .expanded_recipe(model, true).unwrap();
            assert_eq!(recipe.children[expected], (registration, mount));
            assert_eq!(recipe.equipped, vec![expected]);
            for explicit in [serde_json::json!([]), serde_json::json!([expected])] {
                row["equipped"] = explicit;
                assert!(matches!(
                    plan_for_model(model, row.clone()).unwrap().expanded_recipe(model, true),
                    Err("expanded equipment must derive from registration")
                ));
            }
        }
        let expanded: super::super::Expanded = serde_json::from_value(asset).unwrap();
        let actual: usize = expanded.models.values().chain(expanded.specials.iter().map(|s| &s.recipe))
            .map(|r| r.equipped.len()).sum();
        assert_eq!(actual, 53);
    }

    #[cfg(feature = "private-comparison-tests")]
    #[test]
    fn sfb1000_move_checks_native_membership_and_distinctness() {
        let actual: ExpandedSource =
            serde_json::from_str(&super::super::private_comparison_fixture("legacy-expanded.json")).unwrap();
        let (_, plan) = actual.specials.into_iter().find(|v| v.kit == Some(0xc3a10d19))
            .unwrap().resolve().unwrap();
        let Some(CustomParts::Trim(mut trim)) = plan.parts else { panic!("SFB1000 trim") };
        let parts = trim.resolve(plan.base).unwrap();
        assert_eq!(parts.len(), 136);
        assert_eq!(parts[127..], trim.move_to_end);
        assert_eq!(trim.omit.len(), 1);
        let first = trim.move_to_end[0];
        for invalid in [first, trim.omit[0], 0] {
            trim.move_to_end.push(invalid);
            assert!(trim.resolve(plan.base).is_err());
            trim.move_to_end.pop();
        }
        trim.sha256.clear();
        assert!(trim.resolve(plan.base).is_err());
    }

    use super::super::{Build, all_builds};
    use super::*;
    use sha2::{Digest, Sha256};

    #[test]
    fn alternate_inventory_requires_a_valid_matching_record() {
        let mut recipe = super::super::stock_choices().models.values().next().unwrap().clone();
        let mut count = 0;
        for base in model_bases().values() {
            recipe.name = base.name.to_owned();
            let mut record = super::super::vehicle_record(base.model, &recipe, 101, *b"VC1  001", 2);
            if super::super::super::models().contains_key(&base.item) {
                assert!(native_equipment_identity(base.item, &record).is_none());
                continue;
            }
            count += 1;
            assert_eq!(native_equipment_identity(base.item, &record), Some((base.model, base.name)));
            let other = super::super::vehicle_record(base.model ^ 1, &recipe, 101, *b"VC1  001", 2);
            assert!(native_equipment_identity(base.item, &other).is_none());
            let item = model_bases().values().find(|b| b.item != base.item).unwrap().item;
            assert!(native_equipment_identity(item, &record).is_none());
            record[super::super::CRC] = serde_json::json!(0);
            assert!(native_equipment_identity(base.item, &record).is_none());
        }
        assert_eq!(count, 11);
    }

    #[cfg(feature = "private-comparison-tests")]
    #[test]
    fn native_inventory_rejects_mismatched_or_missing_bindings() {
        let models = model_bases();
        assert_eq!(models.len(), 327);
        assert_eq!(models.values().map(|b| b.item).collect::<std::collections::HashSet<_>>().len(), 327);
        assert_eq!(models.values().map(|b| b.model).collect::<std::collections::HashSet<_>>().len(), 327);
        let mut assets: serde_json::Value =
            serde_json::from_str(&super::super::private_comparison_fixture("legacy-expanded.json")).unwrap();
        let rows = assets["models"].as_object_mut().unwrap();
        let mut count = 0;
        for (model, row) in rows.iter_mut().filter(|(_, row)| row.get("parts").is_some()) {
            let model = model.parse().unwrap();
            let resolve = |row: &serde_json::Value| plan_for_model(model, row.clone())
                .and_then(|plan| Recipe::try_from(plan).map_err(str::to_owned));
            let base = plan_for_model(model, row.clone()).unwrap().base;
            let recipe = resolve(row).unwrap();
            if row.get("item").is_some() {
                assert_eq!(base.name, "apc");
                row.as_object_mut().unwrap().remove("item");
                assert!(resolve(row).is_err());
            } else {
                count += 1;
                assert_eq!(recipe.item, base.item);
            }
            row["item"] = serde_json::json!(models.values().find(|b| b.model != base.model).unwrap().item);
            assert!(resolve(row).is_err());
        }
        assert_eq!(count, 55);
    }

    #[cfg(feature = "private-comparison-tests")]
    #[test]
    fn custom_orders_use_unique_native_bases() {
        let data: ExpandedSource =
            serde_json::from_str(&super::super::private_comparison_fixture("legacy-expanded.json")).unwrap();
        let mut totals = [0; 5];
        for p in data.models.values().chain(data.specials.iter().map(|v| &v.recipe)) {
            let Some(CustomParts::Trim(trim)) = &p.parts else { continue };
            let words = trim.resolve(p.base).unwrap();
            assert!(!words.iter().copied().any(is_fixed_plate_id));
            for &(index, word) in &trim.insert {
                assert_eq!(words[index], word);
            }
            totals[0] += 1;
            totals[1] += words.len() - trim.insert.len();
            totals[2] += trim.omit.len();
            totals[3] += trim.insert.len();
            totals[4] += usize::from(trim.insert.is_empty() && trim.move_to_end.is_empty());
        }
        assert_eq!(totals, [54, 7415, 306, 486, 16]);
    }

    #[cfg(feature = "private-comparison-tests")]
    #[test]
    fn emergency_builds_keep_same_model_parts_and_reject_wrong_specs() {
        let rows: Vec<serde_json::Value> =
            serde_json::from_str(&super::super::private_comparison_fixture("legacy-garage-special.json")).unwrap();
        let mut counts = Vec::new();
        for entry in rows {
            let model = u32::try_from(entry["model"].as_u64().unwrap()).unwrap();
            let plan = plan_for_model(model, entry["recipe"].clone()).unwrap();
            let resolved: super::super::Special = serde_json::from_value(entry.clone()).unwrap();
            assert_eq!(resolved.model, model);
            assert_eq!(resolved.recipe.listed, model);
            assert_eq!(resolved.title, entry["title"].as_str().unwrap());
            let mut override_base = entry.clone();
            override_base["recipe"]["base"] = serde_json::json!(plan.base.spec);
            assert!(serde_json::from_value::<super::super::Special>(override_base).is_err());
            let Some(CustomParts::Trim(mut trim)) = plan.parts else { continue };
            assert!(trim.police);
            let parts = trim.resolve(plan.base).unwrap();
            assert!(!parts.iter().copied().any(is_fixed_plate_id));
            for &(index, word) in &trim.insert {
                assert_eq!(parts[index], word);
            }
            counts.push((plan.base.name, parts.len() - trim.insert.len(), trim.omit.len(), trim.insert.len()));
            let other = *model_bases().values().find(|v| v.model != plan.base.model).unwrap();
            assert!(trim.resolve(other).is_err());
            trim.police = false;
            assert!(trim.resolve(plan.base).is_err());
        }
        assert_eq!(counts, [("lowline", 126, 21, 32), ("tempesta", 122, 3, 5)]);
    }

    #[cfg(feature = "private-comparison-tests")]
    #[test]
    fn custom_orders_reject_stale_data_and_invalid_edits() {
        let data: ExpandedSource =
            serde_json::from_str(&super::super::private_comparison_fixture("legacy-expanded.json")).unwrap();
        let (base, mut trim) = data.models.into_values().find_map(|p| match p.parts {
            Some(CustomParts::Trim(t)) if t.insert.len() >= 2 && !t.omit.is_empty() =>
                Some((p.base, t)),
            _ => None,
        }).unwrap();
        let good = trim.resolve(base).unwrap();
        let pos = trim.insert[1].0;
        trim.insert[1].0 = trim.insert[0].0;
        assert!(trim.resolve(base).is_err());
        trim.insert[1].0 = usize::MAX;
        assert!(trim.resolve(base).is_err());
        trim.insert[1].0 = pos;
        trim.insert.push((good.len(), good[0]));
        assert!(trim.resolve(base).is_err());
        trim.insert.pop();
        trim.omit.push(trim.omit[0]);
        assert!(trim.resolve(base).is_err());
        trim.omit.pop();
        assert_eq!(trim.resolve(base).unwrap(), good);
        trim.sha256.clear();
        assert!(trim.resolve(base).is_err());
    }

    #[cfg(feature = "private-comparison-tests")]
    #[test]
    fn all_525_choices_retain_labels_parts_and_mounts() {
        // Baseline taken before migration from the resolved 0.16.76 selection tables.
        let mut rows = Vec::new();
        for build in super::super::legacy_appearance_builds() {
            let group = match build {
                Build::Stock(_) => "stock",
                Build::Special(_) | Build::LegacySpecial(_) => "special",
                Build::ExpandedStock(_) | Build::ExpandedSpecial(_) => "expanded",
                Build::NativeStock(_) => unreachable!(),
            };
            let selected;
            let r = if let Build::Stock(model) = build {
                let mut current = build.recipe_for_cargo(Some(super::super::legacy_stock_cargo(model)))
                    .unwrap().into_owned();
                // The comparison digest uses the two old captions and the implicit
                // sequential-offset encoding. Verify equivalence before normalizing.
                assert!((0..current.children.len()).all(|i| current.child_offset(i) == (i + 1) as u64));
                current.offsets.clear();
                match current.name.as_str() {
                    "dorado" => {
                        assert_eq!(current.title, "Dorado");
                        current.title = "Dorado '00".into();
                    }
                    "vigero3" => {
                        assert_eq!(current.title, "Vigero ZX Convertible");
                        current.title = "Vigero ZX".into();
                    }
                    _ => {}
                }
                selected = current;
                &selected
            } else {
                build.recipe()
            };
            let label = if matches!(build, Build::Stock(_)) { &r.title } else { build.label() };
            assert_eq!(game_hash(&r.name), build.model());
            rows.push(
                serde_json::to_string(&(
                    group,
                    build.model(),
                    label,
                    &r.name,
                    &r.title,
                    r.item,
                    r.listed,
                    r.preset,
                    &r.parts,
                    &r.children,
                    &r.offsets,
                    &r.equipped,
                    &r.group,
                ))
                .unwrap(),
            );
        }
        assert_eq!(rows.len(), 525);
        rows.sort_unstable();
        assert_eq!(
            format!("{:x}", Sha256::digest(rows.join("\n").as_bytes())),
            "bfeb30e55fc042a7c6779576bc20085a8af70f86daf14bce5b7940bb87468a91"
        );
    }

    #[test]
    fn stock_defaults_are_scoped_and_order_independent() {
        let row = |spec, config, colour| NativeConfiguration {
            spec,
            config,
            colour,
            item: 1,
            parts: vec![5],
        };
        let mut rows = [
            row(2, 1, Some(0xff020202)),
            row(1, 2, Some(0xff303030)),
            row(1, 9, Some(0xff020202)),
            row(1, 7, Some(0xff020202)),
        ];
        assert_eq!(default_configuration(&rows, 1), Ok(7));
        rows.reverse();
        assert_eq!(default_configuration(&rows, 1), Ok(7));
        assert_eq!(default_configuration(&rows[2..], 1), Ok(2));
        assert!(default_configuration(&rows, 3).is_err());
        rows[1].config = 7;
        assert!(default_configuration(&rows, 1).is_err());
        rows[1].config = 9;
        rows[1].colour = None;
        assert!(default_configuration(&rows, 1).is_err());
    }

    #[cfg(feature = "private-comparison-tests")]
    #[test]
    fn base_kit_labels_are_scoped_to_base_choices() {
        let n = model_bases().values().filter(|base| {
            if let Some(title) = base_kit_label(**base) {
                assert_ne!(title, additions().names[&base.model]);
                true
            } else {
                false
            }
        }).count();
        assert_eq!(n, 16);
        let data: ExpandedSource =
            serde_json::from_str(&super::super::private_comparison_fixture("legacy-expanded.json")).unwrap();
        assert_eq!(data.models.len(), 147);
        for (model, mut plan) in data.models {
            plan.title = Some("obsolete".to_owned());
            let raw = serde_json::json!({"base": plan.base.spec, "title": "obsolete"});
            assert!(serde_json::from_value::<StockChoice>(raw).is_err());
            assert!(matches!(
                plan.expanded_recipe(model, true),
                Err("unexpected title on base vehicle")
            ));
        }
    }

    #[test]
    fn typed_items_are_bound_to_their_original_mount() {
        assert_eq!(mount_types().len(), 12_258);
        for (item, mount, label) in [
            (0xf8804a0e, 0x1e283227, "Side neon lights"),
            (0x04a698bf, 0x2bdcfdd1, "Front neon lights"),
            (0x491594e7, 0xb0dd2c97, "Rear neon lights"),
            (0x771354c4, 0x50e8f738, "Windshield sun strip"),
        ] {
            assert_eq!(fitted_label("penumbraff", item, mount).as_deref(), Some(label));
            assert!(fitted_label("tempesta", item, mount).is_none());
            assert!(fitted_label("penumbraff", item, mount ^ 1).is_none());
        }
        assert_eq!(inventory_mount("tempesta", 0x2052f82b).unwrap(), 0xe990404c);
        assert_eq!(inventory_mount("thrax", 0x2ae05daa).unwrap(), 0x94c31412);
        assert!(inventory_mount("tempesta", 0).is_err());
    }

    #[test]
    fn trunk_choice_rejects_a_valid_non_trunk_item() {
        let base = model_bases()[&game_hash("akane_base_spec")];
        let invalid = StockChoice { base, trunk: Some(0x1b0f3a0e) };
        assert!(matches!(invalid.resolve(base.model), Err("invalid cargo mount")));
        for capacity in [2, 4, 6, 10] {
            let id = game_hash(&format!("vehicle_trunk_storage_{capacity}"));
            assert_eq!(inventory_mount("akane", id).unwrap(), game_hash("slotid_trunk"));
        }
    }

    #[test]
    fn stock_rejects_cross_model_and_inline_overrides() {
        let wrong = StockChoice {
            base: model_bases()[&game_hash("akane_base_spec")],
            trunk: None,
        };
        assert!(wrong.resolve(game_hash("astron")).is_err());
        for field in [
            "factory", "listed", "wear_at", "parts", "preset", "children", "name", "title",
        ] {
            let mut raw = serde_json::json!({"base": game_hash("akane_base_spec")});
            raw[field] = serde_json::json!(0);
            assert!(serde_json::from_value::<StockChoice>(raw).is_err());
        }
    }

    #[cfg(feature = "private-comparison-tests")]
    #[test]
    fn expanded_base_selection_requires_a_unique_source() {
        let data: serde_json::Value =
            serde_json::from_str(&super::super::private_comparison_fixture("legacy-expanded.json")).unwrap();
        let (model, row) = data["models"]
            .as_object()
            .unwrap()
            .iter()
            .find(|(_, row)| row["prefer_base"] == true)
            .unwrap();
        let model = model.parse().unwrap();
        let parse = |row: &serde_json::Value| plan_for_model(model, row.clone()).unwrap();
        let base = parse(row).base;
        assert!(plan_for_model(0, row.clone()).is_err());
        assert!(unique_model_base(model, [base, base]).is_err());
        assert!(parse(row).expanded_recipe(model, true).is_ok());
        assert!(parse(row).expanded_recipe(model, false).is_err());
        assert!(parse(row).expanded_recipe(model ^ 1, true).is_err());
        assert!(Recipe::try_from(parse(row)).is_err());
        for (field, value) in [
            ("factory", serde_json::json!([1, 2])),
            ("parts", serde_json::json!([1])),
            ("kit_title", serde_json::json!(true)),
        ] {
            let mut bad = row.clone();
            bad[field] = value;
            assert!(parse(&bad).expanded_recipe(model, true).is_err());
        }
    }

    #[cfg(feature = "private-comparison-tests")]
    #[test]
    fn native_kit_menu_rejects_stale_and_conflicting_keys() {
        let data: serde_json::Value =
            serde_json::from_str(&super::super::private_comparison_fixture("legacy-expanded.json")).unwrap();
        let rows = data["specials"].as_array().unwrap();
        let parse = |v: &serde_json::Value| serde_json::from_value::<Variant>(v.clone()).unwrap().resolve();
        let mut counts = [0; 3];
        for v in rows {
            let (_, p) = parse(v).unwrap();
            if v.get("kit").is_none() {
                counts[2] += 1;
                continue;
            }
            let key = v["kit"].as_u64().unwrap() as u32;
            if let Some(words) = p.parts {
                assert_eq!(p.preset, Some(key));
                assert_eq!(v["recipe"]["parts"], serde_json::json!(words));
                counts[0] += 1;
            } else {
                assert_eq!(p.factory.unwrap().1, key);
                counts[1] += 1;
            }
            for field in ["title", "preset", "group", "factory", "item"] {
                let mut bad = v.clone();
                bad["recipe"][field] = match field {
                    "title" | "group" => serde_json::json!("obsolete"),
                    "factory" => serde_json::json!([p.base.spec, key]),
                    _ => serde_json::json!(key),
                };
                assert!(parse(&bad).is_err());
            }
            let mut bad = v.clone();
            bad["kit"] = serde_json::json!(0);
            assert!(parse(&bad).is_err());
            let mut bad = v.clone();
            bad["emergency"] = serde_json::json!(true);
            assert!(parse(&bad).is_err());
        }
        assert_eq!(counts, [33, 190, 74]);
    }

    #[cfg(feature = "private-comparison-tests")]
    #[test]
    fn expanded_factories_leave_no_fixed_plate() {
        let data: ExpandedSource =
            serde_json::from_str(&super::super::private_comparison_fixture("legacy-expanded.json")).unwrap();
        let mut count = 0;
        for (m, p, is_base) in data.models.into_iter().map(|(m, p)| (m, p, true)).chain(
            data.specials
                .into_iter()
                .map(|e| {
                    let (model, plan) = e.resolve().unwrap();
                    (model, plan, false)
                }),
        ) {
            if p.parts.is_some() {
                continue;
            }
            let result = p.expanded_recipe(m, is_base).unwrap();
            assert!(!result.parts.iter().copied().any(is_fixed_plate_id));
            count += 1;
        }
        assert_eq!(count, 332);
    }

    #[cfg(feature = "private-comparison-tests")]
    #[test]
    fn malformed_selections_cannot_silently_fall_back() {
        let stock: serde_json::Value =
            serde_json::from_str(&super::super::private_comparison_fixture("legacy-expanded.json")).unwrap();
        let (model, row) = stock["models"]
            .as_object()
            .unwrap()
            .iter()
            .find(|(_, row)| row.get("factory").is_some())
            .unwrap();
        let model = model.parse().unwrap();
        let mut inline_base = row.clone();
        inline_base["base"] = serde_json::json!(plan_for_model(model, row.clone()).unwrap().base.spec);
        assert!(plan_for_model(model, inline_base).is_err());
        for (field, value) in [
            ("factory", serde_json::json!([0, 0])),
            ("parts", serde_json::json!([])),
            ("wear_at", serde_json::json!(999)),
            ("name", serde_json::json!("unknown_model")),
            ("base", serde_json::json!(0)),
        ] {
            let mut plan = row.clone();
            plan[field] = value;
            let resolved = plan_for_model(model, plan)
                .and_then(|plan| Recipe::try_from(plan).map_err(str::to_owned));
            assert!(resolved.is_err(), "{field}");
        }
    }
}

pub(super) fn draft_base_configuration(model: u32, spec: u32) -> Result<u32, &'static str> {
    let rows = configurations().get(&model).ok_or("Missing native default model")?;
    default_configuration(rows, spec)
}

pub(super) fn native_trial_layouts() -> impl Iterator<Item = (u32, &'static NativeConfiguration)> {
    configurations().iter().flat_map(|(&model, rows)| rows.iter().map(move |row| (model, row)))
        .chain(additions().extra.iter().flat_map(|(&model, rows)| rows.iter().map(move |row| (model, row))))
}

pub(in super::super) fn related_paint_layouts(model: u32) -> &'static [&'static [u32]] {
    type Layouts = HashMap<u32, Vec<&'static [u32]>>;
    static INDEX: OnceLock<Layouts> = OnceLock::new();
    INDEX.get_or_init(|| {
        let mut layouts = Layouts::new();
        for (&owner, rows) in configurations() {
            for row in rows {
                let Some(base) = model_bases().get(&row.spec) else { continue };
                if owner != base.model && row.item == base.item {
                    layouts.entry(base.model).or_default().push(&row.parts);
                }
            }
        }
        layouts
    }).get(&model).map(Vec::as_slice).unwrap_or_default()
}
