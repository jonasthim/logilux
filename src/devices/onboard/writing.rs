//! Verified sector replacement for wired PRO X Superlight 2 onboard profiles.
use super::{
    Backup, DIRECTORY, Geometry, Hidpp, READ_MEMORY, READ_SIZE, WRITE_FINISH, check_crc, crc,
    current_profile,
    editing::{GShiftEdits, decode_sector},
    read_sector,
};
use std::time::Instant;

use crate::{
    devices::transport::Transport,
    error::{Error, Result},
};

pub(super) const FORMAT_7: [u8; 11] = [1, 7, 1, 5, 1, 5, 16, 0, 255, 0x0a, 4];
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

pub(super) fn known_geometry(header: &[u8]) -> bool {
    header.get(..10) == Some(&FORMAT_7[..10])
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
    pub sensitivity: Option<&'a super::Sensitivity>,
    pub name: Option<&'a str>,
}

#[cfg(test)]
pub(super) fn write_spare_profile<T: Transport>(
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
    let unsupported = || Error::Unavailable("Expected a wired format-7 PRO X Superlight 2.".into());
    let stale =
        || Error::Unavailable("Onboard memory has changed. Read the profiles again.".into());
    if !supported(client, backup) {
        return Err(unsupported());
    }
    if (changes.buttons.is_empty() && changes.sensitivity.is_none() && changes.name.is_none())
        || changes.buttons.len() > 2 * usize::from(FORMAT_7[5])
    {
        return Err(Error::Protocol("Invalid onboard settings draft".into()));
    }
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
    let directory = decode_sector(&backup.directory_hex, SECTOR_SIZE).ok_or_else(stale)?;
    let original = decode_sector(&stored.data_hex, SECTOR_SIZE).ok_or_else(stale)?;
    let edited = decode_sector(&updated.data_hex, SECTOR_SIZE).ok_or_else(stale)?;
    let sector = stored.address;

    let feature = client.feature(0x8100)?.ok_or_else(unsupported)?;
    let header = client.request(feature.index, 0, &[])?;
    let geometry = Geometry::parse(&header)?;
    if !known_geometry(&header) {
        return Err(unsupported());
    }
    if geometry.shifted_buttons(&original).as_ref() != stored.g_shift.as_ref() {
        return Err(stale());
    }
    let entries = geometry.entries(&directory)?;
    if entries.get(usize::from(slot) - 1) != Some(&(sector, 0)) {
        return Err(Error::Unavailable(
            "The target must be a disabled onboard profile.".into(),
        ));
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
    if active == sector || !entries.iter().any(|&(address, _)| address == active) {
        return Err(Error::Unavailable(
            "The current onboard profile cannot be ruled out as the write target.".into(),
        ));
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
    verify_connection(client).map_err(uncertain)?;
    Ok(WriteOutcome::Verified)
}

fn supported<T: Transport>(client: &Hidpp<T>, backup: &Backup) -> bool {
    backup.model_id == MODEL
        && backup.usb_id == USB
        && backup.profile_format == FORMAT_7[1]
        && usize::from(backup.sector_size) == SECTOR_SIZE
        && client.device == 0xff
        && !client.bluetooth
        && client.reports.long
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
    let [size_high, size_low] = (SECTOR_SIZE as u16).to_be_bytes();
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
    let unsupported = || Error::Unavailable("Expected a wired format-7 PRO X Superlight 2.".into());
    let stale = || {
        Error::Unavailable(
            "Onboard memory or current profile has changed. Read the profiles again.".into(),
        )
    };
    if !supported(client, backup) {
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
    let directory = decode_sector(&backup.directory_hex, SECTOR_SIZE).ok_or_else(stale)?;
    let feature = client.feature(0x8100)?.ok_or_else(unsupported)?;
    let header = client.request(feature.index, 0, &[])?;
    let geometry = Geometry::parse(&header)?;
    if !known_geometry(&header) {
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
