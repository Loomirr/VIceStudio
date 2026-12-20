use super::*;
use std::collections::{HashMap, HashSet};
type Menu = HashMap<String, Vec<Position>>;
#[derive(Deserialize)]
#[serde(untagged)]
pub(super) enum Position {
    Root(u32, u32),
    Child(u32, Vec<u32>),
}
type Tree = Vec<(i32, u32, u32, u32, bool)>;
fn resolve(
    model: u32,
    kind: &str,
    omit: &[usize],
    mounts: &[(usize, usize)],
) -> Result<Tree, &'static str> {
    let build = positions(model, kind)?;
    if build.is_empty() {
        if kind != "weapon only" || !omit.is_empty() || !mounts.is_empty() {
            return Err("Unexpected parts on a bare weapon");
        }
        return Ok(Vec::new());
    }
    let Position::Root(root, slot) = build[0] else {
        return Err("Missing base kit");
    };
    let mut tree = vec![(-1, root, slot, 1, true)];
    let mut omit_set: HashSet<_> = omit.iter().copied().collect();
    let mut selected: HashMap<_, _> = mounts.iter().copied().collect();
    if selected.len() != mounts.len() || omit_set.len() != omit.len() {
        return Err("Repeated selection");
    }
    let mut items = HashSet::from([root]);
    let mut slots = HashSet::from([slot]);
    for (i, part) in build.iter().skip(1).enumerate() {
        let Position::Child(item, places) = part else {
            return Err("Unexpected kit");
        };
        if omit_set.remove(&i) {
            continue;
        }
        let pos = match places.as_slice() {
            [one] => *one,
            _ => *selected
                .remove(&i)
                .and_then(|j| places.get(j))
                .ok_or("Select a mount")?,
        };
        if *item == 0 || pos == 0 || !items.insert(*item) || !slots.insert(pos) {
            return Err("Invalid part or slot");
        }
        tree.push((0, *item, pos, 1, true));
    }
    if !selected.is_empty() || !omit_set.is_empty() || (build.len() > 1 && tree.len() == 1) {
        return Err("Stale or empty selection");
    }
    Ok(tree)
}

fn menus() -> &'static HashMap<u32, Menu> {
    static DATA: OnceLock<HashMap<u32, Menu>> = OnceLock::new();
    DATA.get_or_init(|| {
        serde_json::from_str(include_str!("../assets/native-assemblies.json"))
            .expect("native weapon menu")
    })
}

pub(super) fn kinds(id: u32) -> Vec<&'static str> {
    let mut kinds: Vec<_> = menus()
        .get(&id)
        .into_iter()
        .flat_map(|menu| menu.keys().map(String::as_str))
        .collect();
    kinds.sort_unstable();
    kinds
}

pub(super) fn chosen(
    id: u32,
    index: u8,
    mask: u64,
    choices: [u8; 16],
) -> Result<Recipe, &'static str> {
    let kind = *kinds(id).get(index as usize).ok_or("Choose a build.")?;
    let rows = positions(id, kind)?;
    let count = rows.len().saturating_sub(1);
    if count > choices.len() || mask >> count != 0 || choices[count..].iter().any(|&c| c != 0) {
        return Err("Review the parts for this build.");
    }
    let mut omitted = Vec::new();
    let mut selected = Vec::new();
    for (i, row) in rows.iter().skip(1).enumerate() {
        let Position::Child(_, slots) = row else {
            return Err("Invalid part.");
        };
        let skip = mask & (1 << i) != 0;
        if skip {
            omitted.push(i);
        }
        if !skip && slots.len() > 1 {
            let choice = choices[i].checked_sub(1).ok_or("Select a mount.")?;
            selected.push((i, choice as usize));
        } else if choices[i] != 0 {
            return Err("Review the selected mounts.");
        }
    }
    let tree = resolve(id, kind, &omitted, &selected)?;
    let name = recipe_policy::title(id).ok_or("Missing weapon name.")?;
    Ok(Recipe {
        id,
        name,
        tree,
    })
}

pub(super) fn positions(model: u32, kind: &str) -> Result<&'static [Position], &'static str> {
    menus()
        .get(&model)
        .and_then(|m| m.get(kind))
        .map(Vec::as_slice)
        .ok_or("Unsupported weapon build")
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn armory_native_menu_guards() {
        for &model in native_create_models() {
            assert!(resolve(model, "unknown", &[], &[]).is_err());
            assert!(resolve(model, "stock", &[usize::MAX], &[]).is_err());
            assert!(resolve(model, "stock", &[], &[(usize::MAX, 0)]).is_err());
            if !kinds(model).contains(&"weapon only") {
                assert!(resolve(model, "weapon only", &[], &[]).is_err());
            }
        }
    }
}
