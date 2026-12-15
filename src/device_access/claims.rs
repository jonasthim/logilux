//! Boot-scoped ownership for HID++ commands whose replies may outlive a session.
use crate::{
    devices::HidConnection,
    error::{Error, Result},
};
use rustix::{
    fs::{self as fd_fs, OFlags},
    net::{
        self, AddressFamily, RecvAncillaryBuffer, RecvAncillaryMessage, RecvFlags, ReturnFlags,
        SendAncillaryBuffer, SendAncillaryMessage, SendFlags, SocketAddrUnix, SocketFlags,
        SocketType, sockopt,
    },
};
use std::{
    fs::{self, File, OpenOptions},
    io::{self, IoSlice, IoSliceMut, Read, Write},
    mem::MaybeUninit,
    os::{
        fd::{AsFd, FromRawFd, OwnedFd},
        unix::{
            fs::{FileTypeExt, MetadataExt, OpenOptionsExt},
            net::UnixStream,
        },
    },
    path::Path,
    time::Duration,
};

const SOCKET: &str = "/run/logilux-hidpp.sock";
const STATE: &str = "/run/logilux-hidpp-claims";
const NAMESPACE: uuid::Uuid = uuid::Uuid::from_u128(0x89ef4c113a2443789391c47cc2b19cd2);
const CLIENT_TIMEOUT: Duration = Duration::from_secs(2);
const WORKER_TIMEOUT: Duration = Duration::from_millis(250);
const GRANTED: u8 = 0;
const OTHER_ACCOUNT: u8 = 1;
const INVALID_ENDPOINT: u8 = 2;
const STORAGE_ERROR: u8 = 3;

fn connection_key(boot: &str, connection: &HidConnection) -> Result<uuid::Uuid> {
    let identity = serde_json::to_vec(&(boot, connection))?;
    Ok(uuid::Uuid::new_v5(&NAMESPACE, &identity))
}

pub(crate) fn acquire(endpoint: &Path, boot: &str, connection: &HidConnection) -> Result<()> {
    // The calling session opens the real device. Passing its descriptor proves
    // kernel-granted access without elevating the caller or the claim service.
    let device = OpenOptions::new()
        .read(true)
        .write(true)
        .custom_flags(libc::O_NONBLOCK | libc::O_NOFOLLOW)
        .open(endpoint)?;
    if !device.metadata()?.file_type().is_char_device() {
        return Err(invalid_endpoint());
    }
    let unavailable = |error: io::Error| {
        Error::Unavailable(format!(
            "HID++ ownership service unavailable. Open Settings in Logilux and use Set up device access or Repair device access, then retry. {error}"
        ))
    };
    let metadata = fs::symlink_metadata(SOCKET).map_err(unavailable)?;
    if !metadata.file_type().is_socket() || metadata.uid() != 0 {
        return Err(unavailable(io::Error::other("Untrusted socket")));
    }

    let key = connection_key(boot, connection)?;
    match request(key.as_bytes(), &device).map_err(unavailable)? {
        GRANTED => Ok(()),
        OTHER_ACCOUNT => Err(Error::Unavailable(
            "Another Linux account owns the HID++ command reservation for this connection. Reconnect the receiver or directly connected device before changing software control.".into(),
        )),
        INVALID_ENDPOINT => Err(invalid_endpoint()),
        _ => Err(unavailable(io::Error::other("Could not verify the ownership record"))),
    }
}

fn invalid_endpoint() -> Error {
    Error::Unavailable("The HID interface changed. Reconnect the device and retry.".into())
}

fn request(key: &[u8; 16], device: &File) -> io::Result<u8> {
    let socket = net::socket_with(
        AddressFamily::UNIX,
        SocketType::SEQPACKET,
        SocketFlags::CLOEXEC | SocketFlags::NONBLOCK,
        None,
    )?;
    // A full Unix socket backlog fails immediately instead of blocking the user service.
    net::connect(&socket, &SocketAddrUnix::new(SOCKET)?)?;
    let mut socket = UnixStream::from(socket);
    socket.set_nonblocking(false)?;
    socket.set_read_timeout(Some(CLIENT_TIMEOUT))?;
    socket.set_write_timeout(Some(CLIENT_TIMEOUT))?;
    send_request(&socket, key, &[device.as_fd()])?;
    let mut reply = [0; 2];
    if socket.read(&mut reply)? != 1 {
        return Err(io::Error::other("Invalid HID++ ownership response"));
    }
    Ok(reply[0])
}

fn send_request(
    socket: impl AsFd,
    key: &[u8],
    devices: &[std::os::fd::BorrowedFd<'_>],
) -> io::Result<()> {
    let mut space = [MaybeUninit::uninit(); rustix::cmsg_space!(ScmRights(2))];
    let mut ancillary = SendAncillaryBuffer::new(&mut space);
    if !devices.is_empty() && !ancillary.push(SendAncillaryMessage::ScmRights(devices)) {
        return Err(io::Error::other(
            "Could not attach the HID device descriptor",
        ));
    }
    let written = net::sendmsg(
        socket,
        &[IoSlice::new(key)],
        &mut ancillary,
        SendFlags::NOSIGNAL,
    )?;
    if written != key.len() {
        return Err(io::Error::other("Incomplete HID++ ownership request"));
    }
    Ok(())
}

fn receive_request(socket: impl AsFd) -> io::Result<(uuid::Uuid, File)> {
    let mut key = [0; 16];
    let mut space = [MaybeUninit::uninit(); rustix::cmsg_space!(ScmRights(1))];
    let mut ancillary = RecvAncillaryBuffer::new(&mut space);
    let received = net::recvmsg(
        socket,
        &mut [IoSliceMut::new(&mut key)],
        &mut ancillary,
        RecvFlags::CMSG_CLOEXEC,
    )?;
    if received.bytes != key.len()
        || received
            .flags
            .intersects(ReturnFlags::TRUNC | ReturnFlags::CTRUNC)
    {
        return Err(io::Error::other("Invalid HID++ ownership request"));
    }
    let mut messages = ancillary.drain();
    if let Some(RecvAncillaryMessage::ScmRights(mut descriptors)) = messages.next()
        && let Some(device) = descriptors.next()
        && descriptors.next().is_none()
        && messages.next().is_none()
    {
        return Ok((uuid::Uuid::from_bytes(key), File::from(device)));
    }
    Err(io::Error::other(
        "A single HID device descriptor is required",
    ))
}

fn current_connection(device: &File) -> Option<HidConnection> {
    if fd_fs::fcntl_getfl(device).ok()? & OFlags::ACCMODE != OFlags::RDWR {
        return None;
    }
    let observed = device.metadata().ok()?;
    if !observed.file_type().is_char_device() {
        return None;
    }
    let sys = Path::new("/sys");
    let rdev = observed.rdev();
    let number = format!("{}:{}", fd_fs::major(rdev), fd_fs::minor(rdev));
    let entry = fs::canonicalize(sys.join("dev/char").join(number)).ok()?;
    let name = entry.file_name()?.to_str()?;
    let suffix = name.strip_prefix("hidraw")?;
    if suffix.is_empty() || !suffix.bytes().all(|n| n.is_ascii_digit()) {
        return None;
    }
    let class = sys.join("class/hidraw").join(name);
    if fs::canonicalize(&class).ok()? != entry {
        return None;
    }
    let node = Path::new("/dev").join(name);
    let same_node = || {
        fs::symlink_metadata(&node).is_ok_and(|current| {
            (observed.dev(), observed.ino(), rdev) == (current.dev(), current.ino(), current.rdev())
        })
    };
    if !same_node() {
        return None;
    }
    let connection = HidConnection::read(sys, &class.join("device"))?;
    same_node().then_some(connection)
}

fn record_owner(state: &Path, key: uuid::Uuid, uid: u32) -> io::Result<bool> {
    let path = state.join(key.simple().to_string());
    let owner = uid.to_ne_bytes();
    if !path.try_exists()? {
        let mut entry = tempfile::NamedTempFile::new_in(state)?;
        entry.write_all(&owner)?;
        match entry.persist_noclobber(&path) {
            Ok(_) => return Ok(true),
            Err(error) if error.error.kind() == io::ErrorKind::AlreadyExists => {}
            Err(error) => return Err(error.error),
        }
    }
    let mut existing = Vec::new();
    File::open(path)?.take(5).read_to_end(&mut existing)?;
    if existing.len() != owner.len() {
        return Err(io::Error::other("Invalid HID++ ownership record"));
    }
    Ok(existing == owner)
}

fn respond(socket: OwnedFd, boot: &str, state: &Path) -> io::Result<()> {
    let uid = sockopt::socket_peercred(&socket)?.uid.as_raw();
    let socket = UnixStream::from(socket);
    socket.set_read_timeout(Some(WORKER_TIMEOUT))?;
    socket.set_write_timeout(Some(WORKER_TIMEOUT))?;
    let response = match receive_request(&socket) {
        Ok((key, device))
            if current_connection(&device)
                .and_then(|connection| connection_key(boot, &connection).ok())
                == Some(key) =>
        {
            match record_owner(state, key, uid) {
                Ok(true) => GRANTED,
                Ok(false) => OTHER_ACCOUNT,
                Err(_) => STORAGE_ERROR,
            }
        }
        _ => INVALID_ENDPOINT,
    };
    net::send(&socket, &[response], SendFlags::NOSIGNAL)?;
    Ok(())
}

pub(super) fn listen() -> Result<()> {
    let state = Path::new(STATE);
    let uid = unsafe { libc::geteuid() };
    let metadata = fs::metadata(state)?;
    if uid == 0 || !metadata.is_dir() || metadata.uid() != uid || metadata.mode() & 0o077 != 0 {
        return Err(Error::Unavailable("The HID++ ownership service needs a private runtime directory and an unprivileged user".into()));
    }
    if std::env::var("LISTEN_PID")
        .ok()
        .and_then(|pid| pid.parse().ok())
        != Some(std::process::id())
        || std::env::var("LISTEN_FDS").as_deref() != Ok("1")
        || unsafe { libc::fcntl(3, libc::F_GETFD) } < 0
    {
        return Err(Error::Unavailable(
            "The HID++ ownership service requires its systemd socket".into(),
        ));
    }
    // Socket activation assigns the sole inherited listening descriptor to fd 3.
    let listener = unsafe { OwnedFd::from_raw_fd(3) };
    let address = SocketAddrUnix::try_from(net::getsockname(&listener).map_err(io::Error::from)?)
        .map_err(io::Error::from)?;
    if address
        .path()
        .is_none_or(|path| path.to_bytes() != SOCKET.as_bytes())
        || sockopt::socket_type(&listener).map_err(io::Error::from)? != SocketType::SEQPACKET
        || !sockopt::socket_acceptconn(&listener).map_err(io::Error::from)?
    {
        return Err(Error::Unavailable(
            "Unexpected HID++ ownership service socket".into(),
        ));
    }
    let boot = crate::service::boot_id()?;
    loop {
        match net::accept_with(&listener, SocketFlags::CLOEXEC) {
            Ok(socket) => {
                let _ = respond(socket, &boot, state);
            }
            Err(rustix::io::Errno::INTR | rustix::io::Errno::CONNABORTED) => {}
            Err(error) => return Err(io::Error::from(error).into()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_full_packet_with_one_descriptor_is_accepted() {
        let (sender, receiver) = net::socketpair(
            AddressFamily::UNIX,
            SocketType::SEQPACKET,
            SocketFlags::CLOEXEC,
            None,
        )
        .unwrap();
        let file = tempfile::tempfile().unwrap();
        let descriptor = file.as_fd();
        send_request(&sender, &[0; 16], &[descriptor]).unwrap();
        let (key, received) = receive_request(&receiver).unwrap();
        assert_eq!(key, uuid::Uuid::nil());
        assert_eq!(
            received.metadata().unwrap().ino(),
            file.metadata().unwrap().ino()
        );
        assert!(current_connection(&received).is_none());
        for (size, descriptors) in [
            (16, vec![]),
            (16, vec![descriptor, descriptor]),
            (15, vec![descriptor]),
            (17, vec![descriptor]),
        ] {
            send_request(&sender, &vec![0; size], &descriptors).unwrap();
            assert!(receive_request(&receiver).is_err());
        }
    }

    #[test]
    fn a_claim_survives_independent_requests_and_is_scoped_to_its_connection() {
        let state = tempfile::tempdir().unwrap();
        let original = uuid::Uuid::new_v4();
        let replacement = uuid::Uuid::new_v4();
        assert!(record_owner(state.path(), original, 1000).unwrap());
        assert!(!record_owner(state.path(), original, 1001).unwrap());
        assert!(record_owner(state.path(), original, 1000).unwrap());
        assert!(record_owner(state.path(), replacement, 1001).unwrap());
    }
}
