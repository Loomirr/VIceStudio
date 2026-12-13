//! Clear-text metadata and checksums in a native GTA VI story save container.

const HEADER_SIZE: usize = 0x170;
const HEADER_CHECKSUM: usize = 0x160;
const SIDECAR_SIZE: usize = 0x128;

#[cfg(windows)]
#[path = "xbox_asav_codec.rs"]
pub(crate) mod codec;

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct StorySlot {
    pub name: String,
    pub mission: String,
    pub when: u64,
    pub percent: f32,
    pub autosave: bool,
}

fn word(data: &[u8], offset: usize) -> u32 {
    u32::from_le_bytes(data[offset..offset + 4].try_into().unwrap())
}

fn checksum(bytes: impl IntoIterator<Item = u8>, mut state: u32) -> u32 {
    for byte in bytes {
        state = state.wrapping_add_signed(i32::from(byte as i8));
        state = state.wrapping_mul(1025);
        state ^= state >> 6;
    }
    state = state.wrapping_mul(9);
    state ^= state >> 11;
    state.wrapping_mul(32769)
}

fn header_checksum(header: &[u8]) -> u32 {
    let bytes = header.iter().enumerate().map(|(index, &byte)| {
        if (HEADER_CHECKSUM..HEADER_CHECKSUM + 4).contains(&index) {
            0
        } else {
            byte
        }
    });
    checksum(bytes, 0x4bf672ed)
}

pub(crate) fn slot_number(name: &str) -> Option<u32> {
    let suffix = name.strip_prefix("SARC")?;
    if suffix.len() != 4 || !suffix.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    suffix.parse::<u32>().ok().filter(|index| *index <= 15)
}

fn story(data: &[u8], platform: u32) -> Result<StorySlot, &'static str> {
    let h = data
        .get(..HEADER_SIZE)
        .ok_or("The ASAV header is incomplete.")?;
    if !h.starts_with(b"ASAV")
        || word(h, 4) != platform
        || word(h, 8) != 1
        || word(h, 12) != 3
        || word(h, 16) != 0x180
        || word(h, 20) as usize != HEADER_SIZE
    {
        return Err("The file is not a supported native story ASAV.");
    }
    if word(h, HEADER_CHECKSUM) != header_checksum(h) {
        return Err("The ASAV header checksum differs.");
    }
    let end = word(h, 0x168) as usize;
    let packed = word(h, 0x18) as usize;
    let unpacked = word(h, 0x1c) as usize;
    if end < HEADER_SIZE + 16 + 32
        || end > data.len()
        || !(end - HEADER_SIZE - 32).is_multiple_of(16)
        || !(HEADER_SIZE + 1..=end - 32).contains(&packed)
        || !(HEADER_SIZE + 1..=HEADER_SIZE + (32 << 20)).contains(&unpacked)
    {
        return Err("The ASAV lengths are inconsistent.");
    }
    let raw_name = h[0x128..0x150].split(|&byte| byte == 0).next().unwrap();
    let name = std::str::from_utf8(raw_name).map_err(|_| "Invalid ASAV slot name.")?;
    let index = slot_number(name).ok_or("Invalid ASAV slot name.")?;
    let autosave = index == 15;
    if index != word(h, 0x15c) || word(h, 0x150) != if autosave { 0x10000 } else { 0 } {
        return Err("The ASAV slot name, index and type disagree.");
    }
    if platform == 2 && end != data.len() {
        return Err("The Xbox ASAV contains extra bytes after the container.");
    }
    let title: Vec<_> = h[0x28..0x128]
        .chunks_exact(2)
        .map(|pair| u16::from_le_bytes([pair[0], pair[1]]))
        .take_while(|&unit| unit != 0)
        .collect();
    let mission = String::from_utf16(&title).map_err(|_| "Invalid ASAV mission title.")?;
    let percent = f32::from_bits(word(h, 0x158));
    if !(0.0..=100.0).contains(&percent) {
        return Err("The ASAV completion percentage is outside the game range.");
    }
    Ok(StorySlot {
        name: name.to_owned(),
        mission,
        when: u64::from_le_bytes(h[0x20..0x28].try_into().unwrap()),
        percent,
        autosave,
    })
}

fn xbox_sidecar(data: &[u8]) -> [u8; SIDECAR_SIZE] {
    let mut sidecar = [0; SIDECAR_SIZE];
    sidecar[..4].copy_from_slice(&6u32.to_le_bytes());
    sidecar[4..8].copy_from_slice(&(data.len() as u32).to_le_bytes());
    sidecar[8..12].copy_from_slice(&checksum(data.iter().copied(), 0).to_le_bytes());
    sidecar[0x10..0x18].copy_from_slice(&data[0x20..0x28]);
    sidecar[0x18..0x1c].copy_from_slice(&data[0x154..0x158]);
    sidecar[0x1c..0x24].copy_from_slice(&data[0x18..0x20]);
    sidecar[0x24..0x124].copy_from_slice(&data[0x28..0x128]);
    let chain = [
        0x10..0x18,
        0x24..0x124,
        0x18..0x1c,
        0x1c..0x20,
        0x20..0x24,
        8..12,
    ]
    .into_iter()
    .fold(0, |state, field| {
        checksum(sidecar[field].iter().copied(), state)
    });
    sidecar[12..16].copy_from_slice(&chain.to_le_bytes());
    sidecar
}

#[cfg(all(test, windows))]
pub(crate) fn xbox_sidecar_for_test(data: &[u8]) -> [u8; SIDECAR_SIZE] {
    xbox_sidecar(data)
}

pub(crate) fn xbox_slot(data: &[u8], sidecar: &[u8]) -> Result<StorySlot, &'static str> {
    let slot = story(data, 2)?;
    if sidecar != xbox_sidecar(data) {
        return Err("Save Game Header does not match its Save Game Data.");
    }
    Ok(slot)
}

#[cfg(windows)]
pub(crate) fn ps5_slot_from_sidecar(
    wrapper: &[u8],
    expected: &str,
) -> Result<Vec<u8>, &'static str> {
    if !wrapper.starts_with(b"SLAYER1\0") {
        return Err("The PS5 template has an unsupported provider sidecar.");
    }
    let mut candidates = wrapper
        .windows(4)
        .enumerate()
        .filter_map(|(offset, magic)| {
            if magic != b"ASAV" {
                return None;
            }
            let raw = &wrapper[offset..];
            let metadata = story(raw, 1).ok()?;
            (metadata.name == expected).then(|| &raw[..word(raw, 0x168) as usize])
        });
    let found = candidates
        .next()
        .ok_or("No matching native PS5 story slot in the provider sidecar.")?;
    if candidates.next().is_some() {
        return Err("The PS5 provider sidecar contains multiple matching story slots.");
    }
    Ok(found.to_vec())
}

#[cfg(test)]
pub(crate) fn fixture(index: u32) -> (Vec<u8>, [u8; SIDECAR_SIZE]) {
    fixture_with_payload(index, 0xfc)
}

#[cfg(test)]
pub(crate) fn fixture_with_payload(index: u32, value: u8) -> (Vec<u8>, [u8; SIDECAR_SIZE]) {
    let mut data = vec![0; HEADER_SIZE + 16 + 32];
    data[..4].copy_from_slice(b"ASAV");
    let size = data.len() as u32;
    for (offset, value) in [
        (4, 2),
        (8, 1),
        (12, 3),
        (16, 0x180),
        (20, HEADER_SIZE as u32),
        (0x18, HEADER_SIZE as u32 + 2),
        (0x1c, HEADER_SIZE as u32 + 1700),
        (0x20, 1_796_609_160),
        (0x150, if index == 15 { 0x10000 } else { 0 }),
        (0x158, 57.0_f32.to_bits()),
        (0x15c, index),
        (0x168, size),
    ] {
        data[offset..offset + 4].copy_from_slice(&value.to_le_bytes());
    }
    data[0x128..0x130].copy_from_slice(format!("SARC{index:04}").as_bytes());
    for (offset, unit) in "Café at dusk".encode_utf16().enumerate() {
        data[0x28 + offset * 2..0x2a + offset * 2].copy_from_slice(&unit.to_le_bytes());
    }
    data[HEADER_SIZE..HEADER_SIZE + 16].fill(value);
    let header_hash = header_checksum(&data[..HEADER_SIZE]);
    data[HEADER_CHECKSUM..HEADER_CHECKSUM + 4].copy_from_slice(&header_hash.to_le_bytes());
    let sidecar = xbox_sidecar(&data);
    (data, sidecar)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_manual_and_autosave_slot_and_checks_the_pair() {
        let (manual, header) = fixture(12);
        let (auto, auto_header) = fixture(15);
        let slot = xbox_slot(&manual, &header).unwrap();
        assert_eq!(slot.name, "SARC0012");
        assert_eq!(slot.mission, "Café at dusk");
        assert_eq!(slot.percent, 57.0);
        assert!(!slot.autosave);
        assert!(xbox_slot(&auto, &auto_header).unwrap().autosave);
        assert!(xbox_slot(&auto, &header).is_err());
        assert!(xbox_slot(&manual[..manual.len() - 1], &header).is_err());
    }


}
