//! Prepare a selected story slot using the user's local console exports.
use crate::{
    package::{Package, read_limited},
    xbox_asav::{StorySlot, codec, xbox_slot},
};
use sha2::{Digest, Sha256};
use std::{
    fs::{self, File, OpenOptions},
    io::Write,
    os::windows::fs::MetadataExt,
    path::{Path, PathBuf},
};

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;
const DATA: &str = "Save Game Data";
const HEADER: &str = "Save Game Header";

fn xbox_files(folder: &Path) -> Result<(Vec<u8>, Vec<u8>)> {
    let directory = fs::symlink_metadata(folder)?;
    if !directory.is_dir() || directory.file_attributes() & 0x400 != 0 {
        return Err("Choose an ordinary Xbox story folder.".into());
    }
    let read = |name: &str, limit| -> Result<_> {
        let path = folder.join(name);
        let metadata = fs::symlink_metadata(&path)?;
        if !metadata.is_file() || metadata.file_attributes() & 0x400 != 0 {
            return Err("Choose ordinary Xbox save files.".into());
        }
        read_limited(&mut File::open(path)?, limit)
    };
    let files = (read(DATA, codec::MAX_CONTAINER)?, read(HEADER, 0x128)?);
    xbox_slot(&files.0, &files.1)?;
    Ok(files)
}

#[derive(Clone)]
pub(crate) struct XboxSelection {
    pub folder: PathBuf,
    pub info: StorySlot,
    fingerprint: [u8; 32],
}

impl XboxSelection {
    pub(crate) fn open(folder: PathBuf) -> Result<Self> {
        let (data, header) = xbox_files(&folder)?;
        let info = xbox_slot(&data, &header)?;
        Ok(Self {
            folder,
            info,
            fingerprint: Sha256::digest(data).into(),
        })
    }

    fn read(&self) -> Result<(Vec<u8>, Vec<u8>)> {
        let files = xbox_files(&self.folder)?;
        let now: [u8; 32] = Sha256::digest(&files.0).into();
        if now != self.fingerprint {
            return Err(
                "The selected Xbox story changed. Choose its folder again to review the new copy."
                    .into(),
            );
        }
        Ok(files)
    }
}

pub(crate) fn decode_xbox_folder(
    parameters: &codec::Parameters,
    xbox: &XboxSelection,
    output: &Path,
) -> Result<StorySlot> {
    let (data, _) = xbox.read()?;
    let decoded = codec::decode(parameters, &data, 2)?;
    let parent = output.parent().ok_or("Choose an existing output folder.")?;
    let mut file = tempfile::NamedTempFile::new_in(parent)?;
    file.write_all(&decoded.story)?;
    file.as_file().sync_all()?;
    let verified = Package::open(file.path())?;
    if verified.read_slot(0)? != decoded.story {
        return Err("The decoded Xbox story copy could not be verified.".into());
    }
    file.persist_noclobber(output)?;
    Ok(decoded.slot)
}

fn take_unpadded(bytes: &[u8]) -> &[u8] {
    let end = bytes
        .iter()
        .rposition(|&byte| byte != 0)
        .map_or(0, |index| index + 1);
    &bytes[..end]
}

pub(crate) fn ps5_to_xbox(
    parameters: &codec::Parameters,
    ps5: &Path,
    xbox: &XboxSelection,
    output_parent: &Path,
) -> Result<(PathBuf, StorySlot)> {
    let ps5 = Package::open(ps5)?;
    let source = ps5.ps5_story_asav()?;
    let story = ps5.read_slot(0)?;
    let (destination, destination_header) = xbox.read()?;
    let (data, header, slot) = codec::to_xbox(
        parameters,
        &source,
        &story,
        &destination,
        &destination_header,
    )?;
    let folder = write_xbox_pair(&data, &header, output_parent)?;
    Ok((folder, slot))
}

pub(crate) fn write_edited_xbox(
    parameters: &codec::Parameters,
    xbox: &XboxSelection,
    edited: &Path,
    output_parent: &Path,
) -> Result<(PathBuf, StorySlot)> {
    let (native, header) = xbox.read()?;
    let copy = Package::open(edited)?;
    if copy.is_zip() || copy.is_synthetic() || copy.slots.len() != 1 {
        return Err("Choose the readable .jsav you exported from the editor.".into());
    }
    let story = copy.read_slot(0)?;
    let (data, header, slot) = codec::replace_xbox_story(parameters, &native, &header, &story)?;
    let folder = write_xbox_pair(&data, &header, output_parent)?;
    Ok((folder, slot))
}

fn write_xbox_pair(data: &[u8], header: &[u8], output_parent: &Path) -> Result<PathBuf> {
    let staged = tempfile::Builder::new()
        .prefix("VIce Xbox converted ")
        .tempdir_in(output_parent)?;
    for (name, bytes) in [(DATA, data), (HEADER, header)] {
        let mut file = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(staged.path().join(name))?;
        file.write_all(bytes)?;
        file.sync_all()?;
    }
    let (reopened_data, reopened_header) = xbox_files(staged.path())?;
    if reopened_data != data || reopened_header != header {
        return Err("The two converted Xbox files failed read-back.".into());
    }
    Ok(staged.keep())
}

pub(crate) fn xbox_to_ps5(
    parameters: &codec::Parameters,
    xbox: &XboxSelection,
    ps5: &Path,
    output: &Path,
) -> Result<StorySlot> {
    let (data, _) = xbox.read()?;
    let decoded = codec::decode(parameters, &data, 2)?;
    let destination = Package::open(ps5)?;
    let native = destination.ps5_story_asav()?;
    let template = codec::decode(parameters, &native, 1)?;
    if take_unpadded(&template.story) != take_unpadded(&destination.read_slot(0)?) {
        return Err(
            "Choose an original PS5 destination template before selecting an output.".into(),
        );
    }
    destination.export_selected_workspace(0, &decoded.story, output)?;
    Ok(decoded.slot)
}

pub(crate) struct ReturnSlot {
    pub download: std::sync::Arc<crate::xbox_backup::Download>,
    pub index: usize,
    pub parameters: codec::Parameters,
}

impl ReturnSlot {
    pub fn decode(&self) -> Result<codec::Decoded> {
        let (data, _) = self.download.read_slot(self.index)?;
        Ok(codec::decode(&self.parameters, &data, 2)?)
    }

    pub fn prepare(
        &self,
        baseline: &crate::xbox_backup::Download,
        original: &[u8],
        edited: &[u8],
        parent: &Path,
    ) -> Result<(PathBuf, StorySlot)> {
        self.download.check_output(parent)?;
        let (native, header) = self.download.read_slot(self.index)?;
        if codec::decode(&self.parameters, &native, 2)?.story != original {
            return Err("The draft does not belong to this Xbox slot.".into());
        }
        let (data, sidecar, slot) =
            codec::replace_xbox_story(&self.parameters, &native, &header, edited)?;
        let set = self
            .download
            .snapshot(baseline, self.index, &data, &sidecar, parent)?;
        Ok((set.join(&slot.name).join(DATA), slot))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::xbox_asav::{
        codec::tests::{sample_container, sample_parameters},
        xbox_sidecar_for_test,
    };
    #[test]
    fn return_one_slot_keep_siblings_and_reject_stale_input() {
        let params = sample_parameters();
        let original = include_bytes!("../fixtures/world-story.jsav");
        let edited = include_bytes!("../fixtures/garage-story.jsav");
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().join("original");
        for i in [3, 15] {
            let folder = root.join(format!("SARC{i:04}"));
            fs::create_dir_all(&folder).unwrap();
            let data = sample_container(&params, 2, i, original);
            fs::write(folder.join(HEADER), xbox_sidecar_for_test(&data)).unwrap();
            fs::write(folder.join(DATA), data).unwrap();
        }
        let download =
            std::sync::Arc::new(crate::xbox_backup::Download::open(root.clone()).unwrap());
        let index = download
            .summary
            .slots
            .iter()
            .position(|s| s.name == "SARC0003")
            .unwrap();
        let session = ReturnSlot {
            download,
            index,
            parameters: params,
        };
        let source = crate::session::Source::xbox(session).unwrap();
        let draft = crate::session::Draft::load(&source, 0).unwrap();
        assert_eq!(draft.original, original.as_slice());
        let session = source.xbox.unwrap();
        assert!(
            session
                .prepare(&session.download, edited, original, tmp.path())
                .is_err()
        );
        assert!(
            session
                .prepare(&session.download, original, original, tmp.path())
                .is_err()
        );
        assert!(
            session
                .prepare(&session.download, original, edited, &root)
                .is_err()
        );
        let (file, info) = session
            .prepare(&session.download, original, edited, tmp.path())
            .unwrap();
        let set = file.parent().unwrap().parent().unwrap();
        let batch = set.parent().unwrap();
        assert_eq!(
            crate::xbox_backup::verify(&batch.join("Original.zip"))
                .unwrap()
                .0
                .slots
                .len(),
            2
        );
        assert_eq!(
            crate::xbox_backup::verify(&batch.join("Edited stories.zip"))
                .unwrap()
                .0
                .slots
                .len(),
            2
        );
        assert_eq!(
            fs::read(set.join("SARC0015").join(DATA)).unwrap(),
            fs::read(root.join("SARC0015").join(DATA)).unwrap()
        );
        assert_eq!(info.name, "SARC0003");
        assert_eq!(file.file_name().unwrap(), DATA);
        let (bytes, _) = xbox_files(file.parent().unwrap()).unwrap();
        assert_eq!(
            codec::decode(&session.parameters, &bytes, 2).unwrap().story,
            edited.as_slice()
        );
        assert_eq!(session.decode().unwrap().story, original.as_slice());
        let sibling = root.join("SARC0015");
        let changed = sample_container(&session.parameters, 2, 15, edited);
        fs::write(sibling.join(HEADER), xbox_sidecar_for_test(&changed)).unwrap();
        fs::write(sibling.join(DATA), changed).unwrap();
        assert!(
            session
                .prepare(&session.download, original, edited, tmp.path())
                .is_err()
        );
    }
}
