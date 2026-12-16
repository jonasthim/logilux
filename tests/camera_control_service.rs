//! Private service IPC and generated camera control processes; no physical nodes.
#[path = "common/camera_control.rs"]
mod camera_control_fixture;
use logilux::{
    camera::{
        control::Adjustment,
        control_helper::{ControlCommand, ControlProcess, ControlSourceFactory, spawn_command},
    },
    client::Client,
    devices::Device,
    protocol::{Request, Response},
    service::Service,
};
use std::{
    os::unix::fs::PermissionsExt,
    process::Command,
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicUsize, Ordering},
    },
    thread::JoinHandle,
};
use uuid::Uuid;

fn camera(kind: &str) -> Device {
    Device {
        id: "generated-camera".into(),
        model_id: "generated-camera".into(),
        name: "Generated camera".into(),
        kind: kind.into(),
        usb_id: "046d:086b".into(),
        hid_path: None,
        capabilities: vec![],
        status: "Synthetic".into(),
        battery: None,
        hidpp: None,
    }
}
fn command() -> ControlCommand {
    ControlCommand {
        connection: "fixture-connection-1".into(),
        device_id: "generated-camera".into(),
        intent: Uuid::from_u128(42),
        id: 123,
        value: 30,
        expected_current: 10,
    }
}
fn factory(mode: &str, count: Arc<AtomicUsize>) -> Arc<dyn ControlSourceFactory> {
    let binary = camera_control_fixture::fixture();
    let mode = mode.to_owned();
    Arc::new(move || {
        count.fetch_add(1, Ordering::AcqRel);
        let mut command = Command::new(&binary);
        command.arg(&mode);
        spawn_command(command)
    })
}
struct Running {
    root: tempfile::TempDir,
    stop: Arc<AtomicBool>,
    server: Option<JoinHandle<logilux::error::Result<()>>>,
}
impl Running {
    fn new(
        inventory: impl Fn() -> Vec<Device> + Send + 'static,
        factory: Arc<dyn ControlSourceFactory>,
    ) -> Self {
        let root = tempfile::Builder::new()
            .permissions(std::fs::Permissions::from_mode(0o700))
            .tempdir()
            .unwrap();
        let service = Service::bind_with_camera_control_backend(
            root.path(),
            "/unused-audio-helper",
            inventory,
            factory,
        )
        .unwrap();
        let stop = Arc::new(AtomicBool::new(false));
        let flag = stop.clone();
        let server = std::thread::spawn(move || service.run_until(flag));
        Self {
            root,
            stop,
            server: Some(server),
        }
    }
    fn request(&self, request: Request) -> logilux::error::Result<Response> {
        Client::new(self.root.path()).request(request)
    }
}
impl Drop for Running {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
        self.server.take().unwrap().join().unwrap().unwrap();
    }
}

#[test]
fn control_reply_binds_exact_command() {
    for mode in ["normal", "mismatch"] {
        let count = Arc::new(AtomicUsize::new(0));
        let service = Running::new(|| vec![camera("CAMERA")], factory(mode, count.clone()));
        let Response::CameraControl(reply) = service
            .request(Request::SetCameraControl(command()))
            .unwrap()
        else {
            panic!("expected a camera control reply")
        };
        assert_eq!(reply.command, command());
        if mode == "normal" {
            assert!(matches!(
                reply.outcome,
                Adjustment::Verified { previous: 10, .. }
            ));
        } else {
            assert!(matches!(reply.outcome, Adjustment::Uncertain { .. }));
        }
        assert_eq!(count.load(Ordering::Acquire), 1);
    }
}

#[test]
fn saved_camera_profile_uses_owned_helper_after_revision_validation() {
    for mode in ["normal", "mismatch"] {
        let count = Arc::new(AtomicUsize::new(0));
        let service = Running::new(|| vec![camera("CAMERA")], factory(mode, count.clone()));
        let mut profile = logilux::model::Profile::new("Camera profile").unwrap();
        profile
            .devices
            .entry("generated-camera".into())
            .or_default()
            .camera
            .insert(123, 30);
        let Response::Snapshot(snapshot) = service
            .request(Request::SaveProfile {
                profile: profile.clone(),
                expected_revision: 0,
            })
            .unwrap()
        else {
            panic!("expected saved profile")
        };
        let saved = snapshot
            .profiles
            .iter()
            .find(|saved| saved.id == profile.id)
            .unwrap();
        let connection = if mode == "normal" {
            let Response::CameraControls { connection, .. } = service
                .request(Request::CameraControls {
                    device_id: "generated-camera".into(),
                })
                .unwrap()
            else {
                panic!("expected camera control read");
            };
            connection
        } else {
            "fixture-connection-1".into()
        };
        let apply = |expected_revision, camera_connection| Request::ApplyDevice {
            device_id: "generated-camera".into(),
            profile_id: profile.id,
            expected_revision,
            camera_connection,
        };
        assert!(service.request(apply(0, Some(connection.clone()))).is_err());
        assert!(service.request(apply(saved.revision, None)).is_err());
        assert_eq!(count.load(Ordering::Acquire), usize::from(mode == "normal"));
        if mode == "normal" {
            let stale = service.request(apply(saved.revision, Some("old-connection".into())));
            assert!(
                stale
                    .unwrap_err()
                    .to_string()
                    .contains("connection changed")
            );
        }
        let response = service.request(apply(saved.revision, Some(connection)));
        if mode == "normal" {
            let Response::Applied(applied) = response.unwrap() else {
                panic!("expected application report")
            };
            assert_eq!(applied.revision, saved.revision);
            assert_eq!(applied.report.applied, ["Brightness (readback verified)"]);
        } else {
            assert!(response.unwrap_err().to_string().contains("uncertain"));
        }
        assert_eq!(
            count.load(Ordering::Acquire),
            if mode == "normal" { 3 } else { 1 }
        );
    }
}

#[test]
fn wrong_device_type_never_spawns() {
    let count = Arc::new(AtomicUsize::new(0));
    let service = Running::new(|| vec![camera("HEADSET")], factory("normal", count.clone()));
    assert!(
        service
            .request(Request::SetCameraControl(command()))
            .is_err()
    );
    assert_eq!(count.load(Ordering::Acquire), 0);
}

#[test]
fn fresh_disconnected_inventory_rejects_write() {
    let count = Arc::new(AtomicUsize::new(0));
    let present = Arc::new(AtomicBool::new(true));
    let inventory_present = present.clone();
    let service = Running::new(
        move || {
            if inventory_present.load(Ordering::Acquire) {
                vec![camera("CAMERA")]
            } else {
                vec![]
            }
        },
        factory("normal", count.clone()),
    );
    assert!(matches!(
        service
            .request(Request::SetCameraControl(command()))
            .unwrap(),
        Response::CameraControl(_)
    ));
    present.store(false, Ordering::Release);
    assert!(
        service
            .request(Request::SetCameraControl(command()))
            .is_err()
    );
    assert_eq!(count.load(Ordering::Acquire), 1);
}

#[test]
fn ambiguous_camera_identity_never_spawns() {
    let count = Arc::new(AtomicUsize::new(0));
    let service = Running::new(
        || vec![camera("CAMERA"), camera("CAMERA")],
        factory("normal", count.clone()),
    );
    assert!(
        service
            .request(Request::SetCameraControl(command()))
            .is_err()
    );
    assert_eq!(count.load(Ordering::Acquire), 0);
}

#[test]
fn pending_control_prevents_idle_service_replacement() {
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
    let binary = camera_control_fixture::fixture();
    let reveal = Arc::new(AtomicBool::new(false));
    let child_reveal = reveal.clone();
    let count = Arc::new(AtomicUsize::new(0));
    let spawn_count = count.clone();
    let service = Running::new(
        || vec![camera("CAMERA")],
        Arc::new(move || {
            spawn_count.fetch_add(1, Ordering::AcqRel);
            let mut command = Command::new(&binary);
            command.arg("stall");
            let mut child = spawn_command(command)?;
            child.process = Box::new(DelayedStatus {
                process: child.process,
                reveal: child_reveal.clone(),
            });
            Ok(child)
        }),
    );
    struct RevealOnDrop(Arc<AtomicBool>);
    impl Drop for RevealOnDrop {
        fn drop(&mut self) {
            self.0.store(true, Ordering::Release);
        }
    }
    let _release_on_failure = RevealOnDrop(reveal.clone());
    assert!(
        matches!(service.request(Request::SetCameraControl(command())).unwrap(), Response::CameraControl(reply) if matches!(reply.outcome, Adjustment::Uncertain { .. }))
    );
    let Response::ServiceInfo(info) = service.request(Request::ServiceInfo).unwrap() else {
        panic!("expected service info")
    };
    assert!(info.camera_control_active);
    assert!(!info.idle());
    assert!(service.request(Request::ShutdownIfIdle).is_err());
    assert!(
        matches!(service.request(Request::SetCameraControl(command())).unwrap(), Response::CameraControl(reply) if matches!(reply.outcome, Adjustment::Rejected { .. }))
    );
    assert_eq!(count.load(Ordering::Acquire), 1);
    reveal.store(true, Ordering::Release);
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(2);
    loop {
        let Response::ServiceInfo(info) = service.request(Request::ServiceInfo).unwrap() else {
            panic!("expected service info")
        };
        if info.idle() {
            break;
        }
        assert!(std::time::Instant::now() < deadline);
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    assert!(service.request(Request::ShutdownIfIdle).is_ok());
}

#[test]
fn camera_read_uses_owned_backend_instead_of_service_driver_io() {
    let count = Arc::new(AtomicUsize::new(0));
    let service = Running::new(|| vec![camera("CAMERA")], factory("normal", count.clone()));
    let response = service
        .request(Request::CameraControls {
            device_id: "generated-camera".into(),
        })
        .unwrap();
    assert!(
        matches!(response,Response::CameraControls{controls,..} if controls[0].current==Some(10))
    );
    assert_eq!(count.load(Ordering::Acquire), 1);
}
#[test]
fn stalled_recovery_read_leaves_service_info_and_shutdown_responsive() {
    let service = Running::new(
        || vec![camera("CAMERA")],
        factory("stall", Arc::new(AtomicUsize::new(0))),
    );
    let start = std::time::Instant::now();
    assert!(
        service
            .request(Request::CameraControls {
                device_id: "generated-camera".into()
            })
            .is_err()
    );
    assert!(start.elapsed() < std::time::Duration::from_millis(3500));
    assert!(
        matches!(service.request(Request::ServiceInfo).unwrap(),Response::ServiceInfo(info) if info.idle())
    );
    assert!(service.request(Request::ShutdownIfIdle).is_ok());
}
