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
    imported_for: Option<u32>,
    imported_group: Option<[u32; 5]>,
}

struct Catalogues {
    shades: HashMap<u32, Vec<Starter>>,
    ordered: HashMap<u32, Vec<Starter>>,
}

fn catalogue() -> &'static Catalogues {
    static DATA: LazyLock<Catalogues> = LazyLock::new(|| {
        let mut found = Catalogues { shades: HashMap::new(), ordered: HashMap::new() };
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
            let ordered = found.ordered.entry(model).or_default();
            if !ordered.iter().any(|entry| entry.parts == parts) {
                ordered.push(Starter { name, parts, imported_for: None, imported_group: None });
            }
            let options = found.shades.entry(model).or_default();
            if !options
                .iter()
                .any(|s| pane_words(&s.parts).ok() == Some(panes))
            {
                options.push(Starter { name, parts, imported_for: None, imported_group: None });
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
    choices_from(words, model, links, &catalogue().shades)
}

pub(in crate::garage::equipment::tint) fn ordered_choices(words: &[u32], model: u32, links: &[u32]) -> &'static [Starter] {
    choices_from(words, model, links, &catalogue().ordered)
}

fn choices_from(words: &[u32], model: u32, links: &[u32], choices: &'static HashMap<u32, Vec<Starter>>) -> &'static [Starter] {
    if accepts_start(words, links) { choices.get(&model).map_or(&[], Vec::as_slice) } else { &[] }
}

pub(in crate::garage::equipment::tint) fn accepts_start(words: &[u32], links: &[u32]) -> bool {
    if words.is_empty() { return false; }
    let Ok([None, None, None, d, e]) = indices(words) else { return false; };
    if d.is_some_and(|i| words[i] != PAIRS[0][0]) || e.is_some_and(|i| words[i] != PAIRS[0][1]) {
        return false;
    }
    let mut films = words.iter().filter_map(|w| direct(&[*w]));
    let current = films.next();
    if films.next().is_some()
        || (!links.is_empty() && !matches!(links,[id] if current.is_some_and(|p|p.id==*id)))
    {
        return false;
    }
    true
}

impl Starter {
    pub(in crate::garage::equipment::tint) fn configured(model: u32, path: &std::path::Path) -> Result<Self, String> {
        let words = stock::packed_source(path, model)?;
        let parts: [u32; 3] = words.iter().copied().filter(|word| WORDS.contains_key(word)).collect::<Vec<_>>()
            .try_into().map_err(|_| "Choose a same-model configuration containing three pane values.")?;
        if !matches!(pane_words(&parts), Ok([Some(_), Some(_), Some(_)])) {
            return Err("Choose a configuration with one value for each pane.".into());
        }
        let group: Vec<_> = words.into_iter().filter(|word| WORDS.contains_key(word)
            || PAIRS.iter().flatten().any(|pair_word| pair_word == word)).collect();
        let imported_group = match indices(&group)? {
            [Some(_), Some(_), Some(_), Some(a), Some(b)] if PAIRS.contains(&[group[a], group[b]]) => {
                Some(group.try_into().map_err(|_| "The imported glass group is incomplete.")?)
            }
            [Some(_), Some(_), Some(_), None, None] => None,
            _ => return Err("Choose a complete linked pair or a pane-only configuration.".into()),
        };
        Ok(Self { name: "Imported configuration", parts, imported_for: Some(model), imported_group })
    }

    pub(in crate::garage::equipment::tint) fn assemble(
        self,
        words: &[u32],
        model: u32,
        links: &[u32],
    ) -> Result<Vec<u32>, String> {
        let valid = if let Some(owner) = self.imported_for {
            model == owner && accepts_start(words, links)
        } else {
            ordered_choices(words, model, links).contains(&self)
        };
        if !valid {
            return Err("This vehicle no longer matches the pane preview.".into());
        }
        let include_pair = matches!(indices(words)?, [None, None, None, None, None]);
        let group = self.imported_group.as_ref().filter(|_| include_pair)
            .map_or(self.parts.as_slice(), |group| group.as_slice());
        let mut next = words.to_vec();
        if let Some(at) = words.iter().position(|w| direct(&[*w]).is_some()) {
            next.splice(at..=at, group.iter().copied());
        } else {
            next.extend_from_slice(group);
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
