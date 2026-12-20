//! Join the writable garage list to independently recovered inventory links.
use super::*;
use serde::Deserializer;

pub(super) struct Garage {
    pub title: String,
    pub container: u32,
    pub bay: u32,
    pub capacity: usize,
    pub ambient_twin: bool,
}

// Decode the saved bay before applying the existing write policy.
fn saved_bay_capacity(item: u32) -> Option<usize> {
    match item {
        item if item == game_hash("garage_01") => Some(1),
        item if item == game_hash("garage_02") => Some(2),
        item if item == game_hash("garage_03") => Some(3),
        item if item == game_hash("garage_05") => Some(5),
        item if item == game_hash("garage_10") => Some(10),
        _ => None,
    }
}

impl Garage {
    pub(super) fn writable_capacity(&self, bay: u32) -> Option<usize> {
        let observed = saved_bay_capacity(bay)?;
        (bay == self.bay && observed == self.capacity).then_some(observed)
    }
}

#[derive(Deserialize, Clone, Copy)]
struct Link(u32, Option<usize>, bool);

impl Link {
    fn resolve(self, title: String, fallback: Option<usize>) -> Result<Garage, &'static str> {
        let Link(container, observed, ambient_twin) = self;
        let capacity = match (observed, fallback) {
            (Some(n), None) | (None, Some(n)) => n,
            _ => return Err("expected exactly one parking capacity"),
        };
        let bay = match capacity {
            1 => game_hash("garage_01"),
            2 => game_hash("garage_02"),
            _ => return Err("unsupported garage capacity"),
        };
        if container == 0 || title.trim().is_empty() || (ambient_twin && observed.is_none()) {
            return Err("incomplete garage link");
        }
        Ok(Garage {
            title,
            container,
            bay,
            capacity,
            ambient_twin,
        })
    }
}

pub(super) fn properties<'de, D>(d: D) -> Result<HashMap<u32, Garage>, D::Error>
where
    D: Deserializer<'de>,
{
    use serde::de::Error;
    let policy = HashMap::<u32, (Option<String>, Option<usize>)>::deserialize(d)?;
    let mut links: HashMap<u32, Link> =
        serde_json::from_str(include_str!("../assets/garage-property-links.json"))
            .map_err(D::Error::custom)?;
    let titles: HashMap<u32, String> =
        serde_json::from_str(include_str!("../assets/garage-property-titles.json"))
            .map_err(D::Error::custom)?;
    if titles.len() != links.len() || !titles.keys().all(|key| links.contains_key(key)) {
        return Err(D::Error::custom("garage identity mismatch"));
    }
    // Published counts are used only for previously supported sites without an
    // observed bay. The inventory must independently carry the same bay ID.
    let evidence: HashMap<u32, usize> =
        serde_json::from_str(include_str!("../assets/garage-bay-evidence.json"))
            .map_err(D::Error::custom)?;
    if !evidence.keys().all(|id| policy.contains_key(id)) {
        return Err(D::Error::custom("unregistered garage size"));
    }
    // A known garage name does not grant permission to add or replace a car.
    policy
        .into_iter()
        .map(|(id, (title, fallback))| {
            let title = title.or_else(|| titles.get(&id).cloned())
                .ok_or_else(|| D::Error::custom("missing garage name"))?;
            let fallback = match (evidence.get(&id).copied(), fallback) {
                (Some(_), Some(_)) => return Err(D::Error::custom("conflicting garage size")),
                (a,b) => a.or(b),
            };
            let link = links
                .remove(&id)
                .ok_or_else(|| D::Error::custom("missing garage link"))?;
            let garage = link.resolve(title, fallback).map_err(D::Error::custom)?;
            Ok((id, garage))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use sha2::{Digest, Sha256};

    #[test]
    fn preserves_all_writable_relationships() {
        let mut rules = shop().properties.iter().collect::<Vec<_>>();
        rules.sort_unstable_by_key(|row| *row.0);
        assert_eq!(rules.len(), 17);
        let titles = rules.iter().map(|(_, g)| g.title.as_str()).collect::<HashSet<_>>();
        assert_eq!(titles.len(), rules.len());
        assert!(titles.iter().all(|s| !s.trim().is_empty()));
        let garage = &shop().properties[&game_hash("property_stockyard_garage")];
        assert_eq!(garage.writable_capacity(game_hash("garage_02")), Some(2));
        assert_eq!(garage.writable_capacity(game_hash("garage_01")), None);
        let mut signature = Sha256::new();
        for (id, g) in rules {
            signature.update(format!(
                "{id}|{}|{}|{}|{}|{}\n",
                g.container,
                game_hash("slotid_garage_container"),
                g.bay,
                g.capacity,
                u8::from(g.ambient_twin)
            ));
        }
        assert_eq!(
            format!("{:x}", signature.finalize()),
            "e3c75279b9feec37b06a1bf8413c2619280e8da3a6ce10c89be883c605d2ae49"
        );
    }

    #[test]
    fn refuses_ambiguous_or_unsupported_bays() {
        for (observed, fallback) in [
            (None, None),
            (Some(1), Some(2)),
            (Some(1), Some(1)),
            (None, Some(0)),
            (Some(3), None),
        ] {
            assert!(
                Link(1, observed, false)
                    .resolve("Test".into(), fallback)
                    .is_err()
            );
        }
        assert!(Link(1, None, true).resolve("Test".into(), Some(1)).is_err());
        assert!(
            Link(0, Some(1), false)
                .resolve("Test".into(), None)
                .is_err()
        );
    }
}
