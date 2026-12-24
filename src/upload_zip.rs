//! Build a complete local title ZIP for GarlicTransfer 0.4.23's Add save ZIP action.
//! The provider accepts _export_info.json and a flat payload/ directory.
use crate::{
    package::{Package, central_entry_count},
    return_check::{Fingerprints, fingerprints, slot_image},
};
use chrono::{DateTime, Datelike, Local, Timelike};
use sha2::{Digest, Sha256};
use std::{
    error::Error,
    fs::{self, File, Metadata},
    io::{Read, Seek, Write},
    path::{Path, PathBuf},
    sync::Mutex,
};
use tempfile::NamedTempFile;
use zip::{
    CompressionMethod, DateTime as ZipTime, ZipArchive, ZipWriter, write::SimpleFileOptions,
};

type Result<T> = std::result::Result<T, Box<dyn Error>>;
const TITLE: &str = "PPSA01547";
const MARKER: &str = "_export_info.json";
static INSTALL_LOCK: Mutex<()> = Mutex::new(());

/// A short-lived capability for one verified local upload. Never retain raw
/// activity, and stop if the client removes or replaces its manifest.
pub(crate) struct VerifiedFeed {
    manifest: PathBuf,
    hash: [u8; 32],
    offset: u64,
}
impl VerifiedFeed {
    pub(crate) fn read_new(&mut self, mut accept: impl FnMut(&str)) -> std::result::Result<(), ()> {
        use std::io::SeekFrom;
        let dir = self.manifest.parent().ok_or(())?;
        if !plain_metadata(dir).is_ok_and(|m| m.is_dir()) {
            return Err(());
        }
        let marker = plain_metadata(&self.manifest).map_err(|_| ())?;
        if !marker.is_file() || marker.len() > 8 << 20 {
            return Err(());
        }
        let mut file = File::open(&self.manifest).map_err(|_| ())?;
        if scan(&mut file, marker.len()).map_err(|_| ())? != self.hash {
            return Err(());
        }
        let log = dir.join("dt-source.log");
        let meta = match plain_metadata(&log) {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound && self.offset == 0 => return Ok(()),
            Ok(meta) if meta.is_file() && meta.len() >= self.offset => meta,
            _ => return Err(()),
        };
        if meta.len() == self.offset {
            return Ok(());
        }
        let mut f = File::open(&log).map_err(|_| ())?;
        let start = self.offset.max(meta.len().saturating_sub(32768));
        f.seek(SeekFrom::Start(start)).map_err(|_| ())?;
        let mut bytes = Vec::new();
        f.take(meta.len() - start)
            .read_to_end(&mut bytes)
            .map_err(|_| ())?;
        if let Some(end) = bytes.iter().rposition(|b| *b == b'\n') {
            for line in bytes[..=end]
                .split_inclusive(|b| *b == b'\n')
                .skip(usize::from(start != self.offset))
            {
                if let Ok(s) = std::str::from_utf8(line) {
                    accept(s.trim_end());
                }
            }
            self.offset = start + end as u64 + 1;
        }
        Ok(())
    }
}

pub struct Built {
    pub path: PathBuf,
    pub slot: String,
    pub count: usize,
    expected: Fingerprints,
    original: Fingerprints,
    original_folder: PathBuf,
    resolved_folder: PathBuf,
    destination_user: Option<String>,
    created: std::time::SystemTime,
}

impl Built {
    pub(crate) fn original_folder(&self) -> &Path {
        &self.original_folder
    }

    pub fn install_selected(&self, backup: &Path) -> std::result::Result<String, String> {
        self.install(backup).map_err(|err| err.to_string())
    }

    fn install(&self, backup: &Path) -> Result<String> {
        if self.expected == self.original {
            return Err("The library already contains this slot.".into());
        }
        let _guard = INSTALL_LOCK
            .lock()
            .map_err(|_| "A local installation was interrupted. Restart VIce before retrying.")?;
        let account_dir = self
            .original_folder
            .parent()
            .ok_or("Missing account folder.")?;
        let saves = account_dir.parent().ok_or("Missing Saves folder.")?;
        let root = saves.parent().ok_or("Missing library folder.")?;
        let account = account_dir
            .file_name()
            .and_then(|name| name.to_str())
            .filter(|id| id.len() == 16 && id.bytes().all(|b| b.is_ascii_hexdigit()))
            .ok_or("The local library has an invalid account folder.")?;
        if self
            .original_folder
            .file_name()
            .and_then(|name| name.to_str())
            != Some(TITLE)
            || saves.file_name().and_then(|name| name.to_str()) != Some("Saves")
        {
            return Err("The original library path has the wrong title or layout.".into());
        }
        let check_library = || -> Result<()> {
            if [root, saves, account_dir, &self.original_folder]
                .iter()
                .any(|dir| !plain_metadata(dir).is_ok_and(|metadata| metadata.is_dir()))
                || self.original_folder.canonicalize()? != self.resolved_folder
            {
                return Err(
                    "The original library path changed or contains a linked folder.".into(),
                );
            }
            if self.destination_user.is_none()
                || original_profile(root, account) != self.destination_user
            {
                return Err(
                    "The original library no longer has the same unique console profile.".into(),
                );
            }
            for entry in fs::read_dir(&self.original_folder)? {
                require_regular_file(&entry?.path())?;
            }
            Ok(())
        };
        check_library()?;

        require_regular_file(backup)?;
        if backup.canonicalize()?.starts_with(saves.canonicalize()?) {
            return Err("Choose a verified original backup ZIP stored outside GarlicTransfer’s Saves folder.".into());
        }
        crate::upload_inventory::verify_backup(File::open(backup)?, &self.original)?;
        require_regular_file(&self.path)?;
        let mut bundle = File::open(&self.path)?;
        verify_bundle(&mut bundle, &self.expected)?;
        bundle.rewind()?;

        let targets: Vec<&String> = self
            .expected
            .iter()
            .filter(|(name, value)| self.original.get(*name) != Some(*value))
            .map(|(name, _)| name)
            .collect();
        if targets.is_empty() {
            return Err("The upload ZIP changes no image.".into());
        }
        let mut archive = ZipArchive::new(bundle)?;
        // Stage every replacement and a copy of each original first, on the title's
        // volume, so a failure part way can put the originals back.
        let mut staged = Vec::new();
        for target in &targets {
            let (size, hash) = self.expected[*target];
            let mut entry = archive.by_name(&format!("payload/{target}"))?;
            let mut file = NamedTempFile::new_in(account_dir)?;
            let limit = size.checked_add(1).ok_or("The selected image has an invalid size.")?;
            if std::io::copy(&mut entry.by_ref().take(limit), file.as_file_mut())? != size {
                return Err("The selected image changed while staging it.".into());
            }
            file.as_file_mut().rewind()?;
            if scan(file.as_file_mut(), size)? != hash {
                return Err("The staged image failed verification.".into());
            }
            file.as_file().sync_all()?;
            let (old_size, old_hash) = self.original[*target];
            let mut keep = NamedTempFile::new_in(account_dir)?;
            let mut source = File::open(self.original_folder.join(target))?;
            if std::io::copy(&mut (&mut source).take(old_size + 1), keep.as_file_mut())? != old_size {
                return Err("An original image changed while staging it.".into());
            }
            keep.as_file_mut().rewind()?;
            if scan(keep.as_file_mut(), old_size)? != old_hash {
                return Err("The protected library changed. Build a new upload from the current verified backup.".into());
            }
            keep.as_file().sync_all()?;
            staged.push((*target, file, keep));
        }

        check_library()?;
        if fingerprints(&self.original_folder)? != self.original {
            return Err("The protected library changed. Build a new upload from the current verified backup.".into());
        }
        let mut originals = Vec::new();
        let mut failure = None;
        for (target, file, keep) in staged {
            match file.persist(self.original_folder.join(target)) {
                Ok(_) => originals.push((target, keep)),
                Err(err) => {
                    failure = Some(err.error.to_string());
                    break;
                }
            }
        }
        let installed = failure.is_none()
            && check_library()
                .and_then(|()| Ok(fingerprints(&self.original_folder)?))
                .is_ok_and(|installed| installed == self.expected);
        if !installed {
            let mut restored = true;
            for (target, keep) in originals {
                restored &= keep.persist(self.original_folder.join(target)).is_ok();
            }
            restored &= fingerprints(&self.original_folder).is_ok_and(|f| f == self.original);
            return Err(if restored {
                "Copying into the library failed, so every original image was put back. Nothing changed.".into()
            } else {
                "Copying into the library failed and the originals could not all be put back. Restore the original backup from VIce before using the library.".into()
            });
        }
        Ok(if targets.len() == 1 {
            format!(
                "Copied {} into the local GarlicTransfer library. All {} companion files still match the original backup.",
                self.slot,
                self.count - 1
            )
        } else {
            format!(
                "Copied {} edited slots into the local GarlicTransfer library. All {} other files still match the original backup.",
                targets.len(),
                self.count - targets.len()
            )
        })
    }

    pub fn check_provider_selection(&self) -> std::result::Result<String, String> {
        self.verified_session().map(|(message, _)| message)
    }
    pub(crate) fn verified_session(&self) -> std::result::Result<(String, VerifiedFeed), String> {
        let mut found = None;
        for entry in std::fs::read_dir(std::env::temp_dir()).map_err(|e| e.to_string())? {
            let Ok(entry) = entry else { continue };
            if !entry
                .file_name()
                .to_string_lossy()
                .starts_with("garlic-upload-")
                || !plain_metadata(&entry.path()).is_ok_and(|kind| kind.is_dir())
            {
                continue;
            }
            let path = entry.path().join("generated-upload-manifest.json");
            let Ok(meta) = plain_metadata(&path) else {
                continue;
            };
            let Ok(time) = meta.modified() else { continue };
            if !meta.is_file() || time < self.created {
                continue;
            }
            // GarlicTransfer runs one upload at a time and removes its folder at the
            // end. A leftover from a crash is older, so the newest is the live one.
            if found.as_ref().is_none_or(|(t, _)| time > *t) {
                found = Some((time, path));
            }
        }
        let path=found.map(|(_, path)| path).ok_or("No upload selection has been prepared since this ZIP was built. Choose it in GarlicTransfer and start hosting, then check again before confirming on PS5.")?;
        let file = File::open(&path).map_err(|e| e.to_string())?;
        if file.metadata().map_err(|e| e.to_string())?.len() > 8 << 20 {
            return Err("The provider manifest is too large.".into());
        }
        let mut data = Vec::new();
        file.take((8 << 20) + 1)
            .read_to_end(&mut data)
            .map_err(|_| "The upload manifest could not be read.")?;
        if data.len() > 8 << 20 {
            return Err("The provider manifest grew during verification.".into());
        }
        let manifest: serde_json::Value = serde_json::from_slice(&data).map_err(
            |_| "The provider manifest is incomplete. Retry after preparation finishes.",
        )?;
        let message = self.check_manifest(&manifest)?;
        Ok((
            message,
            VerifiedFeed {
                manifest: path,
                hash: Sha256::digest(&data).into(),
                offset: 0,
            },
        ))
    }

    fn check_manifest(&self, manifest: &serde_json::Value) -> std::result::Result<String, String> {
        let user = self.destination_user.as_deref().ok_or("The original library has no unique console profile for this account. The upload destination could not be verified.")?;
        let mut titles = manifest
            .as_object()
            .ok_or("Invalid provider manifest.")?
            .values();
        let rows = titles
            .next()
            .and_then(|v| v["files"].as_array())
            .ok_or("No files in the provider selection.")?;
        if titles.next().is_some() || rows.len() != self.count {
            return Err("The provider selected a different number of titles or files. Review its upload selection.".into());
        }
        let mut seen = std::collections::BTreeSet::new();
        for item in rows {
            let name = item["file"]
                .as_str()
                .ok_or("A selected file name is missing.")?;
            let (size, hash) = self
                .expected
                .get(name)
                .ok_or("An unexpected file appears in the provider selection.")?;
            let hex = format!("{:x}", sha2::digest::Output::<Sha256>::from(*hash));
            let path = format!("/user/home/{user}/savedata_prospero/{TITLE}/{name}");
            if item["path"].as_str() != Some(path.as_str()) {
                return Err(format!(
                    "The upload destination for {name} differs from this account’s original GTA VI profile."
                ));
            }
            if !seen.insert(name)
                || item["size"].as_u64() != Some(*size)
                || !item["sha256"]
                    .as_str()
                    .is_some_and(|value| value.eq_ignore_ascii_case(&hex))
            {
                return Err(format!(
                    "The provider selection differs for {name}. Recheck the chosen ZIP."
                ));
            }
        }
        Ok(format!(
            "GarlicTransfer selected all {} verified files for the original GTA VI profile. Every SHA-256 matches.",
            self.count
        ))
    }
}

fn plain_metadata(path: &Path) -> std::io::Result<Metadata> {
    let metadata = fs::symlink_metadata(path)?;
    let linked = metadata.file_type().is_symlink();
    #[cfg(windows)]
    let linked = {
        use std::os::windows::fs::MetadataExt;
        const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x400;
        linked || metadata.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0
    };
    if linked {
        return Err(std::io::Error::other("The selected path is linked."));
    }
    Ok(metadata)
}

fn require_regular_file(path: &Path) -> Result<()> {
    if !plain_metadata(path)?.is_file() {
        return Err("An expected file is missing or is not a regular file.".into());
    }
    Ok(())
}

pub fn build(
    workspace: &Path,
    library: &Path,
    reference: &Path,
    encrypted_zip: &Path,
    output: &Path,
) -> std::result::Result<Built, String> {
    let (slot, account) = Package::open(workspace)?.return_identity()?;
    let folder = library.join("Saves").join(&account).join(TITLE);
    if !folder.is_dir() {
        return Err(
            "The original library has no GTA VI download for the account in this readable slot."
                .into(),
        );
    }
    let original = fingerprints(&folder)?;
    crate::upload_inventory::verify(reference, &original)?;
    let user = original_profile(library, &account);
    build_selected(&slot, &folder, encrypted_zip, output, original, user).map_err(|e| e.to_string())
}

// The PS5 user directory and the PSN account ID are distinct identifiers.
fn original_profile(library: &Path, account: &str) -> Option<String> {
    let mut result = None;
    let metadata = library.join("Transfer-Metadata");
    if !plain_metadata(&metadata).ok()?.is_dir() {
        return None;
    }
    for entry in fs::read_dir(metadata).ok()? {
        let entry = entry.ok()?;
        if !entry.file_type().ok()?.is_dir() {
            continue;
        }
        if !plain_metadata(&entry.path()).ok()?.is_dir() {
            return None;
        }
        let path = entry.path().join("manifest.json");
        match plain_metadata(&path) {
            Ok(metadata) if metadata.is_file() => {}
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => continue,
            _ => return None,
        }
        let file = File::open(path).ok()?;
        if file.metadata().ok()?.len() > 8 << 20 {
            return None;
        }
        let manifest: serde_json::Value = serde_json::from_reader(file.take((8 << 20) + 1)).ok()?;
        if manifest["format"] != "garlic-console-manifest" {
            continue;
        }
        for (id, profile) in manifest["users"].as_object()? {
            if !profile["accountId"]
                .as_str()
                .is_some_and(|v| v.eq_ignore_ascii_case(account))
            {
                continue;
            }
            if id.len() != 8
                || !id.bytes().all(|b| b.is_ascii_hexdigit())
                || profile["userId"].as_str() != Some(id.as_str())
                || result.is_some()
            {
                return None;
            }
            result = Some(id.clone());
        }
    }
    result
}

fn file_time(file: &File) -> Option<ZipTime> {
    let time: DateTime<Local> = file.metadata().ok()?.modified().ok()?.into();
    ZipTime::from_date_and_time(
        time.year().try_into().ok()?,
        time.month() as u8,
        time.day() as u8,
        time.hour() as u8,
        time.minute() as u8,
        time.second() as u8,
    )
    .ok()
}

fn scan(reader: &mut impl Read, length: u64) -> Result<[u8; 32]> {
    let mut hash = Sha256::new();
    let bytes = std::io::copy(
        &mut reader.take(length.checked_add(1).ok_or("Invalid file length.")?),
        &mut hash,
    )?;
    if bytes != length {
        return Err("A file size changed during packaging.".into());
    }
    Ok(hash.finalize().into())
}

enum ProtectedInput {
    Image(File),
    Archive(ZipArchive<File>),
}

impl ProtectedInput {
    fn open(path: &Path, target: &str, size: u64) -> Result<Self> {
        let file = File::open(path)?;
        if path.file_name().and_then(|s| s.to_str()) == Some(target) {
            if file.metadata()?.len() != size {
                return Err("Protected image size differs from the original.".into());
            }
            return Ok(Self::Image(file));
        }
        let mut zip=ZipArchive::new(file).map_err(|_|"Choose the returned one-image ZIP or the protected image bearing this slot’s exact name.")?;
        if zip.len() != 1 {
            return Err("Choose the single protected image returned by encryption.".into());
        }
        {
            let entry = zip.by_index(0)?;
            if entry.name() != target || entry.size() != size || entry.is_dir() {
                return Err(format!("Expected one protected {target} image of {size} bytes. Check the encryption result.").into());
            }
        }
        Ok(Self::Archive(zip))
    }
    fn reader(&mut self) -> Result<Box<dyn Read + '_>> {
        match self {
            Self::Image(file) => {
                file.rewind()?;
                Ok(Box::new(file))
            }
            Self::Archive(zip) => Ok(Box::new(zip.by_index(0)?)),
        }
    }
    fn timestamp(&mut self) -> Option<ZipTime> {
        match self {
            Self::Image(file) => file_time(file),
            Self::Archive(zip) => zip.by_index(0).ok()?.last_modified(),
        }
    }
}

fn verify_bundle(zip: &mut File, files: &Fingerprints) -> Result<()> {
    zip.rewind()?;
    let count = central_entry_count(zip)?;
    let mut archive = ZipArchive::new(zip)?;
    if count != archive.len() || archive.len() != files.len() + 1 {
        return Err("The upload ZIP has an unexpected file count.".into());
    }
    let marker = archive.by_name(MARKER)?;
    if marker.size() > 4096 {
        return Err("The upload ZIP has an invalid title marker.".into());
    }
    let marker: serde_json::Value = serde_json::from_reader(marker.take(4097))?;
    if marker["title_id"].as_str() != Some(TITLE)
        || marker["file_count"].as_u64() != Some(files.len() as u64)
    {
        return Err("The upload ZIP has incorrect title metadata.".into());
    }
    for (name, (size, expected)) in files {
        let mut entry = archive.by_name(&format!("payload/{name}"))?;
        if entry.size() != *size || scan(&mut entry, *size)? != *expected {
            return Err(format!("Upload ZIP verification failed for {name}.").into());
        }
    }
    Ok(())
}

/// Create a provider-compatible ZIP. No library installation or upload.
pub(crate) fn restore_autosave(
    folder: &Path,
    current_backup: &Path,
    original: Fingerprints,
    image: &[u8],
    output: &Path,
) -> std::result::Result<(), String> {
    crate::upload_inventory::verify(current_backup, &original)?;
    let parent = output.parent().ok_or("Choose an output directory.")?;
    let stage = tempfile::tempdir_in(parent).map_err(|e| e.to_string())?;
    let source = stage.path().join(crate::upload_inventory::AUTO_IMAGE);
    File::create_new(&source)
        .and_then(|mut f| f.write_all(image))
        .map_err(|e| e.to_string())?;
    build_selected("memory.dat", folder, &source, output, original, None)
        .map(|_| ())
        .map_err(|e| e.to_string())
}

fn build_selected(
    slot: &str,
    folder: &Path,
    encrypted_zip: &Path,
    output: &Path,
    original: Fingerprints,
    destination_user: Option<String>,
) -> Result<Built> {
    pack(
        slot,
        folder,
        encrypted_zip,
        output,
        original,
        destination_user,
        None,
    )
}

/// A complete upload ZIP with several encrypted images replaced at once. Each
/// replacement must be a one-image ZIP or bare image of the original size and
/// header that differs from the library copy. Every other file is copied as is.
pub(crate) fn pack_set(
    library: &Path,
    account: &str,
    reference: &Path,
    replacements: &std::collections::BTreeMap<String, PathBuf>,
    output: &Path,
) -> std::result::Result<Built, String> {
    (|| -> Result<Built> {
        let folder = library.join("Saves").join(account).join(TITLE);
        let original = fingerprints(&folder)?;
        crate::upload_inventory::verify(reference, &original)?;
        if replacements.is_empty() {
            return Err("Choose at least one edited slot.".into());
        }
        if output.exists() {
            return Err("Choose a new filename for the complete upload ZIP.".into());
        }
        let parent = output.parent().ok_or("Choose an output folder.")?.canonicalize()?;
        let resolved_folder = folder.canonicalize()?;
        if parent.starts_with(&resolved_folder) {
            return Err("Save the upload ZIP outside your protected title folder.".into());
        }
        let mut expected = original.clone();
        let mut inputs = std::collections::BTreeMap::new();
        for (target, path) in replacements {
            let (size, old) = *original
                .get(target)
                .ok_or_else(|| format!("{target} is missing from the original library."))?;
            let mut input = ProtectedInput::open(path, target, size)?;
            let mut header = [0; 4];
            input.reader()?.read_exact(&mut header)?;
            let mut original_header = [0; 4];
            File::open(folder.join(target))?.read_exact(&mut original_header)?;
            if header.starts_with(b"PK") || header == *b"JSAV" || header != original_header {
                return Err(format!("The encrypted result for {target} is not in the protected format.").into());
            }
            let hash = scan(&mut input.reader()?, size)?;
            if hash == old {
                return Err(format!("The result for {target} is identical to the library copy.").into());
            }
            if expected.iter().any(|(name, (_, h))| name != target && *h == hash) {
                return Err(format!("The result for {target} duplicates another image.").into());
            }
            expected.insert(target.clone(), (size, hash));
            inputs.insert(target.clone(), input);
        }
        let mut temp = NamedTempFile::new_in(&parent)?;
        {
            let mut out = ZipWriter::new(temp.as_file_mut());
            let options = SimpleFileOptions::default().compression_method(CompressionMethod::Stored);
            out.start_file(MARKER, options)?;
            out.write_all(&serde_json::to_vec(
                &serde_json::json!({"title_id":TITLE,"file_count":expected.len()}),
            )?)?;
            for (name, (length, _)) in &expected {
                let mut raw = File::open(folder.join(name))?;
                let timestamp = inputs
                    .get_mut(name)
                    .and_then(|i| i.timestamp())
                    .or_else(|| file_time(&raw));
                let dated = timestamp.map_or(options, |d| options.last_modified_time(d));
                out.start_file(format!("payload/{name}"), dated)?;
                let source: Box<dyn Read + '_> = match inputs.get_mut(name) {
                    Some(input) => input.reader()?,
                    None => Box::new(&mut raw),
                };
                let copied = std::io::copy(
                    &mut source.take(length.checked_add(1).ok_or("Invalid protected size.")?),
                    &mut out,
                )?;
                if copied != *length {
                    return Err(format!("The input size changed for {name}.").into());
                }
            }
            out.finish()?;
        }
        temp.as_file().sync_all()?;
        verify_bundle(temp.as_file_mut(), &expected)?;
        if fingerprints(&folder)? != original {
            return Err("The original library changed during packaging. Retry using a completed download.".into());
        }
        temp.persist_noclobber(output).map_err(|e| e.error)?;
        let slots: Vec<_> = replacements
            .keys()
            .map(|t| t.strip_prefix("sdimg_SAVEDATA").unwrap_or(t).to_owned())
            .collect();
        Ok(Built {
            path: output.to_owned(),
            slot: slots.join(" + "),
            count: expected.len(),
            expected,
            original,
            original_folder: folder.clone(),
            resolved_folder,
            destination_user: original_profile(library, account),
            created: std::time::SystemTime::now(),
        })
    })()
    .map_err(|e| e.to_string())
}

pub(crate) fn matches_library(
    path: &Path,
    current: &Path,
    target: &str,
) -> std::result::Result<bool, String> {
    (|| -> Result<bool> {
        require_regular_file(path)?;
        require_regular_file(current)?;
        let mut file = File::open(current)?;
        let size = file.metadata()?.len();
        let mut input = ProtectedInput::open(path, target, size)?;
        Ok(scan(&mut input.reader()?, size)? == scan(&mut file, size)?)
    })()
    .map_err(|e| e.to_string())
}

pub(crate) fn pack_staged(
    workspace: &Path,
    library: &Path,
    earlier: &Path,
    encrypted: &Path,
    output: &Path,
) -> std::result::Result<Built, String> {
    let (slot, account) = Package::open(workspace)?.return_identity()?;
    let folder = library.join("Saves").join(&account).join(TITLE);
    let current = fingerprints(&folder)?;
    pack(
        &slot,
        &folder,
        encrypted,
        output,
        current,
        original_profile(library, &account),
        Some(earlier),
    )
    .map_err(|e| e.to_string())
}

fn pack(
    slot: &str,
    folder: &Path,
    encrypted_zip: &Path,
    output: &Path,
    original: Fingerprints,
    destination_user: Option<String>,
    earlier: Option<&Path>,
) -> Result<Built> {
    let target = slot_image(slot)?;
    if output.exists() {
        return Err("Choose a new filename for the complete upload ZIP.".into());
    }
    let parent = output
        .parent()
        .ok_or("Choose an output folder.")?
        .canonicalize()?;
    let resolved_folder = folder.canonicalize()?;
    if parent.starts_with(&resolved_folder) {
        return Err("Save the upload ZIP outside your protected title folder.".into());
    }
    let (size, old) = *original
        .get(&target)
        .ok_or("This story slot is missing from the original library.")?;
    let mut encrypted = ProtectedInput::open(encrypted_zip, &target, size)?;
    let mut entry = encrypted.reader()?;
    let mut header = [0; 4];
    entry.read_exact(&mut header)?;
    if header.starts_with(b"PK") || header == *b"JSAV" {
        return Err(
            "The selected file contains a readable export. Finish encryption first.".into(),
        );
    }
    let mut original_header = [0; 4];
    File::open(folder.join(&target))?.read_exact(&mut original_header)?;
    if original_header != header {
        return Err("The returned image header differs from the original protected format.".into());
    }
    drop(entry);
    let mut updated = encrypted.reader()?;
    let replacement = scan(&mut updated, size)?;
    if let Some(backup) = earlier {
        if replacement != old {
            return Err(
                "The selected result no longer matches the library. Check the slot again.".into(),
            );
        }
        require_regular_file(backup)?;
        crate::upload_inventory::verify_staged(File::open(backup)?,&original,&target,header)
            .map_err(|_|"This result is already in the library. Its latest pre-export backup must differ only in the selected slot. No ZIP was created.")?;
    } else if replacement == old {
        return Err("This result is already in the library. Use Return this slot to compare it with a pre-export backup.".into());
    }
    drop(updated);
    let mut expected = original.clone();
    expected.insert(target.clone(), (size, replacement));
    let mut temp = NamedTempFile::new_in(&parent)?;
    {
        let mut out = ZipWriter::new(temp.as_file_mut());
        let options = SimpleFileOptions::default().compression_method(CompressionMethod::Stored);
        out.start_file(MARKER, options)?;
        out.write_all(&serde_json::to_vec(
            &serde_json::json!({"title_id":TITLE,"file_count":expected.len()}),
        )?)?;
        for (name, (length, _)) in &expected {
            let mut raw = File::open(folder.join(name))?;
            let timestamp = if name == &target {
                encrypted.timestamp().or_else(|| file_time(&raw))
            } else {
                file_time(&raw)
            };
            let dated = timestamp.map_or(options, |d| options.last_modified_time(d));
            out.start_file(format!("payload/{name}"), dated)?;
            let source: Box<dyn Read + '_> = if name == &target {
                encrypted.reader()?
            } else {
                Box::new(&mut raw)
            };
            let copied = std::io::copy(
                &mut source.take(length.checked_add(1).ok_or("Invalid protected size.")?),
                &mut out,
            )?;
            if copied != *length {
                return Err(format!("The input size changed for {name}.").into());
            }
        }
        out.finish()?;
    }
    temp.as_file().sync_all()?;
    verify_bundle(temp.as_file_mut(), &expected)?;
    if fingerprints(folder)? != original {
        return Err(
            "The original library changed during packaging. Retry using a completed download."
                .into(),
        );
    }
    temp.persist_noclobber(output).map_err(|e| e.error)?;
    Ok(Built {
        path: output.to_owned(),
        slot: slot.to_owned(),
        count: expected.len(),
        expected,
        original,
        original_folder: folder.to_owned(),
        resolved_folder,
        destination_user,
        created: std::time::SystemTime::now(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    const ACCOUNT: &str = "0011223344556677";
    const FIRST: &str = "sdimg_SAVEDATASARC0012";
    const SECOND: &str = "sdimg_SAVEDATASARC0002";
    #[test]
    fn guided_feed_only_reads_complete_lines_from_unchanged_session() {
        let dir = tempfile::tempdir().unwrap();
        let manifest = dir.path().join("generated-upload-manifest.json");
        let log = dir.path().join("dt-source.log");
        fs::write(&manifest, b"checked").unwrap();
        let mut feed = VerifiedFeed {
            manifest: manifest.clone(),
            hash: Sha256::digest(b"checked").into(),
            offset: 0,
        };
        feed.read_new(|_| panic!("no file yet")).unwrap();
        fs::write(&log, b"[tcp] source listening on 1004\r\n[data] GFP5").unwrap();
        let mut lines = Vec::new();
        feed.read_new(|s| lines.push(s.to_owned())).unwrap();
        feed.read_new(|_| panic!("duplicate")).unwrap();
        fs::OpenOptions::new()
            .append(true)
            .open(&log)
            .unwrap()
            .write_all(b" file complete\r\n")
            .unwrap();
        feed.read_new(|s| lines.push(s.to_owned())).unwrap();
        assert_eq!(
            lines,
            [
                "[tcp] source listening on 1004",
                "[data] GFP5 file complete"
            ]
        );
        fs::write(&manifest, b"changed").unwrap();
        assert!(feed.read_new(|_| panic!("wrong session")).is_err());
    }

    struct InstallFixture {
        _dir: tempfile::TempDir,
        original: PathBuf,
        profile: PathBuf,
        backup: PathBuf,
        built: Built,
    }

    fn write_profile(path: &Path, user: &str) {
        let manifest = serde_json::json!({
            "format": "garlic-console-manifest",
            "users": {(user): {"userId": user, "accountId": ACCOUNT}},
        });
        fs::write(path, serde_json::to_vec(&manifest).unwrap()).unwrap();
    }

    fn write_backup(path: &Path, files: &[(&str, &[u8])]) {
        let mut zip = ZipWriter::new(File::create(path).unwrap());
        let mut entries = serde_json::Map::new();
        for (name, data) in files {
            let member = format!("original-images/{name}");
            zip.start_file(&member, SimpleFileOptions::default())
                .unwrap();
            zip.write_all(data).unwrap();
            entries.insert(
                member,
                serde_json::json!(format!("{:x}", Sha256::digest(data))),
            );
        }
        zip.start_file("backup.json", SimpleFileOptions::default())
            .unwrap();
        let index = serde_json::json!({"title": TITLE, "version": 1, "files": entries});
        zip.write_all(&serde_json::to_vec(&index).unwrap()).unwrap();
        zip.finish().unwrap();
    }

    fn install_fixture() -> InstallFixture {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("library");
        let original = root.join("Saves").join(ACCOUNT).join(TITLE);
        fs::create_dir_all(&original).unwrap();
        fs::write(original.join(FIRST), b"prot-one").unwrap();
        fs::write(original.join(SECOND), b"prot-two").unwrap();

        let profile = root.join("Transfer-Metadata/console/manifest.json");
        fs::create_dir_all(profile.parent().unwrap()).unwrap();
        write_profile(&profile, "00000001");
        let backup = dir.path().join("original.zip");
        write_backup(&backup, &[(FIRST, b"prot-one"), (SECOND, b"prot-two")]);
        let input = dir.path().join("encrypted.zip");
        make_protected(&input, FIRST, b"prot-new");
        let built = build_selected(
            "SARC0012",
            &original,
            &input,
            &dir.path().join("upload.zip"),
            fingerprints(&original).unwrap(),
            original_profile(&root, ACCOUNT),
        )
        .unwrap();
        InstallFixture {
            _dir: dir,
            original,
            profile,
            backup,
            built,
        }
    }

    #[test]
    fn already_staged_needs_an_earlier_backup_with_exactly_one_change() {
        let dir = tempfile::tempdir().unwrap();
        let folder = dir.path().join("current");
        fs::create_dir(&folder).unwrap();
        let image = folder.join(FIRST);
        fs::write(&image, b"prot-new").unwrap();
        fs::write(folder.join(SECOND), b"prot-two").unwrap();
        let prior = dir.path().join("before.zip");
        let output = dir.path().join("out.zip");
        let input = dir.path().join("input.zip");
        make_protected(&input, FIRST, b"prot-new");
        assert!(matches_library(&input, &image, FIRST).unwrap());
        assert!(matches_library(&image, &image, FIRST).unwrap());
        let attempt = || {
            pack(
                "SARC0012",
                &folder,
                &input,
                &output,
                fingerprints(&folder).unwrap(),
                None,
                Some(&prior),
            )
        };
        for (first, second) in [
            (&b"prot-new"[..], &b"prot-two"[..]),
            (b"prot-old", b"prot-xxx"),
            (b"xxxx-old", b"prot-two"),
            (b"prot-", b"prot-two"),
        ] {
            write_backup(&prior, &[(FIRST, first), (SECOND, second)]);
            assert!(attempt().is_err() && !output.exists());
        }
        write_backup(&prior, &[(FIRST, b"prot-old")]);
        assert!(attempt().is_err());
        write_backup(&prior, &[(FIRST, b"prot-old"), (SECOND, b"prot-two")]);
        let built = attempt().unwrap();
        assert!(built.install_selected(&prior).is_err());
        assert_eq!(built.expected, fingerprints(&folder).unwrap());
        verify_bundle(&mut File::open(output).unwrap(), &built.expected).unwrap();
    }

    #[test]
    fn installs_only_the_selected_image_and_preserves_the_backup() {
        let fixture = install_fixture();
        let backup = fs::read(&fixture.backup).unwrap();
        fixture.built.install_selected(&fixture.backup).unwrap();
        assert_eq!(fs::read(fixture.original.join(FIRST)).unwrap(), b"prot-new");
        assert_eq!(
            fs::read(fixture.original.join(SECOND)).unwrap(),
            b"prot-two"
        );
        assert_eq!(fs::read(&fixture.backup).unwrap(), backup);
        assert!(fixture.built.install_selected(&fixture.backup).is_err());
        assert_eq!(
            fingerprints(&fixture.original).unwrap(),
            fixture.built.expected
        );
    }

    #[test]
    fn refuses_incomplete_backups_receipts_and_tampered_bundles() {
        let fixture = install_fixture();
        let folder = fixture.backup.parent().unwrap();
        let incomplete = folder.join("incomplete.zip");
        write_backup(&incomplete, &[(FIRST, b"prot-one")]);
        assert!(fixture.built.install_selected(&incomplete).is_err());

        let tampered = folder.join("tampered.zip");
        write_backup(&tampered, &[(FIRST, b"prot-one"), (SECOND, b"prot-bad")]);
        assert!(fixture.built.install_selected(&tampered).is_err());

        let receipt = folder.join("receipt.json");
        let files: serde_json::Map<_, _> = fixture
            .built
            .original
            .iter()
            .map(|(name, (size, hash))| {
                let hash = format!("{:x}", sha2::digest::Output::<Sha256>::from(*hash));
                (
                    name.clone(),
                    serde_json::json!({"size": size, "sha256": hash}),
                )
            })
            .collect();
        let index = serde_json::json!({"format": "vice-verified-transfer-receipt-v1", "title": TITLE, "files": files});
        fs::write(&receipt, serde_json::to_vec(&index).unwrap()).unwrap();
        crate::upload_inventory::verify(&receipt, &fixture.built.original).unwrap();
        assert!(fixture.built.install_selected(&receipt).is_err());

        make_protected(&fixture.built.path, FIRST, b"prot-bad");
        assert!(fixture.built.install_selected(&fixture.backup).is_err());
        assert_eq!(
            fingerprints(&fixture.original).unwrap(),
            fixture.built.original
        );
    }

    #[test]
    fn refuses_changed_profiles_and_stale_protected_files() {
        let fixture = install_fixture();
        write_profile(&fixture.profile, "00000002");
        assert!(fixture.built.install_selected(&fixture.backup).is_err());
        assert_eq!(
            fingerprints(&fixture.original).unwrap(),
            fixture.built.original
        );
        write_profile(&fixture.profile, "00000001");

        fs::write(fixture.original.join(SECOND), b"prot-mod").unwrap();
        let stale = fingerprints(&fixture.original).unwrap();
        assert!(fixture.built.install_selected(&fixture.backup).is_err());
        assert_eq!(fingerprints(&fixture.original).unwrap(), stale);
    }

    fn make_protected(path: &Path, name: &str, bytes: &[u8]) {
        let mut z = ZipWriter::new(File::create(path).unwrap());
        z.start_file(name, SimpleFileOptions::default()).unwrap();
        z.write_all(bytes).unwrap();
        z.finish().unwrap();
    }
    #[test]
    fn full_title_zip_keeps_siblings_and_accepts_both_provider_outputs() {
        let dir = tempfile::tempdir().unwrap();
        let folder = dir.path().join("original");
        fs::create_dir(&folder).unwrap();
        fs::write(folder.join(FIRST), b"prot-one").unwrap();
        fs::write(folder.join(SECOND), b"prot-two").unwrap();
        let before = fingerprints(&folder).unwrap();
        let raw = dir.path().join(FIRST);
        fs::write(&raw, b"prot-new").unwrap();
        let zip = dir.path().join("encrypted.zip");
        make_protected(&zip, FIRST, b"prot-new");
        for (i, input) in [raw, zip].iter().enumerate() {
            let out = dir.path().join(format!("return-{i}.zip"));
            let built = build_selected(
                "SARC0012",
                &folder,
                input,
                &out,
                before.clone(),
                Some("00000001".into()),
            )
            .unwrap();
            assert_eq!(built.count, 2);
            let mut manifest = serde_json::json!({"65536":{"files":[
                {"file":FIRST,"path":format!("/user/home/00000001/savedata_prospero/{TITLE}/{FIRST}"),"size":8,"sha256":format!("{:x}",Sha256::digest(b"prot-new"))},
                {"file":SECOND,"path":format!("/user/home/00000001/savedata_prospero/{TITLE}/{SECOND}"),"size":8,"sha256":format!("{:x}",Sha256::digest(b"prot-two"))}
            ]}});
            assert!(built.check_manifest(&manifest).is_ok());
            for (other_user, other_title) in [("00000002", TITLE), ("00000001", "PPSA00000")] {
                let mut wrong_destination = manifest.clone();
                wrong_destination["65536"]["files"][1]["path"] =
                    format!("/user/home/{other_user}/savedata_prospero/{other_title}/{SECOND}")
                        .into();
                assert!(built.check_manifest(&wrong_destination).is_err());
            }
            manifest["65536"]["files"][1]["sha256"] = "wrong".into();
            assert!(built.check_manifest(&manifest).is_err());
            manifest["65536"]["files"][1] = manifest["65536"]["files"][0].clone();
            assert!(built.check_manifest(&manifest).is_err());
            let mut reader = ZipArchive::new(File::open(&out).unwrap()).unwrap();
            let mut buf = Vec::new();
            reader
                .by_name(&format!("payload/{SECOND}"))
                .unwrap()
                .read_to_end(&mut buf)
                .unwrap();
            assert_eq!(buf, b"prot-two");
            buf.clear();
            reader
                .by_name(&format!("payload/{FIRST}"))
                .unwrap()
                .read_to_end(&mut buf)
                .unwrap();
            assert_eq!(buf, b"prot-new");
            assert!(
                build_selected("SARC0012", &folder, input, &out, before.clone(), None).is_err()
            );
        }
        assert_eq!(fingerprints(&folder).unwrap(), before);
    }
    #[test]
    fn wrong_slot_size_header_and_original_are_rejected_without_output() {
        let dir = tempfile::tempdir().unwrap();
        let folder = dir.path().join("orig");
        fs::create_dir(&folder).unwrap();
        fs::write(folder.join(FIRST), b"prot-one").unwrap();
        let out = dir.path().join("out.zip");
        let input = dir.path().join("input.zip");
        for (name, data) in [
            (SECOND, b"prot-new".as_slice()),
            (FIRST, b"JSAV-bad"),
            (FIRST, b"prot"),
            (FIRST, b"prot-one"),
            ("../unexpected", b"prot-new"),
        ] {
            make_protected(&input, name, data);
            assert!(
                build_selected(
                    "SARC0012",
                    &folder,
                    &input,
                    &out,
                    fingerprints(&folder).unwrap(),
                    None
                )
                .is_err()
            );
            assert!(!out.exists());
        }
        assert_eq!(fs::read_dir(&folder).unwrap().count(), 1);
    }
}
