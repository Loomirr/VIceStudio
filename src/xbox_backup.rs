//! Verified offline snapshots of Xbox GTA VI story files or an original indexed download.
use crate::{
    package::{central_entry_count, hash_exact, read_limited},
    xbox_asav::{StorySlot, slot_number, xbox_slot},
};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::{
    collections::{BTreeMap, BTreeSet},
    fs::{self, File, OpenOptions},
    io::{self, Read, Write},
    path::{Path, PathBuf},
};
use zip::{ZipArchive, ZipWriter, write::SimpleFileOptions};

#[cfg(windows)]
#[path = "xbox_stage.rs"]
pub(crate) mod stage;
#[cfg(windows)]
#[path = "xbox_sync.rs"]
pub(crate) mod sync;

const TITLE: &str = "2035456122";
const DATA: &str = "Save Game Data";
const HEADER: &str = "Save Game Header";
const INDEX: &str = "vice-xbox-backup.json";
const FORMAT: &str = "vice-xbox-backup-v1";
const MAX_INDEX: u64 = 4 << 20;
const MAX_FILE: u64 = 32 << 20;
const MAX_TOTAL: u64 = 512 << 20;
const MAX_FILES: usize = 4096;

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
struct Fingerprint {
    size: u64,
    sha256: String,
}

#[derive(Debug, Deserialize, Eq, PartialEq, Serialize)]
struct Member {
    path: String,
    #[serde(flatten)]
    fingerprint: Fingerprint,
}

#[derive(Debug, Deserialize, Eq, PartialEq, Serialize)]
struct Pair {
    data: String,
    header: String,
}

#[derive(Debug, Deserialize, Eq, PartialEq, Serialize)]
struct Manifest {
    format: String,
    indexed: bool,
    files: Vec<Member>,
    slots: Vec<Pair>,
}

#[derive(Clone)]
pub(crate) struct Summary {
    pub files: usize,
    pub slots: Vec<StorySlot>,
    pub indexed: bool,
}

#[derive(Clone)]
pub(crate) struct VerifiedSlot {
    pub slot: StorySlot,
    data: Fingerprint,
    header: Fingerprint,
}

#[derive(Debug, PartialEq)]
pub(crate) enum SlotDifference {
    Same(StorySlot),
    Changed {
        backup: StorySlot,
        current: StorySlot,
    },
    BackupOnly(StorySlot),
    CurrentOnly(StorySlot),
}

#[derive(Deserialize)]
struct OriginalIndex {
    schema: u32,
    complete: bool,
    target: Value,
    containers: Vec<OriginalContainer>,
    files: BTreeMap<String, Fingerprint>,
}

#[derive(Deserialize)]
struct OriginalContainer {
    container: OriginalName,
    manifest_path: String,
    atoms: Vec<OriginalAtom>,
}

#[derive(Deserialize)]
struct OriginalName {
    #[serde(rename = "fileName")]
    name: String,
}

#[derive(Deserialize)]
struct OriginalAtom {
    name: String,
    path: String,
    #[serde(flatten)]
    fingerprint: Fingerprint,
}

fn is_ordinary(metadata: &fs::Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        if metadata.file_attributes() & 0x400 != 0 {
            // Reparse point, including junctions.
            return false;
        }
    }
    !metadata.is_symlink() && (metadata.is_file() || metadata.is_dir())
}

fn original_file(root: &Path, relative: &str) -> Result<File> {
    let mut path = root.to_owned();
    for piece in relative.split('/') {
        path.push(piece);
        if !is_ordinary(&fs::symlink_metadata(&path)?) {
            return Err("The selected save contains a link or redirected path.".into());
        }
    }
    if !fs::metadata(&path)?.is_file() {
        return Err("Expected an ordinary save file.".into());
    }
    Ok(File::open(path)?)
}

fn fingerprint(file: &mut impl Read, size: u64) -> Result<Fingerprint> {
    if size > MAX_FILE {
        return Err("An Xbox save file exceeds the backup size limit.".into());
    }
    let sha256 = hash_exact(file, size)?
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect();
    Ok(Fingerprint { size, sha256 })
}

fn source_fingerprint(root: &Path, path: &str) -> Result<Fingerprint> {
    let mut file = original_file(root, path)?;
    let size = file.metadata()?.len();
    fingerprint(&mut file, size)
}

fn original_layout(mut read: impl FnMut(&str, u64) -> Result<Vec<u8>>) -> Result<Manifest> {
    let raw = read("backup.json", MAX_INDEX)?;
    let source: OriginalIndex = serde_json::from_slice(&raw)?;
    if source.schema != 1
        || !source.complete
        || source.files.len() >= MAX_FILES
        || !(source.target["title_id"].as_str() == Some(TITLE)
            || source.target["title_id"].as_u64() == TITLE.parse::<u64>().ok())
        || !source.target["scid"]
            .as_str()
            .is_some_and(|scid| scid.to_ascii_lowercase().ends_with("7952987a"))
    {
        return Err("Choose a complete original GTA VI Xbox download.".into());
    }
    let mut story_ids = BTreeSet::new();
    let mut names = BTreeSet::new();
    let mut expected = BTreeSet::from([
        "title_metadata.json".to_owned(),
        "container-index.json".to_owned(),
    ]);
    let mut slots = Vec::new();
    for (i, container) in source.containers.into_iter().enumerate() {
        if i >= MAX_FILES || !names.insert(container.container.name.clone()) {
            return Err("The original download lists duplicate or excessive containers.".into());
        }
        let prefix = format!("containers/{i:04}");
        if container.manifest_path != format!("{prefix}/manifest.raw.json")
            || !expected.insert(container.manifest_path)
        {
            return Err("An original container path is inconsistent.".into());
        }
        let mut atom_names = BTreeMap::new();
        for (j, atom) in container.atoms.into_iter().enumerate() {
            if j >= MAX_FILES
                || atom.path != format!("{prefix}/atoms/{j:04}.bin")
                || !expected.insert(atom.path.clone())
                || source.files.get(&atom.path) != Some(&atom.fingerprint)
                || atom_names.insert(atom.name, atom.path).is_some()
            {
                return Err(
                    "An original save file is inconsistent with the download inventory.".into(),
                );
            }
        }
        // A cloud container label may be opaque. Its checked ASAV pair identifies the slot.
        let label = &container.container.name;
        let prefix = label.rsplit_once(',').filter(|(_, suffix)| suffix.eq_ignore_ascii_case("savedGame"))
            .map_or(label.as_str(), |(name, _)| name);
        let named = slot_number(prefix).is_some();
        let Some(data) = atom_names.remove(DATA) else {
            if named || atom_names.contains_key(HEADER) {
                return Err("A story container is missing Save Game Data.".into());
            }
            continue;
        };
        let bytes = read(&data, MAX_FILE)?;
        if !named && !bytes.starts_with(b"ASAV") {
            continue;
        }
        let header = atom_names.remove(HEADER).ok_or("A story container is missing Save Game Header.")?;
        // Real Xbox downloads also hold ASAV profile containers (Player, SettingsProfileSettings). A container that
        // isn't named as a story slot and doesn't read as one isn't a story slot. Named SARC slots stay strict.
        let slot = match xbox_slot(&bytes, &read(&header, 0x128)?) {
            Ok(slot) => slot,
            Err(_) if !named => continue,
            Err(e) => return Err(e.into()),
        };
        if named && slot.name != prefix {
            return Err("A story container name and its ASAV slot disagree.".into());
        }
        if !story_ids.insert(slot.name) {
            return Err("Two Xbox containers claim the same story slot.".into());
        }
        slots.push(Pair { data, header });
    }
    if !source.files.keys().eq(expected.iter()) {
        return Err(
            "The original file inventory is incomplete or contains unexpected paths.".into(),
        );
    }
    let metadata: Value = serde_json::from_slice(&read("title_metadata.json", MAX_INDEX)?)?;
    if metadata != source.target {
        return Err("The title metadata differs from the original download index.".into());
    }
    let mut files: Vec<_> = source
        .files
        .into_iter()
        .map(|(path, fingerprint)| Member { path, fingerprint })
        .collect();
    files.push(Member {
        path: "backup.json".into(),
        fingerprint: fingerprint(&mut raw.as_slice(), raw.len() as u64)?,
    });
    Ok(Manifest {
        format: FORMAT.into(),
        indexed: true,
        files,
        slots,
    })
}

fn read_source_pair(root: &Path, data: &str, header: &str) -> Result<StorySlot> {
    let data = read_limited(&mut original_file(root, data)?, MAX_FILE)?;
    let header = read_limited(&mut original_file(root, header)?, 0x128)?;
    Ok(xbox_slot(&data, &header)?)
}

fn loose_layout(root: &Path) -> Result<Manifest> {
    let direct = root.join(DATA).exists() || root.join(HEADER).exists();
    let mut pairs = Vec::new();
    if direct {
        pairs.push((None, DATA.to_owned(), HEADER.to_owned()));
    }
    for item in fs::read_dir(root)? {
        let item = item?;
        let name = item.file_name().to_string_lossy().into_owned();
        if slot_number(&name).is_some() && (!direct || item.file_type()?.is_dir()) {
            pairs.push((
                Some(name.clone()),
                format!("{name}/{DATA}"),
                format!("{name}/{HEADER}"),
            ));
        }
    }
    if pairs.is_empty() {
        return Err(
            "Choose the original Xbox download or a folder with GTA VI Xbox story save pairs."
                .into(),
        );
    }
    if direct && pairs.len() > 1 {
        return Err(
            "Choose one slot folder or a folder of named slots. This folder contains both layouts."
                .into(),
        );
    }
    pairs.sort();
    let mut files = Vec::new();
    let mut slots = Vec::new();
    for (name, data, header) in pairs {
        let slot = read_source_pair(root, &data, &header)?;
        if name.is_some_and(|folder| folder != slot.name) {
            return Err("A story folder and its ASAV slot name disagree.".into());
        }
        for path in [&data, &header] {
            files.push(Member {
                path: path.clone(),
                fingerprint: source_fingerprint(root, path)?,
            });
        }
        slots.push(Pair { data, header });
    }
    Ok(Manifest {
        format: FORMAT.into(),
        indexed: false,
        files,
        slots,
    })
}

fn numbered(s: &str) -> bool {
    s.len() == 4 && s.bytes().all(|byte| byte.is_ascii_digit())
}

fn allowed_path(path: &str, indexed: bool) -> bool {
    let parts: Vec<_> = path.split('/').collect();
    match (indexed, parts.as_slice()) {
        (true, ["backup.json" | "container-index.json" | "title_metadata.json"]) => true,
        (true, ["containers", number, "manifest.raw.json"]) => numbered(number),
        (true, ["containers", number, "atoms", atom]) => {
            numbered(number) && atom.strip_suffix(".bin").is_some_and(numbered)
        }
        (false, [DATA | HEADER]) => true,
        (false, [name, DATA | HEADER]) => slot_number(name).is_some(),
        _ => false,
    }
}

fn validate(manifest: &Manifest) -> Result<()> {
    let mut total = 0u64;
    let mut paths = BTreeSet::new();
    if manifest.format != FORMAT
        || manifest.files.is_empty()
        || manifest.files.len() > MAX_FILES
        || manifest.slots.len() > 16
        || (manifest.slots.is_empty() && !manifest.indexed)
    {
        return Err("The VIce Xbox backup index is invalid or unsupported.".into());
    }
    for file in &manifest.files {
        let fp = &file.fingerprint;
        if !allowed_path(&file.path, manifest.indexed)
            || !paths.insert(file.path.as_str())
            || fp.size > MAX_FILE
            || fp.sha256.len() != 64
            || !fp.sha256.bytes().all(|byte| byte.is_ascii_hexdigit())
        {
            return Err("The backup index has an invalid, duplicate or oversized file.".into());
        }
        total += fp.size;
        if total > MAX_TOTAL {
            return Err("The Xbox backup exceeds the total size limit.".into());
        }
    }
    if manifest.indexed
        && !["backup.json", "title_metadata.json", "container-index.json"]
            .into_iter()
            .all(|path| paths.contains(path))
    {
        return Err("The backup is missing original download metadata.".into());
    }
    let mut used = BTreeSet::new();
    for pair in &manifest.slots {
        if [&pair.data, &pair.header]
            .into_iter()
            .any(|p| !paths.contains(p.as_str()) || !used.insert(p.as_str()))
        {
            return Err("The backup contains an incomplete or duplicate story pair.".into());
        }
    }
    if !manifest.indexed && used != paths {
        return Err("An Xbox story file is unpaired.".into());
    }
    Ok(())
}

fn source_manifest(root: &Path) -> Result<Manifest> {
    let directory = fs::symlink_metadata(root)?;
    if !directory.is_dir() || !is_ordinary(&directory) {
        return Err(
            "Choose the original Xbox download folder or a folder of story save pairs.".into(),
        );
    }
    let manifest = if root.join("backup.json").exists() {
        original_layout(|path, limit| read_limited(&mut original_file(root, path)?, limit))?
    } else {
        loose_layout(root)?
    };
    validate(&manifest)?;
    Ok(manifest)
}

pub(crate) fn inspect(root: &Path) -> Result<Summary> {
    let manifest = source_manifest(root)?;
    verified_source(root, &manifest)
}

/// Binds an editing session to verified file contents, including sibling slots.
#[cfg(windows)]
pub(crate) struct Download {
    root: PathBuf,
    manifest: Manifest,
    pub summary: Summary,
}

#[cfg(windows)]
impl Download {
    pub fn open(root: PathBuf) -> Result<Self> {
        let manifest = source_manifest(&root)?;
        let summary = verified_source(&root, &manifest)?;
        if summary.slots.is_empty() {
            return Err("No Xbox story slots found in this download.".into());
        }
        Ok(Self { root, manifest, summary })
    }

    pub fn recheck(&self) -> Result<()> {
        let fresh = source_manifest(&self.root)?;
        if fresh != self.manifest {
            return Err("The Xbox download changed. Reopen it before continuing.".into());
        }
        verified_source(&self.root, &fresh)?;
        Ok(())
    }

    pub fn read_slot(&self, index: usize) -> Result<(Vec<u8>, Vec<u8>)> {
        self.recheck()?;
        self.read_pair(index)
    }

    fn read_pair(&self, index: usize) -> Result<(Vec<u8>, Vec<u8>)> {
        let fresh = &self.manifest;
        let pair = fresh.slots.get(index).ok_or("Select a listed Xbox slot.")?;
        let hashes = file_fingerprints(fresh);
        let read = |name: &str, limit| -> Result<Vec<u8>> {
            let bytes = read_limited(&mut original_file(&self.root, name)?, limit)?;
            if &fingerprint(&mut bytes.as_slice(), bytes.len() as u64)? != hashes[name] {
                return Err("The selected Xbox file changed during verification.".into());
            }
            Ok(bytes)
        };
        let data = read(&pair.data, MAX_FILE)?;
        let header = read(&pair.header, 0x128)?;
        if xbox_slot(&data, &header)? != self.summary.slots[index] {
            return Err("Xbox story identity changed.".into());
        }
        Ok((data, header))
    }

    pub fn snapshot(&self, baseline: &Download, index: usize, data: &[u8], header: &[u8], parent: &Path) -> Result<PathBuf> {
        self.check_output(parent)?;
        baseline.check_output(parent)?;
        let selected = self.summary.slots.get(index).ok_or("Unknown slot.")?;
        if &xbox_slot(data, header)? != selected {
            return Err("The return slot no longer matches the Xbox download.".into());
        }
        self.recheck()?;
        baseline.recheck()?;
        let temp = tempfile::Builder::new().prefix(&format!("VIce Xbox {} ", chrono::Local::now().format("%Y%m%d-%H%M%S"))).tempdir_in(parent)?;
        backup(&baseline.root, &temp.path().join("Original.zip"))?;
        let set = temp.path().join("Story slots");
        fs::create_dir(&set)?;
        for (i, slot) in self.summary.slots.iter().enumerate() {
            let dir = set.join(&slot.name);
            fs::create_dir(&dir)?;
            let previous;
            let pair = if i == index {
                (data, header)
            } else {
                previous = self.read_pair(i)?;
                (previous.0.as_slice(), previous.1.as_slice())
            };
            for (name, bytes) in [(DATA, pair.0), (HEADER, pair.1)] {
                let mut file = OpenOptions::new().write(true).create_new(true).open(dir.join(name))?;
                file.write_all(bytes)?;
                file.sync_all()?;
                if fs::read(dir.join(name))? != bytes { return Err("Xbox copy failed verification.".into()); }
            }
        }
        let archive = temp.path().join("Edited stories.zip");
        backup(&set, &archive)?;
        self.recheck()?;
        baseline.recheck()?;
        Ok(temp.keep().join("Story slots"))
    }

    pub fn path(&self) -> &Path { &self.root }

    pub fn check_output(&self, parent: &Path) -> Result<()> {
        if parent.canonicalize()?.starts_with(self.root.canonicalize()?) {
            return Err("Choose a folder outside the original Xbox download.".into());
        }
        Ok(())
    }
}

fn verified_source(root: &Path, manifest: &Manifest) -> Result<Summary> {
    for file in &manifest.files {
        if source_fingerprint(root, &file.path)? != file.fingerprint {
            return Err("A downloaded Xbox file differs from its original SHA-256.".into());
        }
    }
    let fingerprints = file_fingerprints(manifest);
    let slots = manifest
        .slots
        .iter()
        .map(|pair| {
            let read = |path: &str, limit| -> Result<Vec<u8>> {
                let bytes = read_limited(&mut original_file(root, path)?, limit)?;
                if &fingerprint(&mut bytes.as_slice(), bytes.len() as u64)? != fingerprints[path] {
                    return Err("An Xbox story file changed while it was being read.".into());
                }
                Ok(bytes)
            };
            Ok(xbox_slot(
                &read(&pair.data, MAX_FILE)?,
                &read(&pair.header, 0x128)?,
            )?)
        })
        .collect::<Result<Vec<_>>>()?;
    Ok(Summary {
        files: manifest.files.len(),
        slots,
        indexed: manifest.indexed,
    })
}

fn open_backup(mut file: File) -> Result<(ZipArchive<File>, Manifest)> {
    if file.metadata()?.len() > MAX_TOTAL + MAX_INDEX + (4 << 20) {
        return Err("The Xbox backup ZIP exceeds the size limit.".into());
    }
    let count = central_entry_count(&mut file)?;
    if !(2..=MAX_FILES + 1).contains(&count) {
        return Err("The Xbox backup ZIP has an invalid member count.".into());
    }
    let mut archive = ZipArchive::new(file)?;
    let index = read_limited(&mut archive.by_name(INDEX)?, MAX_INDEX)?;
    let manifest: Manifest = serde_json::from_slice(&index)?;
    validate(&manifest)?;
    if count != archive.len() || count != manifest.files.len() + 1 {
        return Err("The ZIP directory differs from the backup index.".into());
    }
    Ok((archive, manifest))
}

fn verified(archive: &mut ZipArchive<File>, manifest: &Manifest) -> Result<Summary> {
    if manifest.indexed {
        let original =
            original_layout(|path, limit| read_limited(&mut archive.by_name(path)?, limit))?;
        if &original != manifest {
            return Err(
                "The VIce backup inventory differs from the original download index.".into(),
            );
        }
    }
    for file in &manifest.files {
        let mut member = archive.by_name(&file.path)?;
        if !member.is_file()
            || member.size() != file.fingerprint.size
            || fingerprint(&mut member, file.fingerprint.size)? != file.fingerprint
        {
            return Err("An archived Xbox file failed its SHA-256 check.".into());
        }
    }
    let mut found = BTreeSet::new();
    let mut slots = Vec::new();
    for pair in &manifest.slots {
        let data = read_limited(&mut archive.by_name(&pair.data)?, MAX_FILE)?;
        let header = read_limited(&mut archive.by_name(&pair.header)?, 0x128)?;
        let slot = xbox_slot(&data, &header)?;
        if !found.insert(slot.name.clone())
            || (!manifest.indexed
                && pair.data.contains('/')
                && !pair.data.starts_with(&format!("{}/", slot.name)))
        {
            return Err("An archived story slot is duplicated or under the wrong name.".into());
        }
        slots.push(slot);
    }
    Ok(Summary {
        files: manifest.files.len(),
        slots,
        indexed: manifest.indexed,
    })
}

pub(crate) fn verify(path: &Path) -> Result<(Summary, Vec<VerifiedSlot>)> {
    let (mut archive, manifest) = open_backup(File::open(path)?)?;
    let summary = verified(&mut archive, &manifest)?;
    let fingerprints = file_fingerprints(&manifest);
    let selections = summary
        .slots
        .iter()
        .zip(&manifest.slots)
        .map(|(slot, pair)| VerifiedSlot {
            slot: slot.clone(),
            data: fingerprints[pair.data.as_str()].clone(),
            header: fingerprints[pair.header.as_str()].clone(),
        })
        .collect();
    Ok((summary, selections))
}

fn file_fingerprints(manifest: &Manifest) -> BTreeMap<&str, &Fingerprint> {
    manifest
        .files
        .iter()
        .map(|file| (file.path.as_str(), &file.fingerprint))
        .collect()
}

fn story_inventory(
    manifest: &Manifest,
    summary: Summary,
) -> BTreeMap<String, (StorySlot, [&Fingerprint; 2])> {
    let fingerprints = file_fingerprints(manifest);
    summary
        .slots
        .into_iter()
        .zip(&manifest.slots)
        .map(|(slot, pair)| {
            let hashes = [
                fingerprints[pair.data.as_str()],
                fingerprints[pair.header.as_str()],
            ];
            (slot.name.clone(), (slot, hashes))
        })
        .collect()
}

pub(crate) fn compare(path: &Path, current_root: &Path) -> Result<Vec<SlotDifference>> {
    let (mut archive, backup_manifest) = open_backup(File::open(path)?)?;
    let backup_summary = verified(&mut archive, &backup_manifest)?;
    let current_manifest = source_manifest(current_root)?;
    let current_summary = verified_source(current_root, &current_manifest)?;
    if backup_summary.slots.is_empty() || current_summary.slots.is_empty() {
        return Err("Choose two copies that include recognized Xbox story slots.".into());
    }

    let backup = story_inventory(&backup_manifest, backup_summary);
    let mut current = story_inventory(&current_manifest, current_summary);
    let mut differences = BTreeMap::new();
    for (name, (backup_slot, backup_hashes)) in backup {
        let difference = match current.remove(&name) {
            Some((_, current_hashes)) if backup_hashes == current_hashes => {
                SlotDifference::Same(backup_slot)
            }
            Some((current_slot, _)) => SlotDifference::Changed {
                backup: backup_slot,
                current: current_slot,
            },
            None => SlotDifference::BackupOnly(backup_slot),
        };
        differences.insert(name, difference);
    }
    differences.extend(
        current
            .into_iter()
            .map(|(name, (slot, _))| (name, SlotDifference::CurrentOnly(slot))),
    );
    Ok(differences.into_values().collect())
}

pub(crate) fn backup(root: &Path, output: &Path) -> Result<Summary> {
    let manifest = source_manifest(root)?;
    let parent = output
        .parent()
        .filter(|p| p.is_dir())
        .ok_or("Choose an existing folder for the ZIP.")?;
    let mut temp = tempfile::NamedTempFile::new_in(parent)?;
    let mut zip = ZipWriter::new(temp.as_file_mut());
    let options = SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
    zip.start_file(INDEX, options)?;
    zip.write_all(&serde_json::to_vec(&manifest)?)?;
    for file in &manifest.files {
        zip.start_file(&file.path, options)?;
        let size = file.fingerprint.size;
        if io::copy(
            &mut original_file(root, &file.path)?.take(size + 1),
            &mut zip,
        )? != size
        {
            return Err("An input file changed while the Xbox backup was written.".into());
        }
    }
    zip.finish()?.sync_all()?;
    let (mut archive, written) = open_backup(temp.reopen()?)?;
    if manifest != written || manifest != source_manifest(root)? {
        return Err("The input or archive inventory changed during Xbox backup.".into());
    }
    let summary = verified(&mut archive, &written)?;
    drop(archive);
    temp.persist_noclobber(output)?;
    Ok(summary)
}

pub(crate) fn restore(path: &Path, parent: &Path) -> Result<(PathBuf, Summary)> {
    let (mut archive, manifest) = open_backup(File::open(path)?)?;
    let summary = verified(&mut archive, &manifest)?;
    let staged = tempfile::Builder::new()
        .prefix("VIce Xbox restored ")
        .tempdir_in(parent)?;
    for file in &manifest.files {
        recover_file(
            &mut archive,
            &file.path,
            &file.fingerprint,
            staged.path(),
            &file.path,
        )?;
    }
    if manifest != source_manifest(staged.path())? {
        return Err("The restored folder differs from the backup inventory.".into());
    }
    Ok((staged.keep(), summary))
}

pub(crate) fn recover_slot(
    path: &Path,
    parent: &Path,
    chosen: &VerifiedSlot,
) -> Result<(PathBuf, Summary)> {
    let (mut archive, manifest) = open_backup(File::open(path)?)?;
    let summary = verified(&mut archive, &manifest)?;
    let pair = summary
        .slots
        .iter()
        .zip(&manifest.slots)
        .find_map(|(slot, pair)| (slot == &chosen.slot).then_some(pair))
        .ok_or(
            "This backup no longer has the selected story slot. Reopen it to review the contents.",
        )?;
    let fingerprints = file_fingerprints(&manifest);
    if fingerprints[pair.data.as_str()] != &chosen.data
        || fingerprints[pair.header.as_str()] != &chosen.header
    {
        return Err(
            "The selected story slot changed. Reopen the backup to review it again.".into(),
        );
    }
    let staged = tempfile::Builder::new()
        .prefix(&format!("VIce Xbox {} ", chosen.slot.name))
        .tempdir_in(parent)?;
    recover_file(&mut archive, &pair.data, &chosen.data, staged.path(), DATA)?;
    recover_file(
        &mut archive,
        &pair.header,
        &chosen.header,
        staged.path(),
        HEADER,
    )?;
    let restored = inspect(staged.path())?;
    if restored.slots.as_slice() != std::slice::from_ref(&chosen.slot) {
        return Err("The recovered folder does not contain the selected story slot.".into());
    }
    Ok((staged.keep(), restored))
}

fn recover_file(
    archive: &mut ZipArchive<File>,
    entry: &str,
    expected: &Fingerprint,
    root: &Path,
    relative: &str,
) -> Result<()> {
    let destination = root.join(relative);
    fs::create_dir_all(destination.parent().unwrap())?;
    let mut output = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&destination)?;
    let mut member = archive.by_name(entry)?;
    io::copy(&mut member.by_ref().take(expected.size + 1), &mut output)?;
    output.sync_all()?;
    if &source_fingerprint(root, relative)? != expected {
        return Err("A restored Xbox file failed its SHA-256 check.".into());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::xbox_asav::fixture;
    use serde_json::json;

    fn put(root: &Path, path: &str, bytes: &[u8]) {
        let p = root.join(path);
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(p, bytes).unwrap();
    }

    fn numbered_pair(root: &Path, index: u32) {
        let (data, header) = fixture(index);
        put(root, &format!("SARC{index:04}/{DATA}"), &data);
        put(root, &format!("SARC{index:04}/{HEADER}"), &header);
    }

    #[test]
    fn preserves_manual_siblings_and_autosave_in_a_new_restore_folder() {
        let source = tempfile::tempdir().unwrap();
        for index in [12, 13, 15] {
            numbered_pair(source.path(), index);
        }
        let local = tempfile::tempdir().unwrap();
        let path = local.path().join("story.zip");
        let summary = backup(source.path(), &path).unwrap();
        assert_eq!(summary.files, 6);
        assert!(!summary.indexed);
        assert_eq!(
            summary
                .slots
                .iter()
                .map(|s| s.name.as_str())
                .collect::<Vec<_>>(),
            ["SARC0012", "SARC0013", "SARC0015"]
        );
        assert!(summary.slots[2].autosave);
        let existing = fs::read(&path).unwrap();
        assert!(backup(source.path(), &path).is_err());
        assert_eq!(fs::read(&path).unwrap(), existing);
        let (restored, restored_summary) = restore(&path, local.path()).unwrap();
        assert!(restored.starts_with(local.path()));
        assert_ne!(restored, source.path());
        assert_eq!(restored_summary.slots, summary.slots);
        for file in source_manifest(source.path()).unwrap().files {
            assert_eq!(
                fs::read(restored.join(&file.path)).unwrap(),
                fs::read(source.path().join(&file.path)).unwrap()
            );
        }
        assert_eq!(inspect(&restored).unwrap().slots, summary.slots);
    }

    #[test]
    fn comparison_detects_changed_bytes_even_when_the_metadata_is_identical() {
        let original = tempfile::tempdir().unwrap();
        for index in [11, 12, 15] {
            numbered_pair(original.path(), index);
        }
        let output = tempfile::tempdir().unwrap();
        let zip = output.path().join("original.zip");
        backup(original.path(), &zip).unwrap();
        let current = tempfile::tempdir().unwrap();
        let root = current.path();
        for index in [13, 15] {
            numbered_pair(root, index);
        }
        let (data, header) = crate::xbox_asav::fixture_with_payload(12, 0x13);
        put(root, &format!("SARC0012/{DATA}"), &data);
        put(root, &format!("SARC0012/{HEADER}"), &header);

        let changes = compare(&zip, root).unwrap();
        assert!(matches!(&changes[0], SlotDifference::BackupOnly(slot) if slot.name == "SARC0011"));
        assert!(matches!(
            &changes[1],
            SlotDifference::Changed { backup, current }
                if backup.name == "SARC0012" && backup == current
        ));
        assert!(
            matches!(&changes[2], SlotDifference::CurrentOnly(slot) if slot.name == "SARC0013")
        );
        assert!(matches!(&changes[3], SlotDifference::Same(slot) if slot.autosave));
        assert_eq!(
            fs::read(root.join(format!("SARC0012/{DATA}"))).unwrap(),
            data
        );
        put(root, &format!("SARC0012/{HEADER}"), &[0; 0x128]);
        assert!(compare(&zip, root).is_err());
    }

    #[test]
    fn recovers_one_autosave_and_rejects_changed_source_bytes() {
        let source = tempfile::tempdir().unwrap();
        numbered_pair(source.path(), 12);
        numbered_pair(source.path(), 15);
        let output = tempfile::tempdir().unwrap();
        let zip = output.path().join("original.zip");
        backup(source.path(), &zip).unwrap();
        let (_, listed) = verify(&zip).unwrap();
        let chosen = listed.iter().find(|entry| entry.slot.autosave).unwrap();
        let (recovered, summary) = recover_slot(&zip, output.path(), chosen).unwrap();
        assert_eq!(summary.slots, [chosen.slot.clone()]);
        assert_eq!(fs::read_dir(&recovered).unwrap().count(), 2);
        let (expected_data, expected_header) = fixture(15);
        assert_eq!(fs::read(recovered.join(DATA)).unwrap(), expected_data);
        assert_eq!(fs::read(recovered.join(HEADER)).unwrap(), expected_header);
        assert_eq!(inspect(source.path()).unwrap().slots.len(), 2);

        let (data, header) = crate::xbox_asav::fixture_with_payload(15, 0x13);
        put(source.path(), &format!("SARC0015/{DATA}"), &data);
        put(source.path(), &format!("SARC0015/{HEADER}"), &header);
        let changed = output.path().join("changed.zip");
        backup(source.path(), &changed).unwrap();
        let count = fs::read_dir(output.path()).unwrap().count();
        assert!(recover_slot(&changed, output.path(), chosen).is_err());
        assert_eq!(fs::read_dir(output.path()).unwrap().count(), count);
    }

    #[test]
    fn preserves_original_index_and_nonstory_files_from_an_indexed_download() {
        let source = tempfile::tempdir().unwrap();
        let root = source.path();
        let target = json!({"title_id": TITLE, "scid": "00000000-0000-0000-0000-00007952987a"});
        let (data, header) = fixture(12);
        let files = [
            ("title_metadata.json", serde_json::to_vec(&target).unwrap()),
            ("container-index.json", b"[]".to_vec()),
            ("containers/0000/manifest.raw.json", b"{}".to_vec()),
            ("containers/0000/atoms/0000.bin", data),
            ("containers/0000/atoms/0001.bin", header.to_vec()),
            ("containers/0001/manifest.raw.json", b"{}".to_vec()),
            (
                "containers/0001/atoms/0000.bin",
                b"profile settings".to_vec(),
            ),
        ];
        for (path, bytes) in &files {
            put(root, path, bytes);
        }
        let manifest: BTreeMap<_, _> = files
            .iter()
            .map(|(path, _)| (*path, source_fingerprint(root, path).unwrap()))
            .collect();
        let atom = |name, path| json!({"name": name, "path": path, "size": manifest[path].size, "sha256": manifest[path].sha256});
        let inventory = json!({"schema": 1, "complete": true, "target": target, "files": manifest, "containers": [
            {"container": {"fileName": "SARC0012"}, "manifest_path": "containers/0000/manifest.raw.json", "atoms": [
                atom(DATA, "containers/0000/atoms/0000.bin"), atom(HEADER, "containers/0000/atoms/0001.bin")]},
            {"container": {"fileName": "SettingsProfileSettings"}, "manifest_path": "containers/0001/manifest.raw.json", "atoms": [
                atom(DATA, "containers/0001/atoms/0000.bin")]}
        ]});
        put(
            root,
            "backup.json",
            &serde_json::to_vec(&inventory).unwrap(),
        );
        put(root, "editable/test-draft.bin", b"not the original");
        let local = tempfile::tempdir().unwrap();
        let output = local.path().join("original.zip");
        let summary = backup(root, &output).unwrap();
        assert!(summary.indexed);
        assert_eq!(summary.files, 8);
        assert_eq!(summary.slots.len(), 1);
        let (restored, _) = restore(&output, local.path()).unwrap();
        let (_, slots) = verify(&output).unwrap();
        let (single, _) = recover_slot(&output, local.path(), &slots[0]).unwrap();
        assert_eq!(fs::read_dir(single).unwrap().count(), 2);
        let loose = tempfile::tempdir().unwrap();
        numbered_pair(loose.path(), 12);
        assert!(
            matches!(compare(&output, loose.path()).unwrap().as_slice(), [SlotDifference::Same(slot)] if slot.name == "SARC0012")
        );
        assert!(!restored.join("editable").exists());
        for (path, bytes) in files {
            assert_eq!(fs::read(restored.join(path)).unwrap(), bytes);
        }
        put(root, "containers/0001/atoms/0000.bin", b"badfile settings");
        let bad = local.path().join("bad.zip");
        assert!(backup(root, &bad).is_err());
        assert!(!bad.exists());
    }

    #[test]
    fn rejects_incomplete_sources_and_unsafe_or_drifted_archives() {
        let source = tempfile::tempdir().unwrap();
        let local = tempfile::tempdir().unwrap();
        let missing = local.path().join("missing.zip");
        put(source.path(), "SARC0012/Save Game Data", &fixture(12).0);
        assert!(backup(source.path(), &missing).is_err());
        assert!(!missing.exists());

        numbered_pair(source.path(), 12);
        let mut manifest = source_manifest(source.path()).unwrap();
        let damaged = local.path().join("damaged.zip");
        let make_archive = |path: &Path, manifest: &Manifest| {
            let mut zip = ZipWriter::new(File::create(path).unwrap());
            let options = SimpleFileOptions::default();
            zip.start_file(INDEX, options).unwrap();
            zip.write_all(&serde_json::to_vec(manifest).unwrap())
                .unwrap();
            for file in &manifest.files {
                zip.start_file(&file.path, options).unwrap();
                zip.write_all(&vec![0xfe; file.fingerprint.size as usize])
                    .unwrap();
            }
            zip.finish().unwrap();
        };
        make_archive(&damaged, &manifest);
        assert!(verify(&damaged).is_err());
        assert!(restore(&damaged, local.path()).is_err());
        let unsafe_path = local.path().join("unsafe.zip");
        manifest.files[0].path = "../outside.bin".into();
        make_archive(&unsafe_path, &manifest);
        assert!(restore(&unsafe_path, local.path()).is_err());
        assert_eq!(fs::read_dir(local.path()).unwrap().count(), 2);
    }
}
