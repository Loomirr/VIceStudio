//! Converts a verified cloud download into local story pairs and stages edited pairs for send.
use crate::xbox_asav::xbox_slot;
use serde_json::Value;
use std::{collections::BTreeMap, fs, path::{Path, PathBuf}};

type Result<T> = std::result::Result<T, Box<dyn std::error::Error + Send + Sync>>;

fn entries(batch: &Path) -> Result<Vec<(String, PathBuf, PathBuf)>> {
    let ws: Value = serde_json::from_slice(&fs::read(batch.join("workspace.json"))?)?;
    if ws["schema"] != 1 { return Err("Unsupported Xbox cloud workspace.".into()); }
    let mut found = BTreeMap::new();
    for container in ws["containers"].as_array().ok_or("Invalid Xbox cloud workspace.")? {
        let name = container["name"].as_str().ok_or("Invalid cloud container name.")?;
        if !name.to_ascii_lowercase().ends_with(",savedgame") { continue; }
        let mut data = None;
        let mut header = None;
        for file in container["files"].as_array().ok_or("Invalid cloud file list.")? {
            let label = file["name"].as_str().ok_or("Invalid cloud file name.")?;
            let rel = file["path"].as_str().ok_or("Invalid cloud file path.")?;
            let path = batch.join(rel);
            if Path::new(rel).is_absolute() || Path::new(rel).components().any(|c| !matches!(c, std::path::Component::Normal(_))) || !path.is_file() {
                return Err("An Xbox cloud file path is invalid.".into());
            }
            match label {
                "Save Game Data" => data = Some(path),
                "Save Game Header" => header = Some(path),
                _ => {}
            }
        }
        if let (Some(data), Some(header)) = (data, header) {
            let slot = xbox_slot(&fs::read(&data)?, &fs::read(&header)?).map_err(|e| e.to_string())?;
            if found.insert(slot.name, (data, header)).is_some() {
                return Err("The Xbox cloud download has a repeated story slot.".into());
            }
        }
    }
    if found.is_empty() { return Err("No Xbox story slots found in this cloud download.".into()); }
    Ok(found.into_iter().map(|(name,(data,header))| (name,data,header)).collect())
}

pub(crate) fn localize(batch: &Path) -> Result<PathBuf> {
    let pairs = entries(batch)?;
    let root = batch.join("vice-local-story");
    fs::create_dir(&root)?;
    for (name, data, header) in pairs {
        let dir = root.join(name);
        fs::create_dir(&dir)?;
        fs::copy(data, dir.join("Save Game Data"))?;
        fs::copy(header, dir.join("Save Game Header"))?;
    }
    Ok(root)
}

pub(crate) fn stage(batch: &Path, edited: &Path, dest: &Path) -> Result<PathBuf> {
    let pairs = entries(batch)?;
    let mut changed = 0;
    fs::create_dir(dest)?;
    for item in walkdir(batch)? {
        let rel = item.strip_prefix(batch)?;
        if rel.components().next().is_some_and(|c| c.as_os_str() == "vice-local-story") { continue; }
        let out = dest.join(rel);
        if item.is_dir() { fs::create_dir_all(out)?; }
        else { if let Some(parent)=out.parent(){fs::create_dir_all(parent)?;} fs::copy(item,out)?; }
    }
    let staged = entries(dest)?;
    for ((name, original_data, original_header), (_, target_data, target_header)) in pairs.into_iter().zip(staged) {
        let source = edited.join(&name);
        if !source.is_dir() { continue; }
        let data = fs::read(source.join("Save Game Data"))?;
        let header = fs::read(source.join("Save Game Header"))?;
        let slot = xbox_slot(&data, &header).map_err(|e| e.to_string())?;
        if slot.name != name { return Err("An edited slot changed its identity.".into()); }
        if data != fs::read(original_data)? || header != fs::read(original_header)? {
            fs::write(target_data, data)?;
            fs::write(target_header, header)?;
            changed += 1;
        }
    }
    if changed == 0 { return Err("No edited Xbox story slot differs from the download.".into()); }
    Ok(dest.to_owned())
}

fn walkdir(root: &Path) -> Result<Vec<PathBuf>> {
    let mut out = Vec::new();
    let mut todo = vec![root.to_owned()];
    while let Some(dir) = todo.pop() {
        for item in fs::read_dir(dir)? {
            let item=item?;
            let path=item.path();
            if item.file_type()?.is_symlink(){return Err("Cloud workspace contains a link.".into());}
            if item.file_type()?.is_dir(){todo.push(path.clone());}
            out.push(path);
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::xbox_asav::{codec::tests::{sample_container, sample_parameters}, xbox_sidecar_for_test};
    use serde_json::json;

    #[test]
    fn cloud_download_to_editor_and_staged_send() {
        let temp = tempfile::tempdir().unwrap();
        let batch = temp.path().join("download");
        let files = batch.join("editable/slot");
        fs::create_dir_all(&files).unwrap();
        let original = sample_container(&sample_parameters(), 2, 3, include_bytes!("../fixtures/world-story.jsav"));
        let header = xbox_sidecar_for_test(&original);
        fs::write(files.join("data"), &original).unwrap();
        fs::write(files.join("header"), &header).unwrap();
        fs::write(batch.join("workspace.json"), serde_json::to_vec(&json!({
            "schema":1,"containers":[{"name":"slot,savedGame","files":[
                {"name":"Save Game Data","path":"editable/slot/data"},
                {"name":"Save Game Header","path":"editable/slot/header"}]}]
        })).unwrap()).unwrap();
        let local = localize(&batch).unwrap();
        assert_eq!(fs::read(local.join("SARC0003/Save Game Data")).unwrap(), original);
        let edited = temp.path().join("edited");
        fs::create_dir(&edited).unwrap();
        fs::create_dir(edited.join("SARC0003")).unwrap();
        let changed = sample_container(&sample_parameters(), 2, 3, include_bytes!("../fixtures/garage-story.jsav"));
        fs::write(edited.join("SARC0003/Save Game Data"), &changed).unwrap();
        fs::write(edited.join("SARC0003/Save Game Header"), xbox_sidecar_for_test(&changed)).unwrap();
        let staged = stage(&batch, &edited, &temp.path().join("staged")).unwrap();
        assert_eq!(fs::read(staged.join("editable/slot/data")).unwrap(), changed);
        assert_eq!(fs::read(batch.join("editable/slot/data")).unwrap(), original);
    }
}
