use super::*;
#[test]
fn material_catalogue() {
    let data = catalogue();
    let mut counts = Vec::new();
    let mut ids = HashSet::new();
    for (k, (suffix, _)) in data.slots.iter().enumerate() {
        let Some(options) = data.finishes.get(&k) else {
            continue;
        };
        if data.packed_surfaces.contains(&k) {continue;}
        let mut labels = HashSet::new();
        for &id in options {
            assert_eq!(data.loose.get(&id), Some(&k));
            assert_ne!(id, UNRESOLVED);
            assert!(ids.insert(id));
            assert!(labels.insert(&data.names[&id]));
            assert!(shop_item(id).is_some());
        }
        counts.push(options.len());
        println!("Material {suffix} {}", options.len());
    }
    assert_eq!(counts, [44, 44, 16, 38, 35, 31, 26, 4, 28, 31, 22, 10]);
    assert_eq!(ids.len(), 329);
    for suffix in [FRAME, SECOND] {
        let k = data.slots.iter().position(|(s, _)| s == suffix).unwrap();
        for &id in &data.finishes[&k] {
            assert!(stock::glass_sources().any(|(_, _, words)| words.contains(&id)));
            assert_eq!(game_hash(&data.technical_names[&id]), id);
            assert_eq!(
                shop_item(id),
                Some(game_hash(&format!(
                    "vehiclemod_{}",
                    data.technical_names[&id]
                )))
            );
        }
    }
    assert_eq!(shop_item(0x565bd799), Some(0x99d6475a));
    for d in data.models.values().flatten().filter(|d| d.material()) {
        for &id in &d.options {
            assert!(d.shared_finishes().contains(&id), "{id:08X} {}", d.suffix());
        }
    }
}
