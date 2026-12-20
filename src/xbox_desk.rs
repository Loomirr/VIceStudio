//! Xbox handoff. Cloud downloads and sends go through crate::xbox_cloud (the Xbox app's sign-in on this PC); VIce
//! never sees a password or token. Folders from Save Garage or chosen by the player work as before.
use super::*;
use crate::{
    session::Source, xbox_asav::codec::Parameters, xbox_backup::Download,
    xbox_conversion::ReturnSlot,
};
use std::{collections::BTreeSet, path::Path, sync::Arc};
use xbox_backup::sync::{Event, Inbox, ReturnCheck, Watch};

#[derive(Default)]
pub(crate) struct Desk {
    baseline: Option<Arc<Download>>,
    current: Option<Arc<Download>>,
    edited: BTreeSet<String>,
    selected: BTreeSet<String>,
    pub open: Option<Box<Source>>,
    notice: String,
    review_set: Option<BTreeSet<String>>,
    staged: bool,
    changed: Vec<String>,
    receipts: Option<Inbox>,
    watch: Option<Watch>,
    checked: bool,
    warning: String,
    /// Send to Xbox was clicked; the panel starts the job.
    send: bool,
    sent: bool,
    /// The running job is a cloud download or send (its error isn't about the ASAV file).
    pub cloud_job: bool,
}

impl Desk {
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
        if self.staged {
            return Err(
                "This batch has already been staged. Download again before starting a new batch."
                    .into(),
            );
        }
        let baseline = self
            .baseline
            .as_ref()
            .ok_or("Open the Xbox download first.")?;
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
        self.review_set = None;
        self.edited.insert(info.name);
        self.selected = self.edited.clone();
        self.notice = "Original.zip and Edited stories.zip verified. Nothing has been sent.".into();
        Ok(())
    }

    /// This download came from VIce's own Xbox cloud folder, so VIce can send it back itself.
    fn cloud(&self) -> bool {
        let Some(base) = &self.baseline else { return false };
        crate::xbox_cloud::data_dir().is_ok_and(|d| base.path().starts_with(d.join("downloads")))
    }

    pub(super) fn sent(&mut self, message: String) {
        self.sent = true;
        self.notice = message;
        if self.watch.is_none() && !self.checked {
            self.monitor_return();
        }
    }

    fn monitor_return(&mut self) {
        self.warning.clear();
        let Some(inbox) = self.receipts.clone() else {
            return;
        };
        let (Some(base), Some(edited)) = (&self.baseline, &self.current) else {
            return;
        };
        let check = ReturnCheck {
            base: base.clone(),
            edited: edited.clone(),
            changes: self.changed.clone(),
        };
        match Watch::start(inbox, Some(check)) {
            Ok(watch) => self.watch = Some(watch),
            Err(e) => self.warning = e.to_string(),
        }
    }

    fn monitor_ui(&mut self, ui: &mut egui::Ui) {
        if self.watch.is_some() {
            ui.ctx()
                .request_repaint_after(std::time::Duration::from_secs(1));
            ui.horizontal_wrapped(|ui| {
                ui.spinner();
                ui.label(if self.staged && self.cloud() {
                    if self.sent { "Checking the saves read back from Xbox…" } else { "Staged. Ready to send." }
                } else if self.staged {
                    "Waiting for Save Garage’s post-send download…"
                } else {
                    "Waiting for a new download. Choose Download saves in Save Garage."
                });
                if ui.button("Stop watching").clicked() {
                    self.watch = None;
                }
            });
        }
        if !self.warning.is_empty() {
            ui.colored_label(studio_ui::PINK, crate::privacy::message(&self.warning));
        }
    }

    fn review(&mut self, ui: &mut egui::Ui) -> Option<usize> {
        let current = self.current.clone()?;
        if self.staged {
            if self.sent {
                ui.label(egui::RichText::new("Sent to Xbox · verified").heading().color(studio_ui::ICE));
            }
            ui.colored_label(studio_ui::ICE, &self.notice);
            if !self.checked && self.cloud() && !self.sent {
                ui.label("Fully quit GTA VI on the Xbox first. Sending closes the game if it is running, and anything unsaved is lost.");
                ui.label("VIce takes the cloud's lock, backs up the cloud again, refuses if a save changed since this download, replaces only the staged slots, then reads them back to check them.");
                if ui.add(studio_ui::primary("Send to Xbox")).clicked() {
                    self.send = true;
                }
            } else if !self.checked && !self.cloud() {
                ui.label("Check the Xbox account and match the pending slots above in Save Garage. Only then choose Send to Xbox there. Keep GTA VI closed until verification finishes.");
                if self.receipts.is_none() {
                    ui.weak("This copy is outside the live downloads folder. Check the send in Save Garage.");
                } else if self.watch.is_none() && ui.button("Check returned files again").clicked()
                {
                    self.monitor_return();
                }
            }
            self.monitor_ui(ui);
            ui.weak("After sync, check the edited save and an untouched slot on Xbox. Start a fresh download for the next edit.");
            return None;
        }
        let mut edit = None;
        let ready = !self.edited.is_empty();
        let cloud = self.cloud();
        if ready {
            ui.colored_label(studio_ui::ICE, if cloud { "Ready for Xbox" } else { "Ready for Save Garage" });
            ui.label(if cloud {
                "Finish all edits first. Stage once, then choose Send to Xbox."
            } else {
                "Finish all edits first. Stage once, then confirm the send in Save Garage."
            });
            ui.collapsing("Manual file handoff", |ui| {
                ui.label("In Save Garage, use Open a save from this computer → Choose a file. Paste the copied path and match Slot to replace to the same ID. Repeat for each edit. Do not mix manual imports with batch staging.");
            });
            ui.horizontal_wrapped(|ui| {
                if ui.button("Edited only").clicked() {
                    self.selected = self.edited.clone();
                }
                if ui.button("All story slots").clicked() {
                    self.selected = current
                        .summary
                        .slots
                        .iter()
                        .map(|s| s.name.clone())
                        .collect();
                }
                if ui.button("Clear").clicked() {
                    self.selected.clear();
                }
                ui.label(format!("{} selected", self.selected.len()));
                if ui.button("Open backups").clicked()
                    && let Some(folder) = current.path().parent()
                    && std::process::Command::new("explorer.exe")
                        .arg(folder)
                        .spawn()
                        .is_err()
                {
                    self.notice = "Couldn't open the backup folder.".into();
                }
            });
            if self.selected.iter().any(|s| !self.edited.contains(s)) {
                ui.colored_label(
                    studio_ui::AMBER,
                    "Includes original slots. Only files with changes will be staged.",
                );
            }
            ui.label(crate::privacy::path(current.path()));
        }
        if !self.notice.is_empty() {
            ui.colored_label(studio_ui::ICE, crate::privacy::message(&self.notice));
        }
        for (index, slot) in current.summary.slots.iter().enumerate() {
            ui.push_id(("xbox-story", index), |ui| {
                ui.horizontal_wrapped(|ui| {
                    if ready {
                        let mut picked = self.selected.contains(&slot.name);
                        if ui.checkbox(&mut picked, "").changed() {
                            if picked {
                                self.selected.insert(slot.name.clone());
                            } else {
                                self.selected.remove(&slot.name);
                            }
                        }
                    }
                    slot_row(ui, slot);
                    if slot.autosave {
                        ui.label(&slot.name);
                    }
                    if self.edited.contains(&slot.name) {
                        ui.colored_label(studio_ui::ICE, "Edited");
                    }
                    if ui.button("Edit in VIce").clicked() {
                        edit = Some(index);
                    }
                    if ready
                        && self.selected.contains(&slot.name)
                        && ui.button("Copy file path").clicked()
                    {
                        self.notice = match current.recheck() {
                            Ok(()) => {
                                ui.ctx().copy_text(
                                    current
                                        .path()
                                        .join(&slot.name)
                                        .join("Save Game Data")
                                        .display()
                                        .to_string(),
                                );
                                format!(
                                    "{} copied. Paste into the file picker for this slot.",
                                    slot.name
                                )
                            }
                            Err(e) => e.to_string(),
                        };
                    }
                });
            });
        }
        if ready && let Some(base) = self.baseline.as_ref() {
            if base.summary.indexed {
                if self.review_set.as_ref() != Some(&self.selected) {
                    self.review_set = None;
                }
                if self.review_set.is_some() {
                    let labels = self
                        .selected
                        .intersection(&self.edited)
                        .cloned()
                        .collect::<Vec<_>>();
                    ui.strong(format!("Stage local edits · {}", labels.join(", ")));
                    ui.label(format!(
                        "{} other story slots stay as downloaded. Staging writes nothing to the cloud.",
                        current.summary.slots.len() - labels.len()
                    ));
                    if !cloud {
                        ui.label("Check this is the active download in Save Garage. Keep the game closed and leave the Save Garage editor idle.");
                    }
                    ui.horizontal_wrapped(|ui| {
                        if ui.button("Stage selected files").clicked() {
                            self.review_set = None;
                            match Inbox::before_stage(base).and_then(|inbox| {
                                xbox_backup::stage::stage(base, &current, &self.selected)
                                    .map(|changed| (inbox, changed))
                            }) {
                                Ok((inbox, changes)) => {
                                    self.receipts = inbox;
                                    self.staged = true;
                                    self.notice = format!(
                                        "Staged locally · {}. {}",
                                        changes.join(", "),
                                        if cloud { "Nothing has been sent yet." } else { "Awaiting cloud confirmation." }
                                    );
                                    self.changed = changes;
                                }
                                Err(e) => self.warning = e.to_string(),
                            }
                        }
                        if ui.button("Cancel").clicked() {
                            self.review_set = None;
                        }
                    });
                } else if ui
                    .add_enabled(
                        !self.selected.is_disjoint(&self.edited),
                        studio_ui::primary("Review Xbox handoff…"),
                    )
                    .clicked()
                {
                    self.review_set = Some(self.selected.clone());
                }
            } else {
                ui.weak("Use Copy file path for a standalone set. Batch staging starts from a Save Garage download.");
            }
        }
        if self.staged {
            self.monitor_return();
            ui.ctx().request_repaint();
        }
        edit
    }
}

impl Panel {
    pub(super) fn xbox_workflow(&mut self, ui: &mut egui::Ui) {
        if let Some(event) = self.desk.watch.as_ref().and_then(Watch::poll) {
            self.desk.watch = None;
            match event {
                Ok(Event::Download(download)) => {
                    self.source = Some(download.path().to_owned());
                    self.desk = Desk::new(download);
                    self.desk.notice = "New Xbox download verified. Choose a story slot.".into();
                    self.result = None;
                }
                Ok(Event::Matched(summary)) => {
                    self.desk.checked = true;
                    self.desk.notice = summary;
                }
                Err(e) => self.desk.warning = e,
            }
        }
        studio_ui::surface(16).show(ui,|ui|{
            ui.set_min_width(ui.available_width());
            ui.heading("Xbox Series X|S");
            if let Some((label,_)) = &self.worker {
                ui.horizontal_wrapped(|ui|{ui.spinner();ui.label(*label);});
                return;
            }
            if self.desk.send {
                self.desk.send = false;
                if let Some(base) = self.desk.baseline.clone() {
                    let batch = base.path().to_owned();
                    let slots = self.desk.changed.join(", ");
                    self.desk.cloud_job = true;
                    self.start(ui.ctx(),"Sending to Xbox… If the Xbox still has GTA VI open, this waits up to 3 minutes.",move||{
                        crate::xbox_cloud::with_xbox(|storage,data|crate::xbox_cloud::send(storage,data,&batch,&mut |_|{}))
                            .map(|_|Report::Sent(format!("{slots} sent and read back from Xbox cloud storage. Start GTA VI on the Xbox, let it sync, then load the slot.")))
                            .map_err(|e|e.to_string())
                    });
                    return;
                }
            }
            if !self.desk.staged && self.desk.current.is_none() {
                ui.label("Sign in to the Xbox app on this PC with the account you play GTA VI on. On the Xbox, save, fully quit GTA VI and let it sync. Then download.");
                ui.weak("Experimental and Windows only. It uses the Xbox app's own sign-in; Microsoft doesn't support replacing cloud saves this way. Keep a backup.");
            }
            if !self.desk.staged {self.desk.monitor_ui(ui);}
            if self.desk.watch.is_none() && self.desk.open.is_none() {
                ui.horizontal_wrapped(|ui|{
                    if ui.add(studio_ui::primary("Download from Xbox cloud")).clicked() {
                        self.source=None;
                        self.desk=Desk{cloud_job:true,..Desk::default()};
                        self.start(ui.ctx(),"Signing in through the Xbox app and downloading GTA VI cloud saves…",move||{
                            let folder=crate::xbox_cloud::with_xbox(|storage,data|crate::xbox_cloud::download(storage,data)).map_err(|e|e.to_string())?;
                            Download::open(folder).map(|download|Report::Download(Arc::new(download))).map_err(|e|e.to_string())
                        });
                    }
                    if ui.button("Open cloud downloads").clicked()
                        && let Ok(data)=crate::xbox_cloud::data_dir() {
                        let folder=data.join("downloads");
                        let _=std::fs::create_dir_all(&folder);
                        let _=std::process::Command::new("explorer.exe").arg(folder).spawn();
                    }
                });
                ui.horizontal_wrapped(|ui|{
                    if ui.button("Watch downloads…").clicked()
                        && let Some(folder)=rfd::FileDialog::new().set_title("Select xbox-cloud → downloads").pick_folder() {
                        match Inbox::connect(folder).and_then(|inbox|Watch::start(inbox,None)) {
                            Ok(watch)=>{
                                self.desk=Desk{watch:Some(watch),..Desk::default()};
                                self.result=None;
                                self.source=None;
                                ui.ctx().request_repaint();
                            }
                            Err(e)=>self.desk.warning=e.to_string(),
                        }
                    }
                    if ui.button("Open Xbox download…").clicked()
                        && let Some(root)=rfd::FileDialog::new().set_title("Choose the Xbox backup folder or story set").pick_folder() {
                        self.source=None;
                        self.desk=Desk::default();
                        self.start(ui.ctx(),"Verifying the Xbox download…",move|| {
                            Download::open(root).map(|download|Report::Download(Arc::new(download))).map_err(|e|e.to_string())
                        });
                    }
                    ui.hyperlink_to("Xbox transfer guide","https://savegarage.dev/guide#xbox-series-x-and-s");
                });
            }
            if self.worker.is_some() {return;}
            if self.desk.current.is_some() && !self.desk.staged && self.conversion.parameters.is_none() {
                ui.horizontal_wrapped(|ui|{
                    ui.weak("First time? Save the ASAV reference file and select it when asked. VIce reads it as text.");
                    ui.hyperlink_to("ASAV reference","https://github.com/alfizari/GTA-6-Save-decrypt/blob/ea3b8f4b83cd50c49c253016258994c5e912d7a9/gta6_save_tool.py");
                });
            }
            if let Some(index) = self.desk.review(ui)
                && let Some(download) = self.desk.current.clone() {
                let local=std::env::current_exe().ok().map(|exe|exe.with_file_name("Local").join("ASAV-reference.txt")).filter(|p|p.is_file());
                let Some(file)=self.conversion.parameters.clone().or(local).or_else(||
                    rfd::FileDialog::new().set_title("Select the ASAV parameter file · read as data only").add_filter("ASAV parameters",&["py","txt","json"]).pick_file()
                ) else {return;};
                self.conversion.parameters=Some(file.clone());
                self.start(ui.ctx(),"Opening the selected Xbox slot…",move||{
                    let parameters=Parameters::read(&file)?;
                    let source=Source::xbox(ReturnSlot{download,index,parameters})?;
                    Ok(Report::Edit(Box::new(source)))
                });
            }
            if self.desk.current.is_some() && !self.desk.staged {
                ui.weak("After editing, choose Prepare for Xbox. Each export keeps a new backup of the original and the complete edited story set.");
            }
            if let Some(Err(e))=&self.result {
                ui.colored_label(studio_ui::PINK,crate::privacy::message(e));
            }
        });
    }
}
