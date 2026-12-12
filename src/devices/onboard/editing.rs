use super::{
    ALTERNATE_BUTTONS_OFFSET, BUTTON_RECORD_SIZE, Backup, DIRECTORY, check_crc, crc, encode_hex,
    shifted_buttons,
};
use crate::error::{Error, Result};
use std::collections::BTreeMap;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct GShiftAction([u8; BUTTON_RECORD_SIZE]);

pub(crate) const G_SHIFT_ACTIONS: &[(&str, GShiftAction)] = &[
    ("No action", GShiftAction([0x80, 0x00, 0xff, 0xff])),
    ("Left click", GShiftAction([0x80, 0x01, 0x00, 0x01])),
    ("Right click", GShiftAction([0x80, 0x01, 0x00, 0x02])),
    ("Middle click", GShiftAction([0x80, 0x01, 0x00, 0x04])),
    ("Back", GShiftAction([0x80, 0x01, 0x00, 0x08])),
    ("Forward", GShiftAction([0x80, 0x01, 0x00, 0x10])),
    ("Next track", GShiftAction([0x80, 0x03, 0x00, 0xb5])),
    ("Previous track", GShiftAction([0x80, 0x03, 0x00, 0xb6])),
    ("Play/Pause", GShiftAction([0x80, 0x03, 0x00, 0xcd])),
    ("Mute", GShiftAction([0x80, 0x03, 0x00, 0xe2])),
    ("Volume up", GShiftAction([0x80, 0x03, 0x00, 0xe9])),
    ("Volume down", GShiftAction([0x80, 0x03, 0x00, 0xea])),
    ("DPI Shift", GShiftAction([0x90, 0x07, 0xff, 0x00])),
];

impl GShiftAction {
    pub(crate) fn matches_record(self, record: [u8; BUTTON_RECORD_SIZE]) -> bool {
        self.0 == record
    }
}

impl Backup {
    /// Derive an edited copy from a verified read. The live backup remains the baseline.
    pub(crate) fn edit_g_shift(
        &self,
        slot: u8,
        edits: &BTreeMap<u8, GShiftAction>,
    ) -> Result<Self> {
        let invalid =
            || Error::Protocol("The G-SHIFT draft needs a fresh onboard profile read.".into());
        if self.schema_version != 1
            || self.memory_model != 1
            || !matches!(self.profile_format, 1..=5)
        {
            return Err(invalid());
        }
        let mut edited = self.clone();
        let size = usize::from(self.sector_size);
        if !(16..=1024).contains(&size) {
            return Err(invalid());
        }
        let directory = decode_sector(&self.directory_hex, size).ok_or_else(invalid)?;
        check_crc(DIRECTORY, &directory)?;
        let position = usize::from(slot.checked_sub(1).ok_or_else(invalid)?) * 4;
        let entry = directory[..size - 2]
            .get(position..position + 4)
            .ok_or_else(invalid)?;
        let sector = edited
            .profiles
            .iter_mut()
            .find(|sector| sector.slot == slot)
            .ok_or_else(invalid)?;
        let stored = sector.g_shift.as_ref().ok_or_else(invalid)?;
        let count = stored.alternate_actions.len();
        let [high, low] = sector.address.to_be_bytes();
        if !(1..=16).contains(&count)
            || matches!(sector.address, DIRECTORY | 0xffff)
            || entry[..3] != [high, low, sector.flag]
        {
            return Err(invalid());
        }
        let mut bytes = decode_sector(&sector.data_hex, size).ok_or_else(invalid)?;
        check_crc(sector.address, &bytes)?;
        if shifted_buttons(&bytes, count).as_ref() != Some(stored) {
            return Err(invalid());
        }

        let (payload, checksum) = bytes.split_last_chunk_mut::<2>().ok_or_else(invalid)?;
        let table = &mut payload
            [ALTERNATE_BUTTONS_OFFSET..ALTERNATE_BUTTONS_OFFSET + count * BUTTON_RECORD_SIZE];
        let (records, _) = table.as_chunks_mut::<BUTTON_RECORD_SIZE>();
        for (&button, action) in edits {
            let record = button
                .checked_sub(1)
                .and_then(|index| records.get_mut(usize::from(index)))
                .ok_or_else(|| {
                    Error::Protocol(format!(
                        "G-SHIFT button slot {button} is outside this profile."
                    ))
                })?;
            *record = action.0;
        }
        *checksum = crc(payload).to_be_bytes();
        sector.g_shift = shifted_buttons(&bytes, count);
        sector.data_hex = encode_hex(&bytes);
        Ok(edited)
    }
}

fn decode_sector(hex: &str, size: usize) -> Option<Vec<u8>> {
    if hex.len() != 2 * size || !hex.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return None;
    }
    let (pairs, _) = hex.as_bytes().as_chunks::<2>();
    pairs
        .iter()
        .map(|pair| {
            std::str::from_utf8(pair)
                .ok()
                .and_then(|hex| u8::from_str_radix(hex, 16).ok())
        })
        .collect()
}
