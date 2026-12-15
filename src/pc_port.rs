//! Local import and repack helpers for the PC port's ZIP-wrapped native slots.
use crate::xbox_asav::{
    StorySlot,
    codec::{self, Parameters},
};
use std::{
    collections::HashSet,
    fs,
    io::{Read, Write},
    path::Path,
};
use zip::{ZipArchive, ZipWriter, write::SimpleFileOptions};

const MAX_ZIP: u64 = 512 << 20;
const MAX_ENTRY: u64 = 32 << 20;

fn folder(slot: &str) -> String {
    let hash = slot.bytes().fold(0xcbf29ce484222325u64, |h, b| {
        (h ^ b as u64).wrapping_mul(0x100000001b3)
    });
    format!("{slot}~{hash:016x}")
}

fn manifest(slot: &str) -> Vec<u8> {
    let mut out = Vec::new();
    for name in [slot, slot, "Save Game Data", "Save Game Header"] {
        out.extend((name.len() as u32).to_le_bytes());
        out.extend(name.as_bytes());
    }
    out
}

fn pairs<R: Read + std::io::Seek>(
    zip: &ZipArchive<R>,
) -> Result<std::collections::BTreeMap<String, String>, String> {
    let mut entries = std::collections::BTreeMap::new();
    let names: HashSet<_> = zip.file_names().collect();
    for name in &names {
        let Some(prefix) = name.strip_suffix("/0") else {
            continue;
        };
        let Some((base, version)) = prefix.rsplit_once('/') else {
            continue;
        };
        let Some((_, container)) = base.rsplit_once('/') else {
            continue;
        };
        let Some((slot, _)) = container.split_once('~') else {
            continue;
        };
        if crate::xbox_asav::slot_number(slot).is_none() {
            continue;
        }
        if container != folder(slot)
            || version
                .strip_prefix('v')
                .and_then(|v| v.parse::<u32>().ok())
                .is_none()
            || !names.contains(format!("{prefix}/1").as_str())
            || !names.contains(format!("{prefix}/manifest").as_str())
        {
            return Err("Invalid PC slot folder, version or missing companion files.".into());
        }
        if entries
            .insert(slot.to_string(), prefix.to_string())
            .is_some()
        {
            return Err("Multiple versions of one slot. Choose a fresh export.".into());
        }
    }
    if entries.is_empty() {
        return Err("No PC story slots found in this ZIP.".into());
    }
    Ok(entries)
}

fn open(input: &Path) -> Result<ZipArchive<fs::File>, String> {
    let file = fs::File::open(input).map_err(|e| e.to_string())?;
    if file.metadata().map_err(|e| e.to_string())?.len() > MAX_ZIP {
        return Err("PC save ZIP exceeds the supported size.".into());
    }
    let mut zip = ZipArchive::new(file).map_err(|e| e.to_string())?;
    validate_zip(&mut zip)?;
    Ok(zip)
}

fn pair(
    zip: &mut ZipArchive<fs::File>,
    name: &str,
    prefix: &str,
) -> Result<(Vec<u8>, Vec<u8>, StorySlot), String> {
    if read_member(zip, &format!("{prefix}/manifest"))? != manifest(name) {
        return Err("PC slot manifest does not match its folder.".into());
    }
    let data = read_member(zip, &format!("{prefix}/0"))?;
    let header = read_member(zip, &format!("{prefix}/1"))?;
    let slot = crate::xbox_asav::xbox_slot(&data, &header)?;
    if slot.name != name {
        return Err("The story and folder name disagree.".into());
    }
    Ok((data, header, slot))
}

pub(crate) fn list(input: &Path) -> Result<Vec<StorySlot>, String> {
    let mut zip = open(input)?;
    pairs(&zip)?
        .into_iter()
        .map(|(name, prefix)| pair(&mut zip, &name, &prefix).map(|v| v.2))
        .collect()
}

fn read_member<R: Read + std::io::Seek>(
    zip: &mut ZipArchive<R>,
    name: &str,
) -> Result<Vec<u8>, String> {
    let entry = zip.by_name(name).map_err(|e| e.to_string())?;
    if entry.size() > MAX_ENTRY {
        return Err("PC story entry exceeds the supported size.".into());
    }
    let mut bytes = Vec::with_capacity(entry.size() as usize);
    entry
        .take(MAX_ENTRY + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| e.to_string())?;
    if bytes.len() as u64 > MAX_ENTRY {
        return Err("PC story entry exceeds the supported size.".into());
    }
    Ok(bytes)
}

pub(crate) fn extract(
    parameters: &Parameters,
    input: &Path,
    choice: &StorySlot,
    output: &Path,
) -> Result<StorySlot, String> {
    let mut zip = open(input)?;
    let prefix = pairs(&zip)?
        .remove(&choice.name)
        .ok_or("Reopen the PC save.")?;
    let (data, _, slot) = pair(&mut zip, &choice.name, &prefix)?;
    if &slot != choice {
        return Err("The selected slot changed. Reopen the PC save.".into());
    }
    let decoded = codec::decode(parameters, &data, 2)?;
    write_new(output, &decoded.story)?;
    Ok(slot)
}

/// An absent edited file means add a separate manual copy, preserving every original member.
pub(crate) fn rebuild(
    parameters: &Parameters,
    input: &Path,
    choice: &StorySlot,
    edited_jsav: Option<&Path>,
    output: &Path,
) -> Result<StorySlot, String> {
    if output.exists() {
        return Err("Choose a new filename. Existing files are protected.".into());
    }
    let mut zip = open(input)?;
    let all = pairs(&zip)?;
    let prefix = all.get(&choice.name).ok_or("Reopen the PC save.")?;
    let (data, sidecar, slot) = pair(&mut zip, &choice.name, prefix)?;
    if &slot != choice {
        return Err("The selected slot changed. Reopen the PC save.".into());
    }
    let (new_data, new_sidecar, slot) = if let Some(edited_jsav) = edited_jsav {
        let edited = crate::package::read_limited(
            &mut fs::File::open(edited_jsav).map_err(|e| e.to_string())?,
            crate::save::SLOT_LIMIT as u64,
        )
        .map_err(|e| e.to_string())?;
        codec::replace_xbox_story(parameters, &data, &sidecar, &edited)?
    } else {
        let index = (0..15)
            .find(|i| !all.contains_key(&format!("SARC{i:04}")))
            .ok_or("No free manual slot.")?;
        codec::manual_copy(parameters, &data, &sidecar, index)?
    };
    let dest = if edited_jsav.is_some() {
        prefix.clone()
    } else {
        let base = prefix
            .rsplitn(3, '/')
            .nth(2)
            .ok_or("Missing PC profile directory.")?;
        let parent = format!("{base}/{}/", folder(&slot.name));
        if zip.file_names().any(|n| {
            n.to_ascii_lowercase()
                .starts_with(&parent.to_ascii_lowercase())
        }) {
            return Err("The manual slot folder is already occupied.".into());
        }
        format!("{parent}v1")
    };
    let data_name = format!("{dest}/0");
    let sidecar_name = format!("{dest}/1");
    let original_comment = zip.comment().to_vec();
    let parent = output
        .parent()
        .filter(|path| !path.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    let temp = tempfile::NamedTempFile::new_in(parent).map_err(|e| e.to_string())?;
    let mut writer = ZipWriter::new(temp.reopen().map_err(|e| e.to_string())?);
    writer.set_raw_comment(original_comment.into_boxed_slice());
    for i in 0..zip.len() {
        let mut entry = zip.by_index(i).map_err(|e| e.to_string())?;
        let name = entry.name().to_owned();
        let mut options = SimpleFileOptions::default().compression_method(entry.compression());
        if let Some(ts) = entry.last_modified() {
            options = options.last_modified_time(ts);
        }
        if let Some(mode) = entry.unix_mode() {
            options = options.unix_permissions(mode);
        }
        if entry.is_dir() {
            writer
                .add_directory(&name, options)
                .map_err(|e| e.to_string())?;
            continue;
        }
        writer
            .start_file(&name, options)
            .map_err(|e| e.to_string())?;
        if name == data_name {
            writer.write_all(&new_data).map_err(|e| e.to_string())?;
        } else if name == sidecar_name {
            writer.write_all(&new_sidecar).map_err(|e| e.to_string())?;
        } else {
            let size = entry.size();
            if std::io::copy(&mut entry.by_ref().take(size + 1), &mut writer)
                .map_err(|e| e.to_string())?
                != size
            {
                return Err("Inconsistent ZIP member size.".into());
            }
        }
    }
    if edited_jsav.is_none() {
        for (file, bytes) in [
            ("0", new_data.as_slice()),
            ("1", new_sidecar.as_slice()),
            ("manifest", &manifest(&slot.name)),
        ] {
            writer
                .start_file(format!("{dest}/{file}"), SimpleFileOptions::default())
                .map_err(|e| e.to_string())?;
            writer.write_all(bytes).map_err(|e| e.to_string())?;
        }
    }
    let file = writer.finish().map_err(|e| e.to_string())?;
    file.sync_all().map_err(|e| e.to_string())?;
    drop(file);
    let mut check = open(temp.path())?;
    let (payload, head, checked) = pair(&mut check, &slot.name, &dest)?;
    if checked != slot
        || payload != new_data
        || head != new_sidecar
        || check.len() != zip.len() + if edited_jsav.is_none() { 3 } else { 0 }
    {
        return Err("PC ZIP failed its read-back check.".into());
    }
    drop(check);
    temp.persist_noclobber(output)
        .map_err(|e| e.error.to_string())?;
    Ok(slot)
}

fn validate_zip<R: Read + std::io::Seek>(zip: &mut ZipArchive<R>) -> Result<(), String> {
    if zip.len() > 4096 {
        return Err("PC save ZIP has too many entries.".into());
    }
    let mut names = HashSet::new();
    let mut total = 0u64;
    for i in 0..zip.len() {
        let entry = zip.by_index(i).map_err(|e| e.to_string())?;
        let name = entry.name();
        let mode = entry.unix_mode().unwrap_or(0) & 0o170000;
        if (mode != 0 && mode != if entry.is_dir() { 0o040000 } else { 0o100000 })
            || name.is_empty()
            || name.starts_with('/')
            || name.contains('\\')
            || name.split('/').any(|p| p == ".." || p == ".")
            || name.contains(':')
            || !names.insert(name.trim_end_matches('/').to_lowercase())
        {
            return Err("PC save ZIP contains an unsafe or duplicate path.".into());
        }
        total = total
            .checked_add(entry.size())
            .ok_or("PC save ZIP is too large.")?;
        if total > MAX_ZIP {
            return Err("PC save ZIP expands beyond the supported size.".into());
        }
    }
    Ok(())
}

fn write_new(path: &Path, bytes: &[u8]) -> Result<(), String> {
    use std::io::Write;
    let mut file = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(path)
        .map_err(|e| e.to_string())?;
    file.write_all(bytes).map_err(|e| e.to_string())?;
    file.sync_all().map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    use zip::{ZipWriter, write::SimpleFileOptions};

    #[cfg(windows)]
    #[test]
    fn extracts_and_rebuilds_without_changing_other_zip_entries() {
        let params = codec::tests::sample_parameters();
        let original = include_bytes!("../fixtures/studio-wallet.jsav").to_vec();
        let (native, sidecar) = {
            let data = codec::tests::sample_container(&params, 2, 15, &original);
            let header = crate::xbox_asav::xbox_sidecar_for_test(&data);
            (data, header)
        };
        let dir = tempfile::tempdir().unwrap();
        let source = dir.path().join("source.zip");
        let mut writer = ZipWriter::new(fs::File::create(&source).unwrap());
        let prefix = format!("saves/id/{}/v2", folder("SARC0015"));
        writer
            .start_file(format!("{prefix}/manifest"), SimpleFileOptions::default())
            .unwrap();
        writer.write_all(&manifest("SARC0015")).unwrap();
        for (name, bytes) in [
            (&format!("{prefix}/0")[..], native.as_slice()),
            (&format!("{prefix}/1")[..], sidecar.as_slice()),
            ("settings/settings.xml", b"preserve me".as_slice()),
        ] {
            writer
                .start_file(name, SimpleFileOptions::default())
                .unwrap();
            writer.write_all(bytes).unwrap();
        }
        writer.finish().unwrap();
        let extracted = dir.path().join("extracted.jsav");
        let choice = list(&source).unwrap().remove(0);
        let recovery = dir.path().join("manual.zip");
        let manual = rebuild(&params, &source, &choice, None, &recovery).unwrap();
        assert_eq!(manual.name, "SARC0000");
        assert_eq!(list(&recovery).unwrap().len(), 2);
        let recovered = dir.path().join("recovered.jsav");
        extract(&params, &recovery, &manual, &recovered).unwrap();
        assert_eq!(fs::read(recovered).unwrap(), original);
        assert!(rebuild(&params, &source, &choice, None, &recovery).is_err());
        extract(&params, &source, &choice, &extracted).unwrap();
        assert_eq!(fs::read(&extracted).unwrap(), original);

        let mut changed = crate::save::Save::load(&original).unwrap();
        changed.set_cash("lucia", 12345).unwrap();
        let edited = dir.path().join("edited.jsav");
        fs::write(&edited, changed.bytes()).unwrap();
        let rebuilt = dir.path().join("rebuilt.zip");
        rebuild(&params, &source, &choice, Some(&edited), &rebuilt).unwrap();
        let mut check = ZipArchive::new(fs::File::open(&rebuilt).unwrap()).unwrap();
        assert_eq!(
            read_member(&mut check, "settings/settings.xml").unwrap(),
            b"preserve me"
        );
        let data = read_member(&mut check, &format!("{prefix}/0")[..]).unwrap();
        assert_eq!(
            codec::decode(&params, &data, 2).unwrap().story,
            changed.bytes()
        );
    }
}
