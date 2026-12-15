//! Read-only export. Only bundled names, game keys and progress flags leave the editor.
use crate::{save::Save, stats::Table};
use eframe::egui;
use std::{io::Write, path::Path};

#[derive(serde::Serialize)]
pub(crate) struct Row {
    category: &'static str,
    id: String,
    name: String,
    status: &'static str,
    done: Option<bool>,
}

impl Row {
    pub(crate) fn new(
        category: &'static str,
        id: u32,
        name: &str,
        status: &'static str,
        done: Option<bool>,
    ) -> Self {
        Self {
            category,
            id: format!("0x{id:08X}"),
            name: name.into(),
            status,
            done,
        }
    }
}

fn cell(s: &str) -> String {
    let prefix = if s.trim_start().starts_with(['=', '+', '-', '@']) {
        "'"
    } else {
        ""
    };
    format!("\"{prefix}{}\"", s.replace('"', "\"\""))
}

fn encode(rows: &[Row], format: &str) -> Result<Vec<u8>, &'static str> {
    if format == "json" {
        return serde_json::to_vec_pretty(rows).map_err(|_| "Could not encode this checklist.");
    }
    let mut csv = String::from("\u{feff}category,id,name,status,done\r\n");
    for r in rows {
        let flag = match r.done {
            Some(true) => "true",
            Some(false) => "false",
            None => "",
        };
        csv.push_str(
            &[
                cell(r.category),
                cell(&r.id),
                cell(&r.name),
                cell(r.status),
                flag.into(),
            ]
            .join(","),
        );
        csv.push_str("\r\n");
    }
    Ok(csv.into_bytes())
}

fn write(path: &Path, format: &str, rows: &[Row]) -> Result<(), &'static str> {
    if !matches!(format, "csv" | "json")
        || !path
            .extension()
            .is_some_and(|ext| ext.eq_ignore_ascii_case(format))
    {
        return Err("Keep the selected checklist file extension.");
    }
    let bytes = encode(rows, format)?;
    let mut tmp = tempfile::NamedTempFile::new_in(path.parent().ok_or("Choose a folder.")?)
        .map_err(|_| "Cannot create a file in this folder.")?;
    tmp.write_all(&bytes)
        .and_then(|_| tmp.as_file().sync_all())
        .map_err(|_| "Could not write the checklist.")?;
    tmp.persist_noclobber(path)
        .map_err(|_| "Choose a new name in a writable folder.")?;
    Ok(())
}

#[derive(Default)]
pub(crate) struct Panel {
    remaining: bool,
    feedback: String,
}

impl Panel {
    pub(crate) fn show(&mut self, ui: &mut egui::Ui, save: &Save) {
        ui.collapsing("Export progress checklist", |ui| {
            ui.weak("Stunts, basketball and collectibles from your current draft. Unknown progress stays marked separately.");
            ui.horizontal_wrapped(|ui| {
                ui.checkbox(&mut self.remaining,"Only unfinished items");
                for (title,format) in [("Save CSV","csv"),("Save JSON","json")] {
                    if ui.button(title).clicked() {
                        self.feedback = self.export(save,format).unwrap_or_else(str::to_owned);
                    }
                }
            });
            if !self.feedback.is_empty() {ui.label(&self.feedback);}
        });
    }
    fn export(&self, save: &Save, format: &str) -> Result<String, &'static str> {
        let stats = Table::read(save).map_err(|_| "Could not read progress from this slot.")?;
        let mut rows = Vec::new();
        let mut skipped = Vec::new();
        for (name, group) in [
            ("stunts", crate::stunts::checklist(&stats)),
            ("basketball", crate::hoops::checklist(save, &stats)),
            ("collectibles", crate::collectibles::checklist(save, &stats)),
        ] {
            match group {
                Ok(items) => rows.extend(items),
                Err(_) => skipped.push(name),
            }
        }
        if rows.is_empty() {
            return Err("No supported progress records found.");
        }
        if self.remaining {
            rows.retain(|r| r.done == Some(false));
        }
        let note = if skipped.is_empty() {
            String::new()
        } else {
            format!(" · Could not read {}", skipped.join(", "))
        };
        if rows.is_empty() {
            return Ok(format!("No confirmed unfinished items{note}"));
        }
        let Some(path) = rfd::FileDialog::new()
            .set_title("Save progress checklist")
            .add_filter("Checklist", &[format])
            .set_file_name(format!("VIce-checklist.{format}"))
            .save_file()
        else {
            return Ok(String::new());
        };
        write(&path, format, &rows)?;
        Ok(format!("Exported {} rows{note}", rows.len()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn preserves_unknowns_and_escapes_csv() {
        let rows = [Row::new(
            "Books",
            12,
            "=test, \"a\"",
            "Absent from save",
            None,
        )];
        let doc: serde_json::Value =
            serde_json::from_slice(&encode(&rows, "json").unwrap()).unwrap();
        assert!(doc[0]["done"].is_null());
        assert_eq!(doc[0]["id"], "0x0000000C");
        assert_eq!(doc[0].as_object().unwrap().len(), 5);
        let text = String::from_utf8(encode(&rows, "csv").unwrap()).unwrap();
        assert!(text.contains("\"'=test, \"\"a\"\"\""));
        assert!(text.ends_with(",\r\n"));
    }
    #[test]
    fn never_overwrites_saves_or_previous_reports() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("report.csv");
        assert!(write(&p.with_extension("sav"), "csv", &[]).is_err());
        write(&p, "csv", &[]).unwrap();
        assert!(write(&p, "csv", &[]).is_err());
    }
}
