use crate::error::{Error, Result};
use std::{
    fs::{File, OpenOptions, TryLockError},
    io::{self, Read, Write},
    os::{fd::AsRawFd, unix::fs::OpenOptionsExt},
    path::Path,
    time::{Duration, Instant},
};
pub trait Transport {
    fn send(&mut self, report: &[u8]) -> Result<()>;
    fn receive(&mut self, timeout: Duration) -> Result<Vec<u8>>;
    fn release_command_lock(&mut self) -> Result<()> {
        Ok(())
    }
}
pub struct Hidraw {
    file: File,
}
impl Hidraw {
    pub fn open(path: &Path) -> Result<Self> {
        Ok(Self {
            file: OpenOptions::new()
                .read(true)
                .write(true)
                .custom_flags(libc::O_NONBLOCK | libc::O_CLOEXEC)
                .open(path)?,
        })
    }

    pub(super) fn open_command(path: &Path, deadline: Instant, wait: bool) -> Result<Self> {
        let handle = Self::open(path)?;
        loop {
            let remaining = deadline.saturating_duration_since(Instant::now());
            if remaining.is_zero() {
                return Err(Error::Timeout);
            }
            match handle.file.try_lock() {
                Ok(()) => return Ok(handle),
                Err(TryLockError::WouldBlock) if !wait => return Err(Error::HidBusy),
                Err(TryLockError::WouldBlock) => {
                    std::thread::sleep(remaining.min(Duration::from_millis(5)));
                }
                Err(TryLockError::Error(error)) => return Err(error.into()),
            }
        }
    }
    /// Discard input queued before the caller acquired the command lock.
    pub(super) fn discard_pending_reports(&mut self, deadline: Instant) -> Result<()> {
        let mut buffer = [0; 512];
        for _ in 0..256 {
            if Instant::now() >= deadline {
                return Err(Error::Timeout);
            }
            match self.file.read(&mut buffer) {
                Ok(0) => return Err(Error::Unavailable("HID device closed".into())),
                Ok(_) => {}
                Err(error) if error.kind() == io::ErrorKind::WouldBlock => return Ok(()),
                Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
                Err(error) => return Err(error.into()),
            }
        }
        Err(Error::Timeout)
    }
}
impl Transport for Hidraw {
    fn release_command_lock(&mut self) -> Result<()> {
        self.file.unlock()?;
        Ok(())
    }

    fn send(&mut self, report: &[u8]) -> Result<()> {
        let written = self.file.write(report)?;
        if written != report.len() {
            return Err(Error::Protocol("Incomplete HID write".into()));
        }
        Ok(())
    }
    fn receive(&mut self, timeout: Duration) -> Result<Vec<u8>> {
        let deadline = Instant::now() + timeout;
        loop {
            let remaining = deadline.saturating_duration_since(Instant::now());
            if remaining.is_zero() {
                return Err(Error::Timeout);
            }
            let mut fd = libc::pollfd {
                fd: self.file.as_raw_fd(),
                events: libc::POLLIN,
                revents: 0,
            };
            // SAFETY: fd refers to a live File and poll receives one valid pollfd.
            let status = unsafe {
                libc::poll(
                    &mut fd,
                    1,
                    remaining.as_millis().clamp(1, i32::MAX as u128) as i32,
                )
            };
            if status < 0 {
                let e = std::io::Error::last_os_error();
                if e.kind() == std::io::ErrorKind::Interrupted {
                    continue;
                }
                return Err(e.into());
            }
            if status == 0 {
                return Err(Error::Timeout);
            }
            if fd.revents & (libc::POLLERR | libc::POLLHUP | libc::POLLNVAL) != 0 {
                return Err(Error::Unavailable("HID device disconnected".into()));
            }
            let mut buffer = [0; 512];
            match self.file.read(&mut buffer) {
                Ok(0) => return Err(Error::Unavailable("HID device closed".into())),
                Ok(n) => return Ok(buffer[..n].to_vec()),
                Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => continue,
                Err(e) => return Err(e.into()),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn discards_buffered_input_before_a_new_command() {
        use std::{os::fd::OwnedFd, os::unix::net::UnixDatagram};

        let (reader, receiver) = UnixDatagram::pair().unwrap();
        reader.set_nonblocking(true).unwrap();
        let mut hid = Hidraw {
            file: File::from(OwnedFd::from(reader)),
        };
        let stale_count = [0x10, 0xff, 0x81, 0x02, 0, 0, 0];
        let fresh_count = [0x10, 0xff, 0x81, 0x02, 0, 2, 0];
        receiver.send(&stale_count).unwrap();
        receiver.send(&stale_count).unwrap();

        assert!(matches!(
            hid.discard_pending_reports(Instant::now()),
            Err(Error::Timeout)
        ));
        hid.discard_pending_reports(Instant::now() + Duration::from_secs(1))
            .unwrap();
        receiver.send(&fresh_count).unwrap();
        assert_eq!(hid.receive(Duration::from_secs(1)).unwrap(), fresh_count);
    }

    #[test]
    fn command_sessions_serialize_and_passive_receivers_release_the_lock() {
        let file = tempfile::NamedTempFile::new().unwrap();
        let other = tempfile::NamedTempFile::new().unwrap();
        let deadline = || Instant::now() + Duration::from_secs(1);

        let mut reader = Hidraw::open_command(file.path(), deadline(), true).unwrap();
        let _unrelated = Hidraw::open_command(other.path(), deadline(), true).unwrap();
        assert!(matches!(
            Hidraw::open_command(file.path(), deadline(), false),
            Err(Error::HidBusy)
        ));
        assert!(matches!(
            Hidraw::open_command(
                file.path(),
                Instant::now() + Duration::from_millis(20),
                true
            ),
            Err(Error::Timeout)
        ));

        reader.release_command_lock().unwrap();
        let writer = Hidraw::open_command(file.path(), deadline(), true).unwrap();
        drop(reader);
        assert!(matches!(
            Hidraw::open_command(
                file.path(),
                Instant::now() + Duration::from_millis(20),
                true
            ),
            Err(Error::Timeout)
        ));

        drop(writer);
        Hidraw::open_command(file.path(), deadline(), true).unwrap();
    }
}
