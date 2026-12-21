//! Internal, unprivileged capture child. Never call this in a desktop/service process.
//! The parent must keep its spawning thread alive and own termination/reaping;
//! a driver ioctl can block despite the cooperative deadlines implemented here.
use super::{
    capture::{CaptureEngine, StreamIo, preview_start_error},
    frame::{self, Direction, PreviewPacket},
    native::NativeStreamIo,
    transport::{DeadlineIo, clean_eof, nonblocking},
};
use crate::error::{Error, Result};
use std::{
    fs::File,
    io::{self, Read, Write},
    os::fd::{AsRawFd, FromRawFd},
    path::Path,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};
use uuid::Uuid;

const STARTUP: Duration = Duration::from_secs(5);
const LIVE_FRAME: Duration = Duration::from_secs(3);
const WRITE: Duration = Duration::from_millis(200);

pub fn run(
    device_id: &str,
    session: Uuid,
    connection: Option<&str>,
    resolution: Option<super::native::PreviewResolution>,
) -> Result<()> {
    let control = duplicate(0)?;
    let output = duplicate(1)?;
    run_with_factory(
        || {
            let device = crate::devices::discover(Path::new("/sys"))
                .into_iter()
                .find(|d| d.id == device_id && d.kind == "CAMERA")
                .ok_or_else(|| {
                    Error::Unavailable("Selected camera is no longer connected".into())
                })?;
            let connection = connection.ok_or_else(|| {
                Error::Unavailable(
                    "Camera connection could not be verified. Refresh devices and retry preview."
                        .into(),
                )
            })?;
            NativeStreamIo::open(&device, connection)?.with_resolution(resolution)
        },
        session,
        control,
        output,
    )
}

pub(crate) fn duplicate(fd: i32) -> Result<File> {
    // SAFETY: fcntl duplicates an existing descriptor; ownership of the new FD
    // transfers once, only after checking the result.
    let fd = unsafe { libc::fcntl(fd, libc::F_DUPFD_CLOEXEC, 3) };
    if fd < 0 {
        return Err(io::Error::last_os_error().into());
    }
    Ok(unsafe { File::from_raw_fd(fd) })
}

pub(crate) fn harden() -> Result<()> {
    // SAFETY: these calls operate only on this dedicated child, before capture.
    let parent = unsafe { libc::getppid() };
    if parent <= 1
        || unsafe { libc::prctl(libc::PR_SET_PDEATHSIG, libc::SIGKILL) } < 0
        || unsafe { libc::getppid() } != parent
    {
        return Err(Error::Unavailable("Camera preview owner is absent".into()));
    }
    // RLIMIT_CORE alone does not prevent dumps piped to a crash collector.
    if unsafe { libc::prctl(libc::PR_SET_DUMPABLE, 0) } < 0 {
        return Err(io::Error::last_os_error().into());
    }
    for (resource, maximum) in [(libc::RLIMIT_AS, 512 * 1024 * 1024), (libc::RLIMIT_CORE, 0)] {
        let mut limit = libc::rlimit {
            rlim_cur: 0,
            rlim_max: 0,
        };
        if unsafe { libc::getrlimit(resource, &mut limit) } < 0 {
            return Err(io::Error::last_os_error().into());
        }
        limit.rlim_cur = limit.rlim_cur.min(maximum);
        limit.rlim_max = limit.rlim_max.min(maximum);
        if unsafe { libc::setrlimit(resource, &limit) } < 0 {
            return Err(io::Error::last_os_error().into());
        }
    }
    Ok(())
}

pub(crate) struct Control {
    cancel: Arc<AtomicBool>,
    thread: Option<JoinHandle<Result<()>>>,
}
impl Control {
    pub(crate) fn start<T: Read + AsRawFd + Send + 'static>(
        mut input: T,
        session: Uuid,
        cancel: Arc<AtomicBool>,
    ) -> Result<Self> {
        let flag = cancel.clone();
        let thread = thread::Builder::new()
            .name("camera-preview-control".into())
            .spawn(move || {
                let mut reader = DeadlineIo::new(&mut input, &flag, None);
                let result =
                    match frame::read_packet(&mut reader, session, Direction::ToProducer, &mut 0) {
                        Ok(PreviewPacket::Stop(_)) => Ok(()),
                        Ok(_) => Err(Error::Protocol("Expected camera preview Stop".into())),
                        Err(error)
                            if clean_eof(&error, reader.transferred)
                                || flag.load(Ordering::Acquire) =>
                        {
                            Ok(())
                        }
                        Err(error) => Err(error),
                    };
                flag.store(true, Ordering::Release);
                result
            })?;
        Ok(Self {
            cancel,
            thread: Some(thread),
        })
    }
    pub(crate) fn finish(&mut self) -> Result<()> {
        self.cancel.store(true, Ordering::Release);
        self.thread.take().map_or(Ok(()), |thread| {
            thread
                .join()
                .map_err(|_| Error::Unavailable("Camera preview control worker failed".into()))?
        })
    }
}
impl Drop for Control {
    fn drop(&mut self) {
        let _ = self.finish();
    }
}

pub(crate) fn terminal<T: Write + AsRawFd>(output: &mut T, packet: PreviewPacket) -> Result<()> {
    let cancel = AtomicBool::new(false);
    frame::write_packet(
        &mut DeadlineIo::new(output, &cancel, Some(Instant::now() + WRITE)),
        &packet,
    )
}
pub(crate) fn report<T: Write + AsRawFd>(output: &mut T, session: Uuid, error: &Error) {
    let mut message = error.to_string();
    let mut end = message.len().min(frame::MAX_ERROR_BYTES);
    while !message.is_char_boundary(end) {
        end -= 1;
    }
    message.truncate(end);
    if message.is_empty() {
        message.push_str("Camera preview failed");
    }
    let _ = terminal(
        output,
        PreviewPacket::Error {
            session_id: session,
            message,
        },
    );
}

/// Dedicated child entry point with an injectable IO factory for generated tests.
/// Applies process-wide limits; MUST NOT run inside the GUI, service, or test parent.
pub fn run_with_factory<F, D>(
    factory: F,
    session: Uuid,
    mut input: File,
    mut output: File,
) -> Result<()>
where
    F: FnOnce() -> Result<D>,
    D: StreamIo,
{
    harden()?;
    if session.is_nil() {
        return Err(Error::Protocol("Camera preview session is missing".into()));
    }
    nonblocking(&input)?;
    nonblocking(&output)?;
    let cancel = Arc::new(AtomicBool::new(false));
    let startup = Instant::now() + STARTUP;
    let mut reader = DeadlineIo::new(&mut input, &cancel, Some(startup));
    match frame::read_packet(&mut reader, session, Direction::ToProducer, &mut 0) {
        Ok(PreviewPacket::Hello(_)) => {}
        Ok(PreviewPacket::Stop(_)) => {
            return terminal(&mut output, PreviewPacket::Stopped(session));
        }
        Ok(_) => unreachable!("Producer packet direction was validated"),
        Err(error) if clean_eof(&error, reader.transferred) => return Ok(()),
        Err(error) => {
            report(&mut output, session, &error);
            return Err(error);
        }
    }
    let mut control = Control::start(input, session, cancel.clone())?;
    let mut engine = match factory()
        .map_err(preview_start_error)
        .and_then(|io| CaptureEngine::start(io, session, cancel.clone()))
    {
        Ok(engine) => engine,
        Err(error) => {
            // Only a typed cancellation with successful engine cleanup may
            // become Stopped; cleanup failures remain errors even after Stop.
            let cancelled = cancel.load(Ordering::Acquire)
                && matches!(&error, Error::Io(e) if e.kind() == io::ErrorKind::ConnectionAborted);
            let control_result = control.finish();
            if let Err(control_error) = control_result {
                report(&mut output, session, &control_error);
                return Err(control_error);
            }
            if cancelled {
                return terminal(&mut output, PreviewPacket::Stopped(session));
            }
            report(&mut output, session, &error);
            return Err(error);
        }
    };
    let mut deadline = startup;
    let mut partial = false;
    let result = loop {
        match engine.next_frame(deadline) {
            Ok(Some(frame)) => {
                if Instant::now() >= deadline {
                    break Err(Error::Unavailable("Camera frame deadline expired".into()));
                }
                let mut writer = DeadlineIo::new(
                    &mut output,
                    &cancel,
                    Some((Instant::now() + WRITE).min(deadline)),
                );
                if let Err(error) = frame::write_packet(&mut writer, &PreviewPacket::Frame(frame)) {
                    partial = writer.transferred > 0;
                    break if cancel.load(Ordering::Acquire) {
                        Ok(())
                    } else {
                        Err(error)
                    };
                }
                deadline = Instant::now() + LIVE_FRAME;
            }
            Ok(None) => break Ok(()),
            Err(error) => break Err(error),
        }
    };
    let cleanup = engine.finish();
    // Close the capture FD before confirming termination, even after normal cleanup.
    drop(engine);
    let control_result = control.finish();
    let result = cleanup.and(control_result).and(result);
    // Never append a terminal header inside an interrupted RGB payload. The parent
    // buffers complete packets and confirms reaping before its own Stopped reply.
    if !partial {
        match &result {
            Ok(()) => terminal(&mut output, PreviewPacket::Stopped(session))?,
            Err(error) => report(&mut output, session, error),
        }
    }
    result
}
