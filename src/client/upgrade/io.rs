//! Bounded, same-user management sockets and state-file ownership.
use crate::error::{Error, Result};
use rustix::{
    io::Errno,
    net::{self, AddressFamily, SocketAddrUnix, SocketFlags, SocketType},
};
use std::{
    fs::{self, File, Metadata, OpenOptions},
    io,
    os::{
        fd::AsRawFd,
        unix::{
            ffi::OsStrExt,
            fs::{DirBuilderExt, FileTypeExt, MetadataExt, OpenOptionsExt, PermissionsExt},
            net::{SocketAddr, UnixStream},
        },
    },
    path::{Path, PathBuf},
    sync::atomic::{AtomicBool, Ordering},
    time::{Duration, Instant},
};
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Peer {
    pub pid: i32,
    pub uid: u32,
    pub device: u64,
    pub inode: u64,
}
pub(super) fn executable_unlinked(proc_exe: &Path) -> bool {
    // procfs can still stat an executing file after its last link is removed.
    // A restricted or unavailable /proc does not establish that it was removed.
    fs::metadata(proc_exe).is_ok_and(|metadata| metadata.nlink() == 0)
}
pub fn validate_state(state: &Path) -> Result<()> {
    match fs::symlink_metadata(state) {
        Ok(m)
            if m.is_dir()
                && !m.file_type().is_symlink()
                && m.uid() == unsafe { libc::geteuid() }
                && m.permissions().mode() & 0o077 == 0 =>
        {
            Ok(())
        }
        Ok(_) => Err(Error::Unavailable(
            "State directory must be private and owned by this user (mode 0700)".into(),
        )),
        Err(e) if e.kind() == io::ErrorKind::NotFound => {
            fs::DirBuilder::new()
                .recursive(true)
                .mode(0o700)
                .create(state)?;
            Ok(())
        }
        Err(e) => Err(e.into()),
    }
}
pub fn owned_socket(path: &Path) -> Result<Metadata> {
    check_owned_socket(fs::symlink_metadata(path)?)
}

fn pin_socket_path(path: &Path) -> io::Result<File> {
    // Keep an unlinked socket's inode alive until the path comparison completes.
    // O_PATH only takes a filesystem reference. It does not open a connection.
    OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_PATH | libc::O_NOFOLLOW | libc::O_CLOEXEC)
        .open(path)
}

pub(super) fn pin_owned_socket(path: &Path) -> Result<(File, Metadata)> {
    let pin = pin_socket_path(path)?;
    let metadata = check_owned_socket(pin.metadata()?)?;
    Ok((pin, metadata))
}

fn descriptor_path(file: &File) -> PathBuf {
    PathBuf::from(format!("/proc/self/fd/{}", file.as_raw_fd()))
}

/// Pin the parent when the full pathname exceeds Linux's socket address limit.
pub(crate) fn service_socket_address(path: &Path) -> Result<(SocketAddr, Option<File>)> {
    match SocketAddr::from_pathname(path) {
        Ok(address) => Ok((address, None)),
        Err(error)
            if error.kind() == io::ErrorKind::InvalidInput
                && !path.as_os_str().as_bytes().contains(&0) =>
        {
            let (Some(parent), Some(name)) = (path.parent(), path.file_name()) else {
                return Err(error.into());
            };
            let directory = OpenOptions::new()
                .read(true)
                .custom_flags(libc::O_PATH | libc::O_DIRECTORY | libc::O_NOFOLLOW | libc::O_CLOEXEC)
                .open(parent)?;
            let address = SocketAddr::from_pathname(descriptor_path(&directory).join(name))?;
            Ok((address, Some(directory)))
        }
        Err(error) => Err(error.into()),
    }
}

fn pinned_socket_address(path: &Path, pin: &File) -> io::Result<(SocketAddrUnix, bool)> {
    match SocketAddrUnix::new(path) {
        Ok(address) => Ok((address, false)),
        Err(Errno::NAMETOOLONG) => Ok((SocketAddrUnix::new(descriptor_path(pin))?, true)),
        Err(error) => Err(error.into()),
    }
}

fn connect_once(address: &SocketAddrUnix) -> rustix::io::Result<UnixStream> {
    let fd = net::socket_with(
        AddressFamily::UNIX,
        SocketType::STREAM,
        SocketFlags::NONBLOCK | SocketFlags::CLOEXEC,
        None,
    )?;
    net::connect(&fd, address)?;
    Ok(fd.into())
}

fn connect_failure(path: &Path, aliased: bool, error: io::Error) -> Error {
    if aliased && error.kind() == io::ErrorKind::NotFound {
        match fs::symlink_metadata(path) {
            Ok(_) => {
                return Error::Unavailable(
                    "Cannot resolve the existing service socket through /proc/self/fd".into(),
                );
            }
            Err(path_error) => return path_error.into(),
        }
    }
    error.into()
}

/// Called under the instance lock, before opening the database or starting helpers.
pub(crate) fn remove_stale_service_socket(path: &Path) -> Result<()> {
    let pin = match pin_socket_path(path) {
        Ok(pin) => pin,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(()),
        Err(error) => return Err(error.into()),
    };
    let before = pin.metadata()?;
    // An older daemon can leave a socket behind before setting its final mode.
    if !before.file_type().is_socket() || before.uid() != unsafe { libc::geteuid() } {
        return Err(Error::Unavailable(
            "Service socket path is occupied by another file".into(),
        ));
    }
    let (address, aliased) = pinned_socket_address(path, &pin)?;
    match connect_once(&address) {
        Ok(_) | Err(Errno::AGAIN | Errno::INPROGRESS | Errno::ALREADY) => {
            return Err(Error::Unavailable(
                "An existing service is using this socket".into(),
            ));
        }
        Err(Errno::CONNREFUSED) => {}
        Err(error) => return Err(connect_failure(path, aliased, error.into())),
    }
    let after = fs::symlink_metadata(path)?;
    if (before.dev(), before.ino()) != (after.dev(), after.ino()) {
        return Err(Error::Unavailable(
            "Service socket changed while checking whether it was in use".into(),
        ));
    }
    fs::remove_file(path)?;
    Ok(())
}

fn check_owned_socket(m: Metadata) -> Result<Metadata> {
    if !m.file_type().is_socket()
        || m.uid() != unsafe { libc::geteuid() }
        || m.permissions().mode() & 0o077 != 0
    {
        return Err(Error::Unavailable(
            "Service socket must be private and owned by this user".into(),
        ));
    }
    Ok(m)
}
pub fn private_lock(path: &Path) -> Result<File> {
    let file = OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .mode(0o600)
        .custom_flags(libc::O_NOFOLLOW | libc::O_CLOEXEC)
        .open(path)?;
    let m = file.metadata()?;
    if !m.is_file() || m.uid() != unsafe { libc::geteuid() } || m.permissions().mode() & 0o077 != 0
    {
        return Err(Error::Unavailable(
            "Service lock must be private and owned by this user".into(),
        ));
    }
    Ok(file)
}
pub fn try_lock(file: &File) -> Result<bool> {
    // SAFETY: file remains owned and open throughout flock.
    if unsafe { libc::flock(file.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) } == 0 {
        return Ok(true);
    }
    let error = io::Error::last_os_error();
    if error.kind() == io::ErrorKind::WouldBlock {
        Ok(false)
    } else {
        Err(error.into())
    }
}
pub fn lock_until(file: &File, deadline: Instant) -> Result<()> {
    while !try_lock(file)? {
        pause(deadline)?;
    }
    Ok(())
}
pub fn pause(deadline: Instant) -> Result<()> {
    if Instant::now() >= deadline {
        return Err(Error::Timeout);
    }
    std::thread::sleep(
        Duration::from_millis(10).min(deadline.saturating_duration_since(Instant::now())),
    );
    Ok(())
}
pub fn remaining(deadline: Instant) -> Result<Duration> {
    let left = deadline.saturating_duration_since(Instant::now());
    if left.is_zero() {
        Err(Error::Timeout)
    } else {
        Ok(left)
    }
}
pub fn connect(path: &Path, deadline: Instant) -> Result<(UnixStream, Peer)> {
    connect_inner(path, deadline, None)
}
pub(crate) fn connect_cancellable(
    path: &Path,
    deadline: Instant,
    cancel: &AtomicBool,
) -> Result<(UnixStream, Peer)> {
    connect_inner(path, deadline, Some(cancel))
}
fn connect_inner(
    path: &Path,
    deadline: Instant,
    cancel: Option<&AtomicBool>,
) -> Result<(UnixStream, Peer)> {
    let check = || -> Result<()> {
        if cancel.is_some_and(|flag| flag.load(Ordering::Acquire)) {
            return Err(io::Error::new(
                io::ErrorKind::ConnectionAborted,
                "Camera preview cancelled",
            )
            .into());
        }
        Ok(())
    };
    check()?;
    let (pin, before) = pin_owned_socket(path)?;
    let (address, aliased) = pinned_socket_address(path, &pin)?;
    let stream = loop {
        check()?;
        remaining(deadline)?;
        match connect_once(&address) {
            Ok(stream) => break stream,
            // A full Linux Unix socket queue returns EAGAIN. Keep the deadline
            // and cancellation checks around retries.
            Err(Errno::AGAIN | Errno::INTR) => pause(deadline)?,
            Err(error) => return Err(connect_failure(path, aliased, error.into())),
        }
    };
    check()?;
    stream.set_nonblocking(false)?;
    stream.set_read_timeout(Some(remaining(deadline)?))?;
    stream.set_write_timeout(Some(remaining(deadline)?))?;
    let mut credentials: libc::ucred = unsafe { std::mem::zeroed() };
    let mut size = std::mem::size_of::<libc::ucred>() as libc::socklen_t;
    // SAFETY: credentials and size use the Linux SO_PEERCRED ABI and live storage.
    if unsafe {
        libc::getsockopt(
            stream.as_raw_fd(),
            libc::SOL_SOCKET,
            libc::SO_PEERCRED,
            (&mut credentials as *mut libc::ucred).cast(),
            &mut size,
        )
    } != 0
    {
        return Err(io::Error::last_os_error().into());
    }
    let after = owned_socket(path)?;
    if size as usize != std::mem::size_of::<libc::ucred>()
        || credentials.uid != unsafe { libc::geteuid() }
        || (before.dev(), before.ino()) != (after.dev(), after.ino())
    {
        return Err(Error::Unavailable(
            "Service peer changed or belongs to another user".into(),
        ));
    }
    Ok((
        stream,
        Peer {
            pid: credentials.pid,
            uid: credentials.uid,
            device: after.dev(),
            inode: after.ino(),
        },
    ))
}
pub fn absent(error: &Error) -> bool {
    matches!(error, Error::Io(e) if matches!(e.kind(),io::ErrorKind::NotFound | io::ErrorKind::ConnectionRefused))
}
pub fn same_socket(path: &Path, peer: &Peer) -> bool {
    owned_socket(path).is_ok_and(|m| (m.dev(), m.ino()) == (peer.device, peer.inode))
}
pub fn rename_no_replace(from: &Path, to: &Path) -> Result<()> {
    let from = std::ffi::CString::new(from.as_os_str().as_bytes())
        .map_err(|_| Error::Protocol("Invalid socket path".into()))?;
    let to = std::ffi::CString::new(to.as_os_str().as_bytes())
        .map_err(|_| Error::Protocol("Invalid socket path".into()))?;
    // SAFETY: both C strings outlive renameat2; RENAME_NOREPLACE prevents overwriting
    // a socket created by another process during rollback or recovery.
    if unsafe {
        libc::renameat2(
            libc::AT_FDCWD,
            from.as_ptr(),
            libc::AT_FDCWD,
            to.as_ptr(),
            libc::RENAME_NOREPLACE,
        )
    } != 0
    {
        return Err(io::Error::last_os_error().into());
    }
    Ok(())
}

/// Every successful short write consumes the same transaction deadline.
pub fn write_until(stream: &mut UnixStream, mut bytes: &[u8], deadline: Instant) -> Result<()> {
    use std::io::Write;
    while !bytes.is_empty() {
        stream.set_write_timeout(Some(remaining(deadline)?))?;
        match stream.write(bytes) {
            Ok(0) => return Err(io::Error::from(io::ErrorKind::WriteZero).into()),
            Ok(count) => bytes = &bytes[count..],
            Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
            Err(error) => return Err(error.into()),
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::net::UnixListener;

    #[test]
    fn alias_lookup_failure_reports_service_absence_only_if_the_path_is_gone() {
        let state = tempfile::tempdir().unwrap();
        let path = state.path().join("service.sock");
        let listener = UnixListener::bind(&path).unwrap();

        let error = connect_failure(&path, true, io::ErrorKind::NotFound.into());
        assert!(!absent(&error));
        assert!(error.to_string().contains("/proc/self/fd"));

        drop(listener);
        fs::remove_file(&path).unwrap();
        let error = connect_failure(&path, true, io::ErrorKind::NotFound.into());
        assert!(absent(&error));
    }
}
