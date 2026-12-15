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
    let policy = HashMap::<u32, (String, Option<usize>)>::deserialize(d)?;
    let mut links: HashMap<u32, Link> =
        serde_json::from_str(include_str!("../assets/garage-property-links.json"))
            .map_err(D::Error::custom)?;
    // Only previously supported properties may become write targets.
    policy
        .into_iter()
        .map(|(id, (title, fallback))| {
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
        let mut signature = Sha256::new();
        for (id, g) in rules {
            signature.update(format!(
                "{id}|{}|{}|{}|{}|{}|{}\n",
                g.title,
                g.container,
                game_hash("slotid_garage_container"),
                g.bay,
                g.capacity,
                u8::from(g.ambient_twin)
            ));
        }
        assert_eq!(
            format!("{:x}", signature.finalize()),
            "6c7fa093b23acef6bca681d4a5881aba9ff633c7cc26cc1cfd4fda106b463de8"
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
