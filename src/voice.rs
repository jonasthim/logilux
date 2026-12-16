//! Explicitly started, independent Rust microphone processing over PipeWire.
#[doc(hidden)]
pub mod direct_journal;
mod in_place;
pub(crate) use in_place::DirectCleanup;
#[path = "voice/legacy.rs"]
mod legacy;
#[path = "voice/processing.rs"]
mod processing;
use crate::{
    audio_update,
    dsp::{VoiceConfig, VoiceStream, character::CharacterVoice},
    error::{Error, Result},
};
use serde::{Deserialize, Serialize};
use std::{
    fs,
    io::{Read, Write},
    os::{
        fd::{AsRawFd, OwnedFd},
        unix::{
            fs::{FileTypeExt, MetadataExt},
            net::UnixStream,
            process::CommandExt,
        },
    },
    path::{Path, PathBuf},
    process::{Child, ChildStdin, Command, Stdio},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
        mpsc::{self, SyncSender},
    },
    thread::JoinHandle,
    time::{Duration, Instant},
};

/// Maximum wait for the direct microphone helper to confirm graph retirement.
#[doc(hidden)]
pub const MICROPHONE_RETIREMENT_WINDOW: Duration = Duration::from_millis(1500);

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct VoiceStatus {
    pub phase: String,
    pub input: String,
    pub output: String,
    pub frames: u64,
    pub peak: f32,
    #[serde(default)]
    pub in_place: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub in_place_meter: bool,
    #[serde(default)]
    pub effects_bypassed: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub applied_character: Option<CharacterVoice>,
    #[serde(default)]
    pub started_without_direct_policy: bool,
    pub error: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub followed_profile: Option<VoiceProfile>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub settings: Option<VoiceSettingsStatus>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct VoiceSettingsStatus {
    pub profile_id: uuid::Uuid,
    pub device_id: String,
    pub revision: u64,
    pub update_pending: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub automatic_source_serial: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub selected_source_serial: Option<u64>,
}

impl VoiceStatus {
    fn clear_direct_level(&mut self) {
        self.in_place_meter = false;
        self.frames = 0;
        self.peak = 0.;
    }

    pub(crate) fn running(&self) -> bool {
        matches!(
            self.phase.as_str(),
            "Processing" | "Waiting for audio" | MICROPHONE_ACTIVITY_UNKNOWN
        )
    }
}

pub const MIC_POLICY: &str = concat!("MIC_POLICY ", env!("CARGO_PKG_VERSION"), " 2");
pub(crate) const MICROPHONE_ACTIVITY_UNKNOWN: &str = "Activity unknown";
pub const MICROPHONE_ACTIVITY_QUERY: u8 = b'?';
#[doc(hidden)]
pub const MICROPHONE_VERIFY_QUERY: u8 = b'!';
#[doc(hidden)]
pub const MICROPHONE_UPDATE_UNCHANGED: &str = "Unchanged: ";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum MicrophoneActivity {
    Idle,
    Processing,
    GraphMissing,
    PolicyReplaced,
    TimedOut,
}

const VIRTUAL_INPUT_REQUIRED: &str =
    "This input uses the virtual microphone. Stop the current processor before switching inputs.";

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct VoiceProfile {
    pub id: uuid::Uuid,
    pub revision: u64,
}

#[derive(PartialEq)]
pub(crate) struct FollowVoice {
    pub profile: VoiceProfile,
    pub config: VoiceConfig,
}

pub(crate) struct SessionJob(SessionRoute);

enum SessionRoute {
    Virtual(Box<VoiceJob>),
    InPlace(Box<in_place::Job>),
}

impl SessionJob {
    pub(crate) fn start_verified(
        state: &Path,
        source: &str,
        config: &VoiceConfig,
        helper: &Path,
        verify: impl FnOnce(&[serde_json::Value]) -> Result<()>,
        pending_cleanup: &mut Vec<DirectCleanup>,
    ) -> Result<Self> {
        let mut deadline = Instant::now() + Duration::from_secs(4);
        let input = selected_input(source, deadline, verify)?;
        let availability = if input.monitor {
            in_place::Availability::Unsupported
        } else {
            in_place::availability(helper, &input, config, deadline, &AtomicBool::new(false))?
        };
        if let in_place::Availability::Ready(readback) = availability {
            match in_place::Job::start(
                helper,
                input.clone(),
                config,
                readback,
                deadline,
                pending_cleanup,
                Some(state),
            ) {
                Ok(job) => return Ok(Self(SessionRoute::InPlace(Box::new(job)))),
                // PipeWire may still have the preceding package's DSP
                // loaded. Fall back only after the trial lease is retired.
                Err(Error::Unavailable(_) | Error::Timeout)
                    if readback == in_place::Readback::Dsp && pending_cleanup.is_empty() =>
                {
                    deadline = Instant::now() + Duration::from_secs(4);
                }
                Err(error) => return Err(error),
            }
        }
        Ok(Self(SessionRoute::Virtual(Box::new(
            VoiceJob::start_resolved(
                state,
                input,
                config,
                helper,
                deadline,
                availability == in_place::Availability::PolicyMissing,
            )?,
        ))))
    }

    pub(crate) fn restart_verified(
        &mut self,
        source: &str,
        config: &VoiceConfig,
        verify: impl FnOnce(&[serde_json::Value]) -> Result<()>,
    ) -> Result<()> {
        match &mut self.0 {
            SessionRoute::Virtual(job) => job.restart_verified(source, config, verify),
            SessionRoute::InPlace(job) => {
                let input =
                    selected_input(source, Instant::now() + Duration::from_secs(1), verify)?;
                if input.monitor {
                    return Err(Error::Unavailable(VIRTUAL_INPUT_REQUIRED.into()));
                }
                job.restart(input, config)
            }
        }
    }

    pub(crate) fn baseline_config(&self) -> &VoiceConfig {
        match &self.0 {
            SessionRoute::Virtual(job) => &job.baseline_config,
            SessionRoute::InPlace(job) => job.baseline_config(),
        }
    }

    pub(crate) fn follow_profile(&mut self, desired: Option<FollowVoice>, now: Instant) {
        match &mut self.0 {
            SessionRoute::Virtual(job) => job.follow_profile(desired, now),
            SessionRoute::InPlace(job) => job.follow_profile(desired, now),
        }
    }

    pub(crate) fn follow_error(&self) -> Option<&str> {
        match &self.0 {
            SessionRoute::Virtual(job) => job.follow_error(),
            SessionRoute::InPlace(job) => job.follow_error(),
        }
    }

    pub(crate) fn status(&self) -> VoiceStatus {
        match &self.0 {
            SessionRoute::Virtual(job) => job.status(),
            SessionRoute::InPlace(job) => job.status(),
        }
    }

    pub(crate) fn is_finished(&self) -> bool {
        match &self.0 {
            SessionRoute::Virtual(job) => job.is_finished(),
            SessionRoute::InPlace(job) => job.is_finished(),
        }
    }

    pub(crate) fn stop(self) -> (VoiceStatus, Vec<DirectCleanup>) {
        match self.0 {
            SessionRoute::Virtual(job) => (job.stop(), Vec::new()),
            SessionRoute::InPlace(job) => job.stop(),
        }
    }
}

fn quote(value: &str) -> Result<String> {
    if value.chars().any(char::is_control) {
        return Err(Error::Protocol("Invalid audio path".into()));
    }
    Ok(format!(
        "\"{}\"",
        value.replace('\\', "\\\\").replace('"', "\\\"")
    ))
}
fn control(args: &[&str], deadline: Instant) -> Result<Vec<u8>> {
    let mut command = Command::new("pactl");
    command.args(args);
    crate::playback::process::output(command, deadline, &AtomicBool::new(false))
}
fn inventory_until(deadline: Instant) -> Result<Vec<serde_json::Value>> {
    Ok(serde_json::from_slice(&control(
        &["--format=json", "list", "sources"],
        deadline,
    )?)?)
}
struct CaptureCreator {
    retire: mpsc::Sender<()>,
    worker: JoinHandle<()>,
}
struct Capture {
    child: Child,
    creator: Option<CaptureCreator>,
    stopped: bool,
}
impl Capture {
    fn spawn(mut command: Command, deadline: Instant) -> Result<Self> {
        if Instant::now() >= deadline {
            return Err(Error::Timeout);
        }
        command.process_group(0);
        let parent = unsafe { libc::getpid() };
        // Linux follows the creating thread's lifetime. Keep that thread alive
        // while the caller warms a replacement and the PCM worker drains its
        // previous capture. Only async-signal-safe syscalls run after fork.
        unsafe {
            command.pre_exec(move || {
                if libc::prctl(libc::PR_SET_PDEATHSIG, libc::SIGKILL) < 0 {
                    return Err(std::io::Error::last_os_error());
                }
                if libc::getppid() != parent {
                    libc::_exit(1);
                }
                Ok(())
            });
        }
        let (send, receive) = mpsc::sync_channel(0);
        let (retire, retired) = mpsc::channel();
        let worker = std::thread::Builder::new()
            .name("logilux-capture-owner".into())
            .spawn(move || match command.spawn() {
                Ok(child) => {
                    if let Err(mpsc::SendError(Ok(mut child))) = send.send(Ok(child)) {
                        unsafe {
                            libc::kill(-(child.id() as i32), libc::SIGKILL);
                        }
                        let _ = child.wait();
                        return;
                    }
                    let _ = retired.recv();
                }
                Err(error) => {
                    let _ = send.send(Err(error));
                }
            })?;
        match receive.recv_timeout(deadline.saturating_duration_since(Instant::now())) {
            Ok(Ok(child)) => Ok(Self {
                child,
                creator: Some(CaptureCreator { retire, worker }),
                stopped: false,
            }),
            Ok(Err(error)) => {
                let _ = worker.join();
                Err(Error::Unavailable(format!(
                    "Native capture helper could not start: {error}"
                )))
            }
            Err(_) => {
                // Dropping the rendezvous and retirement sender makes the owner
                // reap any child whose exec completes after this deadline.
                drop(receive);
                drop(retire);
                Err(Error::Timeout)
            }
        }
    }
    fn stop(&mut self) {
        if self.stopped {
            return;
        }
        self.stopped = true;
        // Keep the leader unreaped until its group has been killed. This also
        // retires inherited pipe writers when the direct helper exited first.
        unsafe {
            libc::kill(-(self.child.id() as i32), libc::SIGKILL);
        }
        let _ = self.child.wait();
        if let Some(owner) = self.creator.take() {
            drop(owner.retire);
            let _ = owner.worker.join();
        }
    }
}
impl Drop for Capture {
    fn drop(&mut self) {
        self.stop();
    }
}
pub(crate) struct CaptureStream {
    capture: Capture,
    pub(crate) reader: std::fs::File,
    errors: Option<JoinHandle<String>>,
}
impl CaptureStream {
    pub(crate) fn ensure_live(&mut self) -> Result<()> {
        if self.capture.stopped || crate::playback::process::exited(self.capture.child.id())? {
            return Err(Error::Unavailable("Native audio helper has ended".into()));
        }
        let mut fd = libc::pollfd {
            fd: self.reader.as_raw_fd(),
            events: libc::POLLIN,
            revents: 0,
        };
        // SAFETY: fd is a valid single pollfd for the owned capture pipe.
        if unsafe { libc::poll(&mut fd, 1, 0) } < 0 {
            return Err(std::io::Error::last_os_error().into());
        }
        if fd.revents & (libc::POLLERR | libc::POLLHUP | libc::POLLNVAL) != 0 {
            return Err(Error::Unavailable(
                "Native audio helper has disconnected".into(),
            ));
        }
        Ok(())
    }
    #[cfg(test)]
    fn wait_for_pcm(&mut self) -> Result<()> {
        self.wait_for_pcm_until(Instant::now() + Duration::from_secs(1))
    }
    fn wait_for_pcm_until(&mut self, deadline: Instant) -> Result<()> {
        let cancelled = AtomicBool::new(false);
        loop {
            self.ensure_live()?;
            ready(&self.reader, libc::POLLIN, &cancelled, &cancelled, deadline)?;
            self.ensure_live()?;
            let mut available: libc::c_int = 0;
            // SAFETY: FIONREAD writes one int for this live capture pipe. Peeking
            // at its byte count preserves every PCM frame for the processor.
            if unsafe { libc::ioctl(self.reader.as_raw_fd(), libc::FIONREAD, &mut available) } < 0 {
                return Err(std::io::Error::last_os_error().into());
            }
            if available >= 4 {
                return Ok(());
            }
            std::thread::sleep(Duration::from_millis(5));
        }
    }
    pub(crate) fn finish(&mut self) -> String {
        self.capture.stop();
        self.errors
            .take()
            .map(|thread| {
                thread
                    .join()
                    .unwrap_or_else(|_| "Capture error reader failed".into())
            })
            .unwrap_or_default()
    }
}
impl Drop for CaptureStream {
    fn drop(&mut self) {
        let _ = self.finish();
    }
}
fn selected_input(
    source: &str,
    deadline: Instant,
    verify: impl FnOnce(&[serde_json::Value]) -> Result<()>,
) -> Result<crate::capture::SourceTarget> {
    crate::capture::SourceTarget::from_pactl_verified(
        &control(&["--format=json", "list", "sources"], deadline)?,
        source,
        verify,
    )
}

struct Replacement {
    capture: CaptureStream,
    processor: VoiceStream,
    input: String,
    reply: SyncSender<Result<()>>,
}
impl CaptureStream {
    fn start(
        input: &crate::capture::SourceTarget,
        helper: &Path,
        deadline: Instant,
    ) -> Result<Self> {
        let mut command = Command::new(helper);
        command.args(["capture", &serde_json::json!({"target":input,"name":format!("logilux_capture_{}",uuid::Uuid::new_v4().simple())}).to_string()])
            .stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
        Self::from_command(command, deadline)
    }
    fn from_command(command: Command, deadline: Instant) -> Result<Self> {
        Self::spawn(command, None, deadline, &AtomicBool::new(false))
    }
    pub(crate) fn playback_monitor(
        input: &crate::capture::SourceTarget,
        helper: &Path,
        deadline: Instant,
        cancel: &AtomicBool,
    ) -> Result<Self> {
        // A 2048-frame 7.1 period occupies 64 KiB. Use a socket pair for the
        // helper handoff so it can buffer an entire period on small-pipe hosts.
        let (reader, writer) = UnixStream::pair()?;
        let name = format!("logilux_playback_monitor_{}", uuid::Uuid::new_v4().simple());
        let mut command = Command::new(helper);
        command
            .args([
                "capture",
                &serde_json::json!({"target":input,"name":name,"preserve_channels":true})
                    .to_string(),
            ])
            .stdin(Stdio::null())
            .stdout(Stdio::from(OwnedFd::from(writer)))
            .stderr(Stdio::piped());
        Self::spawn(
            command,
            Some(OwnedFd::from(reader).into()),
            deadline,
            cancel,
        )
    }
    fn spawn(
        command: Command,
        reader: Option<std::fs::File>,
        deadline: Instant,
        cancel: &AtomicBool,
    ) -> Result<Self> {
        let mut capture = Capture::spawn(command, deadline)?;
        let reader = reader.unwrap_or_else(|| {
            OwnedFd::from(capture.child.stdout.take().expect("piped capture")).into()
        });
        let errors = capture.child.stderr.take().expect("piped errors");
        let error_reader = std::thread::spawn(move || {
            let mut bytes = Vec::new();
            let _ = errors.take(4096).read_to_end(&mut bytes);
            String::from_utf8_lossy(&bytes).trim().to_owned()
        });
        let mut stream = Self {
            capture,
            reader,
            errors: Some(error_reader),
        };
        let flags = unsafe { libc::fcntl(stream.reader.as_raw_fd(), libc::F_GETFL) };
        if flags < 0
            || unsafe {
                libc::fcntl(
                    stream.reader.as_raw_fd(),
                    libc::F_SETFL,
                    flags | libc::O_NONBLOCK,
                )
            } < 0
        {
            return Err(std::io::Error::last_os_error().into());
        }
        if let Err(error) = stream.wait_acknowledgement(deadline, cancel) {
            let details = stream.finish();
            return Err(if details.is_empty() {
                error
            } else {
                Error::Unavailable(format!("{error}: {details}"))
            });
        }
        Ok(stream)
    }
    fn wait_acknowledgement(&mut self, deadline: Instant, cancel: &AtomicBool) -> Result<()> {
        let expected = crate::playback::HELPER_READY.as_bytes();
        let mut bytes = vec![0; expected.len()];
        let mut used = 0;
        while used < bytes.len() {
            self.ensure_live()?;
            if !ready(&self.reader, libc::POLLIN, cancel, cancel, deadline)? {
                return Err(Error::Unavailable("Native capture setup cancelled".into()));
            }
            self.ensure_live()?;
            match self.reader.read(&mut bytes[used..]) {
                Ok(0) => {
                    return Err(Error::Unavailable(
                        "Native audio helper ended before readiness".into(),
                    ));
                }
                Ok(n) => used += n,
                Err(error)
                    if matches!(
                        error.kind(),
                        std::io::ErrorKind::WouldBlock | std::io::ErrorKind::Interrupted
                    ) =>
                {
                    continue;
                }
                Err(error) => return Err(error.into()),
            }
            if !expected.starts_with(&bytes[..used]) {
                return Err(Error::Protocol("Native audio helper version/protocol does not match; reinstall the app and helper together".into()));
            }
        }
        self.ensure_live()
    }
}

struct SourceStream {
    stream: CaptureStream,
    writer: ChildStdin,
}
impl SourceStream {
    fn start(name: &str, helper: &Path, deadline: Instant) -> Result<Self> {
        let mut command = Command::new(helper);
        command
            .args(["source", &serde_json::json!({"name":name}).to_string()])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        let mut stream = CaptureStream::from_command(command, deadline)?;
        let writer = stream
            .capture
            .child
            .stdin
            .take()
            .expect("piped source input");
        let flags = unsafe { libc::fcntl(writer.as_raw_fd(), libc::F_GETFL) };
        if flags < 0
            || unsafe { libc::fcntl(writer.as_raw_fd(), libc::F_SETFL, flags | libc::O_NONBLOCK) }
                < 0
        {
            return Err(std::io::Error::last_os_error().into());
        }
        stream.ensure_live()?;
        Ok(Self { stream, writer })
    }
}

fn replace_capture(
    capture: &mut CaptureStream,
    processor: &mut VoiceStream,
    status: &Mutex<VoiceStatus>,
    mut replacement: Replacement,
) -> bool {
    if let Err(error) = replacement.capture.ensure_live() {
        let _ = replacement.reply.send(Err(error));
        return false;
    }
    let old_capture = std::mem::replace(capture, replacement.capture);
    let old_processor = std::mem::replace(processor, replacement.processor);
    let old_status = status.lock().ok().map(|mut status| {
        let previous = status.clone();
        status.input = replacement.input;
        status.phase = "Waiting for audio".into();
        status.error = None;
        status.frames = 0;
        status.peak = 0.;
        status.effects_bypassed = processor.effects_bypassed();
        status.applied_character = Some(processor.applied_character());
        status.followed_profile = None;
        previous
    });
    // The caller must receive the acknowledgement before the old
    // capture is retired. A timed-out/dropped caller rolls back.
    if replacement.reply.send(Ok(())).is_err() {
        *capture = old_capture;
        *processor = old_processor;
        if let Some(previous) = old_status
            && let Ok(mut status) = status.lock()
        {
            *status = previous;
        }
        return false;
    }
    true
}
pub fn recover_orphans(state: &Path) -> Result<()> {
    recover_orphans_until(state, Instant::now() + Duration::from_secs(2))
}
fn recover_orphans_until(state: &Path, deadline: Instant) -> Result<()> {
    let state = fs::canonicalize(state)?;
    let mut paths = std::collections::BTreeSet::new();
    for entry in fs::read_dir(&state)? {
        let entry = entry?;
        let name = entry.file_name().to_string_lossy().to_string();
        if entry.file_type()?.is_fifo()
            && let Some(id) = name
                .strip_prefix("microphone-")
                .and_then(|n| n.strip_suffix(".fifo"))
            && id.len() == 32
            && id.bytes().all(|b| b.is_ascii_hexdigit())
        {
            paths.insert(entry.path());
        }
    }
    if paths.is_empty() {
        return Ok(());
    }
    for path in paths {
        legacy::cleanup(&path, deadline)?;
    }

    Ok(())
}

pub struct VoiceJob {
    cancel: Arc<AtomicBool>,
    interrupt: Arc<AtomicBool>,
    updates: SyncSender<Replacement>,
    switches: SyncSender<audio_update::Update<processing::Switch>>,
    status: Arc<Mutex<VoiceStatus>>,
    worker: Option<JoinHandle<()>>,
    helper: PathBuf,
    baseline_config: VoiceConfig,
    follow: audio_update::FollowState<FollowVoice>,
}
impl VoiceJob {
    pub fn start(state: &Path, source: &str, config: &VoiceConfig) -> Result<Self> {
        Self::start_with_helper(
            state,
            source,
            config,
            &crate::playback::audio_helper_path()?,
        )
    }
    /// Embedded callers supply the installed helper; desktop builds keep it
    /// beside the main executable. All setup reserves its final second for rollback.
    pub fn start_with_helper(
        state: &Path,
        source: &str,
        config: &VoiceConfig,
        helper: &Path,
    ) -> Result<Self> {
        Self::start_verified(state, source, config, helper, |_| Ok(()))
    }

    pub(crate) fn start_verified(
        state: &Path,
        source: &str,
        config: &VoiceConfig,
        helper: &Path,
        verify: impl FnOnce(&[serde_json::Value]) -> Result<()>,
    ) -> Result<Self> {
        let setup_end = Instant::now() + Duration::from_secs(4);
        let input = selected_input(source, setup_end, verify)?;
        Self::start_resolved(state, input, config, helper, setup_end, false)
    }

    fn start_resolved(
        state: &Path,
        input: crate::capture::SourceTarget,
        config: &VoiceConfig,
        helper: &Path,
        setup_end: Instant,
        started_without_direct_policy: bool,
    ) -> Result<Self> {
        let processor = VoiceStream::new(config)?;
        let state = fs::canonicalize(state)?;
        let metadata = fs::symlink_metadata(&state)?;
        if !metadata.is_dir()
            || metadata.uid() != unsafe { libc::geteuid() }
            || metadata.mode() & 0o077 != 0
        {
            return Err(Error::Unavailable(
                "Audio state directory must be private and user-owned".into(),
            ));
        }
        quote(
            state
                .to_str()
                .ok_or_else(|| Error::Protocol("Audio state path must be UTF-8".into()))?,
        )?;
        recover_orphans_until(&state, setup_end)?;
        let unique = uuid::Uuid::new_v4().simple().to_string();
        let output = format!("logilux_microphone_{unique}");
        let mut export = SourceStream::start(&output, helper, setup_end)?;
        let mut capture = CaptureStream::start(&input, helper, setup_end)?;
        let status = Arc::new(Mutex::new(VoiceStatus {
            phase: "Waiting for audio".into(),
            input: input.source,
            output,
            effects_bypassed: processor.effects_bypassed(),
            applied_character: Some(processor.applied_character()),
            started_without_direct_policy,
            ..Default::default()
        }));
        let cancel = Arc::new(AtomicBool::new(false));
        let interrupt = Arc::new(AtomicBool::new(false));
        let (updates, commands) = mpsc::sync_channel::<Replacement>(1);
        let (switches, profile_commands) = mpsc::sync_channel(1);
        let (shared, stop, wake) = (status.clone(), cancel.clone(), interrupt.clone());
        let worker = std::thread::spawn(move || {
            let mut processor = processing::Processing::new(processor);
            let result = loop {
                let result = pump(
                    &mut capture.reader,
                    &mut export,
                    &mut processor,
                    &profile_commands,
                    &wake,
                    &stop,
                    &shared,
                );
                if stop.load(Ordering::Acquire) || result.is_err() {
                    break result;
                }
                let Ok(replacement) = commands.try_recv() else {
                    break result;
                };
                wake.store(false, Ordering::Release);
                if replace_capture(&mut capture, &mut processor.current, &shared, replacement) {
                    processor.finish_fade();
                }
            };
            let capture_details = capture.finish();
            let source_details = export.stream.finish();
            let details = [capture_details, source_details]
                .into_iter()
                .filter(|s| !s.is_empty())
                .collect::<Vec<_>>()
                .join("; ");
            if let Ok(mut state) = shared.lock() {
                state.applied_character = None;
                match result {
                    Ok(()) => state.phase = "Stopped".into(),
                    Err(error) => {
                        state.phase = "Failed".into();
                        state.error = Some(if details.is_empty() {
                            error.to_string()
                        } else {
                            format!("{error}: {details}")
                        });
                    }
                }
            }
        });
        Ok(Self {
            cancel,
            interrupt,
            updates,
            switches,
            status,
            worker: Some(worker),
            helper: helper.to_owned(),
            baseline_config: config.clone(),
            follow: Default::default(),
        })
    }
    pub fn restart(&mut self, source: &str, config: &VoiceConfig) -> Result<()> {
        self.restart_verified(source, config, |_| Ok(()))
    }

    pub(crate) fn restart_verified(
        &mut self,
        source: &str,
        config: &VoiceConfig,
        verify: impl FnOnce(&[serde_json::Value]) -> Result<()>,
    ) -> Result<()> {
        if self.is_finished() {
            return Err(Error::Unavailable(
                "Microphone processing is no longer running".into(),
            ));
        }
        let deadline = Instant::now() + Duration::from_secs(5);
        let setup_end = deadline - Duration::from_secs(1);
        let processor = VoiceStream::new(config)?;
        let input = selected_input(source, setup_end, verify)?;
        let mut capture = CaptureStream::start(&input, &self.helper, setup_end)?;
        capture.wait_for_pcm_until(setup_end.min(Instant::now() + Duration::from_secs(1)))?;
        let (reply, acknowledged) = mpsc::sync_channel(0);
        self.updates
            .try_send(Replacement {
                capture,
                processor,
                input: source.into(),
                reply,
            })
            .map_err(|_| Error::Unavailable("Microphone worker cannot accept a restart".into()))?;
        self.follow = Default::default();
        self.interrupt.store(true, Ordering::Release);
        acknowledged
            .recv_timeout(
                deadline
                    .saturating_duration_since(Instant::now())
                    .min(Duration::from_secs(2)),
            )
            .map_err(|error| match error {
                mpsc::RecvTimeoutError::Timeout => Error::Timeout,
                mpsc::RecvTimeoutError::Disconnected => {
                    Error::Unavailable("Microphone worker stopped before restarting".into())
                }
            })??;
        self.baseline_config = config.clone();
        Ok(())
    }

    pub(crate) fn follow_profile(&mut self, desired: Option<FollowVoice>, now: Instant) {
        let status = self.status();
        let needs_update = status.running()
            && status.followed_profile.as_ref() != desired.as_ref().map(|desired| &desired.profile);
        self.follow
            .reconcile(desired, now, needs_update, |desired| {
                let config = desired.map_or(&self.baseline_config, |desired| &desired.config);
                let profile = desired.map(|desired| desired.profile.clone());
                let (command, pending) = audio_update::pair(processing::Switch {
                    processor: VoiceStream::new(config)?,
                    profile,
                });
                self.switches.try_send(command).map_err(|_| {
                    Error::Unavailable(
                        "Microphone worker cannot accept a linked profile update".into(),
                    )
                })?;
                Ok(pending)
            });
    }

    pub(crate) fn follow_error(&self) -> Option<&str> {
        self.follow.error()
    }
    pub fn status(&self) -> VoiceStatus {
        self.status
            .lock()
            .map(|s| s.clone())
            .unwrap_or_else(|_| VoiceStatus {
                phase: "Failed".into(),
                error: Some("Audio worker state failed".into()),
                ..Default::default()
            })
    }
    pub fn is_finished(&self) -> bool {
        self.worker.as_ref().is_none_or(|w| w.is_finished())
    }
    pub fn stop(mut self) -> VoiceStatus {
        self.finish();
        self.status()
    }
    fn finish(&mut self) {
        self.cancel.store(true, Ordering::Release);
        self.interrupt.store(true, Ordering::Release);
        if let Some(worker) = self.worker.take()
            && worker.join().is_err()
            && let Ok(mut status) = self.status.lock()
        {
            status.phase = "Failed".into();
            status.applied_character = None;
            status.error = Some("Audio worker terminated unexpectedly".into());
        }
    }
}
impl Drop for VoiceJob {
    fn drop(&mut self) {
        self.finish();
    }
}

fn ready(
    file: &impl AsRawFd,
    events: i16,
    cancel: &AtomicBool,
    stop: &AtomicBool,
    deadline: Instant,
) -> Result<bool> {
    ready_with_check(file, events, cancel, stop, deadline, || Ok(()))
}
fn ready_with_check(
    file: &impl AsRawFd,
    events: i16,
    cancel: &AtomicBool,
    stop: &AtomicBool,
    deadline: Instant,
    mut check: impl FnMut() -> Result<()>,
) -> Result<bool> {
    // Restart can clear its interrupt; permanent Stop must remain observable.
    while !cancel.load(Ordering::Acquire) && !stop.load(Ordering::Acquire) {
        check()?;
        if Instant::now() >= deadline {
            return Err(Error::Timeout);
        }
        let mut fd = libc::pollfd {
            fd: file.as_raw_fd(),
            events,
            revents: 0,
        };
        // SAFETY: fd is a valid single pollfd referencing the live file.
        let count = unsafe { libc::poll(&mut fd, 1, 25) };
        if count < 0 {
            let error = std::io::Error::last_os_error();
            if error.kind() == std::io::ErrorKind::Interrupted {
                continue;
            }
            return Err(error.into());
        }
        if fd.revents & events != 0 {
            return Ok(true);
        }
        if fd.revents & (libc::POLLERR | libc::POLLHUP | libc::POLLNVAL) != 0 {
            return Err(Error::Unavailable("Audio stream disconnected".into()));
        }
    }
    Ok(false)
}
fn pump(
    reader: &mut impl ReadFd,
    output: &mut SourceStream,
    processor: &mut processing::Processing,
    switches: &mpsc::Receiver<audio_update::Update<processing::Switch>>,
    cancel: &AtomicBool,
    stop: &AtomicBool,
    status: &Mutex<VoiceStatus>,
) -> Result<()> {
    let mut pending = Vec::new();
    let mut block = [0u8; 1024];
    while ready_with_check(
        reader,
        libc::POLLIN,
        cancel,
        stop,
        Instant::now() + Duration::from_secs(5),
        || output.stream.ensure_live(),
    )? {
        let count = match reader.read(&mut block) {
            Ok(0) => return Err(Error::Unavailable("Microphone stream ended".into())),
            Ok(n) => n,
            Err(e)
                if matches!(
                    e.kind(),
                    std::io::ErrorKind::WouldBlock | std::io::ErrorKind::Interrupted
                ) =>
            {
                continue;
            }
            Err(e) => return Err(e.into()),
        };
        pending.extend_from_slice(&block[..count]);
        let length = pending.len() / 4 * 4;
        if length == 0 {
            continue;
        }
        let processed = processor.process(&pending[..length], switches, status)?;
        pending.drain(..length);
        let mut written = 0;
        let deadline = Instant::now() + Duration::from_secs(1);
        while written < processed.len() {
            if !ready_with_check(
                &output.writer,
                libc::POLLOUT,
                cancel,
                stop,
                deadline,
                || output.stream.ensure_live(),
            )? {
                return Ok(());
            }
            match output.writer.write(&processed[written..]) {
                Ok(0) => {
                    return Err(Error::Unavailable(
                        "Virtual microphone stopped accepting audio".into(),
                    ));
                }
                Ok(n) => written += n,
                Err(e)
                    if matches!(
                        e.kind(),
                        std::io::ErrorKind::WouldBlock | std::io::ErrorKind::Interrupted
                    ) =>
                {
                    continue;
                }
                Err(e) => return Err(e.into()),
            }
        }
        if let Ok(mut state) = status.lock() {
            state.phase = "Processing".into();
            state.frames = state.frames.saturating_add((length / 4) as u64);
            state.peak = processed
                .as_chunks::<4>()
                .0
                .iter()
                .map(|b| f32::from_le_bytes(*b).abs())
                .fold(0., f32::max);
        }
    }
    Ok(())
}
trait ReadFd: Read + AsRawFd {}
impl<T: Read + AsRawFd> ReadFd for T {}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;
    fn synthetic_target() -> crate::capture::SourceTarget {
        crate::capture::SourceTarget {
            source: "synthetic".into(),
            node: "synthetic".into(),
            serial: 1,
            monitor: false,
            layout: crate::capture::SourceLayout::Mono,
        }
    }
    fn fake_capture(body: &str) -> (tempfile::TempDir, PathBuf) {
        let root = tempfile::tempdir().unwrap();
        let path = root.path().join("logilux-audio");
        fs::write(
            &path,
            format!("#!/bin/sh\nprintf '%s\\n' \"$$\" > \"$(dirname \"$0\")/child.pid\"\n{body}\n"),
        )
        .unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o700)).unwrap();
        (root, path)
    }
    #[test]
    fn exited_capture_leader_does_not_leave_its_inherited_pipe_writer_alive() {
        struct Descendant {
            pid: i32,
            group: i32,
        }
        impl Drop for Descendant {
            fn drop(&mut self) {
                if unsafe { libc::getpgid(self.pid) } == self.group {
                    unsafe {
                        libc::kill(self.pid, libc::SIGKILL);
                    }
                }
            }
        }
        let mut command = Command::new("/bin/sh");
        command
            .args(["-c", "sleep 60 & printf '%s\\n' \"$!\"; exit 0"])
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null());
        let mut owner = Capture::spawn(command, Instant::now() + Duration::from_secs(1)).unwrap();
        let group = owner.child.id() as i32;
        let stdout = owner.child.stdout.take().unwrap();
        let mut reader = std::io::BufReader::new(stdout);
        let mut id = String::new();
        std::io::BufRead::read_line(&mut reader, &mut id).unwrap();
        let descendant = Descendant {
            pid: id.trim().parse().unwrap(),
            group,
        };
        assert_eq!(unsafe { libc::getpgid(descendant.pid) }, group);
        let mut stream = CaptureStream {
            capture: owner,
            reader: OwnedFd::from(reader.into_inner()).into(),
            errors: None,
        };
        let deadline = Instant::now() + Duration::from_secs(1);
        while stream.ensure_live().is_ok() {
            assert!(Instant::now() < deadline);
            std::thread::sleep(Duration::from_millis(1));
        }
        drop(stream);
        let deadline = Instant::now() + Duration::from_millis(500);
        loop {
            let status =
                fs::read_to_string(format!("/proc/{}/stat", descendant.pid)).unwrap_or_default();
            if status.is_empty()
                || status
                    .rsplit_once(") ")
                    .is_some_and(|(_, tail)| tail.starts_with('Z'))
            {
                break;
            }
            assert!(
                Instant::now() < deadline,
                "capture descendant survived leader exit: {status}"
            );
            std::thread::sleep(Duration::from_millis(1));
        }
    }
    #[test]
    fn native_capture_acknowledgement_preserves_the_first_pcm_word() {
        let (_root, path) = fake_capture(&format!(
            "printf '{}'; printf '\\000\\000\\200\\077'; exec sleep 60",
            crate::playback::HELPER_READY
        ));
        let mut capture = CaptureStream::start(
            &synthetic_target(),
            &path,
            Instant::now() + Duration::from_secs(1),
        )
        .unwrap();
        capture.wait_for_pcm().unwrap();
        let mut sample = [0; 4];
        capture.reader.read_exact(&mut sample).unwrap();
        assert_eq!(sample, 1f32.to_le_bytes());
        let pid = capture.capture.child.id();
        drop(capture);
        assert!(!Path::new(&format!("/proc/{pid}")).exists());
    }
    #[test]
    fn native_capture_wrong_or_missing_acknowledgement_is_bounded_and_reaped() {
        for body in ["printf 'READY 0.0.0 1\n'; exec sleep 60", "exec sleep 60"] {
            let (root, path) = fake_capture(body);
            let started = Instant::now();
            assert!(
                CaptureStream::start(
                    &synthetic_target(),
                    &path,
                    started + Duration::from_millis(100)
                )
                .is_err()
            );
            assert!(started.elapsed() < Duration::from_millis(500));
            let pid = fs::read_to_string(root.path().join("child.pid")).unwrap();
            assert!(!Path::new(&format!("/proc/{}", pid.trim())).exists());
        }
    }
    #[test]
    fn capture_keeps_its_creator_alive_after_the_request_thread_exits() {
        let mut capture = std::thread::spawn(|| {
            let mut command = Command::new("/bin/cat");
            command
                .stdin(Stdio::piped())
                .stdout(Stdio::piped())
                .stderr(Stdio::null());
            Capture::spawn(command, Instant::now() + Duration::from_secs(1))
        })
        .join()
        .unwrap()
        .unwrap();
        let pid = capture.child.id();
        capture
            .child
            .stdin
            .as_mut()
            .unwrap()
            .write_all(b"alive\n")
            .unwrap();
        let output = capture.child.stdout.as_mut().unwrap();
        let cancelled = AtomicBool::new(false);
        assert!(
            ready(
                output,
                libc::POLLIN,
                &cancelled,
                &cancelled,
                Instant::now() + Duration::from_secs(1)
            )
            .unwrap()
        );
        let mut response = [0; 6];
        output.read_exact(&mut response).unwrap();
        assert_eq!(&response, b"alive\n");
        assert!(capture.child.try_wait().unwrap().is_none());
        capture.stop();
        assert!(!Path::new(&format!("/proc/{pid}")).exists());
    }
    fn idle_capture() -> CaptureStream {
        let mut child = Command::new("sleep")
            .arg("30")
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .process_group(0)
            .spawn()
            .unwrap();
        CaptureStream {
            reader: OwnedFd::from(child.stdout.take().unwrap()).into(),
            capture: Capture {
                child,
                creator: None,
                stopped: false,
            },
            errors: None,
        }
    }
    fn buffered_capture(close_writer: bool) -> CaptureStream {
        let script = if close_writer {
            r"printf '\000\000\000\000'; exec 1>&-; exec sleep 30"
        } else {
            r"printf '\000\000\000\000'; exec sleep 30"
        };
        let mut child = Command::new("sh")
            .args(["-c", script])
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .process_group(0)
            .spawn()
            .unwrap();
        let stream = CaptureStream {
            reader: OwnedFd::from(child.stdout.take().unwrap()).into(),
            capture: Capture {
                child,
                creator: None,
                stopped: false,
            },
            errors: None,
        };
        let deadline = Instant::now() + Duration::from_secs(2);
        while !std::fs::read_to_string(format!("/proc/{}/comm", stream.capture.child.id()))
            .is_ok_and(|name| name.trim() == "sleep")
        {
            assert!(
                Instant::now() < deadline,
                "fixture did not finish closing its writer"
            );
            std::thread::sleep(Duration::from_millis(1));
        }
        if close_writer {
            // comm="sleep" does not establish that every transient writer
            // inherited by concurrent spawns has closed. Establish the exact
            // POLLIN|POLLHUP fault before testing the production readiness check.
            loop {
                let mut probe = libc::pollfd {
                    fd: stream.reader.as_raw_fd(),
                    events: libc::POLLIN,
                    revents: 0,
                };
                assert!(unsafe { libc::poll(&mut probe, 1, 0) } >= 0);
                if probe.revents & libc::POLLHUP != 0 {
                    break;
                }
                assert!(
                    Instant::now() < deadline,
                    "fixture writer still open, revents={}",
                    probe.revents
                );
                std::thread::sleep(Duration::from_millis(1));
            }
        }
        stream
    }
    #[test]
    fn buffered_frame_cannot_make_a_closed_capture_ready() {
        let mut capture = buffered_capture(true);
        assert!(
            capture.wait_for_pcm().is_err(),
            "POLLIN plus HUP must reject replacement"
        );
    }
    #[test]
    fn warmed_replacement_that_ends_before_install_keeps_the_old_capture() {
        let mut capture = idle_capture();
        let old_pid = capture.capture.child.id();
        let mut replacement = buffered_capture(false);
        replacement.wait_for_pcm().unwrap();
        replacement.capture.stop();
        let mut processor = VoiceStream::new(&VoiceConfig::default()).unwrap();
        let status = Mutex::new(VoiceStatus {
            input: "old".into(),
            output: "same-export".into(),
            ..Default::default()
        });
        let (reply, acknowledged) = mpsc::sync_channel(0);
        let reader =
            std::thread::spawn(move || acknowledged.recv_timeout(Duration::from_secs(2)).unwrap());
        replace_capture(
            &mut capture,
            &mut processor,
            &status,
            Replacement {
                capture: replacement,
                processor: VoiceStream::new(&VoiceConfig::default()).unwrap(),
                input: "dead".into(),
                reply,
            },
        );
        assert!(reader.join().unwrap().is_err());
        assert!(
            Path::new(&format!("/proc/{old_pid}")).exists(),
            "working capture was retired for a dead replacement"
        );
        assert_eq!(status.lock().unwrap().input, "old");
    }
    #[test]
    fn permanent_stop_survives_restart_clearing_its_wake() {
        let (reader, peer) = std::os::unix::net::UnixStream::pair().unwrap();
        let wake = Arc::new(AtomicBool::new(false));
        let stop = Arc::new(AtomicBool::new(false));
        let before_clear = Arc::new(std::sync::Barrier::new(2));
        let after_stop = Arc::new(std::sync::Barrier::new(2));
        let worker = {
            let (wake, stop, before_clear, after_stop) = (
                wake.clone(),
                stop.clone(),
                before_clear.clone(),
                after_stop.clone(),
            );
            std::thread::spawn(move || {
                assert!(!stop.load(Ordering::Acquire));
                before_clear.wait();
                after_stop.wait();
                wake.store(false, Ordering::Release);
                ready(
                    &reader,
                    libc::POLLIN,
                    &wake,
                    &stop,
                    Instant::now() + Duration::from_millis(100),
                )
            })
        };
        before_clear.wait();
        stop.store(true, Ordering::Release);
        wake.store(true, Ordering::Release);
        after_stop.wait();
        assert!(
            !worker
                .join()
                .unwrap()
                .expect("permanent Stop must not wait for input")
        );
        drop(peer);
    }
    #[test]
    fn replacement_acknowledgement_controls_capture_retirement_and_rollback() {
        for accept in [false, true] {
            let mut capture = idle_capture();
            let old_pid = capture.capture.child.id();
            let next_capture = idle_capture();
            let new_pid = next_capture.capture.child.id();
            let mut processor = VoiceStream::new(&VoiceConfig {
                bypass: true,
                ..Default::default()
            })
            .unwrap();
            let status = Mutex::new(VoiceStatus {
                input: "old".into(),
                output: "same-export".into(),
                phase: "Processing".into(),
                frames: 123,
                ..Default::default()
            });
            let (reply, acknowledged) = mpsc::sync_channel(0);
            let reader = if accept {
                Some(std::thread::spawn(move || {
                    acknowledged.recv_timeout(Duration::from_secs(2)).unwrap()
                }))
            } else {
                drop(acknowledged);
                None
            };
            replace_capture(
                &mut capture,
                &mut processor,
                &status,
                Replacement {
                    capture: next_capture,
                    processor: VoiceStream::new(&VoiceConfig::default()).unwrap(),
                    input: "new".into(),
                    reply,
                },
            );
            if let Some(reader) = reader {
                reader.join().unwrap().unwrap();
            }
            let current = status.lock().unwrap();
            assert_eq!(current.output, "same-export");
            assert_eq!(current.input, if accept { "new" } else { "old" });
            assert_eq!(current.frames, if accept { 0 } else { 123 });
            assert_eq!(
                current.phase,
                if accept {
                    "Waiting for audio"
                } else {
                    "Processing"
                }
            );
            assert_eq!(Path::new(&format!("/proc/{old_pid}")).exists(), !accept);
            assert_eq!(Path::new(&format!("/proc/{new_pid}")).exists(), accept);
            if !accept {
                let pcm: Vec<_> = [0.2f32, -0.1, 0.3]
                    .into_iter()
                    .flat_map(f32::to_le_bytes)
                    .collect();
                assert_eq!(processor.process_pcm(&pcm).unwrap(), pcm);
            }
            drop(capture);
            assert!(!Path::new(&format!("/proc/{old_pid}")).exists());
            assert!(!Path::new(&format!("/proc/{new_pid}")).exists());
        }
    }
}
