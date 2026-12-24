//! Private overlay for garage_stock.rs. Keep the owned composer output out of Build.
use super::*;
use crate::draft_composer::{self, menu::SourceMenus, Draft, Group, NativeBacking, NativeConfiguration, NativeModel};
use sha2::{Digest as _, Sha256};
use std::collections::{BTreeMap, BTreeSet};

const MENU: &[u8] = include_bytes!("../assets/native-draft-menu.bin");
const MANIFEST: &str = include_str!("../assets/native-draft-menu-manifest.json");

#[derive(Deserialize)]
struct AssetPins {
    sha256: String,
    required_backing_asset_pins: BTreeMap<String, String>,
}

#[derive(Deserialize)]
struct FactoryAdditions {
    extra: HashMap<u32, Vec<super::NativeConfiguration>>,
    police: HashMap<u32, u32>,
    names: HashMap<u32, String>,
    kits: HashMap<u32, Vec<(u32, u32, String)>>,
}

pub(super) fn backing() -> Result<&'static (SourceMenus, NativeBacking), String> {
    static CATALOGUE: OnceLock<Result<(SourceMenus, NativeBacking), String>> = OnceLock::new();
    CATALOGUE.get_or_init(load_backing).as_ref().map_err(Clone::clone)
}

fn load_backing() -> Result<(SourceMenus, NativeBacking), String> {
    let manifest: AssetPins = serde_json::from_str(MANIFEST).map_err(|error| error.to_string())?;
    let asset = [
        ("garage-model-bases.json", include_bytes!("../assets/garage-model-bases.json").as_slice()),
        ("native-stock-configurations.json", include_bytes!("../assets/native-stock-configurations.json").as_slice()),
        ("factory-additions.json", include_bytes!("../assets/factory-additions.json").as_slice()),
        ("garage-item-mounts.json", include_bytes!("../assets/garage-item-mounts.json").as_slice()),
        ("garage-kit-labels.tsv", include_bytes!("../assets/garage-kit-labels.tsv").as_slice()),
        ("garage-fixed-plate-ids.txt", include_bytes!("../assets/garage-fixed-plate-ids.txt").as_slice()),
    ];
    if manifest.required_backing_asset_pins.len() != asset.len()
        || asset.iter().any(|(name, bytes)| manifest.required_backing_asset_pins.get(*name)
            .is_none_or(|expected| format!("{:x}", Sha256::digest(bytes)) != *expected))
    {
        return Err("The native draft backing assets do not match this bundle.".into());
    }
    let bundle_hash = Sha256::digest(MENU);
    if format!("{bundle_hash:x}") != manifest.sha256 {
        return Err("The native draft menu revision changed.".into());
    }
    let menu = SourceMenus::decode(MENU).map_err(str::to_owned)?;
    let bases: HashMap<u32, (u32, String, u32)> = serde_json::from_slice(asset[0].1).map_err(|e| e.to_string())?;
    let bases: BTreeMap<_, _> = bases.into_iter().map(|(spec, (model, name, item))| (model, (spec, name, item))).collect();
    let supplements: FactoryAdditions = serde_json::from_slice(asset[2].1).map_err(|e| e.to_string())?;
    let kinds: BTreeMap<String, Vec<u32>> = serde_json::from_slice(asset[3].1).map_err(|e| e.to_string())?;
    let mut mounts = BTreeMap::new();
    for (suffix, items) in kinds {
        for item in items {
            if mounts.insert(item, suffix.clone()).is_some() {
                return Err("A native fitted item has ambiguous mount definitions.".into());
            }
        }
    }
    let labels: BTreeMap<_, _> = std::str::from_utf8(asset[4].1).map_err(|e| e.to_string())?.lines()
        .map(|line| {
            let (spec, title) = line.split_once('\t').ok_or("Invalid native base label")?;
            Ok((u32::from_str_radix(spec, 16).map_err(|_| "Invalid label specification")?, title.to_owned()))
        }).collect::<Result<_, &str>>()?;
    let fixed_plates: BTreeSet<u32> = std::str::from_utf8(asset[5].1).map_err(|e| e.to_string())?.split_whitespace()
        .map(|id| u32::from_str_radix(id, 16).map_err(|_| "Invalid fixed plate ID")).collect::<Result<_, _>>()?;
    let mut models = BTreeMap::new();
    let mut configs = BTreeMap::new();
    for choice in &menu.models {
        let model = choice.model;
        let (base, name, item) = bases.get(&model).ok_or("Unknown native model in draft index")?;
        if game_hash(name) != model || game_hash(&format!("{name}_base_spec")) != *base {
            return Err("The source model does not match its native base identity.".into());
        }
        let rows: Vec<_> = assembly::configurations().get(&model).into_iter().flatten()
            .chain(supplements.extra.get(&model).into_iter().flatten()).collect();
        let title = labels.get(base).or_else(|| supplements.names.get(&model)).cloned();
        let mut item_choices = BTreeSet::from([*item, game_hash(&format!("vehiclespec_{name}_base_spec_item"))]);
        item_choices.extend(rows.iter().map(|row| row.item));
        item_choices.extend(supplements.police.get(&model).copied());
        let installed_words = rows.iter().flat_map(|row| row.parts.iter().copied())
            .filter(|word| !fixed_plates.contains(word)).collect();
        models.insert(model, NativeModel { name: name.clone(), title, item_choices, installed_words });
        for &(spec, key) in &choice.configurations {
            let mut matching = rows.iter().filter(|row| (row.spec, row.config) == (spec, key));
            let row = matching.next().ok_or("A menu configuration is absent from the native assets")?;
            if matching.next().is_some() {
                return Err("A menu configuration is ambiguous in the native assets.".into());
            }
            let kit_title = supplements.kits.get(&model).into_iter().flatten()
                .find(|(owner, config, _)| (*owner, *config) == (spec, key)).map(|(_, _, title)| title.clone());
            let preset = if kit_title.is_some() && spec == *base { key } else { 0 };
            let item = if spec == game_hash(&format!("{name}_police_spec")) {
                supplements.police.get(&model).copied().unwrap_or(row.item)
            } else {
                row.item
            };
            let ordered_words: Vec<_> = row.parts.iter().copied().filter(|word| !fixed_plates.contains(word)).collect();
            let mut digest = Sha256::new();
            for word in &ordered_words {
                digest.update(word.to_le_bytes());
            }
            configs.insert((model, spec, key), NativeConfiguration {
                ordered_words, fingerprint: digest.finalize().into(), item, preset, kit_title,
            });
        }
    }
    Ok((menu, NativeBacking { menu_revision: bundle_hash.into(), models, configurations: configs,
                              child_mounts: mounts.into_iter().collect(), fixed_plates }))
}

pub(super) struct PreparedDraft {
    model: u32,
    document: u64,
    revision: u64,
    recipe: Recipe,
}

impl PreparedDraft {
    #[cfg(test)]
    pub(super) fn from_choice(save: &Save, choice: &Draft) -> Result<Self, String> {
        Self::from_document_choice(save, 0, choice)
    }

    pub(super) fn recipe_view(&self) -> &Recipe { &self.recipe }

    pub(super) fn from_document_choice(save: &Save, document: u64, choice: &Draft) -> Result<Self, String> {
        let (menu, native) = backing()?;
        let result = draft_composer::compose(menu, native, choice).map_err(|err| format!("Invalid vehicle draft: {err:?}"))?;
        let group = match result.group {
            Group::Unassigned => "",
            Group::Stock => "Stock models",
            Group::Special => "Special vehicles",
            Group::PoliceAndEmergency => "Police and emergency",
            Group::MissionAndStandout => "Mission and standout builds",
        };
        let recipe = Recipe {
            title: result.title, name: result.name, item: result.item, preset: result.preset,
            #[cfg(test)] listed: result.model,
            parts: result.parts, group: group.to_owned(),
            children: result.children.iter().map(|row| (row.item, row.mount)).collect(),
            offsets: result.children.iter().map(|row| row.offset as usize).collect(),
            equipped: result.children.iter().enumerate().filter_map(|(index, row)| row.equipped.then_some(index)).collect(),
        };
        Ok(Self { model: result.model, document, revision: save.revision(), recipe })
    }
}

pub(super) enum WriterChoice<'a> {
    Catalogue(Build, Option<CargoChoice>),
    Draft(&'a PreparedDraft, u64),
    Manual(&'a manual_special::ReviewedBuild),
}

impl<'a> WriterChoice<'a> {
    pub(super) fn model(&self) -> u32 {
        match self {
            Self::Catalogue(build, _) => build.model(),
            Self::Draft(draft, _) => draft.model,
            Self::Manual(draft) => draft.model,
        }
    }

    pub(super) fn authorize(&self, save: &Save) -> Result<(), String> {
        if matches!(self, Self::Draft(draft, document) if draft.document != *document) {
            return Err("This composed vehicle belongs to a different open document.".to_owned());
        }
        if matches!(self, Self::Draft(draft, _) if draft.revision != save.revision()) {
            return Err("This composed vehicle belongs to an older draft. Resolve it again.".to_owned());
        }
        Ok(())
    }

    pub(super) fn catalogue(&self) -> Option<Build> {
        if let Self::Catalogue(build, _) = self { Some(*build) } else { None }
    }

    pub(super) fn materialize(self) -> Result<Cow<'a, Recipe>, String> {
        match self {
            Self::Catalogue(build, cargo) => build.recipe_for_cargo(cargo),
            Self::Draft(draft, _) => Ok(Cow::Borrowed(&draft.recipe)),
            Self::Manual(draft) => Ok(Cow::Borrowed(&draft.recipe)),
        }
    }
}

#[cfg(test)]
pub(super) fn revision() -> [u8; 32] {
    backing().unwrap().1.menu_revision
}
