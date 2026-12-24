use super::*;
use crate::studio_ui::{self, ICE, MUTED, PINK, WHITE, display};
use egui::{Align2, Color32 as C, CursorIcon, RichText, Sense, Stroke, vec2};

#[derive(Default)]
pub(in super::super) struct Studio {
    look: Look,
    view: usize,
    query: String,
    family: Option<&'static str>,
    page: usize,
    code: String,
    copy_for: Option<(u64, [bool; 3])>,
    message: String,
    review: bool,
    cached: Option<(u64, Vec<u32>, Result<Change, String>)>,
    repair: Option<Reconstruction>,
    layouts: Vec<(&'static str, Reconstruction)>,
    layout: usize,
    without_glass: Option<Look>,
    approved: bool,
    #[cfg(feature = "ui-capture")]
    captured: bool,
}

fn color(p: &shop::Product) -> C {
    let [r, g, b] = p.rgb;
    C::from_rgb(r, g, b)
}
fn tab(ui: &mut egui::Ui, label: &str, subtitle: &str, detail: &str, active: bool, ink: C) -> bool {
    let (rect, r) = ui.allocate_exact_size(vec2(ui.available_width(), 47.), Sense::click());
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
        rect.left_top() + vec2(11., 11.),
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
        rect.left_top() + vec2(10., 30. - text.size().y / 2.),
        text,
        WHITE,
    );
    r.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, label));
    r.on_hover_text(detail)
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

/// What the panel at the top shows: the color and finish being picked, or the fitted ones.
fn sample(ui: &mut egui::Ui, look: Look, fitted: &fitted::Fitted, height: f32) {
    use studio_ui::paint_sample as paint;
    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), height), Sense::hover());
    let body = look.product(0);
    let known = body.or_else(|| shop::products().iter().find(|p| p.slot == KEYS[0] && p.name == fitted.0[0].name));
    let finish = look.product(1).map_or(fitted.0[1].name.as_str(), |p| p.name);
    paint::panel(ui.painter(), ui.id().with("paint-sample"), r, known.map_or(C::from_rgb(120, 126, 140), color), paint::finish(finish));
    let p = ui.painter_at(r);
    studio_ui::shade_card(&p, r, 13., 0.5, 150);
    let name = body.map_or(fitted.0[0].name.as_str(), |p| p.name);
    let left = p.layout_no_wrap(name.to_owned(), display(20.), WHITE);
    p.galley(r.left_bottom() + vec2(15., -12. - left.size().y), left, WHITE);
    p.text(r.right_bottom() + vec2(-15., -15.), Align2::RIGHT_BOTTOM, finish, display(14.), WHITE);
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
        self.copy_for = None;
        self.message.clear();
        self.review = false;
        self.approved=false;
        self.cached = self
            .pending()
            .then(|| (car.guid, car.words.clone(), preview(car, look)));
        self.repair = None;
        self.layouts.clear();
        self.layout = 0;
        if let Some((_, _, Err(error))) = &mut self.cached {
            match Reconstruction::layouts(car, look) {
                Ok(mut plans) => {
                    self.repair = Some(plans.remove(0).1);
                    self.layouts = plans;
                }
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
    fn copy_button(&mut self, ui: &mut egui::Ui, car: &Vehicle, fitted: &fitted::Fitted) {
        let mounted = fitted.selection([true; 3]);
        if fitted.copyable([true; 3]) != Look::default()
            && ui.button("Copy fitted look").on_hover_text("Choose the matched settings to copy.").clicked() {
            self.message.clear();
            self.copy_for = Some((car.guid, mounted.0.map(|id| id != 0)));
        }
    }
    fn copy_controls(
        &mut self,
        ui: &mut egui::Ui,
        car: &Vehicle,
        fitted: &fitted::Fitted,
        mounted: Look,
        clipboard: egui::Id,
    ) {
        if self.copy_for.is_some_and(|(guid, _)| guid != car.guid) {
            self.copy_for = None;
        }
        if let Some((_, include)) = &mut self.copy_for {
            let mut close = false;
            ui.horizontal_wrapped(|ui| {
                ui.weak("Include");
                for (i, selected) in include.iter_mut().enumerate() {
                    let known = fitted.copyable([true; 3]).0[i] != 0;
                    let label = if known && mounted.0[i] == 0 { "Color (shop equivalent)" } else { LABELS[i] };
                    *selected &= known;
                    ui.add_enabled(known, egui::Checkbox::new(selected, label))
                        .on_hover_text(&fitted.0[i].detail);
                }
                let copy = fitted.copyable(*include);
                if ui.add_enabled(copy != Look::default(), studio_ui::primary("Copy settings")).clicked() {
                    self.code = copy.encode();
                    ui.ctx().copy_text(self.code.clone());
                    ui.ctx().data_mut(|data| data.insert_temp(clipboard, copy));
                    self.message = "Copied. Choose another car and select Use copied look.".into();
                    close = true;
                }
                close |= ui.button("Cancel").clicked();
            });
            if close { self.copy_for = None; }
        } else {
            ui.horizontal_wrapped(|ui| {
                self.copy_button(ui, car, fitted);
                if let Some(look) = ui.ctx().data(|data| data.get_temp::<Look>(clipboard)) {
                    let summary = (0..3).filter_map(|i| look.product(i).map(|p| p.name)).collect::<Vec<_>>().join(" · ");
                    if ui.button("Use copied look").on_hover_text(&summary).clicked() {
                        self.select(look, car);
                    }
                    ui.colored_label(MUTED, summary);
                }
            });
        }
    }
    fn switch(&mut self, tab: usize) {
        self.view = tab;
        self.query.clear();
        self.page = 0;
        self.review = false;
        self.approved = false;
    }
    fn picker(&mut self, ui: &mut egui::Ui, car: &Vehicle, fitted: &fitted::Fitted, inline_copy: bool) {
        let mounted = fitted.selection([true;3]);
        let i = self.view;
        if i == 0 {
            const HUES: [u32; 12] = [
                0x14141b, 0x858999, 0xfdfbfa, 0xff555e, 0x539bff, 0x44cf8b,
                0xff85b9, 0xb076ee, 0xff9348, 0xffda55, 0x996446, 0xe0c596,
            ];
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing.x = 2.;
                ui.spacing_mut().button_padding = vec2(4., 2.);
                let old = self.family;
                ui.selectable_value(&mut self.family, None, "All");
                for (family, rgb) in shop::FAMILIES.into_iter().zip(HUES) {
                    let (rect, response) = ui.allocate_exact_size(vec2(22., 24.), Sense::click());
                    let active = self.family == Some(family);
                    let [_, r, g, b] = rgb.to_be_bytes();
                    let pen = ui.painter();
                    pen.circle(rect.center(), 7.5, C::from_rgb(r,g,b), Stroke::new(1., C::from_white_alpha(95)));
                    if active || response.hovered() || response.has_focus() {
                        pen.circle_stroke(rect.center(), 10., Stroke::new(1.5, if active { PINK } else { ICE }));
                    }
                    response.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, family));
                    if response.on_hover_text(family).on_hover_cursor(CursorIcon::PointingHand).clicked() {
                        self.family = if active { None } else { Some(family) };
                    }
                }
                ui.selectable_value(&mut self.family, Some("Indexed"), "Indexed")
                    .on_hover_text("64 additional colors grouped by game ID");
                if old != self.family { self.page = 0; }
                if inline_copy {
                    ui.add_space(5.);
                    self.copy_button(ui, car, fitted);
                }
            });
        }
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
            (ui.available_width() / 70.).floor().clamp(3., 9.) as usize
        } else {
            (ui.available_width() / 195.).floor().clamp(1., 3.) as usize
        };
        let per = cols * if i == 0 { 3 } else { 4 };
        let pages = choices.len().div_ceil(per).max(1);
        self.page = self.page.min(pages - 1);
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().button_padding=vec2(7.,3.);
            let filter = egui::TextEdit::singleline(&mut self.query)
                .desired_width(138.)
                .hint_text(format!("Find {}", LABELS[i].to_lowercase()))
                .char_limit(52);
            if ui.add(filter).changed() {
                self.page = 0;
            }
            let title = if i == 0 { self.family.unwrap_or("colors") } else { "choices" };
            ui.colored_label(MUTED, format!("{} {title}", choices.len()));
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
                    let fitted = mounted.0[i] == p.id;
                    let seen = crate::seen_in_game::paint(i, p.name);
                    let caption = if i == 0 && self.family == Some("Indexed") {
                        format!("{}   {}", index_label(p.id).unwrap(), p.name)
                    } else {
                        p.name.to_owned()
                    };
                    let click = if i == 0 {
                        let (r, response) = cell.allocate_exact_size(vec2(cell.available_width(),43.), Sense::click());
                        let painter = cell.painter_at(r.expand(4.));
                        let center=r.center();
                        let hot=response.hovered()||response.has_focus();
                        let lift=studio_ui::glow(cell.ctx(),response.id,hot);
                        let chip=r.shrink2(vec2(1.,2.)).translate(vec2(0.,if studio_ui::still(cell.ctx()){0.}else{-2.5*lift}));
                        painter.rect_filled(chip,10,color(p));
                        painter.rect_stroke(chip,10,Stroke::new(1.,C::from_white_alpha(46)),egui::StrokeKind::Inside);
                        if selected || hot || fitted {
                            painter.rect_stroke(chip.expand(2.),12,Stroke::new(1.8,if selected {PINK}else{ICE.gamma_multiply(if fitted {1.} else {lift})}),egui::StrokeKind::Outside);
                            if selected{
                                painter.circle_filled(center,8.,C::from_black_alpha(130));
                                painter.line_segment([center+vec2(-4.,0.),center+vec2(-1.,3.)],Stroke::new(1.5,WHITE));
                                painter.line_segment([center+vec2(-1.,3.),center+vec2(4.,-3.)],Stroke::new(1.5,WHITE));
                            }
                        }
                        if seen.is_some() {
                            studio_ui::Console::PlayStation.tick(&painter, chip.right_top() + vec2(-11., 11.));
                        }
                        response.widget_info(|| {
                            egui::WidgetInfo::labeled(egui::WidgetType::Button, true, &caption)
                        });
                        response
                    } else {
                        let label = if fitted { format!("{caption} · Fitted") } else { caption.clone() };
                        let (r, response) = cell.allocate_exact_size(vec2(cell.available_width(), 40.), Sense::click());
                        let lift = studio_ui::glow(cell.ctx(), response.id, response.hovered() || response.has_focus());
                        let painter = cell.painter_at(r);
                        painter.rect(r, 10, if selected { studio_ui::ACTIVE } else { C::from_rgb(20, 28, 44).lerp_to_gamma(studio_ui::HOVER, lift) },
                            Stroke::new(if selected { 1.6 } else { 1. }, if selected { PINK } else { studio_ui::EDGE.lerp_to_gamma(ICE, lift) }), egui::StrokeKind::Inside);
                        use studio_ui::paint_sample::{Sample, ball, coat, finish};
                        let sample = if i == 2 {
                            let [front, rear] = tint::film_sample(p.id);
                            Sample::Glass(front, rear)
                        } else {
                            let body = self.look.product(0).or_else(|| shop::find(KEYS[0], mounted.0[0]));
                            Sample::Paint(coat(body.map(|p| p.rgb)), finish(p.name))
                        };
                        ball(&painter, response.id.with("sample"), r.left_center() + vec2(23., 0.), 15., sample, lift);
                        let mut job = egui::text::LayoutJob::simple_singleline(label, egui::FontId::proportional(14.), WHITE);
                        job.wrap = egui::text::TextWrapping::truncate_at_width(r.width() - if seen.is_some() { 74. } else { 54. });
                        let text = painter.layout_job(job);
                        painter.galley(r.left_center() + vec2(47., -text.size().y * 0.5), text, WHITE);
                        if seen.is_some() {
                            studio_ui::Console::PlayStation.tick(&painter, r.right_center() - vec2(14., 0.));
                        }
                        response.widget_info(|| egui::WidgetInfo::selected(egui::WidgetType::Button, true, selected, &caption));
                        response
                    };
                    if click
                        .on_hover_text(format!("{}{} · {:08X}{}", caption, if fitted { " · Fitted" } else { "" }, p.id, seen.map_or(String::new(), |s| format!("\nPS5 · {s}"))))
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
        direct_tab: bool,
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
            // "color name|page" for pictures of the lists.
            if let Ok(want) = std::env::var("VICE_CAPTURE_LOOK") && let Some((name, page)) = want.split_once('|') {
                example.0[0] = shop::products().iter().find(|p| p.slot == KEYS[0] && p.name == name).map_or(example.0[0], |p| p.id);
                self.page = page.parse().unwrap_or(0);
            }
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
        let pending = self.pending();
        let body = |ui:&mut egui::Ui|{
            ui.set_min_width(ui.available_width());
            // Ready-made looks were removed from the menu. The interface tests still use
            // them as a one-click way to stage a color, finish and tint.
            let presets = |this: &mut Self, ui: &mut egui::Ui| {
                if !cfg!(test) { return; }
                ui.horizontal_wrapped(|ui|{
                    ui.spacing_mut().item_spacing.x=6.;
                    let w=((ui.available_width()-19.)/4.).clamp(105.,140.);
                    for (title,look) in PRESETS{
                        let accent=color(look.product(0).unwrap());
                        let hot=this.look==look;
                        let (r,response)=ui.allocate_exact_size(vec2(w,28.),Sense::click());
                        let p=ui.painter_at(r);
                        p.rect(r,7,studio_ui::PANEL,Stroke::new(1.,if hot||response.has_focus()||response.hovered(){ICE}else{studio_ui::EDGE}),egui::StrokeKind::Inside);
                        p.circle(r.left_center()+vec2(15.,0.),7.,accent,Stroke::new(1.,C::from_white_alpha(115)));
                        p.text(r.left_center()+vec2(29.,0.),Align2::LEFT_CENTER,title,display(14.),WHITE);
                        response.widget_info(||egui::WidgetInfo::labeled(egui::WidgetType::Button,true,title));
                        if response.on_hover_text(format!("{} · {} · {}",look.label(0),look.label(1),look.label(2))).on_hover_cursor(CursorIcon::PointingHand).clicked(){this.select(look,car);}
                    }
                });
            };
            let compact = ui.ctx().screen_rect().height() < 720.;
            if !self.review && !compact { presets(self, ui); }
            let fitted = fitted::Fitted::read(car);
            let mounted = fitted.selection([true; 3]);
            let tall = ui.ctx().screen_rect().height();
            if !self.review && self.view < 2 && tall >= 760. {
                sample(ui, self.look, &fitted, if tall >= 860. { 132. } else { 92. });
            }
            let mut switch=None;
            ui.columns(3,|cols|for (i,col) in cols.iter_mut().enumerate(){
                let current = &fitted.0[i];
                let (name, subtitle, detail) = match self.look.product(i) {
                    Some(p) => (format!("{} · Preview", LABELS[i]), p.name, format!("Preview · {}\nFitted · {}", p.name, current.detail)),
                    None => (LABELS[i].to_owned(), current.name.as_str(), current.detail.clone()),
                };
                if tab(col,&name,subtitle,&detail,self.view==i && !self.review,[ICE,C::from_rgb(217,187,255),PINK][i]){
                    switch=Some(i);
                }
            });
            if let Some(i)=switch{self.switch(i);}
            let clipboard = egui::Id::new("garage-fitted-look");
            let inline_copy = self.view == 0 && !self.pending() && self.copy_for.is_none()
                && ui.ctx().data(|data| data.get_temp::<Look>(clipboard)).is_none();
            if !self.pending() && !self.review && !inline_copy {
                self.copy_controls(ui, car, &fitted, mounted, clipboard);
            }
            let mut discard=false;
            if self.pending() || self.review {
            ui.horizontal_wrapped(|ui|{
                if self.review{
                    if ui.button("Edit look").clicked(){self.review=false;self.approved=false;}
                }else if let Some(repair)=&self.repair{
                    let label=if repair.setup.is_some(){"Review film and look"}else if repair.partial(){"Review layers"}else{"Review repair"};
                    if ui.add(studio_ui::primary(label)).clicked(){self.review=true;}
                }else if self.pending() && ui.add_enabled(self.cached.as_ref().is_some_and(|(_,_,v)|v.is_ok()),studio_ui::primary("Review look")).clicked(){self.review=true;}
                if self.pending(){
                    if !self.review && self.look.0[self.view] != 0 && ui.button("Keep current").on_hover_text("Clear just the selected tab’s preview.").clicked() {
                        let mut look = self.look;
                        look.0[self.view] = 0;
                        self.select(look, car);
                    }
                    if self.pending() && ui.button("Copy look code").on_hover_text("Only the three selections are copied. No save data or account details.").clicked(){
                        ui.ctx().data_mut(|data|data.insert_temp(clipboard,self.look));
                        self.code=self.look.encode();ui.ctx().copy_text(self.code.clone());self.message="Look code copied".into();
                    }
                    discard=ui.button("Discard look").clicked();
                }
            });
            }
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
                if !self.layouts.is_empty() && self.repair.is_some() {
                    ui.horizontal_wrapped(|ui| {
                        ui.weak("New layer order");
                        for i in 0..=self.layouts.len() {
                            let name = if i==0 { "Standard" } else { self.layouts[i-1].0 };
                            if ui.selectable_label(i==self.layout,name).clicked() && i!=self.layout {
                                let mut plans = Reconstruction::layouts(car,self.look).unwrap_or_default();
                                if plans.len()==self.layouts.len()+1 {
                                    self.repair=Some(plans.remove(i).1);
                                    self.layout=i;
                                    self.approved=false;
                                }
                            }
                        }
                    });
                }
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
                                    let added = repair.added.clone();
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
                self.picker(ui,car,&fitted,inline_copy);
                if compact { presets(self, ui); }
                ui.horizontal_wrapped(|ui|{
                    ui.add(egui::TextEdit::singleline(&mut self.code).char_limit(72).desired_width(312.).hint_text("Paste a VI1 look code"));
                    if ui.button("Load look").clicked(){
                        match Look::decode(&self.code){Ok(look)=>self.select(look,car),Err(e)=>self.message=e}
                    }
                });
            }
        };
        if direct_tab {ui.scope(body);} else {
            egui::CollapsingHeader::new("Paint & glass studio").id_salt(("studio-look",car.guid))
                .open(pending.then_some(true)).show(ui,body);
        }
        if result.as_ref().is_some_and(Result::is_ok) {
            self.select(Look::default(), car);
        }
        result
    }
}
