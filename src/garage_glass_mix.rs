//! Review one mix against the target's own layout and apply it as one undo step.
use super::*;
use egui::{Color32, RichText, vec2};
use studio_ui::{AMBER, EDGE, MUTED, WHITE, display};
#[path = "garage_glass_profile.rs"]
mod profile;
#[path = "garage_tint_recipe.rs"]
mod recipe;
use profile::Profile;

type Panes = [Option<u32>; 3];

// The pair labels describe where these words were found. They do not
// imply that either word is a particular physical or optical property.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Pair {
    Standard,
    Color,
}

impl Pair {
    fn name(self) -> &'static str {
        match self {
            Self::Standard => "Standard pair",
            Self::Color => "Color pair",
        }
    }

    fn words(self) -> [u32; 2] {
        PAIRS[self as usize]
    }

    fn read(parts: &[u32]) -> Option<Self> {
        if film::direct(parts).is_some() || group_sites(parts).ok()?.len() != 5
            || parts.iter().any(|w| matches!(*w, 0xb370d8b2 | 0x2b1c3691)) {
            return None;
        }
        let [_, _, _, a, b] = indices(parts).ok()?;
        let pair = [parts[a?], parts[b?]];
        [Self::Standard, Self::Color].into_iter().find(|p| p.words() == pair)
    }

    fn set(self, parts: &mut [u32]) -> Result<(), String> {
        if Self::read(parts).ok_or(LAYOUT)? == self {
            return Err("The selected glass pair is already fitted.".into());
        }
        let [_, _, _, Some(a), Some(b)] = indices(parts)? else { return Err(LAYOUT.into()) };
        [parts[a], parts[b]] = self.words();
        if Self::read(parts) != Some(self) { return Err(LAYOUT.into()); }
        Ok(())
    }
}

pub(super) fn exact_film(parts: &[u32]) -> Option<u32> {
    let pair = Pair::read(parts)?;
    let [Some(front), Some(rear), Some(other)] = pane_words(parts).ok()? else { return None };
    let [a, b] = pair.words();
    let mut candidates = (1..=2).flat_map(film::films)
        .filter(|&id| linked(id).is_some_and(|(row, _)| row == [front, rear, other, a, b]));
    let id = candidates.next()?;
    candidates.next().is_none().then_some(id)
}

// Copy shades only. The paired settings and inventory belong to a full
// shop conversion. A partial car may not even have all three panes.
fn film_shades(current:Panes, id:u32) -> Option<Panes> {
    let (values,_)=linked(id)?;
    Some(staged_words(current,[Some(values[0]),Some(values[1]),Some(values[2])]))
}

pub(super) fn paint_pane(ui:&egui::Ui,r:egui::Rect,word:u32,active:bool) {
    let city=crate::catalog::texture(ui.ctx(),"studio-vice-city-night",include_bytes!("../assets/art/vice-city-night.jpg"));
    let p=ui.painter();
    if let Some(tex)=&city {
        let scale=r.aspect_ratio()/tex.aspect_ratio();
        let uv=egui::Rect::from_center_size(egui::pos2(0.5,0.5),vec2(scale.min(1.),scale.recip().min(1.)));
        p.add(egui::epaint::RectShape::filled(r,6,Color32::WHITE).with_texture(tex.id(),uv));
    } else {p.add(studio_ui::gradient_box(r,6.));}
    let ([red,green,blue],alpha)=tint_preview(word);
    p.rect_filled(r,6.,Color32::from_rgba_unmultiplied(red,green,blue,alpha));
    p.rect_stroke(r,6.,egui::Stroke::new(if active{2.}else{1.},if active{ICE}else{EDGE}),egui::StrokeKind::Inside);
}

pub(super) fn show_film(ui:&mut egui::Ui, words:&[u32]) {
    let Ok([Some(a),Some(b),Some(c)])=pane_words(words) else {return};
    ui.horizontal_wrapped(|ui|{
        ui.colored_label(WHITE, format!("Front {}    Rear {}",displayed_shade(a),displayed_shade(b)));
        ui.colored_label(MUTED, format!("Extra shade {}",displayed_shade(c)))
            .on_hover_text("The save includes a third shade. Its window is unknown.");
    });
    ui.collapsing("Preview shade", |ui| {
        let key=ui.id().with("film-pane");
        let mut pane=ui.data(|d| d.get_temp::<usize>(key).unwrap_or(0));
        studio_ui::tabs(ui,&mut pane,[(0,"Front"),(1,"Rear"),(2,"Extra shade")]);
        ui.data_mut(|d| d.insert_temp(key,pane));
        let width=ui.available_width().min(310.);
        let (r,_)=ui.allocate_exact_size(vec2(width,width*0.46),egui::Sense::hover());
        paint_pane(ui,r,[a,b,c][pane],false);
        ui.weak("Approximate preview");
    });
}

#[cfg(test)]
#[path="garage_glass_mix_tests.rs"]
mod tests;

#[derive(Clone, PartialEq, Eq)]
pub(super) struct Request {
    guid: u64,
    before: Vec<u32>,
    links: Vec<u32>,
    choices: Panes,
    starter: Option<film::Starter>,
    repair: Option<Vec<u32>>,
    after: Vec<u32>,
    remove: bool,
    pair: Option<Pair>,
    sync: Option<u32>,
}

pub(super) fn snapshot(save: &Save) -> Result<Overview, String> {
    let (inv, cars) = garage(save)?;
    Overview::read(save, &inv, &cars)
}

impl Request {
    #[cfg(test)]
    fn preview(car: &Vehicle, choices: Panes, remove: bool) -> Result<Self, String> {
        Self::from_base(car, choices, remove, None)
    }

    #[cfg(test)]
    fn from_base(car: &Vehicle, choices: Panes, remove: bool, starter: Option<film::Starter>) -> Result<Self, String> {
        Self::plan(car, choices, remove, starter, None, None)
    }

    fn plan(car: &Vehicle, choices: Panes, remove: bool, starter: Option<film::Starter>,
            pair: Option<Pair>, sync: Option<u32>) -> Result<Self, String> {
        if !car.appearance_editable() || (choices == [None; 3] && pair.is_none() && sync.is_none()) {
            return Err(LAYOUT.into());
        }
        let links = car.appearance.get(shop::TINT).ok_or(LAYOUT)?;
        let compact = film::direct(&car.words).is_some();
        let model = car.model.ok_or(LAYOUT)?;
        let repair = profile::starting_parts(car, starter)?;
        if remove && repair.is_some() { return Err(LAYOUT.into()); }
        let base = repair.as_deref().unwrap_or(&car.words);
        let mut after = if choices == [None; 3] {
            base.to_vec()
        } else {
            change(base, Pick::Mix(choices))?
        };
        if pair.is_some() || sync.is_some() {
            let profile = Profile::read(base, model)
                .ok_or("This edit needs three panes and a supported same-model glass profile.")?;
            let previous = film::previous(links)?;
            if repair.is_some() && choices == [None; 3] && pair.is_none() {
                return Err("Choose a pane shade or profile for this conversion.".into());
            }
            if let Some(product) = film::direct(&car.words)
                && previous.is_some_and(|id| id != product.id) {
                return Err("The fitted film conflicts with the saved tint purchase.".into());
            }
            if let Some(pair) = pair {
                profile.apply(&mut after, pair)?;
            }
            if let Some(id) = sync
                && (remove || (!compact && previous == Some(id)) || exact_film(&after) != Some(id)) {
                return Err("The shop selection does not match all five glass settings.".into());
            }
        }
        if remove
            && (compact
                || film::previous(links)?.is_none()
                || linked_source(&after, links).is_some())
        {
            return Err("Only a conflicting, identified tint purchase can be cleared.".into());
        }
        Ok(Self {
            guid: car.guid,
            before: car.words.clone(),
            links: links.clone(),
            choices,
            starter,
            repair,
            after,
            remove,
            pair,
            sync,
        })
    }

    pub(super) fn apply(&self, save: &mut Save, view: &Vehicle) -> Result<(), String> {
        if Self::plan(view, self.choices, self.remove, self.starter, self.pair, self.sync)? != *self {
            return Err("The glass preview changed. Review this vehicle again.".into());
        }
        let compact = film::direct(&view.words).is_some();
        let clear = self.remove || (compact && self.sync.is_none());
        write_verified(save, view, &self.after, clear, self.sync)
    }
}

pub(super) fn write_verified(save: &mut Save, view: &Vehicle, after: &[u32], clear: bool, sync: Option<u32>) -> Result<(), String> {
        let mut draft = save.clone();
        let links = view.appearance.get(shop::TINT).ok_or(LAYOUT)?;
        if clear && sync.is_some() {return Err(LAYOUT.into());}
        if after == view.words && (sync.is_some() || clear) {
            appearance_capture::edit_inventory_tint(&mut draft, view, sync)?;
        } else {
            // The preview has already rebuilt the exact starting panes and applied
            // each requested change. Write once, without an intermediate purchase.
            appearance_capture::write_tint(&mut draft, view, after.to_vec(), sync)?;
        }
        if clear && !links.is_empty() && after != view.words {
            let mixed = snapshot(&draft)?;
            let car = mixed.car(view.guid).ok_or(LAYOUT)?;
            if car.appearance != view.appearance || car.words != after {
                return Err(LAYOUT.into());
            }
            appearance_capture::edit_inventory_tint(&mut draft, car, None)?;
        }
        let verified = snapshot(&draft)?;
        let got = verified.car(view.guid).ok_or(LAYOUT)?;
        let mut expected = view.appearance.clone();
        if clear {
            expected.insert(shop::TINT, vec![]);
        }
        if let Some(id) = sync {
            expected.insert(shop::TINT, vec![id]);
            let compact = film::direct(&got.words).is_some_and(|p| p.id == id)
                && group_sites(&got.words)?.is_empty() && paint_context(&got.words).is_some();
            if !compact && linked_source(&got.words, &[id]) != Some(id) { return Err(LAYOUT.into()); }
        }
        let before = snapshot(save)?;
        if before.vehicles.len() != verified.vehicles.len()
            || before.vehicles.iter().filter(|other| other.guid != view.guid).any(|other| {
                verified.car(other.guid).is_none_or(|sibling|
                    sibling.raw != other.raw || sibling.appearance != other.appearance || sibling.items != other.items)
            })
            || got.words != after
            || got.appearance != expected
            || got.serial != view.serial
            || got.model != view.model
            || got.key != view.key
            || got.fields != view.fields
            || got.storage() != view.storage()
            || (sync.is_none() && (!clear || links.is_empty()) && (got.items != view.items || draft.section_bytes(INV) != save.section_bytes(INV)))
            || save
                .section_bodies()
                .filter(|(id, _)| *id != INV && *id != VEH)
                .any(|(id, b)| draft.section_bytes(id) != Some(b))
        {
            return Err("The glass mix failed read-back. No changes were kept.".into());
        }
        *save = draft;
        Ok(())
}

#[derive(Default)]
pub(super) struct Controls {
    // 0 targets every available pane, 1..=3 address one glass channel.
    target: usize,
    shelf: recipe::Shelf,
    consent: Option<Request>,
    expansion: Option<Request>,
    pair: Option<Pair>,
    purchase: Option<Request>,
    starter: Option<film::Starter>,
}

impl Controls {
    pub(super) fn revoke(&mut self) { self.consent=None; self.purchase=None; self.expansion=None; }
    pub(super) fn pair_pending(&self) -> bool { self.pair.is_some() }
    pub(super) fn clear_source(&mut self) {
        if self.starter.take().is_some() { self.revoke(); }
    }
    pub(super) fn starting_panes(
        &mut self,
        ui: &mut egui::Ui,
        car: &Vehicle,
        fallback: Option<&(Vec<u32>, &'static str)>,
        pending: bool,
    ) -> Result<Panes, String> {
        let model = car.model.ok_or(LAYOUT)?;
        let links = &car.appearance[shop::TINT];
        let compact = film::direct(&car.words);
        let automatic = if compact.is_some() {
            Some(expanded_mix_base(&car.words, model, links))
        } else { None };
        let options = film::pane_options(&car.words, model, links);
        let standard = fallback.is_some() || automatic.as_ref().is_some_and(Result::is_ok);
        if self.starter.is_some_and(|s| !options.contains(&s)) {
            self.starter = None;
            self.revoke();
        }
        if !standard && self.starter.is_none() {
            self.starter = options.first().copied();
        }
        #[cfg(feature = "ui-capture")]
        if std::env::var("VICE_STUDIO_PREVIEW_PAGE").as_deref()==Ok("Mix repair") {
            self.starter = options.iter().find(|s|s.name.contains("Hornet")).copied().or(self.starter);
        }
        if !options.is_empty() {
            let prior=self.starter;
            ui.horizontal_wrapped(|ui|{
                ui.label(RichText::new("Start with").color(ICE).strong());
                ui.add_enabled_ui(!pending,|ui| {
                    ui.horizontal_wrapped(|ui| {
                        if standard {ui.selectable_value(&mut self.starter,None,"Standard");}
                        for &source in options {
                            let button=ui.selectable_value(&mut self.starter,Some(source),source.name);
                            button.on_hover_ui(|ui|{
                                if let Ok(words)=source.assemble(&car.words,model,links)
                                    && let Ok(panes)=pane_words(&words) {
                                    ui.label(glass_summary(panes));
                                }
                            });
                        }
                    });
                });
            });
            if prior != self.starter {self.revoke();}
            if pending && options.len()+usize::from(standard)>1 {
                ui.weak("Discard the mix to switch starting panes.");
            }
        }
        if let Some(product)=compact {
            ui.colored_label(AMBER, if links.is_empty() {
                format!("Applying replaces {} with individual panes.",product.name)
            } else {
                format!("Applying replaces {}. Check the purchase below before confirming.",product.name)
            });
        }
        if let Some(source)=self.starter {
            let words=source.assemble(&car.words,model,links)?;
            let panes=pane_words(&words)?;
            ui.label(glass_summary(panes));
            if compact.is_none() {ui.weak("Starts with three panes. Unknown settings may override them in game.");}
            return Ok(panes);
        }
        if let Some((words,evidence))=fallback {
            ui.colored_label(AMBER,format!("Experimental  ·  {}",car.title));
            ui.label(*evidence);
            return pane_words(words);
        }
        let (words,donor)=automatic.ok_or(LAYOUT)??;
        if let Some(name)=donor {ui.label(format!("Starting panes from {name}"));}
        pane_words(&words)
    }

    pub(super) fn show(
        &mut self,
        ui: &mut egui::Ui,
        car: &Vehicle,
        current: Panes,
        staged: &mut Panes,
        enabled: bool,
        missing: bool,
    ) -> Option<Request> {
        let mut apply = None;
        let links = car.appearance[shop::TINT].as_slice();
        let compact = film::direct(&car.words);
        let eligible = profile::starting_parts(car, self.starter).ok().and_then(|base| {
            let old = film::previous(links).ok()?;
            if compact.is_some_and(|p| old.is_some_and(|id| p.id != id)) {return None;}
            Profile::read(base.as_deref().unwrap_or(&car.words), car.model?)
        });
        #[cfg(feature = "ui-capture")]
        if matches!(std::env::var("VICE_STUDIO_PREVIEW_PAGE").as_deref(), Ok("Glass profile"|"Profile setup"))
            && let Some(profile) = eligible {
            let next = if profile.current() == Some(Pair::Color) { Pair::Standard } else { Pair::Color };
            self.pair = Some(next);
            *staged = film_shades(current, if next == Pair::Color { 0xd2517b29 } else { 0xe056c07b }).unwrap();
        }
        #[cfg(feature = "ui-capture")]
        if matches!(
            std::env::var("VICE_STUDIO_PREVIEW_PAGE").as_deref(),
            Ok("Glass mix" | "RSX shades" | "Mix repair")
        ) {
            self.target = 2;
            *staged = staged_words(
                current,
                [
                    Some(Shade::Black(20).word(0)),
                    Some(Shade::Color("Cyan").word(1)),
                    None,
                ],
            );
        }
        studio_ui::surface(10).show(ui,|ui|{
            ui.set_min_width(ui.available_width());
            let compact_view = ui.ctx().screen_rect().height() < 720.;
            let baseline=ui.horizontal_wrapped(|ui|{
                ui.label(RichText::new("Glass mix").font(display(18.)).color(WHITE));
                if !compact_view { ui.label("Choose a pane, then a shade."); }
                ui.button("Hold to compare").on_hover_text("Hold to see the starting panes. For a conversion or repair, this shows the matching factory recipe.").is_pointer_button_down_on()
            }).inner;
            if self.target>0 && current[self.target-1].is_none(){self.target=0;}
            ui.horizontal_wrapped(|ui|{
                ui.spacing_mut().item_spacing.x=5.;
                ui.selectable_value(&mut self.target,0,"All panes");
                for (ch,label) in LABELS.iter().enumerate(){
                    ui.add_enabled_ui(current[ch].is_some(),|ui|{
                        ui.selectable_value(&mut self.target,ch+1,*label);
                    });
                }
            });
            if let Some(next) = ui.add_enabled_ui(enabled, |ui|
                self.shelf.bar(ui, current, *staged, self.target)).inner {
                *staged = next;
                self.revoke();
            }
            let focus=self.target.checked_sub(1).or_else(||current.iter().position(Option::is_some));
            ui.horizontal_top(|ui|{
                if ui.available_width()>450. && let Some(i)=focus && let Some(word)=current[i] {
                    ui.vertical(|ui|{
                        ui.set_width(155.);
                        let (r,_)=ui.allocate_exact_size(vec2(155.,78.),egui::Sense::hover());
                        paint_pane(ui,r,if baseline{word}else{staged[i].unwrap_or(word)},false);
                        ui.small(format!("{} preview", LABELS[i]));
                    });
                }
                if compact_view { ui.spacing_mut().interact_size.y = 18.; }
                egui::Grid::new("shade-changes").spacing(vec2(12.,if compact_view {2.} else {6.})).show(ui, |ui|{
                    for (ch,name) in LABELS.iter().enumerate(){
                        let Some(word)=current[ch] else {continue};
                        ui.colored_label(if self.target==0 || self.target==ch+1 {ICE}else{WHITE},format!("{name} now"));
                        ui.label(displayed_shade(word));
                        if let Some(new)=staged[ch] {
                            ui.colored_label(PINK,format!("→ {}",displayed_shade(new)));
                            if ui.small_button("Reset").clicked(){staged[ch]=None;}
                        }
                        ui.end_row();
                    }
                });
            });
            ui.add_space(3.);
            let target=self.target;
            let applies=|ch:usize|current[ch].is_some()&&(target==0||target==ch+1);
            let mut row=|ui:&mut egui::Ui, colored:bool|{
                let gap=5.;
                let count=if colored{8}else{12};
                let cols=((ui.available_width()+gap)/if colored{78.}else{56.}).floor().clamp(1.,count as f32) as usize;
                let width=((ui.available_width()+gap)/cols as f32-gap).floor();
                let shades:Vec<_>=Shade::choices().filter(|s|matches!(s,Shade::Color(_))==colored).collect();
                for group in shades.chunks(cols){
                    ui.horizontal(|ui|{
                        ui.spacing_mut().item_spacing.x=gap;
                        for &shade in group{
                            let seen=(0..3).filter(|&i|applies(i)).all(|i|WORDS[&shade.word(i)].observed);
                            let selected=(0..3).filter(|&i|applies(i)).all(|i|staged[i].or(current[i])==Some(shade.word(i)));
                            let ([r,g,b],_)=tint_preview(shade.word(0));
                            let accent=match shade{
                                Shade::Color(_)=>Color32::from_rgb(r,g,b),
                                Shade::Black(n)=>Color32::from_gray(225-n*2)
                            };
                            let fill=if selected {ICE}else{Color32::from_rgb(28,28,48)};
                            let text=if selected {studio_ui::BG}else{WHITE};
                            let button=egui::Button::new(RichText::new(shade_label(shade,seen)).color(text).size(13.))
                                .fill(fill).stroke(egui::Stroke::new(1.,if selected {ICE}else{EDGE}))
                                .min_size(vec2(width,34.));
                            let response=ui.add_enabled(enabled,button);
                            let r=response.rect;
                            ui.painter().hline(r.x_range().shrink(5.),r.bottom()-3.,egui::Stroke::new(3.,accent));
                            if response.clicked(){
                                for ch in 0..3 {
                                    if applies(ch){
                                        let next=shade.word(ch);
                                        staged[ch]=(Some(next)!=current[ch]).then_some(next);
                                    }
                                }
                            }
                        }
                    });
                }
            };
            row(ui,false);
            row(ui,true);
            ui.colored_label(MUTED,"Color films use 50%. * Unconfirmed shade. Previews are approximate.");
            if let Some(next) = ui.add_enabled_ui(enabled, |ui|
                self.shelf.import(ui, current, *staged, self.target)).inner {
                *staged = next;
                self.revoke();
                ui.scroll_to_cursor(Some(egui::Align::Center));
            }
            if self.target==0 || self.target==3 {ui.small("The extra shade is saved, but its window is unknown.");}
            ui.collapsing("Start from shop shades",|ui|{
                ui.label("Replace the preview on all available panes. You can adjust each shade before applying.");
                ui.weak("No new purchase or paired settings. Use Film shop for the complete preset. * Derived shades.");
                for group in [1,2] {
                    ui.horizontal_wrapped(|ui|{
                        for id in film::films(group) {
                            let Some(choices)=film_shades(current,id) else {continue};
                            let Some(product)=shop::find(shop::TINT,id) else {continue};
                            let (values,seen)=linked(id).unwrap();
                            let prefix = if group == 2 { "Film · " } else { "" };
                            let label = format!("{prefix}{}{}", product.name, if seen { "" } else { " *" });
                            let (rgb,_)=tint_preview(values[0]);
                            let color=if group==1 {ICE} else {Color32::from_rgb(rgb[0],rgb[1],rgb[2])};
                            let button=egui::Button::new(label).stroke(egui::Stroke::new(1.,color)).corner_radius(6.);
                            let response=ui.add_enabled(enabled && choices!=[None;3],button);
                            let shown=std::array::from_fn(|i|choices[i].or(current[i]));
                            if response.on_hover_text(glass_summary(shown)).on_disabled_hover_text("Already matches or another edit is pending.").clicked(){
                                *staged=choices;
                                self.target=0;
                                self.revoke();
                            }
                        }
                    });
                }
            });
            if let Some(profile) = eligible {
                let original = profile.current();
                ui.separator();
                ui.horizontal_wrapped(|ui| {
                    ui.strong("Glass profile");
                    if original.is_none() && ui.add_enabled(enabled, egui::Button::new("Panes only")
                        .selected(self.pair.is_none())).clicked() {
                        self.pair = None;
                        self.revoke();
                    }
                    for p in [Pair::Standard, Pair::Color] {
                        let selected = self.pair.or(original) == Some(p);
                        let [a, b] = p.words();
                        let button = egui::Button::new(p.name()).selected(selected);
                        if ui.add_enabled(enabled, button)
                            .on_hover_text(format!("Saved together   {a:08X}  /  {b:08X}")).clicked() {
                            self.pair = (Some(p) != original).then_some(p);
                            self.revoke();
                        }
                    }
                    if self.pair.is_some() && let Some(was)=original {
                        let prefix=if missing || compact.is_some() {"Starting profile"} else {"Was"};
                        ui.colored_label(PINK, format!("{prefix} · {}", was.name()));
                    }
                });
                if let Profile::Add{example,..}=profile {
                    ui.colored_label(AMBER, format!("Optional · Add two fields in the order found on {example}. Appearance unverified."));
                } else {
                    ui.weak("Two extra settings found with split shades and color films. Their visual effect is unverified.");
                }
            }
            if staged.iter().all(Option::is_none) && self.pair.is_none() {
                self.revoke();
                if eligible.is_some() && let Some(id) = exact_film(&car.words)
                    && let Some(item) = shop::find(shop::TINT, id)
                    && let Ok(request) = Request::plan(car, *staged, false, None, None, Some(id)) {
                    ui.horizontal_wrapped(|ui| {
                        let old = request.links.first().and_then(|&id| shop::find(shop::TINT, id));
                        ui.label(format!("All five fields match {}.", item.name));
                        let label = old.map_or_else(|| "Add matching purchase".to_string(),
                            |p| format!("Replace {} purchase with {}", p.name, item.name));
                        if ui.add_enabled(enabled, egui::Button::new(label)).clicked() {
                            apply = Some(request);
                        }
                    });
                }
                return;
            }
            let preview=Request::plan(car,*staged,false,self.starter,self.pair,None);
            if self.consent.as_ref()!=preview.as_ref().ok(){self.consent=None;}
            if self.purchase.as_ref()!=preview.as_ref().ok(){self.purchase=None;}
            if self.expansion.as_ref()!=preview.as_ref().ok(){self.expansion=None;}
            let mut allowed=enabled;
            if let Ok(plan)=&preview {
                if eligible.is_some() && let Some(id) = exact_film(&plan.after)
                    && (!links.contains(&id) || compact.is_some()) && let Some(product) = shop::find(shop::TINT,id) {
                    let mut purchase = self.purchase.is_some();
                    let old = links.first().and_then(|&id| shop::find(shop::TINT, id));
                    let label = old.map_or_else(|| format!("Add matching purchase · {}", product.name),
                        |p| if p.id==id { format!("Keep matching purchase · {}", p.name) }
                            else {format!("Replace {} purchase with {}", p.name, product.name)});
                    if ui.checkbox(&mut purchase, label).changed() {
                        self.purchase = purchase.then(||plan.clone());
                        self.consent = None;
                        self.expansion = None;
                    }
                }
                if missing || compact.is_some() {
                    let mut approved=self.consent.is_some();
                    let caption=if missing {"Add missing panes on a spare copy"}
                        else if self.purchase.is_some() {"Replace film and use the selected purchase on a spare copy"}
                        else if plan.links.is_empty() {"Replace the compact film on a spare copy"}
                        else {"Replace film and clear its purchase on a spare copy"};
                    if ui.checkbox(&mut approved,caption).changed(){
                        self.consent=approved.then(||plan.clone());
                    }
                    allowed&=approved;
                } else if self.purchase.is_none() && film::direct(&car.words).is_none() && !plan.links.is_empty() {
                    if let Ok(Some(old))=film::previous(&plan.links) {
                        let name=shop::find(shop::TINT,old).unwrap().name;
                        if linked_source(&plan.after,&plan.links).is_some(){
                            ui.colored_label(ICE,format!("Matches the saved {name} purchase."));
                        }else{
                            ui.colored_label(AMBER,format!("{name} may override this mix in game."));
                            let mut clear=self.consent.is_some();
                            if ui.checkbox(&mut clear,"Clear the saved tint purchase with this mix").changed(){
                                self.consent=clear.then(||plan.clone());
                            }
                        }
                    }else{
                        ui.colored_label(AMBER,"Unidentified tint purchase. Only the pane settings will change.");
                    }
                }
                if self.pair.is_some() && matches!(eligible,Some(Profile::Add{..})) {
                    let mut approved=self.expansion.is_some();
                    if ui.checkbox(&mut approved,"Add two experimental profile fields").changed() {
                        self.expansion=approved.then(||plan.clone());
                    }
                    allowed &= approved;
                }
            } else if let Err(e)=&preview {ui.colored_label(AMBER,e);}
            ui.horizontal_wrapped(|ui|{
                let label=if missing{"Add panes and apply mix"}else{"Apply glass mix"};
                if ui.add_enabled(allowed&&preview.is_ok(),studio_ui::primary(label)).clicked(){
                    apply=preview.ok().map(|mut plan|{
                        plan.remove=!missing && compact.is_none() && self.consent.is_some();
                        if self.purchase.is_some() { plan.sync = exact_film(&plan.after); }
                        plan
                    });
                }
                if ui.button("Discard mix").clicked(){*staged=[None;3];self.pair=None;self.revoke();}
            });
        });
        apply
    }
}

#[cfg(test)]
pub(super) fn prove_factory_mix(car: &Vehicle, choices: Panes, desired: [u32; 2]) -> Result<Request, String> {
    let pair = [Pair::Standard, Pair::Color].into_iter().find(|pair| pair.words() == desired);
    let pair = pair.filter(|pair| Some(*pair) != Pair::read(&car.words));
    Request::plan(car, choices, false, None, pair, None)
}
