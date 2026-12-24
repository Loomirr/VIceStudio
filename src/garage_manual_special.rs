use super::*;
use serde::{Deserialize, Serialize};
use std::{
    io::Write,
    ops::Range,
    path::{Path, PathBuf},
    sync::Mutex,
};

#[path = "garage_manual_special_panel.rs"]
mod panel;
#[path = "garage_manual_donor.rs"]
mod donor;
#[path = "garage_native_emergency.rs"]
pub(super) mod native_emergency;
pub(super) use panel::Panel;

#[derive(Deserialize)]
struct NativeCatalog {
    version: u32,
    models: Vec<Model>,
    parts: BTreeMap<u32, (String, String, u32)>,
    equipment: BTreeMap<u32, (String, String)>,
}

#[derive(Deserialize)]
struct Model {
    model: u32,
    name: String,
    label: String,
    base_item: u32,
    configurations: Vec<Configuration>,
    part_groups: Vec<PartGroup>,
    children: Vec<LocalEquipment>,
    clean_wear: Vec<u32>,
}

#[derive(Deserialize)]
struct Configuration {
    config: u32,
    spec: u32,
    digest: String,
    words: Vec<u32>,
    label: String,
}

#[derive(Deserialize)]
struct PartGroup {
    choices: Vec<u32>,
}
#[derive(Deserialize)]
struct LocalEquipment {
    item: u32,
    associated_words: Vec<u32>,
}

fn natives() -> &'static NativeCatalog {
    static CATALOG: OnceLock<NativeCatalog> = OnceLock::new();
    CATALOG.get_or_init(|| {
        let native: NativeCatalog =
            serde_json::from_str(include_str!("../assets/native-manual-specials.json"))
                .expect("native manual Special catalog");
        assert_eq!(native.version, 1);
        native
    })
}
fn model(id: u32) -> Option<&'static Model> {
    natives().models.iter().find(|row| row.model == id)
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Attachment {
    offset: usize,
    item: u32,
    equipped: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct BuildDraft {
    model: u32,
    configuration: u32,
    spec: u32,
    source_digest: String,
    title: String,
    parts: Vec<u32>,
    equipment: Vec<Attachment>,
}

impl BuildDraft {
    fn from_native(model: &Model, configuration: &Configuration) -> Self {
        Self {
            model: model.model,
            configuration: configuration.config,
            spec: configuration.spec,
            source_digest: configuration.digest.clone(),
            title: configuration.label.clone(),
            parts: configuration.words.clone(),
            equipment: model
                .clean_wear
                .iter()
                .enumerate()
                .map(|(index, &item)| Attachment {
                    offset: index + 1,
                    item,
                    equipped: false,
                })
                .collect(),
        }
    }

    fn replace_range(&mut self, range: Range<usize>, replacement: &[u32]) -> Result<(), String> {
        if range.start > range.end || range.end > self.parts.len() {
            return Err("Choose a range within the current parts.".into());
        }
        let mut next = self.parts.clone();
        next.splice(range, replacement.iter().copied());
        if next.is_empty()
            || next.len() > 4096
            || next.iter().copied().collect::<HashSet<_>>().len() != next.len()
        {
            return Err("Keep an ordered list of distinct parts.".into());
        }
        self.parts = next;
        Ok(())
    }

    fn move_range(&mut self, range: Range<usize>, before: usize) -> Result<(), String> {
        if range.start >= range.end
            || range.end > self.parts.len()
            || before > self.parts.len()
            || (range.start..=range.end).contains(&before)
        {
            return Err("Choose a part position outside the selected range.".into());
        }
        let insert = if before > range.end {
            before - range.len()
        } else {
            before
        };
        let taken: Vec<_> = self.parts.drain(range).collect();
        self.parts.splice(insert..insert, taken);
        Ok(())
    }

    fn range(&self, first: usize, last: usize) -> Result<Range<usize>, String> {
        if first == 0 || first > last.saturating_add(1) || last > self.parts.len() {
            return Err("Enter valid one-based part positions.".into());
        }
        Ok(first - 1..last)
    }

    fn inspect(&self) -> Result<ReviewedBuild, String> {
        let model = model(self.model).ok_or("Unknown native vehicle.")?;
        let source = model
            .configurations
            .iter()
            .find(|entry| {
                (entry.config, entry.spec, entry.digest.as_str())
                    == (self.configuration, self.spec, &self.source_digest)
            })
            .ok_or("This draft refers to a changed native configuration.")?;
        if self.title.is_empty()
            || self.title.trim() != self.title
            || self.title.chars().any(char::is_control)
            || self.title.chars().count() > 100
        {
            return Err("Enter a printable draft name of up to 100 characters.".into());
        }

        let catalog = natives();
        let source_words: HashSet<_> = source.words.iter().copied().collect();
        let model_words: HashSet<_> = model
            .part_groups
            .iter()
            .flat_map(|group| group.choices.iter().copied())
            .collect();
        let selected: HashSet<_> = self.parts.iter().copied().collect();
        if selected.is_empty() || selected.len() != self.parts.len() || selected.len() > 4096 {
            return Err("Keep an ordered list of distinct parts.".into());
        }
        let mut review = Vec::new();
        for &word in &self.parts {
            if source_words.contains(&word) {
                continue;
            }
            let (name, _, _) = catalog
                .parts
                .get(&word)
                .ok_or_else(|| format!("Unknown native part {word:08X}."))?;
            if !model_words.contains(&word) {
                review.push(format!("{name} · {word:08X} · model fit unverified"));
            }
        }

        let equipment_by_model: HashMap<_, _> = model
            .children
            .iter()
            .map(|child| (child.item, child))
            .collect();
        let mut children = Vec::new();
        let mut offsets = Vec::new();
        let mut equipped = Vec::new();
        let mut mounts = HashSet::new();
        for child in &self.equipment {
            let (name, suffix) = catalog
                .equipment
                .get(&child.item)
                .ok_or_else(|| format!("Unknown native equipment {:08X}.", child.item))?;
            let mount = match suffix.strip_prefix('@') {
                Some("registration") => {
                    return Err("Registration is unavailable in a manual build.".into());
                }
                Some(generic) => game_hash(&format!("slotid_{generic}")),
                None => game_hash(&format!("slotid_vmod_{}_base_{suffix}", model.name)),
            };
            if child.offset <= offsets.last().copied().unwrap_or(0)
                || child.offset >= 32
                || !mounts.insert(mount)
            {
                return Err(
                    "Equipment needs distinct mounts and increasing offsets from 1 to 31.".into(),
                );
            }
            match equipment_by_model.get(&child.item) {
                None => review.push(format!(
                    "{name} · {:08X} · model fit unverified",
                    child.item
                )),
                Some(entry)
                    if !entry.associated_words.is_empty()
                        && entry
                            .associated_words
                            .iter()
                            .all(|word| !selected.contains(word)) =>
                {
                    review.push(format!(
                        "{name} · {:08X} · fitted separately from its associated part",
                        child.item
                    ))
                }
                _ => {}
            }
            if child.equipped {
                equipped.push(children.len());
            }
            children.push((child.item, mount));
            offsets.push(child.offset);
        }
        let recipe = Recipe {
            title: self.title.clone(),
            name: model.name.clone(),
            item: model.base_item,
            #[cfg(test)]
            listed: model.model,
            preset: 0,
            parts: self.parts.clone(),
            children,
            offsets,
            equipped,
            group: String::new(),
        };
        Ok(ReviewedBuild {
            model: model.model,
            recipe,
            review,
        })
    }
}

pub(super) struct ReviewedBuild {
    pub(super) model: u32,
    pub(super) recipe: Recipe,
    review: Vec<String>,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct DraftLibrary {
    version: u32,
    drafts: BTreeMap<String, BuildDraft>,
}

impl Default for DraftLibrary {
    fn default() -> Self {
        Self {
            version: 1,
            drafts: BTreeMap::new(),
        }
    }
}

impl DraftLibrary {
    fn read(path: &Path) -> Result<Self, String> {
        let metadata = match std::fs::symlink_metadata(path) {
            Ok(metadata) => metadata,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                return Ok(Self::default());
            }
            Err(error) => return Err(error.to_string()),
        };
        if !metadata.is_file() || metadata.len() > 2 * 1024 * 1024 {
            return Err("This manual draft file is not a supported local settings file.".into());
        }
        let data = std::fs::read(path).map_err(|error| error.to_string())?;
        let result: Self = serde_json::from_slice(&data).map_err(|error| error.to_string())?;
        if result.version != 1 {
            return Err("Unsupported manual draft settings version.".into());
        }
        Ok(result)
    }

    fn store_new(path: &Path, draft: &BuildDraft) -> Result<(), String> {
        static LOCK: Mutex<()> = Mutex::new(());
        let _guard = LOCK.lock().map_err(|_| "Manual drafts are unavailable.")?;
        draft.inspect()?;
        let mut library = Self::read(path)?;
        if library.drafts.contains_key(&draft.title) {
            return Err("A local draft already uses this name. Choose a new name.".into());
        }
        library.drafts.insert(draft.title.clone(), draft.clone());
        let parent = path.parent().ok_or("Missing manual draft directory.")?;
        let mut file =
            tempfile::NamedTempFile::new_in(parent).map_err(|error| error.to_string())?;
        serde_json::to_writer(file.as_file_mut(), &library).map_err(|error| error.to_string())?;
        file.as_file_mut()
            .flush()
            .map_err(|error| error.to_string())?;
        file.persist(path).map_err(|error| error.to_string())?;
        Ok(())
    }
}
fn settings_path() -> Result<PathBuf, String> {
    std::env::current_exe()
        .map(|path| path.with_file_name("vice-manual-specials.json"))
        .map_err(|error| error.to_string())
}

#[cfg(test)]
#[path = "garage_manual_special_tests.rs"]
mod tests;

#[path = "garage_manual_appearance.rs"]
mod appearance;
pub(in crate::garage) use appearance::{LocalAppearance, local_appearance};

#[cfg(test)]
#[path = "garage_manual_donor_tests.rs"]
mod donor_tests;

#[cfg(test)]
pub(super) fn archived_recipe(build: Build) -> ReviewedBuild {
    ReviewedBuild { model: build.model(), recipe: build.recipe().clone(), review: Vec::new() }
}

pub(super) fn component_slot(word: u32) -> Option<u32> {
    natives().parts.get(&word).map(|part| part.2)
}
