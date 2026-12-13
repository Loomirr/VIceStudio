//! Artist estimates for UI swatches. Only the component IDs are written to the save.
pub(crate) fn numbered(key: &str) -> Option<(&'static str, &str, [u8; 3])> {
    let (stem, number) = key.split_at_checked(key.len().checked_sub(2)?)?;
    if !number.bytes().all(|b| b.is_ascii_digit()) { return None; }
    let (family, sample) = match stem {
        "blue" => ("Blue", [50,107,218]),
        "cyan" => ("Cyan", [69,215,238]),
        "gold" => ("Gold", [232,183,75]),
        "orange" => ("Orange", [247,127,57]),
        "pink" => ("Pink", [245,125,181]),
        "red" => ("Red", [218,55,64]),
        "silver" => ("Silver", [181,193,208]),
        "white" => ("White", [243,245,251]),
        "yellow" => ("Yellow", [248,221,73]),
        _ => return None,
    };
    Some((family,number,sample))
}
pub(crate) fn rgb(name: &str) -> Option<[u8; 3]> {
    if let Some((_,_,sample)) = numbered(name) { return Some(sample); }
    if name.starts_with(|c:char| c.is_ascii_uppercase()){
        return crate::respray_catalog::products().iter()
            .find(|p|p.slot==crate::respray_catalog::BODY && p.name==name)
            .map(|p|p.rgb);
    }
    let hex: u32 = match name {
        "m_chrome" => 0xc8d7e6,
        "m_gold_18k" => 0xe6b54e,
        "m_gold_12k" => 0xe4c989,
        "m_copper" => 0xc87950,
        "m_brass" => 0xb79d54,
        "anthracite_grey" => 0x41464b,
        "beach_sand" => 0xdac494,
        "black" => 0x151719,
        "black_purple" => 0x2e1a39,
        "black_red" => 0x3d121c,
        "blaze_red" => 0xd72823,
        "blue" => 0x234891,
        "blue_silver" => 0x94abba,
        "bright_blue" => 0x278adf,
        "bright_red" => 0xfa3532,
        "cabernet_red" => 0x600c28,
        "candy_red" => 0xad092c,
        "carbon" => 0x36383e,
        "classic_gold" => 0xb69142,
        "dark_blue" => 0x162951,
        "dark_green" => 0x12352e,
        "dark_beechwood_brown" => 0x50362b,
        "dark_red" => 0x771c1e,
        "desert_brown" => 0x88694f,
        "desert_red" => 0xa0442f,
        "desert_tan" => 0xc3a37c,
        "forest_green" => 0x1a4c31,
        "formula_red" => 0xe21818,
        "frost_white" => 0xe0ecf6,
        "garnet_red" => 0x8a1428,
        "gasoline_blue_green" => 0x007e85,
        "gloss" => 0xc8d5ec,
        "golden_red" => 0xdd4e24,
        "graceful_red" => 0x9c1a30,
        "graphite_black" => 0x303339,
        "green" => 0x277646,
        "hot_pink" => 0xff3693,
        "hunter_green" => 0x294438,
        "lava_red" => 0xeb3515,
        "lime" => 0xa3db25,
        "lime_green" => 0x7bd825,
        "maui_blue_poly" => 0x41abbc,
        "metallic" => 0x95a9bf,
        "midnight_blue" => 0x101932,
        "moss_brown" => 0x6e6242,
        "nautical_blue" => 0x245382,
        "off_white" => 0xe2ded2,
        "olive_army_green" => 0x555a39,
        "olive_green" => 0x73703d,
        "orange" => 0xf46e18,
        "pure_black" => 0x070709,
        "pure_white" => 0xffffff,
        "purple_blue" => 0x4336a0,
        "race_yellow" => 0xf9de16,
        "racing_green" => 0x005442,
        "red" => 0xb91e23,
        "sage_green" => 0x899b80,
        "salmon_pink" => 0xff8c87,
        "sea_wash" => 0x6aaf9f,
        "shadow_silver" => 0x747d85,
        "silver" => 0xc1c7ce,
        "spinnaker_blue" => 0x315997,
        "stone_silver" => 0x979796,
        "sunrise_orange" => 0xff8c37,
        "surf_blue" => 0x39a3d4,
        "taxi_yellow" => 0xf3ac17,
        "torino_red" => 0xd5121c,
        "ultra_blue" => 0x055cff,
        "util_bright_blue" => 0x2671b9,
        "util_green" => 0x3e7046,
        "white" => 0xefefec,
        "worn_dark_green" => 0x334941,
        "worn_green" => 0x517e60,
        "worn_light_orange" => 0xd69065,
        "yellow_bird" => 0xf6cb36,
        "default_black" => 0x101113,
        "bad_rust_gloss" | "bad_rust_satin" | "bad_rust_matte" => 0x995e42,
        "bad_spray_gloss" | "bad_spray_matte" | "bad_spray_satin"
        | "bad_brush_gloss" | "bad_brush_matte" | "bad_brush_satin" => 0x979999,
        "ior_glits_05" | "ior_glitm_05" | "ior_glitl_05" | "ior_glits_10" | "ior_glitl_00" => 0xbdcbda,
        "raw" | "metal_leaf" | "metal_brushed_matte" => 0x979999,
        "ior_00" | "ior_03" | "ior_05" | "ior_06" | "ior_07" | "ior_09" => 0xbdcbda,
        _ => {
            return crate::respray_catalog::named(name).map(|p| {
                if p.slot == crate::respray_catalog::FINISH {
                    [189, 203, 218]
                } else {
                    p.rgb
                }
            });
        }
    };
    Some([(hex >> 16) as u8, (hex >> 8) as u8, hex as u8])
}

#[cfg(test)]
mod tests {
    #[test]
    fn all_named_swatches() {
        for row in include_str!("../assets/garage-packed-paint.tsv").lines() {
            let name = row
                .split_once('\t')
                .unwrap()
                .1
                .strip_prefix("cmn_paint")
                .unwrap()
                .splitn(3, '_')
                .nth(2)
                .unwrap();
            assert!(super::rgb(name).is_some(), "missing {name}");
        }
    }
}
