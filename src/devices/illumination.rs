//! HID++ 0x1990 standalone white illumination, separate from RGB effects.
use super::{
    ApplyReport,
    hidpp::{Feature, Hidpp, malformed},
    transport::Transport,
};
use crate::{
    error::{Error, Result},
    model::{DeviceSettings, IlluminationSettings},
};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct LightRange {
    pub minimum: u16,
    pub maximum: u16,
    pub step: u16,
}
impl LightRange {
    fn parse(reply: &[u8]) -> Result<Self> {
        if reply.len() < 7 {
            return Err(malformed("Incomplete illumination range"));
        }
        let range = Self {
            minimum: u16::from_be_bytes([reply[1], reply[2]]),
            maximum: u16::from_be_bytes([reply[3], reply[4]]),
            step: u16::from_be_bytes([reply[5], reply[6]]),
        };
        if range.minimum > range.maximum || (range.minimum != range.maximum && range.step == 0) {
            return Err(malformed("Invalid illumination range"));
        }
        Ok(range)
    }

    pub fn nearest(self, value: u16) -> u16 {
        if self.minimum >= self.maximum || self.step == 0 {
            return self.minimum;
        }
        let relative = u32::from(value.clamp(self.minimum, self.maximum) - self.minimum);
        let step = u32::from(self.step);
        let maximum_steps = u32::from(self.maximum - self.minimum) / step;
        self.minimum + (((relative + step / 2) / step).min(maximum_steps) * step) as u16
    }

    pub fn contains(self, value: u16) -> bool {
        value >= self.minimum
            && value <= self.maximum
            && (self.minimum == self.maximum || self.step != 0)
            && (value == self.minimum
                || self.step != 0 && (value - self.minimum).is_multiple_of(self.step))
    }
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct IlluminationState {
    pub current: IlluminationSettings,
    pub brightness: LightRange,
    pub temperature: LightRange,
}

impl<T: Transport> Hidpp<T> {
    fn illumination_feature(&mut self) -> Result<Option<Feature>> {
        let reply = self.request(0, 0, &[0x19, 0x90])?;
        Ok((reply[0] != 0 && reply[1] & 0x70 == 0).then_some(Feature {
            index: reply[0],
            version: reply[2],
        }))
    }

    fn light_word(&mut self, index: u8, function: u8) -> Result<u16> {
        let reply = self.request(index, function, &[])?;
        let bytes = reply
            .get(..2)
            .ok_or_else(|| malformed("Incomplete illumination value"))?;
        Ok(u16::from_be_bytes([bytes[0], bytes[1]]))
    }

    fn read_illumination(&mut self, feature: Feature) -> Result<IlluminationState> {
        let index = feature.index;
        let mut brightness = LightRange::parse(&self.request(index, 2, &[])?)?;
        let temperature = LightRange::parse(&self.request(index, 7, &[])?)?;
        let current = IlluminationSettings {
            enabled: self.request(index, 0, &[])?[0] & 1 != 0,
            brightness_lm: self.light_word(index, 3)?,
            temperature_kelvin: self.light_word(index, 8)?,
        };
        if !brightness.contains(current.brightness_lm)
            || !temperature.contains(current.temperature_kelvin)
        {
            return Err(malformed(
                "Illumination value is outside its advertised range",
            ));
        }
        if feature.version >= 1 {
            // A restricted power source may lower the available maximum. Keep
            // the stored live level visible even if the available range shrank.
            let effective = self.light_word(index, 12)?;
            if effective < brightness.minimum {
                return Err(malformed(
                    "Effective brightness maximum is below the advertised minimum",
                ));
            }
            brightness.maximum = brightness.maximum.min(effective);
        }
        Ok(IlluminationState {
            current,
            brightness,
            temperature,
        })
    }

    pub fn illumination(&mut self) -> Result<Option<IlluminationState>> {
        let Some(feature) = self.illumination_feature()? else {
            return Ok(None);
        };
        self.read_illumination(feature).map(Some)
    }

    pub(crate) fn set_illumination_guarded(
        &mut self,
        target: IlluminationSettings,
        fallback: Option<IlluminationSettings>,
        report: &mut ApplyReport,
        mut verify: impl FnMut(&mut Self) -> Result<()>,
        permit: impl FnOnce(IlluminationSettings) -> bool,
        mut attempt: impl FnMut(IlluminationSettings, IlluminationSettings),
    ) -> Result<bool> {
        verify(self)?;
        let feature = self
            .illumination_feature()?
            .ok_or_else(|| Error::Unavailable("White illumination is not advertised".into()))?;
        let index = feature.index;
        let observed = self.read_illumination(feature)?;
        let valid = |value: IlluminationSettings| {
            observed.brightness.contains(value.brightness_lm)
                && observed.temperature.contains(value.temperature_kelvin)
        };
        if !valid(target) || fallback.is_some_and(|value| !valid(value)) {
            return Err(Error::Unavailable(
                "Saved illumination is outside the current device range. Review the Lighting page."
                    .into(),
            ));
        }
        if !permit(observed.current) {
            return Ok(false);
        }
        let mut current = observed.current;
        // Confirm levels before turning on, and turn off before changing an on light.
        if current.enabled && !target.enabled {
            verify(self)?;
            let next = IlluminationSettings {
                enabled: false,
                ..current
            };
            attempt(current, next);
            self.request(index, 1, &[0])?;
            if self.request(index, 0, &[])?[0] & 1 != 0 {
                return Err(malformed("Illumination power readback differs"));
            }
            verify(self)?;
            current = next;
            report.applied.push("Light off (readback verified)".into());
        }
        for (name, setter, getter, next, value) in [
            (
                "Brightness",
                4,
                3,
                IlluminationSettings {
                    brightness_lm: target.brightness_lm,
                    ..current
                },
                target.brightness_lm,
            ),
            (
                "Color temperature",
                9,
                8,
                IlluminationSettings {
                    brightness_lm: target.brightness_lm,
                    temperature_kelvin: target.temperature_kelvin,
                    ..current
                },
                target.temperature_kelvin,
            ),
        ] {
            if current == next {
                continue;
            }
            verify(self)?;
            attempt(current, next);
            self.request(index, setter, &value.to_be_bytes())?;
            if self.light_word(index, getter)? != value {
                return Err(malformed("Illumination value readback differs"));
            }
            verify(self)?;
            current = next;
            report.applied.push(format!("{name} (readback verified)"));
        }
        if !current.enabled && target.enabled {
            verify(self)?;
            attempt(current, target);
            self.request(index, 1, &[1])?;
            if self.request(index, 0, &[])?[0] & 1 == 0 {
                return Err(malformed("Illumination power readback differs"));
            }
            verify(self)?;
            report.applied.push("Light on (readback verified)".into());
        }
        if report.applied.is_empty() {
            verify(self)?;
            report
                .applied
                .push("Illumination settings already match (readback verified)".into());
        }
        Ok(true)
    }

    pub(crate) fn apply_light_guarded(
        &mut self,
        saved: &DeviceSettings,
        report: &mut ApplyReport,
        mut verify: impl FnMut(&mut Self) -> Result<()>,
    ) -> Result<()> {
        if let Some(target) = saved.illumination {
            self.set_illumination_guarded(target, None, report, &mut verify, |_| true, |_, _| {})?;
        }
        // Devices such as Beam LX also advertise an independent RGB zone feature.
        // Only use the existing RGB adapter when that feature has usable zones.
        verify(self)?;
        if let Some(confirmed) =
            self.set_lighting_if_advertised(&saved.lighting, &saved.lighting_zones, &mut verify)?
        {
            verify(self)?;
            report.applied.push(if confirmed {
                "RGB lighting (readback verified)".into()
            } else {
                "RGB lighting acknowledged (no readback available)".into()
            });
        } else if saved.illumination.is_none() {
            report
                .unavailable
                .push("Save illumination settings before applying white light controls.".into());
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::devices::hidpp::{ReportSupport, SOFTWARE_ID};
    use std::{collections::VecDeque, time::Duration};

    type Step = (u8, u8, Vec<u8>, Vec<u8>);
    struct Wire {
        steps: VecDeque<Step>,
        reply: Option<Vec<u8>>,
    }
    impl Drop for Wire {
        fn drop(&mut self) {
            if !std::thread::panicking() {
                assert!(
                    self.steps.is_empty(),
                    "missing illumination commands: {:?}",
                    self.steps
                );
            }
        }
    }
    impl Transport for Wire {
        fn send(&mut self, frame: &[u8]) -> Result<()> {
            assert_eq!(frame[0], 0x11);
            if frame[2] == 0 && frame[3] == (0x10 | SOFTWARE_ID) {
                let mut reply = vec![0x11, 0xff, 0, frame[3], 4, 2, frame[6]];
                reply.resize(20, 0);
                self.reply = Some(reply);
                return Ok(());
            }
            let (feature, function, args, data) = self
                .steps
                .pop_front()
                .expect("unexpected illumination command");
            assert_eq!(
                &frame[1..4],
                &[0xff, feature, (function << 4) | SOFTWARE_ID]
            );
            assert_eq!(&frame[4..4 + args.len()], args.as_slice());
            assert!(frame[4 + args.len()..].iter().all(|byte| *byte == 0));
            let mut reply = frame[..4].to_vec();
            reply.extend(data);
            reply.resize(20, 0);
            self.reply = Some(reply);
            Ok(())
        }

        fn receive(&mut self, _timeout: Duration) -> Result<Vec<u8>> {
            self.reply.take().ok_or(Error::Timeout)
        }
    }

    fn connect(steps: Vec<Step>) -> Hidpp<Wire> {
        Hidpp::connect(
            Wire {
                steps: steps.into(),
                reply: None,
            },
            0xff,
            ReportSupport {
                short: false,
                long: true,
                very_long: false,
            },
        )
        .unwrap()
    }
    fn before(enabled: bool) -> Vec<Step> {
        vec![
            (0, 0, vec![0x19, 0x90], vec![6, 0, 0]),
            (6, 2, vec![], vec![3, 0, 20, 0, 250, 0, 1, 5]),
            (6, 7, vec![], vec![3, 0x0a, 0x8c, 0x19, 0x64, 0, 100, 5]),
            (6, 0, vec![], vec![u8::from(enabled)]),
            (6, 3, vec![], vec![0, 45]),
            (6, 8, vec![], 3500_u16.to_be_bytes().to_vec()),
        ]
    }
    fn no_rgb(steps: &mut Vec<Step>) {
        steps.extend([
            (0, 0, vec![0x80, 0x71], vec![0, 0, 0]),
            (0, 0, vec![0x80, 0x70], vec![0, 0, 0]),
        ]);
    }
    fn settings(enabled: bool, brightness_lm: u16, temperature_kelvin: u16) -> DeviceSettings {
        DeviceSettings {
            illumination: Some(IlluminationSettings {
                enabled,
                brightness_lm,
                temperature_kelvin,
            }),
            ..Default::default()
        }
    }

    #[test]
    fn reads_discovered_feature_and_advertised_white_light_ranges() {
        let state = connect(before(true)).illumination().unwrap().unwrap();
        assert_eq!(
            state.current,
            settings(true, 45, 3500).illumination.unwrap()
        );
        assert_eq!(
            state.brightness,
            LightRange {
                minimum: 20,
                maximum: 250,
                step: 1
            }
        );
        assert_eq!(
            state.temperature,
            LightRange {
                minimum: 2700,
                maximum: 6500,
                step: 100
            }
        );
        for (index, flags) in [(0, 0), (6, 0x40)] {
            assert!(
                connect(vec![(0, 0, vec![0x19, 0x90], vec![index, flags, 0])])
                    .illumination()
                    .unwrap()
                    .is_none()
            );
        }
    }

    #[test]
    fn version_one_uses_the_effective_brightness_limit_without_hiding_a_stored_value() {
        let mut steps = before(true);
        steps[0].3[2] = 1;
        steps.push((6, 12, vec![], vec![0, 30]));
        let state = connect(steps.clone()).illumination().unwrap().unwrap();
        assert_eq!(state.current.brightness_lm, 45);
        assert_eq!(state.brightness.maximum, 30);
        assert_eq!(state.brightness.nearest(state.current.brightness_lm), 30);
        let mut report = ApplyReport::default();
        assert!(
            connect(steps)
                .apply_light_guarded(&settings(true, 45, 3500), &mut report, |_| Ok(()))
                .is_err()
        );
        assert!(report.applied.is_empty());
    }

    #[test]
    fn version_one_refreshes_the_effective_maximum_before_adjusting() {
        let mut steps = before(true);
        steps[0].3[2] = 1;
        steps.push((6, 12, vec![], vec![0, 30]));
        steps.extend([(6, 4, vec![0, 30], vec![]), (6, 3, vec![], vec![0, 30])]);
        no_rgb(&mut steps);
        let mut report = ApplyReport::default();
        connect(steps)
            .apply_light_guarded(&settings(true, 30, 3500), &mut report, |_| Ok(()))
            .unwrap();
        assert_eq!(report.applied, ["Brightness (readback verified)"]);
    }

    #[test]
    fn catalogue_light_probe_reads_illumination_without_scanning_receiver_slots() {
        let mut steps = before(true);
        steps.extend([
            (0, 0, vec![0, 3], vec![0, 0, 0]),
            (0, 0, vec![0, 5], vec![0, 0, 0]),
        ]);
        no_rgb(&mut steps);
        let reports = ReportSupport {
            short: false,
            long: true,
            very_long: false,
        };
        let parent = crate::devices::Device {
            id: "fixture-light".into(),
            model_id: "litra_glow".into(),
            name: "LITRA GLOW".into(),
            kind: "ILLUMINATION_LIGHT".into(),
            usb_id: "046d:c900".into(),
            hid_path: None,
            capabilities: Vec::new(),
            status: String::new(),
            battery: None,
            hidpp: Some(crate::devices::registry::HidppAddress {
                index: 255,
                bluetooth: false,
                reports,
                parent_id: None,
                identity: None,
            }),
        };
        let mut session = Some(connect(steps));
        let entries = crate::devices::registry::probe_with(&parent, |index, found| {
            assert_eq!(index, 255);
            assert_eq!(found, reports);
            Ok(session.take().expect("only one direct light session"))
        })
        .unwrap();
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].device.kind, "ILLUMINATION_LIGHT");
        assert_eq!(
            entries[0].state.illumination.unwrap().current.brightness_lm,
            45
        );
    }

    #[test]
    fn writes_levels_before_enabling_and_verifies_each_on_the_same_feature() {
        let mut steps = before(false);
        steps.extend([
            (6, 4, vec![0, 100], vec![]),
            (6, 3, vec![], vec![0, 100]),
            (6, 9, 4600_u16.to_be_bytes().to_vec(), vec![]),
            (6, 8, vec![], 4600_u16.to_be_bytes().to_vec()),
            (6, 1, vec![1], vec![]),
            (6, 0, vec![], vec![1]),
        ]);
        no_rgb(&mut steps);
        let mut report = ApplyReport::default();
        let mut checks = 0;
        connect(steps)
            .apply_light_guarded(&settings(true, 100, 4600), &mut report, |_| {
                checks += 1;
                Ok(())
            })
            .unwrap();
        assert_eq!(
            report.applied,
            [
                "Brightness (readback verified)",
                "Color temperature (readback verified)",
                "Light on (readback verified)"
            ]
        );
        assert_eq!(checks, 8);
    }

    fn rgb_zones() -> Vec<Step> {
        let mut steps = vec![
            (0, 0, vec![0x80, 0x71], vec![0, 0, 0]),
            (0, 0, vec![0x80, 0x70], vec![9, 0, 0]),
            (9, 0, vec![], vec![2, 0, 0, 0, 1]),
        ];
        for zone in 0..2 {
            // Two effects advertised, but the selected Static is the first.
            steps.push((9, 1, vec![zone], vec![zone, 0, 0, 2, 0]));
            steps.push((9, 2, vec![zone, 0, 0], vec![zone, 0, 0, 1, 0, 0, 0, 0]));
        }
        steps
    }

    fn rgb_command(zone: u8) -> Vec<u8> {
        vec![zone, 0, 100, 50, 10, 0, 0, 0, 0, 0, 0, 0, 0]
    }

    #[test]
    fn combined_light_and_rgb_use_one_discovery_and_verified_ram_writes() {
        let mut steps = before(false);
        steps.extend([
            (6, 4, vec![0, 100], vec![]),
            (6, 3, vec![], vec![0, 100]),
            (6, 1, vec![1], vec![]),
            (6, 0, vec![], vec![1]),
        ]);
        steps.extend(rgb_zones());
        // Preflight discovers both zones first, with no second discovery pass.
        for zone in 0..2 {
            steps.push((9, 3, rgb_command(zone), vec![]));
        }
        for zone in 0..2 {
            steps.push((9, 14, vec![zone], rgb_command(zone)[..12].to_vec()));
        }
        let mut saved = settings(true, 100, 3500);
        saved.lighting.brightness = 50;
        saved.lighting.color = [200, 100, 20];
        let mut checks = 0;
        let mut report = ApplyReport::default();
        connect(steps)
            .apply_light_guarded(&saved, &mut report, |_| {
                checks += 1;
                Ok(())
            })
            .unwrap();
        assert_eq!(
            report.applied,
            [
                "Brightness (readback verified)",
                "Light on (readback verified)",
                "RGB lighting (readback verified)"
            ]
        );
        assert_eq!(checks, 9);
    }

    #[test]
    fn combined_light_and_8071_rgb_reports_the_volatile_write_as_acknowledged() {
        let mut steps = before(false);
        steps.extend([
            (6, 1, vec![1], vec![]),
            (6, 0, vec![], vec![1]),
            (0, 0, vec![0x80, 0x71], vec![9, 0, 4]),
            (9, 0, vec![255, 255, 0], vec![255, 255, 1, 0, 0, 0, 0]),
            (9, 0, vec![0, 255, 0], vec![0, 255, 0, 2, 1, 0]),
            (9, 0, vec![0, 0, 0], vec![0, 0, 0, 1, 0, 0, 0, 0]),
        ]);
        let mut rgb = rgb_command(0);
        rgb[12] = 1;
        steps.push((9, 1, rgb, vec![]));
        let mut saved = settings(true, 45, 3500);
        saved.lighting.brightness = 50;
        saved.lighting.color = [200, 100, 20];
        let mut report = ApplyReport::default();
        connect(steps)
            .apply_light_guarded(&saved, &mut report, |_| Ok(()))
            .unwrap();
        assert_eq!(
            report.applied,
            [
                "Light on (readback verified)",
                "RGB lighting acknowledged (no readback available)"
            ]
        );
    }

    #[test]
    fn combined_light_and_rgb_stop_before_second_zone_on_connection_change() {
        let mut steps = before(true);
        steps.extend(rgb_zones());
        steps.push((9, 3, rgb_command(0), vec![]));
        let mut saved = settings(true, 45, 3500);
        saved.lighting.brightness = 50;
        saved.lighting.color = [200, 100, 20];
        let mut checks = 0;
        let mut report = ApplyReport::default();
        assert!(
            connect(steps)
                .apply_light_guarded(&saved, &mut report, |_| {
                    checks += 1;
                    if checks == 5 {
                        Err(Error::Unavailable("connection changed".into()))
                    } else {
                        Ok(())
                    }
                })
                .is_err()
        );
        assert_eq!(checks, 5);
        assert_eq!(
            report.applied,
            ["Illumination settings already match (readback verified)"]
        );
    }

    #[test]
    fn disables_first_when_target_is_off_and_leaves_matching_levels_alone() {
        let mut steps = before(true);
        steps.extend([(6, 1, vec![0], vec![]), (6, 0, vec![], vec![0])]);
        no_rgb(&mut steps);
        let mut report = ApplyReport::default();
        connect(steps)
            .apply_light_guarded(&settings(false, 45, 3500), &mut report, |_| Ok(()))
            .unwrap();
        assert_eq!(report.applied, ["Light off (readback verified)"]);
    }

    #[test]
    fn rejects_invalid_ranges_and_saved_values_before_any_setter() {
        let mut report = ApplyReport::default();
        assert!(
            connect(before(true))
                .apply_light_guarded(&settings(true, 100, 3550), &mut report, |_| Ok(()))
                .is_err()
        );
        assert!(report.applied.is_empty());
        assert!(LightRange::parse(&[3, 0, 20, 0, 250, 0, 0]).is_err());
        assert!(LightRange::parse(&[3, 0, 250, 0, 20, 0, 1]).is_err());
    }

    #[test]
    fn stops_after_wrong_readback_or_connection_change_without_enabling_the_light() {
        let mut steps = before(false);
        steps.extend([(6, 4, vec![0, 100], vec![]), (6, 3, vec![], vec![0, 45])]);
        let mut report = ApplyReport::default();
        assert!(
            connect(steps)
                .apply_light_guarded(&settings(true, 100, 4600), &mut report, |_| Ok(()))
                .is_err()
        );
        assert!(report.applied.is_empty());
        let mut checks = 0;
        assert!(
            connect(before(false))
                .apply_light_guarded(&settings(true, 100, 4600), &mut report, |_| {
                    checks += 1;
                    if checks == 2 {
                        Err(Error::Unavailable("connection changed".into()))
                    } else {
                        Ok(())
                    }
                })
                .is_err()
        );
        assert_eq!(checks, 2);
    }
}
