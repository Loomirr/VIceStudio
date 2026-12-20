//! Same-model, same-character attachment copy. Never writes the donor.
use super::super::{spare_menu::PaletteAccess, spares};
use super::*;
use std::collections::BTreeSet;

const MAX_PARTS: usize = 32;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(in crate::armory) struct CopyParts {
    owner: usize,
    selected: u32,
    experimental: u32,
    donor: u64,
    recipient: u64,
    donor_kit: u64,
    recipient_kit: u64,
    model: u32,
    count: usize,
    items: [u32; MAX_PARTS],
    slots: [u32; MAX_PARTS],
    donor_rows: [u64; MAX_PARTS],
}

struct Line {
    label: String,
    bit: u32,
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
    let catalogue = spares::menu()?;
    let scope = catalogue.stock_scope(recipient.id)
        .ok_or("No verified stock-kit attachments for this model.")?;
    let mut active = donor.components.iter().filter(|r| r.depth == 1 && r.installed());
    let donor_kit = active.next().ok_or("The donor has no active kit.")?;
    if active.next().is_some() {
        return Err("The donor does not have one unambiguous active kit.".into());
    }
    let recipient_kit = recipient.spare_base(scope.kit)
        .filter(|kit| kit.installed())
        .ok_or("The recipient needs one active standard kit.")?;
    if recipient.components.iter().filter(|r| r.depth == 1 && r.installed()).count() != 1 {
        return Err("The recipient does not have one unambiguous active kit.".into());
    }
    let mut request = CopyParts {
        owner: view.owner, selected: 0, experimental: 0,
        donor: donor.guid,
        recipient: recipient.guid,
        donor_kit: donor_kit.guid,
        recipient_kit: recipient_kit.guid,
        model: recipient.id,
        count: 0,
        items: [0; MAX_PARTS],
        slots: [0; MAX_PARTS],
        donor_rows: [0; MAX_PARTS],
    };
    let no_owned_filter = BTreeSet::new();
    let active_parts: Vec<_> = donor.components.iter()
        .filter(|r| r.depth > 1 && r.installed()).collect();
    let mut lines = Vec::with_capacity(active_parts.len());
    for r in active_parts.iter().copied() {
        let provisional = catalogue.confirm_experimental(scope, r.id, r.slot, &no_owned_filter).ok();
        let mut bit = 0;
        let skip = if r.depth != 2 || r.parent != donor_kit.guid {
            Some("Nested component")
        } else if materials::is_surface_slot(r.slot)
            || labels().items.get(&r.id).is_some_and(|(kind, _)| kind != "attachment") {
            Some("Finish, camo, or non-attachment")
        } else if provisional.is_none() && catalogue.lookup_exact(scope, r.id, &no_owned_filter, PaletteAccess::Hidden)?
            .is_none_or(|part| part.choice.slot != r.slot)
        {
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
            bit = 1u32 << request.count;
            if provisional.is_some() { request.experimental |= bit; }
            else { request.selected |= bit; }
            request.items[request.count] = r.id;
            request.slots[request.count] = r.slot;
            request.donor_rows[request.count] = r.guid;
            request.count += 1;
            None
        };
        let label = match provisional {
            Some(m) => format!("{} · {} · experimental",r.label(),spares::readable(&m.title)),
            None => r.label(),
        };
        lines.push(Line { label, skip, bit });
    }
    Ok(CopyPreview { request, lines })
}

pub(in crate::armory) fn apply_copy(save: &mut Save, owner: usize, request: CopyParts) -> Result<(), String> {
    let data = save.section_json(INV)?;
    let mut fresh = plan(&Armory::read(&data, owner)?, request.donor, request.recipient)?.request;
    let eligible = fresh.selected | fresh.experimental;
    if request.selected == 0 || request.selected & !eligible != 0 {
        return Err("Choose one or more available parts.".into());
    }
    fresh.selected = request.selected;
    if fresh != request || fresh.count == 0 {
        return Err("The copy preview is out of date or has no new compatible parts.".into());
    }
    let mut candidate = save.clone();
    for i in 0..fresh.count {
        let bit = 1u32 << i;
        if fresh.selected & bit == 0 { continue; }
        let (item,slot)=(fresh.items[i],fresh.slots[i]);
        super::apply(&mut candidate, owner, Action::Spare(spares::Request {
            owner,
            instance: fresh.recipient,
            gun: fresh.model,
            root: fresh.recipient_kit,
            item,
            slot,
            route: if fresh.experimental & bit != 0 { spares::Route::Mount } else { spares::Route::Stock },
        }))?;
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
    pub(super) fn confirm(&mut self, ui: &mut egui::Ui, blocked: bool) -> (Option<Action>, bool) {
        crate::studio_ui::accent_card(ui, crate::studio_ui::PINK, |ui| {
            ui.heading("Review compatible parts");
            ui.weak("The donor, active kit, finishes and shared locker won’t change.");
            if self.request.experimental != 0 {
                ui.weak("Experimental parts start unchecked. They may disappear in game. Select one to use its donor position.");
            }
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
                            let mut include = self.request.selected & row.bit != 0;
                            if ui.add_enabled(!blocked,egui::Checkbox::new(&mut include,&row.label)).changed(){
                                self.request.selected ^= row.bit;
                            }
                        }
                    });
                }
            });
            ui.horizontal_wrapped(|ui| {
                let count=self.request.selected.count_ones();
                let verb=if self.request.selected & self.request.experimental != 0 {"Confirm experimental copy"}else{"Add spares"};
                let apply = ui.add_enabled(!blocked && count != 0,
                    crate::studio_ui::primary(&format!("{verb} · {count}"))).clicked();
                (apply.then_some(Action::CopyParts(self.request)), ui.button("Discard copy preview").clicked())
            }).inner
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use super::super::tests as fixtures;

    #[test]
    fn generic_copy_excludes_native_surface_slots_even_without_item_classification() {
        let (mut save, recipient, donor, donor_kit, model) = fixtures::two_copies();
        let scope = fixtures::stock_scope(model);
        let menu = spares::menu().unwrap();
        let owned = BTreeSet::new();
        let actual_palette = fixtures::menu_choices(scope, &owned, PaletteAccess::Experimental,
            |key| matches!(key, super::super::super::spare_menu::SectionKey::Palette(_)));
        assert!(!actual_palette.is_empty());
        let mut palette_by_slot = std::collections::BTreeMap::new();
        for part in actual_palette {
            assert!(materials::is_surface_slot(part.slot));
            assert!(menu.confirm_palette(scope, part.item, part.slot, &owned).is_ok());
            assert!(menu.lookup_exact(scope, part.item, &owned, PaletteAccess::Hidden).unwrap().is_none());
            palette_by_slot.entry(part.slot).or_insert(part.item);
        }
        let channels: Vec<Value> =
            serde_json::from_str(include_str!("../assets/palette-channels.json")).unwrap();
        let protected: BTreeSet<_> = channels.iter().map(|channel| word(&channel["slot"]).unwrap())
            .chain([0x8CF182E6, 0x06FF21B4]).collect();
        assert_eq!(protected.len(), 14);
        assert!(palette_by_slot.keys().all(|slot| protected.contains(slot)));

        let path = format!("{PLAYERS}/1");
        let inv = save.section_json(INV).unwrap();
        let view = Armory::read(&inv, 1).unwrap();
        let mut player = inv.pointer(&path).unwrap().clone();
        let (first, _) = view.next_guid(&inv).unwrap();
        let mut offset = 0;
        for (index, &slot) in protected.iter().enumerate() {
            let unclassified = u32::MAX - index as u32;
            assert!(!labels().items.contains_key(&unclassified));
            for item in [Some(unclassified), palette_by_slot.get(&slot).copied()].into_iter().flatten() {
                add_child(&mut player, first + offset, donor_kit, item, slot, 1, true).unwrap();
                offset += 1;
            }
        }
        save.patch_section(INV, &[(&path, player)]).unwrap();
        let view = Armory::read(&save.section_json(INV).unwrap(), 1).unwrap();
        let preview = plan(&view, donor, recipient).unwrap();
        assert_eq!(preview.lines.len(), offset as usize);
        assert!(preview.lines.iter().all(|line|
            line.bit == 0 && line.skip == Some("Finish, camo, or non-attachment")));
        assert_eq!((preview.request.count, preview.request.selected, preview.request.experimental), (0, 0, 0));
        let before = save.bytes();
        assert!(apply_copy(&mut save, 1, CopyParts { selected: 1, ..preview.request }).is_err());
        assert_eq!(save.bytes(), before);
    }

    #[test]
    fn named_kit_without_saved_children_does_not_copy_inactive_standard_parts() {
        let (mut save, recipient, donor, _, model) = fixtures::two_copies();
        let scope = fixtures::stock_scope(model);
        let data = save.section_json(INV).unwrap();
        let view = Armory::read(&data, 1).unwrap();
        let owned = view.instances.as_ref().unwrap().iter().find(|w| w.guid == donor).unwrap();
        let inactive = owned.base(scope.kit).unwrap();
        assert!(!inactive.installed());
        let part = fixtures::stock_choices(owned)[0];
        let path = format!("{PLAYERS}/1");
        let mut inv = data.pointer(&path).unwrap().clone();
        let (child, _) = view.next_guid(&data).unwrap();
        add_child(&mut inv, child, inactive.guid, part.item, part.slot, 1, true).unwrap();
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
        let (mut save, recipient, donor, donor_kit, _) = fixtures::two_copies();
        let original = save.section_json(INV).unwrap();
        let view = Armory::read(&original, 1).unwrap();
        let path = format!("{PLAYERS}/1");
        let mut inv = original.pointer(&path).unwrap().clone();
        let (first, _) = view.next_guid(&original).unwrap();
        let stock = view.instances.as_ref().unwrap().iter().find(|w| w.guid == recipient).unwrap();
        let choices = transferable(stock);
        let first_part = choices[0];
        let other_part = choices.iter().copied().find(|part| part.slot != first_part.slot).unwrap();
        let parts = [first_part, other_part];
        let part_ids = parts.map(|part| part.item);
        for (offset, part) in parts.into_iter().enumerate() {
            add_child(&mut inv, first + offset as u64, donor_kit, part.item, part.slot, 1, true)
                .unwrap();
        }
        add_child(&mut inv, first + 2, donor_kit, 0x043DEDD7, 0x06ff21b4, 1, true).unwrap();
        add_child(&mut inv, first + 3, first, first_part.item, first_part.slot, 1, true).unwrap();
        save.patch_section(INV, &[(&path, inv)]).unwrap();

        let before = save.clone();
        let view = Armory::read(&before.section_json(INV).unwrap(), 1).unwrap();
        assert!(plan(&view, donor, donor).is_err());
        assert!(plan(&view, recipient, donor).is_err(), "named recipient is not a standard kit");
        let preview = plan(&view, donor, recipient).unwrap();
        assert_eq!(preview.request.count, 2);
        assert_eq!(preview.request.items[..2], part_ids);
        assert_eq!(preview.request.selected,3);
        for bad in [CopyParts{selected:0,..preview.request}, CopyParts{selected:4,..preview.request},
            CopyParts{experimental:1,..preview.request},CopyParts{donor_rows:[0;MAX_PARTS],..preview.request}] {
            assert!(apply_copy(&mut save,1,bad).is_err());
            assert_eq!(save.bytes(),before.bytes());
        }
        let mut subset=before.clone();
        apply_copy(&mut subset,1,CopyParts{selected:2,..preview.request}).unwrap();
        let mut single=before.clone();
        super::super::apply(&mut single,1,Action::Spare(fixtures::stock_request(stock, other_part))).unwrap();
        assert_eq!(subset.bytes(),single.bytes());
        assert!(preview.lines.iter().any(|r| r.skip == Some("Finish, camo, or non-attachment")));
        assert!(preview.lines.iter().any(|r| r.skip == Some("Nested component")));

        let add = |part| Action::Spare(fixtures::stock_request(stock, part));
        let mut expected = before.clone();
        super::super::apply(&mut expected, 1, add(first_part)).unwrap();
        let mut stale = expected.clone();
        assert!(super::super::apply(&mut stale, 1, Action::CopyParts(preview.request)).is_err());
        assert_eq!(stale.bytes(), expected.bytes());
        super::super::apply(&mut expected, 1, add(other_part)).unwrap();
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

    fn transferable(weapon: &WeaponInstance) -> Vec<&'static super::super::super::spare_menu::Choice> {
        fixtures::stock_choices(weapon).into_iter().filter(|part|
            !materials::is_surface_slot(part.slot)
            && labels().items.get(&part.item).is_none_or(|(kind, _)| kind == "attachment")
        ).collect()
    }

    // Keep physical instance identities private and use the real preview predicates.
    fn donor_readback(save: &Save, owner: usize, model: u32, named: u32) -> Result<Value, String> {
        let standard = spares::menu()?.stock_scope(model)
            .ok_or("No standard recipient kit for this model.")?.kit;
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
        let (mut save, recipient, _, donor_kit, model) = fixtures::two_copies();
        let scope = fixtures::stock_scope(model);
        let data = save.section_json(INV).unwrap();
        let view = Armory::read(&data, 1).unwrap();
        let instance = view.instances.as_ref().unwrap().iter()
            .find(|w| w.guid == recipient).unwrap();
        let root = instance.base(scope.kit).unwrap();
        let named = view.instances.as_ref().unwrap().iter().flat_map(|w| &w.components)
            .find(|r| r.guid == donor_kit).unwrap().id;
        let empty = donor_readback(&save, 1, model, named).unwrap();
        assert_eq!(empty["observed_installed_rows"], json!([]));
        assert_eq!(empty["would_add_as_spares"], json!([]));
        assert!(donor_readback(&save, 1, model, scope.kit).is_err());
        let path = format!("{PLAYERS}/1");
        let mut player = data.pointer(&path).unwrap().clone();
        let (guid, _) = view.next_guid(&data).unwrap();
        let part = transferable(instance)[0];
        add_child(&mut player, guid, donor_kit, part.item, part.slot, 1, true).unwrap();
        save.patch_section(INV, &[(&path, player.clone())]).unwrap();
        let before = save.bytes();
        let observed = donor_readback(&save, 1, model, named).unwrap();
        assert_eq!(observed["would_add_as_spares"], json!([format!("{:08X}", part.item)]));
        assert_eq!(observed["observed_installed_rows"], json!([{
            "item": format!("{:08X}", part.item), "slot": format!("{:08X}", part.slot),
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
        let (mut start, recipient, donor, donor_kit, gun) = fixtures::two_copies();
        let path = format!("{PLAYERS}/1");
        let data = start.section_json(INV).unwrap();
        let view = Armory::read(&data, 1).unwrap();
        let (part_guid, _) = view.next_guid(&data).unwrap();
        let stock = view.instances.as_ref().unwrap().iter().find(|w| w.guid == recipient).unwrap();
        let part = transferable(stock)[0];
        let mut inv = data.pointer(&path).unwrap().clone();
        add_child(&mut inv, part_guid, donor_kit, part.item, part.slot, 1, true).unwrap();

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
        super::super::apply(&mut expected, 1, Action::Spare(fixtures::stock_request(stock, part))).unwrap();

        for width in [680., 1100.] {
            let mut save = start.clone();
            let mut panel = ArmoryPanel::default();
            panel.owner = 1;
            panel.weapons.selected = Some(recipient);
            let ctx = egui::Context::default();
        crate::studio_ui::configure(&ctx);

            let render = |panel: &mut ArmoryPanel, save: &mut Save, events| {
                ctx.run(egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO, egui::vec2(width, 1450.),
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
            click(&mut panel, &mut save, "Add spares · 1");
            assert!(!panel.has_pending());
            assert_eq!(save.bytes(), expected.bytes());
        }
    }

}
