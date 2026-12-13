use super::*;
use crate::studio_ui::{self, ICE, MUTED, PINK, WHITE, display};
use egui::{Align2, Color32 as C, CursorIcon, Rect, RichText, Sense, Stroke, vec2};

#[derive(Default)]
pub(in super::super) struct Studio {
    look: Look,
    view: usize,
    query: String,
    family: Option<&'static str>,
    page: usize,
    code: String,
    message: String,
    review: bool,
    cached: Option<(u64, Vec<u32>, Result<Change, String>)>,
    repair: Option<Reconstruction>,
    without_glass: Option<Look>,
    approved: bool,
    #[cfg(feature = "ui-capture")]
    captured: bool,
}

fn color(p: &shop::Product) -> C {
    let [r, g, b] = p.rgb;
    C::from_rgb(r, g, b)
}
fn tab(ui: &mut egui::Ui, label: &str, subtitle: &str, active: bool, ink: C) -> bool {
    let (rect, r) = ui.allocate_exact_size(vec2(ui.available_width(), 57.), Sense::click());
    let p = ui.painter_at(rect);
    let hot = active || r.hovered() || r.has_focus();
    p.rect(
        rect,
        8,
        if active {
            ink.gamma_multiply(0.13)
        } else {
            studio_ui::BG
        },
        Stroke::new(1., if hot { ink } else { studio_ui::EDGE }),
        egui::StrokeKind::Inside,
    );
    p.text(
        rect.left_top() + vec2(11., 14.),
        Align2::LEFT_CENTER,
        label,
        display(12.),
        ink,
    );
    let galley = p.layout_no_wrap(subtitle.to_string(), display(14.), WHITE);
    let zone = rect.shrink2(vec2(10., 2.));
    let scale = (zone.width() / galley.size().x).min(1.);
    let text = if scale < 1. {
        p.layout_no_wrap(subtitle.to_string(), display((14. * scale).max(11.)), WHITE)
    } else {
        galley
    };
    p.with_clip_rect(zone.intersect(p.clip_rect())).galley(
        rect.left_top() + vec2(10., 37. - text.size().y / 2.),
        text,
        WHITE,
    );
    r.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, label));
    r.on_hover_text(subtitle)
        .on_hover_cursor(CursorIcon::PointingHand)
        .clicked()
}
fn index_label(id: u32) -> Option<String> {
    shop::indexed_colors()
        .iter()
        .enumerate()
        .find_map(|(n, group)| {
            group
                .iter()
                .position(|p| p.id == id)
                .map(|i| format!("{} · {}", n + 1, i + 1))
        })
}

impl Studio {
    pub(in super::super) fn pending(&self) -> bool {
        self.look != Look::default()
    }
    pub(in super::super) fn preview(&self, original: &[u32]) -> Option<Vec<u32>> {
        let (_, words, result) = self.cached.as_ref()?;
        if words != original {
            return None;
        }
        let change=result.as_ref().ok().or_else(||self.repair.as_ref().filter(|_|self.review).map(|r|&r.change))?;
        Some(change.words.clone())
    }
    fn select(&mut self, look: Look, car: &Vehicle) {
        self.look = look;
        self.message.clear();
        self.review = false;
        self.approved=false;
        self.cached = self
            .pending()
            .then(|| (car.guid, car.words.clone(), preview(car, look)));
        self.repair = None;
        if let Some((_, _, Err(error))) = &mut self.cached {
            match Reconstruction::propose(car, look) {
                Ok(repair) => self.repair = Some(repair),
                Err(reason) if reason != LAYOUT && car.model == Some(game_hash("apc")) => *error = reason,
                Err(reason) if reason != LAYOUT
                    && matches!(purchases(car), Ok([Some(_), None, None] | [None, Some(_), None]))
                    && (0..2).any(|i| look.0[i] != 0 && group(&car.words, i+1).is_err()) => {
                    *error = reason;
                }
                Err(_) => {}
            }
        }
        self.without_glass = None;
        if self.repair.is_none() && self.cached.as_ref().is_some_and(|(_, _, v)| v.is_err())
            && look.0[2] != 0 && look.body().is_some() {
            let paint = Look([look.0[0], look.0[1], 0]);
            if preview(car, paint).is_ok() || Reconstruction::propose(car, paint).is_ok() {
                self.without_glass = Some(paint);
            }
        }
    }
    fn switch(&mut self, tab: usize) {
        self.view = tab;
        self.query.clear();
        self.page = 0;
        self.review = false;
        self.approved = false;
    }
    fn picker(&mut self, ui: &mut egui::Ui, car: &Vehicle) {
        let i = self.view;
        ui.horizontal_wrapped(|ui| {
            let filter = egui::TextEdit::singleline(&mut self.query)
                .desired_width(138.)
                .hint_text(format!("Find {}", LABELS[i].to_lowercase()))
                .char_limit(52);
            if ui.add(filter).changed() {
                self.page = 0;
            }
            if i == 0 {
                egui::ComboBox::from_id_salt("studio-family")
                    .width(110.)
                    .selected_text(self.family.unwrap_or("All colors"))
                    .show_ui(ui, |ui| {
                        for family in std::iter::once(None)
                            .chain(shop::FAMILIES.iter().copied().chain(["Indexed"]).map(Some))
                        {
                            if ui
                                .selectable_value(
                                    &mut self.family,
                                    family,
                                    family.unwrap_or("All colors"),
                                )
                                .changed()
                            {
                                self.page = 0;
                            }
                        }
                    });
            }
            if ui
                .add_enabled(self.look.0[i] != 0, egui::Button::new("Keep current"))
                .clicked()
            {
                let mut look = self.look;
                look.0[i] = 0;
                self.select(look, car);
            }
        });
        let query = self.query.trim().to_ascii_lowercase();
        let single_finish = i == 1 && car.model == Some(game_hash("apc"))
            && first_channel::<1>(&car.words,true).is_some();
        if single_finish {
            ui.weak("Showing finishes with a separate first layer for this APC.");
        }
        let mut choices = shop::products()
            .iter()
            .filter(|p| p.slot == KEYS[i])
            .filter(|p| !single_finish || matches!(shop_sample(p.id,2),Ok((Sample::Finish(_),_))))
            .filter(|p| {
                i != 0
                    || if self.family == Some("Indexed") {
                        index_label(p.id).is_some()
                    } else {
                        self.family.is_none_or(|f| p.family == f) && index_label(p.id).is_none()
                    }
            })
            .filter(|p| {
                query.is_empty()
                    || p.name.to_ascii_lowercase().contains(&query)
                    || format!("{:08x}", p.id).contains(&query)
            })
            .collect::<Vec<_>>();
        if i == 0 && self.family == Some("Indexed") {
            choices.sort_by_cached_key(|p| index_label(p.id));
            ui.weak("Eight groups of eight game IDs. Vehicle recommendations are unverified.");
        } else {
            choices.sort_by_key(|p| p.name);
        }
        let cols = if i == 0 {
            (ui.available_width() / 126.).floor().clamp(2., 5.) as usize
        } else {
            (ui.available_width() / 195.).floor().clamp(1., 3.) as usize
        };
        let per = cols * if i == 0 { 3 } else { 4 };
        let pages = choices.len().div_ceil(per).max(1);
        self.page = self.page.min(pages - 1);
        ui.horizontal_wrapped(|ui| {
            ui.colored_label(MUTED, format!("{} choices", choices.len()));
            if pages > 1 {
                if ui
                    .add_enabled(self.page > 0, egui::Button::new("Previous"))
                    .clicked()
                {
                    self.page -= 1;
                }
                ui.label(format!("{} / {}", self.page + 1, pages));
                if ui
                    .add_enabled(self.page + 1 < pages, egui::Button::new("Next"))
                    .clicked()
                {
                    self.page += 1;
                }
            }
        });
        let start = self.page * per;
        for row in choices[start..(start + per).min(choices.len())].chunks(cols) {
            ui.columns(cols, |cells| {
                for (cell, p) in cells.iter_mut().zip(row) {
                    let selected = self.look.0[i] == p.id;
                    let caption = if i == 0 && self.family == Some("Indexed") {
                        format!("{}   {}", index_label(p.id).unwrap(), p.name)
                    } else {
                        p.name.to_owned()
                    };
                    let click = if i == 0 {
                        let (r, response) = cell
                            .allocate_exact_size(vec2(cell.available_width(), 51.), Sense::click());
                        let painter = cell.painter_at(r);
                        let edge = if selected {
                            PINK
                        } else if response.hovered() || response.has_focus() {
                            ICE
                        } else {
                            studio_ui::EDGE
                        };
                        painter.rect(
                            r,
                            7,
                            studio_ui::BG,
                            Stroke::new(if selected { 2. } else { 1. }, edge),
                            egui::StrokeKind::Inside,
                        );
                        let chip =
                            Rect::from_min_size(r.min + vec2(4., 4.), vec2(r.width() - 8., 19.));
                        painter.rect_filled(chip, 4, color(p));
                        painter.text(
                            r.left_bottom() + vec2(7., -15.),
                            Align2::LEFT_CENTER,
                            &caption,
                            display(if caption.len() > 14 { 11.5 } else { 13. }),
                            if selected { PINK } else { WHITE },
                        );
                        response.widget_info(|| {
                            egui::WidgetInfo::labeled(egui::WidgetType::Button, true, &caption)
                        });
                        response
                    } else {
                        cell.add(
                            egui::Button::new(&caption)
                                .min_size(vec2(cell.available_width(), 33.))
                                .wrap()
                                .selected(selected),
                        )
                    };
                    if click
                        .on_hover_text(format!("{} · {:08X}", p.name, p.id))
                        .on_hover_cursor(CursorIcon::PointingHand)
                        .clicked()
                    {
                        let mut look = self.look;
                        look.0[i] = p.id;
                        self.select(look, car);
                    }
                }
            });
        }
    }
    pub(in super::super) fn show(
        &mut self,
        ui: &mut egui::Ui,
        save: &mut Save,
        car: &Vehicle,
    ) -> Option<Result<(), String>> {
        if self
            .cached
            .as_ref()
            .is_some_and(|(guid, words, _)| *guid != car.guid || *words != car.words)
        {
            self.select(Look::default(), car);
        }
        #[cfg(feature = "ui-capture")]
        if !self.captured
            && let Ok(page) = std::env::var("VICE_STUDIO_PREVIEW_PAGE")
            && matches!(
                page.as_str(),
                "Paint studio" | "Studio finish" | "Studio glass" | "Studio review" | "Studio repair" | "Paint repair" | "Compact look"
            )
        {
            self.captured = true;
            let mut example = PRESETS[0].1;
            if page == "Paint repair" && matches!(purchases(car), Ok([None, Some(_), None])) {
                example = PRESETS[2].1;
                example.0[1] = 0;
            }
            self.select(example, car);
            self.view = match page.as_str() {
                "Studio finish" => 1,
                "Studio glass" => 2,
                _ => 0,
            };
            self.review = matches!(page.as_str(),"Studio review"|"Studio repair"|"Paint repair"|"Compact look");
            ui.scroll_to_cursor(Some(egui::Align::TOP));
        }
        let mut result = None;
        egui::CollapsingHeader::new("Paint & glass studio").id_salt(("studio-look",car.guid))
        .open(self.pending().then_some(true)).show(ui,|ui|{
            ui.set_min_width(ui.available_width());
            if !self.review{
                ui.horizontal_wrapped(|ui|{
                    for (title,look) in PRESETS{
                        let accent=color(look.product(0).unwrap());
                        let hot=self.look==look;
                        let (r,response)=ui.allocate_exact_size(vec2(124.,33.),Sense::click());
                        let p=ui.painter_at(r);
                        p.rect(r,7,studio_ui::PANEL,Stroke::new(1.,if hot||response.has_focus()||response.hovered(){ICE}else{studio_ui::EDGE}),egui::StrokeKind::Inside);
                        p.circle(r.left_center()+vec2(15.,0.),7.,accent,Stroke::new(1.,C::from_white_alpha(115)));
                        p.text(r.left_center()+vec2(29.,0.),Align2::LEFT_CENTER,title,display(14.),WHITE);
                        response.widget_info(||egui::WidgetInfo::labeled(egui::WidgetType::Button,true,title));
                        if response.on_hover_text(format!("{} · {} · {}",look.label(0),look.label(1),look.label(2))).on_hover_cursor(CursorIcon::PointingHand).clicked(){self.select(look,car);}
                    }
                });
            }
            let mut switch=None;
            ui.columns(3,|cols|for (i,col) in cols.iter_mut().enumerate(){
                if tab(col,LABELS[i],self.look.label(i),self.view==i && !self.review,[ICE,C::from_rgb(217,187,255),PINK][i]){
                    switch=Some(i);
                }
            });
            if let Some(i)=switch{self.switch(i);}
            let mut discard=false;
            ui.horizontal_wrapped(|ui|{
                if self.review{
                    if ui.button("Edit look").clicked(){self.review=false;self.approved=false;}
                }else if let Some(repair)=&self.repair{
                    let label=if repair.setup.is_some(){"Review film and look"}else if repair.partial(){"Review layers"}else{"Review repair"};
                    if ui.add(studio_ui::primary(label)).clicked(){self.review=true;}
                }else if ui.add_enabled(self.cached.as_ref().is_some_and(|(_,_,v)|v.is_ok()),studio_ui::primary("Review look")).clicked(){self.review=true;}
                if self.pending(){
                    if ui.button("Copy look code").on_hover_text("Only the three selections are copied. No save data or account details.").clicked(){
                        self.code=self.look.encode();ui.ctx().copy_text(self.code.clone());self.message="Look code copied".into();
                    }
                    discard=ui.button("Discard look").clicked();
                }
            });
            if discard {self.select(Look::default(),car);}
            if !self.message.is_empty(){ui.colored_label(ICE,&self.message);}
            if let Some(repair)=&self.repair {
                if !self.review {
                    let label = repair.label();
                    let (keep, skip) = repair.skip(self.look);
                    let prior = repair.linked_paint(car);
                    let setup=repair.setup;
                    let partial=repair.partial();
                    ui.horizontal_wrapped(|ui|{
                        let hint=match setup {
                            Some(tint::Setup::Compact(_))=>"Test a compact film with this look.".into(),
                            Some(tint::Setup::Purchased(_))=>"Fits your saved film with this look.".into(),
                            None if partial=>"Only the existing paint layers will change.".into(),
                            None=>format!("{label} needs a layout repair."),
                        };
                        ui.colored_label(studio_ui::AMBER,hint);
                        if keep!=Look::default() && preview(car,keep).is_ok() &&
                            ui.button(format!("Skip {}",skip.to_lowercase())).clicked(){
                                self.select(keep,car);
                            }
                        if let Some((i, product)) = prior
                            && self.look.0[i] != 0 && self.look.0[i] != product.id
                            && ui.button(format!("Keep my {}", product.name)).clicked() {
                            let mut keep = self.look;
                            keep.0[i] = 0;
                            self.select(keep, car);
                        }
                    });
                }
            } else if let Some(paint) = self.without_glass {
                ui.horizontal_wrapped(|ui| {
                    ui.colored_label(studio_ui::AMBER, "This look can apply the paint without changing the glass.");
                    if ui.button("Skip glass").clicked() { self.select(paint, car); }
                });
            } else if let Some((_,_,Err(e)))=&self.cached{ui.colored_label(studio_ui::AMBER,e);}
            if self.review {
                if let Some(change)=self.cached.as_ref().and_then(|(_,_,v)|v.as_ref().ok())
                    .or_else(||self.repair.as_ref().map(|r|&r.change)){
                    studio_ui::accent_card(ui,ICE,|ui|{
                        ui.label(RichText::new("Review mounted parts").font(display(18.)).color(WHITE));
                        if let Some(repair)=&self.repair {
                            let status=if repair.setup.is_some(){"Film setup"}else if repair.partial(){"Experimental paint"}else{"Experimental repair"};
                            ui.colored_label(studio_ui::AMBER,format!("{status}  ·  {}  /  {}",car.title,repair.label()));
                            ui.label(repair.evidence);
                            if !repair.added.is_empty() {
                                ui.horizontal_wrapped(|ui| {
                                    ui.strong("Missing layers");
                                    let mut added = repair.added.clone();
                                    added.sort_by_key(|&id| (paint::body_site(id,false).is_none(),
                                        paint::body_site(id,false).or_else(|| paint::body_site(id,true))));
                                    for id in added {
                                        if let Some(i) = paint::body_site(id, false) {
                                            let kind = if i % 2 == 0 { "color" } else { "highlight" };
                                            ui.colored_label(ICE, format!("P{} {kind}", i / 2 + 1));
                                        } else if let Some(i) = paint::body_site(id, true) {
                                            ui.colored_label(PINK, format!("P{} finish", i + 1));
                                        }
                                    }
                                });
                            }
                            if let Some((i, product)) = repair.linked_paint(car)
                                && (self.look.0[i] == 0 || self.look.0[i] == product.id) {
                                ui.horizontal_wrapped(|ui| {
                                    ui.colored_label(ICE, "Keeping");
                                    if i == 0 {
                                        let (rect, _) = ui.allocate_exact_size(vec2(30.,18.), Sense::hover());
                                        ui.painter().rect_filled(rect,4,color(product));
                                        ui.painter().rect_stroke(rect,4,Stroke::new(1.,MUTED),egui::StrokeKind::Inside);
                                    }
                                    ui.strong(product.name);
                                    ui.weak(format!("{} and shop entry match", LABELS[i]));
                                });
                            } else if !repair.partial() && (0..2).any(|i| self.look.0[i] == 0 && group(&car.words, i+1).is_err()) {
                                ui.colored_label(studio_ui::AMBER, "One group will stay incomplete. You can repair it later if the saved paint still matches the purchase.");
                            }
                        }
                        for (i,field) in [1,2,0].into_iter().enumerate(){
                            let summary=|words:&[u32]|Sample::read(words,field).map(|s|s.label(field)).or_else(||{
                                if field == 0 || !self.repair.as_ref().is_some_and(Reconstruction::partial) {return None;}
                                let labels=words.iter().filter(|&&id|paint::body_site(id,field==2).is_some())
                                    .filter_map(|&id|paint::word_name(id)).collect::<Vec<_>>();
                                Some(format!("P1 · {}",labels.join(" / ")))
                            });
                            let from=summary(&car.words);
                            let to=summary(&change.words);
                            let mount=KEYS[i];
                            if from==to&&change.items[mount]==car.appearance[mount]{continue;}
                            ui.separator();
                            ui.horizontal_wrapped(|ui|{
                                ui.add_sized([62.,24.], egui::Label::new(RichText::new(LABELS[i]).strong().color(ICE)));
                                ui.label(from.unwrap_or_else(||if field==0{"No recognized panes".into()}else{"Incomplete layers".into()}));
                                ui.colored_label(PINK,"→");
                                if i == 0 && let Some(p) = self.look.product(i) {
                                    let (chip, response) = ui.allocate_exact_size(vec2(30., 18.), Sense::hover());
                                    ui.painter().rect_filled(chip, 4, color(p));
                                    ui.painter().rect_stroke(chip, 4, Stroke::new(1., MUTED), egui::StrokeKind::Inside);
                                    response.on_hover_text("Approximate shop color");
                                }
                                ui.strong(to.unwrap_or_default());
                                if i<2 && let Some(p)=self.look.product(i) {
                                    let (_,recorded)=shop_sample(p.id,field).unwrap();
                                    if matches!(Sample::read(&change.words,field),Some(Sample::Direct(_))) {
                                        ui.weak("Compact shop model");
                                    } else if !recorded {
                                        ui.colored_label(studio_ui::AMBER,"* Derived layers");
                                    }
                                }
                            });
                        }
                        ui.separator();
                        if car.appearance[shop::BASIC]!=change.items[shop::BASIC]{
                            ui.colored_label(PINK,"Removes the basic coat. Any unselected body setting is rebuilt from its purchase or standard recipe.");
                        }
                        if self.repair.as_ref().is_some_and(Reconstruction::partial) {
                            ui.weak("One Undo restores the full look. Check the result in game on a spare slot.");
                        } else {
                            ui.weak("Updates shop entries too. One Undo restores the full look. Check the result in game on a spare slot.");
                        }
                        if let Some(repair)=&self.repair{
                            let (agree,action)=if repair.setup.is_some(){
                                ("Test this film on a spare copy","Apply film and look")
                            }else if repair.partial(){
                                ("Test on a spare copy","Apply existing layers")
                            }else{("Test this repair on a spare copy","Apply repair and look")};
                            ui.checkbox(&mut self.approved,agree);
                            if ui.add_enabled(self.approved,studio_ui::primary(action)).clicked(){
                                result=Some(repair.apply(save,car,self.look));
                            }
                        }else if ui.add(studio_ui::primary("Apply look to draft")).clicked(){
                            result=Some(commit(save,car,self.look));
                        }
                    });
                }
            }else{
                self.picker(ui,car);
                ui.horizontal_wrapped(|ui|{
                    ui.add(egui::TextEdit::singleline(&mut self.code).char_limit(72).desired_width(312.).hint_text("Paste a VI1 look code"));
                    if ui.button("Load look").clicked(){
                        match Look::decode(&self.code){Ok(look)=>self.select(look,car),Err(e)=>self.message=e}
                    }
                });
            }
        });
        if result.as_ref().is_some_and(Result::is_ok) {
            self.select(Look::default(), car);
        }
        result
    }
}
