use logilux::{client::Client, protocol::*};
use std::{
    io::{BufRead, BufReader, Write},
    os::unix::net::UnixListener,
};
fn fake_server(
    reply: impl FnOnce(WireRequest) -> WireResponse + Send + 'static,
) -> (tempfile::TempDir, std::thread::JoinHandle<()>) {
    fake_json_server(move |wire| serde_json::to_value(reply(wire)).unwrap())
}
fn fake_json_server(
    reply: impl FnOnce(WireRequest) -> serde_json::Value + Send + 'static,
) -> (tempfile::TempDir, std::thread::JoinHandle<()>) {
    let t = tempfile::tempdir().unwrap();
    let socket = UnixListener::bind(t.path().join("service.sock")).unwrap();
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(
        t.path().join("service.sock"),
        std::fs::Permissions::from_mode(0o600),
    )
    .unwrap();
    let worker = std::thread::spawn(move || {
        let (mut stream, _) = socket.accept().unwrap();
        let mut line = String::new();
        BufReader::new(&stream).read_line(&mut line).unwrap();
        let wire: WireRequest = serde_json::from_str(&line).unwrap();
        stream
            .write_all(&serde_json::to_vec(&reply(wire)).unwrap())
            .unwrap();
        stream.write_all(b"\n").unwrap();
    });
    (t, worker)
}
#[test]
fn older_background_service_returns_actionable_upgrade_error() {
    let (t, worker) = fake_server(|wire| WireResponse {
        service_version: Some(BUILD_VERSION.into()),
        version: 1,
        id: wire.id,
        result: Ok(Response::Snapshot(Box::default())),
    });
    let error = Client::new(t.path())
        .request(Request::Snapshot)
        .unwrap_err()
        .to_string();
    assert!(error.contains("older build"), "{error}");
    worker.join().unwrap();
}
#[test]
fn explicit_stop_still_works_with_version_one_service() {
    let (t, worker) = fake_server(|wire| {
        assert_eq!(wire.version, 1);
        assert!(matches!(wire.request, Request::Shutdown));
        WireResponse {
            service_version: Some(BUILD_VERSION.into()),
            version: 1,
            id: wire.id,
            result: Ok(Response::Message("stopped".into())),
        }
    });
    assert!(Client::new(t.path()).request(Request::Shutdown).is_ok());
    worker.join().unwrap();
}

#[test]
fn version_two_service_cannot_silently_drop_highpass_configuration() {
    let (t, worker) = fake_server(|wire| WireResponse {
        service_version: Some(BUILD_VERSION.into()),
        version: 2,
        id: wire.id,
        result: Ok(Response::Snapshot(Box::default())),
    });
    let error = Client::new(t.path())
        .request(Request::Snapshot)
        .unwrap_err()
        .to_string();
    assert!(error.contains("older build"), "{error}");
    worker.join().unwrap();
}

#[test]
fn version_three_service_cannot_silently_drop_full_voice_configuration() {
    let (t, worker) = fake_server(|wire| WireResponse {
        service_version: Some(BUILD_VERSION.into()),
        version: 3,
        id: wire.id,
        result: Ok(Response::Snapshot(Box::default())),
    });
    let error = Client::new(t.path())
        .request(Request::Snapshot)
        .unwrap_err()
        .to_string();
    assert!(error.contains("older build"), "{error}");
    worker.join().unwrap();
}

#[test]
fn version_four_service_cannot_accept_receiver_controls_without_identity_routing() {
    let (t, worker) = fake_server(|wire| WireResponse {
        service_version: Some(BUILD_VERSION.into()),
        version: 4,
        id: wire.id,
        result: Ok(Response::Snapshot(Box::default())),
    });
    let error = Client::new(t.path())
        .request(Request::Snapshot)
        .unwrap_err()
        .to_string();
    assert!(error.contains("older build"), "{error}");
    worker.join().unwrap();
}

#[test]
fn matching_protocol_alone_does_not_establish_a_current_service_build() {
    for service_version in [None, Some("0.8.2")] {
        let (t, worker) = fake_json_server(move |wire| {
            let mut response = serde_json::json!({"version": VERSION, "id": wire.id,
                "result": {"Ok": {"Snapshot": Snapshot::default()}}});
            if let Some(version) = service_version {
                response["service_version"] = version.into();
            }
            response
        });
        let result = Client::new(t.path()).request(Request::Snapshot);
        worker.join().unwrap();
        assert!(
            result.is_err(),
            "missing/different service build was silently accepted"
        );
    }
}

#[test]
fn bootstrap_service_info_is_available_without_normal_ipc_compatibility() {
    let (t, worker) = fake_json_server(|wire| {
        assert_eq!(wire.version, 1);
        serde_json::json!({"version": 1, "id": wire.id, "result": {"Ok": {
            "ServiceInfo": {"build_version": "0.8.4", "protocol_version": 8,
                "voice_active": false, "macro_active": false}
        }}})
    });
    let request = serde_json::from_value(serde_json::json!({"op":"ServiceInfo"}));
    assert!(
        request.is_ok(),
        "read-only bootstrap service inspection is missing"
    );
    assert!(Client::new(t.path()).request(request.unwrap()).is_ok());
    worker.join().unwrap();
}

#[test]
fn playback_activity_in_bootstrap_inspection_prevents_idle_classification() {
    let info: logilux::protocol::ServiceInfo = serde_json::from_value(serde_json::json!({
        "build_version":BUILD_VERSION,"protocol_version":VERSION,
        "voice_active":false,"macro_active":false,"playback_active":true
    }))
    .unwrap();
    assert!(
        !info.idle(),
        "a playback-only service must not be eligible for automatic idle replacement"
    );
}

#[test]
fn preview_activity_is_not_idle_and_ipc_nine_cannot_accept_new_requests() {
    let info:ServiceInfo=serde_json::from_value(serde_json::json!({"build_version":BUILD_VERSION,"protocol_version":VERSION,"voice_active":false,"macro_active":false,"playback_active":false,"preview_active":true})).unwrap();
    assert!(!info.idle());
    let (t, worker) = fake_server(|wire| WireResponse {
        service_version: Some("0.9.0".into()),
        version: 9,
        id: wire.id,
        result: Ok(Response::Snapshot(Box::default())),
    });
    assert!(matches!(
        Client::new(t.path()).request(Request::StartCameraPreview {
            device_id: "generated-camera".into(),
            session_id: uuid::Uuid::new_v4(),
            selection: Default::default(),
        }),
        Err(logilux::error::Error::ServiceBuild { .. })
    ));
    worker.join().unwrap();
}
