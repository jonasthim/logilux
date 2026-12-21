//! G522 device lifecycle effects (Centurion feature 0x0622).
use super::{Centurion, Feature, Transport, protocol};
use crate::{
    error::{Error, Result},
    model::{SignatureLightingKind, SignatureLightingSettings},
};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct SignatureLightingReading {
    pub flags: u8,
    pub settings: SignatureLightingSettings,
}

impl SignatureLightingReading {
    pub fn parameters_adjustable(self) -> bool {
        self.flags & 7 == 7
    }
}

fn selector(kind: SignatureLightingKind) -> [u8; 2] {
    use SignatureLightingKind::*;
    match kind {
        Startup => [0, 0],
        Shutdown => [0, 1],
        Passive => [0, 2],
    }
}

fn inventory(reply: &[u8]) -> Result<BTreeMap<SignatureLightingKind, u8>> {
    let Some((&count, records)) = reply.split_first() else {
        return Err(protocol("Incomplete signature lighting inventory"));
    };
    let records = records
        .get(..usize::from(count) * 4)
        .ok_or_else(|| protocol("Truncated signature lighting inventory"))?;
    let mut effects = BTreeMap::new();
    for record in records.as_chunks::<4>().0 {
        use SignatureLightingKind::*;
        let kind = match [record[0], record[1]] {
            [0, 0] => Startup,
            [0, 1] => Shutdown,
            [0, 2] => Passive,
            _ => continue,
        };
        if effects.insert(kind, record[3]).is_some() {
            return Err(protocol("Duplicate signature lighting selector"));
        }
    }
    Ok(effects)
}

fn decode(
    kind: SignatureLightingKind,
    parameters: &[u8],
    state: &[u8],
) -> Result<SignatureLightingSettings> {
    let [high, low, r, g, b, r2, g2, b2, brightness, ..] = *parameters else {
        return Err(protocol("Incomplete signature lighting parameters"));
    };
    let [state_high, state_low, enabled, ..] = *state else {
        return Err(protocol("Incomplete signature lighting state"));
    };
    if [high, low] != selector(kind)
        || [state_high, state_low] != selector(kind)
        || enabled > 1
        || brightness > 100
    {
        return Err(protocol("Invalid signature lighting readback"));
    }
    Ok(SignatureLightingSettings {
        enabled: enabled == 1,
        color: [r, g, b],
        secondary_color: [r2, g2, b2],
        brightness,
    })
}

fn parameters(kind: SignatureLightingKind, settings: SignatureLightingSettings) -> [u8; 9] {
    let [high, low] = selector(kind);
    let [r, g, b] = settings.color;
    let [r2, g2, b2] = settings.secondary_color;
    [high, low, r, g, b, r2, g2, b2, settings.brightness]
}

impl<T: Transport> Centurion<T> {
    fn signature_inventory(&mut self) -> Result<(Feature, BTreeMap<SignatureLightingKind, u8>)> {
        if !self.framing.is_g522() {
            return Err(Error::Unavailable(
                "No supported headset signature lighting adapter".into(),
            ));
        }
        let feature = self.feature(0x0622)?;
        let effects = inventory(&self.request(feature.index, 0, &[])?)?;
        Ok((feature, effects))
    }

    fn signature_reading(
        &mut self,
        feature: Feature,
        kind: SignatureLightingKind,
        flags: u8,
    ) -> Result<SignatureLightingReading> {
        let selector = selector(kind);
        let parameters = self.request(feature.index, 1, &selector)?;
        let state = self.request(feature.index, 3, &selector)?;
        Ok(SignatureLightingReading {
            flags,
            settings: decode(kind, &parameters, &state)?,
        })
    }

    pub(super) fn read_signature_lighting(
        &mut self,
        diagnostics: &mut Vec<String>,
    ) -> Result<BTreeMap<SignatureLightingKind, SignatureLightingReading>> {
        let (feature, effects) = self.signature_inventory()?;
        let mut readings = BTreeMap::new();
        for (kind, flags) in effects {
            match self.signature_reading(feature, kind, flags) {
                Ok(reading) => {
                    readings.insert(kind, reading);
                }
                Err(Error::HeadsetOffline) => return Err(Error::HeadsetOffline),
                Err(error) => diagnostics.push(format!("{} lighting: {error}", kind.label())),
            }
        }
        Ok(readings)
    }

    pub(crate) fn set_signature_lighting(
        &mut self,
        saved: &BTreeMap<SignatureLightingKind, SignatureLightingSettings>,
    ) -> Result<()> {
        let (feature, effects) = self.signature_inventory()?;
        let mut readings = BTreeMap::new();
        // Preflight every requested selector and its live capabilities before
        // writing any of them. A reconnect or different firmware can change
        // which lifecycle effects are adjustable.
        for (&kind, &settings) in saved {
            let flags = *effects.get(&kind).ok_or_else(|| {
                Error::Unavailable(format!("{} lighting is not available", kind.label()))
            })?;
            let before = self.signature_reading(feature, kind, flags)?;
            if settings.brightness > 100
                || (!before.parameters_adjustable()
                    && parameters(kind, settings) != parameters(kind, before.settings))
            {
                return Err(protocol(
                    "Saved signature lighting parameters are unavailable",
                ));
            }
            readings.insert(kind, before);
        }
        for (&kind, &settings) in saved {
            let before = readings[&kind];
            if parameters(kind, settings) != parameters(kind, before.settings) {
                self.request(feature.index, 2, &parameters(kind, settings))?;
            }
            if settings.enabled != before.settings.enabled {
                let [high, low] = selector(kind);
                self.request(feature.index, 4, &[high, low, u8::from(settings.enabled)])?;
            }
        }
        let (returned, after_effects) = self.signature_inventory()?;
        if returned.index != feature.index
            || returned.version != feature.version
            || after_effects != effects
        {
            return Err(protocol(
                "Signature lighting inventory changed during apply",
            ));
        }
        for (&kind, &settings) in saved {
            if self
                .signature_reading(returned, kind, effects[&kind])?
                .settings
                != settings
            {
                return Err(protocol(
                    "Signature lighting readback did not match the request",
                ));
            }
        }
        Ok(())
    }
}
