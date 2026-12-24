use crate::{
    xbox_asav::StorySlot,
    xbox_backup::{self, SlotDifference, Summary, VerifiedSlot},
};
use chrono::Local;
use eframe::egui;
use std::{
    path::PathBuf,
    sync::mpsc::{self, Receiver, TryRecvError},
};

#[cfg(windows)]
#[path="xbox_desk.rs"]
mod desk;
#[cfg(windows)]
#[path="xbox_transfer_view.rs"]
mod view;

enum Report {
    #[cfg(windows)]
    CloudReady(PathBuf, std::sync::Arc<xbox_backup::Download>),
    #[cfg(windows)]
    Download(std::sync::Arc<xbox_backup::Download>),
    #[cfg(windows)]
    Edit(Box<crate::session::Source>),
    Files(String, Summary),
    OpenedBackup(Summary, Vec<VerifiedSlot>),
    Comparison(Vec<SlotDifference>),
    #[cfg(windows)]
    XboxSelected(crate::xbox_conversion::XboxSelection),
}

type JobResult = Result<Report, String>;

#[derive(Default)]
pub(crate) struct Panel {
    #[cfg(windows)]
    cloud_batch: Option<PathBuf>,
    #[cfg(windows)]
    cloud_progress: std::sync::Arc<std::sync::Mutex<String>>,
    source: Option<PathBuf>,
    archive: Option<PathBuf>,
    result: Option<JobResult>,
    worker: Option<(&'static str, Receiver<JobResult>)>,
    #[cfg(windows)]
    conversion: Conversion,
    #[cfg(windows)]
    pub desk: desk::Desk,
}

#[cfg(windows)]
#[derive(Default)]
struct ResultSlots(Vec<StorySlot>, String);
#[cfg(windows)]
#[derive(Default)]
struct Conversion {
    parameters: Option<PathBuf>,
    xbox: Option<crate::xbox_conversion::XboxSelection>,
    ps5: Option<PathBuf>,
    pc_zip: Option<PathBuf>,
    pc_slots: ResultSlots,
    selected_pc: Option<StorySlot>,
}

#[cfg(windows)]
enum ConversionAction {
    SelectXbox(PathBuf),
    DecodeXbox,
    EditXbox,
    PrepareXbox,
    PreparePs5,
    ExtractPc,
    RebuildPc,
    RecoverPc,
}

impl Panel {
    #[cfg(windows)]
    fn local_model(&self) -> view::LocalModel {
        let pc = &self.conversion;
        let pc_ready = pc.parameters.is_some() && pc.selected_pc.is_some();
        let xbox_ready = pc.parameters.is_some() && pc.xbox.is_some();
        let result = match &self.result {
            Some(Ok(Report::Files(message, summary))) => Some(view::LocalResult::Summary {
                message: crate::privacy::message(message).to_owned(),
                files: summary.files,
                slots: summary.slots.iter().map(|s| (view::slot_title(&s.name, s.autosave).to_owned(), format!("{} · {}", s.mission, view::slot_details(s.when, s.percent)))).collect(),
            }),
            Some(Ok(Report::OpenedBackup(summary, _))) => Some(view::LocalResult::Summary {
                message: "Backup verified.".into(),
                files: summary.files,
                slots: summary.slots.iter().map(|s| (view::slot_title(&s.name, s.autosave).to_owned(), format!("{} · {}", s.mission, view::slot_details(s.when, s.percent)))).collect(),
            }),
            Some(Ok(Report::Comparison(rows))) => Some(view::LocalResult::Comparison(rows.iter().map(|row| match row {
                SlotDifference::Same(s) => format!("{} · Identical", s.name),
                SlotDifference::Changed { backup, .. } => format!("{} · Different bytes", backup.name),
                SlotDifference::BackupOnly(s) => format!("{} · Only in backup", s.name),
                SlotDifference::CurrentOnly(s) => format!("{} · Only in folder", s.name),
            }).collect())),
            Some(Err(message)) => Some(view::LocalResult::Error(crate::privacy::message(message).to_owned())),
            _ => None,
        };
        view::LocalModel {
            busy: self.worker.is_some(),
            source: self.source.as_ref().map(|p| crate::privacy::path(p)),
            archive: self.archive.as_ref().map(|p| crate::privacy::path(p)),
            parameters: pc.parameters.is_some(),
            pc_zip: pc.pc_zip.as_ref().map(|p| crate::privacy::path(p)),
            pc_slots: pc.pc_slots.0.iter().map(|s| (format!("{} · {} · {:.2}%", s.name, s.mission, s.percent), pc.selected_pc.as_ref()==Some(s))).collect(),
            pc_error: (!pc.pc_slots.1.is_empty()).then(|| crate::privacy::message(&pc.pc_slots.1).to_owned()),
            xbox_slot: pc.xbox.as_ref().map(|s| format!("{} · {}", crate::privacy::path(&s.folder), s.info.name)),
            ps5_zip: pc.ps5.as_ref().map(|p| crate::privacy::path(p)),
            pc_ready,
            recover_pc: pc_ready && pc.selected_pc.as_ref().is_some_and(|s| s.autosave),
            xbox_ready,
            both_ready: xbox_ready && pc.ps5.is_some(),
            result,
        }
    }

    #[cfg(windows)]
    fn local_action(&mut self, ctx: &egui::Context, action: view::LocalAction) {
        use view::LocalAction as A;
        match action {
            A::Parameters => {
                self.conversion.parameters = rfd::FileDialog::new().add_filter("ASAV parameters", &["json", "py", "txt"]).pick_file().or(self.conversion.parameters.take());
            }
            A::PcZip => {
                if let Some(path) = rfd::FileDialog::new().add_filter("PC port save ZIP", &["zip"]).pick_file() {
                    self.conversion.pc_zip = Some(path.clone());
                    self.conversion.selected_pc = None;
                    self.conversion.pc_slots = match crate::pc_port::list(&path) {
                        Ok(rows) => {
                            if rows.len()==1 { self.conversion.selected_pc = Some(rows[0].clone()); }
                            ResultSlots(rows, String::new())
                        }
                        Err(e) => ResultSlots(vec![], e),
                    };
                }
            }
            A::PcSlot(index) => self.conversion.selected_pc = self.conversion.pc_slots.0.get(index).cloned(),
            A::ExtractPc => self.start_conversion(ctx, ConversionAction::ExtractPc),
            A::RebuildPc => self.start_conversion(ctx, ConversionAction::RebuildPc),
            A::RecoverPc => self.start_conversion(ctx, ConversionAction::RecoverPc),
            A::XboxSlot => {
                if let Some(folder) = rfd::FileDialog::new().pick_folder() {
                    self.conversion.xbox = None;
                    self.start_conversion(ctx, ConversionAction::SelectXbox(folder));
                }
            }
            A::Ps5Zip => self.conversion.ps5 = rfd::FileDialog::new().add_filter("Readable PS5 export", &["zip"]).pick_file().or(self.conversion.ps5.take()),
            A::DecodeXbox => self.start_conversion(ctx, ConversionAction::DecodeXbox),
            A::EditXbox => self.start_conversion(ctx, ConversionAction::EditXbox),
            A::PrepareXbox => self.start_conversion(ctx, ConversionAction::PrepareXbox),
            A::PreparePs5 => self.start_conversion(ctx, ConversionAction::PreparePs5),
            A::Source => {
                if let Some(folder) = rfd::FileDialog::new().pick_folder() {
                    self.source = Some(folder.clone());
                    self.cloud_batch = None;
                    self.start(ctx, "Checking source files…", move || {
                        xbox_backup::inspect(&folder).map(|summary| Report::Files("Source files checked.".into(), summary)).map_err(|e| e.to_string())
                    });
                }
            }
            A::Backup => {
                if let Some(folder) = self.source.clone() {
                    let suggested = format!("VIce-Xbox-{}.zip", Local::now().format("%Y%m%d-%H%M%S"));
                    if let Some(output) = rfd::FileDialog::new().add_filter("ZIP backup", &["zip"]).set_file_name(suggested).save_file() {
                        self.start(ctx, "Writing and verifying backup…", move || {
                            xbox_backup::backup(&folder, &output).map(|summary| Report::Files(format!("Backup verified. {}", output.display()), summary)).map_err(|e| e.to_string())
                        });
                    }
                }
            }
            A::Archive => {
                if let Some(path) = rfd::FileDialog::new().add_filter("ZIP backup", &["zip"]).pick_file() {
                    self.archive = Some(path.clone());
                    self.start(ctx, "Verifying backup…", move || {
                        xbox_backup::verify(&path).map(|(summary, slots)| Report::OpenedBackup(summary, slots)).map_err(|e| e.to_string())
                    });
                }
            }
            A::Compare => {
                if let (Some(path), Some(folder)) = (self.archive.clone(), self.source.clone()) {
                    self.start(ctx, "Comparing verified story slots…", move || {
                        xbox_backup::compare(&path, &folder).map(Report::Comparison).map_err(|e| e.to_string())
                    });
                }
            }
            A::Restore => {
                if let Some(path) = self.archive.clone()
                    && let Some(parent) = rfd::FileDialog::new().set_title("Choose where to put the restored Xbox folder").pick_folder() {
                    self.start(ctx, "Restoring and verifying files…", move || {
                        xbox_backup::restore(&path, &parent).map(|(folder, summary)| Report::Files(format!("Restored and verified. {}", folder.display()), summary)).map_err(|e| e.to_string())
                    });
                }
            }
            A::RecoverSlot(index) => {
                if let (Some(Ok(Report::OpenedBackup(_, slots))), Some(path)) = (&self.result, self.archive.clone())
                    && let Some(slot) = slots.get(index).cloned()
                    && let Some(parent) = rfd::FileDialog::new().set_title("Choose where to recover the selected Xbox story slot").pick_folder() {
                    self.start(ctx, "Recovering the selected slot…", move || {
                        xbox_backup::recover_slot(&path, &parent, &slot).map(|(folder, summary)| Report::Files(format!("Story slot recovered. {}", folder.display()), summary)).map_err(|e| e.to_string())
                    });
                }
            }
        }
    }

    #[cfg(windows)]
    fn transfer_model(&self) -> view::Model {
        let current = self.desk.current.as_ref();
        let slots = current.map(|download| download.summary.slots.iter().map(|slot| view::Slot {
            name: slot.name.clone(),
            mission: slot.mission.clone(),
            when: slot.when,
            percent: slot.percent,
            autosave: slot.autosave,
            edited: self.desk.edited.contains(&slot.name),
            selected: self.desk.selected.contains(&slot.name),
        }).collect()).unwrap_or_default();
        view::Model {
            busy: self.worker.is_some(),
            can_send: self.cloud_batch.is_some() && self.desk.prepared_path().is_some(),
            download_path: self.cloud_batch.as_ref().map(|p| crate::privacy::path(p)),
            has_story: current.is_some(),
            needs_parameters: current.is_some() && self.conversion.parameters.is_none(),
            ready: !self.desk.edited.is_empty(),
            selected_count: self.desk.selected.len(),
            story_path: current.map(|d| crate::privacy::path(d.path())),
            notice: (!self.desk.notice.is_empty()).then(|| crate::privacy::message(&self.desk.notice).to_owned()),
            error: self.result.as_ref().and_then(|r| r.as_ref().err()).map(|e| crate::privacy::message(e).to_owned()),
            worker_label: self.worker.as_ref().map(|(label, _)| *label),
            worker_progress: self.cloud_progress.lock().ok().and_then(|line| (!line.is_empty()).then(|| line.clone())),
            slots,
        }
    }

    #[cfg(windows)]
    fn transfer_action(&mut self, ctx: &egui::Context, action: view::Action) {
        use crate::{session::Source, xbox_asav::codec::Parameters, xbox_conversion::ReturnSlot};
        match action {
            view::Action::Download => self.download_from_xbox(ctx),
            view::Action::Send => self.send_to_xbox(ctx),
            view::Action::OpenLocal => {
                if let Some(root) = rfd::FileDialog::new().set_title("Choose a folder of Xbox story saves").pick_folder() {
                    self.source = None;
                    self.cloud_batch = None;
                    self.desk = desk::Desk::default();
                    self.start(ctx, "Verifying the Xbox story folder…", move || {
                        xbox_backup::Download::open(root).map(|d| Report::Download(std::sync::Arc::new(d))).map_err(|e| e.to_string())
                    });
                }
            }
            view::Action::OpenBackups => {
                if let Some(folder) = self.desk.current.as_ref().and_then(|d| d.path().parent())
                    && std::process::Command::new("explorer.exe").arg(folder).spawn().is_err() {
                    self.desk.notice = "Couldn't open the backup folder.".into();
                }
            }
            view::Action::SelectEdited => self.desk.selected = self.desk.edited.clone(),
            view::Action::SelectAll => {
                if let Some(d) = &self.desk.current {
                    self.desk.selected = d.summary.slots.iter().map(|s| s.name.clone()).collect();
                }
            }
            view::Action::ClearSelection => self.desk.selected.clear(),
            view::Action::SelectSlot(index, picked) => {
                if let Some(slot) = self.desk.current.as_ref().and_then(|d| d.summary.slots.get(index)) {
                    if picked { self.desk.selected.insert(slot.name.clone()); }
                    else { self.desk.selected.remove(&slot.name); }
                }
            }
            view::Action::Edit(index) => {
                let Some(download) = self.desk.current.clone() else { return };
                let local = std::env::current_exe().ok().map(|exe| exe.with_file_name("Local").join("ASAV-reference.txt")).filter(|p| p.is_file());
                let Some(file) = self.conversion.parameters.clone().or(local).or_else(|| {
                    rfd::FileDialog::new().set_title("Select the ASAV parameter file · read as data only").add_filter("ASAV parameters",&["py","txt","json"]).pick_file()
                }) else { return };
                self.conversion.parameters = Some(file.clone());
                self.start(ctx, "Opening the selected Xbox slot…", move || {
                    let parameters = Parameters::read(&file)?;
                    let source = Source::xbox(ReturnSlot { download, index, parameters })?;
                    Ok(Report::Edit(Box::new(source)))
                });
            }
            view::Action::CopyPath(index) => {
                if let Some(download) = &self.desk.current
                    && let Some(slot) = download.summary.slots.get(index) {
                    self.desk.notice = match download.recheck() {
                        Ok(()) => {
                            ctx.copy_text(download.path().join(&slot.name).join("Save Game Data").display().to_string());
                            format!("{} copied. Paste into the file picker for this slot.", slot.name)
                        }
                        Err(e) => e.to_string(),
                    };
                }
            }
        }
    }

    #[cfg(windows)]
    fn download_from_xbox(&mut self, ctx: &egui::Context) {
        self.cloud_batch = None;
        self.desk = desk::Desk::default();
        self.start(ctx, "Downloading and verifying Xbox saves…", || {
            let batch = crate::xbox_cloud::with_xbox(crate::xbox_cloud::download).map_err(|e| e.to_string())?;
            let local = crate::xbox_cloud_bridge::localize(&batch).map_err(|e| e.to_string())?;
            let download = xbox_backup::Download::open(local).map_err(|e| e.to_string())?;
            Ok(Report::CloudReady(batch, std::sync::Arc::new(download)))
        });
    }

    #[cfg(windows)]
    fn send_to_xbox(&mut self, ctx: &egui::Context) {
        let (Some(batch), Some(edited)) = (self.cloud_batch.clone(), self.desk.prepared_path().map(PathBuf::from)) else { return };
        let progress = self.cloud_progress.clone();
        self.start(ctx, "Sending and verifying Xbox saves…", move || {
            let data = crate::xbox_cloud::data_dir().map_err(|e| e.to_string())?;
            let dest = data.join("transfers").join(format!("prepared-{}", chrono::Utc::now().timestamp_micros()));
            let staged = crate::xbox_cloud_bridge::stage(&batch, &edited, &dest).map_err(|e| e.to_string())?;
            let fresh = crate::xbox_cloud::with_xbox(|storage, data| crate::xbox_cloud::send(storage, data, &staged, &mut |stage| {
                if let Ok(mut line) = progress.lock() { *line = stage.into(); }
            })).map_err(|e| e.to_string())?;
            let local = crate::xbox_cloud_bridge::localize(&fresh).map_err(|e| e.to_string())?;
            let download = xbox_backup::Download::open(local).map_err(|e| e.to_string())?;
            Ok(Report::CloudReady(fresh, std::sync::Arc::new(download)))
        });
    }

    fn start(
        &mut self,
        ctx: &egui::Context,
        label: &'static str,
        job: impl FnOnce() -> JobResult + Send + 'static,
    ) {
        #[cfg(windows)]
        if let Ok(mut line) = self.cloud_progress.lock() { line.clear(); }
        let (send, receive) = mpsc::channel();
        let app = ctx.clone();
        match std::thread::Builder::new()
            .name("vice-xbox-files".into())
            .spawn(move || {
                let result = job();
                let _ = send.send(result);
                app.request_repaint();
            }) {
            Ok(_) => {
                self.result = None;
                self.worker = Some((label, receive));
            }
            Err(error) => {
                self.result = Some(Err(format!("Could not start the Xbox file task. {error}")))
            }
        }
    }

    pub(crate) fn show(&mut self, ui: &mut egui::Ui) {
        if let Some((_, receive)) = self.worker.as_ref() {
            match receive.try_recv() {
                #[cfg(windows)]
                Ok(Ok(Report::CloudReady(batch, download))) => {
                    self.worker = None;
                    self.cloud_batch = Some(batch);
                    self.source = Some(download.path().to_owned());
                    self.desk = desk::Desk::new(download);
                    self.result = None;
                }
                #[cfg(windows)]
                Ok(Ok(Report::Download(download))) => {
                    self.worker = None;
                    self.source = Some(download.path().to_owned());
                    self.desk = desk::Desk::new(download);
                    self.result = None;
                }
                #[cfg(windows)]
                Ok(Ok(Report::Edit(source))) => {
                    self.worker = None;
                    self.desk.open = Some(source);
                    self.result = None;
                }
                #[cfg(windows)]
                Ok(Ok(Report::XboxSelected(selection))) => {
                    self.worker = None;
                    self.conversion.xbox = Some(selection);
                    self.result = None;
                }
                Ok(result) => {
                    #[cfg(windows)]
                    if result.is_err() { self.conversion.parameters = None; }
                    self.worker = None;
                    self.result = Some(result);
                }
                Err(TryRecvError::Disconnected) => {
                    self.worker = None;
                    self.result = Some(Err("The Xbox file task stopped unexpectedly.".into()));
                }
                Err(TryRecvError::Empty) => {}
            }
        }

        #[cfg(windows)]
        {
            let model = self.transfer_model();
            for action in view::show(ui, &model) { self.transfer_action(ui.ctx(), action); }
        }
        #[cfg(windows)]
        {
            let model = self.local_model();
            for action in view::show_local(ui, &model) { self.local_action(ui.ctx(), action); }
        }

    }
}

#[cfg(windows)]
impl Panel {
    fn start_conversion(&mut self, ctx: &egui::Context, action: ConversionAction) {
        use crate::{xbox_asav::codec::Parameters, xbox_conversion};
        if let ConversionAction::SelectXbox(folder) = action {
            self.start(ctx, "Verifying Xbox destination files…", move || {
                xbox_conversion::XboxSelection::open(folder)
                    .map(Report::XboxSelected)
                    .map_err(|error| error.to_string())
            });
            return;
        }
        if matches!(
            action,
            ConversionAction::ExtractPc | ConversionAction::RebuildPc | ConversionAction::RecoverPc
        ) {
            let (Some(parameters), Some(pc_zip)) = (
                self.conversion.parameters.clone(),
                self.conversion.pc_zip.clone(),
            ) else {
                return;
            };
            let Some(choice) = self.conversion.selected_pc.clone() else {
                return;
            };
            let manual = matches!(action, ConversionAction::RecoverPc);
            let edited = if matches!(action, ConversionAction::RebuildPc) {
                let Some(path) = rfd::FileDialog::new()
                    .set_title("Choose the edited JSAV story copy")
                    .add_filter("Readable story slot", &["jsav"])
                    .pick_file()
                else {
                    return;
                };
                Some(path)
            } else {
                None
            };
            let output = if matches!(action, ConversionAction::ExtractPc) {
                rfd::FileDialog::new()
                    .add_filter("Readable story slot", &["jsav"])
                    .set_file_name(format!("{}.jsav", choice.name))
                    .save_file()
            } else {
                rfd::FileDialog::new()
                    .set_title("Save a rebuilt copy; the source ZIP stays intact")
                    .add_filter("PC port save ZIP", &["zip"])
                    .set_file_name("PC-save-edited.zip")
                    .save_file()
            };
            let Some(output) = output else {
                return;
            };
            self.start(
                ctx,
                "Verifying PC story and writing a local copy…",
                move || {
                    let parameters = Parameters::read(&parameters)?;
                    let slot = if manual || edited.is_some() {
                        crate::pc_port::rebuild(
                            &parameters,
                            &pc_zip,
                            &choice,
                            edited.as_deref(),
                            &output,
                        )?
                    } else {
                        crate::pc_port::extract(&parameters, &pc_zip, &choice, &output)?
                    };
                    Ok(Report::Files(
                        "Verified local copy.".into(),
                        Summary {
                            files: 1,
                            slots: vec![slot],
                        },
                    ))
                },
            );
            return;
        }
        let (Some(parameters), Some(xbox)) = (
            self.conversion.parameters.clone(),
            self.conversion.xbox.clone(),
        ) else {
            return;
        };
        let ps5 = self.conversion.ps5.clone();
        let dialog = rfd::FileDialog::new();
        let edited = if matches!(action, ConversionAction::EditXbox) {
            let Some(path) = rfd::FileDialog::new()
                .set_title("Choose the readable story copy exported from VIce")
                .add_filter("Readable story slot", &["jsav"])
                .pick_file()
            else {
                return;
            };
            Some(path)
        } else {
            None
        };
        let output = match action {
            ConversionAction::DecodeXbox => dialog
                .add_filter("Readable story slot", &["jsav"])
                .set_file_name("Xbox story copy.jsav")
                .save_file(),
            ConversionAction::PrepareXbox => dialog
                .set_title("Choose where to put the converted Xbox pair")
                .pick_folder(),
            ConversionAction::PreparePs5 => dialog
                .add_filter("PS5 provider workspace", &["zip"])
                .set_file_name("Converted PS5 story workspace.zip")
                .save_file(),
            ConversionAction::EditXbox => dialog
                .set_title("Choose where to put the edited Xbox pair")
                .pick_folder(),
            ConversionAction::SelectXbox(_) => return,
            ConversionAction::ExtractPc
            | ConversionAction::RebuildPc
            | ConversionAction::RecoverPc => unreachable!(),
        };
        let Some(output) = output else {
            return;
        };
        self.start(
            ctx,
            "Checking and writing a local story copy…",
            move || {
                let parameters = Parameters::read(&parameters)?;
                let result = match action {
                    ConversionAction::DecodeXbox => {
                        xbox_conversion::decode_xbox_folder(&parameters, &xbox, &output)
                            .map(|slot| (output, slot, 1))
                    }
                    ConversionAction::PrepareXbox => xbox_conversion::ps5_to_xbox(
                        &parameters,
                        ps5.as_deref()
                            .ok_or("Choose a PS5 export with its original sidecar.")?,
                        &xbox,
                        &output,
                    )
                    .map(|(path, slot)| (path, slot, 2)),
                    ConversionAction::PreparePs5 => xbox_conversion::xbox_to_ps5(
                        &parameters,
                        &xbox,
                        ps5.as_deref().ok_or("Choose a PS5 destination template.")?,
                        &output,
                    )
                    .map(|slot| (output, slot, 1)),
                    ConversionAction::EditXbox => xbox_conversion::write_edited_xbox(
                        &parameters,
                        &xbox,
                        edited.as_deref().ok_or("Choose a readable story copy.")?,
                        &output,
                    )
                    .map(|(path, slot)| (path, slot, 2)),
                    ConversionAction::SelectXbox(_) => {
                        return Err("Choose a conversion operation.".into());
                    }
                    ConversionAction::ExtractPc
                    | ConversionAction::RebuildPc
                    | ConversionAction::RecoverPc => unreachable!(),
                };
                let (path, slot, files) = result.map_err(|error| error.to_string())?;
                Ok(Report::Files(
                    format!("Verified local copy. {}", path.display()),
                    Summary {
                        files,
                        slots: vec![slot],
                    },
                ))
            },
        );
    }
}

