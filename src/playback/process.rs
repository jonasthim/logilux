//! Deadline/cancellation-bound audio control commands, including inherited pipes.
use crate::error::{Error, Result};
use std::{
    io::{self, Read, Write},
    os::{fd::AsRawFd, unix::process::CommandExt},
    process::{Child, Command, ExitStatus, Stdio},
    sync::atomic::{AtomicBool, Ordering},
    time::{Duration, Instant},
};
struct Owned(Option<Child>);
impl Owned {
    fn finish(&mut self) -> io::Result<ExitStatus> {
        let Some(mut child) = self.0.take() else {
            return Err(io::Error::other("Audio command was already reaped"));
        };
        // Keep the leader unreaped until its group's SIGKILL is sent, so the
        // PID/group cannot be reused for this kill. wait() reaps this direct
        // child; its reparented descendants complete signal delivery separately.
        unsafe {
            libc::kill(-(child.id() as i32), libc::SIGKILL);
        }
        child.wait()
    }
}
impl Drop for Owned {
    fn drop(&mut self) {
        if self.0.is_some() {
            let _ = self.finish();
        }
    }
}
fn nonblocking(pipe: &impl AsRawFd) -> io::Result<()> {
    let fd = pipe.as_raw_fd();
    let flags = unsafe { libc::fcntl(fd, libc::F_GETFL) };
    if flags < 0 || unsafe { libc::fcntl(fd, libc::F_SETFL, flags | libc::O_NONBLOCK) } < 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(())
}
fn read(pipe: &mut impl Read, buffer: &mut Vec<u8>, limit: usize) -> Result<bool> {
    let mut block = [0u8; 8192];
    loop {
        match pipe.read(&mut block) {
            Ok(0) => return Ok(true),
            Ok(count) => {
                if buffer.len() + count > limit {
                    return Err(Error::Protocol(
                        "Audio command output exceeded size limits".into(),
                    ));
                }
                buffer.extend_from_slice(&block[..count]);
            }
            Err(error) if error.kind() == io::ErrorKind::WouldBlock => return Ok(false),
            Err(error) if error.kind() == io::ErrorKind::Interrupted => {}
            Err(error) => return Err(error.into()),
        }
    }
}
pub(crate) fn exited(pid: u32) -> io::Result<bool> {
    let mut info = unsafe { std::mem::zeroed::<libc::siginfo_t>() };
    let result = unsafe {
        libc::waitid(
            libc::P_PID,
            pid,
            &mut info,
            libc::WEXITED | libc::WNOHANG | libc::WNOWAIT,
        )
    };
    if result < 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(unsafe { info.si_pid() } != 0)
}
fn check(deadline: Instant, cancel: &AtomicBool) -> Result<()> {
    if cancel.load(Ordering::Relaxed) {
        return Err(Error::Unavailable("Playback setup cancelled".into()));
    }
    if Instant::now() >= deadline {
        return Err(Error::Timeout);
    }
    Ok(())
}
fn configure(command: &mut Command) {
    command.process_group(0);
    let parent = unsafe { libc::getpid() };
    unsafe {
        command.pre_exec(move || {
            if libc::prctl(libc::PR_SET_PDEATHSIG, libc::SIGKILL) < 0 {
                return Err(io::Error::last_os_error());
            }
            if libc::getppid() != parent {
                return Err(io::Error::other("Playback owner exited"));
            }
            Ok(())
        });
    }
}

pub(crate) struct AudioHelper {
    process: Owned,
    writer: Option<std::fs::File>,
    errors: std::process::ChildStderr,
    diagnostics: Vec<u8>,
    readiness: std::process::ChildStdout,
    expected: &'static [u8],
    acknowledgement: Vec<u8>,
}
impl AudioHelper {
    /// Spawn on the long-lived worker thread: Linux PDEATHSIG follows the
    /// creator thread's lifetime, even while other process threads survive.
    pub(crate) fn spawn(command: Command, deadline: Instant, cancel: &AtomicBool) -> Result<Self> {
        Self::spawn_with_input(command, None, deadline, cancel)
    }
    pub(super) fn spawn_with_pcm_socket(
        command: Command,
        deadline: Instant,
        cancel: &AtomicBool,
    ) -> Result<Self> {
        use std::{os::fd::OwnedFd, os::unix::net::UnixStream};
        let (reader, writer) = UnixStream::pair()?;
        Self::spawn_with_input(
            command,
            Some((
                OwnedFd::from(writer).into(),
                Stdio::from(OwnedFd::from(reader)),
            )),
            deadline,
            cancel,
        )
    }
    fn spawn_with_input(
        mut command: Command,
        input: Option<(std::fs::File, Stdio)>,
        deadline: Instant,
        cancel: &AtomicBool,
    ) -> Result<Self> {
        check(deadline, cancel)?;
        let (writer, stdin) = match input {
            Some((writer, stdin)) => (Some(writer), stdin),
            None => (None, Stdio::piped()),
        };
        command
            .stdin(stdin)
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        configure(&mut command);
        let mut process = Owned(Some(command.spawn()?));
        let child = process.0.as_mut().unwrap();
        let writer = writer.unwrap_or_else(|| {
            std::os::fd::OwnedFd::from(child.stdin.take().expect("piped helper input")).into()
        });
        let errors = child.stderr.take().unwrap();
        let readiness = child.stdout.take().unwrap();
        nonblocking(&writer)?;
        nonblocking(&errors)?;
        nonblocking(&readiness)?;
        Ok(Self {
            process,
            writer: Some(writer),
            errors,
            diagnostics: Vec::new(),
            readiness,
            expected: super::HELPER_READY.as_bytes(),
            acknowledgement: Vec::new(),
        })
    }
    pub(super) fn pid(&self) -> u32 {
        self.process.0.as_ref().map(Child::id).unwrap_or(0)
    }
    pub(super) fn writer(&mut self) -> Result<&mut std::fs::File> {
        self.writer
            .as_mut()
            .ok_or_else(|| Error::Unavailable("Playback child input is closed".into()))
    }
    pub(crate) fn ensure_process_live(&mut self) -> Result<()> {
        read(&mut self.errors, &mut self.diagnostics, 8192)?;
        if self.pid() == 0 || exited(self.pid())? {
            read(&mut self.errors, &mut self.diagnostics, 8192)?;
            return Err(Error::Unavailable(format!(
                "Audio helper ended: {}",
                String::from_utf8_lossy(&self.diagnostics).trim()
            )));
        }
        Ok(())
    }

    pub(crate) fn ensure_live(&mut self) -> Result<()> {
        self.ensure_process_live()?;
        let eof = read(
            &mut self.readiness,
            &mut self.acknowledgement,
            self.expected.len(),
        )?;
        if eof {
            self.ensure_process_live()?;
        }
        if !self.expected.starts_with(&self.acknowledgement)
            || eof && self.acknowledgement != self.expected
        {
            return Err(Error::Protocol(
                "Audio helper acknowledgement is invalid; reinstall the matching app and helper"
                    .into(),
            ));
        }
        Ok(())
    }
    pub(crate) fn is_ready(&mut self) -> Result<bool> {
        self.ensure_live()?;
        Ok(self.acknowledgement == self.expected)
    }

    pub(crate) fn read_microphone_cookie(&mut self, received: &mut Vec<u8>) -> Result<Option<u32>> {
        const COOKIE_LINE: usize = 9;
        let mut bytes = [0; COOKIE_LINE];
        while received.len() < COOKIE_LINE {
            let remaining = COOKIE_LINE - received.len();
            match self.readiness.read(&mut bytes[..remaining]) {
                Ok(0) => return Ok(None),
                Ok(count) => received.extend_from_slice(&bytes[..count]),
                Err(error) if error.kind() == io::ErrorKind::WouldBlock => return Ok(None),
                Err(error) if error.kind() == io::ErrorKind::Interrupted => (),
                Err(error) => return Err(error.into()),
            }
        }
        let cookie = received
            .strip_suffix(b"\n")
            .and_then(|line| std::str::from_utf8(line).ok())
            .and_then(|line| u32::from_str_radix(line, 16).ok())
            .ok_or_else(|| Error::Protocol("Invalid microphone audio server identity".into()))?;
        Ok(Some(cookie))
    }

    pub(super) fn wait_ready(&mut self, deadline: Instant, cancel: &AtomicBool) -> Result<()> {
        loop {
            check(deadline, cancel)?;
            if self.is_ready()? {
                return Ok(());
            }
            std::thread::sleep(
                Duration::from_millis(5).min(deadline.saturating_duration_since(Instant::now())),
            );
        }
    }

    pub(crate) fn request_microphone_activity(&mut self) -> Result<()> {
        self.writer()?
            .write_all(&[crate::voice::MICROPHONE_ACTIVITY_QUERY])?;
        Ok(())
    }

    pub(crate) fn verify_microphone_activity(&mut self) -> Result<()> {
        self.writer()?
            .write_all(&[crate::voice::MICROPHONE_VERIFY_QUERY])?;
        Ok(())
    }

    pub(crate) fn read_microphone_activity(
        &mut self,
    ) -> Result<Option<crate::voice::MicrophoneActivity>> {
        use crate::voice::MicrophoneActivity;

        let mut reply = [0];
        match self.readiness.read(&mut reply) {
            Ok(1) => match reply[0] {
                b'0' => Ok(Some(MicrophoneActivity::Idle)),
                b'1' => Ok(Some(MicrophoneActivity::Processing)),
                b'2' => Ok(Some(MicrophoneActivity::GraphMissing)),
                b'3' => Ok(Some(MicrophoneActivity::PolicyReplaced)),
                _ => Err(Error::Protocol("Invalid microphone activity reply".into())),
            },
            Ok(_) => {
                self.ensure_process_live()?;
                Err(Error::Unavailable(
                    "Microphone helper closed its activity stream".into(),
                ))
            }
            Err(error)
                if matches!(
                    error.kind(),
                    io::ErrorKind::Interrupted | io::ErrorKind::WouldBlock
                ) =>
            {
                Ok(None)
            }
            Err(error) => Err(error.into()),
        }
    }

    pub(super) fn update_surround(
        &mut self,
        gains: [f32; 10],
        deadline: Instant,
        cancel: &AtomicBool,
    ) -> Result<bool> {
        check(deadline, cancel)?;
        if !self.is_ready()? {
            return Err(Error::Protocol(
                "Surround helper has not acknowledged readiness".into(),
            ));
        }
        let mut frame = [0; 40];
        for (bytes, gain) in frame.as_chunks_mut::<4>().0.iter_mut().zip(gains) {
            *bytes = gain.to_le_bytes();
        }
        self.writer()?.write_all(&frame)?;
        let verified = super::SURROUND_CURVE_VERIFIED.as_bytes();
        let deferred = super::SURROUND_CURVE_DEFERRED.as_bytes();
        let mut reply = Vec::new();
        loop {
            check(deadline, cancel)?;
            self.ensure_process_live()?;
            let eof = read(
                &mut self.readiness,
                &mut reply,
                verified.len().max(deferred.len()),
            )?;
            if reply == verified {
                return Ok(true);
            }
            if reply == deferred {
                return Ok(false);
            }
            if eof || (!verified.starts_with(&reply) && !deferred.starts_with(&reply)) {
                return Err(Error::Protocol("Invalid surround EQ update reply".into()));
            }
            std::thread::sleep(
                Duration::from_millis(5).min(deadline.saturating_duration_since(Instant::now())),
            );
        }
    }
    pub(crate) fn stop(&mut self) -> Result<()> {
        if self.process.0.is_some() {
            self.process.finish()?;
        }
        Ok(())
    }

    pub(crate) fn release(&mut self, deadline: Instant) -> Result<()> {
        if self.process.0.is_none() {
            return Ok(());
        }
        self.writer.take();
        while !exited(self.pid())? {
            if Instant::now() >= deadline {
                self.stop()?;
                return Err(Error::Timeout);
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        let result = self.process.0.take().unwrap().wait()?;
        if !result.success() {
            read(&mut self.errors, &mut self.diagnostics, 8192)?;
            return Err(Error::Unavailable(format!(
                "Audio graph release failed: {}",
                String::from_utf8_lossy(&self.diagnostics).trim()
            )));
        }
        Ok(())
    }
}

pub(crate) fn output(
    mut command: Command,
    deadline: Instant,
    cancel: &AtomicBool,
) -> Result<Vec<u8>> {
    check(deadline, cancel)?;
    command
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .process_group(0);
    configure(&mut command);
    let mut child = Owned(Some(command.spawn()?));
    let process = child.0.as_mut().unwrap();
    let pid = process.id();
    let mut stdout = process.stdout.take().unwrap();
    let mut stderr = process.stderr.take().unwrap();
    nonblocking(&stdout)?;
    nonblocking(&stderr)?;
    let (mut bytes, mut errors) = (Vec::new(), Vec::new());
    loop {
        check(deadline, cancel)?;
        let complete =
            read(&mut stdout, &mut bytes, 1024 * 1024)? & read(&mut stderr, &mut errors, 8192)?;
        if complete && exited(pid)? {
            if !child.finish()?.success() {
                return Err(Error::Unavailable(format!(
                    "Audio command failed: {}",
                    String::from_utf8_lossy(&errors).trim()
                )));
            }
            return Ok(bytes);
        }
        std::thread::sleep(
            Duration::from_millis(5).min(deadline.saturating_duration_since(Instant::now())),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        process::Command,
        sync::atomic::AtomicBool,
        time::{Duration, Instant},
    };
    fn script(body: &str) -> Command {
        let mut command = Command::new("/bin/sh");
        command.args(["-c", body]);
        command
    }
    #[test]
    fn helper_readiness_waits_for_a_complete_matching_live_acknowledgement() {
        let mut child = AudioHelper::spawn(
            script(&format!(
                "printf REA; sleep 0.1; printf '{}'; exec sleep 60",
                &super::super::HELPER_READY[3..]
            )),
            Instant::now() + Duration::from_secs(1),
            &AtomicBool::new(false),
        )
        .unwrap();
        assert!(!child.is_ready().unwrap());
        let end = Instant::now() + Duration::from_secs(1);
        while !child.is_ready().unwrap() {
            assert!(Instant::now() < end);
            std::thread::sleep(Duration::from_millis(2));
        }
        child.stop().unwrap();
        assert!(child.is_ready().is_err());
    }
    #[test]
    fn helper_readiness_rejects_mismatch_truncation_flood_and_exited_child() {
        for body in [
            "printf 'READY 0.0.0 1\n'; exec sleep 60".to_string(),
            format!(
                "printf 'READY {} 2\n'; exec sleep 60",
                env!("CARGO_PKG_VERSION")
            ),
            "printf REA; exec 1>&-; exec sleep 60".to_string(),
            "head -c 8192 /dev/zero; exec sleep 60".to_string(),
            format!("printf '{}'; exit 0", super::super::HELPER_READY),
        ] {
            let mut child = AudioHelper::spawn(
                script(&body),
                Instant::now() + Duration::from_secs(1),
                &AtomicBool::new(false),
            )
            .unwrap();
            let end = Instant::now() + Duration::from_secs(1);
            loop {
                if child.is_ready().is_err() {
                    break;
                }
                assert!(Instant::now() < end, "accepted {body}");
                std::thread::sleep(Duration::from_millis(2));
            }
            child.stop().unwrap();
        }
    }
    #[test]
    fn bounded_command_returns_actual_output_and_rejects_failure_or_flood() {
        let cancel = AtomicBool::new(false);
        assert_eq!(
            output(
                script("printf result"),
                Instant::now() + Duration::from_secs(1),
                &cancel
            )
            .unwrap(),
            b"result"
        );
        for body in [
            "printf failure >&2; exit 7",
            "head -c 1048577 /dev/zero",
            "head -c 8193 /dev/zero >&2",
        ] {
            assert!(
                output(
                    script(body),
                    Instant::now() + Duration::from_secs(1),
                    &cancel
                )
                .is_err()
            );
        }
    }
    #[test]
    fn expired_or_cancelled_start_never_runs_the_command() {
        let temporary = tempfile::tempdir().unwrap();
        let marker = temporary.path().join("executed");
        for cancel in [false, true] {
            let mut command = Command::new("touch");
            command.arg(&marker);
            let deadline = if cancel {
                Instant::now() + Duration::from_secs(1)
            } else {
                Instant::now() - Duration::from_secs(1)
            };
            assert!(output(command, deadline, &AtomicBool::new(cancel)).is_err());
            assert!(!marker.exists());
        }
    }
    #[test]
    fn deadline_covers_child_that_exits_with_an_open_inherited_pipe() {
        let start = Instant::now();
        assert!(
            output(
                script("sleep 60 & printf parent-exited"),
                start + Duration::from_millis(80),
                &AtomicBool::new(false)
            )
            .is_err()
        );
        assert!(start.elapsed() < Duration::from_millis(500));
    }
    #[test]
    fn cancellation_kills_owned_group_and_reaps_its_direct_child() {
        let temporary = tempfile::tempdir().unwrap();
        let ids = temporary.path().join("children");
        let cancel = std::sync::Arc::new(AtomicBool::new(false));
        let signal = cancel.clone();
        let observed = ids.clone();
        let worker = std::thread::spawn(move || {
            let deadline = Instant::now() + Duration::from_secs(1);
            loop {
                if let Ok(text) = std::fs::read_to_string(&observed)
                    && text.ends_with("\nready\n")
                    && text.lines().next().is_some_and(|line| {
                        let ids: Vec<_> = line.split_whitespace().collect();
                        ids.len() == 2
                            && ids
                                .iter()
                                .all(|id| id.parse::<u32>().is_ok_and(|id| id > 0))
                    })
                {
                    signal.store(true, Ordering::Release);
                    return text;
                }
                if Instant::now() >= deadline {
                    signal.store(true, Ordering::Release);
                    panic!("owned command did not publish both child identities");
                }
                std::thread::sleep(Duration::from_millis(2));
            }
        });
        let mut command =
            script("sleep 60 & printf '%s %s\\nready\\n' \"$$\" \"$!\" > \"$1\"; wait");
        command.arg("owned-test").arg(&ids);
        let start = Instant::now();
        let result = output(command, start + Duration::from_secs(2), &cancel);
        let published = worker.join().unwrap();
        assert!(result.is_err());
        let pids: Vec<u32> = published
            .lines()
            .next()
            .unwrap()
            .split_whitespace()
            .map(|id| id.parse().unwrap())
            .collect();
        assert_eq!(pids.len(), 2);
        assert_ne!(pids[0], pids[1]);
        assert!(
            !std::path::Path::new(&format!("/proc/{}", pids[0])).exists(),
            "direct child was not reaped"
        );
        // wait() covers the direct child, not its reparented descendants. The
        // original failure had SIGKILL pending (stat field31=256) while state R.
        // Wait for actual descendant exit within the SAME500ms original budget.
        for pid in &pids[1..] {
            loop {
                let status =
                    std::fs::read_to_string(format!("/proc/{pid}/stat")).unwrap_or_default();
                if status.is_empty()
                    || status
                        .rsplit_once(") ")
                        .is_some_and(|(_, tail)| tail.starts_with('Z'))
                {
                    break;
                }
                assert!(
                    start.elapsed() < Duration::from_millis(500),
                    "owned child survived: {status}"
                );
                std::thread::sleep(Duration::from_millis(1));
            }
        }
        assert!(start.elapsed() < Duration::from_millis(500));
    }
    #[test]
    fn playback_child_accepts_pcm_and_reaps_on_idempotent_stop() {
        use std::io::Write;
        let root = tempfile::tempdir().unwrap();
        let path = root.path().join("received");
        let mut command = script(&format!(
            "printf '{}'; exec cat > \"$1\"",
            super::super::HELPER_READY
        ));
        command.arg("owned-test").arg(&path);
        let mut child = AudioHelper::spawn(
            command,
            Instant::now() + Duration::from_secs(1),
            &AtomicBool::new(false),
        )
        .unwrap();
        let pid = child.pid();
        child.writer().unwrap().write_all(&[0x25; 8]).unwrap();
        let end = Instant::now() + Duration::from_secs(1);
        while std::fs::metadata(&path).map(|m| m.len()).unwrap_or(0) != 8 {
            child.ensure_live().unwrap();
            assert!(Instant::now() < end);
            std::thread::sleep(Duration::from_millis(2));
        }
        assert_eq!(std::fs::read(path).unwrap(), [0x25; 8]);
        child.stop().unwrap();
        child.stop().unwrap();
        assert!(!std::path::Path::new(&format!("/proc/{pid}")).exists());
    }
    #[test]
    fn playback_diagnostic_flood_is_bounded_and_stops_its_child() {
        let mut child = AudioHelper::spawn(
            script("head -c 8193 /dev/zero >&2; sleep 60"),
            Instant::now() + Duration::from_secs(1),
            &AtomicBool::new(false),
        )
        .unwrap();
        let end = Instant::now() + Duration::from_secs(1);
        loop {
            if child.ensure_live().is_err() {
                break;
            }
            assert!(Instant::now() < end);
            std::thread::sleep(Duration::from_millis(2));
        }
        let pid = child.pid();
        child.stop().unwrap();
        assert!(!std::path::Path::new(&format!("/proc/{pid}")).exists());
    }
    #[test]
    fn playback_child_dies_when_its_creator_thread_exits() {
        let mut child = std::thread::spawn(|| {
            AudioHelper::spawn(
                script("exec sleep 60"),
                Instant::now() + Duration::from_secs(1),
                &AtomicBool::new(false),
            )
            .unwrap()
        })
        .join()
        .unwrap();
        let end = Instant::now() + Duration::from_secs(1);
        loop {
            if child.ensure_live().is_err() {
                break;
            }
            assert!(Instant::now() < end);
            std::thread::sleep(Duration::from_millis(2));
        }
        child.stop().unwrap();
    }
}
