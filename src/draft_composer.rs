//! Read-only composition of explicitly selected Expanded vehicle recipes.

#[path = "draft_reader.rs"]
pub mod menu;

use menu::SourceMenus;
use std::collections::{BTreeMap, BTreeSet};

pub type Id = u32;
pub type Digest = [u8; 32];

#[derive(Debug)]
pub struct NativeConfiguration {
    pub ordered_words: Vec<Id>,
    pub fingerprint: Digest,
    pub item: Id,
    pub preset: Id,
    pub kit_title: Option<String>,
}

#[derive(Debug)]
pub struct NativeModel {
    pub name: String,
    pub title: Option<String>,
    pub item_choices: BTreeSet<Id>,
    pub installed_words: BTreeSet<Id>,
}

/// The host provides the existing native asset projection and never loads draft witnesses here.
#[derive(Debug)]
pub struct NativeBacking {
    pub menu_revision: Digest,
    pub models: BTreeMap<Id, NativeModel>,
    pub configurations: BTreeMap<(Id, Id, Id), NativeConfiguration>,
    pub child_mounts: Vec<(Id, String)>,
    pub fixed_plates: BTreeSet<Id>,
}

#[derive(Debug, Copy, Clone, PartialEq, Eq, Default)]
#[derive(serde::Serialize,serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub enum Group {
    #[default]
    Unassigned,
    Stock,
    Special,
    PoliceAndEmergency,
    MissionAndStandout,
}

#[derive(Debug, Copy, Clone)]
#[derive(serde::Serialize,serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub enum PartChoice {
    Typed(u32),
    SameModelConfig { configuration: u32, position: u32 },
}

#[derive(Debug, Clone)]
#[derive(serde::Serialize,serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Draft {
    pub menu_revision: Digest,
    pub model: Id,
    pub configuration: u32,
    pub source_fingerprint: Digest,
    pub remove: Vec<u32>,
    pub moves: Vec<(u32, u32)>,
    pub insert: Vec<(u32, PartChoice)>,
    pub review_parts: Vec<u32>,
    pub children: Vec<(u32, u32)>,
    pub review_children: Vec<u32>,
    pub title: Option<String>,
    pub item: Option<Id>,
    pub preset: Option<Id>,
    pub group: Group,
}

#[derive(Debug, PartialEq, Eq)]
pub struct Child {
    pub item: Id,
    pub mount: Id,
    pub offset: u32,
    pub equipped: bool,
    pub quantity: u32,
}

#[derive(Debug, PartialEq, Eq)]
pub struct Recipe {
    pub model: Id,
    pub name: String,
    pub title: String,
    pub item: Id,
    pub preset: Id,
    pub group: Group,
    pub parts: Vec<Id>,
    pub children: Vec<Child>,
}

#[derive(Debug, PartialEq, Eq)]
pub enum DraftError {
    MenuRevision,
    MenuReference,
    Model,
    Configuration,
    NativeParts,
    SourceFingerprint,
    SelectionOrdinal,
    ConflictingSourceEdit,
    DuplicatePosition,
    RepeatedPart,
    FixedPlate,
    PartReview,
    ChildReview,
    ChildOffset,
    ChildMount,
    InventoryItem,
    Preset,
    Title,
}

type Resolved<T> = Result<T, DraftError>;

fn hash_identifier(name: &str) -> Id {
    let mut hash = 0u32;
    for byte in name.bytes() {
        hash = hash.wrapping_add(u32::from(byte.to_ascii_lowercase())).wrapping_mul(1025);
        hash ^= hash >> 6;
    }
    hash = hash.wrapping_mul(9);
    (hash ^ (hash >> 11)).wrapping_mul(32769)
}

fn review(expected: BTreeSet<u32>, actual: &[u32], problem: DraftError) -> Resolved<()> {
    let choices: BTreeSet<_> = actual.iter().copied().collect();
    if choices.len() == actual.len() && choices == expected {
        Ok(())
    } else {
        Err(problem)
    }
}

pub fn compose(menus: &SourceMenus, source: &NativeBacking, draft: &Draft) -> Resolved<Recipe> {
    if draft.menu_revision != source.menu_revision {
        return Err(DraftError::MenuRevision);
    }
    let model_menu = menus.models.binary_search_by_key(&draft.model, |row| row.model)
        .ok().and_then(|index| menus.models.get(index)).ok_or(DraftError::Model)?;
    let model = source.models.get(&draft.model).ok_or(DraftError::Model)?;
    let configuration = |choice: u32| {
        model_menu.configurations.get(choice as usize)
            .and_then(|&(spec, key)| source.configurations.get(&(draft.model, spec, key)))
            .ok_or(DraftError::Configuration)
    };
    let base = configuration(draft.configuration)?;
    if draft.source_fingerprint != base.fingerprint {
        return Err(DraftError::SourceFingerprint);
    }
    let initial = &base.ordered_words;
    let initial_set: BTreeSet<_> = initial.iter().copied().collect();
    if initial.is_empty() || initial_set.len() != initial.len() || initial_set.contains(&0)
        || !initial_set.is_disjoint(&source.fixed_plates)
    {
        return Err(DraftError::NativeParts);
    }
    let typed_word = |ordinal: u32| {
        menus.typed_parts.get(ordinal as usize)
            .filter(|row| menus.slots.get(row.1 as usize).is_some())
            .map(|row| row.0).ok_or(DraftError::MenuReference)
    };
    let mut extra = BTreeSet::new();
    for &ordinal in &model_menu.additions {
        extra.insert(typed_word(ordinal)?);
    }
    for &pool in &model_menu.pools {
        let (_, ordinals) = menus.pools.get(pool as usize).ok_or(DraftError::MenuReference)?;
        for &ordinal in ordinals {
            extra.insert(typed_word(ordinal)?);
        }
    }
    let in_scope = |word| model.installed_words.contains(&word) || extra.contains(&word);
    let mut omitted = BTreeSet::new();
    let mut positions = BTreeMap::new();
    let mut additions = BTreeSet::new();
    for &ordinal in &draft.remove {
        if initial.get(ordinal as usize).is_none() {
            return Err(DraftError::SelectionOrdinal);
        }
        if !omitted.insert(ordinal) {
            return Err(DraftError::ConflictingSourceEdit);
        }
    }
    for &(position, ordinal) in &draft.moves {
        let word = *initial.get(ordinal as usize).ok_or(DraftError::SelectionOrdinal)?;
        if !omitted.insert(ordinal) {
            return Err(DraftError::ConflictingSourceEdit);
        }
        if positions.insert(position, word).is_some() {
            return Err(DraftError::DuplicatePosition);
        }
    }
    let mut required_reviews = BTreeSet::new();
    for &(position, selection) in &draft.insert {
        let word = match selection {
            PartChoice::Typed(ordinal) => {
                let index = ordinal as usize;
                let word = typed_word(ordinal).map_err(|_| DraftError::SelectionOrdinal)?;
                let ambiguous = index.checked_sub(1).and_then(|previous| menus.typed_parts.get(previous))
                    .is_some_and(|row| row.0 == word)
                    || menus.typed_parts.get(index + 1).is_some_and(|row| row.0 == word);
                if ambiguous || !in_scope(word) {
                    required_reviews.insert(ordinal);
                }
                word
            }
            PartChoice::SameModelConfig { configuration: donor, position } => {
                *configuration(donor)?.ordered_words.get(position as usize).ok_or(DraftError::SelectionOrdinal)?
            }
        };
        if source.fixed_plates.contains(&word) {
            return Err(DraftError::FixedPlate);
        }
        if word == 0 || initial_set.contains(&word) || !additions.insert(word) {
            return Err(DraftError::RepeatedPart);
        }
        if positions.insert(position, word).is_some() {
            return Err(DraftError::DuplicatePosition);
        }
    }
    review(required_reviews, &draft.review_parts, DraftError::PartReview)?;
    let remaining = initial.len() - omitted.len();
    let final_len = remaining + positions.len();
    if final_len == 0 || positions.keys().last().is_some_and(|&last| last as usize >= final_len) {
        return Err(DraftError::SelectionOrdinal);
    }
    let mut survivors = initial.iter().enumerate()
        .filter(|(index, _)| !omitted.contains(&(*index as u32))).map(|(_, &word)| word);
    let mut parts = Vec::with_capacity(final_len);
    for position in 0..final_len {
        parts.push(positions.remove(&(position as u32)).or_else(|| survivors.next()).ok_or(DraftError::SelectionOrdinal)?);
    }
    let mut children = Vec::with_capacity(draft.children.len());
    let mut child_offsets = BTreeSet::new();
    let mut mounts = BTreeSet::new();
    let mut child_reviews = BTreeSet::new();
    for &(ordinal, offset) in &draft.children {
        let (item, suffix) = source.child_mounts.get(ordinal as usize).ok_or(DraftError::SelectionOrdinal)?;
        if offset == 0 || !child_offsets.insert(offset) {
            return Err(DraftError::ChildOffset);
        }
        let registration = suffix == "@registration";
        let clean_wear = ["bodywork", "engine", "interior", "wheels", "tires"].iter()
            .any(|part| hash_identifier(&format!("vehiclemod_cmn_wearstate_{part}_clean")) == *item);
        let mut bound = false;
        if let Ok(index) = menus.item_bindings.binary_search_by_key(item, |row| row.0) {
            for &part in &menus.item_bindings[index].1 {
                bound |= in_scope(typed_word(part)?);
            }
        }
        if !(registration || clean_wear || bound) {
            child_reviews.insert(ordinal);
        }
        if suffix.is_empty() || suffix == "@" {
            return Err(DraftError::ChildMount);
        }
        let spelling = if let Some(global) = suffix.strip_prefix('@') {
            format!("slotid_{global}")
        } else {
            format!("slotid_vmod_{}_base_{suffix}", model.name)
        };
        let mount = hash_identifier(&spelling);
        if !mounts.insert(mount) {
            return Err(DraftError::ChildMount);
        }
        children.push(Child { item: *item, mount, offset, equipped: registration, quantity: 1 });
    }
    review(child_reviews, &draft.review_children, DraftError::ChildReview)?;
    let item = draft.item.unwrap_or(base.item);
    if item == 0 || !model.item_choices.contains(&item) {
        return Err(DraftError::InventoryItem);
    }
    let preset = draft.preset.unwrap_or(base.preset);
    if preset != 0 && !model_menu.configurations.iter().any(|&(_, key)| key == preset) {
        return Err(DraftError::Preset);
    }
    let title = draft.title.as_ref().or(base.kit_title.as_ref()).or(model.title.as_ref()).ok_or(DraftError::Title)?;
    if title.trim().is_empty() || title.chars().any(char::is_control) {
        return Err(DraftError::Title);
    }
    Ok(Recipe { model: draft.model, name: model.name.clone(), title: title.to_owned(), item, preset,
                group: draft.group, parts, children })
}
