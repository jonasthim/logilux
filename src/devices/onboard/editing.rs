use super::{BUTTON_RECORD_SIZE, Backup, ButtonTables, DIRECTORY, check_crc, crc, encode_hex};
use crate::error::{Error, Result};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Clone, Copy, Debug, Deserialize, Eq, Ord, PartialEq, PartialOrd, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ButtonLayer {
    Normal,
    Alternate,
}

pub(crate) type GShiftEdits = BTreeMap<(ButtonLayer, u8), GShiftAction>;

pub(crate) const G_SHIFT_TRIGGER: GShiftAction = GShiftAction([0x90, 0x0b, 0xff, 0x00]);

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(transparent)]
pub struct GShiftAction([u8; BUTTON_RECORD_SIZE]);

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

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct ShiftEdit {
    pub layer: ButtonLayer,
    pub button: u8,
    pub action: GShiftAction,
}

pub(super) fn validate_write_edits(edits: Vec<ShiftEdit>, count: u8) -> Result<GShiftEdits> {
    if edits.len() > 2 * usize::from(count) {
        return Err(invalid());
    }
    let mut validated = GShiftEdits::new();
    for edit in edits {
        let known_action = edit.action == G_SHIFT_TRIGGER
            || G_SHIFT_ACTIONS
                .iter()
                .any(|(_, action)| *action == edit.action);
        if !known_action
            || !(1..=count).contains(&edit.button)
            || validated
                .insert((edit.layer, edit.button), edit.action)
                .is_some()
        {
            return Err(Error::Protocol(
                "Invalid G-SHIFT action or duplicate button edit".into(),
            ));
        }
    }
    Ok(validated)
}

struct VerifiedSector {
    index: usize,
    tables: ButtonTables,
    count: usize,
    bytes: Vec<u8>,
}

impl Backup {
    #[cfg(feature = "desktop")]
    pub(crate) fn g_shift_normal_actions(&self, slot: u8) -> Result<Vec<[u8; BUTTON_RECORD_SIZE]>> {
        let VerifiedSector {
            tables,
            count,
            bytes,
            ..
        } = self.verified_shift_sector(slot)?;
        let table = &bytes[tables.normal..tables.normal + count * BUTTON_RECORD_SIZE];
        Ok(table.as_chunks::<BUTTON_RECORD_SIZE>().0.to_vec())
    }

    /// Derive an edited copy from a verified read. The live backup remains the baseline.
    pub(crate) fn edit_g_shift(&self, slot: u8, edits: &GShiftEdits) -> Result<Self> {
        let VerifiedSector {
            index,
            tables,
            count,
            mut bytes,
        } = self.verified_shift_sector(slot)?;
        let (payload, checksum) = bytes.split_last_chunk_mut::<2>().ok_or_else(invalid)?;
        for (&(layer, button), action) in edits {
            let start = match layer {
                ButtonLayer::Normal => tables.normal,
                ButtonLayer::Alternate => tables.alternate,
            };
            let table = &mut payload[start..start + count * BUTTON_RECORD_SIZE];
            let (records, _) = table.as_chunks_mut::<BUTTON_RECORD_SIZE>();
            let record = button
                .checked_sub(1)
                .and_then(|index| records.get_mut(usize::from(index)))
                .ok_or_else(|| {
                    Error::Protocol(format!(
                        "G-SHIFT button slot {button} is outside this profile."
                    ))
                })?;
            let trigger_edit = action == &G_SHIFT_TRIGGER;
            let is_trigger = super::is_g_shift_trigger(*record);
            if (trigger_edit && layer == ButtonLayer::Alternate)
                || (layer == ButtonLayer::Normal
                    && !trigger_edit
                    && !is_trigger
                    && !action.matches_record(*record))
            {
                return Err(Error::Protocol(
                    "This action cannot be used in the selected G-SHIFT layer.".into(),
                ));
            }
            // Preserve model-specific bytes when the stored record already activates G-SHIFT.
            if !trigger_edit || !is_trigger {
                *record = action.0;
            }
        }
        *checksum = crc(payload).to_be_bytes();
        let mut edited = self.clone();
        let sector = &mut edited.profiles[index];
        sector.g_shift = tables.shifted_buttons(&bytes, count);
        sector.data_hex = encode_hex(&bytes);
        Ok(edited)
    }

    pub(super) fn verified_profile_sector(&self, slot: u8) -> Result<(usize, Vec<u8>)> {
        if self.schema_version != 1 || self.memory_model != 1 {
            return Err(invalid());
        }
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
        let index = self
            .profiles
            .iter()
            .position(|sector| sector.slot == slot)
            .ok_or_else(invalid)?;
        let sector = &self.profiles[index];
        let [high, low] = sector.address.to_be_bytes();
        if matches!(sector.address, DIRECTORY | 0xffff) || entry[..3] != [high, low, sector.flag] {
            return Err(invalid());
        }
        let bytes = decode_sector(&sector.data_hex, size).ok_or_else(invalid)?;
        check_crc(sector.address, &bytes)?;
        Ok((index, bytes))
    }

    fn verified_shift_sector(&self, slot: u8) -> Result<VerifiedSector> {
        let (index, bytes) = self.verified_profile_sector(slot)?;
        let tables = ButtonTables::for_profile_format(self.profile_format).ok_or_else(invalid)?;
        let stored = self.profiles[index].g_shift.as_ref().ok_or_else(invalid)?;
        let count = stored.alternate_actions.len();
        if tables.shifted_buttons(&bytes, count).as_ref() != Some(stored) {
            return Err(invalid());
        }
        Ok(VerifiedSector {
            index,
            tables,
            count,
            bytes,
        })
    }

    pub(crate) fn edit_profile(
        &self,
        slot: u8,
        edits: &GShiftEdits,
        sensitivity: Option<&super::StoredSensitivity>,
        name: Option<&str>,
    ) -> Result<Self> {
        let edited = if edits.is_empty() {
            self.clone()
        } else {
            self.edit_g_shift(slot, edits)?
        };
        let edited = match sensitivity {
            Some(value) => edited.edit_stored_sensitivity(slot, value)?,
            None => edited,
        };
        match name {
            Some(name) => edited.edit_profile_name(slot, name),
            None => Ok(edited),
        }
    }
}

fn invalid() -> Error {
    Error::Protocol("The G-SHIFT draft needs a fresh onboard profile read.".into())
}

pub(super) fn decode_sector(hex: &str, size: usize) -> Option<Vec<u8>> {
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
