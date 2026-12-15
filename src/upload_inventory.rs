//! Compare an untouched title folder with an independently captured original download.
//! Accept the VIce original-download archive or the verified console receipt.
use crate::{package::central_entry_count, return_check::Fingerprints};
use serde::{
    Deserialize, Deserializer,
    de::{Error as _, MapAccess, Visitor},
};
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeMap,
    fmt,
    fs::File,
    io::{Read, Seek},
    marker::PhantomData,
    path::Path,
};
use zip::ZipArchive;

const TITLE: &str = "PPSA01547";
const MAX_INDEX: u64 = 1 << 20;

// Reject repeated filenames in either inventory even when the last value agrees.
fn unique_map<'de, D, T>(deserializer: D) -> Result<BTreeMap<String, T>, D::Error>
where
    D: Deserializer<'de>,
    T: Deserialize<'de>,
{
    struct Entries<T>(PhantomData<T>);
    impl<'de, T: Deserialize<'de>> Visitor<'de> for Entries<T> {
        type Value = BTreeMap<String, T>;
        fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
            f.write_str("an inventory with a unique record for each file")
        }
        fn visit_map<M: MapAccess<'de>>(self, mut map: M) -> Result<Self::Value, M::Error> {
            let mut rows = BTreeMap::new();
            while let Some((name, value)) = map.next_entry()? {
                if rows.insert(name, value).is_some() {
                    return Err(M::Error::custom("Duplicate inventory filename."));
                }
            }
            Ok(rows)
        }
    }
    deserializer.deserialize_map(Entries(PhantomData))
}

#[derive(Deserialize)]
struct BackupIndex {
    #[serde(default)]
    autosave_binding: Option<String>,
    version: u32,
    title: String,
    #[serde(deserialize_with = "unique_map")]
    files: BTreeMap<String, String>,
}

#[derive(Deserialize)]
struct ReceiptRow {
    size: u64,
    sha256: String,
}

#[derive(Deserialize)]
struct Receipt {
    format: String,
    title: String,
    #[serde(deserialize_with = "unique_map")]
    files: BTreeMap<String, ReceiptRow>,
}

fn digest(hex: &str) -> Result<[u8; 32], String> {
    if hex.len() != 64 || !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err("Invalid SHA-256 in the reference inventory.".into());
    }
    let mut hash = [0u8; 32];
    for (index, value) in hash.iter_mut().enumerate() {
        *value =
            u8::from_str_radix(&hex[index * 2..index * 2 + 2], 16).map_err(|e| e.to_string())?;
    }
    Ok(hash)
}

fn index_bytes(reader: impl Read) -> Result<Vec<u8>, String> {
    let mut data = Vec::new();
    reader
        .take(MAX_INDEX + 1)
        .read_to_end(&mut data)
        .map_err(|e| e.to_string())?;
    if data.len() as u64 > MAX_INDEX {
        return Err("The reference inventory is too large.".into());
    }
    Ok(data)
}

fn is_readable_slot(name: &str) -> bool {
    name == "memory.dat"
        || name
            .strip_prefix("SARC")
            .is_some_and(|s| s.len() == 4 && s.bytes().all(|b| b.is_ascii_digit()))
}

pub(crate) const AUTO_IMAGE: &str = "sdimg_sce_sdmemory";

// Detect accidental cross-account restores without exposing account IDs in
// the receipt. The digest identifies the source, it is not a signature.
pub(crate) fn autosave_binding(account: &str, image_hash: &[u8; 32]) -> String {
    let mut digest = Sha256::new();
    digest.update(b"VIce/PPSA01547/autosave/v1/");
    digest.update(account.to_ascii_lowercase().as_bytes());
    digest.update(image_hash);
    format!("{:x}", digest.finalize())
}

pub(crate) fn read_autosave(
    mut file: File,
    account: &str,
    current: &Fingerprints,
) -> Result<Vec<u8>, String> {
    let size = current.get(AUTO_IMAGE).ok_or("Missing current autosave.")?.0;
    if account.len() != 16 || !account.bytes().all(|x| x.is_ascii_hexdigit()) {
        return Err("Select the GTA VI download for your PlayStation account.".into());
    }
    let bad = "Choose a verified VIce backup with an autosave restore point.";
    let count = central_entry_count(&mut file).map_err(|_| bad)?;
    if !(5..=65).contains(&count) || !(4..=64 << 20).contains(&size) {
        return Err(bad.into());
    }
    let mut zip = ZipArchive::new(file).map_err(|_| bad)?;
    if count != zip.len() {
        return Err(bad.into());
    }
    let index: BackupIndex = serde_json::from_slice(
        &index_bytes(zip.by_name("backup.json").map_err(|_| bad)?)?,
    ).map_err(|_| bad)?;
    if index.version != 1 || index.title != TITLE || index.files.len() + 1 != count {
        return Err(bad.into());
    }
    let path = format!("original-images/{AUTO_IMAGE}");
    let hash = digest(index.files.get(&path).ok_or(bad)?)?;
    let tag = index.autosave_binding.ok_or("This backup predates account matching. Use a VIce restore point made for this account.")?;
    if tag != autosave_binding(account, &hash) {
        return Err("This restore point does not match the selected account or its receipt changed.".into());
    }
    for key in index.files.keys() {
        let name = key.strip_prefix("original-images/").ok_or(bad)?;
        if !current.contains_key(name) {
            return Err("A file from the backup is missing in this download. Download the complete GTA VI set first.".into());
        }
    }
    // Never extract sibling paths from the old archive. All other files
    // come from the fresh download, even if there are new manual slots.
    let entry = zip.by_name(&path).map_err(|_| bad)?;
    if !entry.is_file() || entry.size() != size {
        return Err("The autosave sizes differ. Check the selected download.".into());
    }
    let mut buf = Vec::with_capacity(size as usize);
    entry.take(size + 1).read_to_end(&mut buf).map_err(|_| bad)?;
    if buf.len() as u64 != size || <[u8; 32]>::from(Sha256::digest(&buf)) != hash {
        return Err("The archived autosave failed its integrity check.".into());
    }
    Ok(buf)
}

fn from_backup(file: File, original: &Fingerprints) -> Result<Fingerprints, String> {
    checked_backup(file, original, None)
}

fn checked_backup(
    mut file: File,
    original: &Fingerprints,
    staged: Option<(&str, [u8; 4])>,
) -> Result<Fingerprints, String> {
    let count = central_entry_count(&mut file).map_err(|e| e.to_string())?;
    let mut archive = ZipArchive::new(file).map_err(|e| e.to_string())?;
    if count != archive.len() {
        return Err("The reference ZIP has duplicate entries.".into());
    }
    let index = archive
        .by_name("backup.json")
        .map_err(|_| "Choose a VIce original-download backup ZIP containing backup.json.")?;
    let index: BackupIndex = serde_json::from_slice(&index_bytes(index)?)
        .map_err(|e| format!("Invalid original-backup index. {e}"))?;
    if index.version != 1 || index.title != TITLE {
        return Err("This reference is not a supported GTA VI backup.".into());
    }
    if index.files.len() + 1 != archive.len() || index.files.contains_key("backup.json") {
        return Err("The backup inventory and ZIP directory differ.".into());
    }
    let mut reference = Fingerprints::new();
    for (path, listed) in index.files {
        let mut member = archive
            .by_name(&path)
            .map_err(|_| "An indexed file is missing from the backup ZIP.")?;
        let expected = digest(&listed)?;
        let size = member.size();
        if let Some(name) = path.strip_prefix("original-images/") {
            let (actual_size, actual_hash) = original
                .get(name)
                .ok_or_else(|| format!("Missing original from the chosen library: {name}."))?;
            let changed_slot = staged.is_some_and(|(target, _)| target == name);
            if *actual_size != size || (*actual_hash != expected) != changed_slot {
                return Err(format!(
                    "The selected library differs from its original backup for {name}."
                ));
            }
            reference.insert(name.to_owned(), (size, expected));
        } else if !path
            .strip_prefix("readable-slots/")
            .is_some_and(is_readable_slot)
            || size > 32 << 20
        {
            return Err("Unexpected entry in the original backup ZIP.".into());
        }
        let mut calculated = Sha256::new();
        let mut prefix = 0;
        if let Some((target, header)) = staged
            && path.strip_prefix("original-images/") == Some(target)
        {
            let mut old = [0; 4];
            member
                .read_exact(&mut old)
                .map_err(|_| "Truncated archived slot.")?;
            if old != header {
                return Err("The previous slot has a different protected format.".into());
            }
            calculated.update(old);
            prefix = 4;
        }
        let len = prefix
            + std::io::copy(
                &mut member
                    .by_ref()
                    .take(size.checked_add(1).ok_or("Invalid backup size.")?),
                &mut calculated,
            )
            .map_err(|e| e.to_string())?;
        let actual: [u8; 32] = calculated.finalize().into();
        if len != size || actual != expected {
            return Err(format!(
                "An archived file failed its original receipt check: {path}."
            ));
        }
    }
    Ok(reference)
}

pub(super) fn verify_staged(
    file: File,
    current: &Fingerprints,
    target: &str,
    header: [u8; 4],
) -> Result<(), String> {
    if current.len() < 2 || !current.contains_key(target) {
        return Err("Missing slot or companion files.".into());
    }
    let before = checked_backup(file, current, Some((target, header)))?;
    if before.keys().ne(current.keys()) {
        return Err("The earlier backup has a different set of saves.".into());
    }
    Ok(())
}

pub(super) fn verify_backup(file: File, original: &Fingerprints) -> Result<(), String> {
    let actual = from_backup(file, original)
        .map_err(|err| format!("Choose a complete VIce original-download backup ZIP. {err}"))?;
    if actual.is_empty() || &actual != original {
        return Err(
            "The original backup ZIP does not contain the complete protected library.".into(),
        );
    }
    Ok(())
}

/// The caller passes the fingerprints for the original protected files before replacement.
pub(super) fn verify(path: &Path, original: &Fingerprints) -> Result<(), String> {
    let mut file = File::open(path)
        .map_err(|e| format!("Could not open the independent original reference. {e}"))?;
    let mut signature = [0u8; 2];
    file.read_exact(&mut signature)
        .map_err(|_| "The independent reference is incomplete.")?;
    file.rewind().map_err(|e| e.to_string())?;
    let expected = if &signature == b"PK" {
        from_backup(file, original)?
    } else {
        let receipt: Receipt = serde_json::from_slice(&index_bytes(file)?).map_err(
            |_| "Choose a verified VIce transfer receipt JSON or an original-download backup ZIP.",
        )?;
        if receipt.format != "vice-verified-transfer-receipt-v1" || receipt.title != TITLE {
            return Err("Choose the original GTA VI transfer receipt for this download.".into());
        }
        receipt
            .files
            .into_iter()
            .map(|(name, row)| Ok((name, (row.size, digest(&row.sha256)?))))
            .collect::<Result<Fingerprints, String>>()?
    };
    if expected.is_empty() {
        return Err("The independent reference contains no protected files.".into());
    }
    for (name, identity) in &expected {
        match original.get(name) {
            None => {
                return Err(format!(
                    "The chosen library is missing an original file: {name}."
                ));
            }
            Some(value) if value != identity => {
                return Err(format!(
                    "The chosen library differs from the original reference for {name}."
                ));
            }
            _ => {}
        }
    }
    if let Some(name) = original.keys().find(|k| !expected.contains_key(*k)) {
        return Err(format!(
            "The chosen library includes a file absent from the original reference: {name}."
        ));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::{fs, io::Write};
    use zip::{ZipWriter, write::SimpleFileOptions};

    const TARGET: &str = "sdimg_SAVEDATASARC0012";
    const OTHER: &str = "sdimg_SAVEDATASARC0002";
    fn files() -> Fingerprints {
        [
            (TARGET, (3, Sha256::digest(b"one").into())),
            (OTHER, (3, Sha256::digest(b"two").into())),
        ]
        .into_iter()
        .map(|(k, v)| (k.to_owned(), v))
        .collect()
    }
    #[test]
    fn receipt_requires_every_original_including_the_later_slot() {
        let dir = tempfile::tempdir().unwrap();
        let reference = dir.path().join("receipt.json");
        let original = files();
        let rows:serde_json::Map<_,_>=original.iter().map(|(k,(size,sha))|
            (k.clone(),json!({"size":size,"sha256":format!("{:x}",sha2::digest::Output::<Sha256>::from(*sha))}))).collect();
        let mut receipt =
            json!({"format":"vice-verified-transfer-receipt-v1","title":TITLE,"files":rows});
        fs::write(&reference, receipt.to_string()).unwrap();
        verify(&reference, &original).unwrap();
        let mut missing = original.clone();
        missing.remove(OTHER);
        assert!(verify(&reference, &missing).unwrap_err().contains(OTHER));
        let mut changed = original.clone();
        changed.get_mut(OTHER).unwrap().0 = 4;
        assert!(verify(&reference, &changed).unwrap_err().contains(OTHER));
        receipt["files"].as_object_mut().unwrap().remove(OTHER);
        fs::write(&reference, receipt.to_string()).unwrap();
        assert!(verify(&reference, &original).unwrap_err().contains(OTHER));
        receipt["title"] = json!("OTHER");
        fs::write(&reference, receipt.to_string()).unwrap();
        assert!(verify(&reference, &original).is_err());
    }
    #[test]
    fn backup_reads_the_archived_bytes_and_rejects_an_incomplete_set() {
        let dir = tempfile::tempdir().unwrap();
        let input = dir.path().join("reference.zip");
        let original = files();
        for corrupt in [false, true] {
            let mut archive = ZipWriter::new(File::create(&input).unwrap());
            let mut manifest = serde_json::Map::new();
            for (name, data) in [(TARGET, b"one"), (OTHER, b"two")] {
                let path = format!("original-images/{name}");
                let options = SimpleFileOptions::default();
                archive.start_file(&path, options).unwrap();
                archive
                    .write_all(if corrupt && name == OTHER {
                        b"bad"
                    } else {
                        data
                    })
                    .unwrap();
                manifest.insert(path, json!(format!("{:x}", Sha256::digest(data))));
            }
            archive
                .start_file("backup.json", SimpleFileOptions::default())
                .unwrap();
            archive
                .write_all(
                    json!({"version":1,"title":TITLE,"files":manifest})
                        .to_string()
                        .as_bytes(),
                )
                .unwrap();
            archive.finish().unwrap();
            assert_eq!(verify(&input, &original).is_ok(), !corrupt);
            let mut partial = original.clone();
            partial.remove(OTHER);
            assert!(verify(&input, &partial).is_err());
        }
    }
}
