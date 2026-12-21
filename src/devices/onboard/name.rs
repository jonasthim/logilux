//! Stored profile names, independently recovered at offset 0xa0.
use super::{Backup, crc, encode_hex, writing};
use crate::error::{Error, Result};

const REGION: std::ops::Range<usize> = 0xa0..0xd0;
const MAX_NAME_CHARS: usize = 23;

fn valid_char(character: char) -> bool {
    u32::from(character) <= 0xffff
        && !character.is_control()
        && !matches!(character, '\u{fffe}' | '\u{ffff}')
}

pub(crate) fn validate_profile_name(name: &str) -> Result<()> {
    if name.trim().is_empty()
        || name.chars().count() > MAX_NAME_CHARS
        || !name.chars().all(valid_char)
    {
        return Err(Error::Protocol(
            "Enter a profile name with 1 to 23 basic Unicode characters.".into(),
        ));
    }
    Ok(())
}

fn decode(region: &[u8]) -> Option<String> {
    if region.iter().all(|&byte| byte == 0xff) {
        return Some(String::new());
    }
    let units: Vec<_> = region
        .as_chunks::<2>()
        .0
        .iter()
        .map(|&pair| u16::from_le_bytes(pair))
        .collect();
    let end = units.iter().position(|&unit| unit == 0)?;
    if units[end..].iter().any(|&unit| unit != 0) {
        return None;
    }
    let name = String::from_utf16(&units[..end]).ok()?;
    if name.chars().all(valid_char) {
        Some(name)
    } else {
        None
    }
}

impl Backup {
    pub(crate) fn profile_name(&self, slot: u8) -> Option<String> {
        let format7_name_layout = self.model_id == writing::MODEL
            && self.profile_format == 7
            && usize::from(self.sector_size) == writing::SECTOR_SIZE;
        if !format7_name_layout && writing::layout_for(self).is_none() {
            return None;
        }
        let (_, bytes) = self.verified_profile_sector(slot).ok()?;
        decode(bytes.get(REGION)?)
    }

    pub(crate) fn edit_profile_name(&self, slot: u8, name: &str) -> Result<Self> {
        validate_profile_name(name)?;
        self.profile_name(slot).ok_or_else(|| {
            Error::Unavailable("The original onboard name format is unknown.".into())
        })?;
        let (index, mut bytes) = self.verified_profile_sector(slot)?;
        let (payload, checksum) = bytes
            .split_last_chunk_mut::<2>()
            .ok_or_else(|| Error::Protocol("Incomplete onboard sector.".into()))?;
        let region = &mut payload[REGION];
        region.fill(0);
        for (pair, unit) in region
            .as_chunks_mut::<2>()
            .0
            .iter_mut()
            .zip(name.encode_utf16())
        {
            *pair = unit.to_le_bytes();
        }
        *checksum = crc(payload).to_be_bytes();
        let mut edited = self.clone();
        edited.profiles[index].data_hex = encode_hex(&bytes);
        Ok(edited)
    }
}
