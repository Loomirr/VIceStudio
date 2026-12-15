//! Field-key navigation. No value matching, value copies, or write decisions.
use super::{Value, child, egui, label};

#[derive(Default)]
pub(super) struct Finder {
    query: String,
    hits: Vec<Hit>,
    selected: Option<usize>,
    searched: bool,
}

struct Hit {
    parent: String,
    key: String,
    page: usize,
}

fn normalized(text: &str) -> String {
    text.chars()
        .filter(|c| !c.is_whitespace() && *c != '_')
        .map(|c| c.to_ascii_lowercase())
        .collect()
}

fn matches(doc: &Value, text: &str) -> Vec<Hit> {
    let mut out = Vec::new();
    let text = normalized(text);
    let needle = text
        .strip_prefix("$0x")
        .or_else(|| text.strip_prefix("0x"))
        .unwrap_or(&text);
    if !needle.is_empty() {
        visit(doc, "", needle, &mut out);
    }
    out
}

fn visit(doc: &Value, path: &str, needle: &str, hits: &mut Vec<Hit>) {
    match doc {
        Value::Object(map) => {
            for (pos, (key, value)) in map.iter().enumerate() {
                if let Some(raw) = key.strip_prefix("$0x")
                    && (raw.to_ascii_lowercase().contains(needle)
                        || normalized(label(key)).contains(needle))
                {
                    hits.push(Hit {
                        parent: path.to_owned(),
                        key: key.clone(),
                        page: pos / 40 * 40,
                    });
                }
                if value.is_array() || value.is_object() {
                    visit(value, &child(path, key), needle, hits);
                }
            }
        }
        Value::Array(items) => {
            for (index, value) in items.iter().enumerate() {
                if value.is_array() || value.is_object() {
                    visit(value, &child(path, &index.to_string()), needle, hits);
                }
            }
        }
        _ => {}
    }
}

impl Finder {
    pub(super) fn reset(&mut self) {
        self.hits.clear();
        self.selected = None;
        self.searched = false;
    }

    pub(super) fn show(
        &mut self,
        ui: &mut egui::Ui,
        doc: &Value,
        path: &mut String,
        offset: &mut usize,
    ) -> bool {
        let mut reveal = false;
        ui.horizontal_wrapped(|ui| {
            let field = ui.add(
                egui::TextEdit::singleline(&mut self.query)
                    .desired_width(214.)
                    .hint_text("Field name or ID in this section"),
            );
            if field.changed() {
                self.reset();
            }
            let enter = field.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
            if (ui
                .add_enabled(
                    !self.query.trim().is_empty(),
                    egui::Button::new("Find field"),
                )
                .clicked()
                || enter)
                && !self.query.trim().is_empty()
            {
                self.hits = matches(doc, &self.query);
                self.selected = (!self.hits.is_empty()).then_some(0);
                self.searched = true;
                reveal = true;
            }
            let count = self.hits.len();
            if let Some(n) = self.selected {
                if ui
                    .add_enabled(count > 1, egui::Button::new("Earlier"))
                    .clicked()
                {
                    self.selected = Some((n + count - 1) % count);
                    reveal = true;
                }
                ui.label(format!("{} / {count}", self.selected.unwrap() + 1));
                if ui
                    .add_enabled(count > 1, egui::Button::new("Later"))
                    .clicked()
                {
                    self.selected = Some((n + 1) % count);
                    reveal = true;
                }
            } else if self.searched {
                ui.weak("No matching fields here");
            }
            if !self.query.is_empty() && ui.button("Clear").clicked() {
                self.query.clear();
                self.reset();
            }
        });
        if reveal && let Some(i) = self.selected {
            let hit = &self.hits[i];
            path.clone_from(&hit.parent);
            *offset = hit.page;
            return true;
        }
        false
    }

    pub(super) fn selected(&self, path: &str, key: &str) -> bool {
        self.selected
            .is_some_and(|i| self.hits[i].parent == path && self.hits[i].key == key)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn searches_nested_identifiers_without_scanning_values() {
        let doc =
            json!({"a/b~": [{"$0xce95106e":0},{"$0xce95106e":1},{"$0x12345678":"WardrobeName"}]});
        let before = doc.clone();
        let results = matches(&doc, "wardrobe name");
        assert_eq!(results.len(), 2);
        assert_eq!(results[1].parent, "/a~1b~0/1");
        assert_eq!(matches(&doc, "$0xCE95106E").len(), 2);
        assert_eq!(matches(&doc, "0x12345678").len(), 1);
        assert!(matches(&doc, " ").is_empty());
        assert_eq!(before, doc);
    }
    #[test]
    fn hit_opens_the_correct_page_in_an_object() {
        let doc = Value::Object(
            (0..97)
                .map(|n| (format!("$0x{n:08x}"), Value::Null))
                .collect(),
        );
        let hits = matches(&doc, "00000060");
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].page, 80);
        assert_eq!(hits[0].parent, "");
    }
}
