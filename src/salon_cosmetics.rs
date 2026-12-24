//! Cosmetic IDs and body fit come from the native wardrobe. See CREDITS.md for menu labels.
//! Same-ID worn kits for fingernails and grillz were checked on a test save.
use super::{
    APPEARANCE, BASE, BASE_LOOK, Body, KIT, KITS, PLAYERS, RECORDS, STATE, Save, barber, hash,
};
use crate::wardrobe::item_unlock;
use eframe::egui;
use serde_json::{Value, json};
use std::sync::LazyLock;

const STORY_LOOKS: [u32; 4] = [BASE_LOOK, 0x2750d0b2, 0x13cbed55, 0xa714bf1a];
// Jason’s equipped Gold Panels full set uses this state in all three saved looks.
const JASON_GRILL_STATE: u32 = 0x6bf800f3;
const JASON_FULL_GRILL_SETS: [u32; 4] = [0x052bb0d0, 0x27daf62e, 0x3fc7a60f, 0xad01c06a];

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Kind {
    #[default]
    Fingernails,
    Grillz,
    Makeup,
    Toenails,
}

impl Kind {
    const ALL: [Self; 4] = [
        Self::Fingernails,
        Self::Grillz,
        Self::Makeup,
        Self::Toenails,
    ];
    fn label(self) -> &'static str {
        match self {
            Self::Fingernails => "Fingernails",
            Self::Grillz => "Grillz",
            Self::Makeup => "Makeup",
            Self::Toenails => "Toenails",
        }
    }

    fn slot(self) -> u32 {
        match self {
            Self::Fingernails => 0x908ce235,
            Self::Grillz => 0x6c67c3c3,
            Self::Makeup => 0xd1845892,
            Self::Toenails => 0x6d815602,
        }
    }

    fn has_verified_kit(self) -> bool {
        matches!(self, Self::Fingernails | Self::Grillz)
    }
}

struct Choice {
    id: u32,
    kind: Kind,
    body: Body,
    label: &'static str,
}

static CHOICES: LazyLock<Vec<Choice>> = LazyLock::new(|| {
    let mut options: Vec<_> = include_str!("../assets/studio-salon.tsv")
        .lines()
        .filter(|line| !line.starts_with('#'))
        .map(|line| {
            let mut fields = line.splitn(4, '\t');
            let id = u32::from_str_radix(fields.next().unwrap(), 16).unwrap();
            let kind = match fields.next().unwrap() {
                "nail_polish" => Kind::Fingernails,
                "grillz" => Kind::Grillz,
                "makeup" => Kind::Makeup,
                "toenail_polish" => Kind::Toenails,
                _ => unreachable!("unexpected salon category"),
            };
            let body = match fields.next().unwrap() {
                "L" => Body::Lucia,
                "J" => Body::Jason,
                _ => unreachable!("unexpected salon character"),
            };
            Choice {
                id,
                kind,
                body,
                label: fields.next().unwrap(),
            }
        })
        .collect();
    options.sort_unstable_by_key(|choice| (choice.label, choice.id));
    options
});

fn allowed(body: Body, kind: Kind, id: u32) -> Option<&'static Choice> {
    CHOICES
        .iter()
        .find(|choice| choice.id == id && choice.body == body && choice.kind == kind)
}

fn worn_edits(
    save: &Save,
    body: Body,
    kind: Kind,
    previous: u32,
    choice: u32,
) -> Result<Vec<(String, Value)>, String> {
    let document = save.section_json(APPEARANCE)?;
    let players = document
        .pointer(PLAYERS)
        .and_then(Value::as_array)
        .ok_or("Missing character appearance.")?;
    let mut players = players
        .iter()
        .enumerate()
        .filter(|(_, player)| hash(&player["$key"]) == Some(body.player()));
    let (index, player) = players.next().ok_or("Missing character appearance.")?;
    if players.next().is_some() {
        return Err("Ambiguous character appearance.".into());
    }
    let rows = player[RECORDS].as_array().ok_or("Missing story looks.")?;
    let mut edits = Vec::new();
    let mut verified_base = false;
    for (i, row) in rows.iter().enumerate() {
        let Some(key) = hash(&row["$key"]).filter(|id| STORY_LOOKS.contains(id)) else {
            continue;
        };
        let kits = row[KITS]
            .as_array()
            .ok_or("Missing cosmetics in the story look.")?;
        let mut matches = kits.iter().enumerate().filter_map(|(at, entry)| {
            let id = hash(&entry[KIT]["$data"])?;
            allowed(body, kind, id).map(|_| (at, id, entry))
        });
        let Some((at, id, entry)) = matches.next() else {
            continue;
        };
        if matches.next().is_some() {
            return Err("A story look contains multiple cosmetics in this category.".into());
        }
        if id != previous && key != BASE_LOOK {
            continue;
        }
        let state = hash(&entry[STATE]["$data"]);
        let supported_state = state == Some(BASE)
            || (state == Some(JASON_GRILL_STATE)
                && body == Body::Jason
                && kind == Kind::Grillz
                && JASON_FULL_GRILL_SETS.contains(&previous)
                && JASON_FULL_GRILL_SETS.contains(&choice));
        if id != previous || !supported_state {
            return Err(
                "A story look and the wardrobe disagree about the equipped cosmetic.".into(),
            );
        }
        if !kind.has_verified_kit() {
            return Err("The worn cosmetic mapping needs a matching game-written example.".into());
        }
        if key == BASE_LOOK {
            if verified_base {
                return Err("Multiple base looks identify this cosmetic.".into());
            }
            verified_base = true;
        }
        edits.push((
            format!("{PLAYERS}/{index}/{RECORDS}/{i}/{KITS}/{at}/{KIT}/$data"),
            json!(format!("0x{choice:08x}")),
        ));
    }
    if kind.has_verified_kit() && !verified_base {
        return Err("This save has no matching worn cosmetic in the base look.".into());
    }
    Ok(edits)
}

fn replace(save: &mut Save, body: Body, kind: Kind, choice: u32) -> Result<usize, String> {
    allowed(body, kind, choice).ok_or("Choose a cosmetic for this character and category.")?;
    let previous = barber::current_item(save, body, kind.slot())?
        .filter(|&id| allowed(body, kind, id).is_some())
        .ok_or("This save has no identified selection at that salon slot.")?;
    if previous == choice {
        return Err("This choice is already saved.".into());
    }
    let edits = worn_edits(save, body, kind, previous, choice)?;
    let mut staged = save.clone();
    if !edits.is_empty() {
        staged.patch_section(
            APPEARANCE,
            &edits
                .iter()
                .map(|(path, value)| (path.as_str(), value.clone()))
                .collect::<Vec<_>>(),
        )?;
        let after = staged.section_json(APPEARANCE)?;
        if edits
            .iter()
            .any(|(path, value)| after.pointer(path) != Some(value))
        {
            return Err("The cosmetic change failed appearance read-back.".into());
        }
    }
    if !barber::update_item(&mut staged, body, kind.slot(), choice)? {
        return Err("The cosmetic change failed wardrobe read-back.".into());
    }
    *save = staged;
    Ok(edits.len())
}

fn unlock(save: &mut Save, body: Body, kind: Kind, id: u32) -> Result<(), String> {
    allowed(body, kind, id).ok_or("Choose a cosmetic for this character and category.")?;
    let (section, path, _) = item_unlock(save, id)?
        .filter(|(_, _, state)| *state == 0)
        .ok_or("The save has no locked salon entry for this choice.")?;
    let mut staged = save.clone();
    staged.patch_section(section, &[(&path, json!(15))])?;
    if item_unlock(&staged, id)? != Some((section, path, 15)) {
        return Err("The salon unlock failed read-back.".into());
    }
    *save = staged;
    Ok(())
}

type SavedSelection = Option<(u64, Body, Kind, Result<Option<u32>, String>)>;
type UnlockSelection = Option<(u64, u32, Result<bool, String>)>;

#[derive(Default)]
pub(super) struct Panel {
    kind: Kind,
    query: String,
    choice: Option<u32>,
    current: SavedSelection,
    locked: UnlockSelection,
    notice: String,
}

impl Panel {
    pub(super) fn show(&mut self, ui: &mut egui::Ui, save: &mut Save, body: Body) -> bool {
        if body == Body::Jason {
            self.kind = Kind::Grillz;
        } else {
            ui.horizontal_wrapped(|ui| {
                for kind in Kind::ALL {
                    if crate::studio_ui::pill(ui, self.kind == kind, kind.label(), "").clicked() {
                        self.kind = kind;
                    }
                }
            });
        }
        let kind = self.kind;
        let context = (save.revision(), body, kind);
        if self.current.as_ref().map(|(r, b, k, _)| (*r, *b, *k)) != Some(context) {
            self.current = Some((
                context.0,
                body,
                kind,
                barber::current_item(save, body, kind.slot()),
            ));
            if self
                .choice
                .is_some_and(|id| allowed(body, kind, id).is_none())
            {
                self.choice = None;
                self.notice.clear();
            }
        }
        let current = self.current.as_ref().unwrap().3.as_ref();
        match current {
            Ok(Some(id)) => {
                let label =
                    allowed(body, kind, *id).map_or("Unidentified style", |choice| choice.label);
                ui.label(format!("Saved wardrobe selection · {label} · {id:08X}"));
            }
            Ok(None) => {
                ui.weak("This save has no wardrobe selection at this salon slot.");
            }
            Err(problem) => {
                ui.colored_label(ui.visuals().error_fg_color, problem);
            }
        }
        crate::studio_ui::search_field(ui, &mut self.query, "Search cosmetic name or ID", 330.);
        let query = self.query.trim().to_lowercase();
        let shown: Vec<_> = CHOICES
            .iter()
            .filter(|choice| choice.kind == kind && choice.body == body)
            .filter(|choice| {
                choice.label.to_lowercase().contains(&query)
                    || format!("{:08x}", choice.id).contains(&query)
            })
            .collect();
        if shown.is_empty() {
            crate::studio_ui::empty(ui, crate::studio_ui::Icon::Search, "Nothing found", "Try another name.");
        }
        let saved = current.ok().and_then(|id| *id);
        let room = (ui.available_height() - 130.).clamp(120., 470.);
        crate::studio_ui::tile_grid(ui, ("salon choices", kind.slot()), shown.len(), 206., crate::studio_ui::CHOICE_HEIGHT, room, |ui, i, width| {
            let choice = shown[i];
            let mark = if saved == Some(choice.id) { "Saved" } else { "" };
            if crate::studio_ui::choice_tile(ui, width, choice.label, &format!("{:08X}", choice.id), mark, self.choice == Some(choice.id)).clicked() {
                self.choice = Some(choice.id);
            }
        });
        let mut changed = false;
        if let Some(id) = self.choice {
            if self.locked.as_ref().map(|(r, i, _)| (*r, *i)) != Some((context.0, id)) {
                self.locked = Some((
                    context.0,
                    id,
                    item_unlock(save, id)
                        .map(|entry| entry.is_some_and(|(_, _, state)| state == 0)),
                ));
            }
            let can_replace = current
                .ok()
                .and_then(|entry| *entry)
                .is_some_and(|previous| previous != id && allowed(body, kind, previous).is_some());
            let label = if kind.has_verified_kit() {
                "Apply to story appearance"
            } else {
                "Replace stored wardrobe selection"
            };
            ui.horizontal_wrapped(|ui| {
                if ui
                    .add_enabled(can_replace, crate::studio_ui::primary(label))
                    .clicked()
                {
                    match replace(save, body, kind, id) {
                        Ok(0) => {
                            self.notice = "Wardrobe selection updated.".into();
                            changed = true;
                        }
                        Ok(count) => {
                            self.notice = format!("Wardrobe and {count} story looks updated.");
                            changed = true;
                        }
                        Err(problem) => self.notice = problem,
                    }
                }
                if ui
                    .add_enabled(
                        matches!(&self.locked, Some((_, _, Ok(true)))),
                        egui::Button::new("Enable salon option"),
                    )
                    .clicked()
                {
                    match unlock(save, body, kind, id) {
                        Ok(()) => {
                            self.notice = "Saved salon unlock updated.".into();
                            changed = true;
                        }
                        Err(problem) => self.notice = problem,
                    }
                }
            });
        }
        if kind.has_verified_kit() {
            ui.weak("Replaces an existing matched cosmetic in your wardrobe and story looks.");
        } else {
            ui.weak("Changes the stored salon selection. Visible application needs a game-written reference.");
        }
        if !self.notice.is_empty() {
            ui.label(&self.notice);
        }
        changed
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn studio_menu_keeps_unique_owners_and_labels() {
        let mut ids = std::collections::HashSet::new();
        for choice in super::CHOICES.iter() {
            assert!(ids.insert(choice.id) && !choice.label.is_empty());
        }
        assert_eq!(ids.len(), 195);
        assert_eq!(super::allowed(super::Body::Lucia, super::Kind::Fingernails, 0x97332679).map(|choice| choice.label),
                   Some("Cherries & Leopard Print"));
    }

    use super::*;

    #[test]
    fn salon_choices_have_unique_character_slots() {
        let ids: std::collections::BTreeSet<_> = CHOICES.iter().map(|choice| choice.id).collect();
        assert_eq!(CHOICES.len(), 195);
        assert_eq!(ids.len(), CHOICES.len());
        assert_eq!(
            allowed(Body::Lucia, Kind::Fingernails, 0x8ffbf352)
                .unwrap()
                .label,
            "Glossy Red Stars"
        );
        assert!(allowed(Body::Jason, Kind::Fingernails, 0x8ffbf352).is_none());
    }


}
