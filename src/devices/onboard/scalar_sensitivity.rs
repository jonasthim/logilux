//! Stored legacy scalar DPI and USB report interval on supported wired G502s.
use super::{Backup, Hidpp, crc, encode_hex, writing};
use crate::{
    devices::transport::Transport,
    error::{Error, Result},
};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ScalarLimits {
    pub dpi: Vec<u16>,
    pub rates: Vec<u16>,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ScalarSensitivity {
    pub rate_hz: u16,
    pub default_stage: u8,
    pub shift_stage: u8,
    pub stages: [Option<u16>; 5],
}

fn report_period(hz: u16) -> Option<u8> {
    (1..=8).find(|period| 1000 / u16::from(*period) == hz)
}

fn invalid() -> Error {
    Error::Unavailable(
        "The stored scalar sensitivity layout or values are not verified for this mouse.".into(),
    )
}

impl ScalarLimits {
    pub(super) fn read<T: Transport>(client: &mut Hidpp<T>) -> Result<Option<Self>> {
        let Some(dpi) = client
            .dpi()?
            .filter(|dpi| !dpi.extended && dpi.sensor_count == 1)
        else {
            return Ok(None);
        };
        let Some(rate) = client.report_rate()?.filter(|rate| !rate.extended) else {
            return Ok(None);
        };
        let limits = Self {
            dpi: dpi.values,
            rates: rate.values,
        };
        Ok(limits.valid().then_some(limits))
    }

    fn valid(&self) -> bool {
        !self.dpi.is_empty()
            && self.dpi.iter().all(|dpi| (1..0xe000).contains(dpi))
            && self.dpi.windows(2).all(|pair| pair[0] < pair[1])
            && !self.rates.is_empty()
            && self.rates.iter().all(|&hz| report_period(hz).is_some())
    }
}

impl ScalarSensitivity {
    pub(crate) fn validate(&self, limits: &ScalarLimits) -> Result<()> {
        let active = |index: u8| {
            self.stages
                .get(usize::from(index))
                .is_some_and(Option::is_some)
        };
        if !limits.valid()
            || !limits.rates.contains(&self.rate_hz)
            || self
                .stages
                .iter()
                .flatten()
                .any(|dpi| limits.dpi.binary_search(dpi).is_err())
            || !active(self.default_stage)
            || !active(self.shift_stage)
            || self
                .stages
                .windows(2)
                .any(|pair| pair[0].is_none() && pair[1].is_some())
        {
            return Err(Error::Protocol("Choose supported DPI and polling values, consecutive enabled stages, and active default and shift stages.".into()));
        }
        Ok(())
    }

    fn decode(bytes: &[u8], limits: &ScalarLimits) -> Option<Self> {
        let settings = bytes.get(..13)?;
        let period = u16::from(settings[0]);
        if !(1..=8).contains(&period) {
            return None;
        }
        let stages = std::array::from_fn(|index| {
            let offset = 3 + 2 * index;
            let dpi = u16::from_le_bytes([settings[offset], settings[offset + 1]]);
            (!matches!(dpi, 0 | 0xffff)).then_some(dpi)
        });
        let value = Self {
            rate_hz: 1000 / period,
            default_stage: settings[1],
            shift_stage: settings[2],
            stages,
        };
        value.validate(limits).ok()?;
        Some(value)
    }

    fn encode(&self, bytes: &mut [u8], original: &Self, limits: &ScalarLimits) -> Result<()> {
        self.validate(limits)?;
        let settings = bytes.get_mut(..13).ok_or_else(invalid)?;
        settings[0] = report_period(self.rate_hz).ok_or_else(invalid)?;
        settings[1] = self.default_stage;
        settings[2] = self.shift_stage;
        for (index, stage) in self.stages.iter().enumerate() {
            if *stage != original.stages[index] {
                let offset = 3 + 2 * index;
                settings[offset..offset + 2].copy_from_slice(&stage.unwrap_or(0).to_le_bytes());
            }
        }
        Ok(())
    }
}

impl Backup {
    pub(super) fn has_scalar_layout(&self) -> bool {
        writing::layout_for(self).is_some_and(|header| matches!(header[1], 2 | 3))
    }

    pub(crate) fn scalar_sensitivity(&self, slot: u8) -> Option<ScalarSensitivity> {
        if !self.has_scalar_layout() {
            return None;
        }
        let (_, bytes) = self.verified_profile_sector(slot).ok()?;
        ScalarSensitivity::decode(&bytes, self.scalar_limits.as_ref()?)
    }

    pub(super) fn edit_scalar_sensitivity(
        &self,
        slot: u8,
        value: &ScalarSensitivity,
    ) -> Result<Self> {
        let original = self.scalar_sensitivity(slot).ok_or_else(invalid)?;
        let limits = self.scalar_limits.as_ref().ok_or_else(invalid)?;
        let (index, mut bytes) = self.verified_profile_sector(slot)?;
        let (payload, checksum) = bytes.split_last_chunk_mut::<2>().ok_or_else(invalid)?;
        value.encode(payload, &original, limits)?;
        *checksum = crc(payload).to_be_bytes();
        let mut edited = self.clone();
        edited.profiles[index].data_hex = encode_hex(&bytes);
        Ok(edited)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scalar_usb_periods_round_trip_the_live_rate_representation() {
        let limits = ScalarLimits {
            dpi: vec![800],
            rates: (1..=8).map(|period| 1000 / period).collect(),
        };
        let mut bytes = [0; 13];
        bytes[3..5].copy_from_slice(&800_u16.to_le_bytes());
        for period in 1..=8 {
            bytes[0] = period;
            let value = ScalarSensitivity::decode(&bytes, &limits).unwrap();
            assert_eq!(value.rate_hz, 1000 / u16::from(period));
            let mut encoded = bytes;
            encoded[0] = 0;
            value.encode(&mut encoded, &value, &limits).unwrap();
            assert_eq!(encoded, bytes);
        }
        bytes[0] = 9;
        assert!(ScalarSensitivity::decode(&bytes, &limits).is_none());
    }
}
