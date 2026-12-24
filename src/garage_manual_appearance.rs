use super::*;

pub(in crate::garage) struct LocalAppearance {
    pub(in crate::garage) model: u32,
    pub(in crate::garage) title: String,
    pub(in crate::garage) words: Vec<u32>,
    pub(in crate::garage) key: [u8; 32],
}

impl LocalAppearance {
    pub(in crate::garage) fn read(model: u32, title: String, words: Vec<u32>) -> Self {
        use sha2::{Digest, Sha256};
        let mut fingerprint = Sha256::new();
        fingerprint.update(model.to_le_bytes());
        fingerprint.update((title.len() as u32).to_le_bytes());
        fingerprint.update(title.as_bytes());
        for word in &words {
            fingerprint.update(word.to_le_bytes());
        }
        Self { model, title, words, key: fingerprint.finalize().into() }
    }
}

impl DraftLibrary {
    fn appearance(&self) -> Vec<LocalAppearance> {
        self.drafts.values().filter_map(|draft| {
            let verified = draft.inspect().ok()?;
            Some(LocalAppearance::read(verified.model, verified.recipe.title, verified.recipe.parts))
        }).collect()
    }
}

pub(in crate::garage) fn local_appearance() -> Result<Vec<LocalAppearance>, String> {
    Ok(DraftLibrary::read(&settings_path()?)?.appearance())
}



#[cfg(test)]
#[cfg(feature = "private-comparison-tests")]
#[test]
fn three_retired_emergency_appearances_reload_from_real_local_donor_drafts() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("appearance-controls.json");
    for (model, title) in [
        (0x36F2D2CF, "Police '19 Buffalo"),
        (0x57A536C6, "Police Lowline"),
        (0x1044926F, "Police Tempesta"),
    ] {
        assert!(!glass_sources().any(|(owner, name, _)| owner == model && name == title));
        let mut save = bridge_donor_fixture();
        let guid = park_bridge_donor(&mut save, model, title).unwrap();
        let (_, cars) = garage(&save).unwrap();
        let car = cars.iter().find(|car| car.guid == guid).unwrap();
        let before = save.bytes();
        let draft = donor::import(&save, car, title).unwrap();
        DraftLibrary::store_new(&path, &draft).unwrap();
        let library = DraftLibrary::read(&path).unwrap();
        let rows = library.appearance();
        let actual = rows.iter().find(|row| row.model == model && row.title == title).unwrap();
        let expected = LocalAppearance::read(model, title.to_owned(), car.record.words());
        assert_eq!(actual.words, expected.words);
        assert_eq!(actual.key, expected.key);
        assert_eq!(save.bytes(), before);
    }
    assert_eq!(DraftLibrary::read(&path).unwrap().appearance().len(), 3);
}
