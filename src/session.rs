use crate::{package::Package, save::Save};
use std::{
    collections::VecDeque,
    fs,
    path::{Path, PathBuf},
};
use tempfile::TempDir;

pub struct Source {
    pub package: Package,
    pub name: String,
    pub sample: bool,
    #[cfg(windows)]
    pub xbox: Option<crate::xbox_conversion::ReturnSlot>,
    _temp: Option<TempDir>,
}

impl Source {
    pub fn visible_name(&self) -> &str {
        // Only the built-in examples have application-controlled titles.
        if self._temp.is_some() { &self.name } else { crate::privacy::label(&self.name, "Story save") }
    }

    pub fn open(path: &Path) -> Result<Self, String> {
        let package = Package::open(path)?;
        Ok(Self {
            sample: package.is_synthetic(),
            package,
            name: path
                .file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .into_owned(),
            #[cfg(windows)]
            xbox: None,
            _temp: None,
        })
    }
    #[cfg(windows)]
    pub fn xbox(slot: crate::xbox_conversion::ReturnSlot) -> Result<Self, String> {
        let story = slot.decode().map_err(|e| e.to_string())?;
        let temp = tempfile::tempdir().map_err(|e| e.to_string())?;
        let path = temp.path().join(&story.slot.name);
        fs::write(&path, &story.story).map_err(|e| e.to_string())?;
        let mut source = Self::open(&path)?;
        source.name = format!("Xbox · {}", story.slot.name);
        source.package.slots[0].mission = Some(story.slot.mission);
        source.package.slots[0].timestamp = story.slot.when.try_into().ok();
        source.xbox = Some(slot);
        source._temp = Some(temp);
        Ok(source)
    }

    pub fn sample(name: &str, data: &[u8]) -> Result<Self, String> {
        let temp = tempfile::tempdir().map_err(|e| e.to_string())?;
        let ext = if data.starts_with(b"PK") {
            "zip"
        } else {
            "jsav"
        };
        let path = temp.path().join(format!("{name}.{ext}"));
        fs::write(&path, data).map_err(|e| e.to_string())?;
        Ok(Self {
            package: Package::open(&path)?,
            name: name.to_owned(),
            sample: true,
            #[cfg(windows)]
            xbox: None,
            _temp: Some(temp),
        })
    }
}

pub struct Draft {
    pub slot: usize,
    pub save: Save,
    pub(crate) original: Vec<u8>,
    current: Vec<u8>,
    undo: VecDeque<Step>,
    /// Edits made before the oldest one that can still be undone.
    dropped: usize,
    pub needs_export: bool,
}

/// The save as it was before one edit, and what that edit was.
struct Step {
    before: Vec<u8>,
    place: &'static str,
    what: String,
}

impl Draft {
    pub fn load(source: &Source, slot: usize) -> Result<Self, String> {
        let data = source.package.read_slot(slot)?;
        Ok(Self {
            slot,
            save: Save::load(&data)?,
            original: data.clone(),
            current: data,
            undo: VecDeque::new(),
            dropped: 0,
            needs_export: false,
        })
    }
    pub fn changed(&mut self) {
        self.changed_as("", String::new());
    }
    /// Record the edit just made to `save`, with a name for the list of changes.
    pub fn changed_as(&mut self, place: &'static str, what: String) {
        let next = self.save.bytes();
        if next == self.current {
            return;
        }
        self.undo
            .push_back(Step { before: std::mem::replace(&mut self.current, next), place, what });
        while self.undo.len() > 1
            && (self.undo.len() > 6 || self.undo.iter().map(|s| s.before.len()).sum::<usize>() > 32 << 20)
        {
            self.undo.pop_front();
            self.dropped += 1;
        }
        self.needs_export = self.current != self.original;
    }
    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }
    pub fn undo(&mut self) -> Result<(), String> {
        self.back_to(self.undo.len().checked_sub(1).ok_or("No changes to undo.")?)
    }
    /// Keep the first `keep` listed edits and undo the rest.
    pub fn back_to(&mut self, keep: usize) -> Result<(), String> {
        let step = self.undo.get(keep).ok_or("No changes to undo.")?;
        self.save = Save::load(&step.before)?;
        self.current = self.undo.drain(keep..).next().unwrap().before;
        self.needs_export = self.current != self.original;
        Ok(())
    }
    /// Put the save back as it was opened. This is an edit too, so it can be undone.
    pub fn restore_original(&mut self) -> Result<(), String> {
        self.save = Save::load(&self.original)?;
        self.changed_as("", "Back to the original".into());
        Ok(())
    }
    pub fn count(&self) -> usize {
        self.dropped + self.undo.len()
    }
    pub fn steps(&self) -> impl Iterator<Item = (&'static str, &str)> {
        self.undo.iter().map(|s| (s.place, s.what.as_str()))
    }
    pub fn export(&mut self, source: &Source, path: PathBuf) -> Result<(), String> {
        source.package.export(self.slot, &self.current, &path)?;
        self.needs_export = false;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stepping_back_keeps_the_first_edits_and_old_ones_drop_off_the_list() {
        let source = Source::sample("Wallet", include_bytes!("../fixtures/studio-wallet.jsav")).unwrap();
        let mut d = Draft::load(&source, 0).unwrap();
        let original = d.save.bytes();
        let who = d.save.wallets()[0].0.clone();
        let mut after = vec![];
        for n in 0..9 {
            d.save.set_cash(&who, 100 + n).unwrap();
            d.changed_as("Overview", format!("Edit {n}"));
            after.push(d.save.bytes());
        }
        assert_eq!((d.count(), d.steps().count()), (9, 6));
        assert_eq!(d.steps().next(), Some(("Overview", "Edit 3")));
        d.back_to(2).unwrap();
        assert_eq!((d.save.bytes(), d.count(), d.needs_export), (after[4].clone(), 5, true));
        assert!(d.back_to(2).is_err());
        d.restore_original().unwrap();
        assert_eq!((d.save.bytes(), d.needs_export, d.count()), (original, false, 6));
        d.undo().unwrap();
        assert_eq!(d.save.bytes(), after[4]);
    }
}
