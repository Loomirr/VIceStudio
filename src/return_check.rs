//! Compare a title's protected files in two local GarlicTransfer libraries.
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeMap,
    fs::{self, File},
    io::{Read, Seek},
    path::{Path, PathBuf},
};

pub(super) fn slot_image(slot: &str) -> Result<String, String> {
    if slot == "memory.dat" {
        return Ok("sdimg_sce_sdmemory".into());
    }
    let digits = slot
        .strip_prefix("SARC")
        .ok_or("Enter a story slot such as SARC0012.")?;
    if digits.len() != 4 || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return Err("Use the four digits printed next to the selected story slot.".into());
    }
    Ok(format!("sdimg_SAVEDATA{slot}"))
}

fn title_folder(root: &Path, image: &str) -> Result<PathBuf, String> {
    let mut found = None;
    for account in fs::read_dir(root.join("Saves"))
        .map_err(|_| "Choose an original save storage folder containing Saves.")?
    {
        let account = account.map_err(|e| e.to_string())?;
        if !account.file_type().map_err(|e| e.to_string())?.is_dir() {
            continue;
        }
        let folder = PathBuf::from("Saves")
            .join(account.file_name())
            .join("PPSA01547");
        if root.join(&folder).join(image).is_file() && found.replace(folder).is_some() {
            return Err("Several accounts contain this slot. Choose an original library with one matching account.".into());
        }
    }
    found.ok_or_else(|| "The selected original library does not contain this GTA VI slot.".into())
}

pub(super) type Fingerprints = BTreeMap<String, (u64, [u8; 32])>;

pub(super) fn fingerprints(dir: &Path) -> Result<Fingerprints, String> {
    let mut hashes = BTreeMap::new();
    for entry in
        fs::read_dir(dir).map_err(|_| "The matching account and title folder is missing.")?
    {
        let entry = entry.map_err(|e| e.to_string())?;
        let name = entry
            .file_name()
            .into_string()
            .map_err(|_| "Invalid protected filename.")?;
        if !entry.file_type().map_err(|e| e.to_string())?.is_file() || !name.starts_with("sdimg_") {
            return Err(format!(
                "Unexpected entry in the protected title folder: {name}"
            ));
        }
        let mut file = File::open(entry.path()).map_err(|e| e.to_string())?;
        let mut header = [0; 4];
        file.read_exact(&mut header)
            .map_err(|_| format!("{name} is incomplete."))?;
        if header == *b"JSAV" || header.starts_with(b"PK") {
            return Err(format!("{name} contains a readable story file or ZIP."));
        }
        file.rewind().map_err(|e| e.to_string())?;
        let mut hash = Sha256::new();
        let bytes = std::io::copy(&mut file, &mut hash).map_err(|e| e.to_string())?;
        hashes.insert(name, (bytes, hash.finalize().into()));
    }
    Ok(hashes)
}

pub fn compare(original: &Path, staged: &Path, slot: &str) -> Result<String, String> {
    let image = slot_image(slot)?;
    let relative = title_folder(original, &image)?;
    let before = fingerprints(&original.join(&relative))?;
    let after = fingerprints(&staged.join(&relative))?;
    if let Some(name) = before.keys().find(|k| !after.contains_key(*k)) {
        return Err(format!("Missing from the return library: {name}."));
    }
    if let Some(name) = after.keys().find(|k| !before.contains_key(*k)) {
        return Err(format!("Unexpected file in the return library: {name}."));
    }
    if let Some((name, _)) = before
        .iter()
        .find(|(k, v)| *k != &image && after.get(*k) != Some(*v))
    {
        return Err(format!("Another save file changed: {name}."));
    }
    let old = before
        .get(&image)
        .ok_or("The original slot disappeared during the check.")?;
    let new = after.get(&image).ok_or("The staged slot is missing.")?;
    if old.0 != new.0 {
        return Err(format!(
            "{slot} has a different protected image size. Review it before transfer."
        ));
    }
    if old == new {
        return Err(format!("{slot} is still identical to the original."));
    }
    Ok(format!(
        "{slot} is the only changed image. All {} companion files match by SHA-256. Verified locally; console loading still needs a test.",
        before.len() - 1
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_the_requested_slot_may_differ() {
        let dir = tempfile::tempdir().unwrap();
        let a = dir.path().join("original");
        let b = dir.path().join("staged");
        let title = Path::new("Saves/user/PPSA01547");
        for root in [&a, &b] {
            let d = root.join(title);
            fs::create_dir_all(&d).unwrap();
            fs::write(d.join(slot_image("SARC0002").unwrap()), b"siblingA").unwrap();
            fs::write(d.join(slot_image("SARC0012").unwrap()), b"testOrig").unwrap();
        }
        assert!(compare(&a, &b, "SARC0012").is_err());
        let target = b.join(title).join(slot_image("SARC0012").unwrap());
        fs::write(&target, b"testEdit").unwrap();
        assert!(compare(&a, &b, "SARC0012").is_ok());
        let sibling = b.join(title).join(slot_image("SARC0002").unwrap());
        fs::write(&sibling, b"changed!").unwrap();
        assert!(
            compare(&a, &b, "SARC0012")
                .unwrap_err()
                .contains("Another save")
        );
        fs::remove_file(sibling).unwrap();
        assert!(compare(&a, &b, "SARC0012").unwrap_err().contains("Missing"));
        assert!(compare(&a, &b, "../SARC0012").is_err());
    }
}
