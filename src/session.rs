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
    undo: VecDeque<Vec<u8>>,
    pub needs_export: bool,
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
            needs_export: false,
        })
    }
    pub fn changed(&mut self) {
        let next = self.save.bytes();
        if next == self.current {
            return;
        }
        self.undo
            .push_back(std::mem::replace(&mut self.current, next));
        while self.undo.len() > 1
            && (self.undo.len() > 6 || self.undo.iter().map(Vec::len).sum::<usize>() > 32 << 20)
        {
            self.undo.pop_front();
        }
        self.needs_export = self.current != self.original;
    }
    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }
    pub fn undo(&mut self) -> Result<(), String> {
        let previous = self.undo.back().ok_or("No changes to undo.")?;
        self.save = Save::load(previous)?;
        self.current = self.undo.pop_back().unwrap();
        self.needs_export = self.current != self.original;
        Ok(())
    }
    pub fn export(&mut self, source: &Source, path: PathBuf) -> Result<(), String> {
        source.package.export(self.slot, &self.current, &path)?;
        self.needs_export = false;
        Ok(())
    }
}
