//! Read the user profile directory and its referenced sectors on HID++ 0x8100.
use super::{Connections, Device, hidpp::Hidpp, registry, transport::Transport};
use crate::error::{Error, Result};
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeSet,
    path::Path,
    time::{Duration, Instant},
};

mod editing;
mod name;
mod scalar_sensitivity;
mod sensitivity;
#[cfg(test)]
mod write_probe;
mod writing;

pub use editing::{ButtonLayer, GShiftAction, ShiftEdit};
#[cfg(feature = "desktop")]
pub(crate) use editing::{G_SHIFT_ACTIONS, G_SHIFT_TRIGGER, GShiftEdits};
#[cfg(feature = "desktop")]
pub(crate) use name::validate_profile_name;
pub use scalar_sensitivity::{ScalarLimits, ScalarSensitivity};
pub use sensitivity::{BunnyHopping, Sensitivity, StoredSensitivity};
#[cfg(feature = "desktop")]
pub(crate) use sensitivity::{DPI_STEP, DpiStage, MAX_DPI, MIN_DPI, RATES};
pub use writing::WriteOutcome;

const WRITE_PREPARE: Duration = Duration::from_secs(8);
// Eighteen write requests, thirty-two verification reads and the identity
// check can each need the full HID++ reply timeout. Keep that time available
// before Begin even if planning was slow.
const WRITE_FINISH: Duration = Duration::from_secs(24);
// A kernel USB send already in progress can outlast the transport deadline.
pub(crate) const WRITE_BUDGET: Duration = WRITE_PREPARE
    .saturating_add(WRITE_FINISH)
    .saturating_add(Duration::from_secs(5));

const READ_SIZE: usize = 16;
const DIRECTORY: u16 = 0;
const GET_MODE: u8 = 2;
const SET_CURRENT_PROFILE: u8 = 3;
const GET_CURRENT_PROFILE: u8 = 4;
pub(crate) const SELECT_BUDGET: Duration = Duration::from_secs(8);
const SELECT_FINISH: Duration = Duration::from_secs(2);
const READ_MEMORY: u8 = 5;
const BUTTON_RECORD_SIZE: usize = 4;

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct Backup {
    pub schema_version: u32,
    pub model_id: String,
    pub usb_id: String,
    pub memory_model: u8,
    pub profile_format: u8,
    pub macro_format: u8,
    pub sector_size: u16,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub selected_slot: Option<u8>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub onboard_mode: Option<u8>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scalar_limits: Option<ScalarLimits>,
    pub directory_hex: String,
    pub profiles: Vec<ProfileSector>,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct ProfileSector {
    pub slot: u8,
    pub address: u16,
    pub flag: u8,
    pub data_hex: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub g_shift: Option<ShiftedButtons>,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct ShiftedButtons {
    /// One-based onboard button slots whose normal action activates G-SHIFT.
    pub trigger_slots: Vec<u8>,
    /// Four-byte firmware records in onboard button order.
    pub alternate_actions: Vec<[u8; 4]>,
}

pub(crate) fn is_g_shift_trigger(action: [u8; BUTTON_RECORD_SIZE]) -> bool {
    action[0] >> 4 == 0x09 && action[1] == 0x0b
}

struct ButtonTables {
    normal: usize,
    alternate: usize,
    capacity: usize,
}

impl ButtonTables {
    fn for_profile_format(profile_format: u8) -> Option<Self> {
        match profile_format {
            1..=5 => Some(Self {
                normal: 0x20,
                alternate: 0x60,
                capacity: 16,
            }),
            6..=8 => Some(Self {
                normal: 0x30,
                alternate: 0x70,
                capacity: 12,
            }),
            _ => None,
        }
    }

    fn shifted_buttons(&self, raw: &[u8], count: usize) -> Option<ShiftedButtons> {
        if !(1..=self.capacity).contains(&count) {
            return None;
        }
        let (payload, _) = raw.split_last_chunk::<2>()?;
        let table_size = count * BUTTON_RECORD_SIZE;
        let (normal, _) = payload
            .get(self.normal..self.normal + table_size)?
            .as_chunks::<BUTTON_RECORD_SIZE>();
        let (alternate, _) = payload
            .get(self.alternate..self.alternate + table_size)?
            .as_chunks::<BUTTON_RECORD_SIZE>();
        let trigger_slots = normal
            .iter()
            .zip(1..)
            .filter(|(action, _)| is_g_shift_trigger(**action))
            .map(|(_, slot)| slot)
            .collect();
        Some(ShiftedButtons {
            trigger_slots,
            alternate_actions: alternate.to_vec(),
        })
    }
}

struct Geometry {
    memory_model: u8,
    profile_format: u8,
    macro_format: u8,
    slots: u8,
    sectors: u8,
    size: u16,
    shifted_button_count: Option<u8>,
}

impl Geometry {
    fn parse(reply: &[u8]) -> Result<Self> {
        let header = reply
            .first_chunk::<9>()
            .ok_or_else(|| Error::Protocol("Incomplete onboard memory geometry".into()))?;
        let geometry = Self {
            memory_model: header[0],
            profile_format: header[1],
            macro_format: header[2],
            slots: header[3],
            sectors: header[6],
            size: u16::from_be_bytes([header[7], header[8]]),
            shifted_button_count: reply
                .get(9)
                .is_some_and(|flags| flags & 0x03 == 0x02)
                .then_some(header[5]),
        };
        // These bounds limit the explicit service operation; profile payloads
        // stay opaque so their internal formats do not affect sector reads.
        if geometry.memory_model != 1
            || geometry.profile_format == 0
            || !(1..=32).contains(&geometry.slots)
            || geometry.sectors <= geometry.slots
            || !(READ_SIZE..=1024).contains(&usize::from(geometry.size))
            || usize::from(geometry.size) < 4 * (usize::from(geometry.slots) + 1) + 2
        {
            return Err(Error::Unavailable(
                "The device reports an unsupported onboard memory layout".into(),
            ));
        }
        Ok(geometry)
    }

    fn shifted_buttons(&self, raw: &[u8]) -> Option<ShiftedButtons> {
        ButtonTables::for_profile_format(self.profile_format)?
            .shifted_buttons(raw, usize::from(self.shifted_button_count?))
    }

    fn entries(&self, raw: &[u8]) -> Result<Vec<(u16, u8)>> {
        if raw.iter().all(|&byte| byte == 0) || raw.iter().all(|&byte| byte == 0xff) {
            return Err(no_profiles());
        }
        check_crc(DIRECTORY, raw)?;
        let mut entries = Vec::new();
        let mut seen = BTreeSet::new();
        let (directory_entries, _) = raw[..raw.len() - 2].as_chunks::<4>();
        for entry in directory_entries {
            let address = u16::from_be_bytes([entry[0], entry[1]]);
            if address == 0xffff {
                return if entries.is_empty() {
                    Err(no_profiles())
                } else {
                    Ok(entries)
                };
            }
            if !(1..u16::from(self.sectors)).contains(&address)
                || !seen.insert(address)
                || entries.len() == usize::from(self.slots)
            {
                return Err(Error::Protocol(
                    "Invalid onboard profile address or slot count in the directory".into(),
                ));
            }
            entries.push((address, entry[2]));
        }
        Err(Error::Protocol(
            "Onboard profile directory has no end marker".into(),
        ))
    }
}

fn no_profiles() -> Error {
    Error::Unavailable("The device has no saved user profiles in onboard memory".into())
}

pub(crate) fn read(
    sysfs: &Path,
    connections: &Connections,
    device: &Device,
) -> Result<(
    Backup,
    Option<WriteObservation>,
    Option<SelectionObservation>,
)> {
    let address = device
        .hidpp
        .as_ref()
        .filter(|address| address.reports.long || address.reports.very_long)
        .ok_or_else(|| {
            Error::Unavailable("This connection has no onboard profile reader".into())
        })?;
    let deadline = Instant::now() + Duration::from_secs(5);
    let mut client = registry::open_current_verified(sysfs, connections, device, deadline)?;
    let (mut backup, known_write_layout) =
        read_verified(&mut client, &device.model_id, &device.usb_id, |client| {
            registry::verify_identity(client, address)
        })?;
    if !connections.owns_hid(sysfs, device) {
        return Err(Error::Unavailable(
            "Device connection changed during the onboard profile read".into(),
        ));
    }
    if client.is_healthy()
        && (known_write_layout && backup.selected_slot.is_some()
            || !backup.selectable_slots().is_empty())
        && let Ok(Some(mode)) = client.onboard_mode()
    {
        registry::verify_identity(&mut client, address)?;
        if !connections.owns_hid(sysfs, device) {
            return Err(Error::Unavailable(
                "Device connection changed during the onboard profile read".into(),
            ));
        }
        backup.onboard_mode = Some(mode);
    }
    let write = known_write_layout
        .then(|| WriteObservation::new(connections, device, &backup))
        .flatten();
    let selection = if backup.onboard_mode == Some(1) && !backup.selectable_slots().is_empty() {
        SelectionObservation::new(connections, device, &backup)
    } else {
        None
    };
    Ok((backup, write, selection))
}

/// A connection-bound, single-use offer to select a reported enabled user slot.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct SelectionOffer {
    pub approval: uuid::Uuid,
    pub slots: Vec<u8>,
}
impl SelectionOffer {
    pub(crate) fn valid_for(&self, backup: &Backup) -> bool {
        !self.approval.is_nil() && !self.slots.is_empty() && self.slots == backup.selectable_slots()
    }
}

pub(crate) struct SelectionObservation {
    pub(crate) offer: SelectionOffer,
    connection: super::observation::Hid,
    address: registry::HidppAddress,
    backup: Backup,
}
impl SelectionObservation {
    pub(crate) fn new(connections: &Connections, device: &Device, backup: &Backup) -> Option<Self> {
        let slots = backup.selectable_slots();
        if slots.is_empty() {
            return None;
        }
        Some(Self {
            offer: SelectionOffer {
                approval: uuid::Uuid::new_v4(),
                slots,
            },
            connection: connections.observed_hid(device)?.clone(),
            address: device.hidpp.clone()?,
            backup: backup.clone(),
        })
    }
    pub(crate) fn matches(&self, connections: &Connections, device: &Device) -> bool {
        connections.observed_hid(device) == Some(&self.connection)
            && device.hidpp.as_ref() == Some(&self.address)
    }
    pub(crate) fn select(
        &self,
        sysfs: &Path,
        connections: &Connections,
        device: &Device,
        slot: u8,
        deadline: Instant,
    ) -> Result<()> {
        let stale =
            || Error::Unavailable("Read onboard profiles again before choosing a slot.".into());
        if !self.matches(connections, device)
            || !connections.owns_hid(sysfs, device)
            || !self.offer.slots.contains(&slot)
        {
            return Err(stale());
        }
        let mut client =
            registry::open_current_verified(sysfs, connections, device, deadline - SELECT_FINISH)?;
        select_verified(&mut client, &self.backup, slot, deadline, |client| {
            if !connections.owns_hid(sysfs, device) {
                return Err(stale());
            }
            registry::verify_identity(client, &self.address)?;
            if !connections.owns_hid(sysfs, device) {
                return Err(stale());
            }
            Ok(())
        })
    }
}

fn select_verified<T: Transport>(
    client: &mut Hidpp<T>,
    expected: &Backup,
    slot: u8,
    deadline: Instant,
    mut verify_identity: impl FnMut(&mut Hidpp<T>) -> Result<()>,
) -> Result<()> {
    let stale = || {
        Error::Unavailable(
            "Onboard selection or profile contents changed. Read onboard profiles again.".into(),
        )
    };
    let target = expected
        .profiles
        .iter()
        .find(|profile| profile.slot == slot && expected.selectable_slots().contains(&slot))
        .ok_or_else(stale)?;
    let (observed, feature, _) = read_hidpp(client, &expected.model_id, &expected.usb_id)?;
    if observed.directory_hex != expected.directory_hex
        || observed.profiles != expected.profiles
        || observed.memory_model != expected.memory_model
        || observed.profile_format != expected.profile_format
        || observed.macro_format != expected.macro_format
        || observed.sector_size != expected.sector_size
    {
        return Err(stale());
    }
    if client.request(feature, GET_MODE, &[])?.first() != Some(&1) {
        return Err(Error::Unavailable(
            "Enable onboard control before selecting a stored profile.".into(),
        ));
    }
    let selected = current_profile(client, feature)?;
    if observed.slot_at_address(selected) != expected.selected_slot {
        return Err(stale());
    }
    verify_identity(client)?;
    if deadline.saturating_duration_since(Instant::now()) < SELECT_FINISH {
        return Err(Error::Timeout);
    }
    client.set_operation_deadline(Some(deadline));
    // This is a runtime selection, not a sector write. A lost reply can have
    // taken effect: do not send a second selection command on uncertainty.
    client
        .request(feature, SET_CURRENT_PROFILE, &target.address.to_be_bytes())
        .map_err(|error| {
            Error::Unavailable(format!(
                "Onboard profile selection was not confirmed: {error}"
            ))
        })?;
    let selected = current_profile(client, feature)?;
    if selected != target.address || client.request(feature, GET_MODE, &[])?.first() != Some(&1) {
        return Err(Error::Unavailable(
            "Onboard profile selection was not confirmed. Read onboard profiles again.".into(),
        ));
    }
    verify_identity(client)?;
    Ok(())
}

pub(crate) enum ProfileWrite {
    Settings {
        buttons: Vec<ShiftEdit>,
        sensitivity: Option<StoredSensitivity>,
        name: Option<String>,
    },
    Enabled(bool),
}

pub(crate) struct WriteStart<F> {
    pub(crate) started_at: Instant,
    pub(crate) reserve: F,
}

pub(crate) struct WriteObservation {
    pub(crate) approval: uuid::Uuid,
    connection: super::observation::Hid,
    address: registry::HidppAddress,
    usb: super::video::UsbInstance,
    product: u16,
    backup: Backup,
}

impl WriteObservation {
    pub(crate) fn new(connections: &Connections, device: &Device, backup: &Backup) -> Option<Self> {
        let address = device.hidpp.as_ref()?;
        let connection = connections.observed_hid(device)?;
        let usb = connection.usb_instance()?;
        let product = u16::from_str_radix(device.usb_id.strip_prefix("046d:")?, 16).ok()?;
        if !connection.matches_usb(0x046d, product)
            || device.model_id != backup.model_id
            || device.usb_id != backup.usb_id
            || address.index != 0xff
            || address.parent_id.is_some()
            || address.bluetooth
            || !address.reports.long
            || writing::layout_for(backup).is_none()
            || !backup.profiles.iter().any(|profile| {
                profile.g_shift.is_some() && backup.profile_edit_target(profile.slot).is_some()
                    || backup.profile_enable_change(profile.slot).is_some()
            })
        {
            return None;
        }
        Some(Self {
            approval: uuid::Uuid::new_v4(),
            connection: connection.clone(),
            address: address.clone(),
            usb,
            product,
            backup: backup.clone(),
        })
    }

    pub(crate) fn matches(&self, connections: &Connections, device: &Device) -> bool {
        connections.observed_hid(device) == Some(&self.connection)
            && device.hidpp.as_ref() == Some(&self.address)
            && self.connection.matches_usb(0x046d, self.product)
    }

    pub(crate) fn usb_instance(&self) -> super::video::UsbInstance {
        self.usb
    }

    pub(crate) fn edit_target(&self, slot: u8) -> Option<ProfileEditTarget> {
        self.backup.profile_edit_target(slot)
    }

    pub(crate) fn write(
        &self,
        sysfs: &Path,
        connections: &Connections,
        device: &Device,
        slot: u8,
        change: ProfileWrite,
        start: WriteStart<impl FnOnce() -> Result<()>>,
    ) -> Result<WriteOutcome> {
        let stale =
            || Error::Unavailable("Read onboard profiles again before applying this draft.".into());
        let same_usb = || {
            self.connection.matches_usb(0x046d, self.product)
                && self
                    .connection
                    .usb_instance()
                    .is_some_and(|usb| usb.same_enumeration(self.usb))
        };
        if !self.matches(connections, device) || !connections.owns_hid(sysfs, device) || !same_usb()
        {
            return Err(stale());
        }
        let prepare_deadline = start.started_at + WRITE_PREPARE;
        let mut client =
            registry::open_current_verified(sysfs, connections, device, prepare_deadline)?;
        let verify_connection = |client: &mut Hidpp<_>| {
            if !connections.owns_hid(sysfs, device) || !same_usb() {
                return Err(stale());
            }
            registry::verify_identity(client, &self.address)
        };
        let reserve = |client: &mut Hidpp<_>| {
            writing::reserve_flash_window(client, prepare_deadline, || {
                (start.reserve)()?;
                if !connections.owns_hid(sysfs, device) || !same_usb() {
                    return Err(stale());
                }
                Ok(())
            })
        };
        match change {
            ProfileWrite::Settings {
                buttons,
                sensitivity,
                name,
            } => {
                let layout = writing::layout_for(&self.backup).ok_or_else(stale)?;
                let buttons = editing::validate_write_edits(buttons, layout[5])?;
                writing::write_profile(
                    &mut client,
                    &self.backup,
                    slot,
                    writing::ProfileChanges {
                        buttons: &buttons,
                        sensitivity: sensitivity.as_ref(),
                        name: name.as_deref(),
                    },
                    verify_connection,
                    reserve,
                )
            }
            ProfileWrite::Enabled(enabled) => writing::write_profile_enabled(
                &mut client,
                &self.backup,
                slot,
                enabled,
                verify_connection,
                reserve,
            ),
        }
    }
}

fn read_verified<T: Transport>(
    client: &mut Hidpp<T>,
    model_id: &str,
    usb_id: &str,
    mut verify_identity: impl FnMut(&mut Hidpp<T>) -> Result<()>,
) -> Result<(Backup, bool)> {
    let (mut backup, feature, known_write_layout) = read_hidpp(client, model_id, usb_id)?;
    verify_identity(client)?;
    // Keep the verified backup if the optional selection read is unavailable.
    if let Ok(selected) = current_profile(client, feature) {
        verify_identity(client)?;
        backup.selected_slot = backup.slot_at_address(selected);
    }
    if known_write_layout && backup.has_scalar_layout() && client.is_healthy() {
        // Missing optional capability reads still leave the verified raw backup available.
        if let Ok(Some(limits)) = ScalarLimits::read(client) {
            verify_identity(client)?;
            backup.scalar_limits = Some(limits);
        }
    }
    Ok((backup, known_write_layout))
}

fn read_hidpp<T: Transport>(
    client: &mut Hidpp<T>,
    model_id: &str,
    usb_id: &str,
) -> Result<(Backup, u8, bool)> {
    let feature = client.feature(0x8100)?.ok_or_else(|| {
        Error::Unavailable("The device did not advertise onboard profiles".into())
    })?;
    let header = client.request(feature.index, 0, &[])?;
    let geometry = Geometry::parse(&header)?;
    let backup = read_profiles(&geometry, model_id, usb_id, |params| {
        client.request(feature.index, READ_MEMORY, &params)
    })?;
    Ok((
        backup,
        feature.index,
        writing::known_geometry(model_id, usb_id, &header),
    ))
}

fn current_profile<T: Transport>(client: &mut Hidpp<T>, feature: u8) -> Result<u16> {
    let reply = client.request(feature, GET_CURRENT_PROFILE, &[])?;
    let address = reply
        .first_chunk::<2>()
        .ok_or_else(|| Error::Protocol("Incomplete current onboard profile address".into()))?;
    Ok(u16::from_be_bytes(*address))
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum ProfileEditTarget {
    Disabled,
    Enabled,
    Active,
}

impl Backup {
    pub(crate) fn profile_edit_target(&self, slot: u8) -> Option<ProfileEditTarget> {
        let active = self.selected_slot?;
        if !self
            .profiles
            .iter()
            .any(|profile| profile.slot == active && profile.flag == 1)
        {
            return None;
        }
        let target = self.profiles.iter().find(|profile| profile.slot == slot)?;
        match (target.flag, slot == active, self.onboard_mode) {
            (0, false, _) => Some(ProfileEditTarget::Disabled),
            (1, false, Some(1)) => Some(ProfileEditTarget::Enabled),
            (1, true, Some(1)) => Some(ProfileEditTarget::Active),
            _ => None,
        }
    }

    pub(crate) fn profile_enable_change(&self, slot: u8) -> Option<bool> {
        let active = self.selected_slot?;
        if slot == active
            || self.profiles.iter().any(|profile| profile.flag > 1)
            || !self
                .profiles
                .iter()
                .any(|profile| profile.slot == active && profile.flag == 1)
        {
            return None;
        }
        self.profiles
            .iter()
            .find(|profile| profile.slot == slot)
            .map(|profile| profile.flag == 0)
    }

    fn selectable_slots(&self) -> Vec<u8> {
        let Some(active) = self.selected_slot else {
            return Vec::new();
        };
        self.profiles
            .iter()
            .filter(|profile| profile.flag == 1 && profile.slot != active)
            .map(|profile| profile.slot)
            .collect()
    }
    fn slot_at_address(&self, address: u16) -> Option<u8> {
        self.profiles
            .iter()
            .find(|profile| profile.address == address)
            .map(|profile| profile.slot)
    }
}

fn read_profiles(
    geometry: &Geometry,
    model_id: &str,
    usb_id: &str,
    mut chunk: impl FnMut([u8; 4]) -> Result<Vec<u8>>,
) -> Result<Backup> {
    let mut read = |address| read_sector(address, geometry.size, &mut chunk);
    let directory = read(DIRECTORY)?;
    let entries = geometry.entries(&directory)?;
    let mut profiles = Vec::with_capacity(entries.len());
    for (index, (address, flag)) in entries.into_iter().enumerate() {
        let bytes = read(address)?;
        check_crc(address, &bytes)?;
        profiles.push(ProfileSector {
            slot: index as u8 + 1,
            address,
            flag,
            data_hex: encode_hex(&bytes),
            g_shift: geometry.shifted_buttons(&bytes),
        });
    }
    if read(DIRECTORY)? != directory {
        return Err(Error::Unavailable(
            "The onboard profile directory changed during the read. Try again.".into(),
        ));
    }
    Ok(Backup {
        schema_version: 1,
        model_id: model_id.into(),
        usb_id: usb_id.into(),
        memory_model: geometry.memory_model,
        profile_format: geometry.profile_format,
        macro_format: geometry.macro_format,
        sector_size: geometry.size,
        selected_slot: None,
        onboard_mode: None,
        scalar_limits: None,
        directory_hex: encode_hex(&directory),
        profiles,
    })
}

fn read_sector(
    address: u16,
    size: u16,
    chunk: &mut impl FnMut([u8; 4]) -> Result<Vec<u8>>,
) -> Result<Vec<u8>> {
    let size = usize::from(size);
    let mut bytes = Vec::with_capacity(size);
    let [hi, lo] = address.to_be_bytes();
    while bytes.len() < size {
        // A 255-byte sector needs a tail read at 239, since 240 would
        // request one byte past the sector.
        let offset = bytes.len().min(size - READ_SIZE);
        let [offset_hi, offset_lo] = (offset as u16).to_be_bytes();
        let reply = chunk([hi, lo, offset_hi, offset_lo])?;
        let data = reply
            .first_chunk::<READ_SIZE>()
            .ok_or_else(|| Error::Protocol("Incomplete onboard memory read".into()))?;
        let overlap = bytes.len() - offset;
        if bytes[offset..] != data[..overlap] {
            return Err(Error::Unavailable(
                "Onboard memory changed during the read. Try again.".into(),
            ));
        }
        bytes.extend_from_slice(&data[overlap..]);
    }
    Ok(bytes)
}

fn check_crc(address: u16, raw: &[u8]) -> Result<()> {
    let (data, stored) = raw.split_last_chunk::<2>().expect("validated sector size");
    if crc(data) != u16::from_be_bytes(*stored) {
        return Err(Error::Protocol(format!(
            "Onboard sector {address:04x} failed its checksum"
        )));
    }
    Ok(())
}

fn crc(data: &[u8]) -> u16 {
    data.iter().fold(0xffff, |mut value, &byte| {
        value ^= u16::from(byte) << 8;
        for _ in 0..8 {
            let polynomial = if value & 0x8000 == 0 { 0 } else { 0x1021 };
            value = (value << 1) ^ polynomial;
        }
        value
    })
}

fn encode_hex(bytes: &[u8]) -> String {
    use std::fmt::Write as _;
    let mut hex = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        write!(hex, "{byte:02x}").expect("writing to a String");
    }
    hex
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::devices::hidpp::ReportSupport;
    use editing::{
        ButtonLayer::{Alternate, Normal},
        G_SHIFT_TRIGGER,
    };
    use std::collections::BTreeMap;

    const GEOMETRY: [u8; 9] = [1, 7, 1, 5, 1, 8, 16, 0, 255];
    const DIRECTORY_HEAD: [u8; 12] = [0, 4, 0, 255, 0, 1, 1, 0, 255, 255, 0, 0];

    // CRC constants were generated independently with binascii.crc_hqx.
    fn directory() -> Vec<u8> {
        let mut bytes = vec![255; 255];
        bytes[..12].copy_from_slice(&DIRECTORY_HEAD);
        bytes[253..].copy_from_slice(&[0x36, 0x68]);
        bytes
    }

    fn sector(address: u16) -> Vec<u8> {
        match address {
            0 => directory(),
            4 => (0..253).chain([0x1d, 0x69]).collect(),
            1 => (0..253).rev().chain([0x91, 0xc1]).collect(),
            _ => panic!("unexpected sector {address}"),
        }
    }

    fn shifting_backup(format: u8) -> (Backup, Vec<u8>) {
        let geometry = Geometry::parse(&[1, format, 1, 5, 1, 3, 16, 0, 255, 2]).unwrap();
        let (normal, alternate) = if format <= 5 {
            (0x20, 0x60)
        } else {
            (0x30, 0x70)
        };
        let mut original = sector(4);
        original[normal + 4..normal + 8].copy_from_slice(&[0x91, 0x0b, 0xff, 0]);
        original[alternate..alternate + 4].copy_from_slice(&[0x80, 2, 1, 4]);
        original[alternate + 4..alternate + 8].copy_from_slice(&[0x92, 0xee, 0xaa, 0xbb]);
        let (payload, checksum) = original.split_last_chunk_mut::<2>().unwrap();
        *checksum = crc(payload).to_be_bytes();
        let backup = read_profiles(&geometry, "mouse", "046d:c094", |[a, b, hi, lo]| {
            let address = u16::from_be_bytes([a, b]);
            let offset = usize::from(u16::from_be_bytes([hi, lo]));
            let contents = if address == 4 {
                original.clone()
            } else {
                sector(address)
            };
            Ok(contents[offset..offset + READ_SIZE].to_vec())
        })
        .unwrap();
        (backup, original)
    }

    #[test]
    fn g_shift_draft_preserves_the_original_profile_and_opaque_bytes() {
        for (format, alternate) in [(4, 0x60), (6, 0x70), (7, 0x70), (8, 0x70)] {
            let (backup, mut expected) = shifting_backup(format);
            let original = backup.clone();
            let no_action = editing::G_SHIFT_ACTIONS[0].1;
            let edited = backup
                .edit_g_shift(1, &BTreeMap::from([((Alternate, 1), no_action)]))
                .unwrap();
            assert_eq!(backup, original);
            assert_eq!(edited.directory_hex, backup.directory_hex);
            assert_eq!(edited.profiles[1], backup.profiles[1]);
            let profile = &edited.profiles[0];
            assert_eq!((profile.address, profile.flag), (4, 0));
            let layer = profile.g_shift.as_ref().unwrap();
            assert_eq!(layer.trigger_slots, [2]);
            assert_eq!(layer.alternate_actions[1], [0x92, 0xee, 0xaa, 0xbb]);
            expected[alternate..alternate + 4].copy_from_slice(&[0x80, 0, 0xff, 0xff]);
            let (payload, checksum) = expected.split_last_chunk_mut::<2>().unwrap();
            *checksum = crc(payload).to_be_bytes();
            assert_eq!(profile.data_hex, encode_hex(&expected));
            assert!(check_crc(profile.address, &expected).is_ok());
        }
    }

    #[test]
    fn g_shift_draft_moves_a_trigger_and_edits_an_alternate_in_the_same_sector() {
        for (format, normal, alternate) in [(4, 0x20, 0x60), (7, 0x30, 0x70)] {
            let (backup, mut expected) = shifting_backup(format);
            let no_action = editing::G_SHIFT_ACTIONS[0].1;
            let edits = BTreeMap::from([
                ((Normal, 1), G_SHIFT_TRIGGER),
                ((Normal, 2), no_action),
                ((Alternate, 1), no_action),
            ]);
            let edited = backup.edit_g_shift(1, &edits).unwrap();
            assert_eq!(
                backup.profiles[0].g_shift.as_ref().unwrap().trigger_slots,
                [2]
            );
            assert_eq!(
                edited.profiles[0].g_shift.as_ref().unwrap().trigger_slots,
                [1]
            );
            assert_eq!(edited.profiles[1], backup.profiles[1]);
            assert_eq!(edited.directory_hex, backup.directory_hex);
            expected[normal..normal + 4].copy_from_slice(&[0x90, 0x0b, 0xff, 0x00]);
            expected[normal + 4..normal + 8].copy_from_slice(&[0x80, 0x00, 0xff, 0xff]);
            expected[alternate..alternate + 4].copy_from_slice(&[0x80, 0x00, 0xff, 0xff]);
            let (payload, checksum) = expected.split_last_chunk_mut::<2>().unwrap();
            *checksum = crc(payload).to_be_bytes();
            assert_eq!(edited.profiles[0].data_hex, encode_hex(&expected));
            assert!(check_crc(4, &expected).is_ok());

            let same = backup
                .edit_g_shift(1, &BTreeMap::from([((Normal, 2), G_SHIFT_TRIGGER)]))
                .unwrap();
            assert_eq!(same, backup);
            assert!(
                backup
                    .edit_g_shift(1, &BTreeMap::from([((Alternate, 1), G_SHIFT_TRIGGER)]))
                    .is_err()
            );
            assert!(
                backup
                    .edit_g_shift(1, &BTreeMap::from([((Normal, 1), no_action)]))
                    .is_err()
            );
        }
    }

    #[test]
    fn g_shift_draft_rejects_an_invalid_slot_or_inconsistent_baseline() {
        let (backup, _) = shifting_backup(4);
        let action = editing::G_SHIFT_ACTIONS[1].1;
        assert!(action.matches_record([0x80, 0x01, 0x00, 0x01]));
        for invalid_button in [0, 4] {
            assert!(
                backup
                    .edit_g_shift(1, &BTreeMap::from([((Alternate, invalid_button), action)]))
                    .is_err()
            );
        }
        let edit = BTreeMap::from([((Alternate, 1), action)]);
        assert!(backup.edit_g_shift(3, &edit).is_err());
        let mut unsupported = backup.clone();
        unsupported.profile_format = 9;
        assert!(unsupported.edit_g_shift(1, &edit).is_err());
        let mut invalid_checksum = backup.clone();
        invalid_checksum.profiles[0]
            .data_hex
            .replace_range(0..2, "fe");
        assert!(invalid_checksum.edit_g_shift(1, &edit).is_err());
        let mut mismatched_entry = backup.clone();
        mismatched_entry.profiles[0].flag ^= 1;
        assert!(mismatched_entry.edit_g_shift(1, &edit).is_err());
        let mut inconsistent = backup;
        inconsistent.profiles[0]
            .g_shift
            .as_mut()
            .unwrap()
            .alternate_actions[0] = [0; 4];
        assert!(inconsistent.edit_g_shift(1, &edit).is_err());
    }

    #[derive(Default)]
    struct Wire {
        reads: Vec<(u16, u16)>,
        reply: Option<Vec<u8>>,
        selected: Option<u16>,
        mode: u8,
        both_enabled: bool,
        selected_writes: Vec<u16>,
        ignore_selection: bool,
        lose_selection_reply: bool,
    }

    impl Transport for Wire {
        fn send(&mut self, data: &[u8]) -> Result<()> {
            let payload = match data[2..4] {
                [0, 0x1c] => {
                    self.reply = Some(vec![16, 255, 0, 0x1c, 2, 0, data[6]]);
                    return Ok(());
                }
                [0, 0x0c] => {
                    assert_eq!(&data[4..7], &[0x81, 0, 0]);
                    vec![0x1e, 0, 0]
                }
                [0x1e, 0x0c] => GEOMETRY.to_vec(),
                [0x1e, 0x2c] => vec![self.mode],
                [0x1e, 0x3c] => {
                    let address = u16::from_be_bytes([data[4], data[5]]);
                    self.selected_writes.push(address);
                    if !self.ignore_selection {
                        self.selected = Some(address);
                    }
                    if self.lose_selection_reply {
                        self.reply = None;
                        return Ok(());
                    }
                    vec![]
                }
                [0x1e, 0x4c] => {
                    assert!(data[4..].iter().all(|&byte| byte == 0));
                    let Some(address) = self.selected else {
                        self.reply = None;
                        return Ok(());
                    };
                    address.to_be_bytes().to_vec()
                }
                [0x1e, 0x5c] => {
                    assert_eq!(data.len(), 20);
                    let address = u16::from_be_bytes([data[4], data[5]]);
                    let offset = u16::from_be_bytes([data[6], data[7]]);
                    self.reads.push((address, offset));
                    let mut raw = sector(address);
                    if address == 0 && self.both_enabled {
                        raw[2] = 1;
                        let checksum = crc(&raw[..253]).to_be_bytes();
                        raw[253..].copy_from_slice(&checksum);
                    }
                    raw[usize::from(offset)..][..16].to_vec()
                }
                _ => panic!("Unexpected HID++ function {:02x?}", &data[2..4]),
            };
            let mut reply = vec![0; 20];
            reply[..4].copy_from_slice(&[17, 255, data[2], data[3]]);
            reply[4..][..payload.len()].copy_from_slice(&payload);
            self.reply = Some(reply);
            Ok(())
        }

        fn receive(&mut self, _: Duration) -> Result<Vec<u8>> {
            self.reply.take().ok_or(Error::Timeout)
        }
    }

    #[test]
    fn reads_only_advertised_g_shift_layouts_and_preserves_alternate_records() {
        let mut header = [1, 5, 1, 5, 1, 3, 16, 0, 255, 2];
        let mut sector = [0xff; 255];
        let alternate = [[0x80, 2, 1, 4], [0xff; 4], [0x92, 0xaa, 0xbb, 0xcc]];
        sector[32..36].copy_from_slice(&[0x80, 0x0b, 0xff, 0]);
        sector[36..40].copy_from_slice(&[0x90, 0x0b, 0xff, 0]);
        sector[40..44].copy_from_slice(&[0x91, 0x0b, 0xff, 0]);
        for (index, action) in alternate.iter().enumerate() {
            sector[96 + 4 * index..100 + 4 * index].copy_from_slice(action);
        }
        let geometry = Geometry::parse(&header).unwrap();
        assert_eq!(
            geometry.shifted_buttons(&sector),
            Some(ShiftedButtons {
                trigger_slots: vec![2, 3],
                alternate_actions: alternate.to_vec()
            })
        );
        assert!(geometry.shifted_buttons(&sector[..109]).is_none());
        for (index, value) in [(1, 9), (5, 17), (9, 0)] {
            let previous = std::mem::replace(&mut header[index], value);
            assert!(
                Geometry::parse(&header)
                    .unwrap()
                    .shifted_buttons(&sector)
                    .is_none()
            );
            header[index] = previous;
        }
    }

    #[test]
    fn newer_profile_formats_use_the_advertised_modern_button_table() {
        // Header fields from the published PRO X Superlight 2 format-7 read.
        let mut header = [1, 7, 1, 5, 1, 5, 16, 0, 255, 0x0a, 4];
        let mut sector = [0xff; 255];
        sector[0x20..0x24].copy_from_slice(&[0x90, 0x0b, 0, 0]);
        sector[0x34..0x38].copy_from_slice(&[0x90, 0x0b, 0, 0]);
        sector[0x80..0x84].copy_from_slice(&[0x80, 1, 0, 0x10]);
        let shifted = Geometry::parse(&header)
            .unwrap()
            .shifted_buttons(&sector)
            .unwrap();
        assert_eq!(shifted.trigger_slots, [2]);
        assert_eq!(shifted.alternate_actions.len(), 5);
        assert_eq!(shifted.alternate_actions[4], [0x80, 1, 0, 0x10]);

        for format in 6..=8 {
            header[1] = format;
            header[5] = 12;
            assert_eq!(
                Geometry::parse(&header)
                    .unwrap()
                    .shifted_buttons(&sector)
                    .unwrap()
                    .alternate_actions
                    .len(),
                12
            );
            header[5] = 13;
            assert!(
                Geometry::parse(&header)
                    .unwrap()
                    .shifted_buttons(&sector)
                    .is_none()
            );
        }
    }

    #[test]
    fn backup_uses_only_read_commands_and_keeps_unaligned_sector_bytes() {
        let mut client = Hidpp::connect(
            Wire::default(),
            255,
            ReportSupport {
                short: true,
                long: true,
                very_long: false,
            },
        )
        .unwrap();
        let (backup, _, _) = read_hidpp(&mut client, "fixture", "046d:1234").unwrap();
        assert_eq!(
            client.transport.reads,
            [0, 4, 1, 0]
                .into_iter()
                .flat_map(|address| (0..240).step_by(16).chain([239]).map(move |o| (address, o)))
                .collect::<Vec<_>>()
        );
        assert_eq!(backup.sector_size, 255);
        assert_eq!((backup.memory_model, backup.profile_format), (1, 7));
        assert_eq!(backup.directory_hex, encode_hex(&directory()));
        assert_eq!(
            backup.profiles,
            vec![
                ProfileSector {
                    slot: 1,
                    address: 4,
                    flag: 0,
                    data_hex: encode_hex(&sector(4)),
                    g_shift: None,
                },
                ProfileSector {
                    slot: 2,
                    address: 1,
                    flag: 1,
                    data_hex: encode_hex(&sector(1)),
                    g_shift: None,
                },
            ]
        );
    }

    #[test]
    fn verified_backup_records_matching_selection_and_keeps_sectors_without_one() {
        for (selected, expected_slot) in [
            (Some(4), Some(1)),
            (Some(1), Some(2)),
            (Some(0x0101), None),
            (Some(0), None),
            (None, None),
        ] {
            let mut client = Hidpp::connect(
                Wire {
                    selected,
                    ..Wire::default()
                },
                255,
                ReportSupport {
                    short: true,
                    long: true,
                    very_long: false,
                },
            )
            .unwrap();
            let mut checks = 0;
            let (backup, _) = read_verified(&mut client, "fixture", "046d:1234", |_| {
                checks += 1;
                Ok(())
            })
            .unwrap();
            assert_eq!(checks, if selected.is_some() { 2 } else { 1 });
            assert_eq!(backup.selected_slot, expected_slot);
            assert_eq!(backup.directory_hex, encode_hex(&directory()));
            assert_eq!(backup.profiles.len(), 2);
            for profile in &backup.profiles {
                assert_eq!(profile.data_hex, encode_hex(&sector(profile.address)));
            }
            let json = serde_json::to_value(&backup).unwrap();
            assert_eq!(
                json.get("selected_slot"),
                expected_slot.map(serde_json::Value::from).as_ref()
            );
        }
    }

    #[test]
    fn selects_only_a_verified_enabled_onboard_slot_and_never_retries_uncertain_write() {
        let mut client = Hidpp::connect(
            Wire {
                selected: Some(4),
                mode: 1,
                both_enabled: true,
                ..Wire::default()
            },
            255,
            ReportSupport {
                short: true,
                long: true,
                very_long: false,
            },
        )
        .unwrap();
        let (backup, _) = read_verified(&mut client, "fixture", "046d:1234", |_| Ok(())).unwrap();
        assert_eq!(backup.selectable_slots(), [2]);
        let deadline = || Instant::now() + SELECT_BUDGET;
        client.transport.mode = 2;
        assert!(select_verified(&mut client, &backup, 2, deadline(), |_| Ok(())).is_err());
        client.transport.mode = 1;
        client.transport.selected = Some(1);
        assert!(select_verified(&mut client, &backup, 2, deadline(), |_| Ok(())).is_err());
        client.transport.selected = Some(4);
        client.transport.both_enabled = false;
        assert!(select_verified(&mut client, &backup, 2, deadline(), |_| Ok(())).is_err());
        client.transport.both_enabled = true;
        assert!(client.transport.selected_writes.is_empty());
        client.transport.ignore_selection = true;
        assert!(select_verified(&mut client, &backup, 2, deadline(), |_| Ok(())).is_err());
        assert_eq!(client.transport.selected_writes, [1]);
        client.transport.ignore_selection = false;
        select_verified(&mut client, &backup, 2, deadline(), |_| Ok(())).unwrap();
        assert_eq!(client.transport.selected, Some(1));
        assert_eq!(client.transport.selected_writes, [1, 1]);
        client.transport.selected = Some(4);
        client.transport.lose_selection_reply = true;
        assert!(select_verified(&mut client, &backup, 2, deadline(), |_| Ok(())).is_err());
        assert_eq!(client.transport.selected_writes, [1, 1, 1]);
        assert_eq!(client.transport.selected, Some(1));
    }

    #[test]
    fn invalid_geometry_and_directory_entries_never_select_a_sector() {
        for header in [
            vec![1, 7, 1],
            vec![2, 7, 1, 5, 1, 8, 16, 0, 255],
            vec![1, 7, 1, 5, 1, 8, 16, 0, 15],
            vec![1, 7, 1, 6, 1, 8, 16, 0, 28],
            vec![1, 7, 1, 5, 1, 8, 16, 8, 0],
        ] {
            assert!(Geometry::parse(&header).is_err());
        }
        let geometry = Geometry::parse(&GEOMETRY).unwrap();
        for address in [0u16, 4, 16, 0x101] {
            let mut bytes = directory();
            bytes[4..6].copy_from_slice(&address.to_be_bytes());
            let sum = crc(&bytes[..253]);
            bytes[253..].copy_from_slice(&sum.to_be_bytes());
            assert!(geometry.entries(&bytes).is_err());
        }
        for empty in [vec![0; 255], vec![255; 255]] {
            assert!(matches!(
                geometry.entries(&empty),
                Err(Error::Unavailable(_))
            ));
        }
    }

    #[test]
    fn failed_chunk_checksum_and_changed_directory_refuse_backup() {
        let geometry = Geometry::parse(&GEOMETRY).unwrap();
        for failure in [
            "timeout",
            "short",
            "overlap",
            "profile crc",
            "directory changed",
        ] {
            let mut second_pass = false;
            let mut directory_reads = 0;
            let result = read_profiles(&geometry, "fixture", "046d:1234", |params| {
                let address = u16::from_be_bytes([params[0], params[1]]);
                let offset = usize::from(u16::from_be_bytes([params[2], params[3]]));
                let mut bytes = sector(address)[offset..][..16].to_vec();
                if address == 0 && offset == 0 {
                    directory_reads += 1;
                    second_pass = directory_reads > 1;
                }
                match (failure, address, offset) {
                    ("timeout", 4, 16) => return Err(Error::Timeout),
                    ("short", 4, 16) => bytes.truncate(3),
                    ("overlap", 4, 239) | ("profile crc", 4, 16) => bytes[0] ^= 1,
                    ("directory changed", 0, 0) if second_pass => bytes[2] ^= 1,
                    _ => {}
                }
                Ok(bytes)
            });
            let expected = match failure {
                "timeout" => "timed out",
                "short" => "Incomplete",
                "profile crc" => "failed its checksum",
                _ => "changed during the read",
            };
            assert!(
                result.unwrap_err().to_string().contains(expected),
                "{failure}"
            );
        }
    }

    #[test]
    fn aligned_sectors_use_no_overlapping_tail() {
        let mut offsets = Vec::new();
        let bytes = read_sector(1, 32, &mut |args| {
            offsets.push(args[3]);
            Ok(vec![args[3]; 16])
        })
        .unwrap();
        assert_eq!(offsets, [0, 16]);
        assert_eq!(bytes[..16], [0; 16]);
        assert_eq!(bytes[16..], [16; 16]);
    }
}
