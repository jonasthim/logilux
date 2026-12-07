use ghub_linux::{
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
#[test]
fn first_launch_profile_flow_uses_real_private_socket_and_database() {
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
fn oversized_and_malformed_requests_do_not_kill_service() {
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
    let _ = raw.write_all(&vec![b'x'; ghub_linux::protocol::MAX_MESSAGE + 1]);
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
    let t = private_temp();
    std::fs::set_permissions(t.path(), std::fs::Permissions::from_mode(0o755)).unwrap();
    assert!(Service::bind(t.path()).is_err());
}

#[test]
fn multiple_large_profiles_remain_loadable_through_the_socket() {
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
                .insert(code, ghub_linux::model::Assignment::Text("a".repeat(8192)));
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
