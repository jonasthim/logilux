//! Owned, bounded single camera adjustment commands.
use super::{
    control::Adjustment,
    transport::{DeadlineIo, nonblocking},
};
use crate::error::{Error, Result};
use serde::{Deserialize, Serialize};
use std::{
    fs::File,
    io::{self, Read, Write},
    os::{
        fd::{AsRawFd, FromRawFd},
        unix::process::CommandExt,
    },
    path::Path,
    process::{Child, ChildStdin, ChildStdout, Command, ExitStatus, Stdio},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc::{self, SyncSender},
    },
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};
use uuid::Uuid;

const EXECUTION: Duration = Duration::from_secs(2);
const CLEANUP: Duration = Duration::from_secs(1);
const MAX_CONTROL_MESSAGE: usize = 1024 * 1024;

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct ControlCommand {
    pub device_id: String,
    pub intent: Uuid,
    pub id: u32,
    pub value: i32,
    pub expected_current: i32,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ControlReply {
    pub command: ControlCommand,
    pub outcome: Adjustment,
}
impl ControlReply {
    pub fn validate_for(&self, command: &ControlCommand) -> Result<()> {
        if self.command != *command {
            return Err(Error::Protocol(
                "Camera helper reply belongs to another adjustment".into(),
            ));
        }
        if let Adjustment::Verified { controls, previous } = &self.outcome {
            let mut matching = controls.iter().filter(|c| c.id == command.id);
            if (*previous != command.expected_current && *previous != command.value)
                || controls.len() > 512
                || matching
                    .next()
                    .is_none_or(|c| c.current != Some(command.value))
                || matching.next().is_some()
            {
                return Err(Error::Protocol(
                    "Camera helper reply did not verify the requested value".into(),
                ));
            }
        }
        Ok(())
    }
}
/// Lifecycle ownership is separate from the protocol pipes so alternate Rust
/// backends can retain their process owner until termination is confirmed.
pub trait ControlProcess: Send {
    fn try_wait(&mut self) -> io::Result<Option<ExitStatus>>;
    fn kill(&mut self) -> io::Result<()>;
    fn wait(&mut self) -> io::Result<ExitStatus>;
}
impl ControlProcess for Child {
    fn try_wait(&mut self) -> io::Result<Option<ExitStatus>> {
        Child::try_wait(self)
    }
    fn kill(&mut self) -> io::Result<()> {
        Child::kill(self)
    }
    fn wait(&mut self) -> io::Result<ExitStatus> {
        Child::wait(self)
    }
}
pub struct ControlChild {
    pub process: Box<dyn ControlProcess>,
    pub stdin: Option<ChildStdin>,
    pub stdout: Option<ChildStdout>,
}
impl From<Child> for ControlChild {
    fn from(mut child: Child) -> Self {
        Self {
            stdin: child.stdin.take(),
            stdout: child.stdout.take(),
            process: Box::new(child),
        }
    }
}
pub trait ControlSourceFactory: Send + Sync {
    fn spawn(&self) -> Result<ControlChild>;
}
impl<F: Fn() -> Result<ControlChild> + Send + Sync> ControlSourceFactory for F {
    fn spawn(&self) -> Result<ControlChild> {
        self()
    }
}
pub fn spawn_command(mut command: Command) -> Result<ControlChild> {
    let parent = unsafe { libc::getpid() };
    // The persistent worker that creates this child stays alive until reaping.
    // Arm before exec and compare with the pre-fork parent, not an adopter.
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
    Ok(command
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()?
        .into())
}
struct Job {
    command: ControlCommand,
    deadline: Instant,
    reply: mpsc::Sender<ControlReply>,
}
pub struct ControlHelpers {
    tx: SyncSender<Job>,
    active: Arc<AtomicBool>,
    stop: Arc<AtomicBool>,
    worker: Option<JoinHandle<()>>,
}
struct NativeFactory(File);
impl ControlSourceFactory for NativeFactory {
    fn spawn(&self) -> Result<ControlChild> {
        let mut command = Command::new(format!("/proc/self/fd/{}", self.0.as_raw_fd()));
        command.arg("camera-control-helper");
        spawn_command(command)
    }
}
fn reply(command: ControlCommand, outcome: Adjustment) -> ControlReply {
    ControlReply { command, outcome }
}
fn uncertain(message: impl Into<String>) -> Adjustment {
    Adjustment::Uncertain {
        message: message.into(),
    }
}
fn rejected(message: impl Into<String>) -> Adjustment {
    Adjustment::Rejected {
        message: message.into(),
    }
}
fn validate(command: &ControlCommand) -> Result<()> {
    if command.device_id.is_empty() || command.device_id.len() > 4096 || command.intent.is_nil() {
        return Err(Error::Protocol(
            "Choose a connected camera and a new control intent".into(),
        ));
    }
    Ok(())
}
impl ControlHelpers {
    pub fn new(helper: impl AsRef<Path>) -> Result<Self> {
        let file = File::open(helper)?;
        // SAFETY: duplicate the executable away from standard IO descriptor slots.
        let fd = unsafe { libc::fcntl(file.as_raw_fd(), libc::F_DUPFD_CLOEXEC, 3) };
        if fd < 0 {
            return Err(io::Error::last_os_error().into());
        }
        // SAFETY: this new descriptor is exclusively owned after successful fcntl.
        Self::with_factory(Arc::new(NativeFactory(unsafe { File::from_raw_fd(fd) })))
    }
    pub fn with_factory(factory: Arc<dyn ControlSourceFactory>) -> Result<Self> {
        let (tx, rx) = mpsc::sync_channel::<Job>(1);
        let active = Arc::new(AtomicBool::new(false));
        let stop = Arc::new(AtomicBool::new(false));
        let worker_active = active.clone();
        let worker_stop = stop.clone();
        let worker = thread::Builder::new()
            .name("camera-controls".into())
            .spawn(move || run_worker(factory, rx, worker_active, worker_stop))?;
        Ok(Self {
            tx,
            active,
            stop,
            worker: Some(worker),
        })
    }
    pub fn execute(&mut self, command: ControlCommand) -> Result<ControlReply> {
        if let Err(error) = validate(&command) {
            return Ok(reply(command, rejected(error.to_string())));
        }
        if self.stop.load(Ordering::Acquire) {
            return Ok(reply(
                command,
                rejected("Camera control helper is stopping"),
            ));
        }
        if self
            .active
            .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
            .is_err()
        {
            return Ok(reply(
                command,
                rejected("Previous camera adjustment or cleanup is still active"),
            ));
        }
        let (tx, rx) = mpsc::channel();
        let deadline = Instant::now() + EXECUTION;
        if self
            .tx
            .try_send(Job {
                command: command.clone(),
                deadline,
                reply: tx,
            })
            .is_err()
        {
            return Ok(reply(
                command,
                uncertain("Camera control worker is unavailable"),
            ));
        }
        match rx.recv_timeout(EXECUTION + CLEANUP + Duration::from_millis(100)) {
            Ok(response) => Ok(response),
            Err(_) => Ok(reply(
                command,
                uncertain(
                    "Camera adjustment outcome is unknown; read controls before trying again",
                ),
            )),
        }
    }
    pub fn active_count(&self) -> usize {
        usize::from(self.active.load(Ordering::Acquire))
    }
    pub fn shutdown(&mut self) -> Result<()> {
        self.stop.store(true, Ordering::Release);
        let deadline = Instant::now() + CLEANUP;
        while self
            .worker
            .as_ref()
            .is_some_and(|worker| !worker.is_finished())
        {
            if Instant::now() >= deadline {
                return Err(Error::Unavailable(
                    "Camera control cleanup is pending; its owner remains retained".into(),
                ));
            }
            thread::sleep(Duration::from_millis(5));
        }
        if let Some(worker) = self.worker.take() {
            worker.join().map_err(|_| {
                Error::Unavailable("Camera control worker terminated unexpectedly".into())
            })?;
        }
        Ok(())
    }
}
impl Drop for ControlHelpers {
    fn drop(&mut self) {
        // On a stuck driver, detach the retained owner instead of blocking the
        // service thread forever. It keeps polling/reaping its already-killed child.
        let _ = self.shutdown();
    }
}
struct OwnedChild(ControlChild);
impl Drop for OwnedChild {
    fn drop(&mut self) {
        // This owner lives only on the dedicated worker. On unwinding it retains
        // responsibility until reaping, rather than abandoning a live child.
        let _ = self.0.process.kill();
        let _ = self.0.process.wait();
    }
}
fn wait_until(child: &mut dyn ControlProcess, deadline: Instant) -> Result<Option<ExitStatus>> {
    loop {
        if let Some(status) = child.try_wait()? {
            return Ok(Some(status));
        }
        if Instant::now() >= deadline {
            return Ok(None);
        }
        thread::sleep(Duration::from_millis(5));
    }
}
fn exchange(
    child: &mut ControlChild,
    command: &ControlCommand,
    deadline: Instant,
    stop: &AtomicBool,
) -> Result<ControlReply> {
    let mut input = child
        .stdin
        .take()
        .ok_or_else(|| Error::Protocol("Camera helper input is missing".into()))?;
    let mut output = child
        .stdout
        .take()
        .ok_or_else(|| Error::Protocol("Camera helper output is missing".into()))?;
    nonblocking(&input)?;
    nonblocking(&output)?;
    let mut body = serde_json::to_vec(command)?;
    body.push(b'\n');
    if body.len() > MAX_CONTROL_MESSAGE {
        return Err(Error::Protocol("Camera command exceeds size limits".into()));
    }
    DeadlineIo::new(&mut input, stop, Some(deadline)).write_all(&body)?;
    drop(input);
    let mut bytes = vec![];
    DeadlineIo::new(&mut output, stop, Some(deadline))
        .take((MAX_CONTROL_MESSAGE + 1) as u64)
        .read_to_end(&mut bytes)?;
    if bytes.len() > MAX_CONTROL_MESSAGE || bytes.last() != Some(&b'\n') {
        return Err(Error::Protocol(
            "Camera helper reply is incomplete or oversized".into(),
        ));
    }
    let response: ControlReply = serde_json::from_slice(&bytes)?;
    response.validate_for(command)?;
    if Instant::now() >= deadline {
        return Err(Error::Timeout);
    }
    let status = wait_until(&mut *child.process, deadline)?.ok_or(Error::Timeout)?;
    if !status.success() {
        return Err(Error::Unavailable(
            "Camera helper did not exit successfully".into(),
        ));
    }
    Ok(response)
}

/// Internal child entry point; no profile state or desktop initialization.
pub fn run() -> Result<()> {
    run_with_factory(
        |command| {
            let devices = crate::devices::discover(Path::new("/sys"));
            let mut matching = devices
                .iter()
                .filter(|d| d.id == command.device_id && d.kind == "CAMERA");
            let Some(device) = matching.next() else {
                return rejected("Selected camera is no longer connected");
            };
            if matching.next().is_some() {
                return rejected("Selected camera identity is ambiguous");
            }
            super::control::adjust_device(
                device,
                command.id,
                command.value,
                command.expected_current,
            )
        },
        super::helper::duplicate(0)?,
        super::helper::duplicate(1)?,
    )
}

/// Runs only in a dedicated owned child: applies process-wide limits before IO.
pub fn run_with_factory(
    factory: impl FnOnce(&ControlCommand) -> Adjustment,
    mut input: File,
    mut output: File,
) -> Result<()> {
    super::helper::harden()?;
    nonblocking(&input)?;
    nonblocking(&output)?;
    let stop = AtomicBool::new(false);
    let deadline = Instant::now() + EXECUTION;
    let mut bytes = vec![];
    DeadlineIo::new(&mut input, &stop, Some(deadline))
        .take((MAX_CONTROL_MESSAGE + 1) as u64)
        .read_to_end(&mut bytes)?;
    if bytes.len() > MAX_CONTROL_MESSAGE || bytes.last() != Some(&b'\n') {
        return Err(Error::Protocol(
            "Camera command is incomplete or oversized".into(),
        ));
    }
    let command: ControlCommand = serde_json::from_slice(&bytes)?;
    validate(&command)?;
    if Instant::now() >= deadline {
        return Err(Error::Timeout);
    }
    let outcome = factory(&command);
    let mut response = serde_json::to_vec(&reply(command, outcome))?;
    response.push(b'\n');
    if response.len() > MAX_CONTROL_MESSAGE {
        return Err(Error::Protocol(
            "Camera control metadata exceeds size limits".into(),
        ));
    }
    DeadlineIo::new(&mut output, &stop, Some(deadline)).write_all(&response)?;
    Ok(())
}
fn run_worker(
    factory: Arc<dyn ControlSourceFactory>,
    rx: mpsc::Receiver<Job>,
    active: Arc<AtomicBool>,
    stop: Arc<AtomicBool>,
) {
    let mut pending: Option<OwnedChild> = None;
    loop {
        if let Some(mut child) = pending.take() {
            if matches!(child.0.process.try_wait(), Ok(Some(_))) {
                active.store(false, Ordering::Release);
            } else {
                pending = Some(child);
                thread::sleep(Duration::from_millis(5));
                continue;
            }
        }
        if stop.load(Ordering::Acquire) {
            break;
        }
        let job = match rx.recv_timeout(Duration::from_millis(10)) {
            Ok(job) => job,
            Err(mpsc::RecvTimeoutError::Timeout) => continue,
            Err(mpsc::RecvTimeoutError::Disconnected) => break,
        };
        let mut child = match factory.spawn() {
            Ok(child) => OwnedChild(child),
            Err(error) => {
                active.store(false, Ordering::Release);
                let _ = job
                    .reply
                    .send(reply(job.command, rejected(error.to_string())));
                continue;
            }
        };
        let response = exchange(&mut child.0, &job.command, job.deadline, &stop);
        let _ = child.0.process.kill();
        let cleanup = wait_until(&mut *child.0.process, Instant::now() + CLEANUP);
        let outcome = if matches!(cleanup, Ok(Some(_))) {
            active.store(false, Ordering::Release);
            match response {
                Ok(response) => response.outcome,
                Err(error) => uncertain(error.to_string()),
            }
        } else {
            pending = Some(child);
            uncertain("Camera control cleanup is pending; read controls again after it completes")
        };
        let _ = job.reply.send(reply(job.command, outcome));
    }
}
