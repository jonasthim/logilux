use super::{
    Connections, Device,
    hidpp::{Hidpp, ReportSupport},
    hidpp_controls::HidppState,
    transport::{Hidraw, Transport},
};
use crate::error::{Error, Result};
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeMap,
    path::Path,
    time::{Duration, Instant},
};

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct HidppAddress {
    pub index: u8,
    #[serde(default)]
    pub bluetooth: bool,
    pub reports: ReportSupport,
    pub parent_id: Option<String>,
    pub identity: Option<String>,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ProbedDevice {
    pub device: Device,
    pub state: HidppState,
}

pub fn endpoint_device(parent: &Device, index: u8, state: &HidppState) -> Device {
    let mut device = parent.clone();
    let reports = parent.hidpp.as_ref().map(|a| a.reports).unwrap_or_default();
    if index != 255 && parent.kind == "RECEIVER" {
        device.kind = "UNKNOWN".into();
        device.model_id.clear();
        device.capabilities.clear();
        device.name = "Paired device".into();
    }
    if let Some(kind) = &state.kind
        && kind != "UNKNOWN"
        && parent.kind != "ILLUMINATION_LIGHT"
    {
        device.kind = kind.clone();
    }
    if index != 255 {
        let unit = state.identity.as_deref().unwrap_or("unidentified");
        device.id = format!("{}:hidpp:{index}:{unit}", parent.id);
        device.name = format!(
            "{} · receiver slot {index}",
            state.name.as_deref().unwrap_or(&device.name)
        );
    }
    if state.dpi.is_some() && parent.kind != "ILLUMINATION_LIGHT" {
        device.kind = "MOUSE".into();
    }
    if index == 255 && parent.kind == "RECEIVER" && device.kind != "RECEIVER" {
        device.model_id.clear();
        device.capabilities.clear();
        if let Some(name) = &state.name {
            device.name = name.clone();
        }
    }
    device.battery = state.battery.as_ref().and_then(|b| b.percent);
    device.status = "Last-observed HID++ endpoint; physical verification pending".into();
    device.hidpp = Some(HidppAddress {
        index,
        bluetooth: parent.hidpp.as_ref().is_some_and(|a| a.bluetooth),
        reports,
        parent_id: (index != 255).then(|| parent.id.clone()),
        identity: state.identity.clone(),
    });
    device
}

pub fn probe_with<T: Transport>(
    parent: &Device,
    mut open: impl FnMut(u8, ReportSupport) -> Result<Hidpp<T>>,
) -> Result<Vec<ProbedDevice>> {
    let address = parent
        .hidpp
        .as_ref()
        .ok_or_else(|| Error::Unavailable("No HID++ control interface is advertised".into()))?;
    let reports = address.reports;
    if let Some(parent_id) = &address.parent_id {
        let index = address.index;
        let mut reopen = || open(index, reports);
        let client = reopen()?;
        let state = if let Some(identity) = address.identity.as_deref() {
            client.state_confirmed(Some(identity), |client| verify_identity(client, address))?
        } else {
            client.state_with_reconnect(reopen)
        };
        let mut physical = parent.clone();
        physical.id = parent_id.clone();
        return Ok(vec![ProbedDevice {
            device: endpoint_device(&physical, index, &state),
            state,
        }]);
    }
    let mut receiver = None;
    match open(255, reports) {
        Ok(client) => {
            let state = if parent.kind == "ILLUMINATION_LIGHT" {
                client.light_state_with_reconnect(|| open(255, reports))
            } else {
                client.state_with_reconnect(|| open(255, reports))
            };
            let entry = ProbedDevice {
                device: endpoint_device(parent, 255, &state),
                state,
            };
            if parent.kind == "ILLUMINATION_LIGHT"
                || entry.state.kind.as_deref() != Some("RECEIVER")
            {
                return Ok(vec![entry]);
            }
            receiver = Some(entry);
        }
        Err(Error::Io(e)) => return Err(e.into()),
        Err(_) => {}
    }
    let mut found = Vec::new();
    for index in 1..=6 {
        match open(index, reports) {
            Ok(client) => {
                let state = client.state_with_reconnect(|| open(index, reports));
                found.push(ProbedDevice {
                    device: endpoint_device(parent, index, &state),
                    state,
                });
            }
            Err(Error::Io(e)) => return Err(e.into()),
            Err(_) => {}
        }
    }
    if let Some(receiver) = receiver
        && (found.is_empty() || receiver.state.pairing.is_some())
    {
        found.insert(0, receiver);
    }
    if found.is_empty() {
        return Err(Error::Unavailable(
            "No HID++ endpoint responded; receiver may be disconnected or inaccessible".into(),
        ));
    }
    Ok(found)
}
pub fn probe(parent: &Device) -> Result<Vec<ProbedDevice>> {
    probe_until(parent, Instant::now() + Duration::from_secs(5))
}

pub(crate) fn probe_until(parent: &Device, deadline: Instant) -> Result<Vec<ProbedDevice>> {
    let path = parent
        .hid_path
        .as_deref()
        .ok_or_else(|| Error::Unavailable("HID path is missing".into()))?;
    let bluetooth = parent.hidpp.as_ref().is_some_and(|a| a.bluetooth);
    let result = probe_with(parent, |index, reports| {
        open_endpoint(
            path,
            index,
            reports,
            bluetooth,
            Some(deadline),
            true,
            super::hidpp::SOFTWARE_ID,
        )
    });
    if Instant::now() >= deadline {
        return Err(Error::Timeout);
    }
    result
}
/// Read an additional child whose slot was observed on a modern receiver.
pub(crate) fn probe_announced_slot(
    sysfs: &Path,
    connections: &Connections,
    receiver: &Device,
    slot: u8,
    deadline: Instant,
) -> Result<ProbedDevice> {
    let address = receiver
        .hidpp
        .as_ref()
        .filter(|address| {
            address.index == 0xff && address.parent_id.is_none() && !address.bluetooth
        })
        .ok_or_else(|| Error::Unavailable("No USB receiver control interface".into()))?;
    if !(7..=0xfe).contains(&slot) {
        return Err(Error::Unavailable("Invalid announced receiver slot".into()));
    }
    let path = receiver
        .hid_path
        .as_deref()
        .ok_or_else(|| Error::Unavailable("HID path is missing".into()))?;
    let check = || verify_current_interface(sysfs, connections, receiver);
    check()?;
    let mut client = open_endpoint(
        path,
        slot,
        address.reports,
        false,
        Some(deadline),
        true,
        super::hidpp::SOFTWARE_ID,
    )?;
    let identity = client
        .identity()?
        .ok_or_else(|| Error::Unavailable("Announced device has no stable unit identity".into()))?;
    let mut child_address = address.clone();
    child_address.index = slot;
    child_address.parent_id = Some(receiver.id.clone());
    child_address.identity = Some(identity.clone());
    let state = client.state_confirmed(Some(&identity), |client| {
        check()?;
        verify_identity(client, &child_address)
    })?;
    check()?;
    if Instant::now() >= deadline {
        return Err(Error::Timeout);
    }
    Ok(ProbedDevice {
        device: endpoint_device(receiver, slot, &state),
        state,
    })
}

/// Ping each supported child address without reading its settings.
pub(crate) fn responding_receiver_slots(device: &Device, deadline: Instant) -> Result<Vec<u8>> {
    let address = device
        .hidpp
        .as_ref()
        .ok_or_else(|| Error::Unavailable("No HID++ interface is advertised".into()))?;
    let path = device
        .hid_path
        .as_deref()
        .ok_or_else(|| Error::Unavailable("HID path is missing".into()))?;
    let mut slots = Vec::new();
    for index in 1..=6 {
        match open_endpoint(
            path,
            index,
            address.reports,
            false,
            Some(deadline),
            true,
            super::hidpp::SOFTWARE_ID,
        ) {
            Ok(_) => slots.push(index),
            Err(Error::Io(error)) => return Err(error.into()),
            Err(_) => {}
        }
    }
    if Instant::now() >= deadline {
        return Err(Error::Timeout);
    }
    Ok(slots)
}

pub fn open_verified(device: &Device) -> Result<Hidpp<Hidraw>> {
    open_verified_native(device, None, true, super::hidpp::SOFTWARE_ID)
}

pub(crate) fn open_current_verified(
    sysfs: &Path,
    connections: &Connections,
    device: &Device,
    deadline: Instant,
) -> Result<Hidpp<Hidraw>> {
    open_current_verified_with_wait(
        sysfs,
        connections,
        device,
        deadline,
        true,
        super::hidpp::SOFTWARE_ID,
    )
}

pub(crate) fn try_open_current_verified(
    sysfs: &Path,
    connections: &Connections,
    device: &Device,
    deadline: Instant,
) -> Result<Hidpp<Hidraw>> {
    open_current_verified_with_wait(
        sysfs,
        connections,
        device,
        deadline,
        false,
        super::hidpp::SOFTWARE_ID,
    )
}

pub(crate) fn open_lighting_verified(
    sysfs: &Path,
    connections: &Connections,
    device: &Device,
    deadline: Instant,
    software_id: u8,
    software_ids: &mut super::hidpp_controls::LightingSoftwareIds,
    wait_for_interface: bool,
) -> Result<Hidpp<Hidraw>> {
    verify_current_interface(sysfs, connections, device)?;
    let address = device
        .hidpp
        .as_ref()
        .ok_or_else(|| Error::Unavailable("No HID++ endpoint was discovered".into()))?;
    let path = device
        .hid_path
        .as_deref()
        .ok_or_else(|| Error::Unavailable("HID path is missing".into()))?;
    let handle = Hidraw::open_command(path, deadline, wait_for_interface)?;
    let mut client = Hidpp::connect_bus_with_reply_status(
        handle,
        address.index,
        address.reports,
        address.bluetooth && address.index == 255,
        Some(deadline),
        software_id,
    )
    .map_err(|(error, reply_pending)| {
        if reply_pending {
            software_ids.retire(software_id);
        }
        error
    })?;
    verify_identity(&mut client, address).inspect_err(|_| {
        if !client.is_healthy() {
            software_ids.retire(software_id);
        }
    })?;
    verify_current_interface(sysfs, connections, device)?;
    Ok(client)
}

pub(crate) fn read_tracked_device<T: Transport>(
    client: Hidpp<T>,
    device: &Device,
    full_settings: bool,
    software_ids: &mut super::hidpp_controls::LightingSoftwareIds,
) -> Result<Vec<ProbedDevice>> {
    let address = device
        .hidpp
        .as_ref()
        .ok_or_else(|| Error::Unavailable("No HID++ endpoint was discovered".into()))?;
    let software_id = client.software_id();
    let state = client
        .state_confirmed_with_reply_status(address.identity.as_deref(), full_settings, |client| {
            verify_identity(client, address)
        })
        .map_err(|(error, reply_pending)| {
            if reply_pending {
                software_ids.retire(software_id);
            }
            error
        })?;
    let mut parent = device.clone();
    if let Some(parent_id) = &address.parent_id {
        parent.id.clone_from(parent_id);
    }
    Ok(vec![ProbedDevice {
        device: endpoint_device(&parent, address.index, &state),
        state,
    }])
}

fn verify_current_interface(
    sysfs: &Path,
    connections: &Connections,
    device: &Device,
) -> Result<()> {
    connections
        .owns_hid(sysfs, device)
        .then_some(())
        .ok_or_else(|| {
            Error::Unavailable("HID interface changed; refresh the device before applying.".into())
        })
}

fn open_current_verified_with_wait(
    sysfs: &Path,
    connections: &Connections,
    device: &Device,
    deadline: Instant,
    wait: bool,
    software_id: u8,
) -> Result<Hidpp<Hidraw>> {
    verify_current_interface(sysfs, connections, device)?;
    let client = open_verified_native(device, Some(deadline), wait, software_id)?;
    verify_current_interface(sysfs, connections, device)?;
    Ok(client)
}

fn open_verified_native(
    device: &Device,
    deadline: Option<Instant>,
    wait: bool,
    software_id: u8,
) -> Result<Hidpp<Hidraw>> {
    let address = device
        .hidpp
        .as_ref()
        .ok_or_else(|| Error::Unavailable("No HID++ endpoint was discovered".into()))?;
    let path = device
        .hid_path
        .as_deref()
        .ok_or_else(|| Error::Unavailable("HID path is missing".into()))?;
    let mut client = open_endpoint(
        path,
        address.index,
        address.reports,
        address.bluetooth,
        deadline,
        wait,
        software_id,
    )?;
    verify_identity(&mut client, address)?;
    Ok(client)
}

fn open_endpoint(
    path: &Path,
    index: u8,
    reports: ReportSupport,
    bluetooth: bool,
    deadline: Option<Instant>,
    wait: bool,
    software_id: u8,
) -> Result<Hidpp<Hidraw>> {
    if deadline.is_some_and(|deadline| Instant::now() >= deadline) {
        return Err(Error::Timeout);
    }
    // A hidraw interface can carry several receiver slots. HID++ replies
    // are broadcast to open descriptors, so reserve the interface for the
    // command session before sending any request.
    let lock_deadline = deadline.unwrap_or_else(|| Instant::now() + Duration::from_secs(5));
    Hidpp::connect_bus_with_id(
        Hidraw::open_command(path, lock_deadline, wait)?,
        index,
        reports,
        bluetooth && index == 255,
        deadline,
        software_id,
    )
}
pub fn verify_identity<T: Transport>(client: &mut Hidpp<T>, address: &HidppAddress) -> Result<()> {
    if address.parent_id.is_some() && address.identity.is_none() {
        return Err(Error::Unavailable(
            "Receiver endpoint has no stable unit identity; writes are disabled".into(),
        ));
    }
    let actual = client.identity()?;
    if address.identity.is_some() && actual != address.identity {
        return Err(Error::HidDeviceChanged(
            "Receiver slot/device changed. Read devices again before applying settings.",
        ));
    }
    Ok(())
}

#[derive(Default)]
pub struct DeviceRegistry {
    entries: BTreeMap<String, ProbedDevice>,
}
impl DeviceRegistry {
    pub(crate) fn observe_endpoint(&mut self, entry: ProbedDevice) {
        if let Some(address) = &entry.device.hidpp
            && address.parent_id.is_some()
        {
            self.entries.retain(|_, previous| {
                previous.device.hidpp.as_ref().is_none_or(|previous| {
                    previous.parent_id != address.parent_id || previous.index != address.index
                })
            });
        }
        self.entries.insert(entry.device.id.clone(), entry);
    }

    pub fn replace(&mut self, parent: &Device, entries: Vec<ProbedDevice>) {
        self.entries.retain(|id, entry| {
            id != &parent.id
                && entry
                    .device
                    .hidpp
                    .as_ref()
                    .and_then(|a| a.parent_id.as_ref())
                    != Some(&parent.id)
        });
        for entry in entries {
            self.entries.insert(entry.device.id.clone(), entry);
        }
    }
    pub fn devices(&mut self, physical: &[Device]) -> Vec<Device> {
        self.entries.retain(|_, entry| {
            let address = entry.device.hidpp.as_ref();
            let parent = address
                .and_then(|a| a.parent_id.as_ref())
                .unwrap_or(&entry.device.id);
            physical
                .iter()
                .any(|d| &d.id == parent && d.hid_path == entry.device.hid_path)
        });
        let mut result = Vec::new();
        for parent in physical {
            let children: Vec<_> = self
                .entries
                .values()
                .filter(|e| {
                    e.device.hidpp.as_ref().and_then(|a| a.parent_id.as_ref()) == Some(&parent.id)
                })
                .collect();
            if children.is_empty() {
                result.push(
                    self.entries
                        .get(&parent.id)
                        .map(|p| p.device.clone())
                        .unwrap_or_else(|| parent.clone()),
                );
            } else {
                // Keep the receiver selectable while an existing draft is open.
                let mut receiver = self
                    .entries
                    .get(&parent.id)
                    .filter(|entry| entry.state.pairing.is_some())
                    .map(|entry| entry.device.clone())
                    .unwrap_or_else(|| parent.clone());
                receiver.status = format!("Receiver: {} last-observed endpoints", children.len());
                result.push(receiver);
                result.extend(children.into_iter().map(|p| p.device.clone()));
            }
        }
        result
    }
    pub fn resolve(&mut self, physical: &[Device], id: &str) -> Result<Device> {
        self.devices(physical)
            .into_iter()
            .chain(physical.iter().cloned())
            .find(|d| d.id == id)
            .ok_or_else(|| {
                Error::Unavailable("Device is disconnected or its receiver identity changed".into())
            })
    }

    pub(crate) fn resolve_profile_endpoint(
        &mut self,
        physical: &[Device],
        id: &str,
    ) -> Result<Device> {
        self.resolve(physical, id)
            .or_else(|error| saved_receiver_endpoint(physical, id).ok_or(error))
    }
    pub fn states(&self) -> BTreeMap<String, HidppState> {
        self.entries
            .iter()
            .map(|(id, e)| (id.clone(), e.state.clone()))
            .collect()
    }
}

fn saved_receiver_endpoint(physical: &[Device], id: &str) -> Option<Device> {
    let (parent, endpoint) = id.rsplit_once(":hidpp:")?;
    let (slot, identity) = endpoint.split_once(':')?;
    let slot = slot
        .parse::<u8>()
        .ok()
        .filter(|index| (1..=0xfe).contains(index))?;
    if identity.len() != 20 || !identity.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return None;
    }
    let mut matching = physical.iter().filter(|device| device.id == parent);
    let receiver = matching.next().filter(|_| matching.next().is_none())?;
    let mut device = receiver.clone();
    let address = device.hidpp.as_mut()?;
    if slot > 6 && (address.index != 0xff || address.bluetooth || address.parent_id.is_some()) {
        return None;
    }
    address.index = slot;
    address.identity = Some(identity.to_owned());
    address.parent_id = Some(parent.to_owned());
    device.id = id.into();
    device.kind = "UNKNOWN".into();
    if receiver.kind == "RECEIVER" {
        device.model_id.clear();
        device.capabilities.clear();
        device.name = "Paired device".into();
    }
    Some(device)
}

#[cfg(test)]
mod tests {
    use super::*;

    struct ModeProbe {
        retired_reply: Option<Vec<u8>>,
        withhold_mode: bool,
        unit: u8,
        kind_response: Option<u8>,
        replies: std::collections::VecDeque<Vec<u8>>,
    }

    impl Transport for ModeProbe {
        fn send(&mut self, data: &[u8]) -> Result<()> {
            let mut reply = vec![0; 20];
            reply[..4].copy_from_slice(&[0x11, data[1], data[2], data[3]]);
            match (data[2], data[3] >> 4) {
                (0, 1) => reply[4..7].copy_from_slice(&[2, 0, data[6]]),
                (0, 0) => {
                    reply[4] = match u16::from_be_bytes([data[4], data[5]]) {
                        3 => 2,
                        5 if self.kind_response.is_some() => 5,
                        0x8100 => 6,
                        0x2201 => 9,
                        _ => 0,
                    };
                }
                (2, 0) => {
                    reply[4..17].copy_from_slice(&[1, 0, 0, 0, self.unit, 0, 0, 0, 1, 0, 2, 0, 3]);
                }
                (5, 0) => {}
                (5, 2) => reply[4] = self.kind_response.unwrap(),
                (9, 0) => reply[4] = 1,
                (9, 1) => reply[5..7].copy_from_slice(&800u16.to_be_bytes()),
                (9, 2) => reply[5..7].copy_from_slice(&800u16.to_be_bytes()),
                (6, 2) => {
                    if self.withhold_mode {
                        return Ok(());
                    }
                    if let Some(retired) = self.retired_reply.take() {
                        self.replies.push_back(retired);
                    }
                    reply[4] = 1;
                }
                _ => panic!("unexpected HID++ probe request: {data:?}"),
            }
            self.replies.push_back(reply);
            Ok(())
        }

        fn receive(&mut self, _timeout: Duration) -> Result<Vec<u8>> {
            self.replies.pop_front().ok_or(Error::Timeout)
        }
    }

    #[test]
    fn a_timed_out_getter_cannot_supply_the_next_paired_probe() {
        use super::super::hidpp_controls::LightingSoftwareIds;

        let reports = ReportSupport {
            short: true,
            long: true,
            very_long: false,
        };
        let device = Device {
            id: "receiver:hidpp:1:00000001000100020003".into(),
            model_id: "fixture".into(),
            name: "Fixture receiver".into(),
            kind: "MOUSE".into(),
            usb_id: "046d:0000".into(),
            hid_path: None,
            capabilities: Vec::new(),
            status: String::new(),
            battery: None,
            hidpp: Some(HidppAddress {
                index: 1,
                bluetooth: false,
                reports,
                parent_id: Some("receiver".into()),
                identity: Some("00000001000100020003".into()),
            }),
        };
        let open_with_kind = |id, unit, withhold_mode, retired_reply, kind_response| {
            Hidpp::connect_with_software_id(
                ModeProbe {
                    retired_reply,
                    withhold_mode,
                    unit,
                    kind_response,
                    replies: Default::default(),
                },
                1,
                reports,
                None,
                id,
            )
            .unwrap()
        };
        let open = |id, unit, withhold_mode, retired_reply| {
            open_with_kind(id, unit, withhold_mode, retired_reply, Some(3))
        };
        let mut ids = LightingSoftwareIds::default();
        let first = ids.available(None).unwrap();
        assert!(read_tracked_device(open(first, 1, true, None), &device, true, &mut ids).is_err());
        let next = ids.available(None).unwrap();
        assert_ne!(first, next);

        let mut late = vec![0; 20];
        late[..5].copy_from_slice(&[0x11, 1, 6, 0x20 | first, 2]);
        let observed =
            read_tracked_device(open(next, 1, false, Some(late)), &device, true, &mut ids).unwrap();
        assert_eq!(observed[0].state.onboard_mode, Some(1));

        assert!(read_tracked_device(open(next, 2, false, None), &device, true, &mut ids).is_err());
        assert_eq!(ids.available(None), Some(next));

        let mut expired = open(next, 1, false, None);
        expired.set_operation_deadline(Some(Instant::now()));
        assert!(matches!(
            read_tracked_device(expired, &device, true, &mut ids),
            Err(Error::Timeout)
        ));
        assert_eq!(ids.available(None), Some(next));

        let profile_id = ids.available_background().unwrap();
        let profile_endpoint =
            read_tracked_device(open(profile_id, 1, true, None), &device, false, &mut ids).unwrap();
        assert_eq!(profile_endpoint[0].device.kind, "MOUSE");
        assert!(profile_endpoint[0].state.onboard_mode.is_none());

        for missing_kind in [None, Some(0xff)] {
            let fallback = read_tracked_device(
                open_with_kind(profile_id, 1, true, None, missing_kind),
                &device,
                false,
                &mut ids,
            )
            .unwrap();
            assert_eq!(fallback[0].device.kind, "MOUSE");
            assert!(fallback[0].state.dpi.is_some());
            assert!(fallback[0].state.onboard_mode.is_none());
        }

        for expected in [0x05, 0x04, 0x03, 0x02] {
            let background = ids.available_background().unwrap();
            assert_eq!(background, expected);
            assert!(
                read_tracked_device(open(background, 1, true, None), &device, true, &mut ids)
                    .is_err()
            );
        }
        assert!(ids.available_background().is_none());
        assert_eq!(ids.available(None), Some(next));
    }

    #[test]
    fn known_receiver_identity_does_not_become_a_paired_device_model() {
        let receiver = Device {
            id: "receiver".into(),
            model_id: "receiver_c54f".into(),
            name: "PRO LIGHTSPEED receiver".into(),
            kind: "RECEIVER".into(),
            usb_id: "046d:c54f".into(),
            hid_path: Some("/dev/fixture-only".into()),
            capabilities: Vec::new(),
            status: String::new(),
            battery: None,
            hidpp: Some(HidppAddress {
                index: 255,
                bluetooth: false,
                reports: ReportSupport::default(),
                parent_id: None,
                identity: None,
            }),
        };
        let state = HidppState {
            kind: Some("MOUSE".into()),
            name: Some("Fixture mouse".into()),
            identity: Some("0102030405060708090a".into()),
            ..Default::default()
        };
        let child = endpoint_device(&receiver, 2, &state);
        assert!(child.model_id.is_empty());
        assert_eq!(child.kind, "MOUSE");
        assert_eq!(child.name, "Fixture mouse · receiver slot 2");
        let unknown = endpoint_device(&receiver, 3, &HidppState::default());
        assert_eq!(unknown.kind, "UNKNOWN");
        assert_eq!(unknown.name, "Paired device · receiver slot 3");
        let root = endpoint_device(&receiver, 255, &HidppState::default());
        assert_eq!(root.model_id, "receiver_c54f");
        let proxied = endpoint_device(&receiver, 255, &state);
        assert!(proxied.model_id.is_empty());
        assert_eq!(proxied.name, "Fixture mouse");
        let saved = saved_receiver_endpoint(std::slice::from_ref(&receiver), &child.id).unwrap();
        assert!(saved.model_id.is_empty());
        assert_eq!(saved.kind, "UNKNOWN");
    }

    #[test]
    fn a_cold_receiver_endpoint_keeps_its_saved_unit_identity() {
        let receiver = Device {
            id: "receiver".into(),
            model_id: String::new(),
            name: "Fixture receiver".into(),
            kind: "RECEIVER".into(),
            usb_id: "046d:0000".into(),
            hid_path: Some("/dev/fixture-only".into()),
            capabilities: Vec::new(),
            status: String::new(),
            battery: None,
            hidpp: Some(HidppAddress {
                index: 255,
                bluetooth: false,
                reports: ReportSupport::default(),
                parent_id: None,
                identity: None,
            }),
        };
        let id = "receiver:hidpp:2:0102030405060708090a";
        let child = DeviceRegistry::default()
            .resolve_profile_endpoint(std::slice::from_ref(&receiver), id)
            .unwrap();
        assert_eq!(child.id, id);
        assert_eq!(child.hid_path, receiver.hid_path);
        let address = child.hidpp.unwrap();
        assert_eq!(address.index, 2);
        assert_eq!(address.identity.as_deref(), Some("0102030405060708090a"));
        assert_eq!(address.parent_id.as_deref(), Some("receiver"));
        assert!(
            saved_receiver_endpoint(
                std::slice::from_ref(&receiver),
                "receiver:hidpp:2:unidentified"
            )
            .is_none()
        );
        let extended_id = "receiver:hidpp:7:0102030405060708090a";
        let extended = DeviceRegistry::default()
            .resolve_profile_endpoint(std::slice::from_ref(&receiver), extended_id)
            .unwrap();
        assert_eq!(extended.hidpp.unwrap().index, 7);
        for invalid in [0, 255] {
            assert!(
                saved_receiver_endpoint(
                    std::slice::from_ref(&receiver),
                    &format!("receiver:hidpp:{invalid}:0102030405060708090a")
                )
                .is_none()
            );
        }
        let mut bluetooth = receiver.clone();
        bluetooth.hidpp.as_mut().unwrap().bluetooth = true;
        assert!(saved_receiver_endpoint(&[bluetooth], extended_id).is_none());
        assert!(saved_receiver_endpoint(&[receiver.clone(), receiver], id).is_none());
    }
}
