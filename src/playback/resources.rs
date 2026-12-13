//! Private state ownership for playback exports.
use super::export::{ExportPlan, InputLayout};
use crate::error::{Error, Result};
use std::{
    collections::HashSet,
    fs::{self, File, Metadata, OpenOptions},
    io,
    os::{
        fd::AsRawFd,
        unix::fs::{FileTypeExt, MetadataExt, OpenOptionsExt},
    },
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

#[derive(Clone, Copy, PartialEq, Eq)]
struct Identity {
    device: u64,
    inode: u64,
}
impl From<&Metadata> for Identity {
    fn from(m: &Metadata) -> Self {
        Self {
            device: m.dev(),
            inode: m.ino(),
        }
    }
}
fn invalid(message: &str) -> Error {
    Error::Unavailable(message.into())
}
fn owned(m: &Metadata) -> bool {
    m.uid() == unsafe { libc::geteuid() } && m.mode() & 0o077 == 0
}
fn metadata(path: &Path) -> Result<Option<Metadata>> {
    match fs::symlink_metadata(path) {
        Ok(m) => Ok(Some(m)),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e.into()),
    }
}
fn marker(m: &Metadata) -> Result<Identity> {
    if !owned(m) || !m.is_file() || m.nlink() != 1 || m.len() != 0 {
        return Err(invalid(
            "Playback owner marker is not a private empty regular file",
        ));
    }
    Ok(m.into())
}
fn fifo(m: &Metadata) -> Result<Identity> {
    if !owned(m) || !m.file_type().is_fifo() || m.nlink() != 1 {
        return Err(invalid("Playback input is not a private owned FIFO"));
    }
    Ok(m.into())
}

/// Held through recovery and the entire live route. Never unlink the lock file:
/// another opener must keep locking the same inode after this handle closes.
pub(super) struct RouteDirectory {
    root: PathBuf,
    _lock: File,
    owner_pid: libc::pid_t,
}
impl Drop for RouteDirectory {
    fn drop(&mut self) {
        // flock follows the open file description, including copies briefly
        // inherited by concurrent fork/exec. End the owner's lock explicitly;
        // a forked copy must not release its still-running parent's lock.
        if unsafe { libc::getpid() } == self.owner_pid {
            while unsafe { libc::flock(self._lock.as_raw_fd(), libc::LOCK_UN) } != 0 {
                if io::Error::last_os_error().kind() != io::ErrorKind::Interrupted {
                    break;
                }
            }
        }
    }
}
pub(super) struct ExportRecord {
    pub(super) plan: ExportPlan,
    marker: PathBuf,
    marker_identity: Identity,
    fifo_identity: Option<Identity>,
}
impl RouteDirectory {
    pub(super) fn open_for_recovery(root: &Path, deadline: Instant) -> Result<Self> {
        // After a crash, a child between fork and exec can briefly retain the lock.
        Self::open_until(
            root,
            deadline.min(Instant::now() + Duration::from_millis(100)),
        )
    }

    pub(super) fn open(root: &Path) -> Result<Self> {
        Self::open_until(root, Instant::now())
    }

    fn open_until(root: &Path, deadline: Instant) -> Result<Self> {
        let m = fs::symlink_metadata(root)?;
        if !owned(&m) || !m.is_dir() {
            return Err(invalid(
                "Playback state directory must be private and user-owned",
            ));
        }
        let root = fs::canonicalize(root)?;
        if Identity::from(&fs::symlink_metadata(&root)?) != Identity::from(&m) {
            return Err(invalid("Playback state directory changed"));
        }
        let lock = OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .mode(0o600)
            .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK | libc::O_CLOEXEC)
            .open(root.join("playback.lock"))?;
        marker(&lock.metadata()?)?;
        loop {
            // SAFETY: the live descriptor owns this private lock throughout the route.
            if unsafe { libc::flock(lock.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) } == 0 {
                break;
            }
            let error = io::Error::last_os_error();
            if error.kind() != io::ErrorKind::WouldBlock {
                return Err(error.into());
            }
            let remaining = deadline.saturating_duration_since(Instant::now());
            if remaining.is_zero() {
                return Err(invalid("Another playback route owns this state directory"));
            }
            std::thread::sleep(remaining.min(Duration::from_millis(5)));
        }
        Ok(Self {
            root,
            _lock: lock,
            owner_pid: unsafe { libc::getpid() },
        })
    }
    fn marker_path(&self, id: uuid::Uuid, plan: &ExportPlan) -> PathBuf {
        let transport = if plan.monitor { "-monitor" } else { "" };
        self.root.join(format!(
            "playback-{}{}{transport}.owner",
            id.simple(),
            plan.layout.suffix(),
        ))
    }

    fn record(&self, id: uuid::Uuid, plan: ExportPlan) -> Result<ExportRecord> {
        let marker_path = self.marker_path(id, &plan);
        let marker_identity = marker(&fs::symlink_metadata(&marker_path)?)?;
        let fifo_identity = metadata(&plan.fifo)?.as_ref().map(fifo).transpose()?;
        if plan.monitor && fifo_identity.is_some() {
            return Err(invalid("Playback monitor has an unexpected FIFO"));
        }
        Ok(ExportRecord {
            plan,
            marker: marker_path,
            marker_identity,
            fifo_identity,
        })
    }
    pub(super) fn records(&self) -> Result<Vec<ExportRecord>> {
        let mut records = Vec::new();
        let mut seen = HashSet::new();
        for entry in fs::read_dir(&self.root)? {
            let entry = entry?;
            let name = entry.file_name();
            let Some(name) = name.to_str() else { continue };
            let Some(id) = name
                .strip_prefix("playback-")
                .and_then(|n| n.strip_suffix(".owner"))
            else {
                continue;
            };
            let Some((id, suffix)) = id.split_at_checked(32) else {
                continue;
            };
            let monitor_suffix = suffix.strip_suffix("-monitor");
            let Some(layout) = InputLayout::from_suffix(monitor_suffix.unwrap_or(suffix)) else {
                continue;
            };
            if !id
                .bytes()
                .all(|c| c.is_ascii_digit() || (b'a'..=b'f').contains(&c))
            {
                continue;
            }
            if records.len() >= 256 {
                return Err(invalid("Too many playback recovery markers"));
            }
            let id = uuid::Uuid::parse_str(id)
                .map_err(|_| invalid("Invalid playback owner identity"))?;
            if !seen.insert(id) {
                return Err(invalid("Playback recovery marker is ambiguous"));
            }
            let mut plan = match monitor_suffix {
                Some(_) => ExportPlan::for_monitor(&self.root, id, layout)?,
                None => ExportPlan::new(&self.root, id, layout)?,
            };
            plan.recovering = true;
            records.push(self.record(id, plan)?);
        }
        Ok(records)
    }
    #[cfg(test)]
    pub(super) fn create(&self, layout: InputLayout) -> Result<(ExportRecord, File)> {
        use std::{ffi::CString, os::unix::ffi::OsStrExt};

        let id = uuid::Uuid::new_v4();
        let plan = ExportPlan::new(&self.root, id, layout)?;
        self.create_marker(id, &plan)?;
        let path = CString::new(plan.fifo.as_os_str().as_bytes())
            .map_err(|_| invalid("Playback FIFO path contains NUL"))?;
        // SAFETY: the unique, terminated path is within this owned private root.
        if unsafe { libc::mkfifo(path.as_ptr(), 0o600) } != 0 {
            return Err(io::Error::last_os_error().into());
        }
        let reader = OpenOptions::new()
            .read(true)
            .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK | libc::O_CLOEXEC)
            .open(&plan.fifo)?;
        let record = self.record(id, plan)?;
        if record.fifo_identity != Some(fifo(&reader.metadata()?)?) {
            return Err(invalid("Playback FIFO changed during creation"));
        }
        Ok((record, reader))
    }
    pub(super) fn create_monitor(&self, layout: InputLayout) -> Result<ExportRecord> {
        let id = uuid::Uuid::new_v4();
        let plan = ExportPlan::for_monitor(&self.root, id, layout)?;
        self.create_marker(id, &plan)?;
        self.record(id, plan)
    }
    fn create_marker(&self, id: uuid::Uuid, plan: &ExportPlan) -> Result<()> {
        // The empty marker is valid before any FIFO or server mutation.
        OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .custom_flags(libc::O_NOFOLLOW | libc::O_CLOEXEC)
            .open(self.marker_path(id, plan))?
            .sync_all()?;
        Ok(())
    }
    /// Call only after a fresh server inventory proves the exact export absent.
    /// Preserve the owner marker on uncertainty, including failed unload.
    pub(super) fn remove(&self, record: &ExportRecord) -> Result<()> {
        if record.marker.parent() != Some(self.root.as_path())
            || record.plan.fifo.parent() != Some(self.root.as_path())
        {
            return Err(invalid(
                "Playback record belongs to another state directory",
            ));
        }
        let marker_now = metadata(&record.marker)?;
        let fifo_now = metadata(&record.plan.fifo)?;
        if marker_now.is_none() && fifo_now.is_none() {
            return Ok(());
        }
        if marker_now.as_ref().map(marker).transpose()? != Some(record.marker_identity) {
            return Err(invalid("Playback recovery marker changed"));
        }
        if let Some(m) = fifo_now {
            if Some(fifo(&m)?) != record.fifo_identity {
                return Err(invalid("Playback FIFO identity changed"));
            }
            fs::remove_file(&record.plan.fifo)?;
        }
        fs::remove_file(&record.marker)?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        fs,
        io::Read,
        os::unix::fs::{FileTypeExt, MetadataExt, PermissionsExt, symlink},
    };
    fn root() -> tempfile::TempDir {
        let root = tempfile::tempdir().unwrap();
        fs::set_permissions(root.path(), fs::Permissions::from_mode(0o700)).unwrap();
        root
    }
    // Missing validation/lock would allow two jobs to recover each other's route.
    #[test]
    fn directory_is_private_and_exclusive_until_the_owner_drops() {
        let root = root();
        fs::set_permissions(root.path(), fs::Permissions::from_mode(0o755)).unwrap();
        assert!(RouteDirectory::open(root.path()).is_err());
        fs::set_permissions(root.path(), fs::Permissions::from_mode(0o700)).unwrap();
        let first = RouteDirectory::open(root.path()).unwrap();
        assert!(RouteDirectory::open(root.path()).is_err());
        drop(first);
        assert!(RouteDirectory::open(root.path()).is_ok());
        let alias = root.path().join("alias");
        symlink(root.path(), &alias).unwrap();
        assert!(RouteDirectory::open(&alias).is_err());
    }
    #[test]
    fn a_copied_descriptor_cannot_keep_or_release_a_new_owners_lock() {
        let root = root();
        let first = RouteDirectory::open(root.path()).unwrap();
        let copied = first._lock.try_clone().unwrap();
        assert!(RouteDirectory::open(root.path()).is_err());
        drop(first);
        // fork shares the open file description until exec closes CLOEXEC FDs.
        // Keep that description alive deterministically rather than racing fork.
        let second = RouteDirectory::open(root.path()).unwrap();
        drop(copied);
        assert!(RouteDirectory::open(root.path()).is_err());
        drop(second);
        assert!(RouteDirectory::open(root.path()).is_ok());
    }
    #[test]
    fn crash_recovery_waits_for_a_briefly_inherited_lock() {
        let root = root();
        let directory = RouteDirectory::open(root.path()).unwrap();
        let export = directory.create_monitor(InputLayout::Stereo).unwrap();
        drop(directory);

        let crashed_owner = File::open(root.path().join("playback.lock")).unwrap();
        assert_eq!(
            unsafe { libc::flock(crashed_owner.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) },
            0
        );
        // Closing the parent descriptor after a crash leaves the child's copy locked.
        let inherited = crashed_owner.try_clone().unwrap();
        drop(crashed_owner);
        assert!(RouteDirectory::open(root.path()).is_err());
        assert!(RouteDirectory::open_for_recovery(root.path(), Instant::now()).is_err());
        assert!(export.marker.exists());

        std::thread::scope(|scope| {
            scope.spawn(move || {
                std::thread::sleep(Duration::from_millis(30));
                drop(inherited);
            });
            let recovered = RouteDirectory::open_for_recovery(
                root.path(),
                Instant::now() + Duration::from_secs(5),
            )
            .unwrap();
            assert_eq!(recovered.records().unwrap().len(), 1);
            recovered.remove(&export).unwrap();
        });
        assert!(!export.marker.exists());
    }

    #[test]
    fn surround_monitor_and_legacy_fifo_recover_only_their_own_modules() {
        let root = root();
        let directory = RouteDirectory::open(root.path()).unwrap();
        let monitor = directory.create_monitor(InputLayout::Surround71).unwrap();
        let (legacy, _reader) = directory.create(InputLayout::Surround51).unwrap();
        assert!(!monitor.plan.fifo.exists());
        assert!(legacy.plan.fifo.exists());

        let inventory = format!(
            "1\tmodule-null-sink\t{}\t\n2\tmodule-pipe-sink\t{}\t\n3\tmodule-pipe-sink\t{}\t\n",
            monitor.plan.arguments.join(" "),
            legacy.plan.arguments.join(" "),
            monitor.plan.arguments.join(" "),
        );
        let records = directory.records().unwrap();
        assert_eq!(records.len(), 2);
        for record in &records {
            assert_eq!(
                record.plan.matching_modules(inventory.as_bytes()).unwrap(),
                if record.plan.monitor {
                    vec![1]
                } else {
                    vec![2]
                }
            );
            directory.remove(record).unwrap();
        }
        assert!(directory.records().unwrap().is_empty());
    }
    // A broad glob or an eager Drop cleanup would destroy unrelated/recoverable state.
    #[test]
    fn pending_export_has_private_fifo_and_survives_drop_for_scoped_recovery() {
        let root = root();
        fs::write(
            root.path()
                .join("microphone-00000000000000000000000000000000.fifo"),
            b"keep",
        )
        .unwrap();
        let directory = RouteDirectory::open(root.path()).unwrap();
        let (record, mut reader) = directory.create(InputLayout::Stereo).unwrap();
        assert!(reader.metadata().unwrap().file_type().is_fifo());
        assert_eq!(reader.metadata().unwrap().mode() & 0o777, 0o600);
        let mut byte = [0];
        assert_eq!(reader.read(&mut byte).unwrap(), 0);
        assert_eq!(fs::metadata(&record.marker).unwrap().len(), 0);
        let fifo = record.plan.fifo.clone();
        drop(reader);
        drop(record);
        drop(directory);
        assert!(
            fifo.exists(),
            "unconfirmed external module cleanup must retain its FIFO"
        );
        let directory = RouteDirectory::open(root.path()).unwrap();
        let records = directory.records().unwrap();
        assert_eq!(records.len(), 1);
        directory.remove(&records[0]).unwrap();
        directory.remove(&records[0]).unwrap();
        assert!(!fifo.exists());
        assert!(directory.records().unwrap().is_empty());
        assert_eq!(
            fs::read(
                root.path()
                    .join("microphone-00000000000000000000000000000000.fifo")
            )
            .unwrap(),
            b"keep"
        );
    }
    #[test]
    fn recovery_retains_the_exact_surround_layout_and_rejects_duplicate_owners() {
        let root = root();
        let directory = RouteDirectory::open(root.path()).unwrap();
        for (layout, count) in [(InputLayout::Surround51, 6), (InputLayout::Surround71, 8)] {
            let (record, reader) = directory.create(layout).unwrap();
            drop(reader);
            let records = directory.records().unwrap();
            assert_eq!(records.len(), 1);
            let recovered = &records[0];
            assert_eq!(recovered.plan.layout, layout);
            assert_eq!(recovered.plan.arguments, record.plan.arguments);
            let arguments = recovered.plan.arguments.join(" ");
            let exact = format!("8\tmodule-pipe-sink\t{arguments}\t\n");
            let other = exact.replace(&format!("channels={count}"), "channels=2");
            assert_eq!(
                recovered.plan.matching_modules(exact.as_bytes()).unwrap(),
                [8]
            );
            assert!(
                recovered
                    .plan
                    .matching_modules(other.as_bytes())
                    .unwrap()
                    .is_empty()
            );

            let foreign = recovered.plan.fifo.with_extension("owner");
            File::create_new(&foreign).unwrap();
            fs::set_permissions(&foreign, fs::Permissions::from_mode(0o600)).unwrap();
            assert!(directory.records().is_err());
            assert!(recovered.marker.exists());
            assert!(foreign.exists());
            assert!(recovered.plan.fifo.exists());
            fs::remove_file(foreign).unwrap();
            directory.remove(recovered).unwrap();
        }
    }

    // Following an old marker/FIFO symlink would touch another file.
    #[test]
    fn recovery_refuses_replaced_marker_or_fifo_without_removing_either() {
        let root = root();
        let directory = RouteDirectory::open(root.path()).unwrap();
        let (record, reader) = directory.create(InputLayout::Stereo).unwrap();
        drop(reader);
        let foreign = root.path().join("foreign");
        fs::write(&foreign, b"keep").unwrap();
        fs::remove_file(&record.plan.fifo).unwrap();
        symlink(&foreign, &record.plan.fifo).unwrap();
        assert!(directory.records().is_err());
        assert!(directory.remove(&record).is_err());
        assert!(record.marker.exists());
        assert_eq!(fs::read(&foreign).unwrap(), b"keep");
        fs::remove_file(&record.plan.fifo).unwrap();
        fs::remove_file(&record.marker).unwrap();
        symlink(&foreign, &record.marker).unwrap();
        assert!(directory.records().is_err());
        assert!(directory.remove(&record).is_err());
        assert_eq!(fs::read(&foreign).unwrap(), b"keep");
    }
    // A marker may precede FIFO creation or outlive FIFO removal; both must retry.
    #[test]
    fn marker_only_crash_is_recoverable_but_nonempty_marker_is_not_trusted() {
        let root = root();
        let directory = RouteDirectory::open(root.path()).unwrap();
        let (record, reader) = directory.create(InputLayout::Stereo).unwrap();
        drop(reader);
        fs::remove_file(&record.plan.fifo).unwrap();
        let records = directory.records().unwrap();
        assert_eq!(records.len(), 1);
        fs::write(&record.marker, b"unexpected").unwrap();
        assert!(directory.records().is_err());
        assert!(directory.remove(&record).is_err());
        fs::write(&record.marker, b"").unwrap();
        directory.remove(&records[0]).unwrap();
        assert!(!record.marker.exists());
    }
}
