//! Local files only. Save Garage's editable schema 1 (4232e85, workspaces.py).
//! No account session, sign-in, cloud requests or changes to original atoms.
use super::*;

#[derive(Deserialize)]
struct Workspace {
    schema: u32,
    backup_sha256: String,
    target: Value,
    containers: Vec<Container>,
}
#[derive(Deserialize)]
struct Container {
    name: String,
    files: Vec<EditFile>,
}
#[derive(Deserialize)]
struct EditFile {
    name: String,
    path: String,
}

struct Update {
    path: String,
    before: Vec<u8>,
    after: Vec<u8>,
}

fn replace(root: &Path, path: &str, expected: &[u8], bytes: &[u8]) -> Result<()> {
    let dest = root.join(path);
    let mut temp =
        tempfile::NamedTempFile::new_in(dest.parent().ok_or("Missing edit directory.")?)?;
    temp.write_all(bytes)?;
    temp.as_file().sync_all()?;
    if read_limited(&mut original_file(root, path)?, MAX_FILE)? != expected {
        return Err("An editable file changed during staging. Check pending changes.".into());
    }
    temp.persist(dest)?;
    Ok(())
}

fn commit(root: &Path, updates: &[Update]) -> Result<()> {
    let mut done = 0;
    let result = (|| -> Result<()> {
        for u in updates {
            replace(root, &u.path, &u.before, &u.after)?;
            done += 1;
        }
        for u in updates {
            if read_limited(&mut original_file(root, &u.path)?, MAX_FILE)? != u.after {
                return Err("Staged file did not pass read-back.".into());
            }
        }
        Ok(())
    })();
    if result.is_err() {
        let mut incomplete = false;
        for u in updates[..done].iter().rev() {
            incomplete |= replace(root, &u.path, &u.after, &u.before).is_err();
        }
        if incomplete {
            return Err(
                "Staging interrupted. Do not send. Re-download in Save Garage before retrying."
                    .into(),
            );
        }
    }
    result
}

pub(crate) fn stage(
    base: &Download,
    edited: &Download,
    chosen: &BTreeSet<String>,
) -> Result<Vec<String>> {
    if !base.summary.indexed || chosen.is_empty() {
        return Err("Select slots from an original Xbox download.".into());
    }
    base.recheck()?;
    edited.recheck()?;
    let root = &base.root;
    let read = |path: &str| -> Result<Vec<u8>> {
        Ok(read_limited(&mut original_file(root, path)?, MAX_INDEX)?)
    };
    let bytes = read("backup.json")?;
    let backup: OriginalIndex = serde_json::from_slice(&bytes)?;
    let workspace_bytes = read("workspace.json")?;
    let workspace: Workspace = serde_json::from_slice(&workspace_bytes)?;
    if workspace.schema != 1
        || workspace.target != backup.target
        || workspace.backup_sha256 != fingerprint(&mut bytes.as_slice(), bytes.len() as u64)?.sha256
        || workspace.containers.len() != backup.containers.len()
    {
        return Err("The editable folder does not belong to this download.".into());
    }
    let mut paths = BTreeSet::new();
    let mut found = BTreeSet::new();
    let mut changed = Vec::new();
    let mut updates = Vec::new();
    for (i, (container, raw)) in workspace
        .containers
        .iter()
        .zip(&backup.containers)
        .enumerate()
    {
        if container.name != raw.container.name || container.files.len() != raw.atoms.len() {
            return Err("The editable container list differs from the download.".into());
        }
        let story = raw
            .atoms
            .iter()
            .find(|a| a.name == DATA)
            .and_then(|atom| base.manifest.slots.iter().position(|p| p.data == atom.path))
            .map(|index| &base.summary.slots[index].name);
        let pair = if let Some(id) = story.filter(|id| chosen.contains(*id)) {
            let k = edited
                .summary
                .slots
                .iter()
                .position(|s| &s.name == id)
                .ok_or("Missing edited slot.")?;
            if !base.summary.slots.contains(&edited.summary.slots[k]) {
                return Err("Slot details changed. Check the source download.".into());
            }
            found.insert(id.clone());
            Some(edited.read_pair(k)?)
        } else {
            None
        };
        let mut dirty = false;
        for (j, (f, a)) in container.files.iter().zip(&raw.atoms).enumerate() {
            let parts: Vec<_> = f.path.split('/').collect();
            if f.name != a.name
                || parts.len() != 3
                || parts[0] != "editable"
                || !parts[1].starts_with(&format!("{i:04}-"))
                || !parts[2].starts_with(&format!("{j:04}-"))
                || parts
                    .iter()
                    .any(|s| s.contains(['\\', ':', '\0']) || s.ends_with(['.', ' ']))
                || !paths.insert(f.path.to_lowercase())
            {
                return Err("Unexpected editable path or file mapping.".into());
            }
            if source_fingerprint(root, &f.path)? != a.fingerprint {
                return Err("Pending edits already exist in Save Garage. Finish them or start a fresh download.".into());
            }
            let Some((data, head)) = &pair else { continue };
            let after = match f.name.as_str() {
                DATA => data,
                HEADER => head,
                _ => continue,
            };
            if parts[2] != format!("{j:04}-{}", f.name) {
                return Err("Unexpected story filename.".into());
            }
            let before = read_limited(&mut original_file(root, &a.path)?, MAX_FILE)?;
            if &before != after {
                dirty = true;
                updates.push(Update {
                    path: f.path.clone(),
                    before,
                    after: after.clone(),
                });
            }
        }
        if dirty {
            changed.push(story.ok_or("Unidentified Xbox story slot.")?.clone());
        }
    }
    if &found != chosen || updates.is_empty() {
        return Err("Select at least one changed story slot from this download.".into());
    }
    base.recheck()?;
    edited.recheck()?;
    if read("workspace.json")? != workspace_bytes {
        return Err("Workspace changed. Reopen the download.".into());
    }
    commit(root, &updates)?;
    Ok(changed)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::xbox_asav::fixture_with_payload;
    use serde_json::json;
    fn put(dir: &Path, file: &str, bytes: &[u8]) {
        let path = dir.join(file);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, bytes).unwrap();
    }
    #[test]
    fn batch_checks_originals_and_only_stages_chosen_pairs() {
        for all in [false, true] {
            let base = tempfile::tempdir().unwrap();
            let root = base.path();
            let other = tempfile::tempdir().unwrap();
            let target = json!({"xuid":"12345","title_id":2035456122u64,"scid":"00000000-0000-0000-0000-00007952987a"});
            let mut files = BTreeMap::new();
            let mut containers = vec![];
            let mut mapped = vec![];
            let mut put_raw = |name: &str, data: &[u8]| {
                put(root, name, data);
                let fp = source_fingerprint(root, name).unwrap();
                files.insert(name.to_owned(), fp.clone());
                fp
            };
            put_raw("title_metadata.json", &serde_json::to_vec(&target).unwrap());
            put_raw("container-index.json", b"[]");
            for (i, n) in [1, 15].into_iter().enumerate() {
                let slot = format!("SARC{n:04}");
                let manifest = format!("containers/{i:04}/manifest.raw.json");
                put_raw(&manifest, b"{}");
                let (data, head) = fixture_with_payload(n, 1);
                let (d, h) = fixture_with_payload(n, 2);
                put(other.path(), &format!("{slot}/{DATA}"), &d);
                put(other.path(), &format!("{slot}/{HEADER}"), &h);
                let mut atoms = vec![];
                let mut edits = vec![];
                for (j, (name, value)) in [(DATA, data.as_slice()), (HEADER, head.as_slice())]
                    .into_iter()
                    .enumerate()
                {
                    let path = format!("containers/{i:04}/atoms/{j:04}.bin");
                    let fp = put_raw(&path, value);
                    atoms.push(json!({"name":name,"path":path,"size":fp.size,"sha256":fp.sha256}));
                    let relative = format!("editable/{i:04}-{slot}/{j:04}-{name}");
                    put(root, &relative, value);
                    edits.push(json!({"name":name,"path":relative}));
                }
                let cloud = if all {
                    format!("opaque-{i},savedGame")
                } else {
                    format!("{slot},savedGame")
                };
                containers.push(
                    json!({"container":{"fileName":cloud},"manifest_path":manifest,"atoms":atoms}),
                );
                mapped.push(json!({"name":cloud,"files":edits}));
            }
            put(root,"backup.json",&serde_json::to_vec(&json!({"schema":1,"complete":true,"target":target,"files":files,"containers":containers})).unwrap());
            let stamp = source_fingerprint(root, "backup.json").unwrap().sha256;
            let mut workspace =
                json!({"schema":1,"backup_sha256":stamp,"target":target,"containers":mapped});
            let original = Download::open(root.into()).unwrap();
            let edited = Download::open(other.path().into()).unwrap();
            let mut chosen = BTreeSet::from(["SARC0001".into()]);
            if all {
                chosen.insert("SARC0015".into());
            }
            let first = "editable/0000-SARC0001/0000-Save Game Data";
            let second = "editable/0001-SARC0015/0000-Save Game Data";
            let intact = fs::read(root.join(second)).unwrap();
            workspace["containers"][0]["files"][0]["path"] = json!("editable/../backup.json");
            put(
                root,
                "workspace.json",
                &serde_json::to_vec(&workspace).unwrap(),
            );
            assert!(stage(&original, &edited, &chosen).is_err());
            workspace["containers"][0]["files"][0]["path"] = json!(first);
            put(
                root,
                "workspace.json",
                &serde_json::to_vec(&workspace).unwrap(),
            );
            put(root, second, b"pending");
            assert!(stage(&original, &edited, &chosen).is_err());
            assert_eq!(
                fs::read(root.join(first)).unwrap(),
                fixture_with_payload(1, 1).0
            );
            put(root, second, &intact);
            assert_eq!(
                stage(&original, &edited, &chosen).unwrap().len(),
                chosen.len()
            );
            assert_eq!(
                fs::read(root.join(first)).unwrap(),
                fixture_with_payload(1, 2).0
            );
            assert_eq!(
                fs::read(root.join(second)).unwrap(),
                if all {
                    fixture_with_payload(15, 2).0
                } else {
                    intact
                }
            );
            assert!(stage(&original, &edited, &chosen).is_err());
            original.recheck().unwrap();
        }
    }
}
