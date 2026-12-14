//! Per-account reservations and a boot-scoped account claim for each HID interface.
use crate::{
    devices::{HidConnection, hidpp_controls::LightingSoftwareIds},
    error::{Error, Result},
};
use serde::{Deserialize, Serialize};
use std::{
    ffi::{CStr, OsStr},
    fs::{self, DirBuilder, File, OpenOptions, TryLockError},
    io::{self, Read},
    os::unix::{
        ffi::OsStrExt,
        fs::{DirBuilderExt, MetadataExt, OpenOptionsExt},
    },
    path::{Path, PathBuf},
};

const MAX_RECORD_BYTES: u64 = 32 * 1024;
const CLAIM_DIRECTORY: &str = "/run/logilux-hidpp";
const CLAIM_NAMESPACE: uuid::Uuid = uuid::Uuid::from_u128(0x89ef4c113a2443789391c47cc2b19cd2);

fn claim_connection(directory: &Path, boot_id: &str, connection: &HidConnection) -> Result<()> {
    let invalid_directory = || {
        Error::Unavailable(
            "The HID++ connection directory is unavailable. Set up device access in Logilux and reconnect the receiver or device."
                .into(),
        )
    };
    let metadata = fs::symlink_metadata(directory).map_err(|_| invalid_directory())?;
    if !metadata.is_dir() || metadata.uid() != 0 || metadata.mode() & 0o1777 != 0o1777 {
        return Err(invalid_directory());
    }

    // Use the installer-owned runtime path so logout's IPC cleanup cannot
    // erase the previous account's claim while the receiver stays attached.
    let identity = serde_json::to_vec(&(boot_id, connection))?;
    let name = uuid::Uuid::new_v5(&CLAIM_NAMESPACE, &identity);
    let path = directory.join(format!("logilux-hidpp-{name}"));
    let file = match OpenOptions::new()
        .read(true)
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(&path)
    {
        Ok(file) => file,
        Err(error) if error.kind() == io::ErrorKind::AlreadyExists => OpenOptions::new()
            .read(true)
            .custom_flags(libc::O_PATH | libc::O_NOFOLLOW)
            .open(&path)?,
        Err(error) => return Err(error.into()),
    };
    let metadata = file.metadata()?;
    if !metadata.is_file()
        || metadata.mode() & 0o077 != 0
        || metadata.len() != 0
        || metadata.uid() != unsafe { libc::geteuid() }
    {
        return Err(Error::Unavailable(
            "Another Linux account owns the HID++ command reservation for this connection. Reconnect the receiver or directly connected device before changing software control.".into(),
        ));
    }
    Ok(())
}

fn check_device_access(endpoint: &Path) -> Result<()> {
    use std::os::unix::fs::FileTypeExt;
    // Ask the kernel for the same read/write access that the command needs.
    // An inactive desktop with a stale inventory cannot reserve the interface.
    let device = OpenOptions::new()
        .read(true)
        .write(true)
        .custom_flags(libc::O_NONBLOCK | libc::O_NOFOLLOW)
        .open(endpoint)?;
    if !device.metadata()?.file_type().is_char_device() {
        return Err(Error::Unavailable(
            "The HID interface is no longer available.".into(),
        ));
    }
    Ok(())
}

// The effective UID, rather than a launcher's HOME or XDG environment, owns
// any unanswered HID++ transaction.
fn account_home() -> Result<PathBuf> {
    let uid = unsafe { libc::geteuid() };
    let mut entry = std::mem::MaybeUninit::<libc::passwd>::uninit();
    let mut found = std::ptr::null_mut();
    let mut buffer = vec![0u8; 16 * 1024];
    loop {
        // The account record's string pointers are valid inside the live
        // buffer after a successful lookup.
        let status = unsafe {
            libc::getpwuid_r(
                uid,
                entry.as_mut_ptr(),
                buffer.as_mut_ptr().cast(),
                buffer.len(),
                &mut found,
            )
        };
        match status {
            libc::ERANGE if buffer.len() < 1024 * 1024 => {
                buffer.resize(buffer.len() * 2, 0);
            }
            0 if !found.is_null() => {
                let home = unsafe { entry.assume_init() }.pw_dir;
                if !home.is_null() {
                    let path = PathBuf::from(OsStr::from_bytes(
                        unsafe { CStr::from_ptr(home) }.to_bytes(),
                    ));
                    if path.is_absolute() && path.parent().is_some() {
                        return Ok(path);
                    }
                }
                break;
            }
            0 => break,
            status => return Err(io::Error::from_raw_os_error(status).into()),
        }
    }
    Err(Error::Unavailable(
        "The Linux user account has no private state location for HID++ commands".into(),
    ))
}

#[derive(Serialize, Deserialize)]
struct Record {
    boot_id: String,
    connection: HidConnection,
    software_ids: LightingSoftwareIds,
}

pub(super) struct Journal<'a> {
    lock: File,
    record: PathBuf,
    boot_id: &'a str,
    connection: &'a HidConnection,
}

impl Drop for Journal<'_> {
    fn drop(&mut self) {
        // A fork can briefly retain this descriptor even when it closes at exec.
        let _ = self.lock.unlock();
    }
}

impl<'a> Journal<'a> {
    pub(super) fn acquire(
        endpoint: &Path,
        slot: u8,
        boot_id: &'a str,
        connection: &'a HidConnection,
    ) -> Result<Self> {
        let state_directory = account_home()?.join(".local/state/logilux/hidpp-lighting");
        let journal = Self::acquire_in(&state_directory, endpoint, slot, boot_id, connection)?;
        check_device_access(endpoint)?;
        claim_connection(Path::new(CLAIM_DIRECTORY), boot_id, connection)?;
        Ok(journal)
    }

    fn acquire_in(
        state_directory: &Path,
        endpoint: &Path,
        slot: u8,
        boot_id: &'a str,
        connection: &'a HidConnection,
    ) -> Result<Self> {
        // A shared account home can be mounted on multiple hosts. The boot
        // directory keeps their locks and replies separate.
        let directory = state_directory.join(boot_id);
        DirBuilder::new()
            .recursive(true)
            .mode(0o700)
            .create(&directory)?;
        let meta = fs::symlink_metadata(&directory)?;
        let uid = unsafe { libc::geteuid() };
        if !meta.is_dir() || meta.uid() != uid || meta.mode() & 0o077 != 0 {
            return Err(Error::Unavailable(
                "The shared HID++ journal directory must be private and owned by this user".into(),
            ));
        }
        let device = endpoint
            .file_name()
            .and_then(|name| name.to_str())
            .filter(|name| {
                name.strip_prefix("hidraw").is_some_and(|number| {
                    !number.is_empty() && number.bytes().all(|n| n.is_ascii_digit())
                })
            })
            .ok_or_else(|| {
                Error::Protocol("Invalid HID++ endpoint for lighting recovery".into())
            })?;
        let lock = OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .mode(0o600)
            .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
            .open(directory.join(format!("{device}.lock")))?;
        let meta = lock.metadata()?;
        if !meta.is_file() || meta.uid() != uid || meta.mode() & 0o077 != 0 {
            return Err(Error::Unavailable(
                "The shared HID++ journal lock must be private and owned by this user".into(),
            ));
        }
        match lock.try_lock() {
            Ok(()) => {}
            Err(TryLockError::WouldBlock) => return Err(Error::HidBusy),
            Err(TryLockError::Error(error)) => return Err(error.into()),
        }
        Ok(Self {
            lock,
            record: directory.join(format!("{device}-{slot}.json")),
            boot_id,
            connection,
        })
    }

    pub(super) fn read(&self) -> Result<LightingSoftwareIds> {
        let record = match OpenOptions::new()
            .read(true)
            .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
            .open(&self.record)
        {
            Ok(record) => record,
            Err(error) if error.kind() == io::ErrorKind::NotFound => {
                return Ok(LightingSoftwareIds::default());
            }
            Err(error) => return Err(error.into()),
        };
        let meta = record.metadata()?;
        if !meta.is_file() || meta.uid() != unsafe { libc::geteuid() } || meta.mode() & 0o077 != 0 {
            return Err(Error::Unavailable(
                "The shared HID++ journal record must be private and owned by this user".into(),
            ));
        }
        let mut bytes = Vec::new();
        record.take(MAX_RECORD_BYTES + 1).read_to_end(&mut bytes)?;
        if bytes.len() as u64 > MAX_RECORD_BYTES {
            return Err(Error::Protocol(
                "Oversized HID++ lighting journal record".into(),
            ));
        }
        let record: Record = serde_json::from_slice(&bytes)?;
        if record.boot_id == self.boot_id && &record.connection == self.connection {
            return Ok(record.software_ids);
        }
        Ok(LightingSoftwareIds::default())
    }

    pub(super) fn finish_control<T>(
        &self,
        software_ids: LightingSoftwareIds,
        result: Result<(T, bool)>,
    ) -> Result<(T, bool)> {
        if let Err(error) = self.write(software_ids) {
            use crate::devices::hidpp_controls::RECONNECT_LIGHTING_DEVICE;
            let outcome = match &result {
                Ok((_, true)) => "The control mode was verified.".into(),
                Ok((_, false)) => {
                    "The device acknowledged the change. Lighting ownership remains unverified."
                        .into()
                }
                Err(error) => error.to_string(),
            };
            return Err(Error::Unavailable(format!(
                "{outcome}\nThe lighting recovery record could not be updated: {error}. Read live settings to refresh available controls. {RECONNECT_LIGHTING_DEVICE}"
            )));
        }
        result
    }

    pub(super) fn write(&self, software_ids: LightingSoftwareIds) -> Result<()> {
        if software_ids == LightingSoftwareIds::default() {
            return match fs::remove_file(&self.record) {
                Ok(()) => Ok(()),
                Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
                Err(error) => Err(error.into()),
            };
        }
        let directory = self
            .record
            .parent()
            .expect("journal resides in its private directory");
        let mut file = tempfile::NamedTempFile::new_in(directory)?;
        serde_json::to_writer(
            &mut file,
            &Record {
                boot_id: self.boot_id.into(),
                connection: self.connection.clone(),
                software_ids,
            },
        )?;
        file.as_file().sync_data()?;
        file.persist(&self.record).map_err(|error| error.error)?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;

    #[test]
    fn journal_write_failure_keeps_the_hardware_outcome_in_the_error() {
        let fixture = tempfile::Builder::new()
            .permissions(fs::Permissions::from_mode(0o700))
            .tempdir()
            .unwrap();
        let observation = fixture.path().join("hid");
        fs::create_dir(&observation).unwrap();
        fs::write(observation.join("uevent"), "HID_NAME=Lighting fixture\n").unwrap();
        let connection = HidConnection::read(fixture.path(), &observation).unwrap();
        let journal = Journal::acquire_in(
            fixture.path(),
            Path::new("/dev/hidraw7"),
            2,
            "boot",
            &connection,
        )
        .unwrap();
        fs::create_dir(&journal.record).unwrap();
        for (result, expected) in [
            (Ok(((), true)), "The control mode was verified."),
            (Ok(((), false)), "Lighting ownership remains unverified."),
            (
                Err(Error::Unavailable("Previous control restored.".into())),
                "Previous control restored.",
            ),
        ] {
            let error = journal
                .finish_control(LightingSoftwareIds::default(), result)
                .unwrap_err()
                .to_string();
            assert!(error.contains(expected), "{error}");
            assert!(
                error.contains("The lighting recovery record could not be updated"),
                "{error}"
            );
        }
    }

    #[test]
    fn competing_daemons_share_a_lock_and_keep_reservations_until_reconnection() {
        let fixture = tempfile::Builder::new()
            .permissions(fs::Permissions::from_mode(0o700))
            .tempdir()
            .unwrap();
        let observation = fixture.path().join("hid");
        fs::create_dir(&observation).unwrap();
        fs::write(observation.join("uevent"), "HID_NAME=Lighting fixture\n").unwrap();
        let connection = HidConnection::read(fixture.path(), &observation).unwrap();
        let endpoint = Path::new("/dev/hidraw7");
        let open = |slot, boot, connection| {
            Journal::acquire_in(fixture.path(), endpoint, slot, boot, connection)
        };
        let active = open(2, "boot", &connection).unwrap();
        assert!(matches!(open(2, "boot", &connection), Err(Error::HidBusy)));
        assert!(matches!(open(3, "boot", &connection), Err(Error::HidBusy)));
        active
            .write(LightingSoftwareIds::default().reserve_lighting())
            .unwrap();
        let other_host = open(2, "other-boot", &connection).unwrap();
        assert!(other_host.read().unwrap() == LightingSoftwareIds::default());
        other_host.write(LightingSoftwareIds::default()).unwrap();
        drop(other_host);
        assert!(active.read().unwrap().available(None).is_none());
        assert!(active.read().unwrap().available_background().is_some());
        drop(active);
        assert!(
            open(3, "boot", &connection)
                .unwrap()
                .read()
                .unwrap()
                .available(None)
                .is_some()
        );
        assert!(
            open(2, "next boot", &connection)
                .unwrap()
                .read()
                .unwrap()
                .available(None)
                .is_some()
        );
        let restarted = open(2, "boot", &connection).unwrap();
        assert!(restarted.read().unwrap().available(None).is_none());
        let mut ids = LightingSoftwareIds::default();
        ids.retire(ids.available(None).unwrap());
        restarted.write(ids).unwrap();
        let inherited_lock = restarted.lock.try_clone().unwrap();
        drop(restarted);
        assert_eq!(
            open(2, "boot", &connection)
                .unwrap()
                .read()
                .unwrap()
                .available(None),
            Some(0x09)
        );
        drop(inherited_lock);
        fs::rename(&observation, fixture.path().join("old-hid")).unwrap();
        fs::create_dir(&observation).unwrap();
        fs::write(observation.join("uevent"), "HID_NAME=Lighting fixture\n").unwrap();
        let replacement = HidConnection::read(fixture.path(), &observation).unwrap();
        assert_eq!(
            open(2, "boot", &replacement)
                .unwrap()
                .read()
                .unwrap()
                .available(None),
            Some(0x0e)
        );
    }
}
