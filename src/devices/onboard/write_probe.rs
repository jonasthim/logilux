//! Exercise the flash transaction through an emulated format-7 endpoint.
use super::{
    Backup, DIRECTORY, Geometry, Hidpp, READ_MEMORY, READ_SIZE, check_crc, crc, current_profile,
    editing::{
        ButtonLayer::{Alternate, Normal},
        G_SHIFT_ACTIONS, G_SHIFT_TRIGGER, GShiftAction, GShiftEdits, decode_sector,
    },
    read_hidpp, read_sector,
};
use crate::{
    devices::{hidpp::ReportSupport, transport::Transport},
    error::{Error, Result},
};
use std::{collections::BTreeMap, time::Duration};

const FORMAT_7: [u8; 11] = [1, 7, 1, 5, 1, 5, 16, 0, 255, 0x0a, 4];
const SECTOR_SIZE: usize = 255;
const BEGIN_SECTOR_WRITE: u8 = 6;
const WRITE_CHUNK: u8 = 7;
const COMMIT_SECTOR_WRITE: u8 = 8;
const MODEL: &str = "pro_x_2_wireless_mouse";
const USB: &str = "046d:c09b";

#[derive(Debug, PartialEq, Eq)]
enum WriteOutcome {
    Unchanged,
    Verified,
}

fn write_spare_profile<T: Transport>(
    client: &mut Hidpp<T>,
    backup: &Backup,
    slot: u8,
    actions: &GShiftEdits,
    mut verify_connection: impl FnMut(&mut Hidpp<T>) -> Result<()>,
) -> Result<WriteOutcome> {
    let unsupported = || Error::Unavailable("Expected a wired format-7 PRO X Superlight 2.".into());
    let stale =
        || Error::Unavailable("Onboard memory has changed. Read the profiles again.".into());
    if backup.model_id != MODEL
        || backup.usb_id != USB
        || backup.profile_format != FORMAT_7[1]
        || usize::from(backup.sector_size) != SECTOR_SIZE
        || client.device != 0xff
        || client.bluetooth
        || !client.reports.long
    {
        return Err(unsupported());
    }
    let edited = backup.edit_g_shift(slot, actions)?;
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
    if header.get(..10) != Some(&FORMAT_7[..10]) {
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

    // Once Begin may have reached the device, a missing reply cannot prove
    // the sector is untouched. Never send another write on that assumption.
    let uncertain = |error| {
        Error::Unavailable(format!(
            "Onboard profile write outcome is unconfirmed. Read onboard profiles again before sending another write. {error}"
        ))
    };
    let [high, low] = sector.to_be_bytes();
    let [size_high, size_low] = geometry.size.to_be_bytes();
    client
        .request(
            feature.index,
            BEGIN_SECTOR_WRITE,
            &[high, low, 0, 0, size_high, size_low],
        )
        .map_err(uncertain)?;
    for bytes in edited.chunks(READ_SIZE) {
        let mut payload = [0xff; READ_SIZE];
        payload[..bytes.len()].copy_from_slice(bytes);
        client
            .request(feature.index, WRITE_CHUNK, &payload)
            .map_err(uncertain)?;
    }
    client
        .request(feature.index, COMMIT_SECTOR_WRITE, &[])
        .map_err(uncertain)?;

    let readback = read(client, sector).map_err(uncertain)?;
    check_crc(sector, &readback).map_err(uncertain)?;
    if readback != edited || read(client, DIRECTORY).map_err(uncertain)? != directory {
        return Err(uncertain(stale()));
    }
    verify_connection(client).map_err(uncertain)?;
    Ok(WriteOutcome::Verified)
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Fault {
    LostBegin,
    LostChunk(usize),
    LostCommit,
    DroppedCommit,
    BadChecksum,
    ChangedDirectory,
}

struct Wire {
    directory: [u8; SECTOR_SIZE],
    spare: [u8; SECTOR_SIZE],
    active: u16,
    frames: Vec<Vec<u8>>,
    staged: Option<Vec<u8>>,
    reply: Option<Vec<u8>>,
    fault: Option<Fault>,
}

impl Default for Wire {
    fn default() -> Self {
        let mut directory = [0xff; SECTOR_SIZE];
        directory[..8].copy_from_slice(&[0, 1, 1, 0xff, 0, 4, 0, 0xff]);
        checksum(&mut directory);
        let mut spare = [0xff; SECTOR_SIZE];
        spare[0x30..0x34].copy_from_slice(&[0x80, 1, 0, 8]);
        spare[0x34..0x38].copy_from_slice(&[0x90, 0x0b, 0xff, 0]);
        spare[0x70..0x74].copy_from_slice(&[0x80, 1, 0, 2]);
        checksum(&mut spare);
        Self {
            directory,
            spare,
            active: 1,
            frames: vec![],
            staged: None,
            reply: None,
            fault: None,
        }
    }
}

fn checksum(sector: &mut [u8; SECTOR_SIZE]) {
    let (body, checksum) = sector.split_last_chunk_mut::<2>().unwrap();
    *checksum = crc(body).to_be_bytes();
}

impl Transport for Wire {
    fn send(&mut self, data: &[u8]) -> Result<()> {
        self.reply = None;
        let payload = match &data[2..4] {
            [0, 0x1c] => vec![2, 0, data[6]],
            [0, 0x0c] => {
                assert_eq!(&data[4..7], &[0x81, 0, 0]);
                vec![0x1e, 0, 1]
            }
            [0x1e, 0x0c] => FORMAT_7.to_vec(),
            [0x1e, 0x4c] => self.active.to_be_bytes().to_vec(),
            [0x1e, 0x5c] => {
                assert_eq!(data.len(), 20);
                let offset = usize::from(u16::from_be_bytes([data[6], data[7]]));
                let sector = match &data[4..6] {
                    [0, 0] => self.directory,
                    [0, 4] => self.spare,
                    [0, 1] => {
                        let mut active = [0x42; SECTOR_SIZE];
                        checksum(&mut active);
                        active
                    }
                    address => panic!("read of unexpected address {address:?}"),
                };
                sector[offset..][..READ_SIZE].to_vec()
            }
            [0x1e, 0x6c] => {
                assert_eq!(data.len(), 20);
                assert_eq!(&data[4..10], &[0, 4, 0, 0, 0, 255]);
                assert!(self.staged.replace(Vec::new()).is_none());
                self.frames.push(data.to_vec());
                if self.fault == Some(Fault::LostBegin) {
                    return Ok(());
                }
                vec![]
            }
            [0x1e, 0x7c] => {
                assert_eq!(data.len(), 20);
                let staged = self.staged.as_mut().expect("chunk without begin");
                staged.extend_from_slice(&data[4..]);
                self.frames.push(data.to_vec());
                if self.fault == Some(Fault::LostChunk(staged.len() / READ_SIZE)) {
                    return Ok(());
                }
                vec![]
            }
            [0x1e, 0x8c] => {
                assert_eq!(&data[4..], &[0; 3]);
                let staged = self.staged.take().expect("commit without begin");
                assert_eq!(staged.len(), 256);
                assert_eq!(staged[255], 0xff);
                check_crc(4, &staged[..255])?;
                self.frames.push(data.to_vec());
                if self.fault != Some(Fault::DroppedCommit) {
                    self.spare.copy_from_slice(&staged[..255]);
                }
                if self.fault == Some(Fault::BadChecksum) {
                    self.spare[254] ^= 1;
                }
                if self.fault == Some(Fault::ChangedDirectory) {
                    self.directory[6] = 1;
                    checksum(&mut self.directory);
                }
                if self.fault == Some(Fault::LostCommit) {
                    return Ok(());
                }
                vec![]
            }
            header => panic!("unexpected HID++ feature and function {header:02x?}"),
        };
        let mut reply = vec![0; 20];
        reply[..4].copy_from_slice(&[17, data[1], data[2], data[3]]);
        reply[4..][..payload.len()].copy_from_slice(&payload);
        self.reply = Some(reply);
        Ok(())
    }

    fn receive(&mut self, _: Duration) -> Result<Vec<u8>> {
        self.reply.take().ok_or(Error::Timeout)
    }
}

fn session() -> (Hidpp<Wire>, Backup) {
    let mut client = Hidpp::connect(
        Wire::default(),
        0xff,
        ReportSupport {
            short: true,
            long: true,
            very_long: false,
        },
    )
    .unwrap();
    let backup = read_hidpp(&mut client, MODEL, USB).unwrap().0;
    (client, backup)
}

fn action(label: &str) -> GShiftAction {
    G_SHIFT_ACTIONS
        .iter()
        .find(|(name, _)| *name == label)
        .unwrap()
        .1
}

fn alternate_action(label: &str) -> GShiftEdits {
    BTreeMap::from([((Alternate, 1), action(label))])
}

fn move_trigger() -> GShiftEdits {
    BTreeMap::from([
        ((Normal, 1), G_SHIFT_TRIGGER),
        ((Normal, 2), action("Right click")),
        ((Alternate, 1), action("Left click")),
    ])
}

fn restore_trigger() -> GShiftEdits {
    BTreeMap::from([
        ((Normal, 1), action("Back")),
        ((Normal, 2), G_SHIFT_TRIGGER),
        ((Alternate, 1), action("Right click")),
    ])
}

#[test]
fn format7_flash_replay_verifies_edit_and_explicit_restore() {
    let (mut client, backup) = session();
    let original = client.transport.spare;
    let original_directory = client.transport.directory;
    let edit = move_trigger();
    let mut verified = 0;
    let apply = write_spare_profile(&mut client, &backup, 2, &edit, |client| {
        assert!(client.is_healthy());
        verified += 1;
        Ok(())
    })
    .unwrap();
    assert_eq!(apply, WriteOutcome::Verified);
    assert_eq!(verified, 2);
    assert_eq!(client.transport.frames.len(), 18);

    let mut expected = original;
    expected[0x30..0x38].copy_from_slice(&[0x90, 0x0b, 0xff, 0, 0x80, 1, 0, 2]);
    expected[0x70..0x74].copy_from_slice(&[0x80, 1, 0, 1]);
    checksum(&mut expected);
    assert_eq!(client.transport.spare, expected);
    assert_eq!(client.transport.directory, original_directory);

    let updated = read_hidpp(&mut client, MODEL, USB).unwrap().0;
    assert_eq!(
        updated.profiles[1].g_shift.as_ref().unwrap().trigger_slots,
        [1]
    );
    assert_eq!(
        write_spare_profile(&mut client, &updated, 2, &edit, |_| Ok(())).unwrap(),
        WriteOutcome::Unchanged,
    );
    assert_eq!(client.transport.frames.len(), 18);
    let restore = restore_trigger();
    assert_eq!(
        write_spare_profile(&mut client, &updated, 2, &restore, |_| Ok(())).unwrap(),
        WriteOutcome::Verified,
    );
    assert_eq!(client.transport.frames.len(), 36);
    assert_eq!(client.transport.spare, original);
    assert_eq!(client.transport.directory, original_directory);
}

#[test]
fn flash_is_untouched_if_the_target_or_connection_does_not_match() {
    #[derive(Debug)]
    enum Guard {
        EnabledSlot,
        ActiveSlot,
        MissingActiveSlot,
        ChangedSector,
        ChangedDirectory,
        WrongFormat,
        ChangedConnection,
    }
    for case in [
        Guard::EnabledSlot,
        Guard::ActiveSlot,
        Guard::MissingActiveSlot,
        Guard::ChangedSector,
        Guard::ChangedDirectory,
        Guard::WrongFormat,
        Guard::ChangedConnection,
    ] {
        let (mut client, mut backup) = session();
        let slot = if matches!(case, Guard::EnabledSlot) {
            1
        } else {
            2
        };
        match case {
            Guard::ActiveSlot => client.transport.active = 4,
            Guard::MissingActiveSlot => client.transport.active = 2,
            Guard::ChangedSector => {
                client.transport.spare[100] = 7;
                checksum(&mut client.transport.spare);
            }
            Guard::ChangedDirectory => {
                client.transport.directory[6] = 1;
                checksum(&mut client.transport.directory);
            }
            Guard::WrongFormat => backup.profile_format = 8,
            Guard::ChangedConnection | Guard::EnabledSlot => (),
        }
        let result = write_spare_profile(
            &mut client,
            &backup,
            slot,
            &alternate_action("Left click"),
            |_| {
                if matches!(case, Guard::ChangedConnection) {
                    return Err(Error::Unavailable("Connection changed".into()));
                }
                Ok(())
            },
        );
        let expectation = match case {
            Guard::EnabledSlot => "disabled onboard profile",
            Guard::ActiveSlot | Guard::MissingActiveSlot => "current onboard profile",
            Guard::ChangedSector | Guard::ChangedDirectory => "Onboard memory has changed",
            Guard::WrongFormat => "wired format-7 PRO X Superlight 2",
            Guard::ChangedConnection => "Connection changed",
        };
        let message = result.unwrap_err().to_string();
        assert!(
            message.contains(expectation),
            "{case:?} produced {message:?}"
        );
        assert!(client.transport.frames.is_empty());
    }
}

#[test]
fn the_connection_must_still_match_after_commit() {
    let (mut client, backup) = session();
    let mut verified = false;
    let result = write_spare_profile(
        &mut client,
        &backup,
        2,
        &alternate_action("Left click"),
        |_| {
            if std::mem::replace(&mut verified, true) {
                return Err(Error::Unavailable("Connection changed".into()));
            }
            Ok(())
        },
    );
    assert!(
        result
            .unwrap_err()
            .to_string()
            .contains("outcome is unconfirmed")
    );
    assert_eq!(client.transport.frames.len(), 18);
}

#[test]
fn an_uncertain_flash_write_never_retries_or_reports_success() {
    for (fault, frames, committed) in [
        (Fault::LostBegin, 1, false),
        (Fault::LostChunk(3), 4, false),
        (Fault::LostCommit, 18, true),
        (Fault::DroppedCommit, 18, false),
        (Fault::BadChecksum, 18, true),
        (Fault::ChangedDirectory, 18, true),
    ] {
        let (mut client, backup) = session();
        let original = client.transport.spare;
        client.transport.fault = Some(fault);
        let result = write_spare_profile(
            &mut client,
            &backup,
            2,
            &alternate_action("Left click"),
            |_| Ok(()),
        );
        assert!(
            result
                .unwrap_err()
                .to_string()
                .contains("outcome is unconfirmed")
        );
        assert_eq!(client.transport.frames.len(), frames);
        assert_eq!(client.transport.spare != original, committed);
    }
}

#[test]
#[ignore = "requires the flash replay UHID bridge in a disposable guest"]
fn replay_through_guest_hidraw() {
    use crate::devices::transport::Hidraw;
    use std::{
        fs,
        io::{Read, Write},
        net::Shutdown,
        os::unix::net::UnixStream,
        path::PathBuf,
        thread,
        time::Instant,
    };

    let path = PathBuf::from(std::env::var_os("LOGILUX_FLASH_HIDRAW").unwrap());
    assert_eq!(path.parent(), Some(std::path::Path::new("/dev")));
    let name = path.file_name().unwrap().to_string_lossy();
    assert!(name.starts_with("hidraw"));
    let uevent = PathBuf::from("/sys/class/hidraw")
        .join(name.as_ref())
        .join("device/uevent");
    let verify_fixture = || {
        let device = fs::read_to_string(&uevent)?;
        if !device
            .lines()
            .any(|line| line == "HID_UNIQ=logilux-flash-qa-only")
            || !device
                .lines()
                .any(|line| line == "HID_ID=0006:0000046D:0000C09B")
        {
            return Err(Error::Unavailable(
                "Expected the emulated guest endpoint".into(),
            ));
        }
        Ok(())
    };
    verify_fixture().unwrap();
    let bridge = UnixStream::connect("/tmp/logilux-flash-qa.sock").unwrap();
    let mut relay = bridge.try_clone().unwrap();
    let firmware = thread::spawn(move || {
        let mut wire = Wire::default();
        loop {
            let mut size = [0];
            if relay.read_exact(&mut size).is_err() {
                return wire;
            }
            assert!(matches!(size[0], 7 | 20));
            let mut request = vec![0; usize::from(size[0])];
            relay.read_exact(&mut request).unwrap();
            wire.send(&request).unwrap();
            let reply = wire.receive(Duration::ZERO).unwrap();
            relay.write_all(&[reply.len() as u8]).unwrap();
            relay.write_all(&reply).unwrap();
        }
    });
    let deadline = Instant::now() + Duration::from_secs(8);
    let mut client = Hidpp::connect_bus(
        Hidraw::open_command(&path, deadline, false).unwrap(),
        0xff,
        ReportSupport {
            short: true,
            long: true,
            very_long: false,
        },
        false,
        Some(deadline),
    )
    .unwrap();
    let backup = read_hidpp(&mut client, MODEL, USB).unwrap().0;
    assert_eq!(
        write_spare_profile(
            &mut client,
            &backup,
            2,
            &move_trigger(),
            |_| verify_fixture()
        )
        .unwrap(),
        WriteOutcome::Verified,
    );
    let changed = read_hidpp(&mut client, MODEL, USB).unwrap().0;
    assert_eq!(
        changed.profiles[1].g_shift.as_ref().unwrap().trigger_slots,
        [1]
    );
    assert_eq!(
        write_spare_profile(&mut client, &changed, 2, &restore_trigger(), |_| {
            verify_fixture()
        })
        .unwrap(),
        WriteOutcome::Verified,
    );
    assert_eq!(read_hidpp(&mut client, MODEL, USB).unwrap().0, backup);
    drop(client);
    bridge.shutdown(Shutdown::Both).unwrap();
    let wire = firmware.join().unwrap();
    assert_eq!(wire.frames.len(), 36);
    assert_eq!(wire.spare, Wire::default().spare);
    println!("Verified and restored through guest hidraw with 36 write reports");
}
