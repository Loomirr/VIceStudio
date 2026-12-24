//! Readable story-slot inputs and verified, non-replacing exports.
use std::{
    collections::{HashMap, HashSet},
    error::Error,
    fs::{self, File},
    io::{Read, Seek, SeekFrom, Write},
    path::{Path, PathBuf},
    sync::OnceLock,
};

use sha2::{Digest, Sha256};
use tempfile::NamedTempFile;
use zip::{CompressionMethod, ZipArchive, ZipWriter, write::SimpleFileOptions};

const MAX_ARCHIVE: u64 = 512 << 20;
const MAX_SLOT: u64 = 32 << 20;
const MAX_SFO: u64 = 1 << 20;
const MAX_ENTRIES: usize = 4096;
const JSAV: &[u8; 8] = b"JSAV\x03\0\0\0";
type Inner<T> = Result<T, Box<dyn Error>>;
type Hash = [u8; 32];

#[derive(Clone, Debug)]
pub struct SlotInfo {
    pub member: String,
    pub name: String,
    pub mission: Option<String>,
    /// Original console UTC timestamp, seconds since the Unix epoch.
    pub timestamp: Option<i64>,
}

struct Member {
    name: String,
    size: u64,
    hash: Hash,
}

pub struct Package {
    path: PathBuf,
    source_hash: Hash,
    loose_sidecar_hash: Option<Hash>,
    synthetic: bool,
    members: Option<Vec<Member>>,
    pub slots: Vec<SlotInfo>,
}

impl Package {
    pub fn open(path: &Path) -> Result<Self, String> {
        Self::open_inner(path).map_err(|e| e.to_string())
    }

    pub(crate) fn source_digest(&self) -> [u8; 32] {
        self.source_hash
    }

    pub fn is_zip(&self) -> bool {
        self.members.is_some()
    }

    pub fn is_synthetic(&self) -> bool {
        self.synthetic
    }

    /// Recognize a single readable provider workspace, flat or in its original wrapper.
    pub fn is_return_workspace(&self) -> Result<bool, String> {
        let (Some(members), [slot]) = (&self.members, self.slots.as_slice()) else {
            return Ok(false);
        };
        if self.synthetic || slot.mission.is_none() || slot.timestamp.is_none() {
            return Ok(false);
        }
        let prefix = if slot.member == slot.name {
            String::new()
        } else {
            let directory = if slot.name == "memory.dat" {
                "sdimg_sce_sdmemory/".into()
            } else {
                format!("sdimg_SAVEDATA{}/", slot.name)
            };
            if slot.member != format!("{directory}{}", slot.name) {
                return Ok(false);
            }
            // The provider wrapper's metadata identifies the protected output name.
            let mut archive = ZipArchive::new(self.checked_source().map_err(|e| e.to_string())?)
                .map_err(|e| e.to_string())?;
            let Ok(mut metadata) = archive.by_name(&format!("{directory}chives.json")) else {
                return Ok(false);
            };
            let json = read_limited(&mut metadata, MAX_SFO).map_err(|e| e.to_string())?;
            let meta: serde_json::Value =
                serde_json::from_slice(&json).map_err(|e| e.to_string())?;
            if meta["encrypted_name"].as_str() != Some(directory.trim_end_matches('/')) {
                return Ok(false);
            }
            directory
        };
        let has_other_workspace = members.iter().any(|member| {
            let Some(path) = member.name.strip_prefix(&prefix) else {
                return true;
            };
            let lower = path.to_ascii_lowercase();
            (path.contains('/') && !path.starts_with("sce_sys/"))
                || lower.split('/').any(|part| part.starts_with("sdimg_"))
                || lower.contains("/sce_sys/")
        });
        if has_other_workspace {
            return Ok(false);
        }
        crate::save::Save::load(&self.read_slot(0)?)?;
        Ok(true)
    }

    pub fn read_slot(&self, index: usize) -> Result<Vec<u8>, String> {
        self.read_inner(index).map_err(|e| e.to_string())
    }

    pub(crate) fn slot_icon(&self, index: usize) -> Option<Vec<u8>> {
        let slot = self.slots.get(index)?;
        let prefix = slot.member.strip_suffix(&slot.name)?;
        let mut archive = ZipArchive::new(self.checked_source().ok()?).ok()?;
        let mut entry = archive
            .by_name(&format!("{prefix}sce_sys/icon0.png"))
            .ok()?;
        let data = read_limited(&mut entry, 2 << 20).ok()?;
        if data.get(..8)? != b"\x89PNG\r\n\x1a\n" || data.get(12..16)? != b"IHDR" {
            return None;
        }
        for start in [16, 20] {
            let dimension = u32::from_be_bytes(data.get(start..start + 4)?.try_into().ok()?);
            if !(1..=1024).contains(&dimension) {
                return None;
            }
        }
        Some(data)
    }

    #[cfg(windows)]
    pub(crate) fn ps5_story_asav(&self) -> Result<Vec<u8>, String> {
        let (name, _) = self.return_identity()?;
        let slot = &self.slots[0];
        let prefix = slot
            .member
            .strip_suffix(&name)
            .ok_or("Invalid PS5 story path.")?;
        let expected = if name == "memory.dat" {
            "SARC0015"
        } else {
            &name
        };
        let mut archive =
            ZipArchive::new(self.checked_source().map_err(|error| error.to_string())?)
                .map_err(|error| error.to_string())?;
        let mut sidecar = archive
            .by_name(&format!("{prefix}chives.dat"))
            .map_err(|_| "This PS5 workspace lacks its original chives.dat sidecar.")?;
        let wrapper = read_limited(&mut sidecar, MAX_SLOT).map_err(|error| error.to_string())?;
        crate::xbox_asav::ps5_slot_from_sidecar(&wrapper, expected).map_err(str::to_owned)
    }

    /// Identity from the same workspace that supplied the selected story file.
    pub fn return_identity(&self) -> Result<(String, String), String> {
        if !self.is_return_workspace()? {
            return Err(
                "Choose a single readable PS5 slot export with its original metadata.".into(),
            );
        }
        let slot = &self.slots[0];
        let prefix = slot
            .member
            .strip_suffix(&slot.name)
            .ok_or("Invalid slot path.")?;
        let mut archive = ZipArchive::new(self.checked_source().map_err(|e| e.to_string())?)
            .map_err(|e| e.to_string())?;
        let mut member = archive
            .by_name(&format!("{prefix}sce_sys/param.sfo"))
            .map_err(|e| e.to_string())?;
        let raw = read_limited(&mut member, MAX_SFO).map_err(|e| e.to_string())?;
        let mut account = None;
        let mut title = None;
        let mut directory = None;
        visit_sfo(&raw, |key, fmt, data| {
            match (key, fmt) {
                (b"ACCOUNT_ID", 0x0004) if account.is_none() && data.len() == 8 => {
                    account = Some(u64::from_le_bytes(data.try_into().ok()?));
                }
                (b"TITLE_ID", 0x0204) if title.is_none() => {
                    title = Some(
                        std::str::from_utf8(data.split(|c| *c == 0).next()?)
                            .ok()?
                            .to_owned(),
                    );
                }
                (b"SAVEDATA_DIRECTORY", 0x0204) if directory.is_none() => {
                    directory = Some(
                        std::str::from_utf8(data.split(|c| *c == 0).next()?)
                            .ok()?
                            .to_owned(),
                    );
                }
                (b"ACCOUNT_ID" | b"TITLE_ID" | b"SAVEDATA_DIRECTORY", _) => return None,
                _ => {}
            }
            Some(())
        })
        .ok_or("Invalid PS5 account or title metadata.")?;
        let id = account
            .filter(|id| *id != 0)
            .ok_or("Missing PS5 account identity.")?;
        let expected = if slot.name == "memory.dat" {
            "sce_sdmemory".to_owned()
        } else {
            format!("SAVEDATA{}", slot.name)
        };
        if title.as_deref() != Some("PPSA01547") || directory.as_deref() != Some(&expected) {
            return Err(
                "The title or protected directory differs from the selected story slot.".into(),
            );
        }
        Ok((slot.name.clone(), format!("{id:016x}")))
    }

    pub fn export(&self, index: usize, edited: &[u8], output: &Path) -> Result<(), String> {
        self.export_inner(index, edited, output, false)
            .map_err(|e| e.to_string())
    }

    pub fn export_selected_workspace(
        &self,
        index: usize,
        edited: &[u8],
        output: &Path,
    ) -> Result<(), String> {
        if !self.is_zip() {
            return Err("Open the readable ZIP with this slot’s original console sidecars.".into());
        }
        self.export_inner(index, edited, output, true)
            .map_err(|e| e.to_string())
    }

    fn open_inner(path: &Path) -> Inner<Self> {
        let mut file = File::open(path)?;
        let mut header = [0; 8];
        if file.read(&mut header)? != 8 {
            return Err("This file is too small to contain a readable story save.".into());
        }
        file.rewind()?;
        let mut package = Self {
            path: path.to_owned(),
            source_hash: [0; 32],
            loose_sidecar_hash: None,
            synthetic: false,
            members: None,
            slots: vec![],
        };
        if &header == JSAV {
            let bytes = read_limited(&mut file, MAX_SLOT)?;
            let save = crate::save::Save::load(&bytes)?;
            package.synthetic = possible_sample(&bytes) && bundled_sample(&save);
            package.source_hash = Sha256::digest(bytes).into();
            let name = path
                .file_name()
                .and_then(|s| s.to_str())
                .ok_or("Invalid slot filename.")?;
            let metadata = loose_metadata(path)?;
            package.loose_sidecar_hash = metadata.as_ref().map(|b| Sha256::digest(b).into());
            let (mission, timestamp) = metadata.as_deref().map(parse_sfo).unwrap_or_default();
            package.slots.push(SlotInfo {
                member: name.into(),
                name: name.into(),
                mission,
                timestamp,
            });
            return Ok(package);
        }
        if !header.starts_with(b"PK") {
            return Err("Open a readable JSAV story slot or a readable save ZIP. Protected console images must first be exported as a readable copy.".into());
        }
        package.source_hash = file_hash(&mut file, MAX_ARCHIVE)?;
        let count = central_entry_count(&mut file)?;
        if count > MAX_ENTRIES {
            return Err("The ZIP exceeds the supported file count.".into());
        }
        let mut archive = ZipArchive::new(file)?;
        if count != archive.len() {
            return Err("Duplicate archive entries or unsupported file count.".into());
        }
        let mut names = HashMap::new();
        let mut members = Vec::with_capacity(count);
        let mut slot_paths = Vec::new();
        let mut total = 0u64;
        for index in 0..count {
            let mut entry = archive.by_index(index)?;
            let name = entry.name().to_owned();
            let normalized = name.trim_end_matches('/').to_lowercase();
            if !safe_path(&name) || names.insert(normalized, entry.is_dir()).is_some() {
                return Err("The ZIP contains an invalid or duplicate file path.".into());
            }
            if !matches!(
                entry.compression(),
                CompressionMethod::Stored | CompressionMethod::Deflated
            ) {
                return Err("Only stored or deflated save ZIPs are supported.".into());
            }
            let kind = entry.unix_mode().unwrap_or(0) & 0o170000;
            if kind != 0 && kind != if entry.is_dir() { 0o040000 } else { 0o100000 } {
                return Err("Save ZIPs may contain only regular files and directories.".into());
            }
            let size = entry.size();
            if size > MAX_ARCHIVE - total || (entry.is_dir() && size != 0) {
                return Err("The ZIP exceeds the save-set limits.".into());
            }
            total += size;
            let hash = if !entry.is_dir() && story_name(name.rsplit('/').next().unwrap_or("")) {
                if size > MAX_SLOT {
                    return Err("Story slot exceeds 32 MiB.".into());
                }
                let mut header = [0u8; 16];
                if size < 16 || entry.read_exact(&mut header).is_err() || &header[..8] != JSAV {
                    return Err(format!(
                        "{name} is not a readable JSAV story slot. Export a readable copy first."
                    )
                    .into());
                }
                slot_paths.push(name.clone());
                let mut input = header.as_slice().chain(&mut entry);
                if possible_sample(&header) {
                    let bytes = read_limited(&mut input, size)?;
                    if bytes.len() as u64 != size {
                        return Err("Incomplete story slot.".into());
                    }
                    package.synthetic |=
                        crate::save::Save::load(&bytes).is_ok_and(|save| bundled_sample(&save));
                    Sha256::digest(bytes).into()
                } else {
                    hash_exact(&mut input, size)?
                }
            } else {
                hash_exact(&mut entry, size)?
            };
            if name.rsplit('/').next() == Some("sidecar.bin") && size == 32 {
                package.synthetic |= [
                    b"synthetic companion for SARC0000",
                    b"synthetic companion for SARC0001",
                ]
                .into_iter()
                .any(|marker| Hash::from(Sha256::digest(marker)) == hash);
            }
            members.push(Member { name, size, hash });
        }
        for name in names.keys() {
            for (offset, _) in name.match_indices('/') {
                if names.get(&name[..offset]) == Some(&false) {
                    return Err("The ZIP contains a conflicting file and folder.".into());
                }
            }
        }
        let mut parents = HashSet::new();
        for member in slot_paths {
            let (parent, name) = member.rsplit_once('/').unwrap_or(("", &member));
            if !parents.insert(parent.to_lowercase()) {
                return Err("Each story slot requires its own folder and console metadata.".into());
            }
            let sfo_path = if parent.is_empty() {
                "sce_sys/param.sfo".into()
            } else {
                format!("{parent}/sce_sys/param.sfo")
            };
            let mut sfo = archive
                .by_name(&sfo_path)
                .map_err(|_| format!("Missing {sfo_path} for {name}."))?;
            let (mission, timestamp) = if sfo.size() <= MAX_SFO {
                parse_sfo(&read_limited(&mut sfo, MAX_SFO)?)
            } else {
                (None, None)
            };
            package.slots.push(SlotInfo {
                name: name.into(),
                member,
                mission,
                timestamp,
            });
        }
        if package.slots.is_empty() {
            return Err("No readable manual slot or autosave in this ZIP. Protected download backups must first be exported as readable saves.".into());
        }
        package.members = Some(members);
        package.checked_source()?;
        Ok(package)
    }

    fn checked_source(&self) -> Inner<File> {
        let mut source = File::open(&self.path)?;
        let limit = if self.is_zip() { MAX_ARCHIVE } else { MAX_SLOT };
        if file_hash(&mut source, limit)? != self.source_hash {
            return Err("The original file changed. Reopen it before continuing.".into());
        }
        if !self.is_zip() {
            let sidecar = loose_metadata(&self.path)?.map(|s| -> Hash { Sha256::digest(s).into() });
            if sidecar != self.loose_sidecar_hash {
                return Err("The source slot's console metadata changed. Reopen it.".into());
            }
        }
        Ok(source)
    }

    fn read_inner(&self, index: usize) -> Inner<Vec<u8>> {
        let slot = self.slots.get(index).ok_or("Choose a story slot.")?;
        let mut original = self.checked_source()?;
        let (bytes, expected_hash) = if let Some(members) = &self.members {
            let expected = members
                .iter()
                .find(|entry| entry.name == slot.member)
                .ok_or("Unknown ZIP member.")?;
            let mut zip = ZipArchive::new(original)?;
            let mut member = zip.by_name(&slot.member)?;
            (read_limited(&mut member, MAX_SLOT)?, expected.hash)
        } else {
            (read_limited(&mut original, MAX_SLOT)?, self.source_hash)
        };
        let read_hash: Hash = Sha256::digest(&bytes).into();
        if read_hash != expected_hash {
            return Err("The source slot changed while it was being read. Reopen the file.".into());
        }
        crate::save::Save::load(&bytes)?;
        Ok(bytes)
    }

    fn export_inner(
        &self,
        index: usize,
        edited: &[u8],
        output: &Path,
        selected_only: bool,
    ) -> Inner<()> {
        let slot = self.slots.get(index).ok_or("Choose a story slot.")?;
        if edited.len() as u64 > MAX_SLOT || (slot.name == "memory.dat" && edited.len() > 2_080_000)
        {
            return Err("The edited slot exceeds its supported size.".into());
        }
        crate::save::Save::load(edited)?;
        let original = self.checked_source()?;
        if output.try_exists()? {
            return Err("Choose a new filename. That file already exists.".into());
        }
        let parent = output
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
            .unwrap_or(Path::new("."));
        let mut temp = NamedTempFile::new_in(parent)?;
        let edited_hash: Hash = Sha256::digest(edited).into();
        if let Some(members) = &self.members {
            let mut zip = ZipArchive::new(original)?;
            let prefix = if selected_only {
                let prefix = slot
                    .member
                    .strip_suffix(&slot.name)
                    .ok_or("Invalid slot path.")?;
                let normalized = prefix.to_lowercase();
                for (n, other) in self.slots.iter().enumerate() {
                    let other = other
                        .member
                        .strip_suffix(&other.name)
                        .ok_or("Invalid slot path.")?
                        .to_lowercase();
                    if n != index
                        && (normalized.starts_with(&other) || other.starts_with(&normalized))
                    {
                        return Err("The selected slot overlaps another slot’s workspace. Open its individually exported ZIP.".into());
                    }
                }
                let mut sfo = zip.by_name(&format!("{prefix}sce_sys/param.sfo"))?;
                if decode_sfo(&read_limited(&mut sfo, MAX_SFO)?).is_none() {
                    return Err("The selected slot's console metadata is invalid.".into());
                }
                prefix
            } else {
                ""
            };
            let mut files = Vec::new();
            for (i, member) in members.iter().enumerate() {
                if let Some(relative) = member.name.strip_prefix(prefix) {
                    if relative.is_empty() {
                        continue;
                    }
                    if selected_only
                        && relative.ends_with("/sce_sys/param.sfo")
                        && relative != "sce_sys/param.sfo"
                    {
                        return Err(
                            "The selected directory also contains another console workspace."
                                .into(),
                        );
                    }
                    files.push((i, member, relative));
                } else if selected_only
                    && member
                        .name
                        .to_lowercase()
                        .starts_with(&prefix.to_lowercase())
                {
                    return Err(
                        "The archive uses conflicting capitalization for the selected workspace."
                            .into(),
                    );
                }
            }
            let new_size = files
                .iter()
                .filter(|(_, m, _)| m.name != slot.member)
                .map(|(_, m, _)| m.size)
                .sum::<u64>()
                + edited.len() as u64;
            if new_size > MAX_ARCHIVE {
                return Err("The edited ZIP exceeds the save-set size limit.".into());
            }
            let mut out = ZipWriter::new(temp.as_file_mut());
            if !selected_only {
                out.set_raw_comment(zip.comment().to_vec().into_boxed_slice());
            }
            for &(i, expected, relative) in &files {
                let entry = zip.by_index(i)?;
                if expected.name == slot.member || entry.is_dir() {
                    let mut options =
                        SimpleFileOptions::default().compression_method(entry.compression());
                    if let Some(ts) = entry.last_modified() {
                        options = options.last_modified_time(ts);
                    }
                    if let Some(mode) = entry.unix_mode() {
                        options = options.unix_permissions(mode);
                    }
                    if entry.is_dir() {
                        out.add_directory(relative, options)?;
                    } else {
                        out.start_file(relative, options)?;
                        out.write_all(edited)?;
                    }
                } else {
                    out.raw_copy_file_rename(entry, relative)?;
                }
            }
            out.finish()?;
            let mut reopened = temp.reopen()?;
            if reopened.metadata()?.len() > MAX_ARCHIVE {
                return Err("The edited archive exceeds 512 MiB.".into());
            }
            reopened.rewind()?;
            let mut check = ZipArchive::new(reopened)?;
            if check.len() != files.len() {
                return Err("Exported file list changed.".into());
            }
            for (i, &(_, expected, relative)) in files.iter().enumerate() {
                let mut entry = check.by_index(i)?;
                let (size, hash) = if expected.name == slot.member {
                    (edited.len() as u64, edited_hash)
                } else {
                    (expected.size, expected.hash)
                };
                if entry.name() != relative || hash_exact(&mut entry, size)? != hash {
                    return Err(format!("Read-back failed for {}.", expected.name).into());
                }
            }
        } else {
            temp.write_all(edited)?;
            let mut reopened = temp.reopen()?;
            if file_hash(&mut reopened, MAX_SLOT)? != edited_hash {
                return Err("Edited slot failed verification.".into());
            }
        }
        self.checked_source()?;
        temp.as_file().sync_all()?;
        temp.persist_noclobber(output)?;
        Ok(())
    }
}

fn story_name(name: &str) -> bool {
    name == "memory.dat"
        || name
            .strip_prefix("SARC")
            .is_some_and(|digits| digits.len() == 4 && digits.bytes().all(|c| c.is_ascii_digit()))
}

const EXAMPLES: &[&[u8]] = &[
    include_bytes!("../fixtures/appearance-story.jsav"),
    include_bytes!("../fixtures/garage-full.jsav"),
    include_bytes!("../fixtures/wardrobe-equipped-story.jsav"),
    include_bytes!("../fixtures/studio-wallet.jsav"),
    include_bytes!("../fixtures/completion-story.jsav"),
    include_bytes!("../fixtures/armory-story.jsav"),
    include_bytes!("../fixtures/character-story.jsav"),
    include_bytes!("../fixtures/garage-story.jsav"),
    include_bytes!("../fixtures/wardrobe-story.jsav"),
    include_bytes!("../fixtures/stats-story.jsav"),
    include_bytes!("../fixtures/world-story.jsav"),
];

// Real slots with different section counts can skip the full fixture check.
fn possible_sample(bytes: &[u8]) -> bool {
    let Some(header) = bytes.get(8..16) else {
        return false;
    };
    EXAMPLES.iter().any(|sample| header == &sample[8..16])
        || matches!(
            header,
            [3, 0, 0, 0, 1, 0, 0, 0]
                | [3, 0, 0, 0, 2, 0, 0, 0]
                | [4, 0, 0, 0, 0, 0, 0, 0]
                | [4, 0, 0, 0, 1, 0, 0, 0]
                | [7, 0, 0, 0, 2, 0, 0, 0]
                | [8, 0, 0, 0, 1, 0, 0, 0]
        )
}

#[derive(PartialEq, Eq)]
struct SampleKey {
    section: u32,
    digest: Hash,
    root_items: [[u64; 2]; 2],
}

fn sample_key(save: &crate::save::Save) -> Option<SampleKey> {
    // Wallet has its generated filler section, Character its script-property sample,
    // and the other fixtures their differing synthetic unlock tables. VIce preserves
    // these sections and the first two existing item GUIDs of each inventory.
    let (section, body) = [0xffce0007, 0x3000010d, 0x46f14889, 0xdbf71c51]
        .into_iter()
        .find_map(|id| save.section_bytes(id).map(|bytes| (id, bytes)))?;
    let root = save.section_json(0xd3f59a5e).ok()?;
    let inventories = root
        .pointer("/$0x7a47cb05/$0xd3f59a5e/$0x789bdd41")?
        .as_array()?;
    let [lucia, jason] = inventories.as_slice() else {
        return None;
    };
    let item_ids = |inv: &serde_json::Value| {
        let items = inv.pointer("/$0xfc8f2620/$0xb4bfeab1/$data")?.as_array()?;
        Some([items.first()?.as_u64()?, items.get(1)?.as_u64()?])
    };
    Some(SampleKey {
        section,
        digest: Sha256::digest(body).into(),
        root_items: [item_ids(lucia)?, item_ids(jason)?],
    })
}

// Keep previously exported practice slots out of console transfers even after
// replacing the bundled demos. Only irreversible synthetic identity hashes remain.
fn is_earlier_demo(key: &SampleKey) -> bool {
    const IDENTITIES: &[&str] = &[
        "2b4517387a2c58ebea72bc23b803e63fb39570e47b1255d457a58430624342c1",
        "4c403b43d56fb2aadb9a7dab7d53fe67797dc1c590889a43d5deae3cb0fae8f1",
        "6591464cab0133b2915fe92df3c2ab7155b28196b12320ca36faa56e222243c6",
        "bac6eb301f308a60633b2fd6d39d5ddc482566754331e9efe9483a8f69e9579e",
        "c9c2f9f736200d27c43601b44d23f1349c98159ca631cb121c8810a9703006e7",
        "d9c34436c2956a3792d2ce54bfdfa2205567a1172e6200960019d11ac65e6a38",
        "db7396bbebfc51a345fc7f88fab10f5ca66af8837bed21473a6f8990c8f55dba",
        "ff5b85a2b41ec7ea614b174e46382e960d2510e21a6f33d6d416a8499ebabea3",
    ];
    let mut hash = Sha256::new();
    hash.update(key.section.to_le_bytes());
    hash.update(key.digest);
    for id in key.root_items.iter().flatten() {
        hash.update(id.to_le_bytes());
    }
    IDENTITIES.contains(&format!("{:x}", hash.finalize()).as_str())
}

fn bundled_sample(save: &crate::save::Save) -> bool {
    static KEYS: OnceLock<Vec<SampleKey>> = OnceLock::new();
    let Some(key) = sample_key(save) else {
        return false;
    };
    is_earlier_demo(&key)
        || KEYS
            .get_or_init(|| {
                EXAMPLES
                    .iter()
                    .map(|bytes| {
                        sample_key(&crate::save::Save::load(bytes).expect("bundled JSAV"))
                            .expect("bundled sample identity")
                    })
                    .collect()
            })
            .contains(&key)
}

fn safe_path(name: &str) -> bool {
    name.strip_suffix('/')
        .unwrap_or(name)
        .split('/')
        .all(|part| {
            let base = part.split('.').next().unwrap_or("").to_ascii_uppercase();
            let reserved = matches!(base.as_str(), "CON" | "PRN" | "AUX" | "NUL")
                || (base.len() == 4
                    && (base.starts_with("COM") || base.starts_with("LPT"))
                    && base.as_bytes()[3].is_ascii_digit());
            !reserved
                && !part.is_empty()
                && !part.ends_with([' ', '.'])
                && !part
                    .chars()
                    .any(|c| c.is_control() || r#"<>:"\|?*"#.contains(c))
        })
}

// ZIP 2.x internally indexes by name. Check the on-disk count so repeated raw
// names can never hide an additional member (including a second slot).
pub(crate) fn central_entry_count(file: &mut File) -> Inner<usize> {
    let len = file.metadata()?.len();
    let tail_size = len.min(65_535 + 22);
    file.seek(SeekFrom::End(-(tail_size as i64)))?;
    let mut tail = vec![0; tail_size as usize];
    file.read_exact(&mut tail)?;
    file.rewind()?;
    for i in (0..tail.len().saturating_sub(21)).rev() {
        if tail[i..].starts_with(b"PK\x05\x06") {
            let short =
                |offset| u16::from_le_bytes([tail[i + offset], tail[i + offset + 1]]) as usize;
            if i + 22 + short(20) != tail.len() {
                continue;
            }
            if short(4) != 0 || short(6) != 0 || short(8) != short(10) {
                return Err("Multi-disk save ZIPs are unsupported.".into());
            }
            return Ok(short(10));
        }
    }
    Err("The ZIP directory is incomplete.".into())
}

pub(crate) fn hash_exact(reader: &mut impl Read, size: u64) -> Inner<Hash> {
    let mut hash = Sha256::new();
    let mut limited = reader.take(size + 1);
    if std::io::copy(&mut limited, &mut hash)? != size {
        return Err("File size differs from its manifest.".into());
    }
    Ok(hash.finalize().into())
}

fn file_hash(file: &mut File, limit: u64) -> Inner<Hash> {
    file.rewind()?;
    let len = file.metadata()?.len();
    if len > limit {
        return Err("Input exceeds the save package size limit.".into());
    }
    let hash = hash_exact(file, len)?;
    file.rewind()?;
    Ok(hash)
}

pub(crate) fn read_limited(reader: &mut impl Read, limit: u64) -> Inner<Vec<u8>> {
    let mut bytes = vec![];
    reader.take(limit + 1).read_to_end(&mut bytes)?;
    if bytes.len() as u64 > limit {
        return Err("Input exceeds the supported size.".into());
    }
    Ok(bytes)
}

fn loose_metadata(slot: &Path) -> Inner<Option<Vec<u8>>> {
    if !slot
        .file_name()
        .and_then(|s| s.to_str())
        .is_some_and(story_name)
    {
        return Ok(None);
    }
    let path = slot.with_file_name("sce_sys").join("param.sfo");
    match fs::File::open(path) {
        Ok(mut f) => Ok(Some(read_limited(&mut f, MAX_SFO)?)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e.into()),
    }
}

fn parse_sfo(raw: &[u8]) -> (Option<String>, Option<i64>) {
    decode_sfo(raw).unwrap_or_default()
}
fn decode_sfo(raw: &[u8]) -> Option<(Option<String>, Option<i64>)> {
    let (mut mission, mut timestamp) = (None, None);
    visit_sfo(raw, |key, fmt, data| {
        if key == b"SUBTITLE" && fmt == 0x0204 {
            let text = String::from_utf8_lossy(data.split(|&v| v == 0).next()?);
            let words = text.split_whitespace().collect::<Vec<_>>().join(" ");
            mission = (!words.is_empty()).then(|| words.chars().take(160).collect());
        }
        if key == b"PARAMS" && fmt == 0x0004 && data.len() >= 0x70 {
            let seconds = i64::from_le_bytes(data[0x68..0x70].try_into().ok()?);
            timestamp = (1_577_836_800..4_102_444_800)
                .contains(&seconds)
                .then_some(seconds);
        }
        Some(())
    })?;
    Some((mission, timestamp))
}

fn visit_sfo(raw: &[u8], mut visit: impl FnMut(&[u8], usize, &[u8]) -> Option<()>) -> Option<()> {
    let word = |at: usize| Some(u32::from_le_bytes(raw.get(at..at + 4)?.try_into().ok()?) as usize);
    let short =
        |at: usize| Some(u16::from_le_bytes(raw.get(at..at + 2)?.try_into().ok()?) as usize);
    if !raw.starts_with(b"\0PSF") {
        return None;
    }
    let (keys, values, count) = (word(8)?, word(12)?, word(16)?);
    if count > raw.len() / 16 || 20 + count * 16 > keys || keys > values || values > raw.len() {
        return None;
    }
    for i in 0..count {
        let start = 20 + i * 16;
        let key_table = raw.get(keys.checked_add(short(start)?)?..values)?;
        let key = &key_table[..key_table.iter().position(|&v| v == 0)?];
        let fmt = short(start + 2)?;
        let size = word(start + 4)?;
        if size > word(start + 8)? {
            return None;
        }
        let pos = values.checked_add(word(start + 12)?)?;
        let data = raw.get(pos..pos.checked_add(size)?)?;
        visit(key, fmt, data)?;
    }
    Some(())
}

#[cfg(test)]
mod tests {
    use super::*;

    const ORIGINAL: &[u8] = include_bytes!("../fixtures/studio-wallet.jsav");
    const EARLIER: i64 = 1796609160;
    const LATER_MEMBER: &str = "second/SARC0000";
    const TARGET_MEMBER: &str = "first/SARC0004";
    const MISSION: &str = "Caught Slipping (57%)";

    fn sfo(seconds: i64) -> Vec<u8> {
        let keys = b"SUBTITLE\0PARAMS\0";
        let subtitle = [MISSION.as_bytes(), &[0]].concat();
        let mut params = [0; 112];
        params[104..112].copy_from_slice(&seconds.to_le_bytes());
        let mut b = b"\0PSF".to_vec();
        for word in [257, 52, 52 + keys.len() as u32, 2] {
            b.extend(word.to_le_bytes());
        }
        for (key, fmt, len, offset) in [
            (0u16, 0x0204u16, subtitle.len() as u32, 0),
            (9u16, 0x0004u16, 112u32, subtitle.len() as u32),
        ] {
            b.extend(key.to_le_bytes());
            b.extend(fmt.to_le_bytes());
            b.extend(len.to_le_bytes());
            b.extend(len.to_le_bytes());
            b.extend(offset.to_le_bytes());
        }
        b.extend(keys);
        b.extend(subtitle);
        b.extend(params);
        b
    }

    fn make_set(path: &Path) {
        let mut zip = ZipWriter::new(File::create(path).unwrap());
        let options = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
        zip.set_comment("VIce synthetic set");
        for (member, sidecar, time) in [
            (LATER_MEMBER, "second/sce_sys/param.sfo", EARLIER + 60),
            (TARGET_MEMBER, "first/sce_sys/param.sfo", EARLIER),
        ] {
            zip.start_file(member, options).unwrap();
            zip.write_all(ORIGINAL).unwrap();
            zip.start_file(sidecar, options).unwrap();
            zip.write_all(&sfo(time)).unwrap();
        }
        zip.add_directory("empty/", options).unwrap();
        zip.start_file("first/sce_sys/icon0.png", options).unwrap();
        zip.write_all(b"selected icon").unwrap();
        zip.start_file("extra/unchanged.dat", options).unwrap();
        zip.write_all(b"exact\0companion").unwrap();
        zip.finish().unwrap();
    }

    #[test]
    fn all_synthetic_slots_are_detected_after_a_cash_edit() {
        for bytes in EXAMPLES {
            let mut save = crate::save::Save::load(bytes).unwrap();
            assert!(possible_sample(bytes) && bundled_sample(&save));
            save.set_cash("jason", 1793).unwrap();
            let reopened = crate::save::Save::load(&save.bytes()).unwrap();
            assert!(possible_sample(&save.bytes()) && bundled_sample(&reopened));
        }
    }

    #[test]
    fn pre_migration_wardrobe_identity_is_still_protected() {
        let mut old = SampleKey {
            section: 0xdbf71c51,
            digest: [
                176, 134, 170, 67, 6, 59, 215, 213, 59, 165, 32, 163, 200, 41, 154, 75, 226, 95,
                182, 191, 135, 34, 44, 148, 113, 150, 90, 143, 136, 113, 213, 147,
            ],
            root_items: [
                [6840123417635586049, 6840123417635586148],
                [6840123417635586049, 6840123417635586198],
            ],
        };
        assert!(possible_sample(b"JSAV\x03\0\0\0\x04\0\0\0\0\0\0\0"));
        assert!(is_earlier_demo(&old));
        old.root_items[1][1] += 1;
        assert!(!is_earlier_demo(&old));
    }

    #[test]
    fn sample_identity_survives_renaming_editing_and_both_export_modes() {
        let dir = tempfile::tempdir().unwrap();
        let input = dir.path().join("renamed-source.zip");
        make_set(&input);
        let source = crate::session::Source::open(&input).unwrap();
        assert!(source.sample);
        let mut save = crate::save::Save::load(&source.package.read_slot(0).unwrap()).unwrap();
        save.set_cash("jason", 932).unwrap();
        for single in [true, false] {
            let out = dir
                .path()
                .join(if single { "single.zip" } else { "whole.zip" });
            source
                .package
                .export_inner(0, &save.bytes(), &out, single)
                .unwrap();
            let reopened = crate::session::Source::open(&out).unwrap();
            assert!(reopened.sample);
            assert!(!reopened.package.is_return_workspace().unwrap());
        }
        let loose = dir.path().join("SARC0000");
        fs::write(&loose, save.bytes()).unwrap();
        assert!(crate::session::Source::open(&loose).unwrap().sample);
        let paired = dir.path().join("outfit-pair.zip");
        fs::write(&paired, include_bytes!("../fixtures/two-slot-outfits.zip")).unwrap();
        let outfit = crate::session::Source::open(&paired).unwrap();
        assert!(outfit.sample);
        let single = dir.path().join("outfit-single.zip");
        outfit
            .package
            .export_selected_workspace(0, &outfit.package.read_slot(0).unwrap(), &single)
            .unwrap();
        let reopened = crate::session::Source::open(&single).unwrap();
        assert!(reopened.sample && !reopened.package.is_return_workspace().unwrap());
    }

    fn hashes(path: &Path) -> HashMap<String, Hash> {
        let mut zip = ZipArchive::new(File::open(path).unwrap()).unwrap();
        (0..zip.len())
            .map(|i| {
                let mut file = zip.by_index(i).unwrap();
                let mut b = Vec::new();
                file.read_to_end(&mut b).unwrap();
                (file.name().to_owned(), Sha256::digest(b).into())
            })
            .collect()
    }

    #[test]
    fn single_slot_set_roundtrip_verifies_every_member() {
        let dir = tempfile::tempdir().unwrap();
        let input = dir.path().join("original.zip");
        let output = dir.path().join("export.zip");
        make_set(&input);
        let original_zip = fs::read(&input).unwrap();
        let package = Package::open(&input).unwrap();
        assert_eq!(package.slots.len(), 2);
        assert_eq!(package.slots[0].timestamp, Some(EARLIER + 60));
        let i = package
            .slots
            .iter()
            .position(|slot| slot.timestamp == Some(EARLIER))
            .unwrap();
        assert_eq!(package.slots[i].member, TARGET_MEMBER);
        assert_eq!(package.slots[i].mission.as_deref(), Some(MISSION));
        let mut save = crate::save::Save::load(&package.read_slot(i).unwrap()).unwrap();
        save.set_cash("lucia", 904).unwrap();
        let edited = save.bytes();
        assert_ne!(ORIGINAL, edited);
        package.export(i, &edited, &output).unwrap();
        assert_eq!(fs::read(&input).unwrap(), original_zip);
        let mut expected = hashes(&input);
        expected.insert(TARGET_MEMBER.into(), Sha256::digest(&edited).into());
        assert_eq!(hashes(&output), expected);
        let reopened = Package::open(&output).unwrap();
        assert_eq!(reopened.read_slot(0).unwrap(), ORIGINAL);
        assert_eq!(reopened.read_slot(i).unwrap(), edited);
        assert_eq!(
            ZipArchive::new(File::open(output).unwrap())
                .unwrap()
                .comment(),
            b"VIce synthetic set"
        );
    }

    #[test]
    fn exports_only_the_2106_workspace_with_readback_and_its_companions() {
        let dir = tempfile::tempdir().unwrap();
        let input = dir.path().join("original.zip");
        let output = dir.path().join("selected.zip");
        make_set(&input);
        let source = fs::read(&input).unwrap();
        let set = Package::open(&input).unwrap();
        let index = set
            .slots
            .iter()
            .position(|s| s.timestamp == Some(EARLIER))
            .unwrap();
        let mut save = crate::save::Save::load(&set.read_slot(index).unwrap()).unwrap();
        save.set_cash("jason", 932).unwrap();
        set.export_selected_workspace(index, &save.bytes(), &output)
            .unwrap();
        let original_hashes = hashes(&input);
        assert_eq!(
            hashes(&output),
            HashMap::from([
                ("SARC0004".to_owned(), Sha256::digest(save.bytes()).into()),
                (
                    "sce_sys/param.sfo".to_owned(),
                    original_hashes["first/sce_sys/param.sfo"]
                ),
                (
                    "sce_sys/icon0.png".to_owned(),
                    original_hashes["first/sce_sys/icon0.png"]
                ),
            ])
        );
        assert_eq!(fs::read(&input).unwrap(), source);
        let single = Package::open(&output).unwrap();
        assert_eq!(single.slots.len(), 1);
        assert_eq!(single.slots[0].timestamp, Some(EARLIER));
        assert_eq!(single.read_slot(0).unwrap(), save.bytes());
        assert!(
            set.export_selected_workspace(index, ORIGINAL, &output)
                .is_err()
        );
        fs::write(&input, b"changed").unwrap();
        assert!(
            set.export_selected_workspace(index, ORIGINAL, &dir.path().join("stale.zip"))
                .is_err()
        );
    }

    #[test]
    fn rejects_nested_or_unidentified_console_workspaces() {
        let dir = tempfile::tempdir().unwrap();
        for (name, nested, metadata) in [
            ("nested", true, sfo(EARLIER)),
            ("missing", false, Vec::new()),
            ("invalid", false, vec![0; 21]),
        ] {
            let input = dir.path().join(format!("{name}.zip"));
            let output = dir.path().join(format!("{name}-result.zip"));
            let mut zip = ZipWriter::new(File::create(&input).unwrap());
            let opt = SimpleFileOptions::default();
            zip.start_file("story/SARC0004", opt).unwrap();
            zip.write_all(ORIGINAL).unwrap();
            if !metadata.is_empty() {
                zip.start_file("story/sce_sys/param.sfo", opt).unwrap();
                zip.write_all(&metadata).unwrap();
            }
            if nested {
                zip.start_file("story/other/sce_sys/param.sfo", opt)
                    .unwrap();
                zip.write_all(&sfo(EARLIER + 60)).unwrap();
                zip.start_file("story/other/SARC0005", opt).unwrap();
                zip.write_all(ORIGINAL).unwrap();
            }
            zip.finish().unwrap();
            assert!(
                Package::open(&input)
                    .and_then(|p| p.export_selected_workspace(0, ORIGINAL, &output))
                    .is_err()
            );
            assert!(!output.exists());
        }
    }

    #[test]
    fn export_checks_for_drift_and_refuses_overwrites() {
        let dir = tempfile::tempdir().unwrap();
        let input = dir.path().join("original.zip");
        let output = dir.path().join("export.zip");
        make_set(&input);
        let package = Package::open(&input).unwrap();
        fs::write(&output, b"keep this").unwrap();
        assert!(package.export(0, ORIGINAL, &output).is_err());
        assert_eq!(fs::read(&output).unwrap(), b"keep this");
        fs::write(&input, b"updated outside the editor").unwrap();
        let aborted = dir.path().join("aborted.zip");
        assert!(package.export(0, ORIGINAL, &aborted).is_err());
        assert!(!aborted.exists());
        assert!(package.read_slot(0).is_err());
    }

    #[test]
    fn standalone_checks_its_own_sidecar_and_exports_new_bytes() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("SARC0004");
        let sfo_path = dir.path().join("sce_sys/param.sfo");
        fs::create_dir(sfo_path.parent().unwrap()).unwrap();
        fs::write(&sfo_path, sfo(EARLIER)).unwrap();
        fs::write(&path, ORIGINAL).unwrap();
        let package = Package::open(&path).unwrap();
        assert!(!package.is_zip());
        assert_eq!(package.slots[0].timestamp, Some(EARLIER));
        let output = dir.path().join("edited.jsav");
        package.export(0, ORIGINAL, &output).unwrap();
        assert_eq!(fs::read(output).unwrap(), ORIGINAL);
        fs::write(sfo_path, sfo(EARLIER + 60)).unwrap();
        assert!(package.read_slot(0).is_err());
        assert!(
            package
                .export(0, ORIGINAL, &dir.path().join("stale.jsav"))
                .is_err()
        );
    }

    #[test]
    fn rejects_private_images_and_unsafe_companions() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("sdimg_SAVEDATASARC0001");
        fs::write(&path, b"opaque protected save fixture").unwrap();
        assert!(Package::open(&path).err().unwrap().contains("Protected"));
        for filename in [
            "../escape",
            "elsewhere:NUL",
            "C:/save",
            "folder/PRN.dat",
            "a//b",
            "folder/name.",
        ] {
            assert!(!safe_path(filename));
        }
        assert!(safe_path("story/sce_sys/param.sfo"));
    }
}
