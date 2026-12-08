//! Explicitly started, independent Rust microphone processing over PipeWire.
use crate::{
    audio,
    dsp::{VoiceConfig, VoiceStream},
    error::{Error, Result},
};
use serde::{Deserialize, Serialize};
use std::{
    ffi::CString,
    fs::{self, File, OpenOptions},
    io::{Read, Write},
    os::{
        fd::AsRawFd,
        unix::{
            ffi::OsStrExt,
            fs::{FileTypeExt, MetadataExt, OpenOptionsExt},
            process::CommandExt,
        },
    },
    path::{Path, PathBuf},
    process::{Child, ChildStdout, Command, Stdio},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
        mpsc::{self, SyncSender},
    },
    thread::JoinHandle,
    time::{Duration, Instant},
};

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct VoiceStatus {
    pub phase: String,
    pub input: String,
    pub output: String,
    pub frames: u64,
    pub peak: f32,
    pub error: Option<String>,
}

struct Export {
    path: PathBuf,
    attempted: bool,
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
fn inventory() -> Result<Vec<serde_json::Value>> {
    Ok(serde_json::from_slice(&audio::pactl(&[
        "--format=json",
        "list",
        "sources",
    ])?)?)
}
fn cleanup_path(
    path: &Path,
    inventory: impl FnOnce() -> Result<Vec<serde_json::Value>>,
    mut unload: impl FnMut(u32) -> Result<()>,
) -> Result<()> {
    for source in inventory()? {
        if source["name"]
            .as_str()
            .is_some_and(audio::is_processed_source)
            && source
                .pointer("/properties/device.string")
                .and_then(|v| v.as_str())
                == path.to_str()
            && let Some(id) = source["owner_module"]
                .as_u64()
                .and_then(|n| u32::try_from(n).ok())
        {
            unload(id)?;
        }
    }
    match fs::remove_file(path) {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(e.into()),
    }
}
impl Export {
    fn close(&mut self) -> Result<()> {
        self.attempted = true;
        cleanup_path(&self.path, inventory, |id| {
            audio::pactl(&["unload-module", &id.to_string()]).map(|_| ())
        })
    }
}
impl Drop for Export {
    fn drop(&mut self) {
        if !self.attempted {
            let _ = self.close();
        }
    }
}
struct Capture(Child);
impl Capture {
    fn stop(&mut self) {
        if self.0.try_wait().ok().flatten().is_none() {
            // SAFETY: this live child was created in its own process group.
            unsafe {
                libc::kill(-(self.0.id() as i32), libc::SIGKILL);
            }
        }
        let _ = self.0.wait();
    }
}
impl Drop for Capture {
    fn drop(&mut self) {
        self.stop();
    }
}
struct CaptureStream {
    capture: Capture,
    reader: ChildStdout,
    errors: Option<JoinHandle<String>>,
}
impl CaptureStream {
    fn ensure_live(&mut self) -> Result<()> {
        if self.capture.0.try_wait()?.is_some() {
            return Err(Error::Unavailable(
                "Replacement microphone capture has ended".into(),
            ));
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
                "Replacement microphone capture has disconnected".into(),
            ));
        }
        Ok(())
    }
    fn wait_for_pcm(&mut self) -> Result<()> {
        let deadline = Instant::now() + Duration::from_secs(1);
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
    fn finish(&mut self) -> String {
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
fn selected_input(source: &str) -> Result<audio::AudioSource> {
    audio::sources()?
        .into_iter()
        .find(|s| s.name == source && !s.processed)
        .ok_or_else(|| {
            Error::Unavailable("Selected microphone is missing or is our processed output".into())
        })
}
struct Replacement {
    capture: CaptureStream,
    processor: VoiceStream,
    input: String,
    reply: SyncSender<Result<()>>,
}
impl CaptureStream {
    fn start(input: &audio::AudioSource) -> Result<Self> {
        let mut command = Command::new("pw-cat");
        command.args([
            "--record", "--raw", "--rate", "48000", "--channels", "1", "--format", "f32",
            "--latency", "256", "--target", &input.target, "--properties",
            &serde_json::json!({"node.dont-fallback":true,"node.dont-reconnect":true,"stream.capture.sink":input.monitor,"media.name":"Logilux microphone processing"}).to_string(), "-",
        ]).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped()).process_group(0);
        let parent = unsafe { libc::getpid() };
        // SAFETY: this pre-exec closure only calls Linux syscalls, without allocation or locks.
        // Killing the daemon must also stop microphone capture even when Rust Drop cannot run.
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
        let mut capture = Capture(
            command
                .spawn()
                .map_err(|e| Error::Unavailable(format!("PipeWire capture: {e}")))?,
        );
        let reader = capture.0.stdout.take().expect("piped capture");
        let errors = capture.0.stderr.take().expect("piped errors");
        let error_reader = std::thread::spawn(move || {
            let mut bytes = Vec::new();
            let _ = errors.take(4096).read_to_end(&mut bytes);
            String::from_utf8_lossy(&bytes).trim().to_owned()
        });
        let stream = Self {
            capture,
            reader,
            errors: Some(error_reader),
        };
        // SAFETY: fcntl operates on the live pipe descriptor and preserves its other flags.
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
        Ok(stream)
    }
}
fn replace_capture(
    capture: &mut CaptureStream,
    processor: &mut VoiceStream,
    status: &Mutex<VoiceStatus>,
    mut replacement: Replacement,
) {
    if let Err(error) = replacement.capture.ensure_live() {
        let _ = replacement.reply.send(Err(error));
        return;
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
    }
}
pub fn recover_orphans(state: &Path) -> Result<()> {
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
        cleanup_path(&path, inventory, |id| {
            audio::pactl(&["unload-module", &id.to_string()]).map(|_| ())
        })?;
    }

    Ok(())
}

pub struct VoiceJob {
    cancel: Arc<AtomicBool>,
    interrupt: Arc<AtomicBool>,
    updates: SyncSender<Replacement>,
    status: Arc<Mutex<VoiceStatus>>,
    worker: Option<JoinHandle<()>>,
}
impl VoiceJob {
    pub fn start(state: &Path, source: &str, config: &VoiceConfig) -> Result<Self> {
        let processor = VoiceStream::new(config)?;
        let input = selected_input(source)?;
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
        recover_orphans(&state)?;
        let unique = uuid::Uuid::new_v4().simple().to_string();
        let output = format!("logilux_microphone_{unique}");
        let path = state.join(format!("microphone-{unique}.fifo"));
        let cpath = CString::new(path.as_os_str().as_bytes())
            .map_err(|_| Error::Protocol("Invalid FIFO path".into()))?;
        // SAFETY: CString is NUL terminated; unique path belongs to a private directory.
        if unsafe { libc::mkfifo(cpath.as_ptr(), 0o600) } != 0 {
            return Err(std::io::Error::last_os_error().into());
        }
        let export = Export {
            path,
            attempted: false,
        };
        let mut fifo = OpenOptions::new()
            .read(true)
            .write(true)
            .custom_flags(libc::O_NONBLOCK | libc::O_CLOEXEC | libc::O_NOFOLLOW)
            .open(&export.path)?;
        if !fifo.metadata()?.file_type().is_fifo() {
            return Err(Error::Protocol("Audio path is not a FIFO".into()));
        }
        let loaded = audio::pactl(&[
            "load-module",
            "module-pipe-source",
            &format!("file={}", quote(&export.path.to_string_lossy())?),
            &format!("source_name={output}"),
            "format=float32le",
            "rate=48000",
            "channels=1",
            "channel_map=mono",
            "source_properties=\"device.description='Logilux Microphone' priority.session=0 node.virtual=true node.always-process=true\"",
        ])?;
        let _: u32 = std::str::from_utf8(&loaded)
            .ok()
            .and_then(|s| s.trim().parse().ok())
            .ok_or_else(|| Error::Protocol("Audio server returned an invalid module ID".into()))?;
        let mut capture = CaptureStream::start(&input)?;
        let status = Arc::new(Mutex::new(VoiceStatus {
            phase: "Waiting for audio".into(),
            input: source.into(),
            output,
            ..Default::default()
        }));
        let cancel = Arc::new(AtomicBool::new(false));
        let interrupt = Arc::new(AtomicBool::new(false));
        let (updates, commands) = mpsc::sync_channel::<Replacement>(1);
        let (shared, stop, wake) = (status.clone(), cancel.clone(), interrupt.clone());
        let worker = std::thread::spawn(move || {
            let mut export = export;
            let mut processor = processor;
            let result = loop {
                let result = pump(
                    &mut capture.reader,
                    &mut fifo,
                    &mut processor,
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
                replace_capture(&mut capture, &mut processor, &shared, replacement);
            };
            let details = capture.finish();
            let result = result.and(export.close());
            if let Ok(mut state) = shared.lock() {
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
            status,
            worker: Some(worker),
        })
    }
    pub fn restart(&mut self, source: &str, config: &VoiceConfig) -> Result<()> {
        if self.is_finished() {
            return Err(Error::Unavailable(
                "Microphone processing is no longer running".into(),
            ));
        }
        let processor = VoiceStream::new(config)?;
        let input = selected_input(source)?;
        let mut capture = CaptureStream::start(&input)?;
        capture.wait_for_pcm()?;
        let (reply, acknowledged) = mpsc::sync_channel(0);
        self.updates
            .try_send(Replacement {
                capture,
                processor,
                input: source.into(),
                reply,
            })
            .map_err(|_| Error::Unavailable("Microphone worker cannot accept a restart".into()))?;
        self.interrupt.store(true, Ordering::Release);
        acknowledged
            .recv_timeout(Duration::from_secs(2))
            .map_err(|error| match error {
                mpsc::RecvTimeoutError::Timeout => Error::Timeout,
                mpsc::RecvTimeoutError::Disconnected => {
                    Error::Unavailable("Microphone worker stopped before restarting".into())
                }
            })?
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
    // Restart can clear its interrupt; permanent Stop must remain observable.
    while !cancel.load(Ordering::Acquire) && !stop.load(Ordering::Acquire) {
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
    fifo: &mut File,
    processor: &mut VoiceStream,
    cancel: &AtomicBool,
    stop: &AtomicBool,
    status: &Mutex<VoiceStatus>,
) -> Result<()> {
    let mut pending = Vec::new();
    let mut block = [0u8; 1024];
    while ready(
        reader,
        libc::POLLIN,
        cancel,
        stop,
        Instant::now() + Duration::from_secs(5),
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
        let processed = processor.process_pcm(&pending[..length])?;
        pending.drain(..length);
        let mut written = 0;
        let deadline = Instant::now() + Duration::from_secs(1);
        while written < processed.len() {
            if !ready(fifo, libc::POLLOUT, cancel, stop, deadline)? {
                return Ok(());
            }
            match fifo.write(&processed[written..]) {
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
    fn idle_capture() -> CaptureStream {
        let mut child = Command::new("sleep")
            .arg("30")
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .process_group(0)
            .spawn()
            .unwrap();
        CaptureStream {
            reader: child.stdout.take().unwrap(),
            capture: Capture(child),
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
            reader: child.stdout.take().unwrap(),
            capture: Capture(child),
            errors: None,
        };
        let deadline = Instant::now() + Duration::from_secs(2);
        while !std::fs::read_to_string(format!("/proc/{}/comm", stream.capture.0.id()))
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
        let old_pid = capture.capture.0.id();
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
            let old_pid = capture.capture.0.id();
            let next_capture = idle_capture();
            let new_pid = next_capture.capture.0.id();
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
    #[test]
    fn failed_inventory_or_unload_preserves_cleanup_marker_for_retry() {
        let t = tempfile::tempdir().unwrap();
        let path = t.path().join("marker.fifo");
        fs::write(&path, []).unwrap();
        assert!(cleanup_path(&path, || Err(Error::Timeout), |_| Ok(())).is_err());
        assert!(path.exists());
        let owned = serde_json::json!({"name":"logilux_microphone_test","owner_module":42,"properties":{"device.string":path}});
        assert!(cleanup_path(&path, || Ok(vec![owned.clone()]), |_| Err(Error::Timeout)).is_err());
        assert!(path.exists());
        let mut unloaded = None;
        cleanup_path(
            &path,
            || Ok(vec![owned]),
            |id| {
                unloaded = Some(id);
                Ok(())
            },
        )
        .unwrap();
        assert_eq!(unloaded, Some(42));
        assert!(!path.exists());
    }
    #[test]
    fn ambiguous_load_cleanup_uses_exact_path_and_leaves_other_exports() {
        let t = tempfile::tempdir().unwrap();
        let path = t.path().join("marker.fifo");
        fs::write(&path, []).unwrap();
        let own = serde_json::json!({"name":"logilux_microphone_own","owner_module":5,"properties":{"device.string":path}});
        let other = serde_json::json!({"name":"logilux_microphone_other","owner_module":6,"properties":{"device.string":"/unrelated/path"}});
        let mut removed = vec![];
        cleanup_path(
            &path,
            || Ok(vec![own, other]),
            |id| {
                removed.push(id);
                Ok(())
            },
        )
        .unwrap();
        assert_eq!(removed, vec![5]);
        assert!(!path.exists());
    }
    #[test]
    fn prototype_export_recovery_is_path_scoped_and_keeps_failed_marker() {
        let t = tempfile::tempdir().unwrap();
        let path = t.path().join("marker.fifo");
        fs::write(&path, []).unwrap();
        let own = serde_json::json!({"name":"ghub_linux_microphone_own","owner_module":5,"properties":{"device.string":path}});
        let other = serde_json::json!({"name":"ghub_linux_microphone_other","owner_module":6,"properties":{"device.string":"/another/state/marker.fifo"}});
        assert!(
            cleanup_path(
                &path,
                || Ok(vec![own.clone(), other.clone()]),
                |_| Err(Error::Timeout)
            )
            .is_err()
        );
        assert!(
            path.exists(),
            "failed old export recovery discarded its retry marker"
        );
        let mut removed = vec![];
        cleanup_path(
            &path,
            || Ok(vec![own, other]),
            |id| {
                removed.push(id);
                Ok(())
            },
        )
        .unwrap();
        assert_eq!(removed, vec![5]);
        assert!(!path.exists());
    }
}
