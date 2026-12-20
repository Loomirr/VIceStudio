use super::*;

pub(super) struct Property {
    pub title: String,
    pub container: u32,
    pub ambient_twin: bool,
    expected: Option<usize>,
}

impl Property {
    pub(super) fn writable_capacity(&self, bay: u32) -> Option<usize> {
        let capacity = ["garage_01", "garage_02"]
            .iter()
            .position(|name| game_hash(name) == bay)?
            + 1;
        self.expected
            .is_none_or(|expected| expected == capacity)
            .then_some(capacity)
    }
}

pub(super) fn catalogue() -> HashMap<u32, Property> {
    let links: HashMap<u32, (u32, Option<usize>, bool)> =
        serde_json::from_str(include_str!("../assets/garage-property-links.json")).unwrap();
    let mut titles: HashMap<u32, String> =
        serde_json::from_str(include_str!("../assets/garage-property-titles.json")).unwrap();
    let mut evidence: HashMap<u32, usize> =
        serde_json::from_str(include_str!("../assets/garage-bay-evidence.json")).unwrap();
    let result = links
        .into_iter()
        .map(|(id, (container, observed, ambient_twin))| {
            let title = titles.remove(&id).expect("native property title");
            let corroborated = evidence.remove(&id);
            assert!(observed.is_none() || corroborated.is_none());
            let expected = observed.or(corroborated);
            assert!(expected.is_none_or(|n| matches!(n, 1 | 2)));
            assert!(!ambient_twin || observed.is_some());
            assert!(container != 0 && !title.trim().is_empty());
            (
                id,
                Property {
                    title,
                    container,
                    ambient_twin,
                    expected,
                },
            )
        })
        .collect();
    assert!(evidence.is_empty() && titles.is_empty());
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn preserves_all_writable_relationships() {
        let garages = &shop().properties;
        assert_eq!(garages.len(), 22);
        assert_eq!(
            garages
                .values()
                .map(|g| &g.title)
                .collect::<HashSet<_>>()
                .len(),
            22
        );
        assert_eq!(garages.values().filter(|g| g.ambient_twin).count(), 2);
        let mut count = 0;
        for garage in garages.values() {
            for (name, size) in [("garage_01", 1), ("garage_02", 2)] {
                if let Some(n) = garage.writable_capacity(game_hash(name)) {
                    assert_eq!(n, size);
                    count += 1;
                }
            }
        }
        assert_eq!(count, 28);
        let stockyard = &garages[&game_hash("property_stockyard_garage")];
        assert_eq!(stockyard.writable_capacity(game_hash("garage_02")), Some(2));
        assert_eq!(stockyard.writable_capacity(game_hash("garage_01")), None);
    }

    #[test]
    fn refuses_ambiguous_or_unsupported_bays() {
        for property in shop().properties.values() {
            for name in [
                "garage_00",
                "garage_03",
                "garage_05",
                "garage_10",
                "unknown",
            ] {
                assert_eq!(property.writable_capacity(game_hash(name)), None);
            }
            if property.ambient_twin {
                assert_eq!(property.writable_capacity(game_hash("garage_02")), None);
            }
        }
    }
}
