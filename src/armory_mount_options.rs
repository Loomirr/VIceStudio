use super::*;
use std::collections::HashMap;
type Choices = Vec<(String, u32)>;
type Mounts = HashMap<u32, HashMap<u32, (u32, Choices)>>;
pub(super) fn options(gun: u32, kit: u32, item: u32) -> &'static [(String, u32)] {
    static ALL: OnceLock<Mounts> = OnceLock::new();
    ALL.get_or_init(|| {
        serde_json::from_str(include_str!("../assets/native-mount-options.json")).unwrap()
    })
    .get(&gun)
    .and_then(|m| m.get(&item))
    .filter(|r| r.0 == kit)
    .map_or(&[], |r| r.1.as_slice())
}
