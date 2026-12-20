use super::super::Piece;
use super::{
    Draft, NpcBrowser, Owner, Wardrobe, garment_category, garment_name, menu, npc_clothing,
    state_name,
};
use eframe::egui;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::OnceLock;

struct Source {
    id: &'static str,
    kind: npc_clothing::Kind,
    title: String,
    terms: String,
}

struct Row {
    piece: Piece,
    category: &'static str,
    terms: String,
    sources: Vec<usize>,
    ready: bool,
    printed: bool,
}
struct Index {
    by_owner: BTreeMap<Owner, Vec<Row>>,
    sources: Vec<Source>,
}

fn index() -> &'static Index {
    static DATA: OnceLock<Index> = OnceLock::new();
    DATA.get_or_init(|| {
        let mut sources = vec![];
        let mut groups = BTreeMap::<(Owner, Piece), Vec<usize>>::new();
        for outfit in npc_clothing::outfits() {
            let title = match &outfit.label {
                Some(label) => format!("{} · {label}", outfit.name),
                None => format!("{} · #{}", outfit.name, outfit.outfit),
            };
            let alias = if outfit.id == "dook" { "duke" } else { "" };
            let id = sources.len();
            sources.push(Source {
                id: &outfit.id,
                kind: outfit.kind,
                terms: format!("{} {} {}", outfit.name, outfit.id, alias).to_lowercase(),
                title,
            });
            for p in outfit.pieces() {
                let rows = groups.entry((outfit.body, p)).or_default();
                if rows.last() != Some(&id) {
                    rows.push(id);
                }
            }
        }
        let mut by_owner = BTreeMap::<Owner, Vec<Row>>::new();
        for ((owner, piece), sources) in groups {
            let category = garment_category(piece.garment, owner);
            let name = garment_name(piece.garment, owner);
            let alias = if category == "Bottoms" {
                "pants trousers"
            } else {
                ""
            };
            let archive = npc_clothing::archived(piece);
            let marks = super::super::npc_wear::layers::ids(owner,piece);
            let printed = !marks.is_empty();
            let ready = super::super::npc_wear::named_visual(owner,piece);
            let extra = format!("{} {}",archive.map(|a|a.model).unwrap_or_default(),
                marks.iter().map(|m|format!("{m:08x}")).collect::<Vec<_>>().join(" "));
            let terms = format!(
                "{name} {category} {alias} {extra} {:08X} {:08X} {}",
                piece.garment,
                piece.state,
                state_name(piece.state)
            )
            .to_lowercase();
            by_owner.entry(owner).or_default().push(Row {
                piece,
                category,
                terms,
                ready,
                printed,
                sources,
            });
        }
        for rows in by_owner.values_mut() {
            rows.sort_by(|a, b| {
                (a.category == "Unidentified", a.category, &a.terms).cmp(&(
                    b.category == "Unidentified",
                    b.category,
                    &b.terms,
                ))
            });
        }
        Index { by_owner, sources }
    })
}

impl Index {
    fn search(
        &self,
        owner: Owner,
        kind: Option<npc_clothing::Kind>,
        category: Option<&str>,
        query: &str,
        cast_id: Option<&str>,
    ) -> Vec<(&Row, &Source)> {
        let terms: Vec<_> = query
            .split_whitespace()
            .map(|term| term.strip_prefix("0x").unwrap_or(term))
            .collect();
        self.by_owner[&owner]
            .iter()
            .filter(|row| category.is_none_or(|c| row.category == c))
            .filter_map(|row| {
                // Require the same source for all name tokens. Shared items may occur on multiple NPCs.
                let source = row.sources.iter().map(|&n| &self.sources[n]).find(|s| {
                    kind.is_none_or(|k| s.kind == k)
                        && cast_id.is_none_or(|id| id == s.id)
                        && terms
                            .iter()
                            .all(|&t| row.terms.contains(t) || s.terms.contains(t))
                })?;
                Some((row, source))
            })
            .collect()
    }
}

impl NpcBrowser {
    pub(super) fn show_pieces(
        &mut self,
        ui: &mut egui::Ui,
        view: &Wardrobe,
        draft: &mut Draft,
        notice: &mut String,
        query: &str,
    ) {
        let index = index();
        let categories: BTreeSet<_> = index.by_owner[&view.owner]
            .iter()
            .map(|r| r.category)
            .collect();
        if self.piece_category.is_some_and(|c| !categories.contains(c)) {
            self.piece_category = None;
        }
        ui.horizontal_wrapped(|ui| {
            menu(ui, "npc-pieces-category")
                .selected_text(self.piece_category.unwrap_or("All categories"))
                .show_ui(ui, |ui| {
                    ui.selectable_value(&mut self.piece_category, None, "All categories");
                    for category in categories {
                        ui.selectable_value(&mut self.piece_category, Some(category), category);
                    }
                });
            ui.toggle_value(&mut self.ready_only, "Matched visuals");
            ui.toggle_value(&mut self.pictures_only, "Item photos");
            ui.toggle_value(&mut self.printed_only, "Prints & patches")
                .on_hover_text("Items with a decoration tag. Some decorations may be hidden in-game.");
        });
        let mut rows = index.search(view.owner, self.kind, self.piece_category, query, self.cast_id);
        rows.retain(|(row,_)| (!self.ready_only || row.ready) && (!self.printed_only || row.printed));
        if self.pictures_only {
            rows.retain(|(r,_)|crate::catalog::stills::available(&format!("{:08x}",r.piece.garment)));
        }
        if rows.is_empty() {
            ui.weak("No matching pieces. Try a different category or remove a search term.");
            return;
        }
        let range = self.pages.range(
            ui,
            rows.len(),
            6,
            (
                "npc-pieces",
                self.cast_id,
                view.owner.name(),
                self.kind.map(|k| k as u8),
                self.piece_category,
                self.ready_only, self.printed_only,
                query,
            ),
        );
        ui.strong(format!(
            "{} matching {}",
            rows.len(),
            if rows.len() == 1 { "piece" } else { "pieces" }
        ));
        let current=&rows[range];
        if !current.iter().any(|(r,_)|Some(r.piece)==self.chosen_piece){
            self.chosen_piece=current.first().map(|(r,_)|r.piece);
        }
        let columns=((ui.available_width()+8.)/180.).floor().clamp(1.,3.) as usize;
        let gap=ui.spacing().item_spacing.x;
        let w=((ui.available_width()-gap*(columns-1) as f32)/columns as f32).floor().max(50.);
        for chunk in current.chunks(columns){
            ui.horizontal(|ui|{
                for &(row,source) in chunk{
                    let piece=row.piece;
                    let title=garment_name(piece.garment,view.owner);
                    let key=format!("{:08x}",piece.garment);
                    let photo=crate::catalog::stills::preview(ui.ctx(),&key);
                    let selected=self.chosen_piece==Some(piece);
                    let h=(w*0.59).clamp(112.,178.);
                    let (rect,response)=ui.allocate_exact_size(egui::vec2(w,h+54.),egui::Sense::click());
                    let painter=ui.painter_at(rect);
                    let ice=crate::studio_ui::ICE;
                    painter.rect_filled(rect,7,if selected||response.hovered(){egui::Color32::from_rgb(43,55,72)}else{egui::Color32::from_rgb(30,35,49)});
                    if selected{painter.rect_stroke(rect,7,egui::Stroke::new(1.5,ice),egui::StrokeKind::Inside);}
                    let center=rect.center_top()+egui::vec2(0.,h*0.5);
                    if let Some((tex,shape))=&photo {
                        painter.image(tex.id(),egui::Rect::from_center_size(center,egui::Vec2::splat(w.min(h))),egui::Rect::from_min_max(egui::Pos2::ZERO,egui::pos2(1.,1.)),egui::Color32::WHITE);
                        if *shape {painter.text(rect.left_top()+egui::vec2(8.,7.),egui::Align2::LEFT_TOP,"Model only",egui::FontId::proportional(11.),ice);}
                    } else {painter.text(center,egui::Align2::CENTER_CENTER,row.category,egui::FontId::proportional(15.),ice);}
                    if selected {
                        let badge=egui::Rect::from_min_size(rect.right_top()+egui::vec2(-74.,9.),egui::vec2(65.,22.));
                        painter.rect_filled(badge,2,ice);
                        painter.text(badge.center(),egui::Align2::CENTER_CENTER,"Selected",crate::studio_ui::display(12.),crate::ocean::NIGHT);
                    }
                    let short=title.replace("blue loose-fit jeans · Black cross patches","cross-patch jeans");
                    let display=if w>=236. && title.chars().count()>40{&short}else{&title};
                    for (label,y,size,color) in [(display,h,15.,egui::Color32::WHITE),(&source.title,h+23.,13.,ice)] {
                        let mut job=egui::text::LayoutJob::simple_singleline(label.clone(),egui::FontId::proportional(size),color);
                        job.wrap=egui::text::TextWrapping::truncate_at_width((w-20.).max(1.));
                        painter.galley(rect.left_top()+egui::vec2(10.,y),painter.layout_job(job),color);
                    }
                    if response.on_hover_ui(|ui|{
                        if let Some((tex,_))=photo{ui.image((tex.id(),egui::Vec2::splat(220.)));}
                        ui.label(title);ui.label(state_name(piece.state));
                    }).clicked(){self.chosen_piece=Some(piece);}
                }
            });
        }
        if let Some(&(row,source))=current.iter().find(|(r,_)|Some(r.piece)==self.chosen_piece){
            ui.separator();
            ui.push_id(("single-piece", row.piece.garment, row.piece.state), |ui| {
                self.piece_control(ui, view, draft, notice, row.piece);
                ui.weak(&source.title).on_hover_ui(|ui| {
                    for &id in row.sources.iter().take(10) {
                        ui.label(&index.sources[id].title);
                    }
                    if row.sources.len() > 10 {
                        ui.weak(format!("{} more outfits", row.sources.len() - 10));
                    }
                });
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn piece_index_covers_unique_worn_states_and_searches_both_bodies() {
        let db = index();
        for owner in [Owner::Jason, Owner::Lucia] {
            let rows = db.search(owner, None, None, "", None);
            let expected: BTreeSet<_> = npc_clothing::outfits()
                .iter()
                .filter(|o| o.body == owner)
                .flat_map(|o| o.pieces())
                .collect();
            assert_eq!(rows.len(), expected.len());
            assert_eq!(
                rows.iter()
                    .map(|(row, _)| row.piece)
                    .collect::<BTreeSet<_>>(),
                expected
            );
            for (row, _) in &rows {
                for &id in &row.sources {
                    let source = &npc_clothing::outfits()[id];
                    assert_eq!(source.body, owner);
                    assert!(source.pieces().any(|p| p == row.piece));
                }
            }
            eprintln!(
                "Garments {:?} {} states, {} named categories",
                owner,
                rows.len(),
                rows.iter()
                    .filter(|(r, _)| r.category != "Unidentified")
                    .count()
            );
        }
        let duke = db.search(
            Owner::Jason,
            Some(npc_clothing::Kind::Cast),
            Some("Bottoms"),
            "duke pants",
            None,
        );
        assert!(duke.iter().any(|(r, _)| r.piece.garment == 0x4928ba55));
        assert!(
            db.search(Owner::Lucia, None, None, "duke 0x4928ba55", None)
                .is_empty()
        );
        assert!(
            db.search(
                Owner::Jason,
                Some(npc_clothing::Kind::People),
                None,
                "duke 0x4928ba55", None
            )
            .is_empty()
        );
        let cal = db.search(Owner::Jason, None, None, "", Some("cal"));
        assert!(!cal.is_empty() && cal.iter().all(|(_, source)| source.id == "cal"));
        assert!(db.search(Owner::Lucia, None, None, "", Some("cal")).is_empty());
        let matches = db.search(Owner::Jason, None, None, "boobie white bomber", None);
        assert!(!matches.is_empty());
        assert!(
            matches
                .iter()
                .all(|(r, _)| r.terms.contains("white") && r.terms.contains("bomber"))
        );
    }
}
