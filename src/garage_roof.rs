//! Roof paint and roof material are distinct. Only the listed vehicles have
//! a full 318-entry roof colour slot in the source model index (CREDITS.md).
use super::*;
const MODELS: &str = "bombora buccaneer chino coastguard comet7 devanity deviant dominator9 dominatorclassic emperor ganado gauntlet5 impaler6 kamacho lasso lurepredator manana moocher nepa schutzen seacab sentinelclassic2 skivvy stallion stanier55 sungrazer telehandler tulip vigero3 windsor2 zion2";

impl Definition {
    pub(in crate::garage) fn roof_color(&self) -> bool {
        self.suffix() == paint::ROOF_COLOR_SLOT
    }
}

pub(in crate::garage) fn name(word: u32) -> Option<&'static str> {
    catalogue().roofs.get(&word).map(|t| t.label.as_str())
}

pub(in crate::garage) fn item_name(item: u32) -> Option<&'static str> {
    let data = catalogue();
    data.roofs
        .iter()
        .find(|(w, _)| data.items[w] == item)
        .map(|(_, t)| t.label.as_str())
}

pub(super) fn resolve(data: &mut Catalogue) {
    let kind = data.slots.len();
    data.slots
        .push((paint::ROOF_COLOR_SLOT.into(), "Roof color".into()));
    let mut options = vec![];
    for line in include_str!("../assets/garage-roof.tsv").lines() {
        let mut fields = line.split('\t');
        let word = u32::from_str_radix(fields.next().unwrap(), 16).unwrap();
        let item = u32::from_str_radix(fields.next().unwrap(), 16).unwrap();
        let key = fields.next().unwrap();
        assert!(fields.next().is_none());
        let (label, rgb) = if key == "-" {
            assert_eq!((word, item), (0x6adcb24e, 0xbbf9b02d));
            (format!("ID {word:08X}"), None)
        } else {
            let stem = format!("cmn_respray_ext_roof_colour_{key}");
            assert_eq!(game_hash(&stem), word);
            assert_eq!(game_hash(&format!("vehiclemod_{stem}")), item);
            data.technical_names.insert(word, stem);
            let rgb = crate::paint_palette::rgb(key).or_else(|| {
                let family = key.trim_end_matches(|c: char| c.is_ascii_digit());
                let (_, _, color) = stitching::FAMILIES
                    .iter()
                    .find(|(name, _, _)| *name == family)?;
                let [_, r, g, b] = color.to_be_bytes();
                (*color != 0).then_some([r, g, b])
            });
            (stitching::title(key), rgb)
        };
        assert!(data.loose.insert(word, kind).is_none());
        assert!(data.items.insert(word, item).is_none());
        data.names.insert(word, label.clone());
        data.roofs.insert(
            word,
            stitching::Tone {
                key: key.into(),
                label,
                rgb,
            },
        );
        options.push(word);
    }
    let mut factory: HashMap<u32, Vec<u32>> = HashMap::new();
    for (model, _, parts) in stock::glass_sources() {
        for &id in parts.iter().filter(|id| data.roofs.contains_key(id)) {
            let colors = factory.entry(model).or_default();
            if !colors.contains(&id) {
                colors.push(id);
            }
        }
    }
    for stem in MODELS.split_ascii_whitespace() {
        let model = game_hash(stem);
        data.models.get_mut(&model).unwrap().push(Definition {
            livery: None,
            kind,
            options: options.clone(),
            stock: factory.remove(&model).unwrap_or_default(),
            nullable: false,
        });
    }
}
#[cfg(test)]
#[path = "garage_roof_tests.rs"]
mod tests;
