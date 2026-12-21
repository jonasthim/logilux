//! Stored format-7 PRO X Superlight 2 sensitivity and link-specific rates.
#[cfg(feature = "desktop")]
use super::ScalarLimits;
use super::{Backup, ScalarSensitivity, crc, encode_hex, writing};
use crate::error::{Error, Result};
use serde::{Deserialize, Serialize};

pub(crate) const RATES: [u16; 7] = [125, 250, 500, 1000, 2000, 4000, 8000];
pub(crate) const MIN_DPI: u16 = 100;
pub(crate) const MAX_DPI: u16 = 32_000;
pub(crate) const DPI_STEP: u16 = 50;

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DpiStage {
    pub x: u16,
    pub y: u16,
    pub lift_off: u8,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BunnyHopping {
    Unset,
    Off,
    TimeoutMs(u16),
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Sensitivity {
    pub wireless_hz: u16,
    pub wired_hz: u16,
    pub default_stage: u8,
    pub shift_stage: u8,
    pub stages: [Option<DpiStage>; 5],
    /// An erased byte is Unset; None preserves an unrecognized original.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bunny_hopping: Option<BunnyHopping>,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum StoredSensitivity {
    Advanced(Sensitivity),
    Scalar(ScalarSensitivity),
}

impl StoredSensitivity {
    #[cfg(feature = "desktop")]
    pub(crate) fn validate(&self, limits: Option<&ScalarLimits>) -> Result<()> {
        match self {
            Self::Advanced(value) => value.validate(),
            Self::Scalar(value) => value.validate(limits.ok_or_else(invalid)?),
        }
    }
}

impl From<Sensitivity> for StoredSensitivity {
    fn from(value: Sensitivity) -> Self {
        Self::Advanced(value)
    }
}

impl Sensitivity {
    pub(crate) fn validate(&self) -> Result<()> {
        let dpi =
            |value: u16| (MIN_DPI..=MAX_DPI).contains(&value) && value.is_multiple_of(DPI_STEP);
        let active = |index: u8| {
            self.stages
                .get(usize::from(index))
                .is_some_and(Option::is_some)
        };
        if !RATES.contains(&self.wireless_hz)
            || !RATES[..4].contains(&self.wired_hz)
            || self
                .stages
                .iter()
                .flatten()
                .any(|stage| !dpi(stage.x) || !dpi(stage.y) || !(1..=3).contains(&stage.lift_off))
            || !active(self.default_stage)
            || !active(self.shift_stage)
        {
            return Err(Error::Protocol("Choose DPI values from 100 to 32000 in steps of 50, active default and shift stages, and supported polling rates.".into()));
        }
        if let Some(BunnyHopping::TimeoutMs(ms)) = self.bunny_hopping
            && (!(100..=1000).contains(&ms) || !ms.is_multiple_of(10))
        {
            return Err(Error::Protocol(
                "Choose bunny hopping off or a timeout from 100 to 1000 ms in steps of 10.".into(),
            ));
        }
        Ok(())
    }

    fn decode(bytes: &[u8]) -> Option<Self> {
        let settings = bytes.get(..0x1d)?;
        let mut stages = [None; 5];
        for (stage, raw) in stages
            .iter_mut()
            .zip(settings[4..].as_chunks::<5>().0.iter())
        {
            let x = u16::from_le_bytes([raw[0], raw[1]]);
            let y = u16::from_le_bytes([raw[2], raw[3]]);
            if [x, y, u16::from(raw[4])] == [0; 3] {
                continue;
            }
            *stage = Some(DpiStage {
                x,
                y,
                lift_off: raw[4],
            });
        }
        let value = Self {
            wireless_hz: *RATES.get(usize::from(settings[0]))?,
            wired_hz: *RATES.get(usize::from(settings[1]))?,
            default_stage: settings[2],
            shift_stage: settings[3],
            stages,
            bunny_hopping: match bytes.get(0x25).copied()? {
                0xff => Some(BunnyHopping::Unset),
                0 => Some(BunnyHopping::Off),
                raw @ 10..=100 => Some(BunnyHopping::TimeoutMs(u16::from(raw) * 10)),
                _ => None,
            },
        };
        value.validate().ok()?;
        Some(value)
    }

    fn encode(&self, bytes: &mut [u8]) -> Result<()> {
        self.validate()?;
        let settings = bytes.get_mut(..0x1d).ok_or_else(invalid)?;
        settings[0] = RATES
            .iter()
            .position(|rate| *rate == self.wireless_hz)
            .unwrap() as u8;
        settings[1] = RATES
            .iter()
            .position(|rate| *rate == self.wired_hz)
            .unwrap() as u8;
        settings[2] = self.default_stage;
        settings[3] = self.shift_stage;
        for (stage, raw) in self
            .stages
            .iter()
            .zip(settings[4..].as_chunks_mut::<5>().0.iter_mut())
        {
            match stage {
                None => raw.fill(0),
                Some(stage) => {
                    raw[..2].copy_from_slice(&stage.x.to_le_bytes());
                    raw[2..4].copy_from_slice(&stage.y.to_le_bytes());
                    raw[4] = stage.lift_off;
                }
            }
        }
        let timeout = match self.bunny_hopping {
            Some(BunnyHopping::Off) => Some(0),
            Some(BunnyHopping::TimeoutMs(ms)) => Some((ms / 10) as u8),
            Some(BunnyHopping::Unset) | None => None,
        };
        if let Some(raw) = timeout {
            *bytes.get_mut(0x25).ok_or_else(invalid)? = raw;
        }
        Ok(())
    }
}

fn invalid() -> Error {
    Error::Unavailable(
        "The stored sensitivity format or values are not verified for this mouse.".into(),
    )
}

impl Backup {
    #[cfg(feature = "desktop")]
    pub(crate) fn stored_sensitivity(&self, slot: u8) -> Option<StoredSensitivity> {
        self.sensitivity(slot)
            .map(StoredSensitivity::Advanced)
            .or_else(|| self.scalar_sensitivity(slot).map(StoredSensitivity::Scalar))
    }

    pub(super) fn edit_stored_sensitivity(
        &self,
        slot: u8,
        value: &StoredSensitivity,
    ) -> Result<Self> {
        match value {
            StoredSensitivity::Advanced(value) => self.edit_sensitivity(slot, value),
            StoredSensitivity::Scalar(value) => self.edit_scalar_sensitivity(slot, value),
        }
    }

    pub(crate) fn sensitivity(&self, slot: u8) -> Option<Sensitivity> {
        if self.model_id != writing::MODEL
            || self.profile_format != 7
            || usize::from(self.sector_size) != writing::SECTOR_SIZE
        {
            return None;
        }
        let (_, bytes) = self.verified_profile_sector(slot).ok()?;
        Sensitivity::decode(&bytes)
    }

    pub(crate) fn edit_sensitivity(&self, slot: u8, value: &Sensitivity) -> Result<Self> {
        // Never normalize a sector whose original sensitivity layout is unknown.
        let original = self.sensitivity(slot).ok_or_else(invalid)?;
        if original.bunny_hopping.is_none() && value.bunny_hopping.is_some() {
            return Err(Error::Unavailable(
                "The original bunny-hopping timeout is unknown.".into(),
            ));
        }
        if value.bunny_hopping == Some(BunnyHopping::Unset)
            && original.bunny_hopping != Some(BunnyHopping::Unset)
        {
            return Err(Error::Unavailable(
                "Use Off to disable a configured bunny-hopping timeout.".into(),
            ));
        }
        let (index, mut bytes) = self.verified_profile_sector(slot)?;
        let (payload, checksum) = bytes.split_last_chunk_mut::<2>().ok_or_else(invalid)?;
        value.encode(payload)?;
        *checksum = crc(payload).to_be_bytes();
        let mut edited = self.clone();
        edited.profiles[index].data_hex = encode_hex(&bytes);
        Ok(edited)
    }
}
