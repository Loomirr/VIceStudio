//! A starter contributes only its recorded pane IDs, in source order.
//! Existing auxiliaries and unknown components stay where they were.
use super::*;
#[cfg(test)]
#[path = "garage_tint_starter_tests.rs"]
mod tests;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::garage::equipment::tint) struct Starter {
    pub(in crate::garage::equipment::tint) name: &'static str,
    parts: [u32; 3],
}

fn catalogue() -> &'static HashMap<u32, Vec<Starter>> {
    static DATA: LazyLock<HashMap<u32, Vec<Starter>>> = LazyLock::new(|| {
        let mut found: HashMap<u32, Vec<Starter>> = HashMap::new();
        for (model, name, source) in stock::glass_sources() {
            if direct(source).is_some() || group_sites(source).is_err() {
                continue;
            }
            let Ok(panes) = pane_words(source) else {
                continue;
            };
            if panes.contains(&None) {
                continue;
            }
            let Ok(parts) = source
                .iter()
                .copied()
                .filter(|w| WORDS.contains_key(w))
                .collect::<Vec<_>>()
                .try_into()
            else {
                continue;
            };
            let options = found.entry(model).or_default();
            if !options
                .iter()
                .any(|s| pane_words(&s.parts).ok() == Some(panes))
            {
                options.push(Starter { name, parts });
            }
        }
        found
    });
    &DATA
}

pub(in crate::garage::equipment::tint) fn choices(
    words: &[u32],
    model: u32,
    links: &[u32],
) -> &'static [Starter] {
    if words.is_empty() {
        return &[];
    }
    let Ok([None, None, None, d, e]) = indices(words) else {
        return &[];
    };
    if d.is_some_and(|i| words[i] != PAIRS[0][0]) || e.is_some_and(|i| words[i] != PAIRS[0][1]) {
        return &[];
    }
    let mut films = words.iter().filter_map(|w| direct(&[*w]));
    let current = films.next();
    if films.next().is_some()
        || (!links.is_empty() && !matches!(links,[id] if current.is_some_and(|p|p.id==*id)))
    {
        return &[];
    }
    catalogue().get(&model).map_or(&[], Vec::as_slice)
}

impl Starter {
    pub(in crate::garage::equipment::tint) fn assemble(
        self,
        words: &[u32],
        model: u32,
        links: &[u32],
    ) -> Result<Vec<u32>, String> {
        if !choices(words, model, links).contains(&self) {
            return Err("This vehicle no longer matches the pane preview.".into());
        }
        let mut next = words.to_vec();
        if let Some(at) = words.iter().position(|w| direct(&[*w]).is_some()) {
            next.splice(at..=at, self.parts);
        } else {
            next.extend(self.parts);
        }
        if next.len() > 65535
            || direct(&next).is_some()
            || pane_words(&next)? != pane_words(&self.parts)?
            || !matches!(group_sites(&next)?.len(), 3 | 5)
        {
            return Err("The pane layout failed verification.".into());
        }
        Ok(next)
    }
}

pub(super) fn show(
    ui: &mut egui::Ui,
    options: &[Starter],
    enabled: bool,
    review: &mut Option<Choice>,
) {
    ui.label(
        egui::RichText::new("Choose a starting tint")
            .font(studio_ui::display(18.))
            .color(ICE),
    );
    ui.label("Apply a recorded set here, or choose it in Mix panes to customize before applying. The extra shade has no confirmed window.");
    for &s in options {
        ui.separator();
        ui.horizontal_wrapped(|ui| {
            if ui
                .add_enabled(
                    enabled,
                    egui::Button::new(
                        egui::RichText::new(format!("Review  ·  {}", s.name)).color(ICE),
                    ),
                )
                .on_hover_text("Check all three shades before changing your draft")
                .clicked()
            {
                *review = Some(Choice::Panes(s));
            }
        });
        let panes = pane_words(&s.parts).expect("verified pane set");
        ui.horizontal_wrapped(|ui| {
            for (i, id) in panes.into_iter().enumerate() {
                let word = id.expect("complete set");
                let (rgb, a) = tint_preview(word);
                let (swatch, _) =
                    ui.allocate_exact_size(egui::vec2(23., 17.), egui::Sense::hover());
                let p = ui.painter();
                p.rect_filled(swatch, 4, egui::Color32::from_rgb(178, 214, 239));
                p.rect_filled(
                    swatch,
                    4,
                    egui::Color32::from_rgba_unmultiplied(rgb[0], rgb[1], rgb[2], a),
                );
                ui.label(format!("{} {}", LABELS[i], glass_label(id)))
                    .on_hover_text(format!("{word:08X}"));
            }
        });
    }
}
