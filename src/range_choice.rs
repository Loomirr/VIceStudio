//! Reusable ordered native ranges and typed packed component selections.
use crate::draft_composer::{Draft, NativeBacking, NativeConfiguration, PartChoice, menu::SourceMenus};
use serde::{Deserialize, Serialize};
use std::{collections::{BTreeMap, BTreeSet}, fs::File, io::{Read, Write}, path::Path};

const MAX_FILE: usize = 1024 * 1024;

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Range {
    pub configuration: u32,
    #[serde(with = "digest")]
    pub source_sha256: [u8; 32],
    pub start: u32,
    pub length: u32,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct TypedChoice { pub part: u32 }

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub(super) enum Piece { Range(Range), Part(TypedChoice) }

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Selection {
    pub model: u32,
    pub configuration: u32,
    #[serde(with = "digest")]
    pub menu_sha256: [u8; 32],
    #[serde(with = "digest")]
    pub source_sha256: [u8; 32],
    pub pieces: Vec<Piece>,
    pub reviews: Vec<u32>,
}

mod digest {
    use serde::{Deserialize, Deserializer, Serializer};
    use serde::de::Error;

    pub fn serialize<S: Serializer>(value: &[u8; 32], serializer: S) -> Result<S::Ok, S::Error> {
        let text: String = value.iter().map(|byte| format!("{byte:02x}")).collect();
        serializer.serialize_str(&text)
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(input: D) -> Result<[u8; 32], D::Error> {
        let text = String::deserialize(input)?;
        if text.len() != 64 || !text.bytes().all(|byte| byte.is_ascii_hexdigit()) {
            return Err(D::Error::custom("Expected a 64-digit source fingerprint"));
        }
        let mut value = [0; 32];
        for (index, byte) in value.iter_mut().enumerate() {
            *byte = u8::from_str_radix(&text[index * 2..index * 2 + 2], 16).map_err(D::Error::custom)?;
        }
        Ok(value)
    }
}

pub(super) fn configuration<'a>(menu: &SourceMenus, backing: &'a NativeBacking, model: u32, ordinal: u32)
    -> Result<&'a NativeConfiguration, String> {
    let row = menu.models.binary_search_by_key(&model, |row| row.model).ok()
        .and_then(|index| menu.models.get(index)).ok_or("Choose a native receiving vehicle")?;
    let &(spec, config) = row.configurations.get(ordinal as usize).ok_or("Choose a same-model native configuration")?;
    backing.configurations.get(&(model, spec, config)).ok_or_else(|| "The selected native configuration is missing".into())
}

impl Selection {
    pub(super) fn original(menu: &SourceMenus, backing: &NativeBacking, draft: &Draft) -> Result<Self, String> {
        let row = configuration(menu, backing, draft.model, draft.configuration)?;
        Ok(Self { model: draft.model, configuration: draft.configuration, menu_sha256: draft.menu_revision,
            source_sha256: draft.source_fingerprint, reviews: vec![], pieces: vec![Piece::Range(Range {
                configuration: draft.configuration, source_sha256: row.fingerprint, start: 0,
                length: row.ordered_words.len() as u32,
            })] })
    }

    pub(super) fn lower(&self, menu: &SourceMenus, backing: &NativeBacking, metadata: &Draft) -> Result<(Draft, Vec<u32>), String> {
        if self.menu_sha256 != backing.menu_revision || self.menu_sha256 != metadata.menu_revision {
            return Err("This packed configuration belongs to a different native catalogue revision.".into());
        }
        if (self.model, self.configuration, self.source_sha256) != (metadata.model, metadata.configuration, metadata.source_fingerprint) {
            return Err("Select the packed configuration’s exact receiving vehicle and starting configuration.".into());
        }
        let model = menu.models.binary_search_by_key(&self.model, |row| row.model).ok()
            .and_then(|index| menu.models.get(index)).ok_or("Unknown native model")?;
        let native_scope = &backing.models.get(&self.model).ok_or("Unknown native model")?.installed_words;
        let original = configuration(menu, backing, self.model, self.configuration)?;
        if original.fingerprint != self.source_sha256 {
            return Err("The packed configuration's starting vector changed.".into());
        }
        let extra: BTreeSet<_> = model.additions.iter().chain(model.pools.iter()
            .flat_map(|&pool| menu.pools[pool as usize].1.iter())).map(|&ordinal| menu.typed_parts[ordinal as usize].0).collect();
        let mut required = BTreeSet::new();
        let mut parts = Vec::new();
        let mut provenance = BTreeMap::new();
        for piece in &self.pieces {
            let mut append = |word, source| {
                if word == 0 || backing.fixed_plates.contains(&word) || provenance.insert(word, source).is_some() {
                    return Err("The ordered selection contains a repeated, invalid or fixed-plate component.");
                }
                parts.push(word);
                Ok(())
            };
            match piece {
                Piece::Range(range) => {
                    let row = configuration(menu, backing, self.model, range.configuration)?;
                    if row.fingerprint != range.source_sha256 { return Err("A selected donor range changed.".into()); }
                    let end = range.start.checked_add(range.length).ok_or("The native range does not fit its source")?;
                    let slice = row.ordered_words.get(range.start as usize..end as usize)
                        .filter(|words| !words.is_empty()).ok_or("The native range does not fit its source")?;
                    for (index, &word) in slice.iter().enumerate() {
                        append(word, PartChoice::SameModelConfig { configuration: range.configuration,
                            position: range.start + index as u32 })?;
                    }
                }
                Piece::Part(selected) => {
                    let ordinal = selected.part as usize;
                    let &(word, _) = menu.typed_parts.get(ordinal).ok_or("Choose a typed component from the current catalogue")?;
                    let ambiguous = ordinal.checked_sub(1).and_then(|prior| menu.typed_parts.get(prior)).is_some_and(|row| row.0 == word)
                        || menu.typed_parts.get(ordinal + 1).is_some_and(|row| row.0 == word);
                    if ambiguous || !(native_scope.contains(&word) || extra.contains(&word)) { required.insert(selected.part); }
                    append(word, PartChoice::Typed(selected.part))?;
                }
            }
        }
        let actual: BTreeSet<_> = self.reviews.iter().copied().collect();
        if actual != required || actual.len() != self.reviews.len() { return Err("Review each exact global or multi-slot choice.".into()); }
        if parts.is_empty() { return Err("Select at least one component for the packed vehicle.".into()); }
        let original_positions: BTreeMap<_, _> = original.ordered_words.iter().enumerate()
            .map(|(position, &word)| (word, position)).collect();
        let kept = increasing(&parts, &original_positions);
        let mut result = metadata.clone();
        result.remove = original.ordered_words.iter().enumerate().filter(|(_, word)| !provenance.contains_key(word))
            .map(|(position, _)| position as u32).collect();
        result.moves.clear(); result.insert.clear(); result.review_parts.clear();
        for (position, &word) in parts.iter().enumerate() {
            match original_positions.get(&word) {
                Some(&old) if !kept.contains(&word) => result.moves.push((position as u32, old as u32)),
                Some(_) => {},
                None => {
                    let source = provenance[&word];
                    result.insert.push((position as u32, source));
                    if let PartChoice::Typed(ordinal) = source
                        && required.contains(&ordinal) { result.review_parts.push(ordinal); }
                }
            }
        }
        Ok((result, parts))
    }
}

fn increasing(target: &[u32], initial: &BTreeMap<u32, usize>) -> BTreeSet<u32> {
    let common: Vec<_> = target.iter().filter_map(|word| initial.get(word).map(|position| (*word, *position))).collect();
    let mut ends = Vec::new();
    let mut indexes = Vec::new();
    let mut prior = Vec::new();
    for (index, &(_, position)) in common.iter().enumerate() {
        let rank = ends.partition_point(|&tail| tail < position);
        prior.push(rank.checked_sub(1).map(|previous| indexes[previous]));
        if rank == ends.len() { ends.push(position); indexes.push(index); }
        else { ends[rank] = position; indexes[rank] = index; }
    }
    let mut kept = BTreeSet::new();
    let mut previous = indexes.last().copied();
    while let Some(index) = previous {
        kept.insert(common[index].0);
        previous = prior[index];
    }
    kept
}

#[derive(Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Stored {
    version: u32,
    pub label: String,
    pub packed: Selection,
}

impl Stored {
    pub(super) fn new(label: String, packed: Selection) -> Self {
        Self { version: 1, label, packed }
    }

    pub(super) fn read(path: &Path) -> Result<Self, String> {
        let mut bytes = Vec::new();
        File::open(path).map_err(|e| e.to_string())?.take((MAX_FILE + 1) as u64)
            .read_to_end(&mut bytes).map_err(|e| e.to_string())?;
        if bytes.len() > MAX_FILE { return Err("The packed configuration file is too large.".into()); }
        let file: Self = serde_json::from_slice(&bytes).map_err(|e| e.to_string())?;
        if file.version != 1 { return Err("This packed configuration file version is unsupported.".into()); }
        Ok(file)
    }

    pub(super) fn write(&self, path: &Path) -> Result<(), String> {
        let parent = path.parent().filter(|folder| !folder.as_os_str().is_empty()).unwrap_or(Path::new("."));
        let mut file = tempfile::NamedTempFile::new_in(parent).map_err(|e| e.to_string())?;
        let bytes = serde_json::to_vec_pretty(self).map_err(|e| e.to_string())?;
        if bytes.len() > MAX_FILE { return Err("The packed configuration is too large to save.".into()); }
        file.write_all(&bytes).and_then(|_| file.as_file().sync_all()).map_err(|e| e.to_string())?;
        file.persist(path).map_err(|e| e.error.to_string())?;
        Ok(())
    }
}
