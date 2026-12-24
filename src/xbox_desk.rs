//! Local Xbox story editing. Edited sets are written as new local copies; nothing is sent.
use super::*;
use crate::{
    session::Source, xbox_asav::codec::Parameters, xbox_backup::Download,
    xbox_conversion::ReturnSlot,
};
use std::{collections::BTreeSet, path::Path, sync::Arc};

#[derive(Default)]
pub(crate) struct Desk {
    baseline: Option<Arc<Download>>,
    pub(super) current: Option<Arc<Download>>,
    pub(super) edited: BTreeSet<String>,
    pub(super) selected: BTreeSet<String>,
    pub open: Option<Box<Source>>,
    pub(super) notice: String,
}

impl Desk {
    pub(super) fn prepared_path(&self) -> Option<&Path> {
        (!self.edited.is_empty()).then(|| self.current.as_ref().map(|c| c.path())).flatten()
    }
    pub(super) fn new(download: Arc<Download>) -> Self {
        Self {
            baseline: Some(download.clone()),
            current: Some(download),
            ..Self::default()
        }
    }

    pub fn prepare(
        &mut self,
        slot: &ReturnSlot,
        original: &[u8],
        edited: &[u8],
        parent: &Path,
    ) -> Result<(), String> {
        let baseline = self
            .baseline
            .as_ref()
            .ok_or("Open the Xbox story folder first.")?;
        if !self
            .current
            .as_ref()
            .is_some_and(|current| Arc::ptr_eq(current, &slot.download))
        {
            return Err("This draft belongs to an earlier Xbox set. Export a separate copy or reopen the latest slot.".into());
        }
        let (path, info) = slot
            .prepare(baseline, original, edited, parent)
            .map_err(|e| e.to_string())?;
        let set = path
            .parent()
            .and_then(Path::parent)
            .ok_or("Xbox export folder missing.")?;
        let verified = Download::open(set.to_owned()).map_err(|e| e.to_string())?;
        self.current = Some(Arc::new(verified));
        self.edited.insert(info.name);
        self.selected = self.edited.clone();
        self.notice = "Original.zip and Edited stories.zip verified. Nothing has been sent.".into();
        Ok(())
    }

}
