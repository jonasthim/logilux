//! Actual owned children, generated control replies; no camera is opened.
#[path = "common/camera_control.rs"]
mod camera_control_fixture;
use camera_control_fixture::fixture;
use logilux::camera::{
    control::Adjustment,
    control_helper::{ControlCommand, ControlHelpers, ControlProcess, spawn_command},
};
use std::io::Read;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::{
    path::{Path, PathBuf},
    process::Command,
    sync::Arc,
    time::{Duration, Instant},
};
use uuid::Uuid;

#[test]
fn cleanup_pending_rejects_another_write() {
    struct DelayedStatus {
        process: Box<dyn ControlProcess>,
        reveal: Arc<AtomicBool>,
    }
    impl ControlProcess for DelayedStatus {
        fn try_wait(&mut self) -> std::io::Result<Option<std::process::ExitStatus>> {
            if !self.reveal.load(Ordering::Acquire) {
                return Ok(None);
            }
            self.process.try_wait()
        }
        fn kill(&mut self) -> std::io::Result<()> {
            self.process.kill()
        }
        fn wait(&mut self) -> std::io::Result<std::process::ExitStatus> {
            self.process.wait()
        }
    }
    let binary = fixture();
    let reveal = Arc::new(AtomicBool::new(false));
    let spawned = Arc::new(AtomicUsize::new(0));
    let reveal_worker = reveal.clone();
    let spawned_worker = spawned.clone();
    let mut helper = ControlHelpers::with_factory(Arc::new(move || {
        let first = spawned_worker.fetch_add(1, Ordering::AcqRel) == 0;
        let mut command = Command::new(&binary);
        command.arg(if first { "stall" } else { "normal" });
        let mut child = spawn_command(command)?;
        if first {
            child.process = Box::new(DelayedStatus {
                process: child.process,
                reveal: reveal_worker.clone(),
            });
        }
        Ok(child)
    }))
    .unwrap();
    struct RevealOnDrop(Arc<AtomicBool>);
    impl Drop for RevealOnDrop {
        fn drop(&mut self) {
            self.0.store(true, Ordering::Release);
        }
    }
    let _release_on_failure = RevealOnDrop(reveal.clone());
    assert!(matches!(
        helper.execute(request()).unwrap().outcome,
        Adjustment::Uncertain { .. }
    ));
    assert_eq!(
        helper.active_count(),
        1,
        "unconfirmed cleanup must keep the service busy"
    );
    let mut next = request();
    next.intent = Uuid::from_u128(43);
    next.value = 35;
    let start = Instant::now();
    assert!(matches!(
        helper.execute(next).unwrap().outcome,
        Adjustment::Rejected { .. }
    ));
    assert!(start.elapsed() < Duration::from_millis(100));
    assert_eq!(spawned.load(Ordering::Acquire), 1);
    assert!(
        helper.read("generated-camera").is_err(),
        "recovery read bypassed retained write cleanup"
    );
    assert_eq!(
        spawned.load(Ordering::Acquire),
        1,
        "blocked cleanup spawned another reader"
    );
    reveal.store(true, Ordering::Release);
    let deadline = Instant::now() + Duration::from_secs(1);
    while helper.active_count() != 0 {
        assert!(
            Instant::now() < deadline,
            "retained cleanup owner did not reap the child"
        );
        std::thread::sleep(Duration::from_millis(5));
    }
    let mut next = request();
    next.intent = Uuid::from_u128(44);
    assert!(matches!(
        helper.execute(next).unwrap().outcome,
        Adjustment::Verified { .. }
    ));
    assert_eq!(spawned.load(Ordering::Acquire), 2);
}

use std::{
    fs,
    os::unix::{process::CommandExt, process::ExitStatusExt},
    process::Stdio,
};

fn request() -> ControlCommand {
    ControlCommand {
        connection: "fixture-connection-1".into(),
        device_id: "generated-camera".into(),
        intent: Uuid::from_u128(42),
        id: 123,
        value: 30,
        expected_current: 10,
    }
}
fn manager(mode: &str) -> ControlHelpers {
    let binary = fixture();
    let mode = mode.to_owned();
    ControlHelpers::with_factory(Arc::new(move || {
        let mut command = Command::new(&binary);
        command.arg(&mode);
        spawn_command(command)
    }))
    .unwrap()
}

#[test]
fn verified_reply_requires_normal_exit() {
    let mut normal = manager("normal");
    let reply = normal.execute(request()).unwrap();
    assert_eq!(reply.command, request());
    let Adjustment::Verified { controls, .. } = reply.outcome else {
        panic!("normal reply was not verified")
    };
    assert_eq!(controls[0].current, Some(30));
    assert_eq!(normal.active_count(), 0);
    let mut failed = manager("failed-exit");
    assert!(matches!(
        failed.execute(request()).unwrap().outcome,
        Adjustment::Uncertain { .. }
    ));
    assert_eq!(failed.active_count(), 0);
}

#[test]
fn stall_cannot_renew_deadline() {
    let mut helper = manager("trickle");
    let start = Instant::now();
    assert!(matches!(
        helper.execute(request()).unwrap().outcome,
        Adjustment::Uncertain { .. }
    ));
    assert!(start.elapsed() >= Duration::from_secs(2));
    assert!(start.elapsed() < Duration::from_millis(3300));
    assert_eq!(helper.active_count(), 0);
}

#[test]
fn oversize_or_mismatched_response_is_uncertain() {
    for mode in ["oversize", "mismatch", "bad-baseline"] {
        let mut helper = manager(mode);
        assert!(
            matches!(
                helper.execute(request()).unwrap().outcome,
                Adjustment::Uncertain { .. }
            ),
            "mode {mode}"
        );
        assert_eq!(helper.active_count(), 0);
    }
}

#[test]
fn native_control_cli_needs_no_home_or_profile_state() {
    let root = tempfile::tempdir().unwrap();
    let state = root.path().join("must-not-be-created");
    let child_state = state.clone();
    let mut helper = ControlHelpers::with_factory(Arc::new(move || {
        let mut command = Command::new(env!("CARGO_BIN_EXE_logilux"));
        command
            .arg("camera-control-helper")
            .env_remove("HOME")
            .env("XDG_STATE_HOME", &child_state);
        spawn_command(command)
    }))
    .unwrap();
    // This fabricated ID cannot match a physical camera; no device node is opened.
    let response = helper.execute(request()).unwrap();
    assert_eq!(response.command, request());
    assert!(matches!(response.outcome, Adjustment::Rejected { .. }));
    assert!(!state.exists());
}

#[test]
fn native_control_parser_rejects_bad_commands_before_device_work() {
    let valid = r#"{"device_id":"generated-camera","intent":"00000000-0000-0000-0000-00000000002a","id":123,"value":30,"expected_current":10}"#;
    let cases = [
        valid.to_owned(),
        format!("{}\n", valid.replace("00000000002a", "000000000000")),
        format!(
            "{}\n",
            valid.replace("\"id\":123", "\"extra\":true,\"id\":123")
        ),
        format!("{valid}\n{valid}\n"),
        format!("{}{valid}\n", " ".repeat(1024 * 1024)),
    ];
    struct Owned(std::process::Child);
    impl Drop for Owned {
        fn drop(&mut self) {
            let _ = self.0.kill();
            let _ = self.0.wait();
        }
    }
    let root = tempfile::tempdir().unwrap();
    for (index, input) in cases.into_iter().enumerate() {
        let path = root.path().join(format!("input-{index}"));
        fs::write(&path, input).unwrap();
        let state = root.path().join(format!("state-{index}"));
        let mut child = Owned(
            Command::new(env!("CARGO_BIN_EXE_logilux"))
                .arg("camera-control-helper")
                .env_remove("HOME")
                .env("XDG_STATE_HOME", &state)
                .stdin(Stdio::from(fs::File::open(path).unwrap()))
                .stdout(Stdio::piped())
                .stderr(Stdio::null())
                .spawn()
                .unwrap(),
        );
        let deadline = Instant::now() + Duration::from_secs(3);
        let status = loop {
            if let Some(status) = child.0.try_wait().unwrap() {
                break status;
            }
            assert!(
                Instant::now() < deadline,
                "invalid command {index} did not terminate"
            );
            std::thread::sleep(Duration::from_millis(5));
        };
        let mut output = vec![];
        child
            .0
            .stdout
            .take()
            .unwrap()
            .take(1024 * 1024 + 1)
            .read_to_end(&mut output)
            .unwrap();
        assert!(!status.success(), "invalid command {index} was accepted");
        assert!(
            output.is_empty(),
            "invalid command {index} reached device dispatch"
        );
        assert!(!state.exists());
    }
}

#[test]
fn retained_app_survives_replacement() {
    let root = tempfile::tempdir().unwrap();
    let path = root.path().join("app");
    let replacement = root.path().join("replacement");
    // Open writable descriptors in a subprocess so concurrent test launches
    // cannot inherit a writer for the executable this test pins.
    let stage = |source: &Path, destination: &Path| {
        let copy = Command::new("cp")
            .arg(source)
            .arg(destination)
            .output()
            .unwrap();
        assert!(
            copy.status.success(),
            "{}",
            String::from_utf8_lossy(&copy.stderr)
        );
    };
    stage(&fixture(), &path);
    stage(Path::new("/bin/false"), &replacement);
    let mut helper = ControlHelpers::new(&path).unwrap();
    fs::rename(replacement, &path).unwrap();
    let outcome = helper.execute(request()).unwrap().outcome;
    assert!(
        matches!(outcome, Adjustment::Verified { .. }),
        "{outcome:?}"
    );
}

#[test]
fn owner_exit_kills_child() {
    let root = tempfile::tempdir().unwrap();
    let output = Command::new(std::env::current_exe().unwrap())
        .args(["--exact", "owner_driver", "--ignored", "--test-threads=1"])
        .env("LOGILUX_CONTROL_TEST_ROOT", root.path())
        .env("LOGILUX_CONTROL_TEST_BINARY", fixture())
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}\n{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
}

#[test]
#[ignore = "owned subprocess entry point; requires private fixture environment"]
fn owner_child() {
    let root = std::env::var_os("LOGILUX_CONTROL_TEST_ROOT").unwrap();
    let binary = std::env::var_os("LOGILUX_CONTROL_TEST_BINARY").unwrap();
    let mut helper = ControlHelpers::with_factory(Arc::new(move || {
        let mut command = Command::new(&binary);
        command.arg("stall").arg(&root);
        spawn_command(command)
    }))
    .unwrap();
    let _ = helper.execute(request());
}

#[test]
#[ignore = "owned subprocess driver; changes only its own subreaper policy"]
fn owner_driver() {
    let root = PathBuf::from(std::env::var_os("LOGILUX_CONTROL_TEST_ROOT").unwrap());
    assert!(root.is_dir());
    // This driver is an isolated subprocess, never the parallel test parent.
    assert_eq!(unsafe { libc::prctl(libc::PR_SET_CHILD_SUBREAPER, 1) }, 0);
    let mut command = Command::new(std::env::current_exe().unwrap());
    command
        .args(["--exact", "owner_child", "--ignored", "--test-threads=1"])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    // Give only this owned process tree its own group for failure cleanup.
    unsafe {
        command.pre_exec(|| {
            if libc::setpgid(0, 0) < 0 {
                return Err(std::io::Error::last_os_error());
            }
            Ok(())
        });
    }
    let owner = command.spawn().unwrap();
    struct Owner(std::process::Child, bool);
    impl Drop for Owner {
        fn drop(&mut self) {
            if self.1 {
                unsafe {
                    libc::kill(-(self.0.id() as i32), libc::SIGKILL);
                }
            }
            let _ = self.0.kill();
            let _ = self.0.wait();
        }
    }
    let mut owner = Owner(owner, true);
    let deadline = Instant::now() + Duration::from_secs(2);
    let pid: i32 = loop {
        if let Ok(text) = fs::read_to_string(root.join("pid"))
            && let Ok(pid) = text.parse()
        {
            break pid;
        }
        assert!(Instant::now() < deadline, "owned child was not launched");
        std::thread::sleep(Duration::from_millis(2));
    };
    assert!(pid > 1);
    assert_eq!(unsafe { libc::getpgid(pid) }, owner.0.id() as i32);
    owner.0.kill().unwrap();
    owner.0.wait().unwrap();
    let deadline = Instant::now() + Duration::from_secs(1);
    let mut status = 0;
    let mut automatic = false;
    while Instant::now() < deadline {
        let rc = unsafe { libc::waitpid(pid, &mut status, libc::WNOHANG) };
        if rc == pid {
            automatic = true;
            break;
        }
        if rc < 0 {
            owner.1 = false;
            panic!("owned child was not adopted by this driver");
        }
        std::thread::sleep(Duration::from_millis(2));
    }
    if !automatic {
        unsafe {
            libc::kill(pid, libc::SIGKILL);
            libc::waitpid(pid, &mut status, 0);
        }
    }
    owner.1 = false;
    assert!(
        automatic,
        "owner exit did not terminate the owned control child"
    );
    assert_eq!(
        std::process::ExitStatus::from_raw(status).signal(),
        Some(libc::SIGKILL)
    );
}

#[test]
fn camera_mode_menus_survive_verified_reply_transport() {
    use logilux::camera::{CameraControl, control_helper::ControlReply};
    let controls: Vec<CameraControl> =
        serde_json::from_str(include_str!("fixtures/ui-camera.json")).unwrap();
    let command = ControlCommand {
        connection: "fixture-connection-1".into(),
        device_id: "generated-camera".into(),
        intent: Uuid::new_v4(),
        id: 9963776,
        value: 128,
        expected_current: 128,
    };
    let reply = ControlReply {
        command: command.clone(),
        outcome: Adjustment::Verified {
            previous: 128,
            before: controls.clone(),
            controls,
        },
    };
    let bytes = serde_json::to_vec(&reply).unwrap();
    let decoded: ControlReply = serde_json::from_slice(&bytes).unwrap();
    decoded.validate_for(&command).unwrap();
    let Adjustment::Verified { controls, .. } = decoded.outcome else {
        panic!("verified reply")
    };
    let exposure = controls.iter().find(|c| c.id == 10094849).unwrap();
    assert_eq!(
        exposure.menu.get(&1).map(String::as_str),
        Some("Manual Mode")
    );
    assert_eq!(
        exposure.menu.get(&3).map(String::as_str),
        Some("Aperture Priority Mode")
    );
}

#[test]
fn camera_reads_use_the_owned_deadline_and_exact_reply() {
    let mut helper = manager("normal");
    let (connection, controls) = helper.read("generated-camera").unwrap();
    assert_eq!(connection, "fixture-connection-1");
    assert_eq!(controls[0].current, Some(10));
    assert_eq!(helper.active_count(), 0);
}
#[test]
fn stalled_camera_read_is_bounded_and_reaped() {
    let mut helper = manager("stall");
    let start = Instant::now();
    assert!(helper.read("generated-camera").is_err());
    assert!(start.elapsed() < Duration::from_millis(3500));
    assert_eq!(helper.active_count(), 0);
}

#[test]
fn child_exit_first_observed_after_deadline_is_not_verified() {
    struct LateObservation {
        process: Box<dyn ControlProcess>,
        delayed: bool,
    }
    impl ControlProcess for LateObservation {
        fn try_wait(&mut self) -> std::io::Result<Option<std::process::ExitStatus>> {
            if !self.delayed {
                self.delayed = true;
                std::thread::sleep(Duration::from_millis(2050));
            }
            self.process.try_wait()
        }
        fn kill(&mut self) -> std::io::Result<()> {
            self.process.kill()
        }
        fn wait(&mut self) -> std::io::Result<std::process::ExitStatus> {
            self.process.wait()
        }
    }
    let binary = fixture();
    let mut helper = ControlHelpers::with_factory(Arc::new(move || {
        let mut command = Command::new(&binary);
        command.arg("normal");
        let mut child = spawn_command(command)?;
        child.process = Box::new(LateObservation {
            process: child.process,
            delayed: false,
        });
        Ok(child)
    }))
    .unwrap();
    assert!(
        matches!(
            helper.execute(request()).unwrap().outcome,
            Adjustment::Uncertain { .. }
        ),
        "late exit observation escaped the absolute deadline"
    );
    assert_eq!(helper.active_count(), 0);
}
