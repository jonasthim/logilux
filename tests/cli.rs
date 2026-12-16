use std::{
    process::{Child, Command, Stdio},
    time::{Duration, Instant},
};
struct Daemon(Child);
impl Drop for Daemon {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}
#[test]
fn version_reports_the_executable_build_without_user_state() {
    let directory = tempfile::tempdir().unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_logilux"))
        .arg("--version")
        .env_remove("HOME")
        .env_remove("XDG_STATE_HOME")
        .env("XDG_RUNTIME_DIR", directory.path())
        .current_dir(directory.path())
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert_eq!(
        String::from_utf8(output.stdout).unwrap(),
        format!("logilux {}\n", logilux::protocol::BUILD_VERSION)
    );
    assert!(output.stderr.is_empty());
    assert!(directory.path().read_dir().unwrap().next().is_none());
}

#[test]
fn help_and_invalid_commands_do_not_create_profile_state() {
    let directory = tempfile::tempdir().unwrap();
    let state = directory.path().join("unused");
    let invoke = |args: &[&str]| {
        Command::new(env!("CARGO_BIN_EXE_logilux"))
            .args(args)
            .arg("--state-dir")
            .arg(&state)
            .env_remove("HOME")
            .env_remove("XDG_STATE_HOME")
            .current_dir(directory.path())
            .output()
            .unwrap()
    };
    for args in [
        &["--help"][..],
        &["profiles", "create", "--help"][..],
        &["device-access", "install-system", "--help"][..],
        &["audio-setup", "remove", "--help"][..],
    ] {
        let output = invoke(args);
        assert!(output.status.success(), "{args:?}");
        assert!(String::from_utf8_lossy(&output.stdout).contains("Usage: logilux"));
    }
    for args in [
        &["profiles", "create"][..],
        &["profiles", "list", "extra"][..],
        &["macros", "unknown"][..],
        &["probe", ""][..],
        &["probe", "fixture-receiver", "extra"][..],
        &["stop", "--state-dir", "unused"][..],
    ] {
        let output = invoke(args);
        assert!(!output.status.success(), "{args:?}");
        assert!(output.stdout.is_empty(), "{args:?}");
    }
    assert!(directory.path().read_dir().unwrap().next().is_none());
}

#[test]
fn doctor_reports_an_absent_or_stale_service_as_stopped() {
    use std::{
        fs,
        os::unix::{fs::PermissionsExt, net::UnixListener},
    };

    let directory = tempfile::tempdir().unwrap();
    let state = directory.path().join("absent");
    let doctor = || {
        let output = Command::new(env!("CARGO_BIN_EXE_logilux"))
            .args(["doctor", "--state-dir"])
            .arg(&state)
            .output()
            .unwrap();
        assert!(output.status.success());
        serde_json::from_slice::<serde_json::Value>(&output.stdout).unwrap()
    };

    let report = doctor();
    assert_eq!(report["service_socket_present"], false);
    assert_eq!(report["service"]["status"], "stopped");
    assert!(!state.exists());

    fs::create_dir(&state).unwrap();
    let socket = state.join("service.sock");
    drop(UnixListener::bind(&socket).unwrap());
    fs::set_permissions(&socket, fs::Permissions::from_mode(0o600)).unwrap();
    let report = doctor();
    assert_eq!(report["service_socket_present"], true);
    assert_eq!(report["service"]["status"], "stopped");
    assert!(socket.exists());
    assert!(!state.join("profiles.db").exists());
}

#[test]
fn camera_cli_rejects_an_unknown_id_and_extra_arguments_without_creating_state() {
    let t = tempfile::tempdir().unwrap();
    let state = t.path().join("absent");
    for (args, message) in [
        (
            &["camera", "logilux-fixture-missing-camera"][..],
            "Selected camera is no longer connected",
        ),
        (
            &["camera", "logilux-fixture-missing-camera", "extra"][..],
            "Usage: logilux camera [DEVICE_ID]",
        ),
    ] {
        let result = Command::new(env!("CARGO_BIN_EXE_logilux"))
            .args(args)
            .arg("--state-dir")
            .arg(&state)
            .output()
            .unwrap();
        assert!(!result.status.success());
        assert!(result.stdout.is_empty());
        let error = String::from_utf8_lossy(&result.stderr);
        assert!(error.contains(message), "{error}");
        assert!(!state.exists());
    }
}

#[test]
fn probe_cli_sends_a_read_for_the_explicit_receiver() {
    use logilux::protocol::{BUILD_VERSION, Request, Snapshot, VERSION, WireRequest};
    use std::{
        fs,
        io::{BufRead, BufReader, Write},
        os::unix::{fs::PermissionsExt, net::UnixListener},
    };

    let state = tempfile::tempdir().unwrap();
    fs::set_permissions(state.path(), fs::Permissions::from_mode(0o700)).unwrap();
    let socket = state.path().join("service.sock");
    let listener = UnixListener::bind(&socket).unwrap();
    fs::set_permissions(&socket, fs::Permissions::from_mode(0o600)).unwrap();
    listener.set_nonblocking(true).unwrap();
    let worker = std::thread::spawn(move || {
        let devices = ["fixture-first-receiver", "fixture-selected-receiver"].map(|id| {
            serde_json::from_value(serde_json::json!({
                "id": id, "name": "Synthetic receiver", "kind": "HEADSET",
                "model_id": "fixture", "usb_id": "046d:0af7",
                "status": "Detected", "capabilities": []
            }))
            .unwrap()
        });
        let snapshot = Snapshot {
            devices: devices.into(),
            ..Default::default()
        };
        let deadline = Instant::now() + Duration::from_secs(5);
        loop {
            let (mut stream, _) = match listener.accept() {
                Ok(connection) => connection,
                Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                    assert!(
                        Instant::now() < deadline,
                        "CLI did not send the probe request"
                    );
                    std::thread::sleep(Duration::from_millis(5));
                    continue;
                }
                Err(error) => panic!("{error}"),
            };
            stream
                .set_read_timeout(Some(Duration::from_secs(2)))
                .unwrap();
            let mut line = String::new();
            if BufReader::new(&stream).read_line(&mut line).unwrap() == 0 {
                continue;
            }
            let wire: WireRequest = serde_json::from_str(&line).unwrap();
            let result = match &wire.request {
                Request::ServiceInfo => serde_json::json!({"ServiceInfo": {
                    "build_version": BUILD_VERSION, "protocol_version": VERSION,
                    "voice_active": false, "macro_active": false
                }}),
                Request::Snapshot => serde_json::json!({"Snapshot": snapshot}),
                Request::ProbeDevice { device_id } => {
                    assert_eq!(device_id, "fixture-selected-receiver");
                    serde_json::json!({"HeadsetState": {
                        "device_id": device_id, "state": {
                            "battery": 73, "charging": false, "sidetone": 40,
                            "sleep_minutes": 15, "diagnostics": [], "onboard_eq": null
                        }
                    }})
                }
                request => panic!("Unexpected request: {request:?}"),
            };
            writeln!(
                stream,
                "{}",
                serde_json::json!({
                    "version": wire.version, "id": wire.id, "service_version": BUILD_VERSION,
                    "result": {"Ok": result}
                })
            )
            .unwrap();
            if matches!(wire.request, Request::ProbeDevice { .. }) {
                break;
            }
        }
    });
    let probe = |args: &[&str]| {
        Command::new(env!("CARGO_BIN_EXE_logilux"))
            .arg("probe")
            .args(args)
            .arg("--state-dir")
            .arg(state.path())
            .output()
            .unwrap()
    };
    for args in [&[][..], &["fixture-selected"][..]] {
        let output = probe(args);
        assert!(!output.status.success());
        assert!(output.stdout.is_empty());
        let error = String::from_utf8_lossy(&output.stderr);
        assert!(error.contains("Choose a device ID"), "{error}");
    }
    let output = probe(&["fixture-selected-receiver"]);
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    worker.join().unwrap();
    let response: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(
        response["HeadsetState"]["device_id"],
        "fixture-selected-receiver"
    );
    assert_eq!(response["HeadsetState"]["state"]["battery"], 73);
}

#[test]
fn pairing_cli_rejects_invalid_arguments_or_unknown_receivers_without_creating_state() {
    let t = tempfile::tempdir().unwrap();
    let state = t.path().join("absent");
    let missing = "logilux-fixture-missing-receiver";
    for (args, expected) in [
        (
            &["pairing-receiver", missing, "extra"][..],
            "Usage: logilux pairing-receiver RECEIVER_ID",
        ),
        (
            &["pairing-receiver", missing][..],
            "Selected receiver is no longer connected",
        ),
        (
            &["pairing-slot", missing, "256"][..],
            "Usage: logilux pairing-slot RECEIVER_ID SLOT",
        ),
        (
            &["pairing-slot", missing, "1"][..],
            "Selected receiver is no longer connected",
        ),
    ] {
        let output = Command::new(env!("CARGO_BIN_EXE_logilux"))
            .args(args)
            .arg("--state-dir")
            .arg(&state)
            .output()
            .unwrap();
        assert!(!output.status.success());
        assert!(output.stdout.is_empty());
        let error = String::from_utf8_lossy(&output.stderr);
        assert!(error.contains(expected), "{error}");
        assert!(!state.exists());
    }
}

#[test]
fn shipping_cli_creates_and_reloads_profile_without_database_seeding() {
    let t = tempfile::tempdir().unwrap();
    let state = t.path().join("state");
    let binary = env!("CARGO_BIN_EXE_logilux");
    let mut daemon = Daemon(
        Command::new(binary)
            .arg("daemon")
            .arg("--state-dir")
            .arg(&state)
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .unwrap(),
    );
    let deadline = Instant::now() + Duration::from_secs(3);
    while !state.join("service.sock").exists() {
        assert!(Instant::now() < deadline, "daemon did not start");
        assert!(daemon.0.try_wait().unwrap().is_none());
        std::thread::sleep(Duration::from_millis(10));
    }
    let call = |args: &[&str]| {
        Command::new(binary)
            .args(args)
            .arg("--state-dir")
            .arg(&state)
            .output()
            .unwrap()
    };
    let empty = call(&["profiles", "list"]);
    assert!(
        empty.status.success(),
        "{}",
        String::from_utf8_lossy(&empty.stderr)
    );
    assert_eq!(
        serde_json::from_slice::<Vec<serde_json::Value>>(&empty.stdout)
            .unwrap()
            .len(),
        0
    );
    let created = call(&["profiles", "create", "Desktop"]);
    assert!(
        created.status.success(),
        "{}",
        String::from_utf8_lossy(&created.stderr)
    );
    let profiles: Vec<serde_json::Value> = serde_json::from_slice(&created.stdout).unwrap();
    assert_eq!(profiles[0]["name"], "Desktop");
    let id = profiles[0]["id"].as_str().unwrap();
    let exported = call(&["profiles", "export", id]);
    assert!(exported.status.success());
    let data: serde_json::Value = serde_json::from_slice(&exported.stdout).unwrap();
    assert_eq!(data["id"], id);
    assert_eq!(data["revision"], 1);
    let listed = call(&["profiles", "list"]);
    assert!(listed.status.success());
    let reloaded: Vec<serde_json::Value> = serde_json::from_slice(&listed.stdout).unwrap();
    assert_eq!(reloaded[0]["id"], id);
    let stop = call(&["stop"]);
    assert!(stop.status.success());
    assert!(daemon.0.wait().unwrap().success());
}

#[test]
fn stopping_absent_service_does_not_create_state_or_upgrade_legacy_database() {
    let t = tempfile::tempdir().unwrap();
    let state = t.path().join("absent");
    let call = || {
        Command::new(env!("CARGO_BIN_EXE_logilux"))
            .arg("stop")
            .arg("--state-dir")
            .arg(&state)
            .output()
            .unwrap()
    };
    let result = call();
    assert!(result.status.success());
    assert!(!state.exists(), "stop created new application state");
}
#[test]
fn stopping_missing_or_stale_legacy_service_preserves_database_version() {
    use std::os::unix::{fs::PermissionsExt, net::UnixListener};
    let t = tempfile::tempdir().unwrap();
    let state = t.path().join("legacy");
    let call = || {
        Command::new(env!("CARGO_BIN_EXE_logilux"))
            .arg("stop")
            .arg("--state-dir")
            .arg(&state)
            .output()
            .unwrap()
    };
    std::fs::create_dir(&state).unwrap();
    std::fs::set_permissions(&state, std::fs::Permissions::from_mode(0o700)).unwrap();
    let db = rusqlite::Connection::open(state.join("profiles.db")).unwrap();
    db.pragma_update(None, "user_version", 2).unwrap();
    drop(db);
    // Both missing and stale/refused socket paths must remain a shutdown-only operation.
    for stale in [false, true] {
        if stale {
            drop(UnixListener::bind(state.join("service.sock")).unwrap());
            std::fs::set_permissions(
                state.join("service.sock"),
                std::fs::Permissions::from_mode(0o600),
            )
            .unwrap();
        }
        let result = call();
        assert!(
            result.status.success(),
            "{}",
            String::from_utf8_lossy(&result.stderr)
        );
        let db = rusqlite::Connection::open(state.join("profiles.db")).unwrap();
        let version: u32 = db
            .pragma_query_value(None, "user_version", |r| r.get(0))
            .unwrap();
        assert_eq!(version, 2, "stop migrated legacy data");
        assert!(
            !state.join("instance.lock").exists(),
            "stop started a daemon"
        );
    }
}
