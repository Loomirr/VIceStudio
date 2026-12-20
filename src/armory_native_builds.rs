use super::*;

struct Build {
    preset: u32,
    recipe: Recipe,
}

fn roots() -> &'static [Recipe] {
    static ROOTS: OnceLock<Vec<Recipe>> = OnceLock::new();
    ROOTS.get_or_init(|| native_create_models().iter().filter_map(|&id| {
        let Some(assembly::Position::Root(item,slot)) = assembly::positions(id,"stock").ok()?.first() else { return None; };
        let tree = vec![(-1,*item,*slot,1,true)];
        Some(Recipe {id, name:recipe_policy::title(id)?, tree})
    }).collect())
}

fn alternatives(id: u32) -> &'static [Build] {
    static CACHE: OnceLock<std::collections::HashMap<u32, Vec<Build>>> = OnceLock::new();
    CACHE
        .get_or_init(|| {
            let mut all = std::collections::HashMap::new();
            let profiles = recipe_policy::profiles();
            for base in roots() {
                let Some(profile) = profiles.get(&base.id) else {
                    continue;
                };
                let Some(root) = base.tree.first() else {
                    continue;
                };
                let mut ids: Vec<_> = profile.by_id.keys().copied().collect();
                ids.sort_unstable_by_key(|&p| (p != profile.first, p));
                let mut seen = std::collections::HashSet::from([base.tree.clone()]);
                let mut choices = vec![];
                for preset in ids {
                    let Ok(recipe) = recipe_policy::from_preset(base, preset) else {
                        continue;
                    };
                    if recipe.tree.first() != Some(root)
                        || recipe.tree.len() < 2
                        || !seen.insert(recipe.tree.clone())
                    {
                        continue;
                    }
                    choices.push(Build { preset, recipe });
                }
                if !choices.is_empty() {
                    all.insert(base.id, choices);
                }
            }
            all
        })
        .get(&id)
        .map(Vec::as_slice)
        .unwrap_or_default()
}

fn describe(build: &Recipe, base: &Recipe) -> String {
    let mut changes = Vec::new();
    for row in build.tree.iter().skip(1).filter(|r| !base.tree.contains(r)) {
        let name = independent_picker_caption(row.1)
            .or_else(|| generated_caption(row.1, row.2, 0))
            .map(str::to_owned)
            .unwrap_or_else(|| {
                format!(
                    "{} {:08X}",
                    loadout::independent_slot_captions()
                        .get(&row.2)
                        .map(String::as_str)
                        .unwrap_or("Part"),
                    row.1
                )
            });
        changes.push(name);
    }
    for row in base
        .tree
        .iter()
        .skip(1)
        .filter(|r| !build.tree.iter().any(|b| b.2 == r.2))
    {
        let name = loadout::independent_slot_captions()
            .get(&row.2)
            .cloned()
            .unwrap_or_else(|| format!("{:08X}", row.2));
        changes.push(format!("No {name}"));
    }
    if changes.is_empty() {
        return "Same parts in the game's preset order".into();
    }
    changes.join(" · ")
}

pub(super) fn choose(ui: &mut egui::Ui, id: u32, pending: bool) -> Option<Action> {
    let choices = alternatives(id);
    if choices.is_empty() {
        return None;
    }
    let base = roots().iter().find(|r| r.id == id)?;
    ui.separator();
    ui.strong(format!("Other game builds ({})", choices.len()));
    ui.weak("Each preset adds one weapon with the listed parts.");
    let mut action = None;
    crate::studio_ui::vice_scroll(
        ui,
        egui::ScrollArea::vertical()
            .id_salt(("create-builds", id))
            .max_height(216.),
        |ui| {
            ui.set_min_width(ui.available_width());
            for (i, b) in choices.iter().enumerate() {
                ui.horizontal_wrapped(|ui| {
                    if ui
                        .add_enabled(!pending, egui::Button::new(format!("Add build {}", i + 1)))
                        .on_hover_text(format!("Game preset {:08X}", b.preset))
                        .clicked()
                    {
                        action = Some(Action::CreatePreset(id, b.preset));
                    }
                    ui.label(format!("{} parts", b.recipe.tree.len() - 1));
                });
                ui.add(egui::Label::new(describe(&b.recipe, base)).wrap());
                ui.separator();
            }
        },
    );
    action
}
pub(super) fn resolve(id: u32, preset: u32) -> Result<&'static Recipe, String> {
    alternatives(id)
        .iter()
        .find(|b| b.preset == preset)
        .map(|b| &b.recipe)
        .ok_or_else(|| "This build does not belong to the selected weapon.".into())
}
#[cfg(test)]
mod checks {
    use super::*;

    #[test]
    fn catalogue_is_exact_and_scoped() {
        let mut groups = 0;
        let mut total = 0;
        let mut actual = std::collections::BTreeMap::new();
        for base in roots() {
            let items = alternatives(base.id);
            if items.is_empty() {
                continue;
            }
            groups += 1;
            total += items.len();
            let mut summaries = vec![];
            for b in items {
                assert_ne!(b.recipe.tree, base.tree);
                assert_eq!(base.tree[0], b.recipe.tree[0]);
                assert!(!describe(&b.recipe, base).is_empty());
                summaries.push((
                    b.preset,
                    b.recipe
                        .tree
                        .iter()
                        .skip(1)
                        .map(|r| r.1)
                        .collect::<Vec<_>>(),
                ));
            }
            actual.insert(base.id, summaries);
        }
        if let Ok(path) = std::env::var("VICE_TEST_RECEIPT") {
            std::fs::File::create_new(path)
                .map(|f| serde_json::to_writer(f, &actual).unwrap())
                .unwrap();
        }
        eprintln!("native choices {groups} models, {total} builds");
        assert_eq!((groups, total), (44, 289));
    }

    #[test]
    fn native_builds_reject_unavailable_actions() {
        let original = tests::discovered_sample();
        let mut save = original.clone();
        for base in roots() {
            assert!(apply(&mut save, 0, Action::CreatePreset(base.id, 0)).is_err());
            assert_eq!(save.bytes(), original.bytes());
            if let Some(b) = alternatives(base.id).first() {
                let add = Action::CreatePreset(base.id, b.preset);
                assert!(apply(&mut save, 2, add).is_err());
                assert_eq!(save.bytes(), original.bytes());
            }
        }
    }

    fn exercise(owner: usize) {
        let original = tests::discovered_sample();
        let before = original.section_json(INV).unwrap();
        let other = format!("{PLAYERS}/{}", 1 - owner);
        for base in roots() {
            for b in alternatives(base.id) {
                let mut edited = original.clone();
                let action = Action::CreatePreset(base.id, b.preset).confirmed(owner);
                apply(&mut edited, owner, action)
                    .unwrap_or_else(|e| panic!("{} {} {e}", base.name, b.preset));
                let mut reopened = Save::load(&edited.bytes()).unwrap();
                let data = reopened.section_json(INV).unwrap();
                assert_eq!(data.pointer(&other), before.pointer(&other));
                let view = Armory::read(&data, owner).unwrap();
                let w = view
                    .instances
                    .as_ref()
                    .unwrap()
                    .iter()
                    .find(|w| w.id == base.id)
                    .unwrap();
                let player = data.pointer(&format!("{PLAYERS}/{}", view.player)).unwrap();
                let rows = rows(player, 0)
                    .unwrap()
                    .into_iter()
                    .filter(|row| w.components.iter().any(|c| c.guid == row.guid))
                    .collect::<Vec<_>>();
                assert_eq!(rows.len(), b.recipe.tree.len());
                for (row, &(parent, item, slot, qty, on)) in rows.iter().zip(&b.recipe.tree) {
                    let link = if parent < 0 {
                        w.guid
                    } else {
                        rows[parent as usize].guid
                    };
                    assert_eq!(
                        (row.parent, row.item, row.slot, row.quantity, row.equipped),
                        (link, item, slot, u64::from(qty), on)
                    );
                }
                for (id, body) in original.section_bodies().filter(|(id, _)| *id != INV) {
                    assert_eq!(reopened.section_bytes(id).unwrap(), body);
                }
                let bytes = reopened.bytes();
                assert!(apply(&mut reopened, owner, action).is_err());
                assert_eq!(reopened.bytes(), bytes);
            }
        }
    }
    #[test]
    fn lucia() {
        exercise(0)
    }
    #[test]
    fn jason() {
        exercise(1)
    }
}
