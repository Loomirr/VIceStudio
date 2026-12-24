//! Explicit, reversible trials. Never use inferred glass in automatic repairs.
use super::*;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Edit {
    Trio,
    Rear,
    RemoveTrio,
    RemoveRear,
}
impl Edit {
    fn title(self) -> &'static str {
        match self {
            Self::Trio => "Try editable panes",
            Self::Rear => "Try rear tint",
            Self::RemoveTrio => "Remove test panes",
            Self::RemoveRear => "Remove test rear tint",
        }
    }
    fn removing(self) -> bool {
        matches!(self, Self::RemoveTrio | Self::RemoveRear)
    }
}

// Two actual three-word factory runs, with different serialized orders.
// Do not copy neighboring parts or assign the donor's model to the target.
const EXAMPLES: [&str; 2] = ["'79 Youga XL", "Hauler"];
const NATIVE_EXAMPLES: [(u32, u32, u32); 2] = [
    (0x1779bdf3, 0x3c77d337, 0x15d40ed3),
    (0x5a82f9ae, 0xd05ceb56, 0x063350f7),
];
fn template(which: usize) -> Option<[u32; 3]> {
    static TEMPLATES: LazyLock<[Option<[u32; 3]>; 2]> = LazyLock::new(|| {
        std::array::from_fn(|i| {
            let (model, spec, configuration) = NATIVE_EXAMPLES[i];
            let mut candidates = stock::native_trial_layouts().filter(|&(owner, base, key, _)|
                (owner, base, key) == (model, spec, configuration));
            let (_, _, _, w) = candidates.next()?;
            if candidates.next().is_some() { return None; }
            let at = trio(w)?;
            w[at..at + 3].try_into().ok()
        })
    });
    TEMPLATES.get(which).copied().flatten()
}
fn trio(w: &[u32]) -> Option<usize> {
    let [Some(f), Some(r), Some(extra), None, None] = indices(w).ok()? else {
        return None;
    };
    if film::direct(w).is_some()
        || f == 0
        || !((extra + 1 == f && f + 1 == r) || (r + 1 == f && f + 1 == extra))
    {
        return None;
    }
    Some(f - 1)
}

const PREFIX: [u32; 3] = [0x2a99048e, 0xbcf151cd, 0x05f50f71];
const SUFFIX: [u32; 3] = [0x83f17461, 0x3d6b5b2b, 0x951d9c0c];
fn yankee(w: &[u32]) -> Option<(Edit, Vec<u32>)> {
    let [Some(f), rear, Some(extra), Some(d), Some(e)] = indices(w).ok()? else {
        return None;
    };
    if extra != f + 1
        || d != f + 4
        || e != f + 3
        || w.get(f + 2..f + 5)? != SUFFIX
        || film::direct(w).is_some()
    {
        return None;
    }
    let mut after = w.to_vec();
    let edit = if let Some(r) = rear {
        if r + 1 != f || w.get(r.checked_sub(3)?..r)? != PREFIX {
            return None;
        }
        after.remove(r);
        Edit::RemoveRear
    } else {
        if w.get(f.checked_sub(3)?..f)? != PREFIX {
            return None;
        }
        after.insert(f, pane_id(1, "black_05"));
        Edit::Rear
    };
    Some((edit, after))
}

#[derive(Clone, PartialEq, Eq)]
struct Plan {
    guid: u64,
    model: u32,
    raw: Vec<u8>,
    before: Vec<u32>,
    links: Vec<u32>,
    edit: Edit,
    which: usize,
    after: Vec<u32>,
}
impl Plan {
    fn new(v: &Vehicle, which: usize) -> Option<Self> {
        let model = v.model?;
        let links = v.appearance.get(shop::TINT)?;
        let w = &v.words;
        let (edit, after) = if model == game_hash("towtruck") {
            if !links.is_empty() {
                return None;
            }
            yankee(w)?
        } else if let Some(at) = trio(w) {
            if !links.is_empty() {
                return None;
            }
            let mut rest = w.clone();
            rest.drain(at..at + 3);
            if film::trial::reviewed_basis(model, &rest).is_none()
                || !film::trial::verified_trial_tail(model, &rest, at)
                || paint_context(w)? != rest
            {
                return None;
            }
            (Edit::RemoveTrio, rest)
        } else {
            let (mut base, at) = if let Some(p) = film::direct(w) {
                let at = w.iter().position(|id| *id == p.model)?;
                (
                    film::preview_setup(w, model, links, film::Choice::RemoveTrial).ok()?,
                    at,
                )
            } else {
                if !links.is_empty() || film::trial::reviewed_basis(model, w).is_none() {
                    return None;
                }
                (w.clone(), w.len())
            };
            if base.len() > 65532 || at > base.len() {
                return None;
            }
            let original = base.clone();
            base.splice(at..at, template(which)?);
            if trio(&base) != Some(at) || paint_context(&base)? != original {
                return None;
            }
            (Edit::Trio, base)
        };
        if after.len() > 65535 || (edit != Edit::Trio && which != 0) {
            return None;
        }
        Some(Self {
            guid: v.guid,
            model,
            raw: v.raw.clone()?,
            before: w.clone(),
            links: links.clone(),
            edit,
            which,
            after,
        })
    }
    fn apply(&self, save: &mut Save, v: &Vehicle) -> Result<(), String> {
        if Self::new(v, self.which).as_ref() != Some(self) {
            return Err("The pane selection changed. Review it again.".into());
        }
        mixer::write_verified(save, v, &self.after, !self.links.is_empty(), None)
    }
}
#[derive(Default)]
pub(super) struct Panel {
    review: Option<Plan>,
    consent: bool,
}
impl Panel {
    pub(super) fn pending(&self) -> bool {
        self.review.is_some()
    }
    pub(super) fn show(
        &mut self,
        ui: &mut egui::Ui,
        save: &mut Save,
        v: &Vehicle,
        enabled: bool,
    ) -> Option<Result<(), String>> {
        let first = Plan::new(v, 0);
        #[cfg(feature = "ui-capture")]
        if self.review.is_none()
            && std::env::var("VICE_STUDIO_PREVIEW_PAGE").as_deref() == Ok("Pane experiment")
        {
            self.review = first.clone();
        }
        let Some(plan) = self.review.clone() else {
            if let Some(p) = first {
                ui.horizontal_wrapped(|ui| {
                    if ui
                        .add_enabled(
                            enabled,
                            egui::Button::new(egui::RichText::new(p.edit.title()).color(ICE)),
                        )
                        .clicked()
                    {
                        self.review = Some(p);
                        self.consent = false;
                    }
                    ui.weak("Experimental  ·  Preview before applying");
                });
            }
            return None;
        };
        let mut result = None;
        studio_ui::accent_card(ui, ICE, |ui| {
            ui.colored_label(PINK, "EXPERIMENTAL   /   WINDOW TINT");
            ui.label(
                egui::RichText::new(plan.edit.title())
                    .font(studio_ui::display(22.))
                    .color(studio_ui::WHITE),
            );
            if plan.edit == Edit::Trio {
                ui.label("Choose a starting set, then fine-tune each shade in Mix panes.");
                let mut which = plan.which;
                ui.horizontal_wrapped(|ui| {
                    for (i, name) in EXAMPLES.iter().enumerate() {
                        ui.selectable_value(&mut which, i, *name);
                    }
                });
                if which != plan.which {
                    self.review = Plan::new(v, which);
                    self.consent = false;
                    return;
                }
                if let Some(film) = film::direct(&plan.before) {
                    ui.colored_label(
                        PINK,
                        format!(
                            "Replaces {}{}. Undo restores the previous setup.",
                            film.name,
                            if plan.links.is_empty() {
                                ""
                            } else {
                                " and clears its shop purchase"
                            }
                        ),
                    );
                }
            }
            if plan.edit == Edit::Rear {
                ui.label("The ’70 Reclaimer Tow has the same surrounding parts. This adds only its rear shade.");
            }
            let shown = if plan.edit.removing() {
                &plan.before
            } else {
                &plan.after
            };
            mixer::show_film(ui, shown);
            if plan.edit.removing() {
                ui.label(if plan.edit == Edit::RemoveRear {
                    "Only the rear value will be removed."
                } else {
                    "Removes the three values shown. A previous compact film won’t be restored."
                });
            } else {
                ui.colored_label(
                    ICE,
                    "No factory example confirms this setup on this model. The game may ignore it.",
                );
                ui.checkbox(&mut self.consent, "Test on a spare copy");
            }
            ui.horizontal_wrapped(|ui| {
                let apply = if plan.edit.removing() {
                    "Remove from draft"
                } else {
                    "Apply panes to draft"
                };
                if ui
                    .add_enabled(
                        enabled && (self.consent || plan.edit.removing()),
                        egui::Button::new(apply),
                    )
                    .clicked()
                {
                    result = Some(plan.apply(save, v));
                }
                if ui.button("Cancel pane review").clicked() {
                    *self = Self::default();
                }
            });
        });
        result
    }
}
#[cfg(test)]
#[path = "garage_glass_experiment_tests.rs"]
mod tests;
