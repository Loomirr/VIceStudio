use crate::{
    studio_ui,
    xbox_asav::StorySlot,
    xbox_backup::{self, SlotDifference, Summary, VerifiedSlot},
};
use chrono::{Local, TimeZone, Utc};
use eframe::egui;
use std::{
    path::PathBuf,
    sync::mpsc::{self, Receiver, TryRecvError},
};

#[cfg(windows)]
#[path="xbox_desk.rs"]
mod desk;

enum Report {
    #[cfg(windows)]
    Download(std::sync::Arc<xbox_backup::Download>),
    #[cfg(windows)]
    Edit(Box<crate::session::Source>),
    Files(String, Summary),
    OpenedBackup(Summary, Vec<VerifiedSlot>),
    Comparison(Vec<SlotDifference>),
    #[cfg(windows)]
    XboxSelected(crate::xbox_conversion::XboxSelection),
    #[cfg(windows)]
    Sent(String),
}

type JobResult = Result<Report, String>;

#[derive(Default)]
pub(crate) struct Panel {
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

#[cfg(windows)]
impl Conversion {
    fn show(&mut self, ui: &mut egui::Ui) -> Option<ConversionAction> {
        let mut action = None;
        egui::CollapsingHeader::new("Local story conversion").default_open(false).show(ui, |ui| {
            ui.weak("Select a PC ZIP to list slots. Choose ASAV parameters to export or rebuild a copy.");
            if ui.button("Choose ASAV parameters…").clicked() {
                self.parameters = rfd::FileDialog::new()
                    .add_filter("ASAV parameters", &["json", "py", "txt"]).pick_file().or(self.parameters.take());
            }
            if self.parameters.is_none() && let Some(local)=std::env::current_exe().ok().and_then(|p|p.parent().map(|d|d.join("Local/ASAV-reference.txt"))) && local.is_file() && ui.button("Use local ASAV reference").clicked(){
                self.parameters=Some(local);
            }
            if self.parameters.is_some() {
                ui.weak("ASAV parameter file selected");
            }
            ui.separator();
            ui.strong("PC port • VIctory ZIP");
            if ui.button("Choose a PC port save ZIP…").clicked() && let Some(path)=rfd::FileDialog::new().add_filter("PC port save ZIP",&["zip"]).pick_file(){
                self.pc_zip=Some(path.clone());self.selected_pc=None;
                self.pc_slots=match crate::pc_port::list(&path){
                    Ok(rows)=>{if rows.len()==1{self.selected_pc=Some(rows[0].clone());}ResultSlots(rows,String::new())},
                    Err(e)=>ResultSlots(vec![],e),
                };
            }
            if let Some(zip)=&self.pc_zip {ui.weak(crate::privacy::path(zip));}
            if !self.pc_slots.1.is_empty(){ui.label(crate::privacy::message(&self.pc_slots.1));}
            for slot in &self.pc_slots.0{
                ui.selectable_value(&mut self.selected_pc,Some(slot.clone()),format!("{} · {} · {:.2}%",slot.name,slot.mission,slot.percent));
            }
            let pc_ready=self.parameters.is_some() && self.selected_pc.is_some();
            ui.horizontal_wrapped(|ui| {
                if ui.add_enabled(pc_ready,egui::Button::new("Export PC slot as JSAV…")).clicked(){action=Some(ConversionAction::ExtractPc);}
                if ui.add_enabled(pc_ready,egui::Button::new("Rebuild PC ZIP from edited JSAV…")).clicked(){action=Some(ConversionAction::RebuildPc);}
                if ui.add_enabled(pc_ready && self.selected_pc.as_ref().is_some_and(|s|s.autosave),egui::Button::new("Copy autosave to free manual slot…")).clicked(){action=Some(ConversionAction::RecoverPc);}
            });
            ui.weak("Importing a PC ZIP can replace the entire save set. Back up the current profile first.");
            ui.separator();
            if ui.button("Choose an Xbox slot folder…").clicked()
                && let Some(folder) = rfd::FileDialog::new().pick_folder()
            {
                self.xbox = None;
                action = Some(ConversionAction::SelectXbox(folder));
            }
            if let Some(selected) = &self.xbox {
                ui.weak(crate::privacy::path(&selected.folder));
                ui.horizontal_wrapped(|ui| slot_row(ui, &selected.info));
            }
            if ui.button("Choose a PS5 slot ZIP…").clicked() {
                self.ps5 = rfd::FileDialog::new().add_filter("Readable PS5 export", &["zip"])
                    .pick_file().or(self.ps5.take());
            }
            if let Some(zip) = &self.ps5 {
                ui.weak(crate::privacy::path(&zip));
            }
            let xbox_ready = self.parameters.is_some() && self.xbox.is_some();
            let both_ready = xbox_ready && self.ps5.is_some();
            ui.horizontal_wrapped(|ui| {
                for (enabled, label, command) in [
                    (xbox_ready, "Export readable Xbox slot…", ConversionAction::DecodeXbox),
                    (xbox_ready, "Write edited Xbox copy…", ConversionAction::EditXbox),
                    (both_ready, "Prepare PS5 → Xbox…", ConversionAction::PrepareXbox),
                    (both_ready, "Prepare Xbox → PS5…", ConversionAction::PreparePs5),
                ] {
                    if ui.add_enabled(enabled, egui::Button::new(label)).clicked() {
                        action = Some(command);
                    }
                }
            });
        });
        action
    }
}

impl Panel {
    fn start(
        &mut self,
        ctx: &egui::Context,
        label: &'static str,
        job: impl FnOnce() -> JobResult + Send + 'static,
    ) {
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
                Ok(Ok(Report::Sent(message))) => {
                    self.worker = None;
                    self.desk.sent(message);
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
                    if result.is_err() && !self.desk.cloud_job { self.conversion.parameters = None; }
                    #[cfg(windows)]
                    { self.desk.cloud_job = false; }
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

        ui.colored_label(
            crate::studio_ui::ICE,
            "VIce edits local copies. On Windows it can also download and send Xbox cloud saves through the Xbox app (experimental).",
        );
        ui.add_space(12.0);
        ui.add_enabled_ui(self.worker.is_none(), |ui| {
            #[cfg(windows)]
            self.xbox_workflow(ui);
            #[cfg(windows)]
            if let Some(action) = self.conversion.show(ui) {
                self.start_conversion(ui.ctx(), action);
            }

            studio_ui::surface(16).show(ui, |ui| {
                ui.set_min_width(ui.available_width());
                ui.heading("Create a backup");
                ui.weak("Use the original download folder or a folder with Save Game Data and Save Game Header for each story slot.");
                ui.add_space(6.0);
                ui.horizontal_wrapped(|ui| {
                    if ui.button("Choose Xbox save folder…").clicked()
                        && let Some(folder) = rfd::FileDialog::new().pick_folder()
                    {
                        self.source = Some(folder.clone());
                        self.start(ui.ctx(), "Checking source files…", move || {
                            xbox_backup::inspect(&folder).map(|summary| Report::Files("Source files checked.".into(), summary)).map_err(|error| error.to_string())
                        });
                    }
                    if ui.add_enabled(self.source.is_some(), studio_ui::primary("Create backup ZIP…")).clicked()
                        && let Some(folder) = self.source.clone()
                    {
                        let suggested = format!("VIce-Xbox-{}.zip", Local::now().format("%Y%m%d-%H%M%S"));
                        if let Some(output) = rfd::FileDialog::new().add_filter("ZIP backup", &["zip"]).set_file_name(suggested).save_file() {
                            self.start(ui.ctx(), "Writing and verifying backup…", move || {
                                xbox_backup::backup(&folder, &output)
                                    .map(|summary| Report::Files(format!("Backup verified. {}", output.display()), summary))
                                    .map_err(|error| error.to_string())
                            });
                        }
                    }
                });
                if let Some(folder) = &self.source { ui.weak(crate::privacy::path(&folder)); }
            });
            ui.add_space(10.0);
            studio_ui::surface(16).show(ui, |ui| {
                ui.set_min_width(ui.available_width());
                ui.heading("Verify or restore");
                ui.weak("Restore creates a separate local copy. Console sync is a separate step.");
                ui.add_space(6.0);
                ui.horizontal_wrapped(|ui| {
                    if ui.button("Open backup ZIP…").clicked()
                        && let Some(path) = rfd::FileDialog::new().add_filter("ZIP backup", &["zip"]).pick_file()
                    {
                        self.archive = Some(path.clone());
                        self.start(ui.ctx(), "Verifying backup…", move || {
                            xbox_backup::verify(&path).map(|(summary, slots)| Report::OpenedBackup(summary, slots)).map_err(|error| error.to_string())
                        });
                    }
                    if ui.add_enabled(self.archive.is_some() && self.source.is_some(), egui::Button::new("Compare with selected folder")).clicked()
                        && let (Some(path), Some(folder)) = (self.archive.clone(), self.source.clone())
                    {
                        self.start(ui.ctx(), "Comparing verified story slots…", move || {
                            xbox_backup::compare(&path, &folder).map(Report::Comparison).map_err(|error| error.to_string())
                        });
                    }
                    if ui.add_enabled(self.archive.is_some(), studio_ui::primary("Restore to new folder…")).clicked()
                        && let Some(path) = self.archive.clone()
                        && let Some(parent) = rfd::FileDialog::new().set_title("Choose where to put the restored Xbox folder").pick_folder()
                    {
                        self.start(ui.ctx(), "Restoring and verifying files…", move || {
                            xbox_backup::restore(&path, &parent)
                                .map(|(folder, summary)| Report::Files(format!("Restored and verified. {}", folder.display()), summary))
                                .map_err(|error| error.to_string())
                        });
                    }
                });
                if let Some(path) = &self.archive { ui.weak(crate::privacy::path(&path)); }
            });
        });
        ui.add_space(12.0);
        if let Some((label, _)) = &self.worker {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label(*label);
            });
        }
        let mut recover = None;
        match &self.result {
            Some(Ok(Report::Files(message, summary))) => show_summary(ui, message, summary),
            Some(Ok(Report::OpenedBackup(summary, slots))) => {
                show_file_count(ui, "Backup verified.", summary);
                for slot in slots {
                    ui.horizontal_wrapped(|ui| {
                        slot_row(ui, &slot.slot);
                        ui.push_id(&slot.slot.name, |ui| {
                            if ui.button("Recover this slot…").clicked() {
                                recover = Some(slot.clone());
                            }
                        });
                    });
                }
            }
            Some(Ok(Report::Comparison(differences))) => show_comparison(ui, differences),
            #[cfg(windows)]
            Some(Ok(Report::XboxSelected(_) | Report::Download(_) | Report::Edit(_) | Report::Sent(_))) => {}
            Some(Err(message)) => {
                ui.colored_label(studio_ui::PINK, crate::privacy::message(message));
            }
            None => {}
        }
        if let (Some(slot), Some(path)) = (recover, self.archive.clone())
            && let Some(parent) = rfd::FileDialog::new()
                .set_title("Choose where to recover the selected Xbox story slot")
                .pick_folder()
        {
            self.start(ui.ctx(), "Recovering the selected slot…", move || {
                xbox_backup::recover_slot(&path, &parent, &slot)
                    .map(|(folder, summary)| {
                        Report::Files(
                            format!("Story slot recovered. {}", folder.display()),
                            summary,
                        )
                    })
                    .map_err(|error| error.to_string())
            });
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
                            indexed: false,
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
                        indexed: false,
                    },
                ))
            },
        );
    }
}

fn show_summary(ui: &mut egui::Ui, message: &str, summary: &Summary) {
    show_file_count(ui, message, summary);
    for slot in &summary.slots {
        ui.horizontal_wrapped(|ui| slot_row(ui, slot));
    }
}

fn show_file_count(ui: &mut egui::Ui, message: &str, summary: &Summary) {
    ui.strong(crate::privacy::message(message));
    let scope = if summary.indexed {
        "Original download"
    } else {
        "Story files"
    };
    ui.weak(format!(
        "{scope} · {} files · {} story slots",
        summary.files,
        summary.slots.len()
    ));
}

fn slot_row(ui: &mut egui::Ui, slot: &StorySlot) {
    ui.colored_label(studio_ui::ICE, slot_name(slot));
    ui.label(&slot.mission);
    ui.weak(slot_details(slot));
}

fn slot_name(slot: &StorySlot) -> &str {
    if slot.autosave {
        "Autosave"
    } else {
        &slot.name
    }
}

fn slot_details(slot: &StorySlot) -> String {
    let stamp = i64::try_from(slot.when)
        .ok()
        .and_then(|secs| Utc.timestamp_opt(secs, 0).single())
        .map(|time| {
            time.with_timezone(&Local)
                .format("%b %d, %Y · %H:%M")
                .to_string()
        })
        .unwrap_or_else(|| "Time unavailable".into());
    format!("{:.1}% · {stamp}", slot.percent)
}

fn show_comparison(ui: &mut egui::Ui, differences: &[SlotDifference]) {
    ui.strong("Verified story-slot comparison");
    for difference in differences {
        let (status, backup, current) = match difference {
            SlotDifference::Same(slot) => ("Identical", Some(slot), None),
            SlotDifference::Changed { backup, current } => {
                ("Different bytes", Some(backup), Some(current))
            }
            SlotDifference::BackupOnly(slot) => ("Only in backup", Some(slot), None),
            SlotDifference::CurrentOnly(slot) => ("Only in folder", None, Some(slot)),
        };
        let slot = backup.or(current).unwrap();
        studio_ui::surface(10).show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.horizontal_wrapped(|ui| {
                ui.colored_label(studio_ui::ICE, slot_name(slot));
                ui.strong(status);
            });
            if matches!(difference, SlotDifference::Changed { .. }) {
                for (label, slot) in [("Backup", backup), ("Folder", current)] {
                    let slot = slot.unwrap();
                    ui.label(format!(
                        "{label} · {} · {}",
                        slot.mission,
                        slot_details(slot)
                    ));
                }
            } else {
                ui.weak(format!("{} · {}", slot.mission, slot_details(slot)));
            }
        });
        ui.add_space(5.0);
    }
}
