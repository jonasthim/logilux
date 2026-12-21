//! Exercise guarded flash transactions through emulated HID++ endpoints.
use super::{
    Backup, BunnyHopping, Hidpp, READ_SIZE, check_crc, crc,
    editing::{
        ButtonLayer::{Alternate, Normal},
        G_SHIFT_ACTIONS, G_SHIFT_TRIGGER, GShiftAction, GShiftEdits,
    },
    read_hidpp,
    sensitivity::DpiStage,
    writing::{
        FORMAT_2_G502, FORMAT_2_HERO, FORMAT_3_LIGHTSPEED, FORMAT_4_LIGHTSYNC, FORMAT_4_SUPERLIGHT,
        FORMAT_7, MODEL, ProfileChanges, SECTOR_SIZE, USB, WriteOutcome, reserve_flash_window,
        write_profile, write_profile_buttons, write_profile_enabled,
    },
};
use crate::{
    devices::{hidpp::ReportSupport, transport::Transport},
    error::{Error, Result},
};
use std::{collections::BTreeMap, time::Duration};

#[derive(Clone, Copy, PartialEq, Eq)]
enum Fault {
    LostBegin,
    LostChunk(usize),
    LostCommit,
    DroppedCommit,
    BadChecksum,
    ChangedDirectory,
    ChangedScalarLimits,
    ChangedSelectionAfterCommit,
    OnboardMode,
}

struct Wire<const SIZE: usize = SECTOR_SIZE> {
    header: [u8; 11],
    directory: [u8; SIZE],
    spare: [u8; SIZE],
    active: u16,
    frames: Vec<Vec<u8>>,
    selected_addresses: Vec<u16>,
    staged: Option<(u16, Vec<u8>)>,
    reply: Option<Vec<u8>>,
    fault: Option<Fault>,
}

impl Default for Wire<SECTOR_SIZE> {
    fn default() -> Self {
        let mut directory = [0xff; SECTOR_SIZE];
        directory[..8].copy_from_slice(&[0, 1, 1, 0xff, 0, 4, 0, 0xff]);
        checksum(&mut directory);
        let mut spare = [0xff; SECTOR_SIZE];
        spare[..0x1d].fill(0);
        spare[..4].copy_from_slice(&[3, 3, 0, 1]);
        spare[4..14].copy_from_slice(&[0x20, 0x03, 0x20, 0x03, 1, 0xb0, 0x04, 0xb0, 0x04, 2]);
        spare[0x25] = 0;
        spare[0xa0..0xd0].fill(0);
        spare[0xa0..0xa0 + 16].copy_from_slice(b"P\0r\0a\0c\0t\0i\0c\0e\0");
        spare[0x30..0x34].copy_from_slice(&[0x80, 1, 0, 8]);
        spare[0x34..0x38].copy_from_slice(&[0x90, 0x0b, 0xff, 0]);
        spare[0x70..0x74].copy_from_slice(&[0x80, 1, 0, 2]);
        checksum(&mut spare);
        Self {
            header: FORMAT_7,
            directory,
            spare,
            active: 1,
            frames: vec![],
            selected_addresses: vec![],
            staged: None,
            reply: None,
            fault: None,
        }
    }
}

fn checksum(sector: &mut [u8]) {
    let (body, checksum) = sector.split_last_chunk_mut::<2>().unwrap();
    *checksum = crc(body).to_be_bytes();
}

impl<const SIZE: usize> Transport for Wire<SIZE> {
    fn send(&mut self, data: &[u8]) -> Result<()> {
        self.reply = None;
        let payload = match &data[2..4] {
            [0, 0x1c] => vec![2, 0, data[6]],
            [0, 0x0c] => match &data[4..7] {
                [0x81, 0, 0] => vec![0x1e, 0, 1],
                [0, 3, 0] => vec![0, 0, 0],
                [0x22, 2, 0] | [0x80, 0x61, 0] if matches!(self.header[1], 2..=4) => vec![0, 0, 0],
                [0x22, 1, 0] if matches!(self.header[1], 2..=4) => vec![0x22, 0, 1],
                [0x80, 0x60, 0] if matches!(self.header[1], 2..=4) => vec![0x23, 0, 1],
                feature => panic!("unexpected HID++ feature search: {feature:?}"),
            },
            [0x22, 0x0c] => vec![1],
            [0x22, 0x1c] => {
                let mut reply = vec![
                    0,
                    0,
                    if self.header == FORMAT_4_LIGHTSYNC {
                        50
                    } else {
                        100
                    },
                    0xe0,
                    50,
                ];
                let max: u16 = if self.header == FORMAT_4_LIGHTSYNC {
                    8000
                } else if matches!(self.header, FORMAT_2_HERO | FORMAT_3_LIGHTSPEED) {
                    25600
                } else {
                    12000
                };
                reply.extend(max.to_be_bytes());
                reply.extend([0, 0]);
                reply
            }
            [0x22, 0x2c] => vec![0, 0x06, 0xa4, 0x06, 0xa4],
            [0x23, 0x0c] => vec![if self.fault == Some(Fault::ChangedScalarLimits) {
                0x89
            } else {
                0x8b
            }],
            [0x23, 0x1c] => vec![1],
            [0x1e, 0x0c] => self.header.to_vec(),
            [0x1e, 0x2c] => vec![if matches!(
                self.fault,
                Some(Fault::OnboardMode | Fault::ChangedSelectionAfterCommit)
            ) {
                1
            } else {
                2
            }],
            [0x1e, 0x3c] if self.fault == Some(Fault::OnboardMode) => {
                let selected = u16::from_be_bytes([data[4], data[5]]);
                assert!(matches!(selected, 1 | 4));
                self.selected_addresses.push(selected);
                self.active = selected;
                vec![]
            }
            [0x1e, 0x4c] => self.active.to_be_bytes().to_vec(),
            [0x1e, 0x5c] => {
                assert_eq!(data.len(), 20);
                let offset = usize::from(u16::from_be_bytes([data[6], data[7]]));
                let sector = match &data[4..6] {
                    [0, 0] => self.directory,
                    [0, 4] => self.spare,
                    [0, 1] if self.header == FORMAT_4_LIGHTSYNC => self.spare,
                    [0, 1] if self.header == FORMAT_4_SUPERLIGHT => superlight_sector(),
                    [0, 1] => {
                        let mut active = [0x42; SIZE];
                        checksum(&mut active);
                        active
                    }
                    [0, address @ (2 | 3 | 5)]
                        if matches!(self.header, FORMAT_3_LIGHTSPEED | FORMAT_4_SUPERLIGHT) =>
                    {
                        let mut other = [*address; SIZE];
                        checksum(&mut other);
                        other
                    }
                    address => panic!("read of unexpected address {address:?}"),
                };
                sector[offset..][..READ_SIZE].to_vec()
            }
            [0x1e, 0x6c] => {
                assert_eq!(data.len(), 20);
                let address = u16::from_be_bytes([data[4], data[5]]);
                assert!(
                    matches!(address, 0 | 4) || self.header == FORMAT_4_LIGHTSYNC && address == 1
                );
                assert_eq!(&data[6..8], &[0, 0]);
                assert_eq!(&data[8..10], &(SIZE as u16).to_be_bytes());
                assert!(self.staged.replace((address, Vec::new())).is_none());
                self.frames.push(data.to_vec());
                if self.fault == Some(Fault::LostBegin) {
                    return Ok(());
                }
                vec![]
            }
            [0x1e, 0x7c] => {
                assert_eq!(data.len(), 20);
                let (_, staged) = self.staged.as_mut().expect("chunk without begin");
                staged.extend_from_slice(&data[4..]);
                self.frames.push(data.to_vec());
                if self.fault == Some(Fault::LostChunk(staged.len() / READ_SIZE)) {
                    return Ok(());
                }
                vec![]
            }
            [0x1e, 0x8c] => {
                assert_eq!(&data[4..], &[0; 3]);
                let (address, staged) = self.staged.take().expect("commit without begin");
                assert_eq!(staged.len(), SIZE.div_ceil(READ_SIZE) * READ_SIZE);
                assert!(staged[SIZE..].iter().all(|&byte| byte == 0xff));
                check_crc(address, &staged[..SIZE])?;
                self.frames.push(data.to_vec());
                let target = if address == 0 {
                    &mut self.directory
                } else {
                    &mut self.spare
                };
                if self.fault != Some(Fault::DroppedCommit) {
                    target.copy_from_slice(&staged[..SIZE]);
                }
                if self.fault == Some(Fault::BadChecksum) {
                    target[SIZE - 1] ^= 1;
                }
                if self.fault == Some(Fault::ChangedSelectionAfterCommit) {
                    self.active = 1;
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

fn legacy_wire<const SIZE: usize>(header: [u8; 11]) -> Wire<SIZE> {
    let mut directory = [0xff; SIZE];
    if matches!(header, FORMAT_3_LIGHTSPEED | FORMAT_4_SUPERLIGHT) {
        directory[..20].copy_from_slice(&[
            0, 1, 1, 0xff, 0, 2, 0, 0xff, 0, 3, 0, 0xff, 0, 4, 0, 0xff, 0, 5, 0, 0xff,
        ]);
    } else {
        directory[..12].copy_from_slice(&[0, 1, 1, 0, 0, 4, 0, 0, 0xff, 0xff, 0, 0]);
    }
    checksum(&mut directory);
    let mut spare = [0x42; SIZE];
    spare[..13].fill(0);
    spare[0] = 1;
    spare[3..5].copy_from_slice(&1700_u16.to_le_bytes());
    if matches!(header, FORMAT_3_LIGHTSPEED | FORMAT_4_SUPERLIGHT) {
        spare[1] = 1;
        for (index, dpi) in [400_u16, 800, 1600, 3200, 6400].into_iter().enumerate() {
            let offset = 3 + index * 2;
            spare[offset..offset + 2].copy_from_slice(&dpi.to_le_bytes());
        }
    }
    spare[0xa0..0xd0].fill(0);
    spare[0xa0..0xb0].copy_from_slice(b"P\0r\0a\0c\0t\0i\0c\0e\0");
    let table_size = usize::from(header[5]) * 4;
    spare[0x20..0x20 + table_size].fill(0xff);
    spare[0x60..0x60 + table_size].fill(0xff);
    spare[0x20..0x24].copy_from_slice(&[0x90, 0x0b, 0xff, 0]);
    spare[0x60 + table_size - 4..0x60 + table_size].copy_from_slice(&[0x80, 1, 0, 1]);
    checksum(&mut spare);
    Wire {
        header,
        directory,
        spare,
        active: 1,
        frames: Vec::new(),
        selected_addresses: Vec::new(),
        staged: None,
        reply: None,
        fault: None,
    }
}

fn superlight_sector<const SIZE: usize>() -> [u8; SIZE] {
    assert_eq!(SIZE, 255);
    // Independently captured original PRO X SUPERLIGHT factory sector.
    let mut sector = [0xff; SIZE];
    sector[0x00..0x10].copy_from_slice(&[
        0x01, 0x00, 0x00, 0x20, 0x03, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0xff, 0xff,
        0xff,
    ]);
    sector[0x10..0x20].copy_from_slice(&[
        0xff, 0x00, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff,
        0xff,
    ]);
    sector[0x20..0x30].copy_from_slice(&[
        0x80, 0x01, 0x00, 0x01, 0x80, 0x01, 0x00, 0x02, 0x80, 0x01, 0x00, 0x04, 0x80, 0x01, 0x00,
        0x08,
    ]);
    sector[0x30..0x40].copy_from_slice(&[
        0x80, 0x01, 0x00, 0x10, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff,
        0xff,
    ]);
    sector[0xd0..0xe0].copy_from_slice(&[
        0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x1f, 0x40, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
        0x00,
    ]);
    sector[0xe0..0xf0].copy_from_slice(&[
        0x00, 0x1f, 0x40, 0x00, 0x00, 0x00, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff,
        0xff,
    ]);
    sector[0xf0..0xff].copy_from_slice(&[
        0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xdd, 0x75,
    ]);
    check_crc(1, &sector).unwrap();
    sector
}

#[test]
fn format4_original_superlight_captured_scalar_layout_and_direct_guard() {
    let reports = ReportSupport {
        short: true,
        long: true,
        very_long: false,
    };
    let mut client =
        Hidpp::connect(legacy_wire::<255>(FORMAT_4_SUPERLIGHT), 0xff, reports).unwrap();
    let (backup, known) =
        super::read_verified(&mut client, "pro_x_wireless_mouse", "046d:c094", |_| Ok(())).unwrap();
    assert!(known);
    assert_eq!(backup.profiles.len(), 5);
    assert_eq!(backup.selected_slot, Some(1));
    assert_eq!(
        backup.profiles[0].data_hex,
        super::encode_hex(&superlight_sector::<255>())
    );
    assert_eq!(
        backup.profiles[0]
            .g_shift
            .as_ref()
            .unwrap()
            .alternate_actions
            .len(),
        5
    );
    assert_eq!(backup.profile_name(1).as_deref(), Some(""));
    let original = backup.scalar_sensitivity(1).unwrap();
    assert_eq!(original.stages, [Some(800), None, None, None, None]);
    assert_eq!(original.rate_hz, 1000);
    let mut desired = original.clone();
    desired.stages[0] = Some(1600);
    desired.rate_hz = 500;
    let edited = backup.edit_scalar_sensitivity(1, &desired).unwrap();
    let mut expected = superlight_sector::<255>();
    expected[0] = 2;
    expected[3..5].copy_from_slice(&1600_u16.to_le_bytes());
    checksum(&mut expected);
    assert_eq!(edited.profiles[0].data_hex, super::encode_hex(&expected));
    assert_eq!(edited.scalar_sensitivity(1), Some(desired));
    assert_eq!(edited.profiles[1..], backup.profiles[1..]);
    assert!(!super::writing::known_geometry(
        "pro_x_wireless_mouse",
        "046d:4093",
        &FORMAT_4_SUPERLIGHT
    ));
    assert!(!super::writing::known_geometry(
        "pro_x_wireless_mouse",
        "046d:c094",
        &FORMAT_7
    ));
    // A direct endpoint reporting a different format-4 button count must
    // never begin a directory transaction against the original backup.
    client.transport.header[5] = 6;
    assert!(write_profile_enabled(&mut client, &backup, 4, true, |_| Ok(()), |_| Ok(())).is_err());
    assert!(client.transport.frames.is_empty());

    let mut receiver = Hidpp::connect(legacy_wire::<255>(FORMAT_4_SUPERLIGHT), 1, reports).unwrap();
    assert!(
        write_profile_enabled(&mut receiver, &backup, 4, true, |_| Ok(()), |_| Ok(())).is_err()
    );
    assert!(receiver.transport.frames.is_empty());
    assert!(client.transport.frames.is_empty());
}

#[test]
fn onboard_write_approval_requires_the_matching_usb_parent() {
    use crate::devices::{Connections, Device, HidConnection, registry::HidppAddress};
    use std::{fs, path::PathBuf};

    let mut client = Hidpp::connect(
        legacy_wire::<255>(FORMAT_4_SUPERLIGHT),
        0xff,
        ReportSupport {
            short: true,
            long: true,
            very_long: false,
        },
    )
    .unwrap();
    let (backup, known) =
        super::read_verified(&mut client, "pro_x_wireless_mouse", "046d:c094", |_| Ok(())).unwrap();
    assert!(known);
    let root = tempfile::tempdir().unwrap();
    let sysfs = root.path().join("sys");
    let usb = sysfs.join("devices/usb-test/1-1");
    let endpoint = usb.join("1-1:1.0/0003:046D:C094.0001");
    fs::create_dir_all(&endpoint).unwrap();
    fs::write(usb.join("idVendor"), "046d\n").unwrap();
    fs::write(usb.join("idProduct"), "c09b\n").unwrap();
    fs::write(usb.join("busnum"), "1\n").unwrap();
    fs::write(usb.join("devnum"), "2\n").unwrap();
    fs::write(endpoint.join("uevent"), "HID_ID=0003:0000046D:0000C094\n").unwrap();
    let path = PathBuf::from("/dev/fixture-onboard-c094");
    let device = Device {
        id: "fixture-c094".into(),
        model_id: backup.model_id.clone(),
        name: "Fixture".into(),
        kind: "MOUSE".into(),
        usb_id: backup.usb_id.clone(),
        hid_path: Some(path.clone()),
        capabilities: vec![],
        status: String::new(),
        battery: None,
        hidpp: Some(HidppAddress {
            index: 0xff,
            bluetooth: false,
            reports: ReportSupport {
                short: true,
                long: true,
                very_long: false,
            },
            parent_id: None,
            identity: None,
        }),
    };
    let mut connections = Connections::default();
    connections.insert(
        path,
        device.id.clone(),
        HidConnection::read(&sysfs, &endpoint).unwrap(),
    );
    assert!(super::WriteObservation::new(&connections, &device, &backup).is_none());
    fs::write(usb.join("idProduct"), "c094\n").unwrap();
    fs::write(usb.join("idVendor"), "1234\n").unwrap();
    assert!(super::WriteObservation::new(&connections, &device, &backup).is_none());
    fs::write(usb.join("idVendor"), "046d\n").unwrap();
    let approval = super::WriteObservation::new(&connections, &device, &backup).unwrap();
    assert!(approval.matches(&connections, &device));
    fs::write(usb.join("idProduct"), "c09b\n").unwrap();
    assert!(!approval.matches(&connections, &device));
}

fn lightsync_wire<const SIZE: usize>() -> Wire<SIZE> {
    assert_eq!(SIZE, 255);
    // Independently captured G102 LIGHTSYNC sector and directory, CRC intact.
    let mut wire = legacy_wire(FORMAT_4_LIGHTSYNC);
    wire.directory.fill(0xff);
    wire.directory[..8].copy_from_slice(&[0, 1, 1, 0, 0xff, 0xff, 0, 0]);
    wire.directory[253..].copy_from_slice(&[0x58, 0x7c]);
    wire.spare = super::editing::decode_sector(
        concat!(
            "0101013200d007400600000000ffffff",
            "ffffffffffffffffffffffffffffffff",
            "80010001800100028001000480010008",
            "800100109005ff00ffffffffffffffff",
            "ffffffffffffffffffffffffffffffff",
            "ffffffffffffffffffffffffffffffff",
            "ffffffffffffffffffffffffffffffff",
            "ffffffffffffffffffffffffffffffff",
            "ffffffffffffffffffffffffffffffff",
            "ffffffffffffffffffffffffffffffff",
            "500052004f00460049004c0045005f00",
            "4e0041004d0045005f00440045004600",
            "410055004c0054000000000000000000",
            "00000000000000000000000000000000",
            "00000000000000000000000000000000",
            "000000000000000000000000ff6827",
        ),
        255,
    )
    .unwrap()
    .try_into()
    .unwrap();
    check_crc(0, &wire.directory).unwrap();
    check_crc(1, &wire.spare).unwrap();
    wire.fault = Some(Fault::OnboardMode);
    wire
}

#[test]
fn format4_lightsync_single_slot_writes_and_restores_captured_sector() {
    let mut client = Hidpp::connect(
        lightsync_wire(),
        0xff,
        ReportSupport {
            short: true,
            long: true,
            very_long: false,
        },
    )
    .unwrap();
    let read = |client: &mut Hidpp<Wire<255>>| {
        let (mut backup, known) =
            super::read_verified(client, "g203_lightsync", "046d:c092", |_| Ok(())).unwrap();
        assert!(known);
        backup.onboard_mode = client.onboard_mode().unwrap();
        backup
    };
    let original = read(&mut client);
    assert_eq!(original.profiles.len(), 1);
    assert_eq!(original.selected_slot, Some(1));
    assert_eq!(
        original.profile_edit_target(1),
        Some(super::ProfileEditTarget::Active)
    );
    assert!(original.profile_enable_change(1).is_none());
    assert!(original.selectable_slots().is_empty());
    assert_eq!(
        original.profile_name(1).as_deref(),
        Some("PROFILE_NAME_DEFAULT")
    );
    let sensitivity = original.scalar_sensitivity(1).unwrap();
    assert_eq!(
        sensitivity.stages,
        [Some(50), Some(2000), Some(1600), None, None]
    );
    let mut desired = sensitivity.clone();
    desired.rate_hz = 500;
    desired.stages[1] = Some(1000);
    let buttons = GShiftEdits::from([((Normal, 4), G_SHIFT_TRIGGER)]);
    let apply = |client: &mut Hidpp<Wire<255>>,
                 backup: &Backup,
                 buttons: &GShiftEdits,
                 name: &str,
                 settings: super::ScalarSensitivity| {
        write_profile(
            client,
            backup,
            1,
            ProfileChanges {
                buttons,
                sensitivity: Some(&super::StoredSensitivity::Scalar(settings)),
                name: Some(name),
            },
            |_| Ok(()),
            |_| Ok(()),
        )
    };
    assert_eq!(
        apply(&mut client, &original, &buttons, "Ranked", desired.clone()).unwrap(),
        WriteOutcome::Verified
    );
    let updated = read(&mut client);
    assert_eq!(updated.scalar_sensitivity(1), Some(desired));
    assert_eq!(updated.profile_name(1).as_deref(), Some("Ranked"));
    assert_eq!(
        updated.profiles[0].g_shift.as_ref().unwrap().trigger_slots,
        [4]
    );
    let restore = GShiftEdits::from([((Normal, 4), action("Back"))]);
    assert_eq!(
        apply(
            &mut client,
            &updated,
            &restore,
            "PROFILE_NAME_DEFAULT",
            sensitivity
        )
        .unwrap(),
        WriteOutcome::Verified
    );
    assert_eq!(read(&mut client), original);
    let pristine = lightsync_wire::<255>();
    assert_eq!(client.transport.directory, pristine.directory);
    assert_eq!(client.transport.spare, pristine.spare);
    assert_eq!(client.transport.frames.len(), 36);
    assert_eq!(&client.transport.frames[0][4..10], &[0, 1, 0, 0, 0, 255]);
    assert_eq!(&client.transport.frames[18][4..10], &[0, 1, 0, 0, 0, 255]);
    assert!(client.transport.selected_addresses.is_empty());
}

#[test]
fn format2_wired_g502_layouts_verify_name_buttons_and_directory_writes() {
    for (model, usb, header) in [
        ("g502_core", "046d:c07d", FORMAT_2_G502),
        ("g502_spectrum", "046d:c332", FORMAT_2_G502),
        ("g502_hero", "046d:c08b", FORMAT_2_HERO),
    ] {
        let mut client = Hidpp::connect(
            legacy_wire::<256>(header),
            0xff,
            ReportSupport {
                short: true,
                long: true,
                very_long: false,
            },
        )
        .unwrap();
        let original = client.transport.spare;
        let directory = client.transport.directory;
        let (mut backup, _, known) = read_hidpp(&mut client, model, usb).unwrap();
        assert!(known);
        backup.selected_slot = Some(1);
        assert_eq!(
            backup.profiles[1]
                .g_shift
                .as_ref()
                .unwrap()
                .alternate_actions
                .len(),
            11
        );
        assert_eq!(backup.profile_name(2).as_deref(), Some("Practice"));
        let buttons = GShiftEdits::from([((Alternate, 11), action("Right click"))]);
        assert_eq!(
            write_profile(
                &mut client,
                &backup,
                2,
                ProfileChanges {
                    buttons: &buttons,
                    sensitivity: None,
                    name: Some("Ranked")
                },
                |_| Ok(()),
                |_| Ok(())
            )
            .unwrap(),
            WriteOutcome::Verified
        );
        let mut expected = original;
        expected[0x88..0x8c].copy_from_slice(&[0x80, 1, 0, 2]);
        expected[0xa0..0xd0].fill(0);
        expected[0xa0..0xac].copy_from_slice(b"R\0a\0n\0k\0e\0d\0");
        checksum(&mut expected);
        assert_eq!(client.transport.spare, expected);
        assert_eq!(client.transport.frames.len(), 18);
        assert_eq!(&client.transport.frames[0][4..10], &[0, 4, 0, 0, 1, 0]);
        let (mut updated, _, _) = read_hidpp(&mut client, model, usb).unwrap();
        updated.selected_slot = Some(1);
        assert_eq!(updated.profile_name(2).as_deref(), Some("Ranked"));
        let buttons = GShiftEdits::from([((Alternate, 11), action("Left click"))]);
        assert_eq!(
            write_profile(
                &mut client,
                &updated,
                2,
                ProfileChanges {
                    buttons: &buttons,
                    sensitivity: None,
                    name: Some("Practice")
                },
                |_| Ok(()),
                |_| Ok(())
            )
            .unwrap(),
            WriteOutcome::Verified
        );
        assert_eq!(client.transport.spare, original);
        assert_eq!(client.transport.frames.len(), 36);
        assert_eq!(
            write_profile_enabled(&mut client, &backup, 2, true, |_| Ok(()), |_| Ok(())).unwrap(),
            WriteOutcome::Verified
        );
        let mut expected_directory = directory;
        expected_directory[6] = 1;
        checksum(&mut expected_directory);
        assert_eq!(client.transport.directory, expected_directory);
        let (mut enabled, _, _) = read_hidpp(&mut client, model, usb).unwrap();
        enabled.selected_slot = Some(1);
        assert_eq!(
            write_profile_enabled(&mut client, &enabled, 2, false, |_| Ok(()), |_| Ok(())).unwrap(),
            WriteOutcome::Verified
        );
        assert_eq!(client.transport.directory, directory);
        assert_eq!(client.transport.spare, original);
        assert_eq!(client.transport.frames.len(), 72);
        let mismatched = if header == FORMAT_2_G502 {
            FORMAT_2_HERO
        } else {
            FORMAT_2_G502
        };
        client.transport.header = mismatched;
        assert!(
            write_profile_enabled(&mut client, &backup, 2, true, |_| Ok(()), |_| Ok(())).is_err()
        );
        assert_eq!(client.transport.frames.len(), 72);
    }
}

#[test]
fn format2_scalar_write_uses_live_limits_and_restores_the_full_sector() {
    for (model, usb, header, max) in [
        ("g502_core", "046d:c07d", FORMAT_2_G502, 12000),
        ("g502_spectrum", "046d:c332", FORMAT_2_G502, 12000),
        ("g502_hero", "046d:c08b", FORMAT_2_HERO, 25600),
    ] {
        let mut client = Hidpp::connect(
            legacy_wire::<256>(header),
            0xff,
            ReportSupport {
                short: true,
                long: true,
                very_long: false,
            },
        )
        .unwrap();
        let original = client.transport.spare;
        let (backup, known) = super::read_verified(&mut client, model, usb, |_| Ok(())).unwrap();
        assert!(known);
        let limits = backup.scalar_limits.as_ref().unwrap();
        assert_eq!(limits.dpi.last(), Some(&max));
        assert_eq!(limits.rates, [1000, 500, 250, 125]);
        let existing = backup.scalar_sensitivity(2).unwrap();
        assert_eq!(existing.stages, [Some(1700), None, None, None, None]);
        let mut desired = existing.clone();
        desired.rate_hz = 500;
        desired.stages[0] = Some(1200);
        desired.stages[1] = Some(max);
        desired.shift_stage = 1;
        let changes = |value| super::StoredSensitivity::Scalar(value);
        let buttons = GShiftEdits::new();
        let mut invalid = desired.clone();
        invalid.stages[0] = Some(1201);
        assert!(backup.edit_scalar_sensitivity(2, &invalid).is_err());
        invalid = desired.clone();
        invalid.rate_hz = 333;
        assert!(backup.edit_scalar_sensitivity(2, &invalid).is_err());
        invalid = desired.clone();
        invalid.stages[1] = None;
        assert!(backup.edit_scalar_sensitivity(2, &invalid).is_err());
        client.transport.fault = Some(Fault::ChangedScalarLimits);
        assert!(
            write_profile(
                &mut client,
                &backup,
                2,
                ProfileChanges {
                    buttons: &buttons,
                    sensitivity: Some(&changes(desired.clone())),
                    name: None
                },
                |_| Ok(()),
                |_| Ok(())
            )
            .is_err()
        );
        assert!(client.transport.frames.is_empty());
        client.transport.fault = None;
        assert_eq!(
            write_profile(
                &mut client,
                &backup,
                2,
                ProfileChanges {
                    buttons: &buttons,
                    sensitivity: Some(&changes(desired.clone())),
                    name: None
                },
                |_| Ok(()),
                |_| Ok(())
            )
            .unwrap(),
            WriteOutcome::Verified
        );
        let mut expected = original;
        expected[..3].copy_from_slice(&[2, 0, 1]);
        expected[3..5].copy_from_slice(&1200_u16.to_le_bytes());
        expected[5..7].copy_from_slice(&max.to_le_bytes());
        checksum(&mut expected);
        assert_eq!(client.transport.spare, expected);
        let updated = super::read_verified(&mut client, model, usb, |_| Ok(()))
            .unwrap()
            .0;
        assert_eq!(updated.scalar_sensitivity(2), Some(desired));
        assert_eq!(
            write_profile(
                &mut client,
                &updated,
                2,
                ProfileChanges {
                    buttons: &buttons,
                    sensitivity: Some(&changes(existing)),
                    name: None
                },
                |_| Ok(()),
                |_| Ok(())
            )
            .unwrap(),
            WriteOutcome::Verified
        );
        assert_eq!(client.transport.spare, original);
        assert_eq!(client.transport.frames.len(), 36);
    }
}

#[test]
fn format2_scalar_export_preserves_erased_unused_records_and_requires_limits() {
    let mut wire = legacy_wire::<256>(FORMAT_2_G502);
    wire.spare[5..13].fill(0xff);
    checksum(&mut wire.spare);
    let mut client = Hidpp::connect(
        wire,
        0xff,
        ReportSupport {
            short: true,
            long: true,
            very_long: false,
        },
    )
    .unwrap();
    let original = client.transport.spare;
    let (mut backup, _) =
        super::read_verified(&mut client, "g502_spectrum", "046d:c332", |_| Ok(())).unwrap();
    let mut desired = backup.scalar_sensitivity(2).unwrap();
    desired.rate_hz = 250;
    let edited = backup.edit_scalar_sensitivity(2, &desired).unwrap();
    let mut expected = original;
    expected[0] = 4;
    checksum(&mut expected);
    assert_eq!(edited.profiles[1].data_hex, super::encode_hex(&expected));
    backup.scalar_limits = None;
    assert!(backup.scalar_sensitivity(2).is_none());
    assert!(backup.edit_scalar_sensitivity(2, &desired).is_err());
    assert!(client.transport.frames.is_empty());
}

#[test]
fn format3_lightspeed_wired_settings_verify_five_slot_directory_and_full_restore() {
    let mut client = Hidpp::connect(
        legacy_wire::<255>(FORMAT_3_LIGHTSPEED),
        0xff,
        ReportSupport {
            short: true,
            long: true,
            very_long: false,
        },
    )
    .unwrap();
    let read = |client: &mut Hidpp<Wire<255>>| {
        super::read_verified(client, "g502_wireless", "046d:c08d", |_| Ok(()))
            .unwrap()
            .0
    };
    let backup = read(&mut client);
    assert_eq!(backup.profiles.len(), 5);
    assert_eq!(backup.selected_slot, Some(1));
    let original_sector = client.transport.spare;
    let original_directory = client.transport.directory;
    let original_sensitivity = backup.scalar_sensitivity(4).unwrap();
    assert_eq!(
        original_sensitivity.stages,
        [Some(400), Some(800), Some(1600), Some(3200), Some(6400)]
    );
    let mut desired = original_sensitivity.clone();
    desired.rate_hz = 500;
    desired.stages[3] = Some(12000);
    desired.shift_stage = 3;
    let buttons = GShiftEdits::from([((Alternate, 11), action("Right click"))]);
    assert_eq!(
        write_profile(
            &mut client,
            &backup,
            4,
            ProfileChanges {
                buttons: &buttons,
                sensitivity: Some(&super::StoredSensitivity::Scalar(desired.clone())),
                name: Some("Ranked")
            },
            |_| Ok(()),
            |_| Ok(())
        )
        .unwrap(),
        WriteOutcome::Verified
    );
    let mut expected = original_sector;
    expected[0] = 2;
    expected[2] = 3;
    expected[9..11].copy_from_slice(&12000_u16.to_le_bytes());
    expected[0x88..0x8c].copy_from_slice(&[0x80, 1, 0, 2]);
    expected[0xa0..0xd0].fill(0);
    expected[0xa0..0xac].copy_from_slice(b"R\0a\0n\0k\0e\0d\0");
    checksum(&mut expected);
    assert_eq!(client.transport.spare, expected);
    assert_eq!(&client.transport.frames[0][4..10], &[0, 4, 0, 0, 0, 255]);
    assert_eq!(client.transport.frames[16][19], 0xff);
    let updated = read(&mut client);
    assert_eq!(updated.scalar_sensitivity(4), Some(desired));
    assert_eq!(updated.profile_name(4).as_deref(), Some("Ranked"));
    let buttons = GShiftEdits::from([((Alternate, 11), action("Left click"))]);
    assert_eq!(
        write_profile(
            &mut client,
            &updated,
            4,
            ProfileChanges {
                buttons: &buttons,
                sensitivity: Some(&super::StoredSensitivity::Scalar(original_sensitivity)),
                name: Some("Practice")
            },
            |_| Ok(()),
            |_| Ok(())
        )
        .unwrap(),
        WriteOutcome::Verified
    );
    assert_eq!(client.transport.spare, original_sector);
    assert_eq!(
        write_profile_enabled(&mut client, &backup, 4, true, |_| Ok(()), |_| Ok(())).unwrap(),
        WriteOutcome::Verified
    );
    let mut expected_directory = original_directory;
    expected_directory[14] = 1;
    checksum(&mut expected_directory);
    assert_eq!(client.transport.directory, expected_directory);
    let enabled = read(&mut client);
    assert_eq!(
        write_profile_enabled(&mut client, &enabled, 4, false, |_| Ok(()), |_| Ok(())).unwrap(),
        WriteOutcome::Verified
    );
    assert_eq!(client.transport.directory, original_directory);
    assert_eq!(client.transport.spare, original_sector);
    assert_eq!(client.transport.frames.len(), 72);
    client.transport.header[5] = 10;
    assert!(write_profile_enabled(&mut client, &backup, 4, true, |_| Ok(()), |_| Ok(())).is_err());
    assert_eq!(client.transport.frames.len(), 72);
    let mut receiver = Hidpp::connect(
        legacy_wire::<255>(FORMAT_3_LIGHTSPEED),
        1,
        ReportSupport {
            short: true,
            long: true,
            very_long: false,
        },
    )
    .unwrap();
    assert!(
        write_profile_enabled(&mut receiver, &backup, 4, true, |_| Ok(()), |_| Ok(())).is_err()
    );
    assert!(receiver.transport.frames.is_empty());
}

#[test]
fn enabled_and_active_profile_writes_require_verified_mode_and_preserve_selection() {
    for active in [1, 4] {
        let mut wire = Wire {
            active,
            fault: Some(Fault::OnboardMode),
            ..Wire::default()
        };
        wire.directory[6] = 1;
        checksum(&mut wire.directory);
        let mut client = Hidpp::connect(
            wire,
            0xff,
            ReportSupport {
                short: true,
                long: true,
                very_long: false,
            },
        )
        .unwrap();
        let original = client.transport.spare;
        let directory = client.transport.directory;
        let mut backup = super::read_verified(&mut client, MODEL, USB, |_| Ok(()))
            .unwrap()
            .0;
        assert!(backup.profile_edit_target(2).is_none());
        backup.onboard_mode = Some(1);
        assert_eq!(
            backup.profile_edit_target(2),
            Some(if active == 4 {
                super::ProfileEditTarget::Active
            } else {
                super::ProfileEditTarget::Enabled
            })
        );
        let edit = alternate_action("Left click");
        client.transport.fault = None;
        assert!(
            write_profile_buttons(&mut client, &backup, 2, &edit, |_| Ok(()), |_| Ok(())).is_err()
        );
        assert!(client.transport.frames.is_empty());
        client.transport.fault = Some(Fault::OnboardMode);
        client.transport.active = if active == 4 { 1 } else { 4 };
        assert!(
            write_profile_buttons(&mut client, &backup, 2, &edit, |_| Ok(()), |_| Ok(())).is_err()
        );
        assert!(client.transport.frames.is_empty());
        client.transport.active = active;
        assert_eq!(
            write_profile_buttons(&mut client, &backup, 2, &edit, |_| Ok(()), |_| Ok(())).unwrap(),
            WriteOutcome::Verified
        );
        let mut expected = original;
        expected[0x70..0x74].copy_from_slice(&[0x80, 1, 0, 1]);
        checksum(&mut expected);
        assert_eq!(client.transport.spare, expected);
        assert_eq!(client.transport.directory, directory);
        assert_eq!(client.transport.active, active);
        let mut updated = super::read_verified(&mut client, MODEL, USB, |_| Ok(()))
            .unwrap()
            .0;
        updated.onboard_mode = Some(1);
        assert_eq!(
            write_profile_buttons(
                &mut client,
                &updated,
                2,
                &alternate_action("Right click"),
                |_| Ok(()),
                |_| Ok(())
            )
            .unwrap(),
            WriteOutcome::Verified
        );
        assert_eq!(client.transport.spare, original);
        assert_eq!(client.transport.directory, directory);
        assert_eq!(client.transport.active, active);
        assert_eq!(client.transport.frames.len(), 36);
    }
}

#[test]
fn active_profile_selection_change_after_flash_is_uncertain() {
    let mut wire = Wire {
        active: 4,
        ..Wire::default()
    };
    wire.directory[6] = 1;
    checksum(&mut wire.directory);
    let mut client = Hidpp::connect(
        wire,
        0xff,
        ReportSupport {
            short: true,
            long: true,
            very_long: false,
        },
    )
    .unwrap();
    let mut backup = super::read_verified(&mut client, MODEL, USB, |_| Ok(()))
        .unwrap()
        .0;
    backup.onboard_mode = Some(1);
    client.transport.fault = Some(Fault::ChangedSelectionAfterCommit);
    let error = write_profile_buttons(
        &mut client,
        &backup,
        2,
        &alternate_action("Left click"),
        |_| Ok(()),
        |_| Ok(()),
    )
    .unwrap_err();
    assert!(error.to_string().contains("outcome is unconfirmed"));
    assert_eq!(client.transport.frames.len(), 18);
    assert_eq!(client.transport.active, 1);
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
    let backup = super::read_verified(&mut client, MODEL, USB, |_| Ok(()))
        .unwrap()
        .0;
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
fn format7_combined_settings_write_changes_only_verified_fields_and_checksum() {
    let (mut client, backup) = session();
    let original = client.transport.spare;
    let existing = backup.sensitivity(2).unwrap();
    assert_eq!(
        (
            existing.wireless_hz,
            existing.wired_hz,
            existing.default_stage,
            existing.shift_stage
        ),
        (1000, 1000, 0, 1)
    );
    assert_eq!(
        existing.stages[0],
        Some(DpiStage {
            x: 800,
            y: 800,
            lift_off: 1
        })
    );
    let mut desired = existing.clone();
    desired.wireless_hz = 8000;
    desired.wired_hz = 250;
    desired.bunny_hopping = Some(BunnyHopping::TimeoutMs(200));
    desired.default_stage = 1;
    desired.shift_stage = 2;
    desired.stages[2] = Some(DpiStage {
        x: 1600,
        y: 2400,
        lift_off: 3,
    });
    let buttons = move_trigger();
    assert_eq!(
        write_profile(
            &mut client,
            &backup,
            2,
            ProfileChanges {
                buttons: &buttons,
                sensitivity: Some(&desired.clone().into()),
                name: Some("Ranked"),
            },
            |_| Ok(()),
            |_| Ok(())
        )
        .unwrap(),
        WriteOutcome::Verified
    );
    let mut expected = original;
    expected[..4].copy_from_slice(&[6, 1, 1, 2]);
    expected[14..19].copy_from_slice(&[0x40, 0x06, 0x60, 0x09, 3]);
    expected[0x25] = 20;
    expected[0xa0..0xd0].fill(0);
    expected[0xa0..0xac].copy_from_slice(b"R\0a\0n\0k\0e\0d\0");
    expected[0x30..0x38].copy_from_slice(&[0x90, 0x0b, 0xff, 0, 0x80, 1, 0, 2]);
    expected[0x70..0x74].copy_from_slice(&[0x80, 1, 0, 1]);
    checksum(&mut expected);
    assert_eq!(client.transport.spare, expected);
    assert_eq!(client.transport.frames.len(), 18);
    let updated = super::read_verified(&mut client, MODEL, USB, |_| Ok(()))
        .unwrap()
        .0;
    assert_eq!(updated.sensitivity(2), Some(desired));
    assert_eq!(updated.profile_name(2).as_deref(), Some("Ranked"));
    assert_eq!(
        write_profile(
            &mut client,
            &updated,
            2,
            ProfileChanges {
                buttons: &restore_trigger(),
                sensitivity: Some(&existing.clone().into()),
                name: Some("Practice"),
            },
            |_| Ok(()),
            |_| Ok(())
        )
        .unwrap(),
        WriteOutcome::Verified
    );
    assert_eq!(client.transport.spare, original);
    assert_eq!(client.transport.frames.len(), 36);
}

#[test]
fn format7_sensitivity_only_write_and_restore_preserve_both_button_tables() {
    let (mut client, backup) = session();
    let original = client.transport.spare;
    let existing = backup.sensitivity(2).unwrap();
    let mut desired = existing.clone();
    desired.wired_hz = 250;
    desired.stages[0].as_mut().unwrap().x = 1600;
    let buttons = GShiftEdits::new();
    assert_eq!(
        write_profile(
            &mut client,
            &backup,
            2,
            ProfileChanges {
                buttons: &buttons,
                sensitivity: Some(&desired.clone().into()),
                name: None
            },
            |_| Ok(()),
            |_| Ok(())
        )
        .unwrap(),
        WriteOutcome::Verified
    );
    let mut expected = original;
    expected[1] = 1;
    expected[4..6].copy_from_slice(&1600_u16.to_le_bytes());
    checksum(&mut expected);
    assert_eq!(client.transport.spare, expected);
    let updated = super::read_verified(&mut client, MODEL, USB, |_| Ok(()))
        .unwrap()
        .0;
    assert_eq!(updated.sensitivity(2), Some(desired.clone()));
    assert_eq!(updated.profiles[1].g_shift, backup.profiles[1].g_shift);
    assert_eq!(
        write_profile(
            &mut client,
            &updated,
            2,
            ProfileChanges {
                buttons: &buttons,
                sensitivity: Some(&existing.clone().into()),
                name: None
            },
            |_| Ok(()),
            |_| Ok(())
        )
        .unwrap(),
        WriteOutcome::Verified
    );
    assert_eq!(client.transport.spare, original);

    let mut export_only = backup;
    export_only.profiles[1].g_shift = None;
    let edited = export_only
        .edit_profile(2, &buttons, Some(&desired.clone().into()), None)
        .unwrap();
    assert_eq!(edited.profiles[1].data_hex, super::encode_hex(&expected));
    assert!(edited.profiles[1].g_shift.is_none());
    let writes = client.transport.frames.len();
    assert!(
        write_profile(
            &mut client,
            &export_only,
            2,
            ProfileChanges {
                buttons: &buttons,
                sensitivity: Some(&desired.clone().into()),
                name: None
            },
            |_| Ok(()),
            |_| Ok(())
        )
        .is_err()
    );
    assert_eq!(client.transport.frames.len(), writes);
    assert_eq!(client.transport.spare, original);
}

#[test]
fn format7_invalid_sensitivity_cannot_begin_flash_write() {
    let (mut client, backup) = session();
    let original = backup.sensitivity(2).unwrap();
    let mut bad = original.clone();
    bad.bunny_hopping = Some(BunnyHopping::TimeoutMs(105));
    assert!(backup.edit_sensitivity(2, &bad).is_err());
    bad = original.clone();
    bad.wired_hz = 8000;
    assert!(backup.edit_sensitivity(2, &bad).is_err());
    bad = original.clone();
    bad.stages[0] = Some(DpiStage {
        x: 825,
        y: 800,
        lift_off: 1,
    });
    assert!(backup.edit_sensitivity(2, &bad).is_err());
    bad = original.clone();
    bad.stages[0] = None;
    assert!(
        write_profile(
            &mut client,
            &backup,
            2,
            ProfileChanges {
                buttons: &GShiftEdits::new(),
                sensitivity: Some(&bad.clone().into()),
                name: None,
            },
            |_| Ok(()),
            |_| Ok(())
        )
        .is_err()
    );
    assert!(client.transport.frames.is_empty());
    let mut unknown = backup.clone();
    let mut raw = client.transport.spare;
    raw[8] = 0;
    checksum(&mut raw);
    unknown.profiles[1].data_hex = super::encode_hex(&raw);
    assert!(unknown.sensitivity(2).is_none());
    assert!(unknown.edit_sensitivity(2, &original).is_err());
    raw = client.transport.spare;
    raw[0x25] = 0xfe;
    checksum(&mut raw);
    unknown.profiles[1].data_hex = super::encode_hex(&raw);
    let mut preserved = unknown.sensitivity(2).unwrap();
    assert_eq!(preserved.bunny_hopping, None);
    assert!(unknown.edit_sensitivity(2, &original).is_err());
    preserved.wired_hz = 250;
    let changed = unknown.edit_sensitivity(2, &preserved).unwrap();
    assert_eq!(&changed.profiles[1].data_hex[0x25 * 2..0x26 * 2], "fe");
}

#[test]
fn format7_wireless_name_export_does_not_grant_flash_write_eligibility() {
    let (mut client, mut backup) = session();
    let original = client.transport.spare;
    backup.usb_id = "046d:40a9".into();
    assert_eq!(backup.profile_name(2).as_deref(), Some("Practice"));
    let exported = backup.edit_profile_name(2, "Wireless").unwrap();
    assert_eq!(exported.profile_name(2).as_deref(), Some("Wireless"));
    let mut expected = original;
    expected[0xa0..0xd0].fill(0);
    expected[0xa0..0xb0].copy_from_slice(b"W\0i\0r\0e\0l\0e\0s\0s\0");
    checksum(&mut expected);
    assert_eq!(exported.profiles[1].data_hex, super::encode_hex(&expected));
    assert!(
        write_profile(
            &mut client,
            &backup,
            2,
            ProfileChanges {
                buttons: &GShiftEdits::new(),
                sensitivity: None,
                name: Some("Wireless")
            },
            |_| Ok(()),
            |_| Ok(())
        )
        .is_err()
    );
    assert!(client.transport.frames.is_empty());
    assert_eq!(client.transport.spare, original);
}

#[test]
fn unconfigured_bunny_hopping_and_profile_names_remain_distinct_from_unknown_bytes() {
    let (mut client, backup) = session();
    let mut erased = backup.clone();
    let mut raw = client.transport.spare;
    raw[0x25] = 0xff;
    raw[0xa0..0xd0].fill(0xff);
    checksum(&mut raw);
    erased.profiles[1].data_hex = super::encode_hex(&raw);
    assert_eq!(erased.profile_name(2).as_deref(), Some(""));
    let mut sensitivity = erased.sensitivity(2).unwrap();
    assert_eq!(sensitivity.bunny_hopping, Some(BunnyHopping::Unset));
    sensitivity.wired_hz = 250;
    let preserved = erased.edit_sensitivity(2, &sensitivity).unwrap();
    assert_eq!(&preserved.profiles[1].data_hex[0x25 * 2..0x26 * 2], "ff");
    sensitivity.bunny_hopping = Some(BunnyHopping::TimeoutMs(100));
    let initialized = erased
        .edit_profile(
            2,
            &GShiftEdits::new(),
            Some(&sensitivity.clone().into()),
            Some("Café"),
        )
        .unwrap();
    assert_eq!(initialized.profile_name(2).as_deref(), Some("Café"));
    assert_eq!(initialized.sensitivity(2), Some(sensitivity));

    let max = "x".repeat(23);
    let named = backup.edit_profile_name(2, &max).unwrap();
    assert_eq!(named.profile_name(2).as_deref(), Some(max.as_str()));
    for invalid in ["", "  ", "x\0y", "🎮", &"x".repeat(24)] {
        assert!(backup.edit_profile_name(2, invalid).is_err());
    }
    let mut unknown = backup.clone();
    raw = client.transport.spare;
    raw[0xa0..0xd0].fill(0x42);
    checksum(&mut raw);
    unknown.profiles[1].data_hex = super::encode_hex(&raw);
    assert!(unknown.profile_name(2).is_none());
    assert!(unknown.edit_profile_name(2, "Ranked").is_err());
    let changed = unknown
        .edit_sensitivity(2, &unknown.sensitivity(2).unwrap())
        .unwrap();
    assert_eq!(changed, unknown);

    let original = client.transport.spare;
    let no_buttons = GShiftEdits::new();
    assert_eq!(
        write_profile(
            &mut client,
            &backup,
            2,
            ProfileChanges {
                buttons: &no_buttons,
                sensitivity: None,
                name: Some("Ranked")
            },
            |_| Ok(()),
            |_| Ok(())
        )
        .unwrap(),
        WriteOutcome::Verified
    );
    let updated = super::read_verified(&mut client, MODEL, USB, |_| Ok(()))
        .unwrap()
        .0;
    assert_eq!(updated.profile_name(2).as_deref(), Some("Ranked"));
    assert_eq!(
        write_profile(
            &mut client,
            &updated,
            2,
            ProfileChanges {
                buttons: &no_buttons,
                sensitivity: None,
                name: Some("Practice")
            },
            |_| Ok(()),
            |_| Ok(())
        )
        .unwrap(),
        WriteOutcome::Verified
    );
    assert_eq!(client.transport.spare, original);
}

#[test]
fn directory_enable_and_disable_changes_only_verified_flag_and_crc() {
    let (mut client, mut backup) = session();
    backup.selected_slot = Some(1);
    let initial_directory = client.transport.directory;
    let initial_spare = client.transport.spare;
    assert_eq!(backup.profile_enable_change(2), Some(true));
    assert_eq!(backup.profile_enable_change(1), None);
    assert!(write_profile_enabled(&mut client, &backup, 1, false, |_| Ok(()), |_| Ok(())).is_err());
    client.transport.active = 4;
    assert!(write_profile_enabled(&mut client, &backup, 2, true, |_| Ok(()), |_| Ok(())).is_err());
    assert!(client.transport.frames.is_empty());
    client.transport.active = 1;
    assert_eq!(
        write_profile_enabled(&mut client, &backup, 2, true, |_| Ok(()), |_| Ok(())).unwrap(),
        WriteOutcome::Verified
    );
    let mut expected = initial_directory;
    expected[6] = 1;
    checksum(&mut expected);
    assert_eq!(client.transport.directory, expected);
    assert_eq!(client.transport.spare, initial_spare);
    assert_eq!(client.transport.active, 1);
    assert_eq!(client.transport.frames.len(), 18);
    assert_eq!(&client.transport.frames[0][4..10], &[0, 0, 0, 0, 0, 255]);
    assert!(write_profile_enabled(&mut client, &backup, 2, true, |_| Ok(()), |_| Ok(())).is_err());
    assert_eq!(client.transport.frames.len(), 18);
    let mut updated = super::read_verified(&mut client, MODEL, USB, |_| Ok(()))
        .unwrap()
        .0;
    updated.selected_slot = Some(1);
    assert_eq!(updated.profile_enable_change(2), Some(false));
    assert_eq!(updated.selectable_slots(), [2]);
    assert_eq!(
        write_profile_enabled(&mut client, &updated, 2, false, |_| Ok(()), |_| Ok(())).unwrap(),
        WriteOutcome::Verified
    );
    assert_eq!(client.transport.directory, initial_directory);
    assert_eq!(client.transport.spare, initial_spare);
    assert_eq!(client.transport.frames.len(), 36);
}

#[test]
fn directory_write_rejects_unknown_flags_and_does_not_retry_lost_commit() {
    let (mut client, mut backup) = session();
    backup.selected_slot = Some(1);
    let mut unknown = backup.clone();
    unknown.profiles[1].flag = 2;
    assert!(write_profile_enabled(&mut client, &unknown, 2, true, |_| Ok(()), |_| Ok(())).is_err());
    assert!(client.transport.frames.is_empty());
    client.transport.fault = Some(Fault::LostCommit);
    let error =
        write_profile_enabled(&mut client, &backup, 2, true, |_| Ok(()), |_| Ok(())).unwrap_err();
    assert!(error.to_string().contains("outcome is unconfirmed"));
    assert_eq!(client.transport.frames.len(), 18);
    assert_eq!(client.transport.directory[6], 1);
    assert_eq!(client.transport.spare, Wire::default().spare);
}

#[test]
fn format7_flash_replay_verifies_edit_and_explicit_restore() {
    let (mut client, backup) = session();
    let original = client.transport.spare;
    let original_directory = client.transport.directory;
    let edit = move_trigger();
    let mut verified = 0;
    let apply = write_profile_buttons(
        &mut client,
        &backup,
        2,
        &edit,
        |client| {
            assert!(client.is_healthy());
            verified += 1;
            Ok(())
        },
        |_| Ok(()),
    )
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

    let updated = super::read_verified(&mut client, MODEL, USB, |_| Ok(()))
        .unwrap()
        .0;
    assert_eq!(
        updated.profiles[1].g_shift.as_ref().unwrap().trigger_slots,
        [1]
    );
    assert_eq!(
        write_profile_buttons(&mut client, &updated, 2, &edit, |_| Ok(()), |_| Ok(())).unwrap(),
        WriteOutcome::Unchanged,
    );
    assert_eq!(client.transport.frames.len(), 18);
    let restore = restore_trigger();
    assert_eq!(
        write_profile_buttons(&mut client, &updated, 2, &restore, |_| Ok(()), |_| Ok(())).unwrap(),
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
        let result = write_profile_buttons(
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
            |_| Ok(()),
        );
        let expectation = match case {
            Guard::EnabledSlot => "onboard mode before editing an enabled slot",
            Guard::ActiveSlot | Guard::MissingActiveSlot => "Onboard memory has changed",
            Guard::ChangedSector | Guard::ChangedDirectory => "Onboard memory has changed",
            Guard::WrongFormat => "not verified for writes",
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
fn expired_preparation_sends_no_flash_requests() {
    let (mut client, backup) = session();
    let expired = std::time::Instant::now();
    let result = write_profile_buttons(
        &mut client,
        &backup,
        2,
        &alternate_action("Left click"),
        |_| Ok(()),
        |client| reserve_flash_window(client, expired, || panic!("must not reserve")),
    );
    assert!(matches!(result, Err(Error::Timeout)));
    assert!(client.transport.frames.is_empty());
}

#[test]
fn the_connection_must_still_match_after_commit() {
    let (mut client, backup) = session();
    let mut verified = false;
    let result = write_profile_buttons(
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
        |_| Ok(()),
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
        let result = write_profile_buttons(
            &mut client,
            &backup,
            2,
            &alternate_action("Left click"),
            |_| Ok(()),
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

fn relay_wire<const SIZE: usize>(
    mut relay: std::os::unix::net::UnixStream,
    mut wire: Wire<SIZE>,
    relay_fault: std::sync::Arc<std::sync::Mutex<Option<Fault>>>,
) -> Wire<SIZE> {
    use std::io::{Read, Write};
    loop {
        let mut size = [0];
        if relay.read_exact(&mut size).is_err() {
            return wire;
        }
        assert!(matches!(size[0], 7 | 20));
        let mut request = vec![0; usize::from(size[0])];
        relay.read_exact(&mut request).unwrap();
        let fault = *relay_fault.lock().unwrap();
        if fault == Some(Fault::OnboardMode) && wire.fault != fault {
            // The guest replaced the USB parent before entering onboard mode.
            wire.staged = None;
        }
        wire.fault = fault;
        wire.send(&request).unwrap();
        let reply = match wire.receive(Duration::ZERO) {
            Ok(reply) => reply,
            Err(Error::Timeout) => {
                relay.write_all(&[0]).unwrap();
                continue;
            }
            Err(error) => panic!("unexpected firmware fixture error: {error}"),
        };
        relay.write_all(&[reply.len() as u8]).unwrap();
        relay.write_all(&reply).unwrap();
    }
}

#[test]
#[ignore = "requires the flash replay UHID bridge in a disposable guest"]
fn replay_through_guest_hidraw() {
    use crate::devices::transport::Hidraw;
    use std::{fs, net::Shutdown, os::unix::net::UnixStream, path::PathBuf, thread, time::Instant};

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
    let relay = bridge.try_clone().unwrap();
    let fault = std::sync::Arc::new(std::sync::Mutex::new(None));
    let relay_fault = fault.clone();
    let firmware = thread::spawn(move || relay_wire(relay, Wire::default(), relay_fault));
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
    let backup = super::read_verified(&mut client, MODEL, USB, |_| Ok(()))
        .unwrap()
        .0;
    assert_eq!(
        write_profile_buttons(
            &mut client,
            &backup,
            2,
            &move_trigger(),
            |_| verify_fixture(),
            |_| Ok(()),
        )
        .unwrap(),
        WriteOutcome::Verified,
    );
    let changed = super::read_verified(&mut client, MODEL, USB, |_| Ok(()))
        .unwrap()
        .0;
    assert_eq!(
        changed.profiles[1].g_shift.as_ref().unwrap().trigger_slots,
        [1]
    );
    assert_eq!(
        write_profile_buttons(
            &mut client,
            &changed,
            2,
            &restore_trigger(),
            |_| { verify_fixture() },
            |_| Ok(())
        )
        .unwrap(),
        WriteOutcome::Verified,
    );
    assert_eq!(
        super::read_verified(&mut client, MODEL, USB, |_| Ok(()))
            .unwrap()
            .0,
        backup
    );
    drop(client);
    verify_service_on_guest_hidraw(&path, &uevent, &fault);
    bridge.shutdown(Shutdown::Both).unwrap();
    let wire = firmware.join().unwrap();
    assert_eq!(wire.frames.len(), 181);
    assert_eq!(wire.directory, Wire::default().directory);
    assert_eq!(wire.spare, Wire::default().spare);
    assert_eq!(wire.selected_addresses, [4, 1]);
    assert_eq!(wire.active, 1);
    println!("Verified and restored through guest hidraw and the service with 181 write reports");
    println!("Verified and restored the enabled profile directory through guest hidraw");
    println!(
        "Verified and restored enabled and active format-7 profile settings through guest hidraw"
    );
    println!("Verified two onboard selections through guest hidraw without flash writes");
    println!("Verified combined stored sensitivity and button edits through guest hidraw");
}

fn verify_service_on_guest_hidraw(
    path: &std::path::Path,
    uevent: &std::path::Path,
    fault: &std::sync::Mutex<Option<Fault>>,
) {
    use crate::{
        client::Client,
        devices::onboard::ShiftEdit,
        protocol::{Request, Response},
        service::Service,
    };
    use std::{
        fs,
        os::unix::fs::{PermissionsExt, symlink},
        sync::{
            Arc,
            atomic::{AtomicBool, Ordering},
        },
        thread,
        time::Instant,
    };

    let root = tempfile::tempdir().unwrap();
    let sysfs = root.path().join("sys");
    let usb = sysfs.join("devices/usb-test/1-1");
    let interface = usb.join("1-1:1.0/0003:046D:C09B.0001");
    fs::create_dir_all(&interface).unwrap();
    fs::write(usb.join("idVendor"), b"046d\n").unwrap();
    fs::write(usb.join("idProduct"), b"c09b\n").unwrap();
    fs::write(usb.join("busnum"), b"1\n").unwrap();
    fs::write(usb.join("devnum"), b"2\n").unwrap();
    fs::copy(uevent, interface.join("uevent")).unwrap();
    fs::copy(
        uevent.with_file_name("report_descriptor"),
        interface.join("report_descriptor"),
    )
    .unwrap();
    let incoming = sysfs.join("class/hidraw").join(path.file_name().unwrap());
    fs::create_dir_all(&incoming).unwrap();
    symlink(&interface, incoming.join("device")).unwrap();
    let (devices, _) = crate::devices::discover_with_connections(&sysfs);
    let [device] = devices.as_slice() else {
        panic!("expected only the emulated mouse in the guest")
    };
    assert_eq!(device.model_id, MODEL);
    assert_eq!(device.usb_id, USB);
    assert_eq!(device.hid_path.as_deref(), Some(path));

    let state = root.path().join("state");
    fs::create_dir(&state).unwrap();
    fs::set_permissions(&state, fs::Permissions::from_mode(0o700)).unwrap();
    let executable = std::env::current_exe().unwrap();
    let client = Client::new(&state);
    let start_service = || {
        let service =
            Service::bind_with_platform(&state, "/nonexistent-logilux-audio", &executable, &sysfs)
                .unwrap();
        let stop = Arc::new(AtomicBool::new(false));
        let service_stop = stop.clone();
        let worker = thread::spawn(move || service.run_until(service_stop).unwrap());
        let deadline = Instant::now() + Duration::from_secs(3);
        while client.request(Request::ServiceInfo).is_err() {
            assert!(Instant::now() < deadline, "guest service did not start");
            thread::sleep(Duration::from_millis(10));
        }
        (stop, worker)
    };
    let (stop, worker) = start_service();
    let read = || {
        let reply = client
            .request(Request::OnboardProfiles {
                device_id: device.id.clone(),
                connection_epoch: 1,
            })
            .unwrap();
        let Response::OnboardProfiles {
            device_id,
            backup,
            approval: Some(approval),
            write_pending: false,
            ..
        } = reply
        else {
            panic!("expected a verified spare slot: {reply:?}");
        };
        assert_eq!(device_id, device.id);
        (backup, approval)
    };
    let apply = |approval,
                 slot,
                 edits: GShiftEdits,
                 sensitivity: Option<super::Sensitivity>,
                 name: Option<&str>| {
        client.request(Request::ApplyOnboardProfile {
            device_id: device.id.clone(),
            connection_epoch: 1,
            approval,
            slot,
            sensitivity: sensitivity.map(Into::into),
            name: name.map(str::to_owned),
            edits: edits
                .into_iter()
                .map(|((layer, button), action)| ShiftEdit {
                    layer,
                    button,
                    action,
                })
                .collect(),
        })
    };
    let (original, initial) = read();
    assert_eq!(original.selected_slot, Some(1));
    assert!(apply(uuid::Uuid::new_v4(), 2, move_trigger(), None, None).is_err());
    assert!(apply(initial, 1, move_trigger(), None, None).is_err());
    assert!(
        apply(initial, 2, move_trigger(), None, None).is_err(),
        "a consumed token cannot write"
    );
    let (_, approval) = read();
    let original_sensitivity = original.sensitivity(2).unwrap();
    let mut desired = original_sensitivity.clone();
    desired.wireless_hz = 8000;
    desired.wired_hz = 250;
    desired.bunny_hopping = Some(BunnyHopping::TimeoutMs(200));
    desired.stages[1] = Some(DpiStage {
        x: 1600,
        y: 2400,
        lift_off: 3,
    });
    let changed = apply(
        approval,
        2,
        move_trigger(),
        Some(desired.clone()),
        Some("Ranked"),
    )
    .unwrap();
    assert!(matches!(
        changed,
        Response::OnboardProfileApplied {
            slot: 2,
            outcome: WriteOutcome::Verified,
            ..
        }
    ));
    assert!(
        apply(approval, 2, restore_trigger(), None, None).is_err(),
        "a write requires a new read"
    );
    let (updated, approval) = read();
    assert_eq!(
        updated.profiles[1].g_shift.as_ref().unwrap().trigger_slots,
        [1]
    );
    assert_eq!(updated.sensitivity(2), Some(desired));
    assert_eq!(updated.profile_name(2).as_deref(), Some("Ranked"));
    let restored = apply(
        approval,
        2,
        restore_trigger(),
        Some(original_sensitivity),
        Some("Practice"),
    )
    .unwrap();
    assert!(matches!(
        restored,
        Response::OnboardProfileApplied {
            slot: 2,
            outcome: WriteOutcome::Verified,
            ..
        }
    ));
    let (restored, approval) = read();
    assert_eq!(restored, original);

    *fault.lock().unwrap() = Some(Fault::LostBegin);
    let uncertain = apply(approval, 2, move_trigger(), None, None).unwrap_err();
    assert!(
        uncertain
            .to_string()
            .contains("write outcome is unconfirmed"),
        "{uncertain}"
    );
    *fault.lock().unwrap() = None;

    stop.store(true, Ordering::Release);
    worker.join().unwrap();
    let (stop, worker) = start_service();
    let assert_read_only = || {
        let reply = client
            .request(Request::OnboardProfiles {
                device_id: device.id.clone(),
                connection_epoch: 1,
            })
            .unwrap();
        assert!(matches!(reply, Response::OnboardProfiles {
            backup, approval: None, write_pending: true, ..
        } if backup == original));
    };
    assert_read_only();

    // Replacing a HID child does not end the parent USB enumeration.
    let rebound = usb.join("1-1:1.1/0003:046D:C09B.0002");
    fs::create_dir_all(&rebound).unwrap();
    for file in ["uevent", "report_descriptor"] {
        fs::copy(interface.join(file), rebound.join(file)).unwrap();
    }
    fs::remove_file(incoming.join("device")).unwrap();
    symlink(&rebound, incoming.join("device")).unwrap();
    assert_read_only();
    fs::remove_file(usb.join("devnum")).unwrap();
    assert_read_only();
    let refused = apply(approval, 2, move_trigger(), None, None).unwrap_err();
    assert!(
        refused.to_string().contains("Reconnect the mouse"),
        "{refused}"
    );

    // A replacement USB parent can issue a fresh approval from a verified read.
    let retired_usb = usb.with_file_name("retired-mouse");
    fs::rename(&usb, &retired_usb).unwrap();
    fs::create_dir_all(&rebound).unwrap();
    for file in ["idVendor", "idProduct", "busnum"] {
        fs::copy(retired_usb.join(file), usb.join(file)).unwrap();
    }
    fs::write(usb.join("devnum"), b"3\n").unwrap();
    for file in ["uevent", "report_descriptor"] {
        fs::copy(
            retired_usb
                .join(rebound.strip_prefix(&usb).unwrap())
                .join(file),
            rebound.join(file),
        )
        .unwrap();
    }
    let (before_enable, approval) = read();
    assert_eq!(before_enable, original);

    *fault.lock().unwrap() = Some(Fault::OnboardMode);
    let set_enabled = |approval, slot, enabled| {
        client.request(Request::SetOnboardProfileEnabled {
            device_id: device.id.clone(),
            connection_epoch: 1,
            approval,
            slot,
            enabled,
        })
    };
    assert!(matches!(
        set_enabled(approval, 2, true).unwrap(),
        Response::OnboardProfileEnabled {
            slot: 2,
            enabled: true,
            ..
        }
    ));
    assert!(set_enabled(approval, 2, true).is_err());

    let read_selection = || {
        let reply = client
            .request(Request::OnboardProfiles {
                device_id: device.id.clone(),
                connection_epoch: 1,
            })
            .unwrap();
        let Response::OnboardProfiles {
            backup,
            selection: Some(offer),
            write_pending: false,
            ..
        } = reply
        else {
            panic!("expected selectable onboard profiles: {reply:?}");
        };
        (backup, offer)
    };
    let select = |approval, slot| {
        client.request(Request::SelectOnboardProfile {
            device_id: device.id.clone(),
            connection_epoch: 1,
            approval,
            slot,
        })
    };
    let (enabled, approval) = read();
    assert_eq!(
        enabled.profile_edit_target(2),
        Some(super::ProfileEditTarget::Enabled)
    );
    assert!(matches!(
        apply(approval, 2, alternate_action("Left click"), None, None).unwrap(),
        Response::OnboardProfileApplied {
            slot: 2,
            outcome: WriteOutcome::Verified,
            ..
        }
    ));
    let (changed, approval) = read();
    assert_eq!(
        changed.profiles[1]
            .g_shift
            .as_ref()
            .unwrap()
            .alternate_actions[0],
        [0x80, 1, 0, 1]
    );
    assert!(matches!(
        apply(approval, 2, alternate_action("Right click"), None, None).unwrap(),
        Response::OnboardProfileApplied {
            slot: 2,
            outcome: WriteOutcome::Verified,
            ..
        }
    ));
    assert_eq!(read().0, enabled);
    let (first, offer) = read_selection();
    assert_eq!(first.selected_slot, Some(1));
    assert_eq!(offer.slots, [2]);
    assert!(matches!(
        select(offer.approval, 2).unwrap(),
        Response::OnboardProfileSelected { slot: 2, .. }
    ));
    assert!(select(offer.approval, 2).is_err());
    let (active, approval) = read();
    assert_eq!(
        active.profile_edit_target(2),
        Some(super::ProfileEditTarget::Active)
    );
    assert!(matches!(
        apply(approval, 2, alternate_action("Left click"), None, None).unwrap(),
        Response::OnboardProfileApplied {
            slot: 2,
            outcome: WriteOutcome::Verified,
            ..
        }
    ));
    let (changed, approval) = read();
    assert_eq!(changed.selected_slot, Some(2));
    assert_eq!(
        changed.profiles[1]
            .g_shift
            .as_ref()
            .unwrap()
            .alternate_actions[0],
        [0x80, 1, 0, 1]
    );
    assert!(matches!(
        apply(approval, 2, alternate_action("Right click"), None, None).unwrap(),
        Response::OnboardProfileApplied {
            slot: 2,
            outcome: WriteOutcome::Verified,
            ..
        }
    ));
    assert_eq!(read().0, active);
    let (second, offer) = read_selection();
    assert_eq!(second.selected_slot, Some(2));
    assert_eq!(offer.slots, [1]);
    assert!(matches!(
        select(offer.approval, 1).unwrap(),
        Response::OnboardProfileSelected { slot: 1, .. }
    ));
    let (restored, _) = read_selection();
    assert_eq!(restored, first);
    let (enabled_backup, approval) = read();
    assert_eq!(enabled_backup, first);
    assert!(matches!(
        set_enabled(approval, 2, false).unwrap(),
        Response::OnboardProfileEnabled {
            slot: 2,
            enabled: false,
            ..
        }
    ));
    let mut restored_original = original.clone();
    restored_original.onboard_mode = Some(1);
    assert_eq!(read().0, restored_original);

    stop.store(true, Ordering::Release);
    worker.join().unwrap();
}

#[test]
#[ignore = "requires the format-2 flash replay UHID bridge in a disposable guest"]
fn replay_legacy_through_guest_hidraw() {
    let product = std::env::var("LOGILUX_FLASH_PRODUCT").unwrap();
    match product.as_str() {
        "c07d" => replay_legacy_fixture::<256>(&product, "g502_core", FORMAT_2_G502, 2),
        "c332" => replay_legacy_fixture::<256>(&product, "g502_spectrum", FORMAT_2_G502, 2),
        "c08b" => replay_legacy_fixture::<256>(&product, "g502_hero", FORMAT_2_HERO, 2),
        "c08d" => replay_legacy_fixture::<255>(&product, "g502_wireless", FORMAT_3_LIGHTSPEED, 4),
        "c092" => replay_legacy_fixture::<255>(&product, "g203_lightsync", FORMAT_4_LIGHTSYNC, 1),
        "c094" => {
            replay_legacy_fixture::<255>(&product, "pro_x_wireless_mouse", FORMAT_4_SUPERLIGHT, 4)
        }
        _ => panic!("Unexpected legacy profile fixture product"),
    }
}

fn replay_legacy_fixture<const SIZE: usize>(
    product: &str,
    model: &str,
    header: [u8; 11],
    target_slot: u8,
) {
    use crate::{
        client::Client,
        devices::onboard::ShiftEdit,
        protocol::{Request, Response},
        service::Service,
    };
    use std::{
        fs,
        net::Shutdown,
        os::unix::{
            fs::{PermissionsExt, symlink},
            net::UnixStream,
        },
        path::PathBuf,
        sync::{
            Arc, Mutex,
            atomic::{AtomicBool, Ordering},
        },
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
    let fields = fs::read_to_string(&uevent).unwrap();
    assert!(
        fields
            .lines()
            .any(|line| line == "HID_UNIQ=logilux-flash-qa-only")
    );
    assert!(
        fields
            .lines()
            .any(|line| line == format!("HID_ID=0006:0000046D:0000{}", product.to_uppercase()))
    );
    let initial_wire = move || {
        if header == FORMAT_4_LIGHTSYNC {
            lightsync_wire::<SIZE>()
        } else {
            legacy_wire::<SIZE>(header)
        }
    };
    let bridge = UnixStream::connect("/tmp/logilux-flash-qa.sock").unwrap();
    let relay = bridge.try_clone().unwrap();
    let firmware = thread::spawn(move || {
        relay_wire(
            relay,
            initial_wire(),
            Arc::new(Mutex::new(Some(Fault::OnboardMode))),
        )
    });

    let root = tempfile::tempdir().unwrap();
    let sysfs = root.path().join("sys");
    let usb = sysfs.join("devices/usb-test/1-1");
    let interface = usb.join(format!("1-1:1.0/0003:046D:{}.0001", product.to_uppercase()));
    fs::create_dir_all(&interface).unwrap();
    fs::write(usb.join("idVendor"), b"046d\n").unwrap();
    fs::write(usb.join("idProduct"), format!("{product}\n")).unwrap();
    fs::write(usb.join("busnum"), b"1\n").unwrap();
    fs::write(usb.join("devnum"), b"2\n").unwrap();
    fs::copy(&uevent, interface.join("uevent")).unwrap();
    fs::copy(
        uevent.with_file_name("report_descriptor"),
        interface.join("report_descriptor"),
    )
    .unwrap();
    let incoming = sysfs.join("class/hidraw").join(path.file_name().unwrap());
    fs::create_dir_all(&incoming).unwrap();
    symlink(&interface, incoming.join("device")).unwrap();
    let (devices, _) = crate::devices::discover_with_connections(&sysfs);
    let [device] = devices.as_slice() else {
        panic!("Expected only the emulated mouse")
    };
    assert_eq!(device.model_id, model);
    assert_eq!(device.usb_id, format!("046d:{product}"));
    assert_eq!(device.hid_path.as_deref(), Some(path.as_path()));
    let state = root.path().join("state");
    fs::create_dir(&state).unwrap();
    fs::set_permissions(&state, fs::Permissions::from_mode(0o700)).unwrap();
    let executable = std::env::current_exe().unwrap();
    let mut service =
        Service::bind_with_platform(&state, "/nonexistent-logilux-audio", &executable, &sysfs)
            .unwrap();
    let owner_guard_reports = if header == FORMAT_3_LIGHTSPEED {
        service.exercise_onboard_input_ownership_fixture(device);
        180
    } else {
        0
    };
    let client = Client::new(&state);
    let stop = Arc::new(AtomicBool::new(false));
    let service_stop = stop.clone();
    let worker = thread::spawn(move || service.run_until(service_stop).unwrap());
    let deadline = Instant::now() + Duration::from_secs(3);
    while client.request(Request::ServiceInfo).is_err() {
        assert!(Instant::now() < deadline, "guest service did not start");
        thread::sleep(Duration::from_millis(10));
    }
    let read = || {
        let reply = client
            .request(Request::OnboardProfiles {
                device_id: device.id.clone(),
                connection_epoch: 1,
            })
            .unwrap();
        let Response::OnboardProfiles {
            backup,
            approval: Some(approval),
            selection,
            write_pending: false,
            ..
        } = reply
        else {
            panic!("Expected verified legacy slot: {reply:?}")
        };
        (backup, approval, selection)
    };
    let single_slot = header == FORMAT_4_LIGHTSYNC;
    let apply = |approval, action, name: &str, sensitivity| {
        client
            .request(Request::ApplyOnboardProfile {
                device_id: device.id.clone(),
                connection_epoch: 1,
                approval,
                slot: target_slot,
                edits: vec![ShiftEdit {
                    layer: if single_slot { Normal } else { Alternate },
                    button: if single_slot { 4 } else { header[5] },
                    action,
                }],
                sensitivity: Some(super::StoredSensitivity::Scalar(sensitivity)),
                name: Some(name.into()),
            })
            .unwrap()
    };
    let set_enabled = |approval, enabled| {
        client
            .request(Request::SetOnboardProfileEnabled {
                device_id: device.id.clone(),
                connection_epoch: 1,
                approval,
                slot: target_slot,
                enabled,
            })
            .unwrap()
    };
    let select = |approval, slot| {
        client
            .request(Request::SelectOnboardProfile {
                device_id: device.id.clone(),
                connection_epoch: 1,
                approval,
                slot,
            })
            .unwrap()
    };
    let finish = |expected_frames, selected: &[u16]| {
        stop.store(true, Ordering::Release);
        worker.join().unwrap();
        bridge.shutdown(Shutdown::Both).unwrap();
        let wire = firmware.join().unwrap();
        let initial = initial_wire();
        assert_eq!(wire.frames.len(), expected_frames);
        assert_eq!(wire.directory, initial.directory);
        assert_eq!(wire.spare, initial.spare);
        assert_eq!(wire.active, 1);
        assert_eq!(wire.selected_addresses, selected);
    };
    let (original, approval, selection) = read();
    assert_eq!(original.selected_slot, Some(1));
    let original_sensitivity = original.scalar_sensitivity(target_slot).unwrap();
    if single_slot {
        assert!(selection.is_none());
        assert!(original.profile_enable_change(1).is_none());
        let mut desired = original_sensitivity.clone();
        desired.rate_hz = 500;
        desired.stages[1] = Some(1000);
        assert!(matches!(
            apply(approval, G_SHIFT_TRIGGER, "Ranked", desired.clone()),
            Response::OnboardProfileApplied {
                slot: 1,
                outcome: WriteOutcome::Verified,
                ..
            }
        ));
        let (updated, approval, selection) = read();
        assert!(selection.is_none());
        assert_eq!(updated.scalar_sensitivity(1), Some(desired));
        assert_eq!(updated.profile_name(1).as_deref(), Some("Ranked"));
        assert_eq!(
            updated.profiles[0].g_shift.as_ref().unwrap().trigger_slots,
            [4]
        );
        assert!(matches!(
            apply(
                approval,
                action("Back"),
                "PROFILE_NAME_DEFAULT",
                original_sensitivity
            ),
            Response::OnboardProfileApplied {
                slot: 1,
                outcome: WriteOutcome::Verified,
                ..
            }
        ));
        assert_eq!(read().0, original);
        finish(36, &[]);
        println!(
            "Verified format-4 c092 guest single active profile sensitivity, name and trigger write and restoration"
        );
        return;
    }
    let mut desired = original_sensitivity.clone();
    desired.rate_hz = 250;
    desired.stages[0] = Some(1200);
    desired.stages[1] = Some(2400);
    desired.shift_stage = 1;
    assert!(matches!(
        apply(approval, action("Right click"), "Ranked", desired.clone()),
        Response::OnboardProfileApplied {
            slot,
            outcome: WriteOutcome::Verified,
            ..
        } if slot == target_slot
    ));
    let (updated, approval, _) = read();
    assert_eq!(updated.profile_name(target_slot).as_deref(), Some("Ranked"));
    assert_eq!(updated.scalar_sensitivity(target_slot), Some(desired));
    assert_eq!(
        updated.profiles[usize::from(target_slot - 1)]
            .g_shift
            .as_ref()
            .unwrap()
            .alternate_actions[usize::from(header[5]) - 1],
        [0x80, 1, 0, 2]
    );
    assert!(matches!(
        apply(
            approval,
            action("Left click"),
            "Practice",
            original_sensitivity
        ),
        Response::OnboardProfileApplied {
            slot,
            outcome: WriteOutcome::Verified,
            ..
        } if slot == target_slot
    ));
    let (restored, approval, _) = read();
    assert_eq!(restored, original);
    assert!(matches!(
        set_enabled(approval, true),
        Response::OnboardProfileEnabled {
            slot,
            enabled: true,
            ..
        } if slot == target_slot
    ));
    let (enabled, approval, _) = read();
    assert_eq!(
        enabled.profile_edit_target(target_slot),
        Some(super::ProfileEditTarget::Enabled)
    );
    let original_sensitivity = enabled.scalar_sensitivity(target_slot).unwrap();
    let mut edited_sensitivity = original_sensitivity.clone();
    edited_sensitivity.rate_hz = 500;
    assert!(
        matches!(apply(approval, action("Right click"), "Enabled", edited_sensitivity.clone()), Response::OnboardProfileApplied { slot, outcome: WriteOutcome::Verified, .. } if slot == target_slot)
    );
    let (edited, approval, _) = read();
    assert_eq!(
        edited.scalar_sensitivity(target_slot),
        Some(edited_sensitivity.clone())
    );
    assert!(
        matches!(apply(approval, action("Left click"), "Practice", original_sensitivity.clone()), Response::OnboardProfileApplied { slot, outcome: WriteOutcome::Verified, .. } if slot == target_slot)
    );
    let (restored, _, offer) = read();
    assert_eq!(restored, enabled);
    let offer = offer.unwrap();
    assert_eq!(offer.slots, [target_slot]);
    assert!(matches!(
        select(offer.approval, target_slot),
        Response::OnboardProfileSelected { slot, .. } if slot == target_slot
    ));
    let (active, approval, _) = read();
    assert_eq!(
        active.profile_edit_target(target_slot),
        Some(super::ProfileEditTarget::Active)
    );
    assert!(
        matches!(apply(approval, action("Right click"), "Active", edited_sensitivity.clone()), Response::OnboardProfileApplied { slot, outcome: WriteOutcome::Verified, .. } if slot == target_slot)
    );
    let (edited, approval, _) = read();
    assert_eq!(edited.selected_slot, Some(target_slot));
    assert_eq!(edited.profile_name(target_slot).as_deref(), Some("Active"));
    assert_eq!(
        edited.scalar_sensitivity(target_slot),
        Some(edited_sensitivity)
    );
    assert!(
        matches!(apply(approval, action("Left click"), "Practice", original_sensitivity), Response::OnboardProfileApplied { slot, outcome: WriteOutcome::Verified, .. } if slot == target_slot)
    );
    let (restored, _, offer) = read();
    assert_eq!(restored, active);
    let offer = offer.unwrap();
    assert_eq!(offer.slots, [1]);
    assert!(matches!(
        select(offer.approval, 1),
        Response::OnboardProfileSelected { slot: 1, .. }
    ));
    let (_, approval, _) = read();
    assert!(matches!(
        set_enabled(approval, false),
        Response::OnboardProfileEnabled {
            slot,
            enabled: false,
            ..
        } if slot == target_slot
    ));
    assert_eq!(read().0, original);
    finish(144 + owner_guard_reports, &[4, 1]);
    println!(
        "Verified format-{} {product} guest directory, name, scalar settings and {}-button writes and restoration, including enabled and active slots",
        header[1],
        if header[5] == 11 { "eleven" } else { "five" }
    );
}
