//! Native egui controls for ordered packed ranges.
use super::{part_label, range_choice::{self, Piece, Range, Selection, TypedChoice}};
use crate::draft_composer::{NativeBacking, menu::SourceMenus};
use eframe::egui;
use std::collections::BTreeSet;

#[derive(Default)]
pub(super) struct Picker {
    pub selection: Option<Selection>,
    donor: Option<u32>,
    start: u32,
    count: u32,
    replacing: Option<usize>,
    query: String,
    part: Option<u32>,
    advanced: bool,
    reviewed: bool,
}

impl Picker {
    pub(super) fn choose(&mut self, selection: Selection) {
        *self = Self { donor: Some(selection.configuration), count: 1, selection: Some(selection), ..Self::default() };
    }

    pub(super) fn show(&mut self, ui: &mut egui::Ui, menus: &SourceMenus, backing: &NativeBacking, part_scope: &BTreeSet<u32>) -> bool {
        let Some(selection) = self.selection.as_mut() else { return false };
        let model = menus.models.iter().find(|row| row.model == selection.model).expect("validated range model");
        let mut changed = false;
        let donor = self.donor.unwrap_or(selection.configuration);
        egui::ComboBox::from_id_salt("packed-range-donor")
            .selected_text(super::configuration_label(selection.model, model.configurations[donor as usize], backing))
            .show_ui(ui, |ui| {
                for (index, &choice) in model.configurations.iter().enumerate() {
                    let label = super::configuration_label(selection.model, choice, backing);
                    ui.selectable_value(&mut self.donor, Some(index as u32), label);
                }
            });
        let donor = self.donor.unwrap_or(selection.configuration);
        let row = range_choice::configuration(menus, backing, selection.model, donor).expect("validated donor");
        let max = row.ordered_words.len().saturating_sub(1) as u32;
        self.start = self.start.min(max);
        self.count = self.count.clamp(1, max + 1 - self.start);
        ui.collapsing("Inspect source parts", |ui| {
            egui::ScrollArea::vertical().id_salt("packed-range-source").max_height(160.).show(ui, |ui| {
                for (index, word) in row.ordered_words.iter().enumerate() {
                    if ui.selectable_label(self.start as usize == index, format!("{index} · {}", part_label(*word))).clicked() {
                        self.start = index as u32;
                        self.count = self.count.min(max + 1 - self.start);
                    }
                }
            });
        });
        ui.horizontal_wrapped(|ui| {
            ui.add(egui::DragValue::new(&mut self.start).range(0..=max).prefix("From index "));
            self.count = self.count.min(max + 1 - self.start);
            ui.add(egui::DragValue::new(&mut self.count).range(1..=max + 1 - self.start).prefix("Length "));
            let button = if self.replacing.is_some() { "Update range" } else { "Append range" };
            if ui.button(button).clicked() {
                let piece = Piece::Range(Range { configuration: donor, source_sha256: row.fingerprint,
                                                 start: self.start, length: self.count });
                if let Some(position) = self.replacing.take() {
                    selection.pieces[position] = piece;
                } else {
                    selection.pieces.push(piece);
                }
                changed = true;
            }
        });
        ui.collapsing("Add typed component", |ui| {
            ui.checkbox(&mut self.advanced, "Include global typed choices for review");
            ui.add(egui::TextEdit::singleline(&mut self.query).hint_text("Find a part or slot ID"));
            let query = self.query.trim().to_lowercase();
            let before = self.part;
            let label = self.part.map(|ordinal| part_label(menus.typed_parts[ordinal as usize].0));
            egui::ComboBox::from_id_salt("packed-range-part").selected_text(label.as_deref().unwrap_or("Choose a part"))
                .show_ui(ui, |ui| {
                    super::browse_options(ui, &mut self.part, part_scope, self.advanced, menus.typed_parts.len(), &query, |ordinal| {
                        let (word, slot) = menus.typed_parts[ordinal as usize];
                        format!("{} · slot {:08X}", part_label(word), menus.slots[slot as usize])
                    });
                });
            if before != self.part { self.reviewed = false; }
            let review = self.part.is_some_and(|part| !part_scope.contains(&part));
            if review { ui.checkbox(&mut self.reviewed, "Review this exact typed choice"); }
            let ready = self.part.is_some() && (!review || (self.advanced && self.reviewed));
            if ui.add_enabled(ready, egui::Button::new("Append part")).clicked() {
                let part = self.part.unwrap();
                selection.pieces.push(Piece::Part(TypedChoice { part }));
                if review && !selection.reviews.contains(&part) { selection.reviews.push(part); }
                changed = true;
                self.reviewed = false;
            }
        });
        let count: u64 = selection.pieces.iter().map(|piece| match piece { Piece::Range(range) => u64::from(range.length), Piece::Part(_) => 1 }).sum();
        ui.label(format!("{count} packed parts in {} ordered choices · {} individually reviewed", selection.pieces.len(), selection.reviews.len()));
        let mut move_to = None;
        let mut remove = None;
        egui::ScrollArea::vertical().id_salt("packed-range-order").max_height(170.).show(ui, |ui| {
            for (position, piece) in selection.pieces.iter().enumerate() {
                ui.push_id(position, |ui| ui.horizontal_wrapped(|ui| {
                    match piece {
                        Piece::Range(range) => {
                            ui.label(format!("{:08X} · {}–{}", model.configurations[range.configuration as usize].1,
                                range.start, range.start + range.length - 1));
                            if ui.small_button("Edit range").clicked() {
                                self.donor = Some(range.configuration);
                                self.start = range.start;
                                self.count = range.length;
                                self.replacing = Some(position);
                            }
                        }
                        Piece::Part(part) => { ui.label(part_label(menus.typed_parts[part.part as usize].0)); }
                    }
                    if ui.add_enabled(position > 0, egui::Button::new("Up")).clicked() { move_to = Some((position, position - 1)); }
                    if ui.add_enabled(position + 1 < selection.pieces.len(), egui::Button::new("Down")).clicked() { move_to = Some((position, position + 1)); }
                    if ui.small_button("Remove").clicked() { remove = Some(position); }
                }));
            }
        });
        if let Some((from, to)) = move_to {
            selection.pieces.swap(from, to);
            self.replacing = None;
            changed = true;
        }
        if let Some(position) = remove {
            selection.pieces.remove(position);
            selection.reviews.retain(|part| selection.pieces.iter().any(|piece| matches!(piece, Piece::Part(choice) if choice.part == *part)));
            self.replacing = None;
            changed = true;
        }
        if ui.button("Clear ordered choices").clicked() {
            selection.pieces.clear(); selection.reviews.clear(); self.replacing = None; changed = true;
        }
        changed
    }
}
