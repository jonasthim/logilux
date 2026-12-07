use logilux::{client::Client, protocol::*};
use std::{
    io::{BufRead, BufReader, Write},
    os::unix::net::UnixListener,
};
fn fake_server(
    reply: impl FnOnce(WireRequest) -> WireResponse + Send + 'static,
) -> (tempfile::TempDir, std::thread::JoinHandle<()>) {
    let t = tempfile::tempdir().unwrap();
    let socket = UnixListener::bind(t.path().join("service.sock")).unwrap();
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
