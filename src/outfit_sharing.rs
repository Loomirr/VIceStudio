use super::super::recipe;
use super::{Draft, Save, Wardrobe, egui, garment_name, outfit_name, state_name};

#[derive(Default)]
pub(super) struct Sharing {
    pub(super) open: bool,
    text: String,
    pub(super) message: String,
    pub(super) pending: Option<recipe::Review>,
}

impl Sharing {
    pub(super) fn show(
        &mut self,
        ui: &mut egui::Ui,
        save: &mut Save,
        view: &Wardrobe,
        draft: &mut Draft,
    ) -> bool {
        let enabled = !draft.dirty() && draft.key != view.active;
        if self.pending.as_ref().is_some_and(|p| {
            !enabled
                || p.key != draft.key
                || p.owner != view.owner
                || p.original != draft.original
                || p.revision != save.revision()
        }) {
            self.pending = None;
            self.message = "Selection changed. Preview again for this slot.".into();
        }
        let export = || {
            recipe::encode_layers_with_player(
                save,
                view,
                draft.key,
                &draft.original,
                &draft.edit,
                &draft.grants,
                &draft.hidden,
                &draft.player_representation,
            )
        };
        ui.horizontal_wrapped(|ui| {
            let filled = !draft.edit.pieces.is_empty();
            if ui.add_enabled(filled,egui::Button::new("Copy outfit code"))
                .on_hover_text("Share this outfit in chat, including NPC pieces. Your save file and account stay private.")
                .clicked() {
                self.message=match export().and_then(|raw|recipe::share_code_with_player(&raw, view.owner, &draft.player_representation)){
                    Ok(code)=>{ui.ctx().copy_text(code);format!("Copied {} pieces. Send the code in chat.",draft.edit.pieces.len())}
                    Err(e)=>e,
                };
            }
            if ui.add_enabled(enabled,egui::Button::new("Import recipe"))
                .on_disabled_hover_text("Select an unworn slot and finish any pending outfit edit.")
                .clicked() {
                self.open=true;
                self.message.clear();
            }
            if ui.add_enabled(filled,egui::Button::new("Save JSON…")).clicked() {
                match export(){
                    Ok(raw)=>{
                        if let Some(path)=rfd::FileDialog::new().set_title("Save outfit recipe")
                            .add_filter("Outfit JSON",&["json"]).set_file_name(format!("{}-outfit.json",view.owner.name())).save_file() {
                            self.message=match recipe::write_new(&path,&raw) {
                                Ok(())=>"Outfit recipe saved.".into(), Err(e)=>e
                            };
                        }
                    }
                    Err(e)=>self.message=e,
                }
            }
        });
        let mut stage = false;
        let mut confirm = false;
        let mut cancel = false;
        if self.open && enabled {
            crate::studio_ui::surface(11).show(ui,|ui|{
                ui.set_min_width(ui.available_width());
                let dest=view.slots.iter().find(|s|s.key==draft.key).unwrap();
                let number=dest.number;
                let who=if view.owner==super::Owner::Jason{"Jason"}else{"Lucia"};
                let title=if dest.record.empty(){"Empty".to_owned()}else{outfit_name(dest.record.label)};
                ui.strong(format!("{who}   /   Slot {number}   ·   {title}"));
                let mut source=None;
                if self.pending.is_none() {
                    ui.label("Paste a code from chat or open an outfit recipe.");
                    ui.add(egui::TextEdit::multiline(&mut self.text)
                        .desired_width(ui.available_width()).desired_rows(2)
                        .char_limit(65537).hint_text("Paste outfit code"));
                    ui.horizontal_wrapped(|ui|{
                        if ui.add_enabled(!self.text.trim().is_empty(),crate::studio_ui::primary("Preview")).clicked(){
                            source=Some(Ok(self.text.trim().as_bytes().to_vec()));
                        }
                        if ui.button("Open JSON…").clicked()
                            && let Some(path)=rfd::FileDialog::new().add_filter("Outfit JSON",&["json"]).pick_file(){
                            source=Some(recipe::read_file(&path));
                        }
                        cancel=ui.button("Cancel").clicked();
                    });
                }
                if let Some(raw)=source{
                    match raw.and_then(|bytes| recipe::review(save,view,draft.key,&bytes)) {
                        Ok(review)=>{self.pending=Some(review);self.message.clear();}
                        Err(e)=>self.message=e,
                    }
                }
                if let Some(p)=&mut self.pending {
                    ui.separator();
                    let caption = outfit_name(p.outfit.label);
                    let title = if view.labels.iter().any(|&id| {
                        id != p.outfit.label && outfit_name(id) == caption
                    }) {
                        format!("{caption} · {:08X}", p.outfit.label)
                    } else {
                        caption
                    };
                    ui.strong(format!("{title}   ·   {} pieces", p.outfit.pieces.len()));
                    if !dest.record.empty(){
                        ui.colored_label(egui::Color32::from_rgb(255,157,193),
                            format!("Replaces all {} pieces in slot {number}.",dest.record.pieces.len()));
                    }
                    if let Some(error) = &p.visual_error {
                        ui.colored_label(egui::Color32::from_rgb(255,157,193),error);
                        ui.label("You can still edit the JSON pieces in the builder. NPC clothing without visuals may be invisible in game.");
                    } else if p.costume {
                        ui.label("Matches a built-in costume. All pieces use the standard outfit record. No custom visuals will be added.");
                    } else if p.visuals>0{
                        ui.label(format!("{} NPC pieces with visuals. These layer over player clothes and may clip. They stay with this outfit.",p.visuals));
                    }
                    if !p.hidden.is_empty(){
                        ui.label(format!("{} decorations hidden",p.hidden.values().map(|items|items.len()).sum::<usize>()));
                    }
                    egui::ScrollArea::vertical().id_salt("recipe-pieces").max_height(175.).auto_shrink([false,true]).show(ui,|ui|{
                        for (piece, effects) in p.reviewed_pieces() {
                            ui.label(format!("{}  ·  {}",garment_name(piece.garment,p.owner),state_name(piece.state)));
                            for effect in effects {
                                ui.weak(format!("{}  ·  {:08X}", effect.label(), piece.garment));
                            }
                        }
                    });
                    if p.requires_confirmation() {
                        let mut confirmed = p.effects_confirmed();
                        if ui.checkbox(&mut confirmed, "Approve the listed piece changes").changed() {
                            p.confirm_effects(confirmed);
                        }
                    }
                    let ready = p.visual_error.is_none();
                    let approved = p.effects_confirmed();
                    ui.horizontal_wrapped(|ui|{
                        if ready {
                            confirm=ui.add_enabled(approved,crate::studio_ui::primary(&format!("Use slot {number}"))).clicked();
                        }
                        stage=ui.add_enabled(approved,egui::Button::new(if ready {"Edit first"}else{"Edit entries only"})).clicked();
                        if ui.button("Back").clicked(){self.pending=None;}
                        cancel=ui.button("Cancel").clicked();
                    });
                }
            });
        }
        if stage && self.pending.as_ref().is_some_and(recipe::Review::effects_confirmed)
            && let Some(p) = self.pending.take()
        {
            draft.edit = p.outfit;
            draft.player_representation = p.player;
            draft.load_layers(save, view);
            draft.hidden = p.hidden;
            draft.grants = p.grants;
            draft.template = None;
            *self = Self::default();
            self.message = "Recipe staged. Review your outfit and apply when ready.".into();
        }
        if cancel {
            *self = Self::default();
        }
        if confirm && let Some(p) = &self.pending {
            match p.apply(save) {
                Ok(()) => {
                    *self = Self::default();
                    return true;
                }
                Err(e) => {
                    self.message = e;
                    self.pending = None;
                }
            }
        }
        if !self.message.is_empty() {
            ui.label(&self.message);
        }
        false
    }
}

#[cfg(test)]
mod tests {
    use super::super::Owner;
    use super::*;
    use egui::{Event, Modifiers, PointerButton, Pos2, RawInput, Rect, Vec2};
    use std::collections::BTreeMap;

    #[test]
    fn compact_copy_preview_cancel_and_apply_to_another_slot() {
        const SAMPLE: &[u8] = include_bytes!("../fixtures/wardrobe-story.jsav");
        let ctx = egui::Context::default();
        let mut save = Save::load(SAMPLE).unwrap();
        let view = Wardrobe::read(&save, Owner::Lucia).unwrap();
        let from = view.slots.iter().find(|s| s.key == 0xe251a9c6).unwrap();
        let target = view
            .slots
            .iter()
            .find(|s| s.key != view.active && s.record.empty())
            .unwrap();
        let mut draft = Draft::new(from);
        let mut share = Sharing::default();
        let mut controls = BTreeMap::new();
        let mut copied = String::new();
        let bounds = Rect::from_min_size(Pos2::ZERO, Vec2::new(340., 720.));
        let mut applied = false;
        macro_rules! frame {
            ($events:expr) => {{
                let out = ctx.run(
                    RawInput {
                        screen_rect: Some(bounds),
                        events: $events,
                        ..Default::default()
                    },
                    |ctx| {
                        egui::CentralPanel::default().show(ctx, |ui| {
                            applied |= share.show(ui, &mut save, &view, &mut draft);
                        });
                    },
                );
                controls.clear();
                for shape in &out.shapes {
                    if let egui::Shape::Text(t) = &shape.shape {
                        controls.insert(
                            t.galley.job.text.clone(),
                            Rect::from_min_size(t.pos, t.galley.size()),
                        );
                    }
                }
                for cmd in out.platform_output.commands {
                    if let egui::OutputCommand::CopyText(text) = cmd {
                        copied = text;
                    }
                }
            }};
        }
        macro_rules! click {
            ($name:expr) => {{
                frame!(vec![]);
                let rect = controls
                    .get($name)
                    .copied()
                    .unwrap_or_else(|| panic!("{} missing: {:?}", $name, controls.keys()));
                assert!(bounds.contains_rect(rect), "{} clipped", $name);
                let pos = rect.center();
                for pressed in [true, false] {
                    frame!(vec![
                        Event::PointerMoved(pos),
                        Event::PointerButton {
                            pos,
                            button: PointerButton::Primary,
                            pressed,
                            modifiers: Modifiers::default()
                        }
                    ]);
                }
            }};
        }
        click!("Copy outfit code");
        assert!(copied.starts_with("VSO1-L-"));
        draft = Draft::new(target);
        click!("Import recipe");
        share.text = "bad-code".to_string();
        click!("Preview");
        assert!(share.pending.is_none() && !share.message.is_empty());
        share.text = copied.clone();
        click!("Preview");
        assert_eq!(share.pending.as_ref().unwrap().outfit, from.record);
        click!("Cancel");
        assert!(!share.open && !applied && save.bytes() == SAMPLE);

        const EXTRA: u32 = 0x03ca8ee1;
        let mut with_extra = from.record.clone();
        view.stage_piece(&mut with_extra, EXTRA).unwrap();
        let raw = recipe::encode(
            &save, &view, from.key, &from.record, &with_extra, &[EXTRA].into_iter().collect(),
        ).unwrap();
        let risky_code = recipe::share_code(&raw, view.owner).unwrap();
        click!("Import recipe");
        share.text = risky_code;
        click!("Preview");
        let use_it = format!("Use slot {}", target.number);
        click!(use_it.as_str());
        click!("Edit first");
        assert!(controls.contains_key("Add to wardrobe inventory  ·  03CA8EE1"));
        assert!(!applied && !draft.dirty() && save.bytes() == SAMPLE);
        click!("Approve the listed piece changes");
        click!("Edit first");
        assert_eq!(draft.edit, with_extra);
        assert!(draft.grants.contains(&EXTRA));
        assert!(!applied && save.bytes() == SAMPLE);

        draft = Draft::new(target);
        click!("Import recipe");
        share.text = copied.clone();
        click!("Preview");
        assert!(save.bytes() == SAMPLE);
        if share.pending.as_ref().unwrap().requires_confirmation() {
            click!("Approve the listed piece changes");
        }
        click!(use_it.as_str());
        assert!(applied);
        assert_eq!(
            copied,
            recipe::share_code(
                &recipe::encode(
                    &Save::load(SAMPLE).unwrap(),
                    &view,
                    from.key,
                    &from.record,
                    &from.record,
                    &Default::default()
                )
                .unwrap(),
                view.owner
            )
            .unwrap()
        );
        let reloaded = Save::load(&save.bytes()).unwrap();
        let after = Wardrobe::read(&reloaded, view.owner).unwrap();
        assert_eq!(after.active_record, view.active_record);
        for slot in &view.slots {
            let expected = if slot.key == target.key {
                &from.record
            } else {
                &slot.record
            };
            assert_eq!(
                &after
                    .slots
                    .iter()
                    .find(|s| s.key == slot.key)
                    .unwrap()
                    .record,
                expected
            );
        }
    }
}

#[cfg(test)]
mod draft_decoration_sharing_regressions {
    use super::*;
    use crate::wardrobe::{APPEARANCE, GARMENT, Outfit, Owner, PLAYERS, Piece, npc_wear};
    use egui::{Event, Modifiers, PointerButton, Pos2, RawInput, Rect, Vec2};
    use npc_wear::layers;
    use serde_json::{Value, json};
    use std::collections::{BTreeMap, BTreeSet};

    const OWNER: Owner = Owner::Jason;
    const JEANS: Piece = npc_wear::MALL_RATS[0];
    const SHIRT: Piece = npc_wear::MALL_RATS[1];
    const CROSS: u32 = 0x6d48fc16;

    fn fixture() -> Save {
        let mut save =
            Save::load(include_bytes!("../fixtures/wardrobe-equipped-story.jsav")).unwrap();
        let view = Wardrobe::read(&save, OWNER).unwrap();
        let cache = format!("{PLAYERS}/{}/$0xcabbe057", view.player_index);
        let blank = json!({(GARMENT): {"$data": "0x00000000"}});
        save.patch_section(APPEARANCE, &[(&cache, Value::Array(vec![blank; 23]))])
            .unwrap();
        save
    }

    fn saved_suppression(save: &mut Save) -> u32 {
        let view = Wardrobe::read(save, OWNER).unwrap();
        let source = view
            .slots
            .iter()
            .find(|slot| slot.key != view.active && slot.record.empty())
            .unwrap();
        let mut edit = Outfit::blank();
        view.stage_npc_piece(&mut edit, JEANS, None).unwrap();
        let hidden = layers::Hidden::from([(JEANS.garment, BTreeSet::from([CROSS]))]);
        layers::apply(
            save,
            OWNER,
            source.key,
            &source.record,
            &edit,
            &BTreeSet::new(),
            &hidden,
        )
        .unwrap();
        source.key
    }

    #[test]
    fn staged_combo_inherits_a_saved_decoration_and_the_checkbox_shares_its_actual_choice() {
        let mut receiver = fixture();
        let mut donor = receiver.clone();
        let source_key = saved_suppression(&mut donor);
        let view = Wardrobe::read(&donor, OWNER).unwrap();
        let source = view
            .slots
            .iter()
            .find(|slot| slot.key == source_key)
            .unwrap();
        let target = view
            .slots
            .iter()
            .find(|slot| slot.key != view.active && slot.key != source_key && slot.record.empty())
            .unwrap();
        let mut draft = Draft::new(target);
        draft.load_layers(&donor, &view);
        draft.edit = source.record.clone();
        view.stage_npc_piece(&mut draft.edit, SHIRT, None).unwrap();
        draft.load_layers(&donor, &view);
        let hidden = layers::Hidden::from([(JEANS.garment, BTreeSet::from([CROSS]))]);
        assert_eq!(draft.hidden, hidden);
        assert!(!draft.layers_changed());

        let ctx = egui::Context::default();
        let mut sharing = Sharing::default();
        let bounds = Rect::from_min_size(Pos2::ZERO, Vec2::new(540., 400.));
        let mut controls = BTreeMap::new();
        let mut code = String::new();
        macro_rules! frame {
            ($events:expr) => {{
                let out = ctx.run(
                    RawInput {
                        screen_rect: Some(bounds),
                        events: $events,
                        ..Default::default()
                    },
                    |ctx| {
                        egui::CentralPanel::default().show(ctx, |ui| {
                            draft.load_layers(&donor, &view);
                            draft.decoration_controls(ui, &view);
                            assert!(!sharing.show(ui, &mut donor, &view, &mut draft));
                        });
                    },
                );
                controls.clear();
                for shape in &out.shapes {
                    if let egui::Shape::Text(t) = &shape.shape {
                        controls.insert(
                            t.galley.job.text.clone(),
                            Rect::from_min_size(t.pos, t.galley.size()),
                        );
                    }
                }
                for cmd in out.platform_output.commands {
                    if let egui::OutputCommand::CopyText(text) = cmd {
                        code = text;
                    }
                }
            }};
        }
        macro_rules! click {
            ($label:expr) => {{
                frame!(Vec::new());
                let rect = controls.get($label).copied().expect($label);
                assert!(bounds.contains_rect(rect));
                let pos = rect.center();
                for pressed in [true, false] {
                    frame!(vec![
                        Event::PointerMoved(pos),
                        Event::PointerButton {
                            pos,
                            button: PointerButton::Primary,
                            pressed,
                            modifiers: Modifiers::NONE,
                        },
                    ]);
                }
            }};
        }

        click!("Copy outfit code");
        assert!(code.starts_with("VSO2-J-"));
        click!("Black cross patches");
        assert!(draft.hidden.is_empty());
        assert!(draft.layers_changed());
        draft.edit.pieces.retain(|piece| *piece == JEANS);
        draft.load_layers(&donor, &view);
        assert!(draft.hidden.is_empty());
        view.stage_npc_piece(&mut draft.edit, SHIRT, None).unwrap();
        click!("Copy outfit code");
        assert!(code.starts_with("VSO1-J-"));
        click!("Black cross patches");
        assert_eq!(draft.hidden, hidden);
        click!("Copy outfit code");
        assert!(code.starts_with("VSO2-J-"));

        let receiver_view = Wardrobe::read(&receiver, OWNER).unwrap();
        let mut reviewed =
            recipe::review(&receiver, &receiver_view, target.key, code.as_bytes()).unwrap();
        assert_eq!(reviewed.outfit, draft.edit);
        assert_eq!(reviewed.hidden, hidden);
        let json = recipe::encode_layers(
            &donor,
            &view,
            target.key,
            &draft.original,
            &draft.edit,
            &draft.grants,
            &draft.hidden,
        )
        .unwrap();
        let json_review = recipe::review(&receiver, &receiver_view, target.key, &json).unwrap();
        assert_eq!(json_review.outfit, reviewed.outfit);
        assert_eq!(json_review.hidden, reviewed.hidden);
        assert!(reviewed.reviewed_pieces().all(|(_, effects)| {
            effects.contains(&recipe::RecipeEffect::NpcVisualOverride)
        }));
        let before = receiver.bytes();
        assert!(reviewed.apply(&mut receiver).is_err());
        assert_eq!(receiver.bytes(), before);
        reviewed.confirm_effects(true);
        reviewed.apply(&mut receiver).unwrap();
        let reopened = Save::load(&receiver.bytes()).unwrap();
        let reopened_view = Wardrobe::read(&reopened, OWNER).unwrap();
        for (piece, effects) in reviewed.reviewed_pieces() {
            assert_eq!(
                effects.contains(&recipe::RecipeEffect::NpcInventoryRecord),
                !receiver_view.owned.contains_key(&piece.garment) && reopened_view.owned.contains_key(&piece.garment)
            );
        }
        let slot = reopened_view
            .slots
            .iter()
            .find(|slot| slot.key == target.key)
            .unwrap();
        assert_eq!(slot.record, draft.edit);
        assert_eq!(
            layers::read(&reopened, &reopened_view, &slot.record),
            hidden
        );
    }

    #[test]
    fn state_swap_drops_unavailable_options_and_restores_the_cache_choice_on_return() {
        let mut save = fixture();
        let key = saved_suppression(&mut save);
        let view = Wardrobe::read(&save, OWNER).unwrap();
        let slot = view.slots.iter().find(|slot| slot.key == key).unwrap();
        let mut draft = Draft::new(slot);
        draft.load_layers(&save, &view);
        assert_eq!(draft.hidden[&JEANS.garment], BTreeSet::from([CROSS]));
        draft.edit.pieces[0].state = u32::MAX;
        draft.load_layers(&save, &view);
        assert!(draft.hidden.is_empty());
        draft.edit.pieces[0] = JEANS;
        draft.load_layers(&save, &view);
        assert_eq!(draft.hidden[&JEANS.garment], BTreeSet::from([CROSS]));
        assert!(!draft.dirty());
    }
}
