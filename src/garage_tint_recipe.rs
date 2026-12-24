//! Portable tint mixes contain only position-specific shade names. No receipt,
//! mount order, vehicle identifier, conversion or approval can be imported.
use super::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Recipe(Panes);

impl Recipe {
    fn token(at: usize, word: u32) -> Option<String> {
        if WORDS.get(&word)?.ch != at {
            return None;
        }
        Some(
            match Shade::choices().find(|shade| shade.word(at) == word)? {
                Shade::Black(level) => level.to_string(),
                Shade::Color(name) => name.to_ascii_uppercase(),
            },
        )
    }

    fn from_preview(current: Panes, staged: Panes, target: usize) -> Option<Self> {
        let mut result = [None; 3];
        for (i, slot) in result.iter_mut().enumerate() {
            if (target == 0 || target == i + 1)
                && let Some(w) = current[i]
            {
                let id = staged[i].unwrap_or(w);
                Self::token(i, id)?;
                *slot = Some(id);
            }
        }
        result.iter().any(Option::is_some).then_some(Self(result))
    }

    fn encode(self) -> String {
        let mut payload = "VT1".to_owned();
        for (i, value) in self.0.into_iter().enumerate() {
            payload.push('-');
            payload.push_str(
                &value
                    .and_then(|id| Self::token(i, id))
                    .unwrap_or_else(|| "X".into()),
            );
        }
        format!("{payload}-{:08X}", game_hash(&payload))
    }

    fn decode(s: &str) -> Result<Self, &'static str> {
        const BAD: &str = "Paste a complete VT1 shade code.";
        let s = s.trim();
        if s.len() > 40 || !s.is_ascii() {
            return Err(BAD);
        }
        let upper = s.to_ascii_uppercase();
        let mut fields = upper.split('-');
        if fields.next() != Some("VT1") {
            return Err(BAD);
        }
        let mut panes = [None; 3];
        for (i, pane) in panes.iter_mut().enumerate() {
            let token = fields.next().ok_or(BAD)?;
            if token == "X" {
                continue;
            }
            let mut matches = Shade::choices()
                .filter(|s| match s {
                    Shade::Black(level) => token == level.to_string(),
                    Shade::Color(name) => name.eq_ignore_ascii_case(token),
                })
                .map(|s| s.word(i));
            *pane = Some(matches.next().ok_or(BAD)?);
            if matches.next().is_some() {
                return Err(BAD);
            }
        }
        if panes == [None; 3] {
            return Err(BAD);
        }
        let recipe = Self(panes);
        if recipe.encode() != upper {
            return Err("The shade code has changed. Copy it again.");
        }
        Ok(recipe)
    }

    fn stage(self, current: Panes, staged: Panes, target: usize) -> Result<Panes, &'static str> {
        let mut next = staged;
        let mut requested = false;
        for (i, value) in self.0.into_iter().enumerate() {
            if let Some(word) = value
                && (target == 0 || target == i + 1)
            {
                requested = true;
                let Some(existing) = current[i] else {
                    return Err(
                        "A pane is missing here. Pick a single available pane to copy just that shade.",
                    );
                };
                if WORDS.get(&word).is_none_or(|v| v.ch != i) {
                    return Err("Wrong pane for this shade.");
                }
                next[i] = (word != existing).then_some(word);
            }
        }
        if !requested {
            return Err("No shade for this pane in the code. Choose All panes.");
        }
        if next == staged {
            return Err("These shades already match.");
        }
        Ok(next)
    }

    fn swapped(current: Panes, staged: Panes) -> Option<Panes> {
        let mut next = staged;
        for (from, to) in [(0, 1), (1, 0)] {
            let original = staged[from].or(current[from])?;
            let shade = Shade::choices().find(|s| s.word(from) == original)?;
            let word = shade.word(to);
            next[to] = (word != current[to]?).then_some(word);
        }
        (next != staged).then_some(next)
    }
}

#[derive(Default)]
pub(super) struct Shelf {
    code: String,
    error: Option<&'static str>,
    notice: Option<Result<&'static str, &'static str>>,
}

impl Shelf {
    pub(super) fn bar(
        &mut self,
        ui: &mut egui::Ui,
        current: Panes,
        staged: Panes,
        target: usize,
    ) -> Option<Panes> {
        let clipboard = egui::Id::new("vice-tint-recipe");
        let copied = ui.ctx().data(|d| d.get_temp::<Recipe>(clipboard));
        let mut next = None;
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().button_padding = vec2(6., 3.);
            let swapped = Recipe::swapped(current, staged);
            if ui.add_enabled(swapped.is_some(), egui::Button::new("Swap front / rear"))
                .on_hover_text("Exchange the two shades. The extra shade stays in place.")
                .on_disabled_hover_text("Needs two different front and rear shades.").clicked() {
                next = swapped;
                self.notice = None;
            }
            if let Some(shades) = Recipe::from_preview(current, staged, target) {
                let label = if target == 0 { "Copy shades" } else { "Copy shade" };
                if ui.button(label).on_hover_text("Copy the selected preview shades only. No profile or purchase is included.").clicked() {
                    self.error = None;
                    self.code = shades.encode();
                    ui.ctx().copy_text(self.code.clone());
                    ui.ctx().data_mut(|d| d.insert_temp(clipboard, shades));
                    self.notice = Some(Ok("Copied. Use on another car or keep the VT1 code."));
                }
            }
            if let Some(shades) = copied && ui.button("Use copied shades")
                .on_hover_text(glass_summary(shades.0)).clicked() {
                match shades.stage(current, staged, target) {
                    Ok(values) => { next = Some(values); self.notice = None; }
                    Err(e) => self.notice = Some(Err(e)),
                }
            }
        });
        if let Some(result) = self.notice {
            match result {
                Ok(s) => ui.colored_label(ICE, s),
                Err(s) => ui.colored_label(AMBER, s),
            };
        }
        next
    }

    pub(super) fn import(
        &mut self,
        ui: &mut egui::Ui,
        current: Panes,
        staged: Panes,
        target: usize,
    ) -> Option<Panes> {
        ui.horizontal_wrapped(|ui| {
            if ui
                .add(
                    egui::TextEdit::singleline(&mut self.code)
                        .char_limit(64)
                        .desired_width(227.)
                        .hint_text("Paste a VT1 shade code"),
                )
                .changed()
            {
                self.error = None;
            }
            if ui.button("Preview code").clicked() {
                match Recipe::decode(&self.code).and_then(|r| r.stage(current, staged, target)) {
                    Ok(values) => {
                        self.error = None;
                        self.notice = None;
                        return Some(values);
                    }
                    Err(e) => self.error = Some(e),
                }
            }
            if let Some(error) = self.error {
                ui.colored_label(AMBER, error);
            }
            None
        })
        .inner
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tint_recipe_all_channels_and_combinations() {
        let mut count = 0;
        for a in Shade::choices() {
            for b in Shade::choices() {
                for c in Shade::choices() {
                    let panes = [Some(a.word(0)), Some(b.word(1)), Some(c.word(2))];
                    let recipe = Recipe::from_preview(panes, [None; 3], 0).unwrap();
                    let code = recipe.encode();
                    assert_eq!(Recipe::decode(&code.to_lowercase()), Ok(recipe));
                    assert_eq!(recipe.0, panes);
                    count += 1;
                }
            }
        }
        assert_eq!(count, 8000);
        let base = [
            Some(Shade::Black(10).word(0)),
            Some(Shade::Color("Blue").word(1)),
            Some(Shade::Black(5).word(2)),
        ];
        let third = Some(Shade::Color("Cyan").word(2));
        let staged = [None, None, third];
        let swapped = Recipe::swapped(base, staged).unwrap();
        assert_eq!(
            swapped,
            [
                Some(Shade::Color("Blue").word(0)),
                Some(Shade::Black(10).word(1)),
                third
            ]
        );
        assert_eq!(Recipe::swapped(base, swapped), Some(staged));
        let rear = Recipe::from_preview(base, swapped, 2).unwrap();
        assert!(rear.encode().starts_with("VT1-X-10-X-"));
        assert_eq!(
            rear.stage(base, staged, 0).unwrap(),
            [None, swapped[1], third]
        );
        assert!(rear.stage(base, staged, 1).is_err());
        let missing = [base[0], None, base[2]];
        assert!(Recipe::swapped(missing, staged).is_none());
        let all = Recipe::from_preview(base, swapped, 0).unwrap();
        assert!(all.stage(missing, staged, 0).is_err());
        assert_eq!(
            all.stage(missing, staged, 1).unwrap(),
            [swapped[0], None, third]
        );
        assert!(Recipe::decode(&rear.encode().replace("-10-", "-30-")).is_err());
        for payload in [
            "VT1-X-X-X",
            "VT1-1-X-X",
            "VT1-29-BLUE-X",
            "VT1-10-BLUE-X-X",
            "VT1-10-GRAY-X",
        ] {
            assert!(Recipe::decode(&format!("{payload}-{:08X}", game_hash(payload))).is_err());
        }
    }

    #[cfg(feature = "private-comparison-tests")]
    #[test]
    fn tint_recipe_export_preserves_sibling_inventory_and_undo() {
        use crate::session::{Draft, Source};
        use std::io::{Cursor, Write};
        let (_, save, guid) = stock::glass_examples(|m, w| {
            m == game_hash("italirsx") && pane_words(w).is_ok_and(|p| p.iter().all(Option::is_some))
        })
        .next()
        .unwrap();
        let original = save.bytes();
        let mut fixture = zip::ZipArchive::new(Cursor::new(include_bytes!(
            "../fixtures/two-slot-outfits.zip"
        )))
        .unwrap();
        let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
        for i in 0..fixture.len() {
            let entry = fixture.by_index(i).unwrap();
            if entry.name() == "slots/SARC0000/SARC0000" {
                zip.start_file(entry.name(), zip::write::SimpleFileOptions::default())
                    .unwrap();
                zip.write_all(&original).unwrap();
            } else {
                zip.raw_copy_file(entry).unwrap();
            }
        }
        let source = Source::sample("Shade mix", &zip.finish().unwrap().into_inner()).unwrap();
        assert_eq!(source.package.slots.len(), 2);
        let slot = (0..2)
            .find(|&i| source.package.read_slot(i).unwrap() == original)
            .unwrap();
        let other = source.package.read_slot(1 - slot).unwrap();
        let mut draft = Draft::load(&source, slot).unwrap();
        let before = snapshot(&draft.save).unwrap();
        let view = before.car(guid).unwrap();
        let current = pane_words(&view.words).unwrap();
        let payload = "VT1-20-CYAN-X";
        let mix = Recipe::decode(&format!("{payload}-{:08X}", game_hash(payload))).unwrap();
        let request =
            Request::preview(view, mix.stage(current, [None; 3], 0).unwrap(), false).unwrap();
        request.apply(&mut draft.save, view).unwrap();
        draft.changed();
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join("edited.zip");
        draft.export(&source, path.clone()).unwrap();
        let reopened = Source::open(&path).unwrap();
        assert!(reopened.package.read_slot(1 - slot).unwrap() == other);
        let result = Draft::load(&reopened, slot).unwrap();
        let after = snapshot(&result.save).unwrap();
        let edited = after.car(guid).unwrap();
        let mut expected = view.words.clone();
        let sites = indices(&expected).unwrap();
        expected[sites[0].unwrap()] = game_hash("cmn_window_tint2_black_20");
        expected[sites[1].unwrap()] = game_hash("cmn_window_tint3_cyan_50");
        assert_eq!(edited.words, expected);
        assert!(result.save.section_bytes(INV) == save.section_bytes(INV));
        draft.undo().unwrap();
        assert!(draft.save.bytes() == original);
        assert!(source.package.read_slot(slot).unwrap() == original);
    }
}
