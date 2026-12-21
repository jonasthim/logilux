//! Service-owned camera leases. No producer exists until a valid subscriber arrives.
use super::{
    frame::{self, Direction, PreviewPacket},
    helper::{Control, report, terminal},
    transport::{DeadlineIo, nonblocking},
};
use crate::{
    devices::{Device, video},
    error::{Error, Result},
};
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeMap,
    fs::File,
    io,
    os::{
        fd::{AsRawFd, FromRawFd},
        linux::net::SocketAddrExt,
        unix::{
            net::{SocketAddr, UnixListener, UnixStream},
            process::CommandExt,
        },
    },
    path::{Path, PathBuf},
    process::{Child, ChildStdin, Command, Stdio},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};
use uuid::Uuid;

const LEASE: Duration = Duration::from_secs(3);
const STARTUP: Duration = Duration::from_secs(5);
const LIVE: Duration = Duration::from_secs(3);
const WRITE: Duration = Duration::from_millis(200);
const CLEANUP: Duration = Duration::from_secs(1);
const GRACE: Duration = Duration::from_millis(400);
const USB_CHECK_INTERVAL: Duration = Duration::from_secs(1);

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct SessionDescriptor {
    pub device_id: String,
    pub session_id: Uuid,
    pub socket_name: String,
}

/// A factory transfers exclusive ownership of a child with stdin/stdout pipes.
/// It runs on the retained session thread, never the ordinary request thread.
pub trait PreviewSourceFactory: Send + Sync {
    fn spawn(
        &self,
        device: &Device,
        session: Uuid,
        connection: Option<&str>,
        resolution: Option<super::native::PreviewResolution>,
    ) -> Result<Child>;
}
impl<F: Fn(&Device, Uuid) -> Result<Child> + Send + Sync> PreviewSourceFactory for F {
    fn spawn(
        &self,
        device: &Device,
        session: Uuid,
        _: Option<&str>,
        _: Option<super::native::PreviewResolution>,
    ) -> Result<Child> {
        self(device, session)
    }
}
struct NativeFactory(File);
impl PreviewSourceFactory for NativeFactory {
    fn spawn(
        &self,
        device: &Device,
        session: Uuid,
        connection: Option<&str>,
        resolution: Option<super::native::PreviewResolution>,
    ) -> Result<Child> {
        // Resolve the pinned descriptor before CLOEXEC closes it in the new ELF
        // process. A package upgrade may already have replaced its former path.
        let mut command = Command::new(format!("/proc/self/fd/{}", self.0.as_raw_fd()));
        command.args(["camera-preview-helper", &device.id, &session.to_string()]);
        command.args(connection);
        if let Some(resolution) = resolution {
            if connection.is_none() {
                return Err(Error::Unavailable(
                    "Camera connection could not be verified".into(),
                ));
            }
            command.arg(serde_json::to_string(&resolution)?);
        }
        command
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null());
        let parent = unsafe { libc::getpid() };
        // Arm before exec and compare against the pre-fork owner. Sampling only
        // inside the helper could accept an adopting non-PID1 subreaper instead.
        // The session keeps this creating thread alive until the child is reaped.
        unsafe {
            command.pre_exec(move || {
                if libc::prctl(libc::PR_SET_PDEATHSIG, libc::SIGKILL) < 0 {
                    return Err(io::Error::last_os_error());
                }
                if libc::getppid() != parent {
                    libc::_exit(1);
                }
                Ok(())
            });
        }
        Ok(command.spawn()?)
    }
}
struct Session {
    device_id: String,
    cancel: Arc<AtomicBool>,
    worker: JoinHandle<()>,
}
struct UsbBinding {
    path: PathBuf,
    instance: video::UsbInstance,
}

pub struct PreviewSessions {
    factory: Arc<dyn PreviewSourceFactory>,
    native_sysfs: Option<PathBuf>,
    sessions: BTreeMap<Uuid, Session>,
}
impl PreviewSessions {
    pub fn new(helper: impl AsRef<Path>) -> Result<Self> {
        Self::new_with_sysfs(helper, Path::new("/sys"))
    }

    pub(crate) fn new_with_sysfs(helper: impl AsRef<Path>, sysfs: &Path) -> Result<Self> {
        let file = File::open(helper)?;
        // Keep the executable away from stdio slots even for an embedded caller
        // that entered with a closed stdin/stdout/stderr.
        // SAFETY: fcntl duplicates the valid file descriptor with CLOEXEC.
        let fd = unsafe { libc::fcntl(file.as_raw_fd(), libc::F_DUPFD_CLOEXEC, 3) };
        if fd < 0 {
            return Err(io::Error::last_os_error().into());
        }
        // SAFETY: this new descriptor is exclusively owned after successful fcntl.
        let pinned = unsafe { File::from_raw_fd(fd) };
        Ok(Self {
            factory: Arc::new(NativeFactory(pinned)),
            native_sysfs: Some(sysfs.to_owned()),
            sessions: BTreeMap::new(),
        })
    }
    pub fn with_factory(factory: Arc<dyn PreviewSourceFactory>) -> Self {
        Self {
            factory,
            native_sysfs: None,
            sessions: BTreeMap::new(),
        }
    }
    pub fn active_count(&self) -> usize {
        self.sessions
            .values()
            .filter(|s| !s.worker.is_finished())
            .count()
    }
    pub fn reap(&mut self) {
        let finished: Vec<_> = self
            .sessions
            .iter()
            .filter(|(_, s)| s.worker.is_finished())
            .map(|(id, _)| *id)
            .collect();
        for id in finished {
            if let Some(s) = self.sessions.remove(&id) {
                let _ = s.worker.join();
            }
        }
    }
    pub fn start(&mut self, device: Device, session: Uuid) -> Result<SessionDescriptor> {
        self.start_with_resolution(device, session, None)
    }
    pub fn start_with_resolution(
        &mut self,
        device: Device,
        session: Uuid,
        resolution: Option<super::native::PreviewResolution>,
    ) -> Result<SessionDescriptor> {
        if let Some(resolution) = resolution {
            resolution.validate()?;
        }
        self.reap();
        if device.kind != "CAMERA"
            || device.id.is_empty()
            || device.id.len() > 4096
            || session.is_nil()
        {
            return Err(Error::Protocol(
                "Choose a connected camera and a new preview session".into(),
            ));
        }
        if self.sessions.contains_key(&session) {
            return Err(Error::Unavailable(
                "Camera preview session already exists".into(),
            ));
        }
        if self.sessions.values().any(|s| s.device_id == device.id) {
            return Err(Error::Unavailable(
                "This camera already has a preview or pending cleanup".into(),
            ));
        }
        if self.sessions.len() >= 4 {
            return Err(Error::Unavailable(
                "Four camera preview sessions are already reserved".into(),
            ));
        }
        let socket_name = format!(
            "logilux-preview-{}-{}",
            unsafe { libc::geteuid() },
            Uuid::new_v4().simple()
        );
        let address = SocketAddr::from_abstract_name(socket_name.as_bytes())?;
        let listener = UnixListener::bind_addr(&address)?;
        listener.set_nonblocking(true)?;
        let descriptor = SessionDescriptor {
            device_id: device.id.clone(),
            session_id: session,
            socket_name,
        };
        let cancel = Arc::new(AtomicBool::new(false));
        let flag = cancel.clone();
        let factory = self.factory.clone();
        // Reserve the USB instance before a subscriber can open the camera.
        let binding = self.native_sysfs.as_deref().and_then(|sysfs| {
            let camera = video::enumerate(sysfs)
                .into_iter()
                .find(|camera| camera.path_id(sysfs) == device.id)?;
            let instance = video::UsbInstance::read(&camera.path).ok()?;
            Some(UsbBinding {
                path: camera.path,
                instance,
            })
        });
        let expiry = Instant::now() + LEASE;
        let worker = thread::Builder::new()
            .name("camera-preview-session".into())
            .spawn(move || {
                if let Some(mut consumer) = subscriber(listener, session, &flag, expiry) {
                    if flag.load(Ordering::Acquire) {
                        let _ = terminal(&mut consumer, PreviewPacket::Stopped(session));
                        return;
                    }
                    serve(
                        &mut consumer,
                        device,
                        session,
                        factory,
                        binding,
                        flag,
                        resolution,
                    );
                }
            })?;
        self.sessions.insert(
            session,
            Session {
                device_id: descriptor.device_id.clone(),
                cancel,
                worker,
            },
        );
        Ok(descriptor)
    }
    /// Cancel all sessions first; a timeout preserves their workers and cameras.
    pub fn stop_all(&mut self, timeout: Duration) -> Result<()> {
        for s in self.sessions.values() {
            s.cancel.store(true, Ordering::Release);
        }
        let deadline = Instant::now() + timeout;
        loop {
            self.reap();
            if self.sessions.is_empty() {
                return Ok(());
            }
            if Instant::now() >= deadline {
                return Err(Error::Unavailable(
                    "Camera preview cleanup is pending; its capture owner is still retained".into(),
                ));
            }
            thread::sleep(Duration::from_millis(5));
        }
    }
    pub fn shutdown(&mut self) {
        for s in self.sessions.values() {
            s.cancel.store(true, Ordering::Release);
        }
        for (_, s) in std::mem::take(&mut self.sessions) {
            let _ = s.worker.join();
        }
    }
}
impl Drop for PreviewSessions {
    fn drop(&mut self) {
        self.shutdown();
    }
}

fn same_uid(stream: &UnixStream, expected: libc::uid_t) -> Result<()> {
    // SAFETY: exactly-sized initialized Linux ucred storage and a live socket.
    let mut credentials: libc::ucred = unsafe { std::mem::zeroed() };
    let mut size = std::mem::size_of::<libc::ucred>() as libc::socklen_t;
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
    if size as usize != std::mem::size_of::<libc::ucred>() || credentials.uid != expected {
        return Err(Error::Unavailable(
            "Camera preview peer belongs to a different user".into(),
        ));
    }
    Ok(())
}
fn subscriber(
    listener: UnixListener,
    session: Uuid,
    cancel: &AtomicBool,
    expiry: Instant,
) -> Option<UnixStream> {
    while !cancel.load(Ordering::Acquire) && Instant::now() < expiry {
        let mut stream = match listener.accept() {
            Ok((stream, _)) => stream,
            Err(error)
                if matches!(
                    error.kind(),
                    io::ErrorKind::WouldBlock | io::ErrorKind::Interrupted
                ) =>
            {
                thread::sleep(Duration::from_millis(5));
                continue;
            }
            Err(_) => return None,
        };
        if same_uid(&stream, unsafe { libc::geteuid() }).is_err() || nonblocking(&stream).is_err() {
            continue;
        }
        match frame::read_packet(
            &mut DeadlineIo::new(&mut stream, cancel, Some(expiry)),
            session,
            Direction::ToProducer,
            &mut 0,
        ) {
            Ok(PreviewPacket::Hello(_)) => {
                if Instant::now() < expiry {
                    return Some(stream);
                }
                report(&mut stream, session, &Error::Timeout);
                return None;
            }
            Ok(PreviewPacket::Stop(_)) => {
                let _ = terminal(&mut stream, PreviewPacket::Stopped(session));
                return None;
            }
            Ok(_) => unreachable!("Validated producer direction"),
            Err(error) => {
                report(&mut stream, session, &error);
            }
        }
    }
    None
}

struct OwnedChild(Child);
impl OwnedChild {
    fn exited(&mut self) -> Result<bool> {
        Ok(self.0.try_wait()?.is_some())
    }
    fn wait_until(&mut self, deadline: Instant) -> Result<bool> {
        loop {
            if self.exited()? {
                return Ok(true);
            }
            if Instant::now() >= deadline {
                return Ok(false);
            }
            thread::sleep(Duration::from_millis(5));
        }
    }
}
impl Drop for OwnedChild {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}
fn finish_child(
    child: &mut OwnedChild,
    input: Option<ChildStdin>,
    session: Uuid,
    consumer: &mut UnixStream,
    aligned: bool,
) -> Result<()> {
    let deadline = Instant::now() + CLEANUP;
    if let Some(mut input) = input {
        let _ = terminal(&mut input, PreviewPacket::Stop(session));
        // EOF is a second cancellation path; never keep stdin open while waiting.
        drop(input);
    }
    if child.wait_until((Instant::now() + GRACE).min(deadline))? {
        return Ok(());
    }
    child.0.kill()?;
    if child.wait_until(deadline)? {
        return Ok(());
    }
    let pending = Error::Unavailable(
        "Camera preview cleanup is pending; its capture owner is still retained".into(),
    );
    if aligned {
        report(consumer, session, &pending);
    }
    let _ = consumer.shutdown(std::net::Shutdown::Both);
    // Keep this creator thread and child ownership alive even if a driver cannot
    // currently be reaped. The manager continues to reserve its camera/session.
    while !child.exited()? {
        thread::sleep(Duration::from_millis(25));
    }
    Err(pending)
}

fn serve(
    consumer: &mut UnixStream,
    device: Device,
    session: Uuid,
    factory: Arc<dyn PreviewSourceFactory>,
    binding: Option<UsbBinding>,
    cancel: Arc<AtomicBool>,
    resolution: Option<super::native::PreviewResolution>,
) {
    let startup = Instant::now() + STARTUP;
    let mut control = match consumer
        .try_clone()
        .map_err(Error::from)
        .and_then(|stream| Control::start(stream, session, cancel.clone()))
    {
        Ok(control) => control,
        Err(error) => {
            report(consumer, session, &error);
            return;
        }
    };
    if cancel.load(Ordering::Acquire) {
        let _ = control.finish();
        let _ = terminal(consumer, PreviewPacket::Stopped(session));
        return;
    }
    let connection = binding.as_ref().map(|binding| binding.instance.to_string());
    let child = match factory.spawn(&device, session, connection.as_deref(), resolution) {
        Ok(child) => child,
        Err(error) => {
            let _ = control.finish();
            report(consumer, session, &error);
            return;
        }
    };
    let mut child = OwnedChild(child);
    let mut input = child.0.stdin.take();
    let mut output = child.0.stdout.take();
    let mut aligned = true;
    let result = (|| {
        let input = input
            .as_mut()
            .ok_or_else(|| Error::Protocol("Camera producer has no control pipe".into()))?;
        let output = output
            .as_mut()
            .ok_or_else(|| Error::Protocol("Camera producer has no frame pipe".into()))?;
        nonblocking(input)?;
        nonblocking(output)?;
        if Instant::now() >= startup {
            return Err(Error::Timeout);
        }
        if let Err(error) = frame::write_packet(
            &mut DeadlineIo::new(input, &cancel, Some(Instant::now() + WRITE)),
            &PreviewPacket::Hello(session),
        ) {
            return if cancel.load(Ordering::Acquire) {
                Ok(())
            } else {
                Err(error)
            };
        }
        let mut deadline = startup;
        let mut next_usb_check = Instant::now();
        let mut sequence = 0;
        loop {
            if cancel.load(Ordering::Acquire) {
                return Ok(());
            }
            if Instant::now() >= deadline {
                return Err(Error::Timeout);
            }
            let packet = match frame::read_packet(
                &mut DeadlineIo::new(output, &cancel, Some(deadline)),
                session,
                Direction::ToConsumer,
                &mut sequence,
            ) {
                Ok(packet) => packet,
                Err(_) if cancel.load(Ordering::Acquire) => return Ok(()),
                Err(error) => return Err(error),
            };
            if cancel.load(Ordering::Acquire) {
                return Ok(());
            }
            let now = Instant::now();
            if now >= deadline {
                return Err(Error::Timeout);
            }
            match packet {
                PreviewPacket::Frame(_) => {
                    if let Some(binding) = &binding
                        && now >= next_usb_check
                    {
                        next_usb_check = now + USB_CHECK_INTERVAL;
                        // A missing sysfs reading cannot identify a replacement.
                        if video::UsbInstance::read(&binding.path)
                            .is_ok_and(|instance| instance != binding.instance)
                        {
                            return Err(Error::Unavailable(
                                "Camera reconnected. Start preview again.".into(),
                            ));
                        }
                    }
                    // Finish an in-progress complete packet despite Stop, within
                    // 200ms; a terminal reply must never be embedded in RGB.
                    let never_cancel = AtomicBool::new(false);
                    let mut writer = DeadlineIo::new(
                        consumer,
                        &never_cancel,
                        Some((Instant::now() + WRITE).min(deadline)),
                    );
                    if let Err(error) = frame::write_packet(&mut writer, &packet) {
                        aligned = writer.transferred == 0;
                        return Err(error);
                    }
                    deadline = Instant::now() + LIVE;
                }
                PreviewPacket::Error { message, .. } => return Err(Error::Unavailable(message)),
                PreviewPacket::Stopped(_) => {
                    return Err(Error::Unavailable(
                        "Camera producer stopped unexpectedly".into(),
                    ));
                }
                _ => unreachable!("Validated consumer direction"),
            }
        }
    })();
    // Join consumer control promptly, then request cleanup and confirm reaping.
    // Keep stdout alive until reaped so a cooperative terminal packet can drain
    // into the pipe's remaining capacity without an artificial broken peer.
    let control_result = control.finish();
    let cleanup = finish_child(&mut child, input, session, consumer, aligned);
    drop(output);
    drop(child);
    let result = cleanup.and(control_result).and(result);
    if aligned {
        match result {
            Ok(()) => {
                let _ = terminal(consumer, PreviewPacket::Stopped(session));
            }
            Err(error) => report(consumer, session, &error),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::camera::node_identity_tests::usb_video;
    use std::fs;

    fn compile_fixture(root: &Path, name: &str) -> PathBuf {
        let helper = root.join(name);
        assert!(
            Command::new("cc")
                .args(["-O2", "-Wall", "-Werror"])
                .arg(
                    Path::new(env!("CARGO_MANIFEST_DIR"))
                        .join("tests/fixtures")
                        .join(format!("{name}.c"))
                )
                .arg("-o")
                .arg(&helper)
                .status()
                .unwrap()
                .success()
        );
        helper
    }

    fn subscribe(lease: &SessionDescriptor) -> UnixStream {
        let address = SocketAddr::from_abstract_name(lease.socket_name.as_bytes()).unwrap();
        let mut consumer = UnixStream::connect_addr(&address).unwrap();
        consumer
            .set_read_timeout(Some(Duration::from_secs(8)))
            .unwrap();
        frame::write_packet(&mut consumer, &PreviewPacket::Hello(lease.session_id)).unwrap();
        consumer
    }

    #[test]
    fn a_live_preview_stops_after_usb_replacement_with_no_controls_read() {
        let root = tempfile::tempdir().unwrap();
        let sysfs = root.path().join("sys");
        usb_video(&sysfs, "5-2", "SAME-SERIAL", &["video4"]);
        let usb = sysfs.join("devices/usb5/5-2");
        fs::write(usb.join("busnum"), "5").unwrap();
        fs::write(usb.join("devnum"), "10").unwrap();
        let camera = crate::devices::discover(&sysfs).remove(0);
        let helper = compile_fixture(root.path(), "camera-preview-live-connection");
        let mut previews = PreviewSessions::new_with_sysfs(helper, &sysfs).unwrap();
        let lease = previews.start(camera.clone(), Uuid::new_v4()).unwrap();
        let mut consumer = subscribe(&lease);
        let mut sequence = 0;
        let next = |consumer: &mut UnixStream, sequence: &mut u64| {
            frame::read_packet(consumer, lease.session_id, Direction::ToConsumer, sequence).unwrap()
        };
        assert!(matches!(
            next(&mut consumer, &mut sequence),
            PreviewPacket::Frame(_)
        ));

        // An inconclusive inventory result must leave the owned stream alone.
        let bus_number = usb.join("busnum");
        let hidden = root.path().join("hidden-bus-number");
        fs::rename(&bus_number, &hidden).unwrap();
        let until = Instant::now() + Duration::from_millis(1300);
        while Instant::now() < until {
            assert!(matches!(
                next(&mut consumer, &mut sequence),
                PreviewPacket::Frame(_)
            ));
        }
        fs::write(usb.join("devnum"), "11").unwrap();
        fs::rename(hidden, bus_number).unwrap();
        assert_eq!(crate::devices::discover(&sysfs).remove(0).id, camera.id);

        let until = Instant::now() + Duration::from_secs(3);
        loop {
            match next(&mut consumer, &mut sequence) {
                PreviewPacket::Frame(_) => {
                    assert!(Instant::now() < until, "Previous camera kept streaming");
                }
                PreviewPacket::Error { message, .. } => {
                    assert!(message.contains("Camera reconnected"), "{message}");
                    break;
                }
                other => panic!("Expected a replacement error, got {other:?}"),
            }
        }
        let until = Instant::now() + Duration::from_secs(2);
        while previews.active_count() != 0 {
            assert!(
                Instant::now() < until,
                "Previous camera cleanup did not finish"
            );
            thread::sleep(Duration::from_millis(5));
        }
        let retry = previews.start(camera, Uuid::new_v4()).unwrap();
        let mut consumer = subscribe(&retry);
        assert!(matches!(
            frame::read_packet(
                &mut consumer,
                retry.session_id,
                Direction::ToConsumer,
                &mut 0
            )
            .unwrap(),
            PreviewPacket::Frame(_)
        ));
        previews.stop_all(Duration::from_secs(2)).unwrap();
    }

    #[test]
    fn native_helper_receives_the_usb_instance_from_each_preview_reservation() {
        let root = tempfile::tempdir().unwrap();
        let sysfs = root.path().join("sys");
        let usb = sysfs.join("devices/usb5/5-2");
        let attach = |number: &str| {
            usb_video(&sysfs, "5-2", "", &["video4"]);
            fs::write(usb.join("busnum"), "5").unwrap();
            fs::write(usb.join("devnum"), number).unwrap();
        };
        attach("10");
        let camera = crate::devices::discover(&sysfs).remove(0);
        let instance = || crate::devices::video::instances(&sysfs)[&camera.id].to_string();
        let helper = compile_fixture(root.path(), "camera-preview-reserved-connection");
        let mut previews = PreviewSessions::new_with_sysfs(helper, &sysfs).unwrap();
        let original = instance();
        let stale = previews.start(camera.clone(), Uuid::new_v4()).unwrap();

        fs::rename(&usb, root.path().join("retired-usb")).unwrap();
        fs::remove_file(sysfs.join("class/video4linux/video4/device")).unwrap();
        attach("11");
        assert_eq!(crate::devices::discover(&sysfs).remove(0).id, camera.id);
        let current = instance();
        assert_ne!(original, current);

        let helper_connection = |lease: SessionDescriptor| {
            let mut client = subscribe(&lease);
            match frame::read_packet(&mut client, lease.session_id, Direction::ToConsumer, &mut 0)
                .unwrap()
            {
                PreviewPacket::Error { message, .. } => message,
                packet => panic!("expected the fixture connection, got {packet:?}"),
            }
        };
        assert_eq!(helper_connection(stale), original);
        previews.stop_all(Duration::from_secs(2)).unwrap();
        let retry = previews.start(camera, Uuid::new_v4()).unwrap();
        assert_eq!(helper_connection(retry), current);
        previews.stop_all(Duration::from_secs(2)).unwrap();
    }

    #[test]
    fn actual_peer_credentials_reject_a_different_expected_uid() {
        let (one, _two) = UnixStream::pair().unwrap();
        let uid = unsafe { libc::geteuid() };
        assert!(same_uid(&one, uid).is_ok());
        assert!(same_uid(&one, uid.wrapping_add(1)).is_err());
    }
}
