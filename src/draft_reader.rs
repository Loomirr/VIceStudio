//! Standalone Rust decoder for the source-menu index. The editor owns the writer.

#[derive(Debug)]
pub struct ModelMenu {
    pub model: u32,
    pub configurations: Vec<(u32, u32)>,
    pub additions: Vec<u32>,
    pub pools: Vec<u32>,
}

#[derive(Debug)]
pub struct SourceMenus {
    pub slots: Vec<u32>,
    pub typed_parts: Vec<(u32, u32)>,
    pub item_bindings: Vec<(u32, Vec<u32>)>,
    pub pools: Vec<(u32, Vec<u32>)>,
    pub models: Vec<ModelMenu>,
}

type DecodeResult<T> = Result<T, &'static str>;

struct Input<'a>(&'a [u8]);

impl Input<'_> {
    fn u32(&mut self) -> DecodeResult<u32> {
        let (value, trailing) = self.0.split_at_checked(4).ok_or("truncated fixed ID")?;
        self.0 = trailing;
        Ok(u32::from_le_bytes(value.try_into().map_err(|_| "fixed ID width")?))
    }

    fn var(&mut self) -> DecodeResult<u32> {
        let mut result = 0;
        for position in 0..5 {
            let (&byte, trailing) = self.0.split_first().ok_or("truncated varint")?;
            self.0 = trailing;
            if position == 4 && byte > 15 {
                return Err("varint exceeds 32 bits");
            }
            result |= u32::from(byte & 127) << (position * 7);
            if byte < 128 {
                if position > 0 && byte == 0 {
                    return Err("noncanonical varint");
                }
                return Ok(result);
            }
        }
        Err("unterminated varint")
    }

    fn count(&mut self, minimum_bytes: usize) -> DecodeResult<usize> {
        let count = self.var()? as usize;
        if count > self.0.len() / minimum_bytes {
            return Err("table length exceeds remaining bytes");
        }
        Ok(count)
    }

    fn ids(&mut self, upper: usize) -> DecodeResult<Vec<u32>> {
        let count = self.count(1)?;
        let mut result = Vec::with_capacity(count);
        let mut prior = 0u32;
        for index in 0..count {
            let delta = self.var()?;
            prior = prior.checked_add(delta).ok_or("ordinal overflow")?;
            if prior as usize >= upper || (index != 0 && delta == 0) {
                return Err("invalid or repeated choice ordinal");
            }
            result.push(prior);
        }
        Ok(result)
    }
}

impl SourceMenus {
    pub fn decode(raw: &[u8]) -> DecodeResult<Self> {
        let mut input = Input(raw.strip_prefix(b"VDRAFT01").ok_or("unknown source menu format")?);
        let slot_count = input.count(4)?;
        let slots: Vec<u32> = (0..slot_count).map(|_| input.u32()).collect::<DecodeResult<_>>()?;
        if slots.windows(2).any(|pair| pair[0] >= pair[1]) {
            return Err("slot table must be strictly ordered");
        }
        let mut word = 0u32;
        let part_count = input.count(2)?;
        let mut typed_parts = Vec::with_capacity(part_count);
        for _ in 0..part_count {
            word = word.checked_add(input.var()?).ok_or("part ID overflow")?;
            let slot = input.var()?;
            if word == 0 || slot as usize >= slot_count
                || typed_parts.last().is_some_and(|&previous| previous >= (word, slot))
            {
                return Err("invalid or unordered component-slot identity");
            }
            typed_parts.push((word, slot));
        }
        let mut item = 0u32;
        let item_count = input.count(2)?;
        let mut item_bindings = Vec::with_capacity(item_count);
        for _ in 0..item_count {
            let delta = input.var()?;
            if delta == 0 {
                return Err("duplicate item binding");
            }
            item = item.checked_add(delta).ok_or("child item overflow")?;
            item_bindings.push((item, input.ids(typed_parts.len())?));
        }
        let pool_count = input.count(2)?;
        let mut pools = Vec::with_capacity(pool_count);
        for _ in 0..pool_count {
            let slot = input.var()?;
            let parts = input.ids(typed_parts.len())?;
            if slot as usize >= slot_count || parts.iter().any(|&i| typed_parts[i as usize].1 != slot) {
                return Err("shared pool references another slot");
            }
            pools.push((slot, parts));
        }
        let model_count = input.count(7)?;
        let mut models: Vec<ModelMenu> = Vec::with_capacity(model_count);
        for _ in 0..model_count {
            let model = input.u32()?;
            if model == 0 || models.last().is_some_and(|previous| previous.model >= model) {
                return Err("unordered or duplicate model identity");
            }
            let count = input.count(8)?;
            let configurations: Vec<_> = (0..count)
                .map(|_| Ok((input.u32()?, input.u32()?)))
                .collect::<DecodeResult<_>>()?;
            if configurations.is_empty() || configurations.windows(2).any(|pair| pair[0] >= pair[1]) {
                return Err("missing or unordered configuration choices");
            }
            models.push(ModelMenu { model, configurations, additions: input.ids(typed_parts.len())?, pools: input.ids(pools.len())? });
        }
        if !input.0.is_empty() {
            return Err("trailing source-menu bytes");
        }
        Ok(Self { slots, typed_parts, item_bindings, pools, models })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const BUNDLE: &[u8] = include_bytes!("../assets/native-draft-menu.bin");

    #[test]
    fn source_bundle_has_exact_configuration_keys_and_ordinals() {
        let menu = SourceMenus::decode(BUNDLE).unwrap();
        assert_eq!(menu.models.len(), 311);
        assert_eq!(menu.models.iter().map(|row| row.configurations.len()).sum::<usize>(), 3772);
        assert_eq!(menu.pools.len(), 20);
        let tempesta = menu.models.iter().find(|row| row.model == 0x1044926f).unwrap();
        assert!(tempesta.configurations.contains(&(0xbadbdc96, 0x1f500350)));
        let multi_slots: Vec<_> = menu.typed_parts.iter().filter(|row| row.0 == 0x2b5aa90b).collect();
        assert_eq!(multi_slots.len(), 2);
        assert_ne!(multi_slots[0].1, multi_slots[1].1);
    }

    #[test]
    fn malformed_artifacts_fail_closed() {
        assert!(SourceMenus::decode(&BUNDLE[..BUNDLE.len() - 1]).is_err());
        assert!(SourceMenus::decode(&BUNDLE[1..]).is_err());
        let mut extended = BUNDLE.to_vec();
        extended.push(0);
        assert!(SourceMenus::decode(&extended).is_err());
        let malformed = [b"VDRAFT01".as_slice(), &[0xff, 0xff, 0xff, 0xff, 0x10]].concat();
        assert!(SourceMenus::decode(&malformed).is_err());
    }
}
