//! Read and change native button mappings through HID++ 0x1b04.
use super::{
    ApplyReport, Connections, Device,
    hidpp::{Feature, Hidpp, malformed},
    registry,
    transport::{Hidraw, Transport},
};
use crate::error::{Error, Result};
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, BTreeSet},
    path::Path,
    time::{Duration, Instant},
};
use uuid::Uuid;

mod diversion;
mod events;
mod profile_mapping;
pub use diversion::TemporaryDiversion;
pub(crate) use diversion::{
    DiversionRecovery, original_button_interface_present, verify_before_write,
};
pub use events::{ButtonEvent, ButtonEvents};
pub(crate) use profile_mapping::{MappingRecovery, Restoration, apply_profile_mapping};

const REPROGRAMMABLE_CONTROLS: u16 = 0x1b04;
const GET_COUNT: u8 = 0;
const GET_CONTROL_INFO: u8 = 1;
const GET_CONTROL_REPORTING: u8 = 2;
const SET_CONTROL_REPORTING: u8 = 3;

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct Inventory {
    pub feature_version: u8,
    pub controls: Vec<Control>,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct Control {
    pub id: u16,
    pub default_task: u16,
    pub flags: u16,
    pub position: u8,
    pub group: Option<u8>,
    pub remap_group_mask: Option<u8>,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct Reporting {
    pub control_id: u16,
    pub flags: u16,
    /// The firmware reports zero when the control acts as itself.
    pub mapped_to: Option<u16>,
}

impl Reporting {
    pub fn temporarily_diverted(&self) -> bool {
        self.flags & 0x01 != 0
    }

    pub fn persistently_diverted(&self) -> bool {
        self.flags & 0x04 != 0
    }

    pub fn raw_movement_diverted(&self) -> bool {
        self.flags & (0x10 | 0x40) != 0
    }

    pub fn raw_wheel_reported(&self) -> bool {
        self.flags & 0x0400 != 0
    }

    pub fn is_diverted(&self) -> bool {
        self.temporarily_diverted()
            || self.persistently_diverted()
            || self.raw_movement_diverted()
            || self.raw_wheel_reported()
    }
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct Mapping {
    pub observation: Uuid,
    pub reporting: Reporting,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct Remap {
    pub observation: Uuid,
    pub target_id: u16,
}

pub(crate) struct Observation {
    device_id: String,
    address: registry::HidppAddress,
    interface: super::HidConnection,
    mapping: Mapping,
}

impl Observation {
    pub(crate) fn approved_reporting(
        self,
        connections: &Connections,
        device: &Device,
        control_id: u16,
        observation: Uuid,
    ) -> Result<Reporting> {
        if self.mapping.observation != observation
            || self.device_id != device.id
            || connections.observed_hid(device) != Some(&self.interface)
            || device.hidpp.as_ref() != Some(&self.address)
            || self.mapping.reporting.control_id != control_id
        {
            return Err(stale_mapping());
        }
        Ok(self.mapping.reporting)
    }
}

impl Inventory {
    pub fn targets(&self, source_id: u16) -> impl Iterator<Item = &Control> {
        let source = self
            .controls
            .iter()
            .find(|row| self.feature_version >= 1 && row.id == source_id && row.can_reprogram());
        // Keep the two standard click buttons available for desktop input.
        // An existing remap on either button can still be restored to default.
        let mask = source
            .filter(|_| !matches!(source_id, 0x50 | 0x51))
            .and_then(|row| row.remap_group_mask)
            .unwrap_or(0);
        self.controls.iter().filter(move |target| {
            source.is_some()
                && (target.id == source_id
                    || target.group.is_some_and(|group| {
                        (1..=8).contains(&group) && mask & (1 << (group - 1)) != 0
                    }))
        })
    }
}

impl Control {
    pub fn is_virtual(&self) -> bool {
        self.flags & 0x80 != 0
    }

    pub fn can_reprogram(&self) -> bool {
        self.flags & 0x10 != 0 && !self.is_virtual()
    }

    pub fn can_divert(&self) -> bool {
        self.flags & 0x20 != 0 && !self.is_virtual()
    }

    pub fn supports_macro_trigger(&self) -> bool {
        crate::model::valid_macro_button(self.id) && self.can_divert()
    }
}

pub fn supported_connection(device: &Device) -> bool {
    matches!(device.kind.as_str(), "MOUSE" | "KEYBOARD")
        && device
            .hidpp
            .as_ref()
            .is_some_and(|address| address.reports.long || address.reports.very_long)
}

pub fn known_endpoint(device: &Device) -> bool {
    device
        .hidpp
        .as_ref()
        .is_some_and(|address| address.parent_id.is_none() || address.identity.is_some())
}

pub(crate) fn read(
    sysfs: &Path,
    connections: &Connections,
    device: &Device,
) -> Result<Option<Inventory>> {
    read_current(sysfs, connections, device, Hidpp::assignment_controls)
}

pub(crate) fn mapping(
    sysfs: &Path,
    connections: &Connections,
    device: &Device,
    control_id: u16,
    change: Option<Remap>,
    observed: &mut Option<Observation>,
) -> Result<Mapping> {
    let interface = connections.observed_hid(device).ok_or_else(stale_mapping)?;
    let address = device
        .hidpp
        .as_ref()
        .filter(|_| supported_connection(device))
        .ok_or_else(stale_mapping)?;
    let reporting = if let Some(change) = change {
        let baseline = observed
            .as_ref()
            .filter(|old| {
                old.mapping.observation == change.observation
                    && old.device_id == device.id
                    && &old.interface == interface
                    && &old.address == address
                    && old.mapping.reporting.control_id == control_id
                    && known_endpoint(device)
            })
            .ok_or_else(stale_mapping)?
            .mapping
            .reporting
            .clone();
        *observed = None;
        read_current(sysfs, connections, device, |client| {
            client.remap_control(&baseline, change.target_id, |client| {
                registry::verify_identity(client, address)?;
                connections
                    .owns_hid(sysfs, device)
                    .then_some(())
                    .ok_or_else(stale_mapping)
            })
        })?
    } else {
        read_current(sysfs, connections, device, |client| {
            client.assignment_reporting(control_id)
        })?
    };
    let mapping = Mapping {
        observation: Uuid::new_v4(),
        reporting,
    };
    *observed = Some(Observation {
        device_id: device.id.clone(),
        interface: interface.clone(),
        address: address.clone(),
        mapping: mapping.clone(),
    });
    Ok(mapping)
}

pub(crate) fn apply_saved_mappings(
    sysfs: &Path,
    connections: &Connections,
    device: &Device,
    mappings: &BTreeMap<u16, u16>,
) -> Result<ApplyReport> {
    let address = device
        .hidpp
        .as_ref()
        .filter(|_| known_endpoint(device))
        .ok_or_else(stale_mapping)?;
    let deadline = Instant::now() + Duration::from_secs(5);
    let mut client = registry::open_current_verified(sysfs, connections, device, deadline)?;
    client.apply_button_mappings(&device.id, mappings, |client| {
        registry::verify_identity(client, address)?;
        connections
            .owns_hid(sysfs, device)
            .then_some(())
            .ok_or_else(stale_mapping)
    })
}

pub(crate) fn stale_mapping() -> Error {
    Error::Unavailable("The button or its connection changed. Read the mapping again.".into())
}

fn read_current<R>(
    sysfs: &Path,
    connections: &Connections,
    device: &Device,
    read: impl FnOnce(&mut Hidpp<Hidraw>) -> Result<R>,
) -> Result<R> {
    read_current_until(
        sysfs,
        connections,
        device,
        Instant::now() + Duration::from_secs(5),
        read,
    )
}

fn read_current_until<R>(
    sysfs: &Path,
    connections: &Connections,
    device: &Device,
    deadline: Instant,
    read: impl FnOnce(&mut Hidpp<Hidraw>) -> Result<R>,
) -> Result<R> {
    let address = device
        .hidpp
        .as_ref()
        .filter(|_| supported_connection(device))
        .ok_or_else(|| Error::Unavailable("This connection has no HID++ button reader".into()))?;
    let mut client = registry::open_current_verified(sysfs, connections, device, deadline)?;
    let result = read(&mut client)?;
    registry::verify_identity(&mut client, address)?;
    if !connections.owns_hid(sysfs, device) {
        return Err(Error::Unavailable(
            "Device connection changed during the button read".into(),
        ));
    }
    Ok(result)
}

impl<T: Transport> Hidpp<T> {
    pub fn assignment_controls(&mut self) -> Result<Option<Inventory>> {
        let Some(feature) = self.feature(REPROGRAMMABLE_CONTROLS)? else {
            return Ok(None);
        };
        self.button_inventory(feature).map(Some)
    }

    fn button_inventory(&mut self, feature: Feature) -> Result<Inventory> {
        let count = self.request(feature.index, GET_COUNT, &[])?[0];
        let mut controls = Vec::with_capacity(usize::from(count));
        let mut ids = BTreeSet::new();
        for index in 0..count {
            let reply = self.request(feature.index, GET_CONTROL_INFO, &[index])?;
            let control = parse_row(feature.version, &reply)?;
            if !ids.insert(control.id) {
                return Err(malformed(
                    "HID++ button table contains a duplicate control ID",
                ));
            }
            controls.push(control);
        }
        if self.request(feature.index, GET_COUNT, &[])?[0] != count {
            return Err(Error::Unavailable(
                "The device's button table changed during the read. Try again.".into(),
            ));
        }
        Ok(Inventory {
            feature_version: feature.version,
            controls,
        })
    }

    pub fn assignment_reporting(&mut self, control_id: u16) -> Result<Reporting> {
        if control_id == 0 {
            return Err(malformed(
                "Choose a device control before reading its mapping",
            ));
        }
        let feature = self.feature(REPROGRAMMABLE_CONTROLS)?.ok_or_else(|| {
            Error::Unavailable("The device did not advertise a button table".into())
        })?;
        self.button_reporting(feature, control_id)
    }

    fn button_reporting(&mut self, feature: Feature, control_id: u16) -> Result<Reporting> {
        let reply = self.request(
            feature.index,
            GET_CONTROL_REPORTING,
            &control_id.to_be_bytes(),
        )?;
        parse_reporting(feature.version, control_id, &reply)
    }

    fn remap_control(
        &mut self,
        expected: &Reporting,
        target_id: u16,
        verify_connection: impl FnOnce(&mut Self) -> Result<()>,
    ) -> Result<Reporting> {
        let feature = self.remapping_feature()?;
        let source_id = expected.control_id;
        if !self
            .button_inventory(feature)?
            .targets(source_id)
            .any(|row| row.id == target_id)
        {
            return Err(Error::Unavailable(
                "The device does not permit this button mapping".into(),
            ));
        }
        let baseline = self.button_reporting(feature, source_id)?;
        if &baseline != expected {
            return Err(stale_mapping());
        }
        self.set_button_target(feature, baseline, target_id, verify_connection)
    }

    fn remapping_feature(&mut self) -> Result<Feature> {
        self.feature(REPROGRAMMABLE_CONTROLS)?
            .filter(|feature| feature.version >= 1)
            .ok_or_else(|| {
                Error::Unavailable("This device does not advertise native remapping".into())
            })
    }

    fn apply_button_mappings(
        &mut self,
        device_id: &str,
        mappings: &BTreeMap<u16, u16>,
        mut verify_connection: impl FnMut(&mut Self) -> Result<()>,
    ) -> Result<ApplyReport> {
        let feature = self.remapping_feature()?;
        let inventory = self.button_inventory(feature)?;
        let mut report = ApplyReport {
            device_id: device_id.into(),
            ..Default::default()
        };
        for (&source, &target) in mappings {
            let button = format!("Button 0x{source:04X}");
            if !inventory.targets(source).any(|row| row.id == target) {
                report
                    .unavailable
                    .push(format!("{button} does not support the saved mapping."));
                continue;
            }
            let result = self.button_reporting(feature, source).and_then(|baseline| {
                if baseline.is_diverted() {
                    report
                        .unavailable
                        .push(format!("{button} is currently reporting to software."));
                    return Ok(None);
                }
                self.set_button_target(feature, baseline, target, &mut verify_connection)
                    .map(Some)
            });
            match result {
                Ok(Some(_)) => report.applied.push(format!("{button} (readback verified)")),
                Ok(None) => {}
                Err(error) => {
                    report.errors.push(format!("{button}: {error}"));
                    break;
                }
            }
        }
        if let Err(error) = verify_connection(self) {
            report
                .errors
                .push(format!("Device check after button mappings: {error}"));
        }
        Ok(report)
    }

    fn set_button_target(
        &mut self,
        feature: Feature,
        baseline: Reporting,
        target_id: u16,
        verify_connection: impl FnOnce(&mut Self) -> Result<()>,
    ) -> Result<Reporting> {
        if baseline.is_diverted() {
            return Err(Error::Unavailable(
                "The device is currently sending this button to software.".into(),
            ));
        }
        verify_connection(self)?;
        let source_id = baseline.control_id;
        let mapped_to = (target_id != source_id).then_some(target_id);
        if baseline.mapped_to == mapped_to {
            return Ok(baseline);
        }
        let [source_hi, source_lo] = source_id.to_be_bytes();
        let [target_hi, target_lo] = target_id.to_be_bytes();
        // Zero in the flag byte leaves every diversion flag unchanged. A
        // nonzero target changes only the native mapping.
        let payload = [source_hi, source_lo, 0, target_hi, target_lo];
        let uncertain = || {
            Error::Unavailable(
                "The device did not confirm the change. Read the mapping again before retrying."
                    .into(),
            )
        };
        let reply = self
            .request(feature.index, SET_CONTROL_REPORTING, &payload)
            .map_err(|_| uncertain())?;
        if reply.get(..payload.len()) != Some(payload.as_slice()) {
            return Err(uncertain());
        }
        let result = self
            .button_reporting(feature, source_id)
            .map_err(|_| uncertain())?;
        if result.mapped_to != mapped_to || result.flags != baseline.flags {
            return Err(uncertain());
        }
        Ok(result)
    }
}

fn parse_reporting(version: u8, control_id: u16, reply: &[u8]) -> Result<Reporting> {
    let &[id_hi, id_lo, flags, ..] = reply else {
        return Err(malformed("Incomplete HID++ button reporting response"));
    };
    if u16::from_be_bytes([id_hi, id_lo]) != control_id {
        return Err(malformed("The device returned a different control ID"));
    }
    let mapped_to = if version >= 1 {
        let Some(&[target_hi, target_lo]) = reply.get(3..5) else {
            return Err(malformed("Incomplete HID++ button remap target"));
        };
        let target = u16::from_be_bytes([target_hi, target_lo]);
        (target != 0 && target != control_id).then_some(target)
    } else {
        None
    };
    let extended = if version >= 2 {
        reply.get(5).copied().unwrap_or_default()
    } else {
        0
    };
    Ok(Reporting {
        control_id,
        flags: u16::from_le_bytes([flags, extended]),
        mapped_to,
    })
}

fn parse_row(version: u8, reply: &[u8]) -> Result<Control> {
    let &[id_hi, id_lo, task_hi, task_lo, flags, position, ..] = reply else {
        return Err(malformed("Incomplete HID++ button descriptor"));
    };
    let id = u16::from_be_bytes([id_hi, id_lo]);
    if id == 0 {
        return Err(malformed("HID++ button descriptor has a zero control ID"));
    }
    let (group, remap_group_mask) = if version >= 1 {
        let Some(&[group, mask]) = reply.get(6..8) else {
            return Err(malformed("Incomplete HID++ button remap groups"));
        };
        if group > 8 {
            return Err(malformed(
                "HID++ button descriptor has an invalid remap group",
            ));
        }
        (Some(group), Some(mask))
    } else {
        (None, None)
    };
    let mut flags = u16::from(flags);
    if version >= 2 {
        let extended = *reply
            .get(8)
            .ok_or_else(|| malformed("Incomplete extended HID++ button flags"))?;
        flags |= u16::from(extended) << 8;
    } else if version == 0 {
        // The high bit of the original flags byte was reserved in version 0.
        flags &= 0x7f;
    }
    Ok(Control {
        id,
        default_task: u16::from_be_bytes([task_hi, task_lo]),
        flags,
        position,
        group,
        remap_group_mask,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::VecDeque;

    type Step = (u8, u8, Vec<u8>, Vec<u8>);
    struct Wire {
        steps: VecDeque<Step>,
        reply: Option<Vec<u8>>,
        lose_last_reply: bool,
    }

    impl Transport for Wire {
        fn send(&mut self, data: &[u8]) -> Result<()> {
            if data[2..4] == [0, 0x1c] {
                self.reply = Some(vec![16, 255, 0, 0x1c, 2, 0, data[6]]);
                return Ok(());
            }
            let (feature, function, request, response) =
                self.steps.pop_front().expect("unexpected HID++ command");
            let mut expected = vec![16, 255, feature, (function << 4) | 12];
            expected.extend_from_slice(&request);
            expected.resize(if request.len() > 3 { 20 } else { 7 }, 0);
            if expected.len() == 20 {
                expected[0] = 17;
            }
            assert_eq!(data, expected);
            if self.lose_last_reply && self.steps.is_empty() {
                return Ok(());
            }
            let mut reply = vec![17, 255, feature, expected[3]];
            reply.extend_from_slice(&response);
            reply.resize(20, 0);
            self.reply = Some(reply);
            Ok(())
        }

        fn receive(&mut self, _: Duration) -> Result<Vec<u8>> {
            self.reply.take().ok_or(Error::Timeout)
        }
    }

    fn client(steps: Vec<Step>) -> Hidpp<Wire> {
        Hidpp::connect(
            Wire {
                steps: steps.into(),
                reply: None,
                lose_last_reply: false,
            },
            255,
            crate::devices::hidpp::ReportSupport {
                short: true,
                long: true,
                very_long: false,
            },
        )
        .unwrap()
    }

    fn buttons() -> Vec<Step> {
        vec![
            (0, 0, vec![0x1b, 4], vec![7, 0, 2]),
            (7, 0, vec![], vec![3]),
            (7, 1, vec![0], vec![0, 0x50, 0, 0x38, 0x11, 1, 1, 3, 0]),
            (7, 1, vec![1], vec![0, 0xc3, 0, 0x48, 0x31, 0, 1, 1, 0]),
            (7, 1, vec![2], vec![0, 0xc4, 0, 0x4a, 0x80, 0, 2, 0, 0]),
            (7, 0, vec![], vec![3]),
        ]
    }

    fn current(flags: u16, target: u8) -> Step {
        let [flags, extended] = (0x100 | flags).to_le_bytes();
        (
            7,
            2,
            vec![0, 0xc3],
            vec![0, 0xc3, flags, 0, target, extended],
        )
    }

    fn report(flags: u16, mapped_to: Option<u16>) -> Reporting {
        Reporting {
            control_id: 0xc3,
            flags: 0x100 | flags,
            mapped_to,
        }
    }

    #[test]
    fn profile_restoration_reads_after_identity_and_leaves_an_outside_change_alone() {
        let baseline = report(0, None);
        let applied = report(0, Some(0x50));
        let feature = Feature {
            index: 7,
            version: 2,
        };
        for (reporting, expected) in [
            (current(0x0400, 0x50), Restoration::Changed),
            (current(0, 0xc3), Restoration::AlreadyBaseline),
        ] {
            let mut connection = client(vec![(3, 0, vec![], vec![]), reporting]);
            let outcome = profile_mapping::restore_control(
                &mut connection,
                feature,
                &baseline,
                &applied,
                |client| client.request(3, 0, &[]).map(|_| ()),
            )
            .unwrap();
            assert_eq!(outcome, expected);
            assert!(connection.transport.steps.is_empty());
        }
    }

    #[test]
    fn temporary_diversion_requires_an_exact_acknowledgement_and_readback() {
        let baseline = report(0, Some(0x50));
        let feature = Feature {
            index: 7,
            version: 2,
        };
        let payload = vec![0, 0xc3, 0x03, 0, 0];
        let acknowledgement = (7, 3, payload.clone(), payload.clone());
        let mut wrong_echo = acknowledgement.clone();
        wrong_echo.3[2] ^= 0x01;
        for steps in [
            vec![wrong_echo],
            vec![acknowledgement.clone(), current(0, 0x50)],
            vec![acknowledgement.clone(), current(1, 0xc3)],
        ] {
            let mut connection = client(steps);
            let error = connection
                .set_temporary_diversion(feature, &baseline, true)
                .unwrap_err();
            assert!(error.to_string().contains("did not confirm"));
            assert!(connection.transport.steps.is_empty());
        }

        let mut connection = client(vec![acknowledgement, current(1, 0x50)]);
        connection
            .set_temporary_diversion(feature, &baseline, true)
            .unwrap();
        assert!(connection.transport.steps.is_empty());
    }

    #[test]
    fn native_remap_and_default_restore_verify_the_current_target_and_flags() {
        for (old, requested, after) in [(0, 0x50, 0x50), (0x50, 0xc3, 0)] {
            let payload = vec![0, 0xc3, 0, 0, requested];
            let mut steps = buttons();
            steps.extend([
                current(0, old),
                (7, 3, payload.clone(), payload),
                current(0, after),
            ]);
            let mut client = client(steps);
            let before = report(0, (old != 0).then_some(u16::from(old)));
            let actual = client
                .remap_control(&before, u16::from(requested), |_| Ok(()))
                .unwrap();
            assert_eq!(actual, report(0, (after != 0).then_some(u16::from(after))));
            assert!(client.transport.steps.is_empty());
        }
    }

    #[test]
    fn saved_mappings_apply_only_verified_targets_and_skip_unchanged_writes() {
        let payload = vec![0, 0xc3, 0, 0, 0x50];
        let mappings = BTreeMap::from([(0x50, 0x50), (0xc3, 0x50), (0xc4, 0x50)]);
        for already_mapped in [false, true] {
            let mut steps = buttons();
            steps.push((7, 2, vec![0, 0x50], vec![0, 0x50, 0, 0, 0, 0]));
            steps.push(current(0, if already_mapped { 0x50 } else { 0 }));
            if !already_mapped {
                steps.extend([(7, 3, payload.clone(), payload.clone()), current(0, 0x50)]);
            }
            let mut connection = client(steps);
            let report = connection
                .apply_button_mappings("mouse", &mappings, |_| Ok(()))
                .unwrap();
            assert_eq!(report.applied.len(), 2);
            assert_eq!(report.unavailable.len(), 1);
            assert!(report.unavailable[0].contains("0x00C4"));
            assert!(report.errors.is_empty());
            assert!(connection.transport.steps.is_empty());
        }
    }

    #[test]
    fn saved_mapping_stops_after_a_connection_change_without_writing() {
        let mut steps = buttons();
        steps.push((7, 2, vec![0, 0x50], vec![0, 0x50, 0, 0, 0x51, 0]));
        let mut connection = client(steps);
        let report = connection
            .apply_button_mappings(
                "mouse",
                &BTreeMap::from([(0x50, 0x50), (0xc3, 0x50)]),
                |_| Err(stale_mapping()),
            )
            .unwrap();
        assert!(report.applied.is_empty());
        assert_eq!(report.errors.len(), 2);
        assert!(connection.transport.steps.is_empty());
    }

    #[test]
    fn saved_mapping_lost_ack_retains_previous_readback_and_both_errors() {
        let mut steps = buttons();
        let primary = vec![0, 0x50, 0, 0, 0x50];
        steps.extend([
            (7, 2, vec![0, 0x50], vec![0, 0x50, 0, 0, 0x51, 0]),
            (7, 3, primary.clone(), primary),
            (7, 2, vec![0, 0x50], vec![0, 0x50, 0, 0, 0, 0]),
            current(0, 0),
            (7, 3, vec![0, 0xc3, 0, 0, 0x50], vec![]),
        ]);
        let mut connection = client(steps);
        connection.transport.lose_last_reply = true;
        let report = connection
            .apply_button_mappings(
                "mouse",
                &BTreeMap::from([(0x50, 0x50), (0xc3, 0x50)]),
                |client| client.is_healthy().then_some(()).ok_or_else(stale_mapping),
            )
            .unwrap();

        assert_eq!(report.applied, ["Button 0x0050 (readback verified)"]);
        assert_eq!(report.errors.len(), 2);
        assert!(report.errors[0].contains("Button 0x00C3: The device did not confirm"));
        assert!(report.errors[1].starts_with("Device check after button mappings:"));
        assert!(connection.transport.steps.is_empty());
    }

    #[test]
    fn incompatible_group_primary_click_and_changed_connection_send_no_write() {
        let mut outside_group = client(buttons());
        assert!(
            outside_group
                .remap_control(&report(0, None), 0xc4, |_| Ok(()))
                .is_err()
        );
        assert!(outside_group.transport.steps.is_empty());
        let mut primary = client(buttons());
        let expected = Reporting {
            control_id: 0x50,
            flags: 0,
            mapped_to: None,
        };
        assert!(primary.remap_control(&expected, 0xc3, |_| Ok(())).is_err());
        assert!(primary.transport.steps.is_empty());
        let mut replaced = buttons();
        replaced.push(current(0, 0));
        let mut replaced = client(replaced);
        assert!(
            replaced
                .remap_control(&report(0, None), 0x50, |_| Err(stale_mapping()))
                .is_err()
        );
        assert!(replaced.transport.steps.is_empty());
    }

    #[test]
    fn stale_or_diverted_button_is_left_alone_and_a_mismatch_is_uncertain() {
        let stale = (report(0, Some(0x50)), 0);
        let diverted = [0x01, 0x04, 0x10, 0x40, 0x400].map(|flags| (report(flags, None), flags));
        for (baseline, flags) in std::iter::once(stale).chain(diverted) {
            let mut steps = buttons();
            steps.push(current(flags, 0));
            let mut client = client(steps);
            assert!(
                client
                    .remap_control(&baseline, 0x50, |_| panic!("unexpected write"))
                    .is_err()
            );
            assert!(client.transport.steps.is_empty());
        }
        let mut steps = buttons();
        let payload = vec![0, 0xc3, 0, 0, 0x50];
        steps.extend([
            current(0, 0),
            (7, 3, payload.clone(), payload),
            current(4, 0x50),
        ]);
        let mut client = client(steps);
        let message = client
            .remap_control(&report(0, None), 0x50, |_| Ok(()))
            .unwrap_err()
            .to_string();
        assert!(message.contains("did not confirm"));
        assert!(client.transport.steps.is_empty());
    }

    #[test]
    fn rejects_incomplete_and_invalid_control_metadata() {
        let row = [0, 0x52, 0, 0x3a, 0x31, 1, 2, 1, 0];
        assert!(parse_row(0, &row[..5]).is_err());
        assert!(parse_row(1, &row[..7]).is_err());
        assert!(parse_row(2, &row[..8]).is_err());
        let mut bad = row;
        bad[6] = 9;
        assert!(parse_row(2, &bad).is_err());
        bad = row;
        bad[1] = 0;
        assert!(parse_row(2, &bad).is_err());
    }
}
