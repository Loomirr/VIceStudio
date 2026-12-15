use super::*;
#[cfg(test)]
use npc_clothing::KODAK_PENDANT;
use npc_clothing::{Jewel, jewelry};

#[derive(Default)]
pub(super) struct Browser {
    query: String,
    category: Option<&'static str>,
    cross_fit: bool,
    inferred: bool,
    pager: browser::Pager,
}

impl Browser {
    fn matches(&self, owner: Owner, row: &Jewel, query: &str) -> bool {
        (row.body == owner || self.cross_fit)
            && (!row.inferred || self.inferred || npc_clothing::archived(row.piece).is_some())
            && self.category.is_none_or(|c| c == row.category)
            && query
                .split_whitespace()
                .all(|t| row.terms.contains(t.trim_start_matches("0x")))
    }

    pub(super) fn show(
        &mut self,
        ui: &mut egui::Ui,
        view: &Wardrobe,
        draft: &mut Draft,
        notice: &mut String,
    ) {
        ui.colored_label(crate::studio_ui::ICE, "Saved outfit only");
        ui.label("Kodak’s chain worked on Jason in Mall Rats. Changing jewelry in-game can replace it.");
        ui.horizontal_wrapped(|ui| {
            if ui.button("Find Kodak’s chain").clicked() {
                self.query = "kodak 1800".into();
                self.category = None;
            }
            if ui.button("Reset filters").clicked() {
                *self = Self::default();
            }
            ui.add(
                egui::TextEdit::singleline(&mut self.query)
                    .desired_width(210.)
                    .hint_text("Wearer, style or item ID"),
            );
        });
        ui.horizontal_wrapped(|ui| {
            menu(ui, "jewelry-type")
                .selected_text(self.category.unwrap_or("All jewelry"))
                .show_ui(ui, |ui| {
                    ui.selectable_value(&mut self.category, None, "All jewelry");
                    for category in [
                        "Necklaces",
                        "Watches",
                        "Rings",
                        "Bracelets",
                        "Piercings",
                        "Anklets",
                        "Body chains",
                    ] {
                        ui.selectable_value(&mut self.category, Some(category), category);
                    }
                });
            ui.checkbox(&mut self.cross_fit, "Other body fit")
                .on_hover_text("Experimental. The model may not attach correctly.");
            ui.checkbox(&mut self.inferred, "Include guessed fits")
                .on_hover_text("Includes items without a recorded wearing state.");
        });
        let query = self.query.trim().to_lowercase();
        let rows: Vec<_> = jewelry()
            .iter()
            .filter(|r| self.matches(view.owner, r, &query))
            .collect();
        if rows.is_empty() {
            ui.weak("No matches. Kodak’s pendant uses Jason’s fit. For Lucia, enable Other body fit on a spare save.");
            return;
        }
        let range = self.pager.range(
            ui,
            rows.len(),
            5,
            (
                "jewelry",
                view.owner.name(),
                self.category,
                self.cross_fit,
                self.inferred,
                &query,
            ),
        );
        for index in range {
            let r = rows[index];
            ui.push_id((r.piece.garment, r.piece.state), |ui| {
                ui.separator();
                if r.body != view.owner {
                    ui.colored_label(
                        crate::studio_ui::PINK,
                        "Different body fit · may be invisible",
                    );
                }
                if r.inferred && npc_clothing::archived(r.piece).is_none() {
                    ui.colored_label(
                        crate::studio_ui::AMBER,
                        "Experimental · wearing state unknown",
                    );
                }
                NpcBrowser {
                    individual: true,
                    ..Default::default()
                }
                .piece_control(ui, view, draft, notice, r.piece);
                let first = r.wearers.split(", ").next().unwrap_or(r.wearers);
                ui.colored_label(crate::studio_ui::ICE, format!("Worn by {first}"))
                    .on_hover_text(format!(
                        "{}\n{}  ·  {:08X}",
                        r.wearers, r.model, r.piece.garment
                    ));
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn pendant_search_keeps_cross_fit_explicit() {
        let mut browser = Browser::default();
        let row = jewelry()
            .iter()
            .find(|r| r.piece.garment == KODAK_PENDANT)
            .unwrap();
        assert_eq!(row.piece.state, 0x44e21c90);
        assert!(browser.matches(Owner::Jason, row, "kodak 1800"));
        assert!(!browser.matches(Owner::Lucia, row, "kodak 1800"));
        browser.cross_fit = true;
        assert!(browser.matches(Owner::Lucia, row, "0x958612ae"));
    }
}
