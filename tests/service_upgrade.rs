//! Own sockets, state and fake activity only; never restart the installed daemon.
use logilux::{
    client::Client,
    protocol::{BUILD_VERSION, Request, VERSION},
};
use rustix::fs::inotify;
use serde_json::{Value, json};
use std::{
    fs::{self, File, OpenOptions},
    io::{BufRead, BufReader, Write},
    mem::MaybeUninit,
    os::{
        fd::AsRawFd,
        unix::{
            fs::{OpenOptionsExt, PermissionsExt},
            net::UnixListener,
        },
    },
    process::{Command, Output},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};

#[derive(Clone)]
enum Mode {
    Legacy(Value),
    Modern {
        version: &'static str,
        protocol: u32,
        active: bool,
        playback: bool,
    },
}
#[derive(Clone, Copy, PartialEq, Eq)]
enum IdleShutdown {
    Normal,
    Reject,
    StartCamera,
}
struct Fixture {
    state: tempfile::TempDir,
    stop: Arc<AtomicBool>,
    stopped: Arc<AtomicBool>,
    hold_private: Arc<AtomicBool>,
    calls: Arc<Mutex<Vec<String>>>,
    join: Option<std::thread::JoinHandle<()>>,
}
impl Fixture {
    fn new(mode: Mode) -> Self {
        Self::with_idle_shutdown(mode, IdleShutdown::Normal)
    }

    fn with_idle_shutdown(mode: Mode, idle_shutdown: IdleShutdown) -> Self {
        let state = tempfile::Builder::new()
            .permissions(fs::Permissions::from_mode(0o700))
            .tempdir()
            .unwrap();
        let listener = UnixListener::bind(state.path().join("service.sock")).unwrap();
        fs::set_permissions(
            state.path().join("service.sock"),
            fs::Permissions::from_mode(0o600),
        )
        .unwrap();
        listener.set_nonblocking(true).unwrap();
        let lock = OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .mode(0o600)
            .open(state.path().join("service.lock"))
            .unwrap();
        assert_eq!(
            unsafe { libc::flock(lock.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) },
            0
        );
        let stop = Arc::new(AtomicBool::new(false));
        let stopped = Arc::new(AtomicBool::new(false));
        let hold_private = Arc::new(AtomicBool::new(true));
        let hold = hold_private.clone();
        let calls = Arc::new(Mutex::new(Vec::<String>::new()));
        let flag = stop.clone();
        let done = stopped.clone();
        let seen = calls.clone();
        let path = state.path().join("service.sock");
        let join = std::thread::spawn(move || {
            let _lock: File = lock;
            let mut camera_control_active = false;
            while !flag.load(Ordering::Relaxed) {
                let (mut stream, _) = match listener.accept() {
                    Ok(connection) => connection,
                    Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                        std::thread::sleep(Duration::from_millis(2));
                        continue;
                    }
                    Err(e) => panic!("{e}"),
                };
                stream
                    .set_read_timeout(Some(Duration::from_secs(2)))
                    .unwrap();
                let mut line = String::new();
                if BufReader::new(&stream).read_line(&mut line).unwrap_or(0) == 0 {
                    continue;
                }
                let wire: Value = serde_json::from_str(&line).unwrap();
                let op = wire["request"]["op"].as_str().unwrap();
                seen.lock().unwrap().push(op.into());
                if op == "ShutdownIfIdle" && idle_shutdown == IdleShutdown::StartCamera {
                    camera_control_active = true;
                }
                if op == "Snapshot" && !path.exists() {
                    seen.lock().unwrap().push("private_snapshot".into());
                }
                let (version, build, result) = match &mode {
                    Mode::Legacy(snapshot) => (
                        7,
                        None,
                        match op {
                            "Snapshot" => {
                                if snapshot.get("_hold_private").is_some() && !path.exists() {
                                    while hold.load(Ordering::Relaxed)
                                        && !flag.load(Ordering::Relaxed)
                                    {
                                        std::thread::sleep(Duration::from_millis(2));
                                    }
                                }
                                let mut full = if snapshot.get("voice").is_some() {
                                    serde_json::to_value(logilux::protocol::Snapshot::default())
                                        .unwrap()
                                } else {
                                    json!({})
                                };
                                if let Some(phase) = snapshot.pointer("/voice/phase") {
                                    full["voice"]["phase"] = phase.clone();
                                }
                                if snapshot.get("_activate_after_first").is_some()
                                    && seen
                                        .lock()
                                        .unwrap()
                                        .iter()
                                        .filter(|op| op.as_str() == "Snapshot")
                                        .count()
                                        > 1
                                {
                                    full["voice"]["phase"] = "Processing".into();
                                }
                                if let Some(status) = snapshot.get("macro_status") {
                                    full["macro_status"] = status.clone();
                                }
                                json!({"Ok":{"Snapshot":full}})
                            }
                            "Shutdown" => json!({"Ok":{"Message":"Stopped"}}),
                            _ => {
                                json!({"Err":{"kind":"request_failed","message":"Unknown legacy request"}})
                            }
                        },
                    ),
                    Mode::Modern {
                        version,
                        protocol,
                        active,
                        playback,
                    } => (
                        if matches!(op, "ServiceInfo" | "Shutdown" | "ShutdownIfIdle") {
                            1
                        } else {
                            *protocol
                        },
                        Some(*version),
                        match op {
                            "ServiceInfo" => {
                                json!({"Ok":{"ServiceInfo":{"build_version":version,"protocol_version":protocol,"voice_active":active,"macro_active":false,"playback_active":playback,"camera_control_active":camera_control_active}}})
                            }
                            "Shutdown" => json!({"Ok":{"Message":"Stopped"}}),
                            "ShutdownIfIdle"
                                if idle_shutdown == IdleShutdown::Normal
                                    && !active
                                    && !playback =>
                            {
                                json!({"Ok":{"Message":"Stopped"}})
                            }
                            "ShutdownIfIdle" => {
                                json!({"Err":{"kind":"request_failed","message":"Idle shutdown refused"}})
                            }
                            _ => json!({"Err":{"kind":"request_failed","message":"Active"}}),
                        },
                    ),
                };
                let shutdown_succeeded =
                    matches!(op, "Shutdown" | "ShutdownIfIdle") && result.get("Ok").is_some();
                let response_version = if op == "Shutdown" { 1 } else { version };
                let reply = json!({"version":response_version,"service_version":build,"id":wire["id"],"result":result});
                let _ = writeln!(stream, "{reply}");
                if shutdown_succeeded {
                    done.store(true, Ordering::Relaxed);
                    break;
                }
            }
            let _ = fs::remove_file(path);
        });
        Self {
            state,
            stop,
            stopped,
            hold_private,
            calls,
            join: Some(join),
        }
    }
    fn cli(&self) -> Output {
        Command::new(env!("CARGO_BIN_EXE_logilux"))
            .args(["profiles", "list", "--state-dir"])
            .arg(self.state.path())
            .output()
            .unwrap()
    }
    fn calls(&self) -> Vec<String> {
        self.calls.lock().unwrap().clone()
    }
}
impl Drop for Fixture {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(join) = self.join.take() {
            join.join().unwrap();
        }
        if self.stopped.load(Ordering::Relaxed) {
            let _ = Client::new(self.state.path()).request(Request::Shutdown);
            for _ in 0..100 {
                if !self.state.path().join("service.sock").exists() {
                    break;
                }
                std::thread::sleep(Duration::from_millis(10));
            }
        }
    }
}
#[test]
fn cli_help_and_invalid_arguments_leave_a_running_service_alone() {
    let fixture = Fixture::new(Mode::Modern {
        version: BUILD_VERSION,
        protocol: VERSION,
        active: true,
        playback: false,
    });
    let binary = env!("CARGO_BIN_EXE_logilux");
    for args in [
        &["stop", "--help"][..],
        &["macros", "stop", "-h"][..],
        &["profiles", "delete", "--help"][..],
    ] {
        let output = Command::new(binary)
            .args(args)
            .arg("--state-dir")
            .arg(fixture.state.path())
            .output()
            .unwrap();
        assert!(
            fixture.calls().is_empty(),
            "{args:?}: {:?}",
            fixture.calls()
        );
        assert!(output.status.success(), "{args:?}");
        assert!(
            String::from_utf8_lossy(&output.stdout).contains("Usage: logilux"),
            "{args:?}"
        );
    }
    for args in [
        &["stop", "--unknown"][..],
        &["macros", "stop", "extra"][..],
        &["macros", "authorize-text", "extra"][..],
        &[
            "profiles",
            "delete",
            "0286aa2e-6b13-44fc-aa13-d7b901478947",
            "extra",
        ][..],
        &["profiles", "unknown"][..],
    ] {
        let output = Command::new(binary)
            .args(args)
            .arg("--state-dir")
            .arg(fixture.state.path())
            .output()
            .unwrap();
        assert!(!output.status.success(), "{args:?}");
        assert!(
            fixture.calls().is_empty(),
            "{args:?}: {:?}",
            fixture.calls()
        );
    }
    assert!(fixture.state.path().join("service.sock").exists());
}

#[test]
fn doctor_compares_service_build_and_protocol_without_restarting_it() {
    for (version, protocol, active, matches_cli) in [
        ("0.27.0", 21, true, false),
        (BUILD_VERSION, VERSION - 1, false, false),
        (BUILD_VERSION, VERSION, false, true),
    ] {
        let fixture = Fixture::new(Mode::Modern {
            version,
            protocol,
            active,
            playback: false,
        });
        let result = Command::new(env!("CARGO_BIN_EXE_logilux"))
            .args(["doctor", "--state-dir"])
            .arg(fixture.state.path())
            .output()
            .unwrap();
        assert!(result.status.success());
        let report: Value = serde_json::from_slice(&result.stdout).unwrap();
        assert_eq!(report["protocol_version"], VERSION);
        assert_eq!(report["service_socket_present"], true);
        assert_eq!(
            report["service"],
            json!({
                "status": "running", "version": version, "protocol_version": protocol,
                "matches_cli": matches_cli, "idle": !active,
            })
        );
        assert_eq!(fixture.calls(), ["ServiceInfo"]);
    }
}

#[test]
fn legacy_idle_service_is_replaced_before_the_cli_uses_its_snapshot() {
    let fixture = Fixture::new(Mode::Legacy(
        json!({"voice":{"phase":"Stopped"},"macro_status":null}),
    ));
    let result = fixture.cli();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    assert!(fixture.calls().contains(&"Shutdown".into()));
    assert!(
        Client::new(fixture.state.path())
            .request(Request::Snapshot)
            .is_ok()
    );
}
#[test]
fn active_legacy_service_is_preserved_and_explained() {
    let fixture = Fixture::new(Mode::Legacy(
        json!({"voice":{"phase":"Processing"},"macro_status":null}),
    ));
    let result = fixture.cli();
    assert!(!result.status.success());
    assert!(!fixture.calls().iter().any(|op| op.starts_with("Shutdown")));
    assert!(
        String::from_utf8_lossy(&result.stderr).contains("microphone"),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
}
#[test]
fn unknown_legacy_activity_is_never_assumed_idle() {
    let fixture = Fixture::new(Mode::Legacy(json!({})));
    let result = fixture.cli();
    assert!(!result.status.success());
    assert!(fixture.calls().contains(&"Snapshot".into()));
    assert!(!fixture.calls().iter().any(|op| op.starts_with("Shutdown")));
    assert!(String::from_utf8_lossy(&result.stderr).contains("unknown"));
}
#[test]
fn a_newer_service_is_inspected_but_never_downgraded() {
    let fixture = Fixture::new(Mode::Modern {
        version: "99.0.0",
        protocol: VERSION + 1,
        active: false,
        playback: false,
    });
    let result = fixture.cli();
    assert!(!result.status.success());
    assert!(fixture.calls().contains(&"ServiceInfo".into()));
    assert!(!fixture.calls().iter().any(|op| op.starts_with("Shutdown")));
    assert!(String::from_utf8_lossy(&result.stderr).contains("newer"));
}
#[test]
fn an_older_build_using_current_ipc_uses_atomic_idle_shutdown() {
    assert_ne!(BUILD_VERSION, "0.8.2");
    let fixture = Fixture::new(Mode::Modern {
        version: "0.8.2",
        protocol: VERSION,
        active: false,
        playback: false,
    });
    // A previous daemon can stop between bind and publication.
    let staged = fixture.state.path().join(".sock-new");
    drop(UnixListener::bind(&staged).unwrap());
    let watch =
        inotify::init(inotify::CreateFlags::NONBLOCK | inotify::CreateFlags::CLOEXEC).unwrap();
    inotify::add_watch(
        &watch,
        fixture.state.path(),
        inotify::WatchFlags::CREATE | inotify::WatchFlags::MOVED_TO | inotify::WatchFlags::ATTRIB,
    )
    .unwrap();
    let result = fixture.cli();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    assert!(fixture.calls().contains(&"ShutdownIfIdle".into()));
    assert!(!fixture.calls().contains(&"Shutdown".into()));

    let mut buffer = [MaybeUninit::uninit(); 1024];
    let mut events = inotify::Reader::new(watch, &mut buffer);
    let mut socket_events = Vec::new();
    loop {
        match events.next() {
            Ok(event) if event.file_name() == Some(c"service.sock") => {
                socket_events.push(event.events());
            }
            Ok(_) => {}
            Err(rustix::io::Errno::AGAIN) => break,
            Err(error) => panic!("read service socket events: {error}"),
        }
    }
    assert_eq!(socket_events, [inotify::ReadFlags::MOVED_TO]);
    assert!(!staged.exists());
    assert_eq!(
        fs::metadata(fixture.state.path().join("service.sock"))
            .unwrap()
            .permissions()
            .mode()
            & 0o777,
        0o600
    );
}

#[test]
fn idle_shutdown_refusal_uses_current_activity_for_the_restart_notice() {
    for behavior in [IdleShutdown::StartCamera, IdleShutdown::Reject] {
        let fixture = Fixture::with_idle_shutdown(
            Mode::Modern {
                version: "0.53.0",
                protocol: VERSION - 1,
                active: false,
                playback: false,
            },
            behavior,
        );
        let error = logilux::client::ensure_service(fixture.state.path()).unwrap_err();
        if behavior == IdleShutdown::StartCamera {
            let logilux::error::Error::Upgrade(notice) = error else {
                panic!("missing restart action for newly reserved camera work: {error}");
            };
            assert!(notice.can_restart);
            assert!(
                notice.reason.contains("camera adjustment"),
                "{}",
                notice.reason
            );
        } else {
            assert!(
                matches!(error, logilux::error::Error::Remote { message, .. }
                if message == "Idle shutdown refused")
            );
        }
        assert_eq!(
            fixture.calls(),
            [
                "ServiceInfo",
                "ServiceInfo",
                "ShutdownIfIdle",
                "ServiceInfo"
            ]
        );
        assert!(!fixture.stopped.load(Ordering::Relaxed));
        assert!(fixture.state.path().join("service.sock").exists());
    }
}

#[test]
fn legacy_work_starting_between_checks_restores_the_quiesced_socket() {
    let fixture = Fixture::new(Mode::Legacy(
        json!({"voice":{"phase":"Stopped"},"macro_status":null,"_activate_after_first":true}),
    ));
    let result = fixture.cli();
    assert!(!result.status.success());
    let calls = fixture.calls();
    assert!(
        calls.contains(&"private_snapshot".into()),
        "final idle inspection was not quiesced: {calls:?}"
    );
    assert!(!calls.iter().any(|op| op.starts_with("Shutdown")));
    assert!(fixture.state.path().join("service.sock").exists());
    assert!(String::from_utf8_lossy(&result.stderr).contains("microphone"));
}
#[test]
fn abandoned_upgrade_restores_the_live_active_service_after_upgrader_death() {
    let fixture = Fixture::new(Mode::Legacy(
        json!({"voice":{"phase":"Processing"},"macro_status":null}),
    ));
    let public = fixture.state.path().join("service.sock");
    let private = fixture.state.path().join(".u-abcd1234");
    fs::rename(&public, &private).unwrap();
    // This is the filesystem/listener state left after SIGKILL: the upgrade lock
    // is released by the kernel, while the original live listener stays renamed.
    let result = fixture.cli();
    assert!(!result.status.success());
    assert!(public.exists());
    assert!(!private.exists());
    assert!(!fixture.calls().iter().any(|op| op.starts_with("Shutdown")));
    assert!(String::from_utf8_lossy(&result.stderr).contains("microphone"));
}
#[test]
fn concurrent_new_clients_replace_a_legacy_service_once() {
    let fixture = Fixture::new(Mode::Legacy(
        json!({"voice":{"phase":"Stopped"},"macro_status":null}),
    ));
    let (a, b) = std::thread::scope(|scope| {
        let a = scope.spawn(|| fixture.cli());
        let b = scope.spawn(|| fixture.cli());
        (a.join().unwrap(), b.join().unwrap())
    });
    assert!(a.status.success(), "{}", String::from_utf8_lossy(&a.stderr));
    assert!(b.status.success(), "{}", String::from_utf8_lossy(&b.stderr));
    assert_eq!(
        fixture
            .calls()
            .iter()
            .filter(|op| op.as_str() == "Shutdown")
            .count(),
        1
    );
}
#[test]
fn explicit_restart_refuses_a_socket_that_replaced_the_reviewed_peer() {
    let fixture = Fixture::new(Mode::Modern {
        version: "0.8.2",
        protocol: VERSION,
        active: true,
        playback: false,
    });
    let error = logilux::client::ensure_service(fixture.state.path()).unwrap_err();
    let logilux::error::Error::Upgrade(notice) = error else {
        panic!("missing restart action: {error}")
    };
    let mut stale = notice.peer;
    stale.inode = stale.inode.wrapping_add(1);
    let result = logilux::client::upgrade::restart_service(fixture.state.path(), &stale);
    assert!(result.unwrap_err().to_string().contains("changed"));
    assert!(!fixture.calls().iter().any(|op| op.starts_with("Shutdown")));
}

#[test]
fn sigkill_during_private_legacy_inspection_is_recoverable_without_stopping_work() {
    let fixture = Fixture::new(Mode::Legacy(
        json!({"voice":{"phase":"Stopped"},"macro_status":null,"_activate_after_first":true,"_hold_private":true}),
    ));
    let mut upgrading = Command::new(env!("CARGO_BIN_EXE_logilux"))
        .args(["profiles", "list", "--state-dir"])
        .arg(fixture.state.path())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
        .unwrap();
    let deadline = std::time::Instant::now() + Duration::from_secs(2);
    let quiesced = loop {
        if fixture.calls().contains(&"private_snapshot".into()) {
            break true;
        }
        if std::time::Instant::now() >= deadline {
            break false;
        }
        std::thread::sleep(Duration::from_millis(2));
    };
    upgrading.kill().unwrap();
    upgrading.wait().unwrap();
    fixture.hold_private.store(false, Ordering::Relaxed);
    assert!(
        quiesced,
        "upgrader did not reach its private final inspection"
    );
    let result = fixture.cli();
    assert!(!result.status.success());
    assert!(String::from_utf8_lossy(&result.stderr).contains("microphone"));
    assert!(fixture.state.path().join("service.sock").exists());
    assert!(!fixture.calls().iter().any(|op| op.starts_with("Shutdown")));
}

#[test]
fn playback_only_older_build_requires_explicit_restart() {
    // Synthetic older semver tests the metadata contract, not released0.8 support.
    let fixture = Fixture::new(Mode::Modern {
        version: "0.8.99",
        protocol: VERSION,
        active: false,
        playback: true,
    });
    let result = fixture.cli();
    assert!(!result.status.success());
    assert!(!fixture.calls().iter().any(|op| op.starts_with("Shutdown")));
    assert!(
        String::from_utf8_lossy(&result.stderr).contains("playback"),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
}
