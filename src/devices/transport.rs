use crate::error::{Error, Result};
use std::{
    fs::{File, OpenOptions},
    io::{Read, Write},
    os::{fd::AsRawFd, unix::fs::OpenOptionsExt},
    path::Path,
    time::{Duration, Instant},
};
pub trait Transport {
    fn send(&mut self, report: &[u8]) -> Result<()>;
    fn receive(&mut self, timeout: Duration) -> Result<Vec<u8>>;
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
}
impl Transport for Hidraw {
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
