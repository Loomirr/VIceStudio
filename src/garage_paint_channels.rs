//! Paint targets in packed vehicle records. Physical panel names depend on the model.
use super::*;
#[cfg(test)]
#[path = "garage_channels_tests.rs"]
mod tests;
use crate::studio_ui::{ICE, PINK};
pub(super) const TARGETS: [&[u8]; 6] = [BODY, &[1], &[2], &[3], &[4], &[5]];
type Picks = [Option<&'static str>; 3];

// A vehicle can have different channel sets for base coat, highlight and finish.
// Never infer missing IDs from another model, or respray over a compact preset.
pub(super) struct Coverage {
    pub(super) sites: [Vec<u8>; 3],
    pub(super) grouped: bool,
}

impl Coverage {
    // One independent bitset per field. A mask only narrows a verified layout.
    fn restrict(mut self, masks: [u8; 3]) -> Self {
        for (sites, mask) in self.sites.iter_mut().zip(masks) {
            sites.retain(|ch| mask & (1 << (ch - 1)) != 0);
        }
        // Keep custom edits independent of purchase records even when 1–3 happen to match.
        self.grouped = true;
        self
    }

    pub(super) fn read(words: &[u32], target: usize, extras: bool) -> Self {
        if target != 0 {
            return Self { sites: Field::ALL.map(|_| TARGETS[target].to_vec()), grouped: false };
        }
        let mut counts = [[0usize; 5]; 3];
        let mut blocked = [false; 3];
        for &word in words {
            if let Some(p) = catalogue().get(&word) {
                counts[p.field as usize][p.channel as usize - 1] += 1;
            }
            if let Some(p) = shop::mounted_product(word) {
                if p.slot == shop::BODY { blocked[0] = true; blocked[1] = true; }
                if p.slot == shop::FINISH { blocked[2] = true; }
            }
        }
        let sites = std::array::from_fn(|i| {
            let relevant = &counts[i][..if extras { 5 } else { 3 }];
            if relevant.iter().any(|&n| n > 1) {
                return Vec::new();
            }
            // The manufacturer group occupies Paint 1–3 only. Several cars
            // also have independent Paint 4 components beside a compact group.
            relevant.iter().enumerate().filter_map(|(j,&n)|
                (n == 1 && (!blocked[i] || j >= 3)).then_some((j + 1) as u8)
            ).collect()
        });
        let grouped = sites.iter().any(|channels| channels.as_slice() != BODY);
        Self { sites, grouped }
    }

    pub(super) fn expand(&self, picks: Picks, derived: bool) -> Option<Layers> {
        let mut layers = Layers::default();
        for (field, pick) in Field::ALL.into_iter().zip(picks) {
            let Some(key) = pick else { continue };
            let i = field as usize;
            let channels = &self.sites[i];
            if channels.is_empty() || (evidence(channels, field, key)? != Evidence::Recorded && !derived) {
                return None;
            }
            for &ch in channels {
                layers.0[ch as usize][i] = Some(key);
            }
        }
        Some(layers)
    }

    pub(super) fn summary(&self, ui: &mut egui::Ui) {
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 10.;
            for (f, channels) in Field::ALL.into_iter().zip(&self.sites) {
                let list = if channels.is_empty() {
                    "unavailable".into()
                } else {
                    channels.iter().map(u8::to_string).collect::<Vec<_>>().join(", ")
                };
                ui.label(f.label());
                ui.colored_label(if channels.is_empty() { PINK } else { ICE }, list);
            }
        });
        ui.weak("Only the listed channels change. Other parts and shop purchases stay as saved.");
    }
}

#[derive(Default, Clone, Copy)]
pub(in crate::garage) struct Layers(pub(super) [Picks; 6]);

impl Layers {
    pub(super) fn pending(&self) -> bool {
        self.0.iter().flatten().any(Option::is_some)
    }

    pub(super) fn edits(&self) -> impl Iterator<Item = Edit> + '_ {
        TARGETS
            .into_iter()
            .zip(&self.0)
            .flat_map(|(channels, picks)| {
                Field::ALL
                    .into_iter()
                    .zip(picks)
                    .filter_map(move |(field, &pick)| {
                        pick.map(|selection| Edit {
                            channels,
                            field,
                            selection,
                        })
                    })
            })
    }

    pub(super) fn derived(&self) -> bool {
        self.edits()
            .any(|e| evidence(e.channels, e.field, e.selection) != Some(Evidence::Recorded))
    }

    pub(super) fn values(&self, words: &[u32], ch: u8) -> Picks {
        Field::ALL.map(|f| {
            let i = f as usize;
            self.0[ch as usize][i]
                .or_else(|| if ch <= 3 && mounted(words,ch,f).is_some() { self.0[0][i] } else { None })
                .or_else(|| mounted(words, ch, f).map(|(_, part)| part.selection))
        })
    }

    // Copy meanings, never raw component IDs. Each destination has its own IDs.
    // Leave unsupported fields intact, including any edits the user already made.
    fn copy_from(&self, words: &[u32], source: u8, target: usize, derived: bool) -> Picks {
        let paint = self.values(words, source);
        let mut next = self.0[target];
        for field in Field::ALL {
            let i = field as usize;
            let Some(key) = paint[i] else { continue };
            let Some((_, saved)) = mounted(words, target as u8, field) else {
                continue;
            };
            if key == saved.selection {
                next[i] = None;
            } else if evidence(TARGETS[target], field, key)
                .is_some_and(|e| derived || e == Evidence::Recorded)
            {
                next[i] = Some(key);
            }
        }
        next
    }
}

impl Panel {
    pub(super) fn coverage(&self, words: &[u32]) -> Coverage {
        if self.target == 0 && let Some(masks) = self.custom_sites {
            return Coverage::read(words, 0, true).restrict(masks);
        }
        Coverage::read(words, self.target, self.include_extra)
    }

    pub(super) fn refine(&mut self, layers: Layers) {
        if let Some(n) = (1..=5).find(|&ch| layers.0[ch][self.active].is_some())
            .or_else(|| (1..=5).find(|&ch| layers.0[ch].iter().any(Option::is_some))) {
            self.target = n;
            self.layers = layers;
            self.pages = [0; 2];
        }
    }

    fn paint_grid(&mut self, ui: &mut egui::Ui, words: &[u32], enabled: bool) {
        let Some(mut masks) = self.custom_sites else { return };
        let actual = Coverage::read(words, 0, true);
        let last = actual.sites.iter().flatten().copied().max().unwrap_or(3).max(3);
        let dense = ui.available_width() < 435.;
        ui.horizontal_wrapped(|ui| {
            ui.weak("Choose where each layer goes. Shop purchases stay unchanged.");
            if ui.add_enabled(enabled && !self.layers.pending(),egui::Button::new("Select all")).clicked() {masks=[31;3];}
            if ui.add_enabled(enabled && !self.layers.pending(),egui::Button::new("Clear all")).clicked() {masks=[0;3];}
        });
        for (i, field) in Field::ALL.into_iter().enumerate() {
            let name = ["Color", "Highlight", "Finish"][i];
            let pick = self.layers.0[0][i];
            ui.push_id(("paint-row",i), |ui| ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing.x = if dense {3.} else {6.};
                ui.add_sized([79.,27.],egui::Label::new(name));
                for ch in 1..=last {
                    let bit = 1 << (ch-1);
                    let present = actual.sites[i].contains(&ch);
                    let selected = present && masks[i] & bit != 0;
                    let next = masks[i] ^ bit;
                    let valid = pick.is_none_or(|key| {
                        let sites = actual.sites[i].iter().copied().filter(|&c| next & (1 << (c-1)) != 0).collect::<Vec<_>>();
                        !sites.is_empty() && evidence(&sites,field,key).is_some_and(|e|self.derived || e==Evidence::Recorded)
                    });
                    let key = mounted(words,ch,field).map(|(_,p)|p.selection);
                    let text = if !present {"–".to_owned()} else if dense {ch.to_string()} else {format!("P{ch}")};
                    let button = egui::Button::new(egui::RichText::new(text)
                        .color(if selected { crate::studio_ui::BG } else { crate::studio_ui::MUTED }).strong())
                        .fill(if selected { [ICE,egui::Color32::from_rgb(201,184,255),PINK][i] } else {crate::studio_ui::BG})
                        .corner_radius(6.)
                        .min_size(egui::vec2(if dense {32.}else{48.}, 32.));
                    let response = ui.add_enabled(enabled && present && valid, button);
                    if present && field != Field::Finish
                        && let Some([r,g,b]) = (if selected {pick.or(key)}else{key}).and_then(crate::paint_palette::rgb) {
                        let bar=response.rect.shrink2(egui::vec2(5.,3.));
                        ui.painter().rect(egui::Rect::from_min_max(bar.left_bottom()-egui::vec2(0.,4.),bar.max),1,
                            egui::Color32::from_rgb(r,g,b),egui::Stroke::new(0.6,egui::Color32::from_white_alpha(120)),egui::StrokeKind::Inside);
                    }
                    if response.clicked() {
                        masks[i]=next;
                        self.active=i;
                    }
                    response.on_hover_text(format!("Paint {ch} · {name} · {}",key.map(pretty).unwrap_or_default()))
                        .on_disabled_hover_text(if !present {"No unique component on this car."} else {"Clear the staged choice before changing this target."});
                }
                if let Some(key)=pick {
                    if ui.small_button("Clear").on_hover_text(format!("Clear {}",pretty(key))).clicked() { self.layers.0[0][i]=None; }
                } else if !dense {
                    let count=actual.sites[i].iter().filter(|&&ch|masks[i] & (1<<(ch-1)) != 0).count();
                    ui.colored_label(if count>0 {ICE}else{PINK},format!("{count} selected"));
                }
            }));
        }
        if self.custom_sites != Some(masks) {self.pages=[0;2];}
        self.custom_sites = Some(masks);
    }

    pub(super) fn choose_target(&mut self, ui: &mut egui::Ui, words: &[u32], enabled: bool) {
        let present = |ch: u8| {
            Field::ALL
                .into_iter()
                .any(|f| mounted(words, ch, f).is_some())
        };
        if self.target > 0 && !present(self.target as u8) && !self.has_pending() {
            self.target = 0;
        }
        let pending = self.layers.pending();
        let whole = self.target == 0;
        let display = if whole && pending {
            self.coverage(words)
                .expand(self.layers.0[0],self.derived).unwrap_or_default()
        } else { self.layers };
        ui.horizontal_wrapped(|ui|{
            ui.spacing_mut().item_spacing.x=5.;
            for (n,channels) in TARGETS.iter().enumerate(){
                if n>0 && !present(n as u8){continue;}
                let caption=if n==0 {
                    if self.custom_sites.is_some() {"Custom mix"}else if self.include_extra {"All layers"}else{"Body · 1–3"}.to_owned()
                }else{format!("Paint {n}")};
                let active=self.target==n;
                let available=enabled&&(!pending||whole==(n==0));
                let mut button=egui::Button::new(caption).selected(active).min_size(egui::vec2(if n==0{99.}else{72.},38.));
                if self.layers.0[n].iter().any(Option::is_some) {button=button.stroke(egui::Stroke::new(1.,PINK));}
                let response=ui.add_enabled(available,button);
                let bar=response.rect.shrink2(egui::vec2(6.,3.));
                let step=bar.width()/channels.len() as f32;
                for (i,&ch) in channels.iter().enumerate() {
                    let [color,shine,_]=display.values(words,ch);
                    for (fraction,key,length) in [(0.,color,0.7),(0.7,shine,0.3)]{
                        let Some([r,g,b])=key.and_then(crate::paint_palette::rgb) else {continue};
                        let dot=egui::Rect::from_min_size(
                            bar.left_bottom()+egui::vec2((i as f32+fraction)*step,-5.),
                            egui::vec2((length*step-1.).max(1.),5.)
                        );
                        ui.painter().rect(dot,1,egui::Color32::from_rgb(r,g,b),egui::Stroke::new(0.55,egui::Color32::from_white_alpha(95)),egui::StrokeKind::Inside);
                    }
                }
                if response.clicked(){
                    self.target=n;
                    self.pages=[0;2];
                    if selected(words,TARGETS[n],Field::ALL[self.active]).is_none() {
                        self.active=Field::ALL.into_iter().position(|f|selected(words,TARGETS[n],f).is_some()).unwrap_or(0);
                    }
                }
                response.on_hover_ui(|ui|{
                    for &ch in *channels {
                        let [a,b,c]=display.values(words,ch).map(|v|v.map(pretty).unwrap_or_else(||"—".into()));
                        ui.label(format!("Paint {ch}   {a}  /  {b}  /  {c}"));
                    }
                }).on_disabled_hover_text("Apply or reset pending changes before switching between body and individual paint.");
            }
        });
        if self.target == 0 {
            ui.horizontal_wrapped(|ui| {
                let mut custom = self.custom_sites.is_some();
                if ui.add_enabled(enabled && !pending,egui::Checkbox::new(&mut custom,"Custom channels")).changed() {
                    self.custom_sites = custom.then_some(if self.include_extra {[31;3]}else{[7;3]});
                    self.pages = [0;2];
                }
                if !custom && (present(4) || present(5)) {
                    if ui.add_enabled(enabled && !pending, egui::Checkbox::new(&mut self.include_extra, "Include secondary paint channels"))
                        .on_hover_text("Extend the respray to available Paint 4 and 5 components. These can control additional surfaces.")
                        .changed() { self.pages = [0;2]; }
                }
            });
            self.paint_grid(ui, words, enabled);
            return;
        }
        ui.colored_label(ICE,"Apply multiple channels together. Panel locations vary by model. Shop entries stay unchanged.");
        let t = self.target;
        ui.horizontal_wrapped(|ui|{
            ui.label(format!("Copy to Paint {t}"));
            let mut any=false;
            for source in 1..=5u8 {
                if source as usize==t || !present(source){continue;}
                any=true;
                let next=self.layers.copy_from(words,source,t,self.derived);
                if ui.add_enabled(enabled && next!=self.layers.0[t],egui::Button::new(format!("From {source}")))
                    .on_hover_text(format!("Copy supported color, highlight and finish choices from Paint {source} to Paint {t}. Missing or unavailable fields stay unchanged.")).clicked(){
                    self.layers.0[t]=next;
                }
            }
            if !any {ui.weak("No other channels");}
            if self.layers.0[t].iter().any(Option::is_some) && ui.small_button("Reset channel").clicked(){self.layers.0[t]=[None;3];}
        });
        for n in 1..=5 {
            let picks = self.layers.0[n];
            if picks.iter().all(Option::is_none) {
                continue;
            }
            ui.horizontal_wrapped(|ui| {
                ui.colored_label(PINK, format!("Paint {n}"));
                for (field, key) in Field::ALL.into_iter().zip(picks) {
                    let Some(key) = key else {
                        continue;
                    };
                    if field != Field::Finish
                        && let Some(rgb) = crate::paint_palette::rgb(key)
                    {
                        let (r, _) =
                            ui.allocate_exact_size(egui::vec2(24., 16.), egui::Sense::hover());
                        ui.painter().rect_filled(
                            r,
                            4,
                            egui::Color32::from_rgb(rgb[0], rgb[1], rgb[2]),
                        );
                    }
                    ui.colored_label(ICE, format!("{}  {}", field.label(), pretty(key)));
                }
            });
        }
    }
}
