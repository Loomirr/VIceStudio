//! Native story-format conversion of local user exports.
use super::{HEADER_CHECKSUM, HEADER_SIZE, StorySlot, header_checksum, story, word, xbox_sidecar};
use crate::{package::read_limited, save::Save};
use serde::Deserialize;
use std::{fs::File, path::Path, ptr};
use windows_sys::Win32::Security::Cryptography as cng;

const TAG_SIZE: usize = 32;
pub(crate) const MAX_CONTAINER: u64 = 33 << 20;
const REVIEWED_PARAMETER_FILE: &str =
    "c3d68ab1112b276d2bb91ceab80ad757e29e5216860b111b9e23ed3574605be4";

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Parameters {
    key: [u8; 32],
    counter: [u8; 16],
    inner: [u32; 8],
    outer: [u32; 8],
}

impl Parameters {
    pub(crate) fn read(path: &Path) -> Result<Self, String> {
        let mut input = File::open(path).map_err(|error| error.to_string())?;
        if !input
            .metadata()
            .map_err(|error| error.to_string())?
            .is_file()
        {
            return Err("Choose a local ASAV parameter file.".into());
        }
        let bytes = read_limited(&mut input, 128 << 10).map_err(|error| error.to_string())?;
        if let Ok(parameters) = serde_json::from_slice(&bytes) {
            return Ok(parameters);
        }
        use sha2::{Digest, Sha256};
        if format!("{:x}", Sha256::digest(&bytes)) != REVIEWED_PARAMETER_FILE {
            return Err(
                "Use a parameter JSON or the exact reviewed ASAV parameter source file.".into(),
            );
        }
        std::str::from_utf8(&bytes)
            .ok()
            .and_then(Self::read_assignments)
            .ok_or_else(|| {
                "The reviewed source did not contain the expected ASAV parameters.".into()
            })
    }

    fn read_assignments(text: &str) -> Option<Self> {
        // Read only literal values from the pinned data source.
        let assignment = |name: &str| {
            let marker = format!("\n{name} = ");
            text.split_once(&marker).map(|(_, value)| value)
        };
        let hex = |name: &str| -> Option<Vec<u8>> {
            let value = assignment(name)?
                .strip_prefix("bytes.fromhex(\"")?
                .split_once('"')?
                .0;
            value
                .as_bytes()
                .chunks(2)
                .map(|pair| {
                    if pair.len() != 2 {
                        return None;
                    }
                    u8::from_str_radix(std::str::from_utf8(pair).ok()?, 16).ok()
                })
                .collect()
        };
        let words = |name: &str| -> Option<[u32; 8]> {
            assignment(name)?
                .strip_prefix('(')?
                .split_once(')')?
                .0
                .split(',')
                .map(str::trim)
                .filter(|entry| !entry.is_empty())
                .map(|entry| u32::from_str_radix(entry.strip_prefix("0x")?, 16).ok())
                .collect::<Option<Vec<_>>>()?
                .try_into()
                .ok()
        };
        Some(Self {
            key: hex("SAVE_KEY")?.try_into().ok()?,
            counter: hex("INITIAL_COUNTER")?.try_into().ok()?,
            inner: words("INNER_STATE")?,
            outer: words("OUTER_STATE")?,
        })
    }
}

struct Aes {
    provider: cng::BCRYPT_ALG_HANDLE,
    key: cng::BCRYPT_KEY_HANDLE,
}

impl Aes {
    fn open(secret: &[u8; 32]) -> Result<Self, String> {
        let mut aes = Self {
            provider: ptr::null_mut(),
            key: ptr::null_mut(),
        };
        // CNG owns the objects and their storage until Drop. This uses its AES
        // block primitive to construct the title's 128-bit big-endian counter stream.
        unsafe {
            if cng::BCryptOpenAlgorithmProvider(
                &mut aes.provider,
                cng::BCRYPT_AES_ALGORITHM,
                ptr::null(),
                0,
            ) != 0
                || cng::BCryptSetProperty(
                    aes.provider,
                    cng::BCRYPT_CHAINING_MODE,
                    cng::BCRYPT_CHAIN_MODE_ECB.cast(),
                    32,
                    0,
                ) != 0
                || cng::BCryptGenerateSymmetricKey(
                    aes.provider,
                    &mut aes.key,
                    ptr::null_mut(),
                    0,
                    secret.as_ptr(),
                    secret.len() as u32,
                    0,
                ) != 0
            {
                return Err("Windows could not initialize AES for the story container.".into());
            }
        }
        Ok(aes)
    }

    fn apply_ctr(&self, initial: [u8; 16], data: &mut [u8]) -> Result<(), String> {
        let mut counter = u128::from_be_bytes(initial);
        let mut blocks = [0u8; 4096];
        let mut stream = [0u8; 4096];
        for chunk in data.chunks_mut(blocks.len()) {
            let size = chunk.len().next_multiple_of(16);
            for block in blocks[..size].chunks_exact_mut(16) {
                block.copy_from_slice(&counter.to_be_bytes());
                counter = counter.wrapping_add(1);
            }
            let mut written = 0;
            // ECB receives only generated counter blocks. Both buffers have
            // room for size bytes, and the provider uses no padding or IV.
            let status = unsafe {
                cng::BCryptEncrypt(
                    self.key,
                    blocks.as_ptr(),
                    size as u32,
                    ptr::null(),
                    ptr::null_mut(),
                    0,
                    stream.as_mut_ptr(),
                    size as u32,
                    &mut written,
                    0,
                )
            };
            if status != 0 || written as usize != size {
                return Err("Windows could not process the story container's AES blocks.".into());
            }
            for (byte, mask) in chunk.iter_mut().zip(&stream[..size]) {
                *byte ^= mask;
            }
        }
        Ok(())
    }
}

impl Drop for Aes {
    fn drop(&mut self) {
        // The handles are initialized to NULL, including on partial failure.
        unsafe {
            if !self.key.is_null() {
                cng::BCryptDestroyKey(self.key);
            }
            if !self.provider.is_null() {
                cng::BCryptCloseAlgorithmProvider(self.provider, 0);
            }
        }
    }
}

fn sha256_after_prefix(state: [u32; 8], message: &[u8]) -> [u8; 32] {
    use sha2::{compress256, digest::generic_array::GenericArray};
    let mut state = state;
    let mut chunks = message.chunks_exact(64);
    for chunk in chunks.by_ref() {
        compress256(
            &mut state,
            std::slice::from_ref(GenericArray::from_slice(chunk)),
        );
    }
    let remaining = chunks.remainder();
    let mut tail = [0; 128];
    tail[..remaining.len()].copy_from_slice(remaining);
    tail[remaining.len()] = 0x80;
    let padded = (remaining.len() + 9).next_multiple_of(64);
    tail[padded - 8..padded].copy_from_slice(&((64 + message.len() as u64) * 8).to_be_bytes());
    for chunk in tail[..padded].chunks_exact(64) {
        compress256(
            &mut state,
            std::slice::from_ref(GenericArray::from_slice(chunk)),
        );
    }
    let mut hash = [0; 32];
    for (result, value) in hash.chunks_exact_mut(4).zip(state) {
        result.copy_from_slice(&value.to_be_bytes());
    }
    hash
}

fn tag(parameters: &Parameters, bytes: &[u8]) -> [u8; TAG_SIZE] {
    sha256_after_prefix(
        parameters.outer,
        &sha256_after_prefix(parameters.inner, bytes),
    )
}

fn lz4_length(input: &mut &[u8], mut length: usize) -> Option<usize> {
    if length == 15 {
        loop {
            let (&extra, remaining) = input.split_first()?;
            *input = remaining;
            length = length.checked_add(extra as usize)?;
            if extra != 255 {
                break;
            }
        }
    }
    Some(length)
}

fn decode_lz4(mut input: &[u8], expected: usize) -> Option<Vec<u8>> {
    let mut output = Vec::with_capacity(expected);
    while let Some((&token, tail)) = input.split_first() {
        input = tail;
        let literal_count = lz4_length(&mut input, (token >> 4) as usize)?;
        if literal_count > expected - output.len() {
            return None;
        }
        let (literal, tail) = input.split_at_checked(literal_count)?;
        output.extend_from_slice(literal);
        input = tail;
        if input.is_empty() {
            return (output.len() == expected).then_some(output);
        }
        let (offset, tail) = input.split_at_checked(2)?;
        input = tail;
        let offset = u16::from_le_bytes(offset.try_into().ok()?) as usize;
        let match_count = lz4_length(&mut input, (token & 15) as usize)?.checked_add(4)?;
        if offset == 0 || offset > output.len() || match_count > expected - output.len() {
            return None;
        }
        let start = output.len() - offset;
        let limit = output.len() + match_count;
        while output.len() < limit {
            let available = output.len() - start;
            let needed = limit - output.len();
            output.extend_from_within(start..start + available.min(needed));
        }
    }
    None
}

fn write_length(output: &mut Vec<u8>, length: usize) {
    if let Some(extra) = length.checked_sub(15) {
        output.extend(std::iter::repeat_n(255, extra / 255));
        output.push((extra % 255) as u8);
    }
}

fn write_lz4_sequence(output: &mut Vec<u8>, literal: &[u8], copy: Option<(u16, usize)>) {
    let match_extra = copy.map_or(0, |(_, length)| length - 4);
    output.push(((literal.len().min(15) << 4) | match_extra.min(15)) as u8);
    write_length(output, literal.len());
    output.extend_from_slice(literal);
    if let Some((distance, _)) = copy {
        output.extend_from_slice(&distance.to_le_bytes());
        write_length(output, match_extra);
    }
}

fn encode_lz4(input: &[u8]) -> Vec<u8> {
    let mut output = Vec::new();
    let mut last = vec![usize::MAX; 1 << 16];
    let mut anchor = 0;
    let mut at = 0;
    // The last match starts at least 12 bytes from the end. The final five
    // bytes remain literals for compatibility with the standard block decoder.
    while at + 12 <= input.len() {
        let key = word(input, at).wrapping_mul(2_654_435_761) >> 16;
        let previous = std::mem::replace(&mut last[key as usize], at);
        let distance = at.wrapping_sub(previous);
        if let Ok(distance) = u16::try_from(distance)
            && previous != usize::MAX
            && word(input, previous) == word(input, at)
        {
            let max = input.len() - at - 5;
            let length = 4 + input[previous + 4..previous + max]
                .iter()
                .zip(&input[at + 4..at + max])
                .take_while(|(left, right)| left == right)
                .count();
            write_lz4_sequence(&mut output, &input[anchor..at], Some((distance, length)));
            at += length;
            anchor = at;
        } else {
            at += 1;
        }
    }
    write_lz4_sequence(&mut output, &input[anchor..], None);
    output
}

pub(crate) struct Decoded {
    pub slot: StorySlot,
    pub story: Vec<u8>,
}

pub(crate) fn decode(
    parameters: &Parameters,
    data: &[u8],
    platform: u32,
) -> Result<Decoded, String> {
    if data.len() as u64 > MAX_CONTAINER || !matches!(platform, 1 | 2) {
        return Err("Unsupported story container size or platform.".into());
    }
    let slot = story(data, platform)?;
    let end = word(data, 0x168) as usize;
    let (body, actual_tag) = data[..end].split_at(end - TAG_SIZE);
    if tag(parameters, body) != actual_tag {
        return Err("The story container failed its integrity check with these parameters.".into());
    }
    let mut plain = body[HEADER_SIZE..].to_vec();
    Aes::open(&parameters.key)?.apply_ctr(parameters.counter, &mut plain)?;
    let compressed_size = word(data, 0x18) as usize - HEADER_SIZE;
    let padding = &plain[compressed_size..];
    if !(1..=16).contains(&padding.len())
        || padding.iter().any(|&byte| byte as usize != padding.len())
    {
        return Err("The ASAV compressed payload has invalid padding.".into());
    }
    let expected = word(data, 0x1c) as usize - HEADER_SIZE;
    let story = decode_lz4(&plain[..compressed_size], expected)
        .ok_or("Invalid or incomplete story payload compression.")?;
    Save::load(&story)?;
    Ok(Decoded { slot, story })
}

pub(crate) fn to_xbox(
    parameters: &Parameters,
    source: &[u8],
    story_payload: &[u8],
    destination: &[u8],
    destination_sidecar: &[u8],
) -> Result<(Vec<u8>, [u8; super::SIDECAR_SIZE], StorySlot), String> {
    let source_story = decode(parameters, source, 1)?;
    let destination_slot = super::xbox_slot(destination, destination_sidecar)?;
    decode(parameters, destination, 2)?;
    let mut output = source[..HEADER_SIZE].to_vec();
    output[4..8].copy_from_slice(&2u32.to_le_bytes());
    output[0x128..0x154].copy_from_slice(&destination[0x128..0x154]);
    output[0x15c..0x160].copy_from_slice(&destination[0x15c..0x160]);
    if source_story.story == story_payload {
        let actual_end = word(source, 0x168) as usize;
        output.extend_from_slice(&source[HEADER_SIZE..actual_end - TAG_SIZE]);
    } else {
        write_payload(parameters, &mut output, story_payload)?;
    }
    let checksum = header_checksum(&output[..HEADER_SIZE]);
    output[HEADER_CHECKSUM..HEADER_CHECKSUM + 4].copy_from_slice(&checksum.to_le_bytes());
    let integrity = tag(parameters, &output);
    output.extend_from_slice(&integrity);
    let sidecar = xbox_sidecar(&output);
    let verified = decode(parameters, &output, 2)?;
    let slot = super::xbox_slot(&output, &sidecar)?;
    if verified.story != story_payload
        || slot.name != destination_slot.name
        || slot.autosave != destination_slot.autosave
        || slot.when != source_story.slot.when
        || slot.mission != source_story.slot.mission
        || slot.percent != source_story.slot.percent
    {
        return Err("The converted Xbox story slot failed verification.".into());
    }
    Ok((output, sidecar, slot))
}

/// Preserve the authenticated compressed story verbatim and change only the slot envelope.
pub(crate) fn manual_copy(
    parameters: &Parameters, native: &[u8], header: &[u8], index: u32,
) -> Result<(Vec<u8>, [u8; super::SIDECAR_SIZE], StorySlot), String> {
    let source = super::xbox_slot(native, header)?;
    if !source.autosave || index >= 15 { return Err("Choose an autosave and a free manual slot.".into()); }
    let original = decode(parameters, native, 2)?;
    let mut output = native[..native.len()-TAG_SIZE].to_vec();
    let name = format!("SARC{index:04}");
    output[0x128..0x154].fill(0);
    output[0x128..0x130].copy_from_slice(name.as_bytes());
    output[0x15c..0x160].copy_from_slice(&index.to_le_bytes());
    let title = source.mission.strip_prefix("(Autosave) ").unwrap_or(&source.mission);
    output[0x28..0x128].fill(0);
    for (dst,ch) in output[0x28..0x128].chunks_exact_mut(2).zip(title.encode_utf16()) {
        dst.copy_from_slice(&ch.to_le_bytes());
    }
    let sum = header_checksum(&output[..HEADER_SIZE]);
    output[HEADER_CHECKSUM..HEADER_CHECKSUM+4].copy_from_slice(&sum.to_le_bytes());
    output.extend(tag(parameters,&output));
    let header = xbox_sidecar(&output);
    let slot = super::xbox_slot(&output,&header)?;
    if slot.autosave || slot.name!=name || slot.mission!=title || slot.percent!=source.percent
        || slot.when!=source.when || decode(parameters,&output,2)?.story != original.story {
        return Err("Manual copy failed story verification.".into());
    }
    Ok((output,header,slot))
}

pub(crate) fn replace_xbox_story(
    parameters: &Parameters,
    native: &[u8],
    sidecar: &[u8],
    payload: &[u8],
) -> Result<(Vec<u8>, [u8; super::SIDECAR_SIZE], StorySlot), String> {
    let original_slot = super::xbox_slot(native, sidecar)?;
    let original = decode(parameters, native, 2)?;
    if original.story == payload {
        return Err("The readable story copy has no changes to write.".into());
    }
    let mut output = native[..HEADER_SIZE].to_vec();
    write_payload(parameters, &mut output, payload)?;
    let checksum = header_checksum(&output[..HEADER_SIZE]);
    output[HEADER_CHECKSUM..HEADER_CHECKSUM + 4].copy_from_slice(&checksum.to_le_bytes());
    let integrity = tag(parameters, &output);
    output.extend_from_slice(&integrity);
    let sidecar = xbox_sidecar(&output);
    let verified = decode(parameters, &output, 2)?;
    let slot = super::xbox_slot(&output, &sidecar)?;
    if verified.story != payload || slot != original_slot {
        return Err("The edited Xbox story copy failed verification.".into());
    }
    Ok((output, sidecar, slot))
}

fn write_payload(
    parameters: &Parameters,
    container: &mut Vec<u8>,
    payload: &[u8],
) -> Result<(), String> {
    Save::load(payload)?;
    let mut compressed = encode_lz4(payload);
    let length = compressed.len();
    let padding = 16 - length % 16;
    compressed.resize(length + padding, padding as u8);
    let stored = HEADER_SIZE + compressed.len() + TAG_SIZE;
    if stored as u64 > MAX_CONTAINER {
        return Err("The story copy exceeds the supported ASAV size.".into());
    }
    Aes::open(&parameters.key)?.apply_ctr(parameters.counter, &mut compressed)?;
    container[0x18..0x1c].copy_from_slice(&((HEADER_SIZE + length) as u32).to_le_bytes());
    container[0x1c..0x20].copy_from_slice(&((HEADER_SIZE + payload.len()) as u32).to_le_bytes());
    container[0x168..0x16c].copy_from_slice(&(stored as u32).to_le_bytes());
    container.extend_from_slice(&compressed);
    Ok(())
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use sha2::{Digest, Sha256};

    fn hex<const N: usize>(value: &str) -> [u8; N] {
        let mut bytes = [0; N];
        assert_eq!(value.len(), N * 2);
        for (i, byte) in bytes.iter_mut().enumerate() {
            *byte = u8::from_str_radix(&value[i * 2..i * 2 + 2], 16).unwrap();
        }
        bytes
    }

    fn state_after(block: &[u8; 64]) -> [u32; 8] {
        let mut state = [
            0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab,
            0x5be0cd19,
        ];
        sha2::compress256(
            &mut state,
            std::slice::from_ref(sha2::digest::generic_array::GenericArray::from_slice(block)),
        );
        state
    }

    pub(crate) fn sample_parameters() -> Parameters {
        Parameters {
            key: [0x34; 32],
            counter: [0x51; 16],
            inner: state_after(&[0x36; 64]),
            outer: state_after(&[0x5c; 64]),
        }
    }

    pub(crate) fn sample_container(
        parameters: &Parameters,
        platform: u32,
        index: u32,
        story: &[u8],
    ) -> Vec<u8> {
        let (mut out, _) = super::super::fixture(index);
        out.truncate(HEADER_SIZE);
        out[4..8].copy_from_slice(&platform.to_le_bytes());
        write_payload(parameters, &mut out, story).unwrap();
        let checksum = header_checksum(&out[..HEADER_SIZE]);
        out[HEADER_CHECKSUM..HEADER_CHECKSUM + 4].copy_from_slice(&checksum.to_le_bytes());
        out.extend(tag(parameters, &out));
        out
    }

    #[test]
    fn asymmetric_lz4_matches_respect_lengths_and_overlapping_offsets() {
        let compressed = [0x13, b'A', 1, 0, 0x50, b'B', b'C', b'D', b'E', b'F'];
        assert_eq!(decode_lz4(&compressed, 13).unwrap(), b"AAAAAAAABCDEF");
        assert!(decode_lz4(&compressed, 12).is_none());
        let mut zero_distance = compressed;
        zero_distance[2] = 0;
        assert!(decode_lz4(&zero_distance, 13).is_none());
        assert!(decode_lz4(&compressed[..9], 13).is_none());
        let data = include_bytes!("../fixtures/world-story.jsav");
        assert_eq!(decode_lz4(&encode_lz4(data), data.len()).unwrap(), data);
        assert!(encode_lz4(data).len() < data.len());
    }

    #[test]
    fn aes_counter_and_sha_continuation_match_independent_vectors() {
        // NIST SP 800-38A Appendix F.5.5, including the carry into block two.
        let key = hex("603deb1015ca71be2b73aef0857d77811f352c073b6108d72d9810a30914dff4");
        let counter = hex("f0f1f2f3f4f5f6f7f8f9fafbfcfdfeff");
        let mut data: [u8; 32] =
            hex("6bc1bee22e409f96e93d7e117393172aae2d8a571e03ac9c9eb76fac45af8e51");
        Aes::open(&key)
            .unwrap()
            .apply_ctr(counter, &mut data)
            .unwrap();
        assert_eq!(
            data,
            hex("601ec313775789a5b7a7f504bbf3d228f443e3ca4d62b59aca84e990cacaf5c5")
        );
        for length in [0, 1, 55, 56, 63, 64, 65, 257] {
            let prefix = [0x36; 64];
            let message = vec![0xa1; length];
            let mut complete = prefix.to_vec();
            complete.extend(&message);
            assert_eq!(
                sha256_after_prefix(state_after(&prefix), &message).as_slice(),
                Sha256::digest(complete).as_slice()
            );
        }
    }

    #[test]
    fn converts_both_xbox_slot_kinds_and_reopens_edited_story_data() {
        let parameters = sample_parameters();
        let original = include_bytes!("../fixtures/world-story.jsav");
        let edited = include_bytes!("../fixtures/garage-story.jsav");
        let source = sample_container(&parameters, 1, 12, original);
        for index in [13, 15] {
            let destination = sample_container(&parameters, 2, index, original);
            let header = xbox_sidecar(&destination);
            let (copy, sidecar, slot) =
                to_xbox(&parameters, &source, edited, &destination, &header).unwrap();
            assert_eq!(slot.name, format!("SARC{index:04}"));
            assert_eq!(slot.autosave, index == 15);
            assert_eq!(super::super::xbox_slot(&copy, &sidecar).unwrap(), slot);
            assert_eq!(decode(&parameters, &copy, 2).unwrap().story, edited);
            let (unchanged, _, _) =
                to_xbox(&parameters, &source, original, &destination, &header).unwrap();
            assert_eq!(
                source[HEADER_SIZE..source.len() - 32],
                unchanged[HEADER_SIZE..unchanged.len() - 32]
            );
            let mut damaged = copy;
            damaged[HEADER_SIZE + 9] ^= 1;
            assert!(decode(&parameters, &damaged, 2).is_err());
        }
    }

    #[test]
    fn reads_only_explicit_parameter_data() {
        let literals = format!(
            "\nSAVE_KEY = bytes.fromhex(\"{}\")\nINITIAL_COUNTER = bytes.fromhex(\"{}\")\nINNER_STATE = (0x01,0x02,0x03,0x04,0x05,0x06,0x07,0x08,)\nOUTER_STATE = (0x09,0x0a,0x0b,0x0c,0x0d,0x0e,0x0f,0x10,)\n",
            "12".repeat(32),
            "34".repeat(16),
        );
        let parsed = Parameters::read_assignments(&literals).unwrap();
        assert_eq!(parsed.key, [0x12; 32]);
        assert_eq!(parsed.counter, [0x34; 16]);
        assert_eq!(parsed.outer, [9, 10, 11, 12, 13, 14, 15, 16]);
        let temp = tempfile::tempdir().unwrap();
        let unverified = temp.path().join("other.py");
        std::fs::write(&unverified, literals).unwrap();
        assert!(Parameters::read(&unverified).is_err());
        let data = temp.path().join("params.json");
        std::fs::write(&data, serde_json::to_vec(&serde_json::json!({
            "key": parsed.key, "counter": parsed.counter, "inner": parsed.inner, "outer": parsed.outer
        })).unwrap()).unwrap();
        assert_eq!(Parameters::read(&data).unwrap().key, parsed.key);
    }
}
