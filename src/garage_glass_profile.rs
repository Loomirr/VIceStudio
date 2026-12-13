//! Select the same starting glass for the preview, the plan and the final write.
use super::*;

pub(super) fn starting_parts(
    car: &Vehicle,
    starter: Option<film::Starter>,
) -> Result<Option<Vec<u32>>, String> {
    let model = car.model.ok_or(LAYOUT)?;
    let links = car.appearance.get(shop::TINT).ok_or(LAYOUT)?;
    if let Some(source) = starter {
        return source.assemble(&car.words, model, links).map(Some);
    }
    if film::direct(&car.words).is_some() {
        return expanded_mix_base(&car.words, model, links).map(|(parts, _)| Some(parts));
    }
    if pane_words(&car.words)? == [None; 3] {
        return Ok(Some(manufacturer::missing_glass(car).ok_or(LAYOUT)?.0));
    }
    Ok(None)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Profile {
    Present(Pair),
    // Use a recorded ordering only. Do not import any neighboring parts.
    Add {
        example: &'static str,
        reversed: bool,
    },
}

impl Profile {
    pub(super) fn read(parts: &[u32], model: u32) -> Option<Self> {
        // The middle member of the adjacent series has never been observed.
        // Treat it as a conflict if a future record contains it.
        if parts.contains(&0x59ac1fd7) {
            return None;
        }
        if let Some(p) = Pair::read(parts) {
            return Some(Self::Present(p));
        }
        if film::direct(parts).is_some()
            || group_sites(parts).ok()?.len() != 3
            || has_singleton(parts)
            || parts.iter().any(|w| RELATED.contains(w))
            || parts.len() > 65533
        {
            return None;
        }
        static EXAMPLES: LazyLock<HashMap<u32, Option<Profile>>> = LazyLock::new(|| {
            let mut map = HashMap::new();
            for (model, example, words) in stock::glass_sources() {
                if Pair::read(words).is_none() {
                    continue;
                }
                let Ok([_, _, _, Some(a), Some(b)]) = indices(words) else {
                    continue;
                };
                let order = a > b;
                map.entry(model)
                    .and_modify(|prior: &mut Option<Profile>| {
                        if !matches!(prior,Some(Profile::Add{reversed,..}) if *reversed==order) {
                            *prior = None;
                        }
                    })
                    .or_insert(Some(Profile::Add {
                        example,
                        reversed: order,
                    }));
            }
            map
        });
        EXAMPLES.get(&model).copied().flatten()
    }

    pub(super) fn current(self) -> Option<Pair> {
        match self {
            Self::Present(p) => Some(p),
            Self::Add { .. } => None,
        }
    }

    pub(super) fn apply(self, parts: &mut Vec<u32>, pair: Pair) -> Result<(), String> {
        match self {
            Self::Present(_) => pair.set(parts)?,
            Self::Add { reversed, .. } => {
                let mut values = pair.words();
                if reversed {
                    values.reverse();
                }
                parts.extend(values);
            }
        }
        if Pair::read(parts) != Some(pair) {
            return Err(LAYOUT.into());
        }
        Ok(())
    }
}
