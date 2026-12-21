//! Verified sector replacement for explicitly supported wired onboard profiles.
use super::{
    Backup, DIRECTORY, GET_MODE, Geometry, Hidpp, ProfileEditTarget, READ_MEMORY, READ_SIZE,
    WRITE_FINISH, check_crc, crc, current_profile,
    editing::{GShiftEdits, decode_sector},
    read_sector,
};
use std::time::Instant;

use crate::{
    devices::transport::Transport,
    error::{Error, Result},
};

pub(super) const FORMAT_7: [u8; 11] = [1, 7, 1, 5, 1, 5, 16, 0, 255, 0x0a, 4];
pub(super) const FORMAT_2_G502: [u8; 11] = [1, 2, 1, 3, 3, 11, 16, 1, 0, 0x0a, 1];
pub(super) const FORMAT_2_HERO: [u8; 11] = [1, 2, 1, 5, 5, 11, 16, 1, 0, 0x0a, 1];
pub(super) const FORMAT_3_LIGHTSPEED: [u8; 11] = [1, 3, 1, 5, 1, 11, 16, 0, 255, 0x0a, 4];
pub(super) const FORMAT_4_LIGHTSYNC: [u8; 11] = [1, 4, 1, 1, 1, 6, 16, 0, 255, 0x0a, 1];
pub(super) const FORMAT_4_SUPERLIGHT: [u8; 11] = [1, 4, 1, 5, 1, 5, 16, 0, 255, 0x0a, 4];
pub(super) const SECTOR_SIZE: usize = 255;
const BEGIN_SECTOR_WRITE: u8 = 6;
const WRITE_CHUNK: u8 = 7;
const COMMIT_SECTOR_WRITE: u8 = 8;
pub(super) const MODEL: &str = "pro_x_2_wireless_mouse";
pub(super) const USB: &str = "046d:c09b";

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Deserialize, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub enum WriteOutcome {
    Unchanged,
    Verified,
}

fn write_header(model_id: &str, usb_id: &str) -> Option<&'static [u8; 11]> {
    match (model_id, usb_id) {
        (MODEL, USB) => Some(&FORMAT_7),
        ("g502_core", "046d:c07d") | ("g502_spectrum", "046d:c332") => Some(&FORMAT_2_G502),
        ("g502_hero", "046d:c08b") => Some(&FORMAT_2_HERO),
        ("g502_wireless", "046d:c08d") => Some(&FORMAT_3_LIGHTSPEED),
        ("g203_lightsync", "046d:c092") => Some(&FORMAT_4_LIGHTSYNC),
        ("pro_x_wireless_mouse", "046d:c094") => Some(&FORMAT_4_SUPERLIGHT),
        _ => None,
    }
}

pub(super) fn layout_for(backup: &Backup) -> Option<&'static [u8; 11]> {
    let header = write_header(&backup.model_id, &backup.usb_id)?;
    (backup.schema_version == 1
        && backup.memory_model == header[0]
        && backup.profile_format == header[1]
        && backup.macro_format == header[2]
        && backup.sector_size == u16::from_be_bytes([header[7], header[8]]))
    .then_some(header)
}

pub(super) fn known_geometry(model_id: &str, usb_id: &str, header: &[u8]) -> bool {
    write_header(model_id, usb_id).is_some_and(|expected| header.get(..10) == Some(&expected[..10]))
}

pub(super) fn reserve_flash_window<T: Transport>(
    client: &mut Hidpp<T>,
    prepare_deadline: Instant,
    reserve: impl FnOnce() -> Result<()>,
) -> Result<()> {
    let require_time = || {
        (Instant::now() < prepare_deadline)
            .then_some(())
            .ok_or(Error::Timeout)
    };
    require_time()?;
    reserve()?;
    require_time()?;
    client.set_operation_deadline(Some(prepare_deadline + WRITE_FINISH));
    Ok(())
}

pub(super) struct ProfileChanges<'a> {
    pub buttons: &'a GShiftEdits,
    pub sensitivity: Option<&'a super::StoredSensitivity>,
    pub name: Option<&'a str>,
}

#[cfg(test)]
pub(super) fn write_profile_buttons<T: Transport>(
    client: &mut Hidpp<T>,
    backup: &Backup,
    slot: u8,
    actions: &GShiftEdits,
    verify_connection: impl FnMut(&mut Hidpp<T>) -> Result<()>,
    reserve: impl FnOnce(&mut Hidpp<T>) -> Result<()>,
) -> Result<WriteOutcome> {
    write_profile(
        client,
        backup,
        slot,
        ProfileChanges {
            buttons: actions,
            sensitivity: None,
            name: None,
        },
        verify_connection,
        reserve,
    )
}

pub(super) fn write_profile<T: Transport>(
    client: &mut Hidpp<T>,
    backup: &Backup,
    slot: u8,
    changes: ProfileChanges<'_>,
    mut verify_connection: impl FnMut(&mut Hidpp<T>) -> Result<()>,
    reserve: impl FnOnce(&mut Hidpp<T>) -> Result<()>,
) -> Result<WriteOutcome> {
    let unsupported = || {
        Error::Unavailable(
            "The wired mouse and onboard geometry are not verified for writes.".into(),
        )
    };
    let stale =
        || Error::Unavailable("Onboard memory has changed. Read the profiles again.".into());
    let layout = layout_for(backup)
        .filter(|_| direct_connection(client))
        .ok_or_else(unsupported)?;
    if (changes.buttons.is_empty() && changes.sensitivity.is_none() && changes.name.is_none())
        || changes.buttons.len() > 2 * usize::from(layout[5])
    {
        return Err(Error::Protocol("Invalid onboard settings draft".into()));
    }
    let target = backup.profile_edit_target(slot).ok_or_else(|| Error::Unavailable(
        "The onboard profile is unavailable for writing. Read profiles in onboard mode before editing an enabled slot.".into()
    ))?;
    let edited = backup.edit_profile(slot, changes.buttons, changes.sensitivity, changes.name)?;
    let stored = backup
        .profiles
        .iter()
        .find(|sector| sector.slot == slot)
        .ok_or_else(stale)?;
    let updated = edited
        .profiles
        .iter()
        .find(|sector| sector.slot == slot)
        .ok_or_else(stale)?;
    let size = usize::from(backup.sector_size);
    let directory = decode_sector(&backup.directory_hex, size).ok_or_else(stale)?;
    let original = decode_sector(&stored.data_hex, size).ok_or_else(stale)?;
    let edited = decode_sector(&updated.data_hex, size).ok_or_else(stale)?;
    let sector = stored.address;

    let feature = client.feature(0x8100)?.ok_or_else(unsupported)?;
    let header = client.request(feature.index, 0, &[])?;
    let geometry = Geometry::parse(&header)?;
    if !known_geometry(&backup.model_id, &backup.usb_id, &header) {
        return Err(unsupported());
    }
    if matches!(
        changes.sensitivity,
        Some(super::StoredSensitivity::Scalar(_))
    ) && super::ScalarLimits::read(client)?.as_ref() != backup.scalar_limits.as_ref()
    {
        return Err(stale());
    }
    if geometry.shifted_buttons(&original).as_ref() != stored.g_shift.as_ref() {
        return Err(stale());
    }
    let entries = geometry.entries(&directory)?;
    if entries.get(usize::from(slot) - 1) != Some(&(sector, stored.flag)) {
        return Err(stale());
    }
    let read = |client: &mut Hidpp<T>, address| {
        read_sector(address, geometry.size, &mut |params| {
            client.request(feature.index, READ_MEMORY, &params)
        })
    };
    if read(client, DIRECTORY)? != directory || read(client, sector)? != original {
        return Err(stale());
    }
    let active = current_profile(client, feature.index)?;
    if !entries
        .iter()
        .any(|&(address, flag)| address == active && flag == 1)
    {
        return Err(stale());
    }
    if target == ProfileEditTarget::Disabled {
        if active == sector {
            return Err(stale());
        }
    } else {
        let expected = backup
            .profiles
            .iter()
            .find(|profile| Some(profile.slot) == backup.selected_slot)
            .ok_or_else(stale)?
            .address;
        if active != expected || client.request(feature.index, GET_MODE, &[])?.first() != Some(&1) {
            return Err(stale());
        }
    }
    verify_connection(client)?;
    if original == edited {
        return Ok(WriteOutcome::Unchanged);
    }

    flash_sector(client, feature.index, sector, &edited, reserve)?;

    let readback = read(client, sector).map_err(uncertain)?;
    check_crc(sector, &readback).map_err(uncertain)?;
    if readback != edited || read(client, DIRECTORY).map_err(uncertain)? != directory {
        return Err(uncertain(stale()));
    }
    if target != ProfileEditTarget::Disabled
        && (current_profile(client, feature.index).map_err(uncertain)? != active
            || client
                .request(feature.index, GET_MODE, &[])
                .map_err(uncertain)?
                .first()
                != Some(&1))
    {
        return Err(uncertain(stale()));
    }
    verify_connection(client).map_err(uncertain)?;
    Ok(WriteOutcome::Verified)
}

fn direct_connection<T: Transport>(client: &Hidpp<T>) -> bool {
    client.device == 0xff && !client.bluetooth && client.reports.long
}

fn uncertain(error: Error) -> Error {
    Error::Unavailable(format!(
        "Onboard profile write outcome is unconfirmed. Reconnect the mouse before writing again. {error}"
    ))
}

fn flash_sector<T: Transport>(
    client: &mut Hidpp<T>,
    feature: u8,
    sector: u16,
    edited: &[u8],
    reserve: impl FnOnce(&mut Hidpp<T>) -> Result<()>,
) -> Result<()> {
    // Once Begin may have reached the device, a missing reply cannot prove
    // the sector is untouched. Never send another write on that assumption.
    let [high, low] = sector.to_be_bytes();
    let size = u16::try_from(edited.len())
        .map_err(|_| Error::Protocol("Invalid onboard sector size".into()))?;
    let [size_high, size_low] = size.to_be_bytes();
    reserve(client)?;
    client
        .request(
            feature,
            BEGIN_SECTOR_WRITE,
            &[high, low, 0, 0, size_high, size_low],
        )
        .map_err(uncertain)?;
    for bytes in edited.chunks(READ_SIZE) {
        let mut payload = [0xff; READ_SIZE];
        payload[..bytes.len()].copy_from_slice(bytes);
        client
            .request(feature, WRITE_CHUNK, &payload)
            .map_err(uncertain)?;
    }
    client
        .request(feature, COMMIT_SECTOR_WRITE, &[])
        .map_err(uncertain)?;
    Ok(())
}

pub(super) fn write_profile_enabled<T: Transport>(
    client: &mut Hidpp<T>,
    backup: &Backup,
    slot: u8,
    enabled: bool,
    mut verify_connection: impl FnMut(&mut Hidpp<T>) -> Result<()>,
    reserve: impl FnOnce(&mut Hidpp<T>) -> Result<()>,
) -> Result<WriteOutcome> {
    let unsupported = || {
        Error::Unavailable(
            "The wired mouse and onboard geometry are not verified for writes.".into(),
        )
    };
    let stale = || {
        Error::Unavailable(
            "Onboard memory or current profile has changed. Read the profiles again.".into(),
        )
    };
    if layout_for(backup).is_none() || !direct_connection(client) {
        return Err(unsupported());
    }
    if backup.profile_enable_change(slot) != Some(enabled) {
        return Err(Error::Unavailable(
            "Only an inactive profile with a recognized enabled state can be changed.".into(),
        ));
    }
    let (index, original) = backup.verified_profile_sector(slot)?;
    let sector = backup.profiles[index].address;
    let active = backup
        .profiles
        .iter()
        .find(|profile| Some(profile.slot) == backup.selected_slot)
        .ok_or_else(stale)?
        .address;
    let directory =
        decode_sector(&backup.directory_hex, usize::from(backup.sector_size)).ok_or_else(stale)?;
    let feature = client.feature(0x8100)?.ok_or_else(unsupported)?;
    let header = client.request(feature.index, 0, &[])?;
    let geometry = Geometry::parse(&header)?;
    if !known_geometry(&backup.model_id, &backup.usb_id, &header) {
        return Err(unsupported());
    }
    let entries = geometry.entries(&directory)?;
    if !entries
        .iter()
        .copied()
        .eq(backup.profiles.iter().map(|p| (p.address, p.flag)))
    {
        return Err(stale());
    }
    let read = |client: &mut Hidpp<T>, address| {
        read_sector(address, geometry.size, &mut |params| {
            client.request(feature.index, READ_MEMORY, &params)
        })
    };
    if read(client, DIRECTORY)? != directory
        || read(client, sector)? != original
        || current_profile(client, feature.index)? != active
    {
        return Err(stale());
    }
    verify_connection(client)?;
    let mut edited = directory;
    edited[(usize::from(slot) - 1) * 4 + 2] = u8::from(enabled);
    let (payload, checksum) = edited.split_last_chunk_mut::<2>().ok_or_else(stale)?;
    *checksum = crc(payload).to_be_bytes();
    flash_sector(client, feature.index, DIRECTORY, &edited, reserve)?;
    let returned = read(client, DIRECTORY).map_err(uncertain)?;
    check_crc(DIRECTORY, &returned).map_err(uncertain)?;
    if returned != edited
        || read(client, sector).map_err(uncertain)? != original
        || current_profile(client, feature.index).map_err(uncertain)? != active
    {
        return Err(uncertain(stale()));
    }
    verify_connection(client).map_err(uncertain)?;
    Ok(WriteOutcome::Verified)
}
