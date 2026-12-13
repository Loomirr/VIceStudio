//! Apply the normal Wardrobe edit to one confirmed, readable GarlicTransfer slot.
use super::{
    APPEARANCE, FLAG, KITS, LABEL, Owner, PLAYERS, RECORDS, Wardrobe, parse_record, presets,
};
use crate::{
    package::{Package, SlotInfo},
    save::Save,
};
use sha2::{Digest, Sha256};
use std::{ffi::OsString, path::Path};

struct Expected<'a> {
    slot: &'a str,
    second: i64,
    mission: &'a str,
    completion: u8,
}

impl Expected<'_> {
    fn check(&self, package: &Package) -> Result<(), String> {
        let [slot] = package.slots.as_slice() else {
            return Err("Open an individual readable slot ZIP from GarlicTransfer.".into());
        };
        if !package.is_zip()
            || package.is_synthetic()
            || slot.name != self.slot
            || slot.timestamp.map(|t| t.div_euclid(60)) != Some(self.second.div_euclid(60))
        {
            return Err("The source is a sample or its slot name, save minute or workspace format differs from the requested save.".into());
        }
        if !self.matches_mission(slot) {
            return Err(format!(
                "Mission metadata differs from the requested mission or percentage: {:?}",
                slot.mission
            ));
        }
        Ok(())
    }

    fn matches_mission(&self, slot: &SlotInfo) -> bool {
        let Some(title) = &slot.mission else {
            return false;
        };
        let title = title.to_lowercase();
        let mission = self.mission.to_lowercase();
        let Some(suffix) = title.trim().strip_prefix(mission.trim()) else {
            return false;
        };
        let percent = suffix.trim().trim_start_matches(['-', '–', '—']).trim();
        if percent.is_empty() {
            return suffix.trim().is_empty();
        }
        let percent = percent
            .strip_prefix('(')
            .and_then(|s| s.strip_suffix(')'))
            .unwrap_or(percent);
        percent
            .strip_suffix('%')
            .is_some_and(|n| n.trim().parse::<f64>() == Ok(f64::from(self.completion)))
    }
}

fn add_mascot(original: &Save) -> Result<(usize, Vec<u8>), String> {
    let wardrobe = Wardrobe::read(original, Owner::Jason)?;
    let slot = wardrobe
        .slots
        .iter()
        .filter(|s| s.key != wardrobe.active && s.record.empty())
        .min_by_key(|s| s.number)
        .ok_or("Jason has no available empty outfit slot.")?;
    let mascot = presets()
        .iter()
        .find(|p| p.id == "j-9dc7a0b3" && p.owner == Owner::Jason)
        .ok_or("The Jason Mascot preset is missing.")?;
    let mut staged = original.clone();
    wardrobe.apply(&mut staged, slot.key, &slot.record, &mascot.outfit)?;
    let bytes = staged.bytes();
    let reopened = Save::load(&bytes)?;
    if !original
        .section_bodies()
        .filter(|(id, _)| *id != APPEARANCE)
        .eq(reopened
            .section_bodies()
            .filter(|(id, _)| *id != APPEARANCE))
    {
        return Err("Another story section changed.".into());
    }
    let original_appearance = original.section_json(APPEARANCE)?;
    let mut confirmed = reopened.section_json(APPEARANCE)?;
    let path = format!(
        "{PLAYERS}/{}/{RECORDS}/{}",
        wardrobe.player_index, slot.index
    );
    let original_row = original_appearance
        .pointer(&path)
        .ok_or("Original outfit record missing.")?;
    let edited_row = confirmed
        .pointer_mut(&path)
        .ok_or("Edited outfit record missing.")?;
    if parse_record(edited_row)? != mascot.outfit {
        return Err(
            "The saved Mascot pieces, wear states, flag or label differ from the preset.".into(),
        );
    }
    // Restore only the three fields the writer may modify, then compare every JSON field.
    edited_row[KITS] = original_row[KITS].clone();
    edited_row[LABEL]["$data"] = original_row[LABEL]["$data"].clone();
    edited_row[FLAG] = original_row[FLAG].clone();
    if confirmed != original_appearance {
        return Err("An unrelated field changed in the appearance section.".into());
    }
    Ok((slot.number, bytes))
}

fn export(package: &Package, output: &Path, expected: &Expected<'_>) -> Result<String, String> {
    expected.check(package)?;
    if output.try_exists().map_err(|e| e.to_string())? {
        return Err("Choose a new output filename.".into());
    }
    let original = package.read_slot(0)?;
    let (number, edited) = add_mascot(&Save::load(&original)?)?;
    let parent = output
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    let temp = tempfile::tempdir_in(parent).map_err(|e| e.to_string())?;
    let stage = temp.path().join("checked.zip");
    package.export_selected_workspace(0, &edited, &stage)?;
    let copy = Package::open(&stage)?;
    expected.check(&copy)?;
    if !copy.is_return_workspace()?
        || copy.slots[0].mission != package.slots[0].mission
        || copy.slots[0].timestamp != package.slots[0].timestamp
        || copy.read_slot(0)? != edited
        || package.read_slot(0)? != original
    {
        return Err(
            "The staged ZIP failed the final source, metadata or payload comparison.".into(),
        );
    }
    tempfile::TempPath::try_from_path(stage)
        .map_err(|e| e.to_string())?
        .persist_noclobber(output)
        .map_err(|e| e.to_string())?;
    Ok(format!(
        "{} · {} · SFO Unix time {} · Jason outfit slot {number} · five Mascot pieces\nOriginal JSAV {:x}\nEdited JSAV   {:x}",
        expected.slot,
        copy.slots[0].mission.as_deref().unwrap_or(""),
        copy.slots[0].timestamp.unwrap_or_default(),
        Sha256::digest(&original),
        Sha256::digest(&edited)
    ))
}

pub(crate) fn run(args: Vec<OsString>) -> Result<String, String> {
    let [input, output, slot, second, mission, completion] = args.as_slice() else {
        return Err(
            "Usage: --mascot-copy INPUT.zip OUTPUT.zip SARC#### EXPECTED_UNIX_TIME MISSION PERCENT"
                .into(),
        );
    };
    let slot = slot
        .to_str()
        .filter(|s| {
            s.strip_prefix("SARC")
                .is_some_and(|v| v.len() == 4 && v.bytes().all(|b| b.is_ascii_digit()))
        })
        .ok_or("Expected a manual slot such as SARC0012.")?;
    let second = second
        .to_str()
        .and_then(|s| s.parse().ok())
        .ok_or("Invalid expected console timestamp.")?;
    let mission = mission
        .to_str()
        .filter(|s| !s.trim().is_empty())
        .ok_or("Expected a mission name.")?;
    let completion = completion
        .to_str()
        .and_then(|s| s.parse::<u8>().ok())
        .filter(|v| *v <= 100)
        .ok_or("Expected a completion percentage from 0 to 100.")?;
    let source = Package::open(Path::new(input))?;
    export(
        &source,
        Path::new(output),
        &Expected {
            slot,
            second,
            mission,
            completion,
        },
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        fs,
        io::{Cursor, Read, Write},
    };
    use zip::{ZipArchive, ZipWriter, write::SimpleFileOptions};

    const STORY: &[u8] = include_bytes!("../fixtures/wardrobe-story.jsav");
    const SET: &[u8] = include_bytes!("../fixtures/two-slot-outfits.zip");
    const TARGET: Expected<'static> = Expected {
        slot: "SARC0012",
        second: 1796609170,
        mission: "Caught Slipping",
        completion: 57,
    };

    fn workspace(path: &Path, when: i64, slot: &str) {
        // Small, distinct, generated story, leaving the bundled sample fingerprint intact.
        let mut save = Save::load(STORY).unwrap();
        let mut unlocks = save.section_bytes(0xdbf71c51).unwrap().to_vec();
        unlocks.extend_from_slice(b"\n");
        save.replace_section(0xdbf71c51, unlocks).unwrap();
        let mut fixture = ZipArchive::new(Cursor::new(SET)).unwrap();
        let mut sfo = Vec::new();
        fixture
            .by_name("slots/SARC0000/sce_sys/param.sfo")
            .unwrap()
            .read_to_end(&mut sfo)
            .unwrap();
        let at = sfo
            .windows(8)
            .position(|w| w == 1796609160_i64.to_le_bytes())
            .unwrap();
        sfo[at..at + 8].copy_from_slice(&when.to_le_bytes());
        let mut out = ZipWriter::new(fs::File::create(path).unwrap());
        for (member, data) in [
            (format!("workspace/{slot}"), save.bytes()),
            ("workspace/sce_sys/param.sfo".into(), sfo),
            (
                "workspace/sce_sys/icon0.png".into(),
                b"synthetic example thumbnail".to_vec(),
            ),
        ] {
            out.start_file(member, SimpleFileOptions::default())
                .unwrap();
            out.write_all(&data).unwrap();
        }
        out.finish().unwrap();
    }

    #[test]
    fn wrapped_input_exports_one_slot_and_refuses_wrong_minute_and_stale_original() {
        let tmp = tempfile::tempdir().unwrap();
        let input = tmp.path().join("test-input.zip");
        let output = tmp.path().join("test-edited.zip");
        workspace(&input, TARGET.second, "SARC0012");
        let original = fs::read(&input).unwrap();
        let package = Package::open(&input).unwrap();
        assert!(
            export(&package, &output, &TARGET)
                .unwrap()
                .contains("five Mascot pieces")
        );
        let output_bytes = fs::read(&output).unwrap();
        let actual = Package::open(&output).unwrap();
        assert!(actual.is_return_workspace().unwrap());
        assert_eq!(actual.slots[0].member, "SARC0012");
        assert!(export(&package, &output, &TARGET).is_err());
        assert_eq!(fs::read(&output).unwrap(), output_bytes);
        assert_eq!(fs::read(&input).unwrap(), original);
        let other = tmp.path().join("wrong-minute.zip");
        workspace(&input, TARGET.second + 63, "SARC0012");
        assert!(
            export(&package, &other, &TARGET)
                .unwrap_err()
                .contains("original file changed")
        );
        assert!(export(&Package::open(&input).unwrap(), &other, &TARGET).is_err());
        workspace(&input, TARGET.second, "SARC0002");
        assert!(export(&Package::open(&input).unwrap(), &other, &TARGET).is_err());
        assert!(!other.exists());
    }

    #[test]
    fn no_empty_outfit_leaves_story_intact_and_wrong_missions_are_rejected() {
        let mut save = Save::load(STORY).unwrap();
        let view = Wardrobe::read(&save, Owner::Jason).unwrap();
        for s in &view.slots {
            let name = format!(
                "{PLAYERS}/{}/{RECORDS}/{}/{LABEL}/$data",
                view.player_index, s.index
            );
            save.patch_section(APPEARANCE, &[(&name, serde_json::json!("0xcbe62f7c"))])
                .unwrap();
        }
        let before = save.bytes();
        assert!(
            add_mascot(&save)
                .unwrap_err()
                .contains("no available empty")
        );
        assert_eq!(before, save.bytes());
        let mut title = SlotInfo {
            member: "SARC0012".into(),
            name: "SARC0012".into(),
            mission: Some("Caught Slipping (58%)".into()),
            timestamp: Some(TARGET.second),
        };
        assert!(!TARGET.matches_mission(&title));
        title.mission = Some("Caught Slipping".into());
        assert!(TARGET.matches_mission(&title));
        title.mission = Some("Caught Slipping Away (57%)".into());
        assert!(!TARGET.matches_mission(&title));
    }
}
