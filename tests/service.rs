use logilux::{
    client::Client,
    model::Profile,
    protocol::{Request, Response},
    service::Service,
};
use std::{
    os::unix::fs::PermissionsExt,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};
// These fixtures create/destroy listeners and advisory locks while other cases
// spawn pactl. Forked children temporarily inherit every open descriptor until
// exec, so independent service fixtures must not overlap inside this process.
static SERVICE_FIXTURES: std::sync::Mutex<()> = std::sync::Mutex::new(());

#[test]
fn apply_rejects_stale_revision_before_device_settings_or_discovery() {
    let _fixture = SERVICE_FIXTURES.lock().unwrap();
    let state = private_temp();
    let server = Service::bind(state.path()).unwrap();
    struct Running {
        stop: Arc<AtomicBool>,
        join: Option<std::thread::JoinHandle<()>>,
    }
    impl Drop for Running {
        fn drop(&mut self) {
            self.stop.store(true, Ordering::Release);
            self.join.take().unwrap().join().unwrap();
        }
    }
    let stop = Arc::new(AtomicBool::new(false));
    let flag = stop.clone();
    let _running = Running {
        stop,
        join: Some(std::thread::spawn(move || server.run_until(flag).unwrap())),
    };
    let client = Client::new(state.path());
    let mut profile = Profile::new("Synthetic Apply revision").unwrap();
    for revision in 0..2 {
        let Response::Snapshot(snapshot) = client
            .request(Request::SaveProfile {
                profile: profile.clone(),
                expected_revision: revision,
            })
            .unwrap()
        else {
            panic!("save")
        };
        profile = snapshot
            .profiles
            .into_iter()
            .find(|p| p.id == profile.id)
            .unwrap();
    }
    assert_eq!(profile.revision, 2);
    let stale: Request = serde_json::from_value(serde_json::json!({
        "op":"ApplyDevice", "data":{
            "profile_id":profile.id, "device_id":"qa-nonexistent-apply-device", "expected_revision":1
        }
    })).unwrap();
    let error = client.request(stale).unwrap_err().to_string();
    assert!(
        error.contains(&logilux::store::StoreError::Conflict.to_string()),
        "{error}"
    );
    let current: Request = serde_json::from_value(serde_json::json!({
        "op":"ApplyDevice", "data":{
            "profile_id":profile.id, "device_id":"qa-nonexistent-apply-device", "expected_revision":2
        }
    })).unwrap();
    assert_eq!(
        serde_json::to_value(&current).unwrap()["data"]["expected_revision"],
        2
    );
    assert!(
        client
            .request(current)
            .unwrap_err()
            .to_string()
            .contains("No saved configuration")
    );
}

#[test]
fn apply_requires_an_explicit_saved_revision_on_the_wire() {
    let missing = serde_json::json!({"op":"ApplyDevice", "data":{
        "profile_id":uuid::Uuid::new_v4(), "device_id":"qa-nonexistent-apply-device"
    }});
    assert!(serde_json::from_value::<Request>(missing).is_err());
}

#[test]
fn first_request_waits_for_the_previous_service_to_unlock() {
    use std::{
        fs::OpenOptions,
        os::unix::fs::OpenOptionsExt,
        process::{Command, Stdio},
        time::{Duration, Instant},
    };

    let _fixture = SERVICE_FIXTURES.lock().unwrap();
    let state = private_temp();
    let instance = OpenOptions::new()
        .create_new(true)
        .mode(0o600)
        .write(true)
        .open(state.path().join("service.lock"))
        .unwrap();
    instance.try_lock().unwrap();
    assert!(!state.path().join("service.sock").exists());

    let mut child = Command::new(env!("CARGO_BIN_EXE_logilux"))
        .args(["profiles", "list", "--state-dir"])
        .arg(state.path())
        .env_remove("APPIMAGE")
        .env_remove("APPDIR")
        .env_remove("DBUS_SESSION_BUS_ADDRESS")
        .env_remove("XDG_RUNTIME_DIR")
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let deadline = Instant::now() + Duration::from_secs(3);
    while !state.path().join("upgrade.lock").exists() && Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(5));
    }
    let started = state.path().join("upgrade.lock").exists();
    std::thread::sleep(Duration::from_millis(200));
    let premature = child.try_wait().unwrap();
    drop(instance);
    let output = child.wait_with_output().unwrap();
    if state.path().join("service.sock").exists() {
        let client = Client::new(state.path());
        client.request(Request::Shutdown).unwrap();
        let deadline = Instant::now() + Duration::from_secs(3);
        while state.path().join("service.sock").exists() && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(5));
        }
        assert!(!state.path().join("service.sock").exists());
    }
    assert!(started, "the client never reached startup");
    assert!(
        premature.is_none() && output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert_eq!(String::from_utf8_lossy(&output.stdout).trim(), "[]");
}

#[test]
fn cli_preserves_profiles_in_a_deep_state_directory() {
    use std::{
        fs,
        os::unix::{ffi::OsStrExt, fs::FileTypeExt},
        process::Command,
        time::{Duration, Instant},
    };

    let _fixture = SERVICE_FIXTURES.lock().unwrap();
    let root = private_temp();
    let state = root.path().join("nested-directory-".repeat(9));
    let socket = state.join("service.sock");
    assert!(socket.as_os_str().as_bytes().len() > 108);
    let cli = |args: &[&str]| {
        Command::new(env!("CARGO_BIN_EXE_logilux"))
            .args(args)
            .arg("--state-dir")
            .arg(&state)
            .env_remove("APPIMAGE")
            .env_remove("APPDIR")
            .env_remove("DBUS_SESSION_BUS_ADDRESS")
            .env_remove("XDG_RUNTIME_DIR")
            .output()
            .unwrap()
    };
    let created = cli(&["profiles", "create", "Deep state profile"]);
    let listed = cli(&["profiles", "list"]);
    let socket_metadata = fs::symlink_metadata(&socket);
    let stop = || {
        let stopped = cli(&["stop"]);
        let deadline = Instant::now() + Duration::from_secs(3);
        while socket.exists() && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(5));
        }
        assert!(!socket.exists());
        stopped
    };
    let stopped = stop();
    let reopened = cli(&["profiles", "list"]);
    let stopped_again = stop();

    for output in [&created, &listed, &stopped, &reopened, &stopped_again] {
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
    }
    let profiles: Vec<Profile> = serde_json::from_slice(&listed.stdout).unwrap();
    assert_eq!(profiles.len(), 1);
    assert_eq!(profiles[0].name, "Deep state profile");
    let persisted: Vec<Profile> = serde_json::from_slice(&reopened.stdout).unwrap();
    assert_eq!(persisted.len(), 1);
    assert_eq!(persisted[0].id, profiles[0].id);
    assert_eq!(persisted[0].name, profiles[0].name);
    let metadata = socket_metadata.unwrap();
    assert!(metadata.file_type().is_socket());
    assert_eq!(metadata.permissions().mode() & 0o777, 0o600);
    assert!(state.join("profiles.db").is_file());
}

#[test]
fn first_launch_profile_flow_uses_real_private_socket_and_database() {
    let _fixture = SERVICE_FIXTURES.lock().unwrap();
    let t = private_temp();
    let server = Service::bind(t.path()).unwrap();
    assert_eq!(
        std::fs::metadata(t.path().join("service.sock"))
            .unwrap()
            .permissions()
            .mode()
            & 0o777,
        0o600
    );
    assert!(Service::bind(t.path()).is_err());
    let stop = Arc::new(AtomicBool::new(false));
    let flag = stop.clone();
    let join = std::thread::spawn(move || server.run_until(flag).unwrap());
    let client = Client::new(t.path());
    let Response::Snapshot(s) = client.request(Request::Snapshot).unwrap() else {
        panic!("snapshot")
    };
    assert!(s.profiles.is_empty());
    let p = Profile::new("Desktop").unwrap();
    let id = p.id;
    let Response::Snapshot(s) = client
        .request(Request::SaveProfile {
            profile: p,
            expected_revision: 0,
        })
        .unwrap()
    else {
        panic!("save")
    };
    assert_eq!(s.profiles[0].id, id);
    client.request(Request::SelectProfile { id }).unwrap();
    let Response::ProfileExport(json) = client.request(Request::ExportProfile { id }).unwrap()
    else {
        panic!("export")
    };
    assert!(json.contains("Desktop"));
    stop.store(true, Ordering::Relaxed);
    join.join().unwrap();
    let server = Service::bind(t.path()).unwrap();
    let stop = Arc::new(AtomicBool::new(false));
    let flag = stop.clone();
    let join = std::thread::spawn(move || server.run_until(flag).unwrap());
    let Response::Snapshot(s) = client.request(Request::Snapshot).unwrap() else {
        panic!("reload")
    };
    assert_eq!(s.selected, Some(id));
    assert_eq!(s.profiles[0].name, "Desktop");
    stop.store(true, Ordering::Relaxed);
    join.join().unwrap();
}
#[test]
fn stale_socket_recovers_but_symlink_state_is_rejected() {
    let _fixture = SERVICE_FIXTURES.lock().unwrap();
    use std::os::unix::{fs::symlink, net::UnixListener};
    let t = private_temp();
    let socket = UnixListener::bind(t.path().join("service.sock")).unwrap();
    drop(socket);
    let service = Service::bind(t.path()).unwrap();
    drop(service);
    let outer = private_temp();
    let link = outer.path().join("link");
    symlink(t.path(), &link).unwrap();
    assert!(Service::bind(&link).is_err());
}
#[test]
fn binding_preserves_an_existing_listener() {
    use std::os::unix::{fs::MetadataExt, net::UnixListener};

    let _fixture = SERVICE_FIXTURES.lock().unwrap();
    let state = private_temp();
    let socket = state.path().join("service.sock");
    let listener = UnixListener::bind(&socket).unwrap();
    listener.set_nonblocking(true).unwrap();
    let before = std::fs::symlink_metadata(&socket).unwrap();

    let Err(error) = Service::bind(state.path()) else {
        panic!("Binding replaced the existing service socket");
    };
    assert!(error.to_string().contains("An existing service"));
    let after = std::fs::symlink_metadata(socket).unwrap();
    assert_eq!((after.dev(), after.ino()), (before.dev(), before.ino()));
}

#[test]
fn oversized_and_malformed_requests_do_not_kill_service() {
    let _fixture = SERVICE_FIXTURES.lock().unwrap();
    use std::{
        io::{Read, Write},
        os::unix::net::UnixStream,
    };
    let t = private_temp();
    let server = Service::bind(t.path()).unwrap();
    let stop = Arc::new(AtomicBool::new(false));
    let flag = stop.clone();
    let join = std::thread::spawn(move || server.run_until(flag).unwrap());
    let mut raw = UnixStream::connect(t.path().join("service.sock")).unwrap();
    raw.set_read_timeout(Some(std::time::Duration::from_secs(2)))
        .unwrap();
    raw.write_all(b"bad json\n").unwrap();
    let mut b = [0; 512];
    assert!(raw.read(&mut b).unwrap() > 0);
    drop(raw);
    let mut raw = UnixStream::connect(t.path().join("service.sock")).unwrap();
    let _ = raw.write_all(&vec![b'x'; logilux::protocol::MAX_MESSAGE + 1]);
    drop(raw);
    assert!(Client::new(t.path()).request(Request::Snapshot).is_ok());
    stop.store(true, Ordering::Relaxed);
    join.join().unwrap();
}

fn private_temp() -> tempfile::TempDir {
    tempfile::Builder::new()
        .permissions(std::fs::Permissions::from_mode(0o700))
        .tempdir()
        .unwrap()
}
#[test]
fn publicly_accessible_state_directory_is_rejected() {
    let _fixture = SERVICE_FIXTURES.lock().unwrap();
    let t = private_temp();
    std::fs::set_permissions(t.path(), std::fs::Permissions::from_mode(0o755)).unwrap();
    assert!(Service::bind(t.path()).is_err());
}

#[test]
fn multiple_large_profiles_remain_loadable_through_the_socket() {
    let _fixture = SERVICE_FIXTURES.lock().unwrap();
    let t = private_temp();
    let server = Service::bind(t.path()).unwrap();
    let stop = Arc::new(AtomicBool::new(false));
    let flag = stop.clone();
    let join = std::thread::spawn(move || server.run_until(flag).unwrap());
    let client = Client::new(t.path());
    for i in 0..2 {
        let mut profile = Profile::new(&format!("Large {i}")).unwrap();
        for code in 1..=80 {
            profile
                .bindings
                .insert(code, logilux::model::Assignment::Text("a".repeat(8192)));
        }
        assert!(
            client
                .request(Request::SaveProfile {
                    profile,
                    expected_revision: 0
                })
                .is_ok()
        );
    }
    let Response::Snapshot(snapshot) = client.request(Request::Snapshot).unwrap() else {
        panic!("snapshot")
    };
    assert_eq!(snapshot.profiles.len(), 2);
    assert!(serde_json::to_vec(&snapshot).unwrap().len() > 1048576);
    stop.store(true, Ordering::Relaxed);
    join.join().unwrap();
}

#[test]
fn voice_settings_survive_socket_save_duplicate_import_and_reopen_while_old_writers_fail() {
    let _fixture = SERVICE_FIXTURES.lock().unwrap();
    use logilux::{
        model::DeviceSettings,
        protocol::{WireRequest, WireResponse},
    };
    use std::{
        io::{BufRead, BufReader, Write},
        os::unix::net::UnixStream,
    };
    let t = private_temp();
    let mut profile = Profile::new("High-pass").unwrap();
    profile
        .devices
        .insert("headset".into(), DeviceSettings::default());
    let mut json = serde_json::to_value(profile).unwrap();
    json["devices"]["headset"]["voice"]["high_pass"] =
        serde_json::json!({"enabled": true, "cutoff_hz": 135.});
    let blue = serde_json::to_value(&logilux::dsp::bluevoice::presets()[0].settings).unwrap();
    json["devices"]["headset"]["voice"]["blue_voice"] = blue.clone();
    json["devices"]["headset"]["voice"]["character"] = "robot".into();
    let profile: Profile = serde_json::from_value(json).unwrap();
    let id = profile.id;
    let expected = serde_json::json!({"enabled": true, "cutoff_hz": 135.});
    let mut ids = vec![id];
    // Two actual service lifetimes, sharing the same on-disk database.
    for reopen in [false, true] {
        let server = Service::bind(t.path()).unwrap();
        let stop = Arc::new(AtomicBool::new(false));
        let flag = stop.clone();
        let join = std::thread::spawn(move || server.run_until(flag).unwrap());
        let client = Client::new(t.path());
        if !reopen {
            client
                .request(Request::SaveProfile {
                    profile: profile.clone(),
                    expected_revision: 0,
                })
                .unwrap();
            let Response::ProfileCreated(copy) = client
                .request(Request::DuplicateProfile {
                    id,
                    name: "Copy".into(),
                })
                .unwrap()
            else {
                panic!("duplicate");
            };
            ids.push(copy.id);
            let Response::ProfileExport(export) =
                client.request(Request::ExportProfile { id }).unwrap()
            else {
                panic!("export");
            };
            let mut imported: serde_json::Value = serde_json::from_str(&export).unwrap();
            let import_id = uuid::Uuid::new_v4();
            imported["id"] = import_id.to_string().into();
            imported["name"] = "Imported".into();
            client
                .request(Request::ImportProfile {
                    json: imported.to_string(),
                })
                .unwrap();
            ids.push(import_id);
        }
        // A stale v0.8.0 client must not write through the current IPC guard.
        let Response::Snapshot(before) = client.request(Request::Snapshot).unwrap() else {
            panic!("snapshot");
        };
        let current = before.profiles.iter().find(|p| p.id == id).unwrap();
        let mut stale = serde_json::to_value(WireRequest {
            deadline_monotonic_ns: None,
            client_version: None,
            version: 6,
            id: 8,
            request: Request::SaveProfile {
                profile: current.clone(),
                expected_revision: current.revision,
            },
        })
        .unwrap();
        stale["request"]["data"]["profile"]["devices"]["headset"]["voice"]
            .as_object_mut()
            .unwrap()
            .remove("character");
        let mut stream = UnixStream::connect(t.path().join("service.sock")).unwrap();
        stream
            .set_read_timeout(Some(std::time::Duration::from_secs(3)))
            .unwrap();
        stream.write_all(stale.to_string().as_bytes()).unwrap();
        stream.write_all(b"\n").unwrap();
        let mut line = String::new();
        BufReader::new(stream).read_line(&mut line).unwrap();
        let response: WireResponse = serde_json::from_str(&line).unwrap();
        let Response::Snapshot(after) = client.request(Request::Snapshot).unwrap() else {
            panic!("snapshot");
        };
        stop.store(true, Ordering::Relaxed);
        join.join().unwrap();
        assert!(response.result.is_err(), "old writer was accepted");
        for id in &ids {
            let p = after.profiles.iter().find(|p| p.id == *id).unwrap();
            assert_eq!(
                serde_json::to_value(p).unwrap()["devices"]["headset"]["voice"]["character"],
                "robot"
            );
            assert_eq!(
                serde_json::to_value(p).unwrap()["devices"]["headset"]["voice"]["blue_voice"],
                blue
            );
            assert_eq!(
                serde_json::to_value(p).unwrap()["devices"]["headset"]["voice"]["high_pass"],
                expected
            );
        }
        assert_eq!(
            after.profiles.iter().find(|p| p.id == id).unwrap().revision,
            current.revision
        );
    }
}

#[test]
fn service_rejects_incompatible_protocol_or_build_before_profile_write() {
    use logilux::protocol::{BUILD_VERSION, VERSION};
    let _fixture = SERVICE_FIXTURES.lock().unwrap();
    use std::{
        io::{BufRead, BufReader, Write},
        os::unix::net::UnixStream,
    };
    let t = private_temp();
    let server = Service::bind(t.path()).unwrap();
    let stop = Arc::new(AtomicBool::new(false));
    let flag = stop.clone();
    let join = std::thread::spawn(move || server.run_until(flag).unwrap());
    let mut replies = Vec::new();
    for (version, protocol, message) in [
        (Some("0.8.2"), VERSION, "older build or a different release"),
        (None, VERSION, "older build or a different release"),
        (
            Some(BUILD_VERSION),
            VERSION - 1,
            "Unsupported protocol version",
        ),
    ] {
        let mut wire = serde_json::json!({
            "version": protocol, "id": 71,
            "request": {"op": "SaveProfile", "data": {
                "profile": Profile::new("Must not be written").unwrap(),
                "expected_revision": 0
            }}
        });
        if let Some(version) = version {
            wire["client_version"] = version.into();
        }
        let mut stream = UnixStream::connect(t.path().join("service.sock")).unwrap();
        stream
            .set_read_timeout(Some(std::time::Duration::from_secs(3)))
            .unwrap();
        writeln!(stream, "{wire}").unwrap();
        let mut line = String::new();
        BufReader::new(stream).read_line(&mut line).unwrap();
        replies.push((
            serde_json::from_str::<logilux::protocol::WireResponse>(&line).unwrap(),
            message,
        ));
    }
    let snapshot = Client::new(t.path()).request(Request::Snapshot).unwrap();
    stop.store(true, Ordering::Relaxed);
    join.join().unwrap();
    for (reply, message) in replies {
        let error = reply
            .result
            .expect_err("Incompatible request was allowed to write");
        assert!(error.message.contains(message), "{}", error.message);
    }
    let Response::Snapshot(snapshot) = snapshot else {
        panic!("snapshot")
    };
    assert!(snapshot.profiles.is_empty());
}

#[test]
fn an_unfinished_request_does_not_delay_a_second_client() {
    use logilux::protocol::WireResponse;
    use std::{
        io::{BufRead, BufReader, Write},
        os::unix::net::UnixStream,
        time::Duration,
    };

    let _fixture = SERVICE_FIXTURES.lock().unwrap();
    let state = private_temp();
    let server = Service::bind(state.path()).unwrap();
    let stop = Arc::new(AtomicBool::new(false));
    let flag = stop.clone();
    let join = std::thread::spawn(move || server.run_until(flag).unwrap());
    assert!(matches!(
        Client::new(state.path())
            .request(Request::ServiceInfo)
            .unwrap(),
        Response::ServiceInfo(_)
    ));

    let socket = state.path().join("service.sock");
    let mut first = UnixStream::connect(&socket).unwrap();
    first
        .write_all(br#"{"version":1,"id":1,"request":"#)
        .unwrap();

    let mut second = UnixStream::connect(&socket).unwrap();
    second
        .set_read_timeout(Some(Duration::from_millis(250)))
        .unwrap();
    writeln!(
        second,
        r#"{{"version":1,"id":2,"request":{{"op":"ServiceInfo"}}}}"#
    )
    .unwrap();
    let mut line = String::new();
    let second_read = BufReader::new(second).read_line(&mut line);

    let first_read = second_read.is_ok().then(|| {
        first
            .set_read_timeout(Some(Duration::from_secs(1)))
            .unwrap();
        writeln!(first, r#"{{"op":"ServiceInfo"}}}}"#).unwrap();
        let mut line = String::new();
        BufReader::new(first).read_line(&mut line).unwrap();
        serde_json::from_str::<WireResponse>(&line).unwrap()
    });
    stop.store(true, Ordering::Relaxed);
    join.join().unwrap();

    second_read.expect("a complete request must receive a reply while the first is incomplete");
    let reply: WireResponse = serde_json::from_str(&line).unwrap();
    assert_eq!(reply.id, 2);
    assert!(matches!(reply.result.unwrap(), Response::ServiceInfo(_)));
    let reply = first_read.unwrap();
    assert_eq!(reply.id, 1);
    assert!(matches!(reply.result.unwrap(), Response::ServiceInfo(_)));
}

#[test]
fn a_large_reply_can_wait_for_its_reader_without_delaying_other_clients() {
    use logilux::protocol::{BUILD_VERSION, VERSION, WireResponse};
    use std::{
        io::{self, BufRead, BufReader, Read, Write},
        os::unix::net::UnixStream,
        time::Duration,
    };

    struct InterruptOnce {
        stream: UnixStream,
        interrupt_next: bool,
    }

    impl Read for InterruptOnce {
        fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
            if std::mem::take(&mut self.interrupt_next) {
                return Err(io::ErrorKind::Interrupted.into());
            }
            self.stream.read(buf)
        }
    }

    let _fixture = SERVICE_FIXTURES.lock().unwrap();
    let state = private_temp();
    let server = Service::bind(state.path()).unwrap();
    let stop = Arc::new(AtomicBool::new(false));
    let flag = stop.clone();
    let join = std::thread::spawn(move || server.run_until(flag).unwrap());
    let client = Client::new(state.path());
    for name in ["First large profile", "Second large profile"] {
        let mut profile = Profile::new(name).unwrap();
        for code in 1..=80 {
            profile
                .bindings
                .insert(code, logilux::model::Assignment::Text("a".repeat(8192)));
        }
        client
            .request(Request::SaveProfile {
                profile,
                expected_revision: 0,
            })
            .unwrap();
    }

    let socket = state.path().join("service.sock");
    let mut first = UnixStream::connect(&socket).unwrap();
    first
        .set_read_timeout(Some(Duration::from_secs(2)))
        .unwrap();
    writeln!(
        first,
        "{}",
        serde_json::json!({
            "version": VERSION,
            "client_version": BUILD_VERSION,
            "id": 1,
            "request": {"op": "Snapshot"},
        }),
    )
    .unwrap();
    let mut first = BufReader::new(InterruptOnce {
        stream: first,
        interrupt_next: true,
    });
    // Wait until the first reply starts arriving, then leave the rest unread.
    let mut first_byte = [0];
    first.read_exact(&mut first_byte).unwrap();

    let mut second = UnixStream::connect(&socket).unwrap();
    second
        .set_read_timeout(Some(Duration::from_millis(350)))
        .unwrap();
    writeln!(
        second,
        r#"{{"version":1,"id":2,"request":{{"op":"ServiceInfo"}}}}"#
    )
    .unwrap();
    let mut info = String::new();
    let info_read = BufReader::new(second).read_line(&mut info);

    let mut snapshot = String::from(char::from(first_byte[0]));
    let snapshot_read = info_read.is_ok().then(|| first.read_line(&mut snapshot));
    drop(first);
    stop.store(true, Ordering::Relaxed);
    join.join().unwrap();

    info_read.expect("a pending snapshot must let another client read its service status");
    let reply: WireResponse = serde_json::from_str(&info).unwrap();
    assert_eq!((reply.id, reply.version), (2, 1));
    assert!(matches!(reply.result.unwrap(), Response::ServiceInfo(_)));
    assert!(snapshot_read.unwrap().unwrap() + first_byte.len() > 1048576);
    let reply: WireResponse = serde_json::from_str(&snapshot).unwrap();
    assert_eq!((reply.id, reply.version), (1, VERSION));
    let Response::Snapshot(snapshot) = reply.result.unwrap() else {
        panic!("snapshot");
    };
    assert_eq!(snapshot.profiles.len(), 2);
}
