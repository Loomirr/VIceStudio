//! Same-model, same-character attachment copy. Never writes the donor.
use super::*;

const MAX_PARTS: usize = 32;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(in crate::armory) struct CopyParts {
    donor: u64,
    recipient: u64,
    donor_kit: u64,
    recipient_kit: u64,
    model: u32,
    count: usize,
    items: [u32; MAX_PARTS],
}

struct Line {
    label: String,
    skip: Option<&'static str>,
}

pub(super) struct CopyPreview {
    request: CopyParts,
    lines: Vec<Line>,
}

fn plan(view: &Armory, donor_id: u64, recipient_id: u64) -> Result<CopyPreview, String> {
    if donor_id == recipient_id {
        return Err("Choose two different weapon copies.".into());
    }
    let weapons = view.instances.as_ref().map_err(Clone::clone)?;
    let donor = weapons.iter().find(|w| w.guid == donor_id).ok_or("Donor is not owned.")?;
    let recipient = weapons.iter().find(|w| w.guid == recipient_id).ok_or("Recipient is not owned.")?;
    if donor.id != recipient.id {
        return Err("Choose two copies of the same weapon model.".into());
    }
    let mods = models().mods.iter().find(|m| m.gun == recipient.id)
        .ok_or("No recorded standard-kit attachments for this model.")?;
    let mut active = donor.components.iter().filter(|r| r.depth == 1 && r.installed());
    let donor_kit = active.next().ok_or("The donor has no active kit.")?;
    if active.next().is_some() {
        return Err("The donor does not have one unambiguous active kit.".into());
    }
    let recipient_kit = recipient.base(mods.kit)
        .filter(|kit| kit.installed())
        .ok_or("The recipient needs one active standard kit.")?;
    if recipient.components.iter().filter(|r| r.depth == 1 && r.installed()).count() != 1 {
        return Err("The recipient does not have one unambiguous active kit.".into());
    }
    let mut request = CopyParts {
        donor: donor.guid, recipient: recipient.guid, donor_kit: donor_kit.guid,
        recipient_kit: recipient_kit.guid, model: recipient.id, count: 0, items: [0; MAX_PARTS],
    };
    let active_parts: Vec<_> = donor.components.iter()
        .filter(|r| r.depth > 1 && r.installed()).collect();
    let mut lines = Vec::with_capacity(active_parts.len());
    for r in active_parts.iter().copied() {
        let exact = mods.items.iter().filter(|p| p.id == r.id);
        let mut exact = exact.peekable();
        let first = exact.next();
        let skip = if r.depth != 2 || r.parent != donor_kit.guid {
            Some("Nested component")
        } else if materials::is_surface_slot(r.slot)
            || labels().items.get(&r.id).is_some_and(|(kind, _)| kind != "attachment") {
            Some("Finish, camo, or non-attachment")
        } else if first.is_none_or(|p| p.slot != r.slot) || exact.peek().is_some() {
            Some("Not recorded for this model and slot")
        } else if r.quantity != 1 || active_parts.iter().filter(|p| {
            p.depth == 2 && p.parent == donor_kit.guid && (p.id == r.id || p.slot == r.slot)
        }).count() != 1 {
            Some("Ambiguous donor quantity or slot")
        } else if recipient.owns_part(recipient_kit.guid, r.id) {
            Some("Already owned")
        } else {
            if request.count == MAX_PARTS {
                return Err("Too many compatible choices for one draft update.".into());
            }
            request.items[request.count] = r.id;
            request.count += 1;
            None
        };
        lines.push(Line { label: r.label(), skip });
    }
    Ok(CopyPreview { request, lines })
}

pub(in crate::armory) fn apply_copy(save: &mut Save, owner: usize, request: CopyParts) -> Result<(), String> {
    let data = save.section_json(INV)?;
    let fresh = plan(&Armory::read(&data, owner)?, request.donor, request.recipient)?.request;
    if fresh != request || fresh.count == 0 {
        return Err("The copy preview is out of date or has no new compatible parts.".into());
    }
    let mut candidate = save.clone();
    for &part in &fresh.items[..fresh.count] {
        super::apply(&mut candidate, owner, Action::AddPart {
            instance: fresh.recipient, gun: fresh.model, part,
        })?;
    }
    *save = candidate;
    Ok(())
}

pub(super) fn show_donors(ui: &mut egui::Ui, view: &Armory, recipient: &WeaponInstance, blocked: bool)
    -> Option<CopyPreview> {
    let instances = view.instances.as_ref().ok()?;
    if !instances.iter().any(|w| w.guid != recipient.guid && w.id == recipient.id) {
        return None;
    }
    let mut preview = None;
    ui.collapsing("Copy compatible parts", |ui| {
        ui.weak("Select a donor. Parts are added as owned spares; the installed build does not change.");
        for (index, donor) in instances.iter().filter(|w| w.id == recipient.id).enumerate() {
            if donor.guid == recipient.guid {
                continue;
            }
            let kit = donor.components.iter().find(|r| r.depth == 1 && r.installed()).map(Component::label);
            let title = format!("Copy {} · {}", index + 1, kit.as_deref().unwrap_or("No active kit"));
            match plan(view, donor.guid, recipient.guid) {
                Ok(candidate) => {
                    if ui.add_enabled(!blocked, egui::Button::new(format!("Preview {title}"))).clicked() {
                        preview = Some(candidate);
                    }
                }
                Err(reason) => { ui.weak(format!("{title} · {reason}")); }
            }
        }
    });
    preview
}

impl CopyPreview {
    pub(super) fn confirm(&self, ui: &mut egui::Ui, blocked: bool) -> (Option<Action>, bool) {
        crate::studio_ui::accent_card(ui, crate::studio_ui::PINK, |ui| {
            ui.heading("Review compatible parts");
            ui.weak("The donor, active kit, finishes and shared locker won’t change.");
            if self.lines.is_empty() {
                ui.label("This active kit has no saved installed parts to copy.");
                ui.weak("A named kit can change a weapon's look without listing individual parts in the save.");
            } else if self.request.count == 0 {
                ui.label("There are no new compatible parts to add.");
            }
            egui::ScrollArea::vertical().id_salt("copy-parts-review").max_height(220.).show(ui, |ui| {
                for row in &self.lines {
                    ui.horizontal_wrapped(|ui| {
                        if let Some(reason) = row.skip {
                            ui.weak(format!("Skip · {}", row.label));
                            ui.weak(reason);
                        } else {
                            ui.label(format!("Add · {}", row.label));
                        }
                    });
                }
            });
            ui.horizontal_wrapped(|ui| {
                let apply = ui.add_enabled(!blocked && self.request.count != 0,
                    crate::studio_ui::primary(&format!("Add {} owned parts", self.request.count))).clicked();
                (apply.then_some(Action::CopyParts(self.request)), ui.button("Discard copy preview").clicked())
            }).inner
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn generic_copy_excludes_surface_slots_even_without_item_classification() {
        let newly_typed = [
            (0x5DD5E66D, 0x8CF182E6, 0x2B816636),
            (0x5EA6E528, 0x8CF182E6, 0xD2B0E851),
            (0x63701876, 0x06FF21B4, 0xDE512F86),
            (0x73C0E6BD, 0x8CF182E6, 0x697B255F),
        ];
        let mut found = Vec::new();
        let mut classified = 0;
        let mut surface_count = 0;
        let mut unclassified_native_channels = 0;
        for model in &models().mods {
            for part in &model.items {
                let kind = labels().items.get(&part.id).map(|(kind, _)| kind.as_str());
                let surface = materials::is_surface_slot(part.slot);
                surface_count += usize::from(surface);
                if kind.is_some_and(|kind| kind != "attachment") {
                    assert!(surface, "non-attachment in a generic copy slot");
                    classified += 1;
                }
                if surface {
                    if newly_typed.contains(&(model.gun, part.slot, part.id)) {
                        assert!(matches!(kind, Some("finish" | "camo")));
                        found.push((model.gun, part.slot, part.id));
                    } else if kind.is_none() {
                        unclassified_native_channels += 1;
                    }
                }
            }
        }
        found.sort_unstable();
        assert_eq!(surface_count, 101);
        assert_eq!(classified, 21);
        assert_eq!(unclassified_native_channels, 80);
        assert_eq!(found.as_slice(), &newly_typed[..]);
    }

    #[test]
    fn named_kit_without_saved_children_does_not_copy_inactive_standard_parts() {
        let (mut save, recipient, donor, _, model) = super::super::tests::two_copies();
        let picker = models().mods.iter().find(|m| m.gun == model).unwrap();
        let data = save.section_json(INV).unwrap();
        let view = Armory::read(&data, 1).unwrap();
        let owned = view.instances.as_ref().unwrap().iter().find(|w| w.guid == donor).unwrap();
        let inactive = owned.base(picker.kit).unwrap();
        assert!(!inactive.installed());
        let part = &picker.items[0];
        let path = format!("{PLAYERS}/1");
        let mut inv = data.pointer(&path).unwrap().clone();
        let (child, _) = view.next_guid(&data).unwrap();
        add_child(&mut inv, child, inactive.guid, part.id, part.slot, 1, true).unwrap();
        save.patch_section(INV, &[(&path, inv)]).unwrap();
        let view = Armory::read(&save.section_json(INV).unwrap(), 1).unwrap();
        let preview = plan(&view, donor, recipient).unwrap();
        assert!(preview.lines.is_empty());
        assert_eq!(preview.request.count, 0);
        let before = save.bytes();
        assert!(apply_copy(&mut save, 1, preview.request).is_err());
        assert_eq!(save.bytes(), before);
    }

    #[test]
    fn copy_parts_preview_revalidates_and_copies_only_missing_supported_rows() {
        let (mut save, recipient, donor, donor_kit, gun) = super::super::tests::two_copies();
        let mods = models().mods.iter().find(|m| m.gun == gun).unwrap();
        let original = save.section_json(INV).unwrap();
        let view = Armory::read(&original, 1).unwrap();
        let path = format!("{PLAYERS}/1");
        let mut inv = original.pointer(&path).unwrap().clone();
        let (first, _) = view.next_guid(&original).unwrap();
        let part_ids = [1359890015_u32, 3596545137];
        for (offset, id) in part_ids.into_iter().enumerate() {
            let part = mods.items.iter().find(|p| p.id == id).unwrap();
            add_child(&mut inv, first + offset as u64, donor_kit, part.id, part.slot, 1, true)
                .unwrap();
        }
        add_child(&mut inv, first + 2, donor_kit, 0x043DEDD7, 0x06ff21b4, 1, true).unwrap();
        let first_part = mods.items.iter().find(|part| part.id == part_ids[0]).unwrap();
        add_child(&mut inv, first + 3, first, first_part.id, first_part.slot, 1, true).unwrap();
        save.patch_section(INV, &[(&path, inv)]).unwrap();

        let before = save.clone();
        let view = Armory::read(&before.section_json(INV).unwrap(), 1).unwrap();
        assert!(plan(&view, donor, donor).is_err());
        assert!(plan(&view, recipient, donor).is_err(), "named recipient is not a standard kit");
        let preview = plan(&view, donor, recipient).unwrap();
        assert_eq!(preview.request.count, 2);
        assert_eq!(preview.request.items[..2], part_ids);
        assert!(preview.lines.iter().any(|r| r.skip == Some("Finish, camo, or non-attachment")));
        assert!(preview.lines.iter().any(|r| r.skip == Some("Nested component")));

        let add = |part| Action::AddPart { instance: recipient, gun, part };
        let mut expected = before.clone();
        super::super::apply(&mut expected, 1, add(part_ids[0])).unwrap();
        let mut stale = expected.clone();
        assert!(super::super::apply(&mut stale, 1, Action::CopyParts(preview.request)).is_err());
        assert_eq!(stale.bytes(), expected.bytes());
        super::super::apply(&mut expected, 1, add(part_ids[1])).unwrap();
        assert!(super::super::apply(&mut save, 0, Action::CopyParts(preview.request)).is_err());
        assert_eq!(save.bytes(), before.bytes());
        super::super::apply(&mut save, 1, Action::CopyParts(preview.request)).unwrap();
        let reopened = Save::load(&save.bytes()).unwrap();
        assert_eq!(reopened.bytes(), expected.bytes());
        let source = crate::session::Source::sample("Copy Parts test", &before.bytes()).unwrap();
        let mut draft = crate::session::Draft::load(&source, 0).unwrap();
        super::super::apply(&mut draft.save, 1, Action::CopyParts(preview.request)).unwrap();
        draft.changed();
        draft.undo().unwrap();
        assert_eq!(draft.save.bytes(), before.bytes());
    }

    // Keep physical instance identities private and use the real preview predicates.
    fn donor_readback(save: &Save, owner: usize, model: u32, named: u32) -> Result<Value, String> {
        let standard = models().mods.iter().find(|row| row.gun == model)
            .ok_or("No standard recipient picker for this model.")?.kit;
        if standard == named {
            return Err("Choose a nonstandard donor kit.".into());
        }
        let data = save.section_json(INV)?;
        let view = Armory::read(&data, owner)?;
        let instances = view.instances.as_ref().map_err(Clone::clone)?;
        let unique = |kit| -> Result<&WeaponInstance, String> {
            let mut candidates = instances.iter().filter(|weapon| {
                let mut active = weapon.components.iter().filter(|r| r.depth == 1 && r.installed());
                weapon.id == model && active.next().is_some_and(|row| row.id == kit)
                    && active.next().is_none()
            });
            let first = candidates.next().ok_or("A copy with the requested active kit is missing.")?;
            if candidates.next().is_some() {
                return Err("Multiple copies have the requested active kit; no match inferred.".into());
            }
            Ok(first)
        };
        let donor = unique(named)?;
        let recipient = unique(standard)?;
        let preview = plan(&view, donor.guid, recipient.guid)?;
        let installed = donor.components.iter().filter(|r| r.depth > 1 && r.installed());
        let observations: Vec<_> = installed.zip(&preview.lines).map(|(row, line)| json!({
            "item": format!("{:08X}", row.id),
            "slot": format!("{:08X}", row.slot),
            "depth": row.depth,
            "skip": line.skip,
        })).collect();
        Ok(json!({
            "model": format!("{model:08X}"),
            "donor_active_kit": format!("{named:08X}"),
            "recipient_active_kit": format!("{standard:08X}"),
            "observed_installed_rows": observations,
            "would_add_as_spares": preview.request.items[..preview.request.count].iter()
                .map(|id| format!("{id:08X}")).collect::<Vec<_>>(),
        }))
    }

    #[test]
    fn donor_readback_uses_saved_children_and_reports_no_instance_identifiers() {
        let (mut save, recipient, _, donor_kit, model) = super::super::tests::two_copies();
        let picker = models().mods.iter().find(|m| m.gun == model).unwrap();
        let data = save.section_json(INV).unwrap();
        let view = Armory::read(&data, 1).unwrap();
        let instance = view.instances.as_ref().unwrap().iter()
            .find(|w| w.guid == recipient).unwrap();
        let root = instance.base(picker.kit).unwrap();
        let named = view.instances.as_ref().unwrap().iter().flat_map(|w| &w.components)
            .find(|r| r.guid == donor_kit).unwrap().id;
        let empty = donor_readback(&save, 1, model, named).unwrap();
        assert_eq!(empty["observed_installed_rows"], json!([]));
        assert_eq!(empty["would_add_as_spares"], json!([]));
        assert!(donor_readback(&save, 1, model, picker.kit).is_err());
        let path = format!("{PLAYERS}/1");
        let mut player = data.pointer(&path).unwrap().clone();
        let (guid, _) = view.next_guid(&data).unwrap();
        let part = picker.items.iter().find(|p| p.id == 1359890015).unwrap();
        add_child(&mut player, guid, donor_kit, part.id, part.slot, 1, true).unwrap();
        save.patch_section(INV, &[(&path, player.clone())]).unwrap();
        let before = save.bytes();
        let observed = donor_readback(&save, 1, model, named).unwrap();
        assert_eq!(observed["would_add_as_spares"], json!([format!("{:08X}", part.id)]));
        assert_eq!(observed["observed_installed_rows"], json!([{
            "item": format!("{:08X}", part.id), "slot": format!("{:08X}", part.slot),
            "depth": 2, "skip": null,
        }]));
        assert_eq!(observed.as_object().unwrap().len(), 5);
        assert_eq!(save.bytes(), before);
        array_mut(&mut player[LISTS[0]], ITEM).unwrap()[root.index] = json!(named);
        save.patch_section(INV, &[(&path, player)]).unwrap();
        assert_eq!(donor_readback(&save, 1, model, named).unwrap_err(),
            "Multiple copies have the requested active kit; no match inferred.");
    }

    #[test]
    #[ignore = "Read-only local observation of a selected, readable JSAV copy."]
    fn local_named_donor_probe() {
        use std::{env, fs, io::Read};
        fn id(key: &str) -> u32 {
            let value = env::var(key).expect("Set the requested catalogue ID variables.");
            assert!(value.len() == 8 && value.bytes().all(|b| b.is_ascii_hexdigit()),
                "Use eight-digit hexadecimal catalogue IDs.");
            u32::from_str_radix(&value, 16).unwrap()
        }
        let owner = match env::var("VICE_DONOR_OWNER").as_deref() {
            Ok("lucia") => 0,
            Ok("jason") => 1,
            _ => panic!("Set VICE_DONOR_OWNER to lucia or jason."),
        };
        let path = env::var_os("VICE_DONOR_SLOT").expect("Select one local JSAV copy.");
        let file = fs::File::open(path).expect("Cannot open the selected slot.");
        let mut bytes = Vec::new();
        file.take(32 * 1024 * 1024 + 1).read_to_end(&mut bytes)
            .expect("Cannot read the selected slot.");
        let save = Save::load(&bytes).expect("Select a supported readable JSAV story slot.");
        let report = donor_readback(&save, owner, id("VICE_DONOR_MODEL"), id("VICE_DONOR_KIT"))
            .expect("Could not select one unambiguous donor and recipient.");
        println!("{report:#}");
    }

    #[test]
    fn pending_copy_locks_sibling_selection_and_only_updates_the_recipient() {
        let (mut start, recipient, donor, donor_kit, gun) = super::super::tests::two_copies();
        let path = format!("{PLAYERS}/1");
        let data = start.section_json(INV).unwrap();
        let view = Armory::read(&data, 1).unwrap();
        let (part_guid, _) = view.next_guid(&data).unwrap();
        let part = models().mods.iter().find(|m| m.gun == gun).unwrap()
            .items.iter().find(|p| p.id == 1359890015).unwrap();
        let mut inv = data.pointer(&path).unwrap().clone();
        add_child(&mut inv, part_guid, donor_kit, part.id, part.slot, 1, true).unwrap();

        // Clone the recipient's ordinary gun row with a new GUID for the third copy.
        // Only the first two copies need active kits for this preview.
        let sibling = part_guid + 1;
        let original_row = rows(&inv, 2).unwrap().iter().position(|r| r.guid == recipient).unwrap();
        let fields: Vec<_> = inv[LISTS[2]].as_object().unwrap().iter().map(|(key, column)| {
            let value = if key == GUID {
                json!(sibling as i64)
            } else {
                column.as_array().unwrap_or_else(|| column["$data"].as_array().unwrap())[original_row].clone()
            };
            (key.clone(), value)
        }).collect();
        let fields: Vec<_> = fields.iter().map(|(k, v)| (k.as_str(), v.clone())).collect();
        push_row(&mut inv, 2, &fields).unwrap();
        start.patch_section(INV, &[(&path, inv)]).unwrap();

        let mut expected = start.clone();
        super::super::apply(&mut expected, 1, Action::AddPart {
            instance: recipient, gun, part: part.id,
        }).unwrap();

        for width in [680., 1100.] {
            let mut save = start.clone();
            let mut panel = ArmoryPanel::default();
            panel.owner = 1;
            panel.weapons.selected = Some(recipient);
            let ctx = egui::Context::default();

            let render = |panel: &mut ArmoryPanel, save: &mut Save, events| {
                ctx.run(egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO, egui::vec2(width, 920.),
                    )),
                    events,
                    ..Default::default()
                }, |ctx| {
                    egui::CentralPanel::default().show(ctx, |ui| {
                        panel.show(ui, save);
                    });
                })
            };
            let click = |panel: &mut ArmoryPanel, save: &mut Save, label: &str| {
                let hits: Vec<_> = render(panel, save, vec![]).shapes.into_iter()
                    .filter_map(|r| {
                        let egui::Shape::Text(t) = r.shape else { return None; };
                        let pos = t.visual_bounding_rect().center();
                        (t.galley.text() == label && r.clip_rect.contains(pos)).then_some(pos)
                    })
                    .collect();
                assert_eq!(hits.len(), 1, "{label} should be visible at width {width}");
                let pos = hits[0];
                render(panel, save, vec![egui::Event::PointerMoved(pos)]);
                for pressed in [true, false] {
                    render(panel, save, vec![egui::Event::PointerButton {
                        pos, button: egui::PointerButton::Primary, pressed,
                        modifiers: egui::Modifiers::NONE,
                    }]);
                }
            };
            let sibling_label = format!("{} · copy 3", name(gun));
            let stage = |panel: &mut ArmoryPanel, save: &Save| {
                let view = Armory::read(&save.section_json(INV).unwrap(), 1).unwrap();
                assert_eq!(view.instances.as_ref().unwrap()[2].guid, sibling);
                panel.weapons.components.staged_copy = Some(plan(&view, donor, recipient).unwrap());
            };
            stage(&mut panel, &save);
            click(&mut panel, &mut save, &sibling_label);
            assert_eq!(panel.weapons.selected, Some(recipient));
            assert!(panel.has_pending());
            assert_eq!(save.bytes(), start.bytes());
            click(&mut panel, &mut save, "Discard copy preview");
            assert!(!panel.has_pending());
            assert_eq!(save.bytes(), start.bytes());

            // Sanity-check the same click can select the third copy once unlocked.
            click(&mut panel, &mut save, &sibling_label);
            assert_eq!(panel.weapons.selected, Some(sibling));
            panel.weapons.selected = Some(recipient);
            stage(&mut panel, &save);
            click(&mut panel, &mut save, "Add 1 owned parts");
            assert!(!panel.has_pending());
            assert_eq!(save.bytes(), expected.bytes());
        }
    }

}
