//! One owned preview worker and one replaceable frame, independent of control RPCs.
use super::{
    frame::{self, Direction, PreviewPacket, RgbFrame},
    transport::{DeadlineIo, nonblocking},
};
use crate::{
    client::Client,
    error::{Error, Result},
};
use std::{
    io::{self, Read},
    os::{
        fd::{AsRawFd, FromRawFd, OwnedFd},
        unix::net::UnixStream,
    },
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex, TryLockError,
        atomic::{AtomicBool, Ordering},
    },
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};
use uuid::Uuid;
const STARTUP: Duration = Duration::from_secs(5);
const LIVE: Duration = Duration::from_secs(3);
const PACKET: Duration = Duration::from_millis(200);
const STOP: Duration = Duration::from_millis(1500);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    Off,
    Starting,
    Live,
    Stopping,
    Error,
}
struct Shared {
    frame: Option<RgbFrame>,
    live: bool,
    ended: bool,
    navigation: Arc<Mutex<()>>,
}
struct Job {
    generation: u64,
    session: Uuid,
    cancel: Arc<AtomicBool>,
    shared: Arc<Mutex<Shared>>,
    notify: Arc<dyn Fn() + Send + Sync>,
    worker: JoinHandle<Result<()>>,
}
pub struct PreviewClient {
    navigation: Arc<Mutex<()>>,
    root: PathBuf,
    generation: u64,
    device: Option<String>,
    session: Option<Uuid>,
    phase: Phase,
    error: Option<String>,
    job: Option<Job>,
    stopping: bool,
    clear_on_done: bool,
}
impl PreviewClient {
    pub fn new(root: impl AsRef<Path>) -> Self {
        Self {
            navigation: Arc::new(Mutex::new(())),
            root: root.as_ref().to_owned(),
            generation: 0,
            device: None,
            session: None,
            phase: Phase::Off,
            error: None,
            job: None,
            stopping: false,
            clear_on_done: false,
        }
    }
    pub fn phase(&self) -> Phase {
        self.phase
    }
    /// Hold throughout a view mutation and its reconciliation, so subscription
    /// cannot authorize capture in the middle of that transaction.
    pub fn navigation_guard(&self) -> Arc<Mutex<()>> {
        self.navigation.clone()
    }
    pub fn error(&self) -> Option<&str> {
        self.error.as_deref()
    }
    pub fn session_id(&self) -> Option<Uuid> {
        self.session
    }
    pub fn device_id(&self) -> Option<&str> {
        self.device.as_deref()
    }
    pub fn start(&mut self, device: &str, notify: impl Fn() + Send + Sync + 'static) -> Result<()> {
        self.start_with_resolution(device, None, notify)
    }
    pub fn start_with_resolution(
        &mut self,
        device: &str,
        resolution: Option<super::native::PreviewResolution>,
        notify: impl Fn() + Send + Sync + 'static,
    ) -> Result<()> {
        if let Some(resolution) = resolution {
            resolution.validate()?;
        }
        self.poll();
        if self.job.is_some() {
            return Err(Error::Unavailable(
                "Camera preview is already starting, live or stopping".into(),
            ));
        }
        if device.is_empty() || device.len() > 4096 {
            return Err(Error::Protocol("Choose a connected camera".into()));
        }
        let generation = self
            .generation
            .checked_add(1)
            .ok_or_else(|| Error::Protocol("Preview generation exhausted".into()))?;
        let session = Uuid::new_v4();
        let cancel = Arc::new(AtomicBool::new(false));
        let flag = cancel.clone();
        let shared = Arc::new(Mutex::new(Shared {
            frame: None,
            live: false,
            ended: false,
            navigation: self.navigation.clone(),
        }));
        let output = shared.clone();
        let root = self.root.clone();
        let device_id = device.to_owned();
        let notify: Arc<dyn Fn() + Send + Sync> = Arc::new(notify);
        let repaint = notify.clone();
        let deadline = Instant::now() + STARTUP;
        let worker = thread::Builder::new()
            .name("camera-preview-client".into())
            .spawn(move || {
                let result = run(
                    &root,
                    (&device_id, resolution),
                    session,
                    deadline,
                    &flag,
                    &output,
                    &repaint,
                );
                output.lock().unwrap().ended = true;
                repaint();
                result
            })?;
        self.generation = generation;
        self.session = Some(session);
        self.device = Some(device.into());
        self.phase = Phase::Starting;
        self.error = None;
        self.stopping = false;
        self.clear_on_done = false;
        self.job = Some(Job {
            generation,
            session,
            cancel,
            shared,
            notify,
            worker,
        });
        Ok(())
    }
    pub fn stop(&mut self) {
        if let Some(job) = &self.job {
            self.stopping = true;
            self.phase = Phase::Stopping;
            job.cancel.store(true, Ordering::Release);
            job.shared.lock().unwrap().frame = None;
            (job.notify)();
        }
    }
    pub fn reconcile(&mut self, device: Option<&str>, visible: bool) {
        if !visible || device != self.device.as_deref() {
            self.clear_on_done = true;
            self.stop();
            if self.job.is_none() {
                self.phase = Phase::Off;
                self.error = None;
            }
        }
    }
    pub fn poll(&mut self) {
        if self
            .job
            .as_ref()
            .is_some_and(|job| job.worker.is_finished())
        {
            let job = self.job.take().unwrap();
            let result = job.worker.join().unwrap_or_else(|_| {
                Err(Error::Unavailable(
                    "Camera preview worker stopped unexpectedly".into(),
                ))
            });
            self.phase = if result.is_ok() || self.clear_on_done {
                Phase::Off
            } else {
                Phase::Error
            };
            self.error = if self.clear_on_done {
                None
            } else {
                result.err().map(|error| error.to_string())
            };
            self.stopping = false;
        } else if !self.stopping
            && self
                .job
                .as_ref()
                .is_some_and(|job| job.shared.lock().unwrap().live)
        {
            self.phase = Phase::Live;
        }
    }
    pub fn take_frame(&mut self) -> Option<RgbFrame> {
        if self.phase != Phase::Live || self.stopping {
            return None;
        }
        let job = self.job.as_ref()?;
        let mut shared = job.shared.lock().unwrap();
        if shared.ended || job.generation != self.generation {
            return None;
        }
        shared.frame.take().filter(|frame| {
            frame.session_id == job.session && Some(frame.session_id) == self.session
        })
    }
}
impl Drop for PreviewClient {
    fn drop(&mut self) {
        if let Some(job) = self.job.take() {
            job.cancel.store(true, Ordering::Release);
            let _ = job.worker.join();
        }
    }
}

fn check(cancel: &AtomicBool, deadline: Instant) -> Result<()> {
    if cancel.load(Ordering::Acquire) {
        return Err(
            io::Error::new(io::ErrorKind::ConnectionAborted, "Camera preview cancelled").into(),
        );
    }
    if Instant::now() >= deadline {
        return Err(Error::Timeout);
    }
    Ok(())
}
fn connect(name: &str, pid: i32, deadline: Instant, cancel: &AtomicBool) -> Result<UnixStream> {
    let mut address: libc::sockaddr_un = unsafe { std::mem::zeroed() };
    address.sun_family = libc::AF_UNIX as libc::sa_family_t;
    if name.is_empty() || name.len() + 1 > address.sun_path.len() || name.as_bytes().contains(&0) {
        return Err(Error::Protocol("Invalid camera preview socket".into()));
    }
    for (out, byte) in address.sun_path[1..].iter_mut().zip(name.as_bytes()) {
        *out = *byte as libc::c_char;
    }
    let stream = loop {
        check(cancel, deadline)?;
        // SAFETY: socket creates one owned FD; address contains a bounded abstract name.
        let fd = unsafe {
            libc::socket(
                libc::AF_UNIX,
                libc::SOCK_STREAM | libc::SOCK_NONBLOCK | libc::SOCK_CLOEXEC,
                0,
            )
        };
        if fd < 0 {
            return Err(io::Error::last_os_error().into());
        }
        let fd = unsafe { OwnedFd::from_raw_fd(fd) };
        if unsafe {
            libc::connect(
                fd.as_raw_fd(),
                (&address as *const libc::sockaddr_un).cast(),
                (std::mem::size_of::<libc::sa_family_t>() + 1 + name.len()) as libc::socklen_t,
            )
        } == 0
        {
            break UnixStream::from(fd);
        }
        let error = io::Error::last_os_error();
        if matches!(
            error.kind(),
            io::ErrorKind::WouldBlock | io::ErrorKind::Interrupted
        ) {
            thread::sleep(Duration::from_millis(5));
            continue;
        }
        return Err(error.into());
    };
    let mut credentials: libc::ucred = unsafe { std::mem::zeroed() };
    let mut size = std::mem::size_of::<libc::ucred>() as libc::socklen_t;
    // SAFETY: exact Linux ucred storage and a live connected socket.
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
    if size as usize != std::mem::size_of::<libc::ucred>()
        || credentials.uid != unsafe { libc::geteuid() }
        || credentials.pid != pid
    {
        return Err(Error::Unavailable(
            "Camera preview service changed; try again".into(),
        ));
    }
    check(cancel, deadline)?;
    Ok(stream)
}
fn read_packet(
    stream: &mut UnixStream,
    session: Uuid,
    sequence: &mut u64,
    cancel: &AtomicBool,
    deadline: Instant,
    aligned: &mut bool,
) -> Result<PreviewPacket> {
    // Cancellation between packets is immediate. Once a packet begins, finish it
    // within 200ms so Stop can drain RGB and still parse the cleanup acknowledgment.
    let mut first = [0];
    *aligned = true;
    DeadlineIo::new(stream, cancel, Some(deadline)).read_exact(&mut first)?;
    *aligned = false;
    let never_cancel = AtomicBool::new(false);
    let rest = DeadlineIo::new(
        stream,
        &never_cancel,
        Some((Instant::now() + PACKET).min(deadline)),
    );
    let mut reader = io::Cursor::new(first).chain(rest);
    let packet = frame::read_packet(&mut reader, session, Direction::ToConsumer, sequence)?;
    *aligned = true;
    Ok(packet)
}
fn stop_session(stream: &mut UnixStream, session: Uuid, sequence: &mut u64) -> Result<()> {
    let deadline = Instant::now() + STOP;
    super::helper::terminal(stream, PreviewPacket::Stop(session))?;
    let never_cancel = AtomicBool::new(false);
    let mut aligned = true;
    loop {
        match read_packet(
            stream,
            session,
            sequence,
            &never_cancel,
            deadline,
            &mut aligned,
        )? {
            PreviewPacket::Stopped(_) => return Ok(()),
            PreviewPacket::Frame(_) => {}
            PreviewPacket::Error { message, .. } => return Err(Error::Unavailable(message)),
            _ => unreachable!("Validated consumer direction"),
        }
    }
}
fn run(
    root: &Path,
    selection: (&str, Option<super::native::PreviewResolution>),
    session: Uuid,
    deadline: Instant,
    cancel: &AtomicBool,
    shared: &Mutex<Shared>,
    notify: &Arc<dyn Fn() + Send + Sync>,
) -> Result<()> {
    let (device, resolution) = selection;
    let (descriptor, pid) =
        match Client::new(root).camera_preview(device, session, resolution, deadline, cancel) {
            Ok(lease) => lease,
            Err(_) if cancel.load(Ordering::Acquire) => return Ok(()),
            Err(error) => return Err(error),
        };
    let mut stream = match connect(&descriptor.socket_name, pid, deadline, cancel) {
        Ok(stream) => stream,
        Err(_) if cancel.load(Ordering::Acquire) => return Ok(()),
        Err(error) => return Err(error),
    };
    nonblocking(&stream)?;
    let navigation = shared.lock().unwrap().navigation.clone();
    let permission = loop {
        if cancel.load(Ordering::Acquire) {
            return Ok(());
        }
        if Instant::now() >= deadline {
            return Err(Error::Timeout);
        }
        match navigation.try_lock() {
            Ok(permission) => break permission,
            Err(TryLockError::Poisoned(poisoned)) => break poisoned.into_inner(),
            Err(TryLockError::WouldBlock) => thread::sleep(Duration::from_millis(5)),
        }
    };
    if cancel.load(Ordering::Acquire) {
        return Ok(());
    }
    match frame::write_packet(
        &mut DeadlineIo::new(
            &mut stream,
            cancel,
            Some(deadline.min(Instant::now() + PACKET)),
        ),
        &PreviewPacket::Hello(session),
    ) {
        Ok(()) => {}
        Err(_) if cancel.load(Ordering::Acquire) => return Ok(()),
        Err(error) => return Err(error),
    }
    drop(permission);
    let mut sequence = 0;
    let mut next = deadline;
    loop {
        if cancel.load(Ordering::Acquire) {
            return stop_session(&mut stream, session, &mut sequence);
        }
        let mut aligned = true;
        let packet = match read_packet(
            &mut stream,
            session,
            &mut sequence,
            cancel,
            next,
            &mut aligned,
        ) {
            Ok(packet) => packet,
            Err(_) if cancel.load(Ordering::Acquire) && aligned => {
                return stop_session(&mut stream, session, &mut sequence);
            }
            Err(error) => {
                let _ = super::helper::terminal(&mut stream, PreviewPacket::Stop(session));
                return Err(error);
            }
        };
        if cancel.load(Ordering::Acquire) {
            return stop_session(&mut stream, session, &mut sequence);
        }
        if Instant::now() >= next {
            return Err(Error::Timeout);
        }
        match packet {
            PreviewPacket::Frame(frame) => {
                let mut state = shared.lock().unwrap();
                state.frame = Some(frame);
                state.live = true;
                drop(state);
                notify();
                next = Instant::now() + LIVE;
            }
            PreviewPacket::Error { message, .. } => return Err(Error::Unavailable(message)),
            PreviewPacket::Stopped(_) => {
                return Err(Error::Unavailable(
                    "Camera preview stopped unexpectedly".into(),
                ));
            }
            _ => unreachable!("Validated consumer direction"),
        }
    }
}
