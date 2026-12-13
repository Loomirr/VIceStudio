//! One-protagonist appearance transfer. Never copy inventory GUIDs or entire
//! wardrobe tables between saves. A salon selection is a separate reference.
use super::*;

use crate::appearance::{barber, face_kits};
const STYLE: u32 = 0x68146fbf;
const DREADS: u32 = 0xc19cac13;
const STORY_VARIANT: u32 = 0x2750d0b2;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Import {
    look: Look,
    donor_style: Option<u32>,
    desired: Option<u32>,
    detached: bool,
}

fn caption(body: Body, style: Option<u32>) -> String {
    match style {
        None => "No salon override".into(),
        Some(DREADS) if body == Body::Jason => "Kodak dreads".into(),
        Some(k) => barber::scalp_name(body, k)
            .map(str::to_owned)
            .unwrap_or_else(|| format!("Style {k:08X}")),
    }
}

impl Import {
    fn read(source: &Save, body: Body) -> Result<Self, String> {
        let detached = prepare(source, body)?;
        let from = detached.as_ref().unwrap_or(source);
        let look = inspect(from, body)?;
        let donor_style = barber::current_item(from, body, STYLE)?;
        let desired = if presets::validate_import(from, &look)? {
            // The old Mandy export still contains Lucia's purchased hairstyle.
            None
        } else if look.head == presets::KB {
            // The same head ID appears in another look. inspect verifies the render entries.
            donor_style
                .filter(|&id| id == DREADS && look.name == "Kodak Black" && body == Body::Jason)
        } else {
            match donor_style {
                Some(id) if barber::scalp_name(body, id).is_none() => {
                    return Err(format!(
                        "Unrecognized donor hairstyle {id:08X}. Comparison only."
                    ));
                }
                other => other,
            }
        };
        Ok(Self {
            look,
            donor_style,
            desired,
            detached: detached.is_some(),
        })
    }

    fn stage(&self, save: &mut Save, expected: &Look, original_size: usize) -> Result<(), String> {
        let body = self.look.owner;
        if expected.owner != body || inspect(save, body)? != *expected {
            return Err("The selected character changed. Compare again.".into());
        }
        let mut trial = save.clone();
        let old = barber::current_item(save, body, STYLE)?;
        if old != self.desired {
            let kb = body == Body::Jason
                && expected.head == presets::KB
                && expected.name == "Kodak Black";
            if let Some(id) = old
                && barber::scalp_name(body, id).is_none()
                && !face_kits::is_scalp_style(id)
                && !(kb && id == DREADS)
            {
                return Err(format!(
                    "Unknown current hairstyle {id:08X}. No edits applied."
                ));
            }
            if let Some(id) = self.desired {
                if barber::scalp_name(body, id).is_none()
                    && !(id == DREADS
                        && body == Body::Jason
                        && self.look.head == presets::KB
                        && self.look.name == "Kodak Black")
                {
                    return Err("Unsupported hairstyle selection.".into());
                }
                barber::update_item(&mut trial, body, STYLE, id)?;
            } else {
                barber::clear_verified_scalp(&mut trial, body, kb)?;
            }
        }
        // Two earlier manual slots have an empty alternate story look. Keep
        // that list empty. Never fabricate a missing active variant.
        let mut compatible = self.look.clone();
        if !expected.fields.contains_key(&STORY_VARIANT) {
            compatible.fields.remove(&STORY_VARIANT);
        }
        let same = expected.fields.len() == compatible.fields.len()
            && expected
                .fields
                .iter()
                .all(|(k, (_, data))| compatible.fields.get(k).is_some_and(|(_, v)| v == data));
        if !same {
            apply_with_size(&mut trial, &compatible, original_size)?;
        } else if old == self.desired {
            return Err("The look and hairstyle already match.".into());
        }
        let check = inspect(&trial, body)?;
        if check.head != self.look.head
            || check.name != self.look.name
            || barber::current_item(&trial, body, STYLE)? != self.desired
        {
            return Err("Appearance or salon verification failed.".into());
        }
        if save.section_bodies().any(|(key, bytes)| {
            !matches!(key, APPEARANCE | 0xd3f59a5e) && trial.section_bytes(key) != Some(bytes)
        }) {
            return Err("An unrelated section changed.".into());
        }
        *save = trial;
        Ok(())
    }
}

fn inspect_slot(
    src: &Source,
    i: usize,
    original: &Save,
    body: Body,
    report: &mut Option<String>,
) -> Result<Import, String> {
    let d = Draft::load(src, i)?;
    *report = Some(reload::compare(original, &d.save, body).unwrap_or_else(|e| e));
    Import::read(&d.save, body)
}

#[allow(clippy::too_many_arguments)]
pub(super) fn show(
    ui: &mut egui::Ui,
    save: &mut Save,
    body: Body,
    linked: Option<&Save>,
    starting_slot: &[u8],
    current: Result<&Look, &String>,
    salon: &Result<Option<u32>, String>,
    source: &mut Option<Source>,
    donor: &mut Option<(Option<usize>, Import)>,
    report: &mut Option<String>,
    msg: &mut String,
) -> bool {
    let original = linked.unwrap_or(save);
    #[cfg(feature = "ui-capture")]
    if source.is_none()
        && let Some(path) = std::env::var_os("VICE_PREVIEW_LOOK_REFERENCE")
    {
        *source = Source::open(std::path::Path::new(&path)).ok();
        if let Some(src) = source.as_ref() {
            *donor = inspect_slot(src, 0, original, body, report)
                .map(|d| (Some(0), d))
                .ok();
        }
    }
    ui.horizontal_wrapped(|ui| {
        if ui.button("Use original slot").on_hover_text("Preview the character as saved when this slot was opened. Other draft edits stay in place.").clicked() {
            *donor=None;
            *report=None;
            msg.clear();
            match Save::load(starting_slot).and_then(|start|{
                *report=Some(reload::compare(original,&start,body).unwrap_or_else(|e|e));
                Import::read(&start,body)
            }){
                Ok(d)=>*donor=Some((None,d)),
                Err(e)=>*msg=e
            }
        }
        if ui.button("Choose save to compare…").clicked()
            && let Some(path) = rfd::FileDialog::new().pick_file()
        {
            *donor = None;
            *report = None;
            msg.clear();
            *source = match Source::open(&path) {
                Ok(s) if !s.sample => Some(s),
                Ok(_) => {
                    *msg = "Choose a decrypted game save.".into();
                    None
                }
                Err(e) => {
                    *msg = e;
                    None
                }
            };
        }
        ui.weak("For a reload check, open the edited ZIP first. Compare it with the new slot saved in-game.");
    });
    if let Err(error) = current {
        ui.colored_label(PINK, format!("Comparison only  ·  {error}"));
    }
    if let Some(src) = source.as_ref() {
        ui.horizontal_wrapped(|ui| {
            for (i, slot) in src.package.slots.iter().enumerate() {
                let when = slot
                    .timestamp
                    .and_then(|s| chrono::DateTime::from_timestamp(s, 0))
                    .map(|t| {
                        t.with_timezone(&chrono::Local)
                            .format("%b %d · %H:%M")
                            .to_string()
                    })
                    .unwrap_or_default();
                let title = format!(
                    "{}  ·  {}  {when}",
                    crate::privacy::slot(&slot.name),
                    slot.mission.as_deref().unwrap_or("Story save")
                );
                if ui
                    .selectable_label(donor.as_ref().is_some_and(|(n, _)| *n == Some(i)), title)
                    .on_hover_text(crate::privacy::label(&src.name,"Source selected"))
                    .clicked()
                {
                    *donor = None;
                    *report = None;
                    msg.clear();
                    match inspect_slot(src, i, original, body, report) {
                        Ok(d) => *donor = Some((Some(i), d)),
                        Err(e) => *msg = e,
                    }
                }
            }
        });
    }
    let own = matches!(donor, Some((None, _)));
    if let Some(text) = report.as_ref() {
        studio_ui::surface(12).show(ui, |ui| {
            ui.colored_label(
                ICE,
                if own {
                    "OPEN DRAFT   →   ORIGINAL SLOT"
                } else {
                    "OPEN DRAFT   →   REFERENCE"
                },
            );
            ui.label(text);
            ui.weak("These records cannot confirm the in-game appearance.");
        });
    }
    if let (Ok(before), Some((index, proposal))) = (current, donor.as_ref()) {
        let old = match salon {
            Ok(item) => *item,
            Err(e) => {
                ui.colored_label(PINK, e);
                return false;
            }
        };
        studio_ui::accent_card(ui, ICE, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.heading(format!("{}  →  {}", before.name, proposal.look.name));
                ui.colored_label(
                    ICE,
                    format!(
                        "{} worn pieces  ·  {} render slots",
                        proposal.look.pieces, proposal.look.cache
                    ),
                );
            });
            ui.horizontal_wrapped(|ui| {
                ui.label("Salon hairstyle");
                ui.colored_label(studio_ui::MUTED, caption(body, old));
                ui.label("→");
                ui.colored_label(PINK, caption(body, proposal.desired));
            });
            if proposal.donor_style != proposal.desired {
                ui.colored_label(
                    PINK,
                    format!(
                        "Skipping {} from the reference so it won’t override the NPC hair.",
                        caption(body, proposal.donor_style)
                    ),
                );
            }
            if proposal.detached {
                ui.label("The reference uses a named outfit. Only its separate worn record will be copied.");
            }
            ui.label("Copies the body, grooming kits, tattoos, worn items and render data. Keeps named outfits, the other character and separate dye and beard purchases.");
        });
        if ui
            .add(studio_ui::primary(if own {
                "Restore look to draft"
            } else {
                "Copy complete look to draft"
            }))
            .clicked()
        {
            let result = match index {
                Some(i) => source
                    .as_ref()
                    .ok_or_else(|| "Reference closed.".to_string())
                    .and_then(|s| Draft::load(s, *i))
                    .map(|d| d.save),
                None => Save::load(starting_slot),
            }
            .and_then(|d| Import::read(&d, body))
            .and_then(|fresh| {
                if fresh != *proposal {
                    return Err("The reference changed. Compare it again.".into());
                }
                fresh.stage(save, before, save.byte_len())
            });
            match result {
                Ok(()) => return true,
                Err(e) => *msg = e,
            }
        }
    }
    if !msg.is_empty() {
        ui.colored_label(PINK, &*msg);
    }
    false
}
