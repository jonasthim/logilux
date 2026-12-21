//! Owned, bounded camera reads and single-control adjustments.
use super::{
    control::Adjustment,
    native::{NativeStreamIo, PreviewInventory, PreviewResolution},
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
    pub connection: String,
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
        if let Adjustment::Verified {
            controls,
            previous,
            before,
        } = &self.outcome
        {
            let mut matching = controls.iter().filter(|c| c.id == command.id);
            if (*previous != command.expected_current && *previous != command.value)
                || !valid_metadata(controls)
                || !valid_metadata(before)
                || before.iter().filter(|c| c.id == command.id).count() != 1
                || !before
                    .iter()
                    .any(|c| c.id == command.id && c.current == Some(*previous))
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
        if let Adjustment::Uncertain {
            before: Some(controls),
            ..
        } = &self.outcome
            && (!valid_metadata(controls)
                || !controls
                    .iter()
                    .any(|c| c.id == command.id && c.current == Some(command.expected_current)))
        {
            return Err(Error::Protocol(
                "Camera helper reply did not verify the pre-write control values".into(),
            ));
        }
        Ok(())
    }
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct ReadCommand {
    pub device_id: String,
    pub intent: Uuid,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(tag = "status", rename_all = "snake_case")]
pub enum ReadOutcome {
    Verified {
        connection: String,
        controls: Vec<super::CameraControl>,
    },
    Rejected {
        message: String,
    },
    Disconnected,
    Uncertain {
        message: String,
    },
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ReadReply {
    pub command: ReadCommand,
    pub outcome: ReadOutcome,
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct ApplyGuard {
    pub connection: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expected: Option<Vec<(u32, i32)>>,
    #[serde(default)]
    pub require_mode_baseline: bool,
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct ApplyCommand {
    pub device_id: String,
    pub intent: Uuid,
    pub saved_controls: Vec<(u32, i32)>,
    pub guard: ApplyGuard,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(tag = "status", rename_all = "snake_case")]
pub enum ApplyOutcome {
    Verified {
        report: crate::devices::ApplyReport,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        controls: Vec<super::CameraControl>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        written: Vec<u32>,
    },
    Rejected {
        message: String,
    },
    Uncertain {
        message: String,
    },
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ApplyReply {
    pub command: ApplyCommand,
    pub outcome: ApplyOutcome,
}

impl ApplyReply {
    fn validate_for(&self, command: &ApplyCommand) -> Result<()> {
        if self.command != *command {
            return Err(Error::Protocol(
                "Camera helper reply belongs to another profile application".into(),
            ));
        }
        if let ApplyOutcome::Verified {
            report,
            controls,
            written,
        } = &self.outcome
            && (report.device_id != command.device_id
                || report.applied.len() > command.saved_controls.len()
                || !valid_metadata(controls)
                || written.iter().any(|id| {
                    !command
                        .saved_controls
                        .iter()
                        .any(|(requested, _)| id == requested)
                }))
        {
            return Err(Error::Protocol(
                "Invalid camera profile application results".into(),
            ));
        }
        Ok(())
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct FirmwareCommand {
    device_id: String,
    intent: Uuid,
    usb_instance: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FirmwareReply {
    command: FirmwareCommand,
    result: std::result::Result<[u8; 4], String>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct PreviewResolutionsCommand {
    device_id: String,
    intent: Uuid,
    resolution_inventory: bool,
    rate_resolution: Option<PreviewResolution>,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PreviewResolutionsReply {
    command: PreviewResolutionsCommand,
    result: std::result::Result<(String, PreviewInventory), String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(untagged)]
pub enum ControlOperation {
    Adjust(ControlCommand),
    Apply(ApplyCommand),
    Read(ReadCommand),
    Firmware(FirmwareCommand),
    PreviewResolutions(PreviewResolutionsCommand),
}
#[derive(Clone, Debug, Serialize)]
#[serde(untagged)]
pub enum ControlResult {
    Adjust(ControlReply),
    Apply(ApplyReply),
    Read(ReadReply),
    Firmware(FirmwareReply),
    PreviewResolutions(PreviewResolutionsReply),
}
pub(crate) fn valid_metadata(controls: &[super::CameraControl]) -> bool {
    controls.len() <= 512
        && controls
            .iter()
            .map(|c| c.id)
            .collect::<std::collections::BTreeSet<_>>()
            .len()
            == controls.len()
}
impl ReadReply {
    fn validate_for(&self, command: &ReadCommand) -> Result<()> {
        if self.command != *command {
            return Err(Error::Protocol(
                "Camera read reply belongs to another request".into(),
            ));
        }
        if let ReadOutcome::Verified {
            connection,
            controls,
        } = &self.outcome
            && (connection.is_empty() || connection.len() > 1024 || !valid_metadata(controls))
        {
            return Err(Error::Protocol(
                "Camera read metadata or connection is invalid".into(),
            ));
        }
        Ok(())
    }
}
fn valid_values(values: &[(u32, i32)]) -> bool {
    values.len() <= 512
        && values
            .iter()
            .map(|(id, _)| id)
            .collect::<std::collections::BTreeSet<_>>()
            .len()
            == values.len()
}
impl ControlOperation {
    fn validate(&self) -> Result<()> {
        match self {
            Self::Adjust(command) => validate(command),
            Self::Apply(command) => {
                if command.device_id.is_empty()
                    || command.device_id.len() > 4096
                    || command.intent.is_nil()
                    || !valid_values(&command.saved_controls)
                    || command.guard.connection.is_empty()
                    || command.guard.connection.len() > 1024
                    || command
                        .guard
                        .expected
                        .as_ref()
                        .map_or(command.guard.require_mode_baseline, |expected| {
                            !valid_values(expected)
                        })
                {
                    return Err(Error::Protocol(
                        "Invalid saved camera settings request".into(),
                    ));
                }
                Ok(())
            }
            Self::Firmware(command) => {
                if command.device_id.is_empty()
                    || command.device_id.len() > 4096
                    || command.intent.is_nil()
                    || command.usb_instance.is_empty()
                    || command.usb_instance.len() > 1024
                {
                    return Err(Error::Protocol("Invalid camera firmware request".into()));
                }
                Ok(())
            }
            Self::PreviewResolutions(command) => {
                if command.device_id.is_empty()
                    || command.device_id.len() > 4096
                    || command.intent.is_nil()
                    || !command.resolution_inventory
                    || command
                        .rate_resolution
                        .is_some_and(|resolution| resolution.validate().is_err())
                {
                    return Err(Error::Protocol(
                        "Invalid camera preview resolution request".into(),
                    ));
                }
                Ok(())
            }
            Self::Read(command) => {
                if command.device_id.is_empty()
                    || command.device_id.len() > 4096
                    || command.intent.is_nil()
                {
                    Err(Error::Protocol(
                        "Choose a connected camera and a new read intent".into(),
                    ))
                } else {
                    Ok(())
                }
            }
        }
    }
    fn failed(&self, message: impl Into<String>, unknown: bool) -> ControlResult {
        let message = message.into();
        match self {
            Self::Adjust(command) => ControlResult::Adjust(reply(
                command.clone(),
                if unknown {
                    uncertain(message)
                } else {
                    rejected(message)
                },
            )),
            Self::Apply(command) => ControlResult::Apply(ApplyReply {
                command: command.clone(),
                outcome: if unknown {
                    ApplyOutcome::Uncertain { message }
                } else {
                    ApplyOutcome::Rejected { message }
                },
            }),
            Self::Firmware(command) => ControlResult::Firmware(FirmwareReply {
                command: command.clone(),
                result: Err(message),
            }),
            Self::PreviewResolutions(command) => {
                ControlResult::PreviewResolutions(PreviewResolutionsReply {
                    command: command.clone(),
                    result: Err(message),
                })
            }
            Self::Read(command) => ControlResult::Read(ReadReply {
                command: command.clone(),
                outcome: if unknown {
                    ReadOutcome::Uncertain { message }
                } else {
                    ReadOutcome::Rejected { message }
                },
            }),
        }
    }
}
impl ControlResult {
    fn validate_for(&self, operation: &ControlOperation) -> Result<()> {
        match (self, operation) {
            (Self::Adjust(reply), ControlOperation::Adjust(command)) => reply.validate_for(command),
            (Self::Read(reply), ControlOperation::Read(command)) => reply.validate_for(command),
            (Self::Firmware(reply), ControlOperation::Firmware(command))
                if reply.command == *command =>
            {
                Ok(())
            }
            (Self::Apply(reply), ControlOperation::Apply(command)) => reply.validate_for(command),
            (Self::PreviewResolutions(reply), ControlOperation::PreviewResolutions(command))
                if reply.command == *command =>
            {
                if let Ok((connection, inventory)) = &reply.result
                    && (connection.is_empty()
                        || connection.len() > 1024
                        || !inventory.valid_for(command.rate_resolution))
                {
                    return Err(Error::Protocol(
                        "Invalid camera preview resolution inventory".into(),
                    ));
                }
                Ok(())
            }
            _ => Err(Error::Protocol(
                "Camera reply belongs to another operation".into(),
            )),
        }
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
    operation: ControlOperation,
    deadline: Instant,
    reply: mpsc::Sender<ControlResult>,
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
        before: None,
        message: message.into(),
    }
}
fn rejected(message: impl Into<String>) -> Adjustment {
    Adjustment::Rejected {
        message: message.into(),
    }
}
fn validate(command: &ControlCommand) -> Result<()> {
    if command.device_id.is_empty()
        || command.device_id.len() > 4096
        || command.intent.is_nil()
        || command.connection.is_empty()
        || command.connection.len() > 1024
    {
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
        match self.submit(ControlOperation::Adjust(command))? {
            ControlResult::Adjust(reply) => Ok(reply),
            _ => Err(Error::Protocol("Unexpected camera adjustment reply".into())),
        }
    }
    pub fn read(&mut self, device_id: &str) -> Result<(String, Vec<super::CameraControl>)> {
        let result = self.submit(ControlOperation::Read(ReadCommand {
            device_id: device_id.into(),
            intent: Uuid::new_v4(),
        }))?;
        match result {
            ControlResult::Read(ReadReply {
                outcome:
                    ReadOutcome::Verified {
                        connection,
                        controls,
                    },
                ..
            }) => Ok((connection, controls)),
            ControlResult::Read(ReadReply {
                outcome: ReadOutcome::Rejected { message } | ReadOutcome::Uncertain { message },
                ..
            }) => Err(Error::Unavailable(message)),
            ControlResult::Read(ReadReply {
                outcome: ReadOutcome::Disconnected,
                ..
            }) => Err(Error::Unavailable(
                "Selected camera is no longer connected".into(),
            )),
            _ => Err(Error::Protocol("Unexpected camera read reply".into())),
        }
    }
    pub(crate) fn read_firmware(
        &mut self,
        device_id: &str,
        usb_instance: String,
    ) -> Result<[u8; 4]> {
        let response = self.submit(ControlOperation::Firmware(FirmwareCommand {
            device_id: device_id.into(),
            intent: Uuid::new_v4(),
            usb_instance,
        }))?;
        let ControlResult::Firmware(reply) = response else {
            return Err(Error::Protocol("Unexpected camera firmware reply".into()));
        };
        reply.result.map_err(Error::Unavailable)
    }

    pub(crate) fn read_preview_resolutions(
        &mut self,
        device_id: &str,
        rate_resolution: Option<PreviewResolution>,
    ) -> Result<(String, PreviewInventory)> {
        let response = self.submit(ControlOperation::PreviewResolutions(
            PreviewResolutionsCommand {
                device_id: device_id.into(),
                intent: Uuid::new_v4(),
                resolution_inventory: true,
                rate_resolution,
            },
        ))?;
        let ControlResult::PreviewResolutions(reply) = response else {
            return Err(Error::Protocol(
                "Unexpected camera preview resolution reply".into(),
            ));
        };
        reply.result.map_err(Error::Unavailable)
    }

    pub fn apply(
        &mut self,
        device_id: &str,
        connection: String,
        saved_controls: &std::collections::BTreeMap<u32, i32>,
    ) -> Result<crate::devices::ApplyReport> {
        let result = self.submit(ControlOperation::Apply(ApplyCommand {
            device_id: device_id.into(),
            intent: Uuid::new_v4(),
            saved_controls: saved_controls
                .iter()
                .map(|(&id, &value)| (id, value))
                .collect(),
            guard: ApplyGuard {
                connection,
                expected: None,
                require_mode_baseline: false,
            },
        }))?;
        let ControlResult::Apply(reply) = result else {
            return Err(Error::Protocol(
                "Unexpected camera profile application reply".into(),
            ));
        };
        match reply.outcome {
            ApplyOutcome::Verified { report, .. } => Ok(report),
            ApplyOutcome::Rejected { message } => Err(Error::Unavailable(message)),
            ApplyOutcome::Uncertain { message } => Err(Error::Unavailable(format!(
                "Camera application outcome is uncertain. Refresh controls before retrying. {message}"
            ))),
        }
    }

    pub(super) fn begin(
        &mut self,
        operation: &ControlOperation,
    ) -> Result<mpsc::Receiver<ControlResult>> {
        operation.validate()?;
        if self.stop.load(Ordering::Acquire) {
            return Err(Error::Unavailable(
                "Camera control helper is stopping".into(),
            ));
        }
        if self
            .active
            .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
            .is_err()
        {
            return Err(Error::Unavailable(
                "Previous camera operation or cleanup is still active".into(),
            ));
        }
        let (tx, rx) = mpsc::channel();
        if self
            .tx
            .try_send(Job {
                operation: operation.clone(),
                deadline: Instant::now() + EXECUTION,
                reply: tx,
            })
            .is_err()
        {
            self.active.store(false, Ordering::Release);
            return Err(Error::Unavailable(
                "Camera control worker is unavailable".into(),
            ));
        }
        Ok(rx)
    }

    fn submit(&mut self, operation: ControlOperation) -> Result<ControlResult> {
        let reply = match self.begin(&operation) {
            Ok(reply) => reply,
            Err(error) => return Ok(operation.failed(error.to_string(), false)),
        };
        Ok(
            match reply.recv_timeout(EXECUTION + CLEANUP + Duration::from_millis(100)) {
                Ok(response) => response,
                Err(_) => operation.failed(
                    "Camera operation outcome is unknown; read controls before trying again",
                    true,
                ),
            },
        )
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
        if Instant::now() >= deadline {
            return Ok(None);
        }
        let status = child.try_wait()?;
        if Instant::now() >= deadline {
            return Ok(None);
        }
        if status.is_some() {
            return Ok(status);
        }
        thread::sleep(Duration::from_millis(5));
    }
}
fn exchange(
    child: &mut ControlChild,
    operation: &ControlOperation,
    deadline: Instant,
    stop: &AtomicBool,
) -> Result<ControlResult> {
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
    let mut body = serde_json::to_vec(operation)?;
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
    let response = match operation {
        ControlOperation::Adjust(_) => ControlResult::Adjust(serde_json::from_slice(&bytes)?),
        ControlOperation::Apply(_) => ControlResult::Apply(serde_json::from_slice(&bytes)?),
        ControlOperation::Read(_) => ControlResult::Read(serde_json::from_slice(&bytes)?),
        ControlOperation::Firmware(_) => ControlResult::Firmware(serde_json::from_slice(&bytes)?),
        ControlOperation::PreviewResolutions(_) => {
            ControlResult::PreviewResolutions(serde_json::from_slice(&bytes)?)
        }
    };
    response.validate_for(operation)?;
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

pub(crate) fn selected_camera(
    devices: &[crate::devices::Device],
    id: &str,
) -> Result<crate::devices::Device> {
    let mut matching = devices.iter().filter(|d| d.id == id);
    let device = matching
        .next()
        .ok_or_else(|| Error::Unavailable("Selected camera is no longer connected".into()))?;
    if device.kind != "CAMERA" || matching.next().is_some() {
        return Err(Error::Unavailable(
            "Selected camera identity is unavailable or ambiguous".into(),
        ));
    }
    Ok(device.clone())
}
/// Internal child entry point; no profile state or desktop initialization.
pub fn run() -> Result<()> {
    run_with_factory(
        |operation| {
            let devices = crate::devices::discover(Path::new("/sys"));
            match operation {
                ControlOperation::Adjust(command) => {
                    let outcome = match selected_camera(&devices, &command.device_id) {
                        Ok(device) => super::control::adjust_device(
                            &device,
                            &command.connection,
                            command.id,
                            command.value,
                            command.expected_current,
                        ),
                        Err(error) => rejected(error.to_string()),
                    };
                    ControlResult::Adjust(reply(command.clone(), outcome))
                }
                ControlOperation::Apply(command) => {
                    let outcome = match selected_camera(&devices, &command.device_id) {
                        Ok(device) => super::control::apply_saved(
                            &device,
                            &command.saved_controls.iter().copied().collect(),
                            Some(&command.guard),
                        ),
                        Err(error) => ApplyOutcome::Rejected {
                            message: error.to_string(),
                        },
                    };
                    ControlResult::Apply(ApplyReply {
                        command: command.clone(),
                        outcome,
                    })
                }
                ControlOperation::Firmware(command) => {
                    let result = selected_camera(&devices, &command.device_id)
                        .and_then(|device| super::read_firmware(&device, &command.usb_instance))
                        .map_err(|error| error.to_string());
                    ControlResult::Firmware(FirmwareReply {
                        command: command.clone(),
                        result,
                    })
                }
                ControlOperation::PreviewResolutions(command) => {
                    let result = selected_camera(&devices, &command.device_id)
                        .and_then(|device| {
                            NativeStreamIo::read_preview_inventory(&device, command.rate_resolution)
                        })
                        .map_err(|error| error.to_string());
                    ControlResult::PreviewResolutions(PreviewResolutionsReply {
                        command: command.clone(),
                        result,
                    })
                }
                ControlOperation::Read(command) => {
                    let outcome = match selected_camera(&devices, &command.device_id)
                        .and_then(|device| super::read_device(&device))
                    {
                        Ok((connection, controls)) => ReadOutcome::Verified {
                            connection,
                            controls,
                        },
                        Err(_) if !devices.iter().any(|d| d.id == command.device_id) => {
                            ReadOutcome::Disconnected
                        }
                        Err(error) => ReadOutcome::Rejected {
                            message: error.to_string(),
                        },
                    };
                    ControlResult::Read(ReadReply {
                        command: command.clone(),
                        outcome,
                    })
                }
            }
        },
        super::helper::duplicate(0)?,
        super::helper::duplicate(1)?,
    )
}

/// Runs only in a dedicated owned child: applies process-wide limits before IO.
pub fn run_with_factory(
    factory: impl FnOnce(&ControlOperation) -> ControlResult,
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
    let operation: ControlOperation = serde_json::from_slice(&bytes)?;
    operation.validate()?;
    if Instant::now() >= deadline {
        return Err(Error::Timeout);
    }
    let outcome = factory(&operation);
    outcome.validate_for(&operation)?;
    let mut response = serde_json::to_vec(&outcome)?;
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
                    .send(job.operation.failed(error.to_string(), false));
                continue;
            }
        };
        let response = exchange(&mut child.0, &job.operation, job.deadline, &stop);
        let _ = child.0.process.kill();
        let cleanup = wait_until(&mut *child.0.process, Instant::now() + CLEANUP);
        let outcome = if matches!(cleanup, Ok(Some(_))) {
            active.store(false, Ordering::Release);
            match response {
                Ok(response) => response,
                Err(error) => job.operation.failed(error.to_string(), true),
            }
        } else {
            pending = Some(child);
            job.operation.failed(
                "Camera control cleanup is pending; read controls again after it completes",
                true,
            )
        };
        let _ = job.reply.send(outcome);
    }
}
