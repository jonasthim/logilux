use super::{
    Device,
    hidpp::{Hidpp, ReportSupport},
    hidpp_controls::HidppState,
    transport::{Hidraw, Transport},
};
use crate::error::{Error, Result};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct HidppAddress {
    pub index: u8,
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
    if let Some(kind) = &state.kind
        && kind != "UNKNOWN"
    {
        device.kind = kind.clone();
    }
    if index != 255 {
        let unit = state.identity.as_deref().unwrap_or("unidentified");
        device.id = format!("{}:hidpp:{index}:{unit}", parent.id);
        device.name = format!(
            "{} · receiver slot {index}",
            state.name.as_deref().unwrap_or(&parent.name)
        );
        if state.dpi.is_some() {
            device.kind = "MOUSE".into();
        }
    }
    device.battery = state.battery.as_ref().and_then(|b| b.percent);
    device.status = "HID++ feature controls implemented; physical verification pending".into();
    device.hidpp = Some(HidppAddress {
        index,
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
    let reports = parent
        .hidpp
        .as_ref()
        .ok_or_else(|| Error::Unavailable("No HID++ control interface is advertised".into()))?
        .reports;
    let mut receiver = None;
    if let Ok(mut client) = open(255, reports) {
        let state = client.state()?;
        let endpoint = ProbedDevice {
            device: endpoint_device(parent, 255, &state),
            state,
        };
        if endpoint.state.kind.as_deref() != Some("RECEIVER") {
            return Ok(vec![endpoint]);
        }
        receiver = Some(endpoint);
    }
    let mut found = Vec::new();
    for index in 1..=6 {
        if let Ok(mut client) = open(index, reports) {
            let state = client.state()?;
            found.push(ProbedDevice {
                device: endpoint_device(parent, index, &state),
                state,
            });
        }
    }
    if found.is_empty()
        && let Some(receiver) = receiver
    {
        return Ok(vec![receiver]);
    }
    if found.is_empty() {
        return Err(Error::Unavailable(
            "No awake HID++2 endpoint answered. Wake/reconnect the device and check hidraw access."
                .into(),
        ));
    }
    Ok(found)
}
pub fn probe(parent: &Device) -> Result<Vec<ProbedDevice>> {
    if parent.hidpp.as_ref().is_some_and(|a| a.parent_id.is_some()) {
        let mut client = open_verified(parent)?;
        let state = client.state()?;
        let mut device = parent.clone();
        device.battery = state.battery.as_ref().and_then(|b| b.percent);
        return Ok(vec![ProbedDevice { device, state }]);
    }
    let path = parent
        .hid_path
        .as_deref()
        .ok_or_else(|| Error::Unavailable("HID path is missing".into()))?;
    probe_with(parent, |index, reports| {
        Hidpp::connect(Hidraw::open(path)?, index, reports)
    })
}
pub fn open_verified(device: &Device) -> Result<Hidpp<Hidraw>> {
    let address = device
        .hidpp
        .as_ref()
        .ok_or_else(|| Error::Unavailable("No HID++ endpoint was discovered".into()))?;
    let path = device
        .hid_path
        .as_deref()
        .ok_or_else(|| Error::Unavailable("HID path is missing".into()))?;
    let mut client = Hidpp::connect(Hidraw::open(path)?, address.index, address.reports)?;
    verify_identity(&mut client, address)?;
    Ok(client)
}
pub fn verify_identity<T: Transport>(client: &mut Hidpp<T>, address: &HidppAddress) -> Result<()> {
    if address.parent_id.is_some() && address.identity.is_none() {
        return Err(Error::Unavailable(
            "Receiver endpoint has no stable unit identity; writes are disabled".into(),
        ));
    }
    let actual = client.identity()?;
    if address.identity.is_some() && actual != address.identity {
        return Err(Error::Unavailable(
            "Receiver slot/device changed. Read devices again before applying settings.".into(),
        ));
    }
    Ok(())
}

#[derive(Default)]
pub struct DeviceRegistry {
    entries: BTreeMap<String, ProbedDevice>,
}
impl DeviceRegistry {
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
                let mut receiver = parent.clone();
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
    pub fn states(&self) -> BTreeMap<String, HidppState> {
        self.entries
            .iter()
            .map(|(id, e)| (id.clone(), e.state.clone()))
            .collect()
    }
}
