//! Edits seen working in the game on a PS5, item by item. Only add what a photo,
//! clip or play session showed. A passing file check is not enough.

const LOOKS: &[(u32, &str)] = &[
    (0x6bb7365f, "Seen on Jason after loading the save."),
    (0x5e2c6b2e, "Seen on Lucia after loading the save."),
    (0xda41b1ae, "Seen on Lucia after loading the same save twice."),
];
const COLORS: &[(&str, &str)] = &[
    ("Vice", "Seen on a Coquette D10."),
    ("Dynamite", "Seen on a Thrax."),
    ("Honey", "Seen on a Thrax."),
    ("Violet", "Seen on an Emerus."),
    ("Electric", "Seen on a Growler."),
    ("Flaming", "Seen on a Bison 1800."),
    ("Candy Apple", "Seen on a \u{2019}77 Manana."),
    ("Acid", "Seen on a \u{2019}07 Buffalo."),
];
const FINISHES: &[(&str, &str)] = &[
    ("Large Flake Glitter", "Seen on a Coquette D10."),
    ("Brushed Metal", "Seen on a Thrax."),
    ("Chrome", "Seen on a Growler."),
];
const CAMOS: &[(&str, &str)] = &[
    ("Vice City Sunset", "Seen on Lucia\u{2019}s Duke 1922."),
    ("Neon Burst", "Seen on Jason\u{2019}s Kozlov KZ-59."),
];
const HAIR: &[(u32, &str)] = &[(0x2e1280d4, "Seen on Lucia.")];

fn find<K: PartialEq + Copy>(list: &[(K, &'static str)], key: K) -> Option<&'static str> {
    list.iter().find(|r| r.0 == key).map(|r| r.1)
}
pub(crate) fn look(head: u32) -> Option<&'static str> {
    find(LOOKS, head)
}
pub(crate) fn hair(style: u32) -> Option<&'static str> {
    find(HAIR, style)
}
pub(crate) fn camo(name: &str) -> Option<&'static str> {
    CAMOS.iter().find(|r| r.0 == name).map(|r| r.1)
}
/// `tab` is the paint picker's: 0 color, 1 finish.
pub(crate) fn paint(tab: usize, name: &str) -> Option<&'static str> {
    let list = match tab {
        0 => COLORS,
        1 => FINISHES,
        _ => return None,
    };
    list.iter().find(|r| r.0 == name).map(|r| r.1)
}
#[cfg(test)]
pub(crate) fn names() -> (impl Iterator<Item = &'static str>, impl Iterator<Item = &'static str>) {
    (COLORS.iter().map(|r| r.0), FINISHES.iter().map(|r| r.0))
}
