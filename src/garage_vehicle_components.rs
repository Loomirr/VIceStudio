//! Read-only decoding of the observed block 8 record layout.

pub(super) fn rows(payload: &[u8]) -> Option<impl ExactSizeIterator<Item = (String, String)> + '_> {
    let (count, entries) = payload.split_first_chunk::<4>()?;
    let count = u32::from_le_bytes(*count) as usize;
    if count.checked_mul(8)? != entries.len() {
        return None;
    }
    Some(entries.chunks_exact(8).map(|entry| {
        let (id, bits) = entry.split_first_chunk::<4>().unwrap();
        let id = u32::from_le_bytes(*id);
        let bits = u32::from_le_bytes(bits.try_into().unwrap());
        let name = candidate(id).map_or_else(
            || "Unknown component".to_owned(),
            |name| format!("{name} (inferred)"),
        );
        (name, format!("{id:08X} · {} · {bits:08X}", f32::from_bits(bits)))
    }))
}

fn candidate(id: u32) -> Option<&'static str> {
    // FieldAudit268/vehicle-components.csv, including native vocabulary matches.
    Some(match id {
        0x06B84FD2 => "indicator_rr",
        0x1324C9DA => "engine",
        0x140484DD => "foglight_lf",
        0x367D8298 => "taillight_r",
        0x383414AF => "engine1",
        0x4385F944 => "indicator_lm",
        0x5C6F035E => "reversinglight_l",
        0x659DA09B => "bonnet",
        0x7457174C => "indicator_lm1",
        0x7570E9F7 => "bodyshell",
        0x7A48B711 => "indicator_rf",
        0x7DE8BE41 => "indicator_rm",
        0x80116E55 => "exhaust",
        0x8F403980 => "headlight_l",
        0xB11FC909 => "foglight_rf",
        0xB356FC4D => "taillight_l",
        0xB55E9119 => "boot",
        0xCAD607EA => "indicator_lf",
        0xD783E250 => "windscreen",
        0xDF57ADC1 => "brakelight_l",
        0xE7ACEA50 => "headlight_r",
        0xED2ACC8F => "indicator_lr",
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shows_known_and_unknown_entries_with_exact_float_bits() {
        let payload = [2, 0x1324C9DA, 4.5f32.to_bits(), 0x10380994, 0x7FC00005]
            .into_iter()
            .flat_map(u32::to_le_bytes)
            .collect::<Vec<_>>();
        let mut rows = rows(&payload).unwrap();
        let (name, value) = rows.next().unwrap();
        assert_eq!(name, "engine (inferred)");
        assert_eq!(value, "1324C9DA · 4.5 · 40900000");
        let (name, value) = rows.next().unwrap();
        assert_eq!(name, "Unknown component");
        assert_eq!(value, "10380994 · NaN · 7FC00005");
        assert!(rows.next().is_none());
    }

    #[test]
    fn requires_exact_count_and_accepts_empty_block() {
        assert!(rows(&[]).is_none());
        assert!(rows(&[1, 0, 0, 0]).is_none());
        assert!(rows(&[0, 0, 0, 0, 0]).is_none());
        assert!(rows(&u32::MAX.to_le_bytes()).is_none());
        assert_eq!(rows(&[0; 4]).unwrap().len(), 0);
    }
}
