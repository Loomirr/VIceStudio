//! Rim finishes and metals edit only existing packed words. Shop rows are separate.
use super::*;
use egui::{Color32, RichText, vec2};
use paint::trim::{FINISHES as SURFACES, METALS};

#[cfg(test)]
#[path = "garage_metals_tests.rs"]
mod tests;

const MOUNTS: [&str; 2] = [RIM, FINISH];
type Keys = [[Option<&'static str>; 3]; 2];

fn mounted(words: &[u32]) -> [[Option<usize>; 3]; 2] {
    let mut sites = [[None; 3]; 2];
    for (kind, area) in [0, 2].into_iter().enumerate() {
        if let Ok(g) = group(words, area)
            && g.direct.is_none()
        {
            for i in g.sites {
                if let Some((site, _)) = layer(words[i])
                    && site % 3 == area
                {
                    sites[kind][site / 3] = Some(i);
                }
            }
        }
    }
    sites
}
pub(super) fn available(v: &Vehicle) -> bool {
    mounted(&v.words).iter().flatten().any(Option::is_some)
}

#[derive(Clone, PartialEq, Eq)]
pub(super) struct Request {
    guid: u64,
    before: Vec<u32>,
    choices: Keys,
    after: Vec<u32>,
    inferred: usize,
    links: [Vec<u32>; 2],
    clear: [bool; 2],
}
fn snapshot(save: &Save) -> Result<Overview, String> {
    let (inv, cars) = garage(save)?;
    Overview::read(save, &inv, &cars)
}

fn mix(words: &[u32], choices: Keys) -> Result<(Vec<u32>, usize), String> {
    let positions = mounted(words);
    let mut result = words.to_vec();
    let mut inferred = 0;
    for (kind, row) in choices.into_iter().enumerate() {
        for (rim, key) in row.into_iter().enumerate() {
            let Some(key) = key else { continue };
            if !(if kind == 0 {
                METALS.contains(&key)
            } else {
                SURFACES.contains(&key)
            }) {
                return Err(LAYOUT.into());
            }
            let pos =
                positions[kind][rim].ok_or("The selected rim layer is missing or ambiguous.")?;
            let (id, seen) = layer_word(3 * rim + kind * 2, key).ok_or(LAYOUT)?;
            if result[pos] != id {
                result[pos] = id;
                inferred += usize::from(!seen);
            }
        }
    }
    if result == words {
        return Err("Choose a different metal or finish.".into());
    }
    if mounted(&result) != positions {
        return Err(LAYOUT.into());
    }
    Ok((result, inferred))
}
impl Request {
    fn review(v: &Vehicle, choices: Keys, clear: [bool; 2]) -> Result<Self, String> {
        if !v.appearance_editable() {
            return Err(LAYOUT.into());
        }
        let (after, inferred) = mix(&v.words, choices)?;
        let links = MOUNTS.map(|slot| v.appearance[slot].clone());
        let review = Self {
            guid: v.guid,
            before: v.words.clone(),
            after,
            choices,
            inferred,
            links,
            clear,
        };
        for kind in 0..2 {
            if clear[kind] && review.conflict(kind).is_none() {
                return Err("Only a conflicting, known rim purchase can be cleared.".into());
            }
        }
        Ok(review)
    }
    fn conflict(&self, kind: usize) -> Option<&'static str> {
        let [id] = self.links[kind].as_slice() else {
            return None;
        };
        let area = kind * 2;
        let p = PRESETS.iter().find(|p| p.area == area && p.item == *id)?;
        let key = finish_key(p.word).or_else(|| p.paint?.stem)?;
        let g = group(&self.before, area).ok()?;
        if g.direct.is_some() || g.sites.len() != FULL[area] {
            return None;
        }
        g.sites
            .iter()
            .any(|&i| {
                self.before[i] != self.after[i]
                    && layer(self.after[i]).is_some_and(|(_, k)| k != key)
            })
            .then_some(p.title.as_str())
    }
    pub(super) fn apply(&self, save: &mut Save, view: &Vehicle) -> Result<(), String> {
        let (inv, cars) = garage(save)?;
        let ov = Overview::read(save, &inv, &cars)?;
        let v = ov.car(self.guid).ok_or(LAYOUT)?;
        if view.guid != v.guid
            || view.raw != v.raw
            || view.items != v.items
            || view.fields != v.fields
            || view.key != v.key
            || view.model != v.model
            || view.storage() != v.storage()
            || view.serial != v.serial
            || Self::review(v, self.choices, self.clear)? != *self
        {
            return Err("The vehicle changed. Review the wheel layers again.".into());
        }
        let before = v.appearance_record(&cars).ok_or(LAYOUT)?;
        let mut rec = before.clone();
        rec.set_words(&self.after)?;
        let mut draft = save.clone();
        rec.write(&mut draft)?;
        verify_record_only(save, &draft, before, &rec)?;
        let mut expected = v.items.clone();
        let mut appearance = v.appearance.clone();
        for (i, slot) in MOUNTS.iter().copied().enumerate() {
            if self.clear[i] {
                let id =
                    appearance_capture::clear_rim_purchase(&mut draft, v, slot, self.links[i][0])?;
                expected.remove(&id).ok_or(LAYOUT)?;
                appearance.insert(slot, vec![]);
            }
        }
        let verified = snapshot(&draft)?;
        let got = verified.car(v.guid).ok_or(LAYOUT)?;
        if got.raw.as_ref() != Some(&rec.raw)
            || got.items != expected
            || got.appearance != appearance
            || got.model != v.model
            || got.serial != v.serial
            || got.key != v.key
            || got.fields != v.fields
            || got.storage() != v.storage()
            || got.words != self.after
            || verified.vehicles.len() != ov.vehicles.len()
            || ov.vehicles.iter().any(|old| {
                old.guid != v.guid
                    && verified
                        .car(old.guid)
                        .is_none_or(|new| new.raw != old.raw || new.items != old.items)
            })
            || save
                .section_bodies()
                .any(|(id, b)| id != INV && id != VEH && draft.section_bytes(id) != Some(b))
        {
            return Err("Rim review failed. Draft unchanged.".into());
        }
        *save = draft;
        Ok(())
    }
}

#[derive(Default)]
pub(super) struct Mixer {
    target: usize,
    choices: Keys,
    derived: bool,
    clear: [bool; 2],
    approved: Option<Request>,
    origin: Option<(u64, Vec<u32>)>,
}
impl Mixer {
    pub(super) fn pending(&self) -> bool {
        self.choices.iter().flatten().any(Option::is_some)
    }
    fn choose(&mut self, v: &Vehicle, kind: usize, key: Option<&'static str>) {
        for (rim, at) in mounted(&v.words)[kind].into_iter().enumerate() {
            let Some(i) = at else { continue };
            if self.target != 0 && self.target != rim + 1 {
                continue;
            }
            self.choices[kind][rim] = key.filter(|k| layer(v.words[i]).unwrap().1 != *k);
        }
        self.clear = [false; 2];
        self.approved = None;
        self.origin = self.pending().then(|| (v.guid, v.words.clone()));
    }
    #[cfg(feature = "ui-capture")]
    pub(super) fn capture(&mut self, v: &Vehicle, preview: bool) {
        if preview {
            self.target = 0;
            self.choose(v, 0, Some("m_gold_18k"));
            self.choose(v, 1, Some("chrome_polished"));
            self.target = 1;
            self.choose(v, 0, Some("m_copper"));
        }
    }

    pub(super) fn show(&mut self, ui: &mut egui::Ui, v: &Vehicle) -> Option<Request> {
        if self
            .origin
            .as_ref()
            .is_some_and(|(id, w)| v.guid != *id || v.words != *w)
        {
            *self = Self::default();
            ui.colored_label(PINK, "The vehicle changed. Previous choices were reset.");
        }
        let sites = mounted(&v.words);
        let original = ui
            .horizontal_wrapped(|ui| {
                ui.label(
                    RichText::new("Rim studio")
                        .font(style::display(19.))
                        .color(WHITE),
                );
                ui.colored_label(ICE, "Experimental");
                if ui
                    .selectable_label(self.target == 0, "All layers")
                    .clicked()
                {
                    self.target = 0;
                }
                let mut show = self.derived;
                if ui.checkbox(&mut show, "Include inferred IDs").changed() {
                    self.derived = show;
                    if !show {
                        for (kind, row) in self.choices.iter_mut().enumerate() {
                            for (rim, k) in row.iter_mut().enumerate() {
                                if k.is_some_and(|key| {
                                    !layer_word(rim * 3 + kind * 2, key).unwrap().1
                                }) {
                                    *k = None;
                                }
                            }
                        }
                    }
                    self.approved = None;
                    self.clear = [false; 2];
                }
                self.pending() && ui.button("Hold to compare").is_pointer_button_down_on()
            })
            .inner;
        if original {
            ui.colored_label(ICE, "Before this mix");
        } else {
            ui.weak(
                "Choose a rim layer or all layers. The visible area depends on the wheel model.",
            );
        }
        ui.columns(3, |cols| {
            for (i, col) in cols.iter_mut().enumerate() {
                let exists = sites.iter().any(|row| row[i].is_some());
                let active = self.target == 0 || self.target == i + 1;
                if col
                    .add_enabled(
                        exists,
                        egui::Button::new(format!("Rim {}", i + 1))
                            .selected(active)
                            .min_size(vec2(col.available_width(), 26.)),
                    )
                    .clicked()
                {
                    self.target = i + 1;
                }
                for (kind, row) in sites.iter().enumerate() {
                    let Some(pos) = row[i] else {
                        col.weak(if kind == 0 { "No base" } else { "No finish" });
                        continue;
                    };
                    let old = layer(v.words[pos]).unwrap().1;
                    let key = if original {
                        old
                    } else {
                        self.choices[kind][i].unwrap_or(old)
                    };
                    let text = if key != old { PINK } else { WHITE };
                    col.label(RichText::new(paint::pretty(key)).color(text))
                        .on_hover_text(format!(
                            "Saved {} · {:08X}",
                            paint::pretty(old),
                            v.words[pos]
                        ));
                }
            }
        });
        for (kind, keys) in [METALS.as_slice(), SURFACES.as_slice()]
            .into_iter()
            .enumerate()
        {
            let targets: Vec<_> = sites[kind]
                .iter()
                .enumerate()
                .filter_map(|(i, at)| {
                    at.filter(|_| self.target == 0 || self.target == i + 1)
                        .map(|p| (i, p))
                })
                .collect();
            if targets.is_empty() {
                continue;
            }
            ui.horizontal_wrapped(|ui| {
                ui.strong(if kind == 0 { "Base metal" } else { "Finish" });
                if ui
                    .small_button(if kind == 0 {
                        "Reset metal"
                    } else {
                        "Reset finish"
                    })
                    .clicked()
                {
                    self.choose(v, kind, None);
                }
            });
            let cols = ((ui.available_width() + 6.) / 128.).floor().clamp(1., 6.) as usize;
            let width = ((ui.available_width() + 6.) / cols as f32 - 6.).floor();
            ui.horizontal_wrapped(|ui|{
                ui.spacing_mut().item_spacing=vec2(6.,6.);
                for &key in keys {
                    let inferred=targets.iter().any(|&(i,_)|layer_word(3*i+2*kind,key).is_none_or(|(_,seen)|!seen));
                    let selected=targets.iter().all(|&(i,p)| {
                        let saved=layer(v.words[p]).unwrap().1;
                        (if original {saved} else {self.choices[kind][i].unwrap_or(saved)})==key
                    });
                    let enabled=self.derived||!inferred;
                    let title=paint::pretty(key);
                    let (r,response)=ui.allocate_exact_size(vec2(width,47.),egui::Sense::click());
                    response.widget_info(||egui::WidgetInfo::labeled(egui::WidgetType::Button,enabled,&title));
                    let p=ui.painter_at(r);
                    let edge=if selected{ICE}else if response.hovered()&&enabled{PINK}else{EDGE};
                    p.rect(r,6,BG,egui::Stroke::new(1.,edge),egui::StrokeKind::Inside);
                    let bar=egui::Rect::from_min_max(r.min+vec2(5.,5.),r.right_top()+vec2(-5.,21.));
                    if let Some([red,g,b])=crate::paint_palette::rgb(key).filter(|_|kind==0){
                        p.rect_filled(bar,3,Color32::from_rgb(red,g,b));
                    } else {material(&p,bar,key);}
                    if !enabled {p.rect_filled(bar,3,Color32::from_black_alpha(116));}
                    let caption=format!("{title}{}",if inferred{" *"}else{""});
                    p.text(r.center()+vec2(0.,10.),egui::Align2::CENTER_CENTER,caption,egui::FontId::proportional(if width<139.{12.}else{13.}),if !enabled{MUTED}else if selected{ICE}else{WHITE});
                    let hint=if inferred{"Inferred for at least one selected layer. Select a recorded layer or include inferred IDs."}else{"Recorded on each selected layer. Appearance is approximate."};
                    if response.on_hover_text(hint).on_hover_cursor(if enabled{egui::CursorIcon::PointingHand}else{egui::CursorIcon::NotAllowed}).clicked()&&enabled{
                        self.choose(v,kind,Some(key));
                    }
                }
            });
        }
        ui.weak("* Inferred for this selection. Metal and sheen previews are approximate. Highlights and wheel models stay unchanged.");
        if !self.pending() {
            return None;
        }
        ui.separator();
        let mut commit = None;
        match Request::review(v, self.choices, [false; 2]) {
            Err(e) => {
                ui.colored_label(PINK, e);
            }
            Ok(base) => {
                for (kind, what) in ["color", "finish"].into_iter().enumerate() {
                    if let Some(previous) = base.conflict(kind) {
                        if ui
                            .checkbox(
                                &mut self.clear[kind],
                                format!("Clear conflicting {what} purchase · {previous}"),
                            )
                            .changed()
                        {
                            self.approved = None;
                        }
                        if !self.clear[kind] {
                            ui.weak(
                                "Keeping the shop entry may override this edit when the car loads.",
                            );
                        }
                    } else if self.choices[kind].iter().any(Option::is_some)
                        && !base.links[kind].is_empty()
                    {
                        self.clear[kind] = false;
                        ui.weak(format!("Saved {what} purchase stays in place."));
                    }
                }
                if let Ok(request) = Request::review(v, self.choices, self.clear) {
                    if request.inferred > 0 {
                        ui.colored_label(
                            PINK,
                            format!("{} inferred IDs. Use a spare copy.", request.inferred),
                        );
                    }
                    let warn = request.inferred > 0 || request.clear.contains(&true);
                    let mut confirmed = self.approved.as_ref() == Some(&request);
                    if warn
                        && ui
                            .checkbox(&mut confirmed, "I reviewed this rim mix on a spare copy")
                            .changed()
                    {
                        self.approved = confirmed.then(|| request.clone());
                    }
                    ui.horizontal_wrapped(|ui| {
                        if ui
                            .add_enabled(!warn || confirmed, style::primary("Apply rim mix"))
                            .clicked()
                        {
                            commit = Some(request);
                        }
                        if ui.button("Discard rim mix").clicked() {
                            *self = Self::default();
                        }
                    });
                }
            }
        }
        commit
    }
}
