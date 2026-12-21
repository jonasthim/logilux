//! Cancellable desktop client against private RPC/frame sockets, no devices.
use logilux::{
    camera::{
        frame::{self, Direction, PreviewPacket, RgbFrame},
        preview::SessionDescriptor,
        preview_client::{Phase, PreviewClient},
    },
    protocol::{BUILD_VERSION, Request, Response, VERSION, WireRequest, WireResponse},
};
use std::{
    fs,
    io::{BufRead, BufReader, Write},
    os::{
        fd::AsRawFd,
        linux::net::SocketAddrExt,
        unix::{
            fs::PermissionsExt,
            net::{SocketAddr, UnixListener},
        },
    },
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicUsize, Ordering},
    },
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};
use uuid::Uuid;

#[derive(Clone, Copy)]
enum Mode {
    Normal,
    Burst,
    DelayRpc,
    TimeoutRpc,
    WrongDevice,
    WrongSession,
    WrongFrame,
    FailFirst,
    DelayFrame,
    Stall,
    NoAck,
    Partial,
}
struct Fixture {
    root: tempfile::TempDir,
    stop: Arc<AtomicBool>,
    worker: Option<JoinHandle<()>>,
    requests: Arc<AtomicUsize>,
    connections: Arc<AtomicUsize>,
    opens: Arc<AtomicUsize>,
    cleanups: Arc<AtomicUsize>,
}
impl Fixture {
    fn new(mode: Mode) -> Self {
        let root = tempfile::tempdir().unwrap();
        fs::set_permissions(root.path(), fs::Permissions::from_mode(0o700)).unwrap();
        let listener = UnixListener::bind(root.path().join("service.sock")).unwrap();
        fs::set_permissions(
            root.path().join("service.sock"),
            fs::Permissions::from_mode(0o600),
        )
        .unwrap();
        listener.set_nonblocking(true).unwrap();
        let stop = Arc::new(AtomicBool::new(false));
        let end = stop.clone();
        let requests = Arc::new(AtomicUsize::new(0));
        let count = requests.clone();
        let connections = Arc::new(AtomicUsize::new(0));
        let connected = connections.clone();
        let opens = Arc::new(AtomicUsize::new(0));
        let open = opens.clone();
        let cleanups = Arc::new(AtomicUsize::new(0));
        let close = cleanups.clone();
        let worker = thread::spawn(move || {
            let mut workers = vec![];
            while !end.load(Ordering::Acquire) {
                let mut stream = match listener.accept() {
                    Ok((s, _)) => s,
                    Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                        thread::sleep(Duration::from_millis(2));
                        continue;
                    }
                    Err(e) => panic!("{e}"),
                };
                stream
                    .set_read_timeout(Some(Duration::from_secs(1)))
                    .unwrap();
                let mut line = String::new();
                if BufReader::new(&stream).read_line(&mut line).unwrap_or(0) == 0 {
                    continue;
                }
                let wire: WireRequest = serde_json::from_str(&line).unwrap();
                let Request::StartCameraPreview {
                    device_id,
                    session_id,
                    ..
                } = wire.request
                else {
                    panic!("Unexpected request")
                };
                let number = count.fetch_add(1, Ordering::AcqRel);
                if matches!(mode, Mode::DelayRpc | Mode::TimeoutRpc) {
                    let delay = if matches!(mode, Mode::TimeoutRpc) {
                        Duration::from_secs(6)
                    } else {
                        Duration::from_millis(400)
                    };
                    let until = Instant::now() + delay;
                    while Instant::now() < until && !end.load(Ordering::Acquire) {
                        thread::sleep(Duration::from_millis(2));
                    }
                }
                let name = format!("logilux-preview-test-{}", Uuid::new_v4());
                let address = SocketAddr::from_abstract_name(name.as_bytes()).unwrap();
                let frames = UnixListener::bind_addr(&address).unwrap();
                frames.set_nonblocking(true).unwrap();
                let descriptor = SessionDescriptor {
                    device_id: if matches!(mode, Mode::WrongDevice) {
                        "another-camera".into()
                    } else {
                        device_id
                    },
                    session_id: if matches!(mode, Mode::WrongSession) {
                        Uuid::new_v4()
                    } else {
                        session_id
                    },
                    socket_name: name,
                };
                let result = if matches!(mode, Mode::FailFirst) && number == 0 {
                    Err(logilux::protocol::RemoteError {
                        kind: "unavailable".into(),
                        message: "Fixture startup failed".into(),
                    })
                } else {
                    Ok(Response::CameraPreviewSession(descriptor))
                };
                let response = WireResponse {
                    service_version: Some(BUILD_VERSION.into()),
                    version: VERSION,
                    id: wire.id,
                    result,
                };
                let _ = stream.write_all(&serde_json::to_vec(&response).unwrap());
                let _ = stream.write_all(b"\n");
                let stop = end.clone();
                let opens = open.clone();
                let cleanups = close.clone();
                let accepted = connected.clone();
                workers.push(thread::spawn(move || {
                    let mut stream = loop {
                        if stop.load(Ordering::Acquire) {
                            return;
                        }
                        match frames.accept() {
                            Ok((s, _)) => break s,
                            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                                thread::sleep(Duration::from_millis(2))
                            }
                            Err(e) => panic!("{e}"),
                        }
                    };
                    accepted.fetch_add(1, Ordering::AcqRel);
                    stream
                        .set_read_timeout(Some(Duration::from_millis(250)))
                        .unwrap();
                    stream
                        .set_write_timeout(Some(Duration::from_millis(100)))
                        .unwrap();
                    if frame::read_packet(&mut stream, session_id, Direction::ToProducer, &mut 0)
                        .ok()
                        != Some(PreviewPacket::Hello(session_id))
                    {
                        return;
                    }
                    opens.fetch_add(1, Ordering::AcqRel);
                    let mut sequence = 0;
                    let mut next = Instant::now()
                        + if matches!(mode, Mode::DelayFrame) {
                            Duration::from_millis(300)
                        } else {
                            Duration::ZERO
                        };
                    while !stop.load(Ordering::Acquire) {
                        let mut fd = libc::pollfd {
                            fd: stream.as_raw_fd(),
                            events: libc::POLLIN,
                            revents: 0,
                        };
                        let ready = unsafe { libc::poll(&mut fd, 1, 0) };
                        if ready > 0 {
                            if frame::read_packet(
                                &mut stream,
                                session_id,
                                Direction::ToProducer,
                                &mut 0,
                            )
                            .ok()
                                == Some(PreviewPacket::Stop(session_id))
                                && !matches!(mode, Mode::NoAck)
                            {
                                let _ = frame::write_packet(
                                    &mut stream,
                                    &PreviewPacket::Stopped(session_id),
                                );
                            }
                            break;
                        }
                        if Instant::now() >= next
                            && (!matches!(mode, Mode::Stall) || sequence == 0)
                            && (!matches!(mode, Mode::Burst) || sequence < 50)
                            && (!matches!(mode, Mode::Partial) || sequence == 0)
                        {
                            sequence += 1;
                            let id = if matches!(mode, Mode::WrongFrame) {
                                Uuid::new_v4()
                            } else {
                                session_id
                            };
                            let mut bytes = Vec::new();
                            frame::write_packet(
                                &mut bytes,
                                &PreviewPacket::Frame(
                                    RgbFrame::new(id, sequence, 2, 1, vec![sequence as u8; 6])
                                        .unwrap(),
                                ),
                            )
                            .unwrap();
                            let bytes = if matches!(mode, Mode::Partial) {
                                &bytes[..frame::HEADER_BYTES + 3]
                            } else {
                                &bytes
                            };
                            if stream.write_all(bytes).is_err() {
                                break;
                            }
                            next = Instant::now() + Duration::from_millis(2);
                        }
                        thread::sleep(Duration::from_millis(1));
                    }
                    cleanups.fetch_add(1, Ordering::AcqRel);
                }));
            }
            for worker in workers {
                worker.join().unwrap();
            }
        });
        Self {
            root,
            stop,
            worker: Some(worker),
            requests,
            connections,
            opens,
            cleanups,
        }
    }
    fn client(&self) -> PreviewClient {
        PreviewClient::new(self.root.path())
    }
}
impl Drop for Fixture {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}
fn until(client: &mut PreviewClient, phase: Phase, seconds: u64) {
    let deadline = Instant::now() + Duration::from_secs(seconds);
    loop {
        client.poll();
        if client.phase() == phase {
            break;
        }
        assert!(
            Instant::now() < deadline,
            "Expected {phase:?}, got {:?}: {:?}",
            client.phase(),
            client.error()
        );
        thread::sleep(Duration::from_millis(2));
    }
}
fn counted(count: &AtomicUsize) {
    let deadline = Instant::now() + Duration::from_secs(2);
    while count.load(Ordering::Acquire) == 0 {
        assert!(Instant::now() < deadline);
        thread::sleep(Duration::from_millis(2));
    }
}

#[test]
fn navigation_transaction_blocks_hello_until_the_view_is_reconciled() {
    let f = Fixture::new(Mode::Normal);
    let mut c = f.client();
    let navigation = c.navigation_guard();
    let transaction = navigation.lock().unwrap();
    c.start("camera-a", || {}).unwrap();
    counted(&f.connections); // Authenticated RPC and data connection have completed.
    thread::sleep(Duration::from_millis(100));
    assert_eq!(
        f.opens.load(Ordering::Acquire),
        0,
        "Capture opened during an unreconciled view transaction"
    );
    c.reconcile(None, false);
    // Cancellation must also complete while the UI still holds its transaction.
    until(&mut c, Phase::Off, 1);
    assert!(c.take_frame().is_none());
    drop(transaction);
    assert_eq!(f.opens.load(Ordering::Acquire), 0);
}

#[test]
fn releasing_navigation_allows_live_frames_and_drop_remains_cancellable_while_held() {
    let f = Fixture::new(Mode::Normal);
    let mut c = f.client();
    let navigation = c.navigation_guard();
    let transaction = navigation.lock().unwrap();
    c.start("camera-a", || {}).unwrap();
    counted(&f.connections);
    assert_eq!(f.opens.load(Ordering::Acquire), 0);
    drop(transaction);
    until(&mut c, Phase::Live, 2);
    assert!(c.take_frame().is_some());
    c.stop();
    until(&mut c, Phase::Off, 2);
    let f = Fixture::new(Mode::Normal);
    let mut c = f.client();
    let navigation = c.navigation_guard();
    let _transaction = navigation.lock().unwrap();
    c.start("camera-a", || {}).unwrap();
    counted(&f.connections);
    let now = Instant::now();
    drop(c);
    assert!(now.elapsed() < Duration::from_secs(1));
    assert_eq!(f.opens.load(Ordering::Acquire), 0);
}

#[test]
fn double_start_uses_one_request_and_only_the_latest_frame_then_confirms_stop() {
    let f = Fixture::new(Mode::Burst);
    let mut c = f.client();
    let updates = Arc::new(AtomicUsize::new(0));
    let signal = updates.clone();
    c.start("camera-a", move || {
        signal.fetch_add(1, Ordering::AcqRel);
    })
    .unwrap();
    assert!(c.start("camera-a", || {}).is_err());
    until(&mut c, Phase::Live, 2);
    let deadline = Instant::now() + Duration::from_secs(2);
    while updates.load(Ordering::Acquire) < 50 {
        assert!(Instant::now() < deadline);
        thread::sleep(Duration::from_millis(2));
    }
    let frame = c.take_frame().unwrap();
    assert_eq!(frame.sequence, 50);
    assert_eq!(frame.rgb, vec![frame.sequence as u8; 6]);
    assert!(c.take_frame().is_none());
    c.stop();
    assert!(c.take_frame().is_none());
    until(&mut c, Phase::Off, 2);
    assert_eq!(f.requests.load(Ordering::Acquire), 1);
    assert_eq!(f.opens.load(Ordering::Acquire), 1);
    counted(&f.cleanups);
}
#[test]
fn cancelling_pending_rpc_returns_promptly_and_late_reply_never_subscribes() {
    let f = Fixture::new(Mode::DelayRpc);
    let mut c = f.client();
    c.start("camera-a", || {}).unwrap();
    counted(&f.requests);
    let now = Instant::now();
    c.stop();
    until(&mut c, Phase::Off, 1);
    assert!(now.elapsed() < Duration::from_millis(200));
    thread::sleep(Duration::from_millis(450));
    c.poll();
    assert_eq!(c.phase(), Phase::Off);
    assert_eq!(f.opens.load(Ordering::Acquire), 0);
}
#[test]
fn wrong_descriptor_or_frame_identity_is_rejected_without_exposing_pixels() {
    for mode in [Mode::WrongDevice, Mode::WrongSession, Mode::WrongFrame] {
        let f = Fixture::new(mode);
        let mut c = f.client();
        c.start("camera-a", || {}).unwrap();
        until(&mut c, Phase::Error, 2);
        assert!(c.take_frame().is_none());
        if !matches!(mode, Mode::WrongFrame) {
            assert_eq!(f.opens.load(Ordering::Acquire), 0);
        }
    }
}
#[test]
fn retry_after_error_uses_new_session_and_can_stop_before_first_frame() {
    let f = Fixture::new(Mode::FailFirst);
    let mut c = f.client();
    c.start("camera-a", || {}).unwrap();
    until(&mut c, Phase::Error, 2);
    let old = c.session_id();
    c.start("camera-a", || {}).unwrap();
    until(&mut c, Phase::Live, 2);
    assert_ne!(old, c.session_id());
    c.stop();
    until(&mut c, Phase::Off, 2);
    let f = Fixture::new(Mode::DelayFrame);
    let mut c = f.client();
    c.start("camera-a", || {}).unwrap();
    counted(&f.opens);
    c.stop();
    until(&mut c, Phase::Off, 2);
    assert!(c.take_frame().is_none());
    counted(&f.cleanups);
}
#[test]
fn view_changes_cancel_pending_or_live_work_and_drop_joins_it() {
    for mode in [Mode::DelayRpc, Mode::Normal] {
        let f = Fixture::new(mode);
        let mut c = f.client();
        c.start("camera-a", || {}).unwrap();
        counted(&f.requests);
        if matches!(mode, Mode::Normal) {
            until(&mut c, Phase::Live, 2);
        }
        c.reconcile(Some("another-camera"), true);
        until(&mut c, Phase::Off, 2);
        assert!(c.take_frame().is_none());
    }
    let f = Fixture::new(Mode::Normal);
    let mut c = f.client();
    c.start("camera-a", || {}).unwrap();
    until(&mut c, Phase::Live, 2);
    let now = Instant::now();
    drop(c);
    assert!(now.elapsed() < Duration::from_secs(2));
    counted(&f.cleanups);
}
#[test]
fn overall_start_deadline_includes_rpc_and_live_stalls_do_not_retain_a_frame() {
    let f = Fixture::new(Mode::TimeoutRpc);
    let mut c = f.client();
    let now = Instant::now();
    c.start("camera-a", || {}).unwrap();
    until(&mut c, Phase::Error, 7);
    assert!(now.elapsed() >= Duration::from_secs(4) && now.elapsed() < Duration::from_secs(6));
    assert_eq!(f.opens.load(Ordering::Acquire), 0);
    let f = Fixture::new(Mode::Stall);
    let mut c = f.client();
    c.start("camera-a", || {}).unwrap();
    until(&mut c, Phase::Live, 2);
    until(&mut c, Phase::Error, 5);
    assert!(c.take_frame().is_none());
}

#[test]
fn missing_ack_and_interrupted_frame_never_confirm_stopped() {
    for mode in [Mode::NoAck, Mode::Partial] {
        let f = Fixture::new(mode);
        let mut c = f.client();
        c.start("camera-a", || {}).unwrap();
        counted(&f.opens);
        c.stop();
        until(&mut c, Phase::Error, 2);
        assert!(c.take_frame().is_none());
        counted(&f.cleanups);
    }
}
