//! Local outfit recipes. The reader also accepts the format used by earlier VIce builds.
use super::*;
use serde::{Deserialize, Serialize};
use std::fs::File;
use std::io::{Read, Write};
use std::path::Path;

const FORMAT: &str = "vice-studio-outfit";
const LEGACY_FORMAT: &str = "save-garage-outfit";
const MAX_BYTES: u64 = 64 * 1024;
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Document {
    format: String,
    version: u32,
    character: String,
    // The ten wardrobe positions use fixed keys shared by all story saves.
    // Never select a destination from this field.
    slot: String,
    label: String,
    #[serde(rename = "labelName", default, skip_serializing_if = "Option::is_none")]
    label_name: Option<String>,
    flag: u64,
    kits: Vec<[String; 2]>,
}

fn parse_id(s: &str) -> Result<u32, String> {
    let raw = s.strip_prefix("0x").unwrap_or(s);
    if raw.len() != 8 || !raw.bytes().all(|c| c.is_ascii_hexdigit()) {
        return Err("Invalid eight-digit outfit ID.".into());
    }
    u32::from_str_radix(raw, 16).map_err(|_| "Invalid outfit ID.".into())
}

fn read_json(raw: &[u8], who: Owner) -> Result<Outfit, String> {
    if raw.len() as u64 > MAX_BYTES {
        return Err("This outfit file exceeds 64 KiB.".into());
    }
    let doc: Document =
        serde_json::from_slice(raw).map_err(|_| "This file is not a recognized outfit recipe.")?;
    if !matches!(doc.format.as_str(), FORMAT | LEGACY_FORMAT) || doc.version != 1 {
        return Err("Unsupported outfit recipe format or version.".into());
    }
    if doc.character != who.name() {
        return Err("Switch to the recipe’s character before importing.".into());
    }
    if !OUTFIT_SLOTS.contains(&parse_id(&doc.slot)?)
        || doc.flag > 999
        || !(1..=60).contains(&doc.kits.len())
    {
        return Err("Invalid outfit slot, piece count or flags.".into());
    }
    let label = parse_id(&doc.label)?;
    if label == 0 {
        return Err("This recipe has no in-game outfit label.".into());
    }
    let mut ids = BTreeSet::new();
    let pieces = doc
        .kits
        .into_iter()
        .map(|[g, s]| {
            let garment = parse_id(&g)?;
            let state = parse_id(&s)?;
            if garment == 0 || !ids.insert(garment) {
                return Err("The recipe contains an empty or duplicate garment.".to_string());
            }
            Ok(Piece { garment, state })
        })
        .collect::<Result<_, _>>()?;
    Ok(Outfit {
        pieces,
        label,
        flag: doc.flag,
    })
}

pub(super) fn encode(
    save: &Save,
    view: &Wardrobe,
    target: u32,
    original: &Outfit,
    edit: &Outfit,
    grants: &BTreeSet<u32>,
) -> Result<Vec<u8>, String> {
    let row = view
        .slots
        .iter()
        .find(|s| s.key == target && &s.record == original)
        .ok_or("Reopen the source outfit slot.")?;
    if &row.record != edit {
        let mut scratch = save.clone();
        Wardrobe::apply_composition(&mut scratch, view.owner, target, original, edit, grants)?;
    }
    let doc = Document {
        format: FORMAT.into(),
        version: 1,
        character: view.owner.name().into(),
        slot: format!("{target:08x}"),
        label: format!("{:08x}", edit.label),
        label_name: Some(super::ui::outfit_name(edit.label)),
        flag: edit.flag,
        kits: edit
            .pieces
            .iter()
            .map(|p| [format!("{:08x}", p.garment), format!("{:08x}", p.state)])
            .collect(),
    };
    let mut raw = serde_json::to_vec_pretty(&doc).map_err(|e| e.to_string())?;
    raw.push(b'\n');
    if read_json(&raw, view.owner)? != *edit {
        return Err("Outfit recipe failed its export check.".into());
    }
    Ok(raw)
}

pub(super) fn preview(
    save: &Save,
    view: &Wardrobe,
    target: u32,
    original: &Outfit,
    raw: &[u8],
) -> Result<(Outfit, BTreeSet<u32>), String> {
    let edit = read_json(raw, view.owner)?;
    let exact = view.preset_for(&edit).is_some()
        || view.slots.iter().any(|s| s.record == edit)
        || view.active_has_plain_kits
            && view
                .active_record
                .as_ref()
                .is_some_and(|(_, r)| r.pieces == edit.pieces);
    let grants = edit
        .pieces
        .iter()
        .filter_map(|p| {
            (!exact
                && !view.owned.contains_key(&p.garment)
                && clothing::catalogue()
                    .get(&p.garment)
                    .is_some_and(|g| g.ordinary && g.fits(view.owner)))
            .then_some(p.garment)
        })
        .collect();
    let mut scratch = save.clone();
    Wardrobe::apply_composition(&mut scratch, view.owner, target, original, &edit, &grants)?;
    Ok((edit, grants))
}

pub(super) fn read_file(path: &Path) -> Result<Vec<u8>, String> {
    let f = File::open(path).map_err(|e| e.to_string())?;
    if !f.metadata().map_err(|e| e.to_string())?.is_file() {
        return Err("Choose a regular outfit JSON file.".into());
    }
    let mut raw = Vec::new();
    f.take(MAX_BYTES + 1)
        .read_to_end(&mut raw)
        .map_err(|e| e.to_string())?;
    if raw.len() as u64 > MAX_BYTES {
        return Err("This outfit file exceeds 64 KiB.".into());
    }
    Ok(raw)
}

pub(super) fn write_new(path: &Path, raw: &[u8]) -> Result<(), String> {
    if !path
        .extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("json"))
    {
        return Err("Choose a new filename ending in .json.".into());
    }
    let dir = path.parent().ok_or("Choose an outfit file destination.")?;
    let mut tmp = tempfile::NamedTempFile::new_in(dir).map_err(|e| e.to_string())?;
    tmp.write_all(raw)
        .and_then(|()| tmp.as_file().sync_all())
        .map_err(|e| e.to_string())?;
    tmp.persist_noclobber(path).map_err(|e| {
        if e.error.kind() == std::io::ErrorKind::AlreadyExists {
            "That file already exists. Choose a new outfit filename.".into()
        } else {
            e.error.to_string()
        }
    })?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    const FIXTURE: &[u8] = include_bytes!("../fixtures/wardrobe-story.jsav");
    const EXISTING: u32 = 0xe251a9c6;
    const EMPTY: u32 = 0x563e915a;
    const EXTRA: u32 = 0x03ca8ee1;
    // The object shape and values of outfiteditor.export for the original fixture outfit.
    const GARAGE_JSON:&[u8]=br#"{"format":"save-garage-outfit","version":1,"character":"lucia","slot":"e251a9c6","label":"cbe62f7c","labelName":"Outfit","flag":0,"kits":[["49b92d9f","44e21c90"],["ae5dbc02","44e21c90"]]}"#;

    #[test]
    fn native_export_and_legacy_import_preserve_the_selected_target() {
        let mut save = Save::load(FIXTURE).unwrap();
        let view = Wardrobe::read(&save, Owner::Lucia).unwrap();
        let source = &view
            .slots
            .iter()
            .find(|s| s.key == EXISTING)
            .unwrap()
            .record;
        let target = &view.slots.iter().find(|s| s.key == EMPTY).unwrap().record;
        let raw = encode(&save, &view, EXISTING, source, source, &BTreeSet::new()).unwrap();
        let exported: Value = serde_json::from_slice(&raw).unwrap();
        let mut expected: Value = serde_json::from_slice(GARAGE_JSON).unwrap();
        expected["format"] = json!(FORMAT);
        assert_eq!(exported, expected);
        let (draft, grants) = preview(&save, &view, EMPTY, target, GARAGE_JSON).unwrap();
        assert_eq!(save.bytes(), FIXTURE);
        assert_eq!(&draft, source);
        assert!(grants.is_empty());
        Wardrobe::apply_composition(&mut save, Owner::Lucia, EMPTY, target, &draft, &grants)
            .unwrap();
        let verified = Wardrobe::read(&save, Owner::Lucia).unwrap();
        for (a, b) in view.slots.iter().zip(&verified.slots) {
            assert_eq!(if a.key == EMPTY { source } else { &a.record }, &b.record);
        }
    }

    #[test]
    fn missing_ordinary_piece_is_previewed_as_a_grant_and_wrong_character_is_refused() {
        let save = Save::load(FIXTURE).unwrap();
        let view = Wardrobe::read(&save, Owner::Lucia).unwrap();
        let source = &view
            .slots
            .iter()
            .find(|s| s.key == EXISTING)
            .unwrap()
            .record;
        let target = &view.slots.iter().find(|s| s.key == EMPTY).unwrap().record;
        let mut edit = source.clone();
        view.stage_piece(&mut edit, EXTRA).unwrap();
        let grants = BTreeSet::from([EXTRA]);
        let bytes = encode(&save, &view, EXISTING, source, &edit, &grants).unwrap();
        assert_eq!(
            preview(&save, &view, EMPTY, target, &bytes).unwrap(),
            (edit, grants)
        );
        let mut corrupt: Value = serde_json::from_slice(&bytes).unwrap();
        corrupt["kits"][0][1] = json!("ffffffff");
        assert!(
            preview(
                &save,
                &view,
                EMPTY,
                target,
                &serde_json::to_vec(&corrupt).unwrap()
            )
            .is_err()
        );
        let jason = Wardrobe::read(&save, Owner::Jason).unwrap();
        assert!(
            preview(
                &save,
                &jason,
                EMPTY,
                &jason.slots.iter().find(|s| s.key == EMPTY).unwrap().record,
                &bytes
            )
            .is_err()
        );
        assert_eq!(save.bytes(), FIXTURE);
    }

    #[test]
    fn recipe_size_version_shape_and_existing_files_are_protected() {
        let file: Value = serde_json::from_slice(GARAGE_JSON).unwrap();
        for (name, value) in [
            ("version", json!(2)),
            ("character", json!("jason")),
            ("slot", json!("deadcafe")),
            ("flag", json!(1000)),
            ("kits", json!([["junk", "44e21c90"]])),
            ("kits", json!(vec![["00000001", "44e21c90"]; 61])),
            ("savePath", json!("private")),
        ] {
            let mut bad = file.clone();
            bad[name] = value;
            assert!(read_json(&serde_json::to_vec(&bad).unwrap(), Owner::Lucia).is_err());
        }
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("look.json");
        write_new(&path, GARAGE_JSON).unwrap();
        assert!(write_new(&path, b"another recipe").is_err());
        assert_eq!(read_file(&path).unwrap(), GARAGE_JSON);
        assert!(write_new(&dir.path().join("story.sav"), GARAGE_JSON).is_err());
        let big = dir.path().join("too-big.json");
        std::fs::write(&big, vec![0; MAX_BYTES as usize + 1]).unwrap();
        assert!(read_file(&big).is_err());
    }
}
