//! Overall packet deadlines and cancellation for owned preview channels.
use crate::error::{Error, Result};
use std::{
    io::{self, Read, Write},
    os::fd::AsRawFd,
    sync::atomic::{AtomicBool, Ordering},
    time::{Duration, Instant},
};
const POLL: Duration = Duration::from_millis(25);

pub(crate) fn nonblocking(file: &impl AsRawFd) -> Result<()> {
    // SAFETY: fcntl reads/updates flags of our owned, valid descriptor.
    let flags = unsafe { libc::fcntl(file.as_raw_fd(), libc::F_GETFL) };
    if flags < 0
        || unsafe { libc::fcntl(file.as_raw_fd(), libc::F_SETFL, flags | libc::O_NONBLOCK) } < 0
    {
        return Err(io::Error::last_os_error().into());
    }
    Ok(())
}

pub(crate) struct DeadlineIo<'a, T: AsRawFd> {
    file: &'a mut T,
    cancel: &'a AtomicBool,
    deadline: Option<Instant>,
    pub(crate) transferred: usize,
}
impl<'a, T: AsRawFd> DeadlineIo<'a, T> {
    pub(crate) fn new(file: &'a mut T, cancel: &'a AtomicBool, deadline: Option<Instant>) -> Self {
        Self {
            file,
            cancel,
            deadline,
            transferred: 0,
        }
    }
    fn ready(&self, events: i16) -> io::Result<()> {
        loop {
            if self.cancel.load(Ordering::Acquire) {
                // read_exact/write_all retry Interrupted, so use a terminal error.
                return Err(io::Error::new(
                    io::ErrorKind::ConnectionAborted,
                    "Camera preview cancelled",
                ));
            }
            let timeout = match self.deadline {
                Some(deadline) => deadline
                    .checked_duration_since(Instant::now())
                    .filter(|left| !left.is_zero())
                    .ok_or_else(|| {
                        io::Error::new(
                            io::ErrorKind::TimedOut,
                            "Camera preview IO deadline expired",
                        )
                    })?
                    .min(POLL),
                None => POLL,
            };
            let mut fd = libc::pollfd {
                fd: self.file.as_raw_fd(),
                events,
                revents: 0,
            };
            // SAFETY: poll receives one initialized descriptor and a bounded timeout.
            let rc = unsafe { libc::poll(&mut fd, 1, timeout.as_millis().clamp(1, 25) as i32) };
            if rc < 0 {
                let error = io::Error::last_os_error();
                if error.kind() == io::ErrorKind::Interrupted {
                    continue;
                }
                return Err(error);
            }
            if rc > 0 {
                if fd.revents & libc::POLLNVAL != 0 {
                    return Err(io::Error::from_raw_os_error(libc::EBADF));
                }
                // Read buffered bytes/EOF on HUP; write itself reports a broken peer.
                return Ok(());
            }
        }
    }
}
impl<T: AsRawFd + Read> Read for DeadlineIo<'_, T> {
    fn read(&mut self, data: &mut [u8]) -> io::Result<usize> {
        if data.is_empty() {
            return Ok(0);
        }
        loop {
            self.ready(libc::POLLIN)?;
            match self.file.read(data) {
                Ok(n) => {
                    self.transferred += n;
                    return Ok(n);
                }
                Err(e)
                    if matches!(
                        e.kind(),
                        io::ErrorKind::Interrupted | io::ErrorKind::WouldBlock
                    ) => {}
                Err(e) => return Err(e),
            }
        }
    }
}
impl<T: AsRawFd + Write> Write for DeadlineIo<'_, T> {
    fn write(&mut self, data: &[u8]) -> io::Result<usize> {
        if data.is_empty() {
            return Ok(0);
        }
        loop {
            self.ready(libc::POLLOUT)?;
            match self.file.write(data) {
                Ok(n) => {
                    self.transferred += n;
                    return Ok(n);
                }
                Err(e)
                    if matches!(
                        e.kind(),
                        io::ErrorKind::Interrupted | io::ErrorKind::WouldBlock
                    ) => {}
                Err(e) => return Err(e),
            }
        }
    }
    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

pub(crate) fn clean_eof(error: &Error, count: usize) -> bool {
    count == 0 && matches!(error, Error::Io(e) if e.kind() == io::ErrorKind::UnexpectedEof)
}
