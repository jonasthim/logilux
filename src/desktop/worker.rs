mod hotplug;
use crate::{
    client::{
        Client, ensure_service,
        upgrade::{ServicePeer, UpgradeNotice, restart_service},
    },
    error::Error,
    protocol::{Request, Response},
};
use std::{
    io::{self, Read, Write},
    os::{
        fd::{AsRawFd, RawFd},
        unix::net::UnixStream,
    },
    path::PathBuf,
    sync::{
        Arc, Weak,
        mpsc::{self, Receiver, Sender, TryRecvError},
    },
    time::{Duration, Instant},
};
#[derive(Debug)]
// Replies already occupied this size before adding the rare topology event.
// Keep the serial worker's hot reply path free of an extra allocation.
#[allow(clippy::large_enum_variant)]
pub(super) enum Event {
    Reply {
        request: Option<Request>,
        result: std::result::Result<Response, Failure>,
    },
    AutomaticReadReply {
        device_id: String,
        connection_epoch: u64,
        result: std::result::Result<Response, Failure>,
        completed_at: Instant,
    },
    DevicesChanged(TopologyChanges),
}
#[derive(Clone, Debug, PartialEq, Eq)]
struct DeviceChange {
    node: Option<PathBuf>,
    path: PathBuf,
}
#[derive(Default, Debug)]
pub(super) struct TopologyChanges {
    pub paths: Vec<PathBuf>,
    pub nodes: Vec<PathBuf>,
    pub all: bool,
}
impl TopologyChanges {
    fn add(&mut self, change: DeviceChange) {
        if self.all {
            return;
        }
        let additional = usize::from(!self.paths.contains(&change.path))
            + usize::from(
                change
                    .node
                    .as_ref()
                    .is_some_and(|node| !self.nodes.contains(node)),
            );
        if self.paths.len() + self.nodes.len() + additional > 128 {
            self.paths.clear();
            self.nodes.clear();
            self.all = true;
            return;
        }
        if !self.paths.contains(&change.path) {
            self.paths.push(change.path);
        }
        if let Some(node) = change.node
            && !self.nodes.contains(&node)
        {
            self.nodes.push(node);
        }
    }
    fn empty(&self) -> bool {
        !self.all && self.paths.is_empty() && self.nodes.is_empty()
    }
}
#[derive(Clone, Debug)]
pub struct Failure {
    pub message: String,
    pub upgrade: Option<UpgradeNotice>,
    pub reachable: bool,
    pub headset_offline: bool,
    pub adjustment_dispatched: Option<bool>,
    pub topology_invalidated: bool,
}
impl std::ops::Deref for Failure {
    type Target = str;
    fn deref(&self) -> &str {
        &self.message
    }
}
impl From<String> for Failure {
    fn from(message: String) -> Self {
        Self {
            message,
            upgrade: None,
            reachable: true,
            headset_offline: false,
            adjustment_dispatched: None,
            topology_invalidated: false,
        }
    }
}
impl From<&str> for Failure {
    fn from(message: &str) -> Self {
        message.to_owned().into()
    }
}
impl From<Error> for Failure {
    fn from(error: Error) -> Self {
        let message = error.to_string();
        let reachable = matches!(
            error,
            Error::Remote { .. } | Error::Model(_) | Error::Store(_)
        );
        let headset_offline = matches!(
            &error,
            Error::Remote { kind, .. } if kind == crate::protocol::RemoteError::HEADSET_OFFLINE
        );
        let upgrade = if let Error::Upgrade(notice) = error {
            Some(*notice)
        } else {
            None
        };
        Self {
            message,
            upgrade,
            reachable,
            headset_offline,
            adjustment_dispatched: None,
            topology_invalidated: false,
        }
    }
}
enum WorkerCommand {
    Request(Request),
    Restart(ServicePeer),
}

#[derive(Clone)]
enum CommandSender {
    Worker(Sender<WorkerCommand>),
    #[cfg(test)]
    Fixture(Sender<Request>),
}

/// A request queue with a pollable wakeup. Dropping the last sender also wakes
/// the worker through socket EOF; no monitor thread retains the queue sender.
#[derive(Clone)]
pub(super) struct RequestSender {
    tx: CommandSender,
    wake: Option<Arc<UnixStream>>,
}

#[cfg(test)]
impl From<Sender<Request>> for RequestSender {
    fn from(tx: Sender<Request>) -> Self {
        Self {
            tx: CommandSender::Fixture(tx),
            wake: None,
        }
    }
}

impl RequestSender {
    pub fn restart_service(&self, peer: ServicePeer) -> Result<(), ()> {
        self.enqueue(WorkerCommand::Restart(peer))
    }

    pub fn send(&self, request: Request) -> Result<(), ()> {
        self.enqueue(WorkerCommand::Request(request))
    }

    fn enqueue(&self, command: WorkerCommand) -> Result<(), ()> {
        match &self.tx {
            CommandSender::Worker(tx) => tx.send(command).map_err(|_| ())?,
            #[cfg(test)]
            CommandSender::Fixture(tx) => {
                let request = match command {
                    WorkerCommand::Request(request) => request,
                    WorkerCommand::Restart(_) => Request::Snapshot,
                };
                tx.send(request).map_err(|_| ())?;
            }
        }
        if let Some(wake) = &self.wake {
            // A full nonblocking wake socket is already readable. Other failures
            // retain the periodic fallback; the queued command is never lost.
            let _ = (&**wake).write(&[1]);
        }
        Ok(())
    }
}

fn request_channel() -> io::Result<(RequestSender, Receiver<WorkerCommand>, UnixStream)> {
    let (writer, reader) = UnixStream::pair()?;
    writer.set_nonblocking(true)?;
    reader.set_nonblocking(true)?;
    let (tx, rx) = mpsc::channel();
    Ok((
        RequestSender {
            tx: CommandSender::Worker(tx),
            wake: Some(Arc::new(writer)),
        },
        rx,
        reader,
    ))
}
pub(super) fn spawn(
    state: PathBuf,
    ctx: eframe::egui::Context,
) -> io::Result<(RequestSender, Receiver<Event>)> {
    let (tx, rx, wake) = request_channel()?;
    let (out, events) = mpsc::channel();
    let firmware_client = Client::new(&state);
    let background = BackgroundFirmware {
        read: Arc::new(move |request| firmware_client.request(request).map_err(Failure::from)),
        wake: Arc::downgrade(tx.wake.as_ref().expect("worker wake socket")),
    };
    std::thread::Builder::new()
        .name("logilux-service".into())
        .spawn(move || {
            let client = Client::new(&state);
            run_worker(
                rx,
                wake,
                hotplug::Monitor::new,
                out,
                (Duration::from_secs(3), Some(background)),
                |command| {
                    let result = match command {
                        WorkerCommand::Restart(peer) => restart_service(&state, &peer)
                            .and_then(|_| client.request(Request::Snapshot)),
                        WorkerCommand::Request(operation) => {
                            let snapshot = matches!(operation, Request::Snapshot);
                            client.request(operation.clone()).or_else(|error| {
                                // Recover inventory only. Replaying a failed change
                                // could affect a replacement device or service.
                                if snapshot
                                    && matches!(
                                        error,
                                        Error::Io(_)
                                            | Error::Json(_)
                                            | Error::Timeout
                                            | Error::ServiceBuild { .. }
                                    )
                                {
                                    ensure_service(&state).and_then(|_| client.request(operation))
                                } else {
                                    Err(error)
                                }
                            })
                        }
                    };
                    result.map_err(Failure::from)
                },
                || ctx.request_repaint(),
            );
        })?;
    Ok((tx, events))
}
trait DeviceMonitor {
    fn fd(&self) -> RawFd;
    fn drain(&mut self) -> io::Result<Vec<DeviceChange>>;
}
struct HotplugState<M> {
    monitor: Option<M>,
    pending: hotplug::Debounce,
    topology: TopologyChanges,
    failed: bool,
    recovering_inventory: bool,
    generation: u64,
}
impl<M: DeviceMonitor> HotplugState<M> {
    fn invalidate_inventory(&mut self) {
        self.generation = self.generation.wrapping_add(1);
        self.recovering_inventory = true;
        self.topology = TopologyChanges {
            all: true,
            ..Default::default()
        };
        self.pending = Default::default();
    }

    fn consume(&mut self, changed: io::Result<Vec<DeviceChange>>) -> bool {
        match changed {
            Ok(changes) if !changes.is_empty() => {
                self.generation = self.generation.wrapping_add(1);
                // Publishing the notification consumes its paths. Keep queued
                // device work blocked until a snapshot confirms the inventory.
                self.recovering_inventory = true;
                for change in changes {
                    self.topology.add(change);
                }
                self.pending.changed(Instant::now());
                true
            }
            Ok(_) => false,
            Err(error) => {
                eprintln!("Device events stopped; using periodic discovery: {error}");
                self.monitor = None;
                self.failed = true;
                self.invalidate_inventory();
                true
            }
        }
    }
    fn drain(&mut self) -> bool {
        let Some(monitor) = self.monitor.as_mut() else {
            return false;
        };
        let changed = monitor.drain();
        self.consume(changed)
    }
    fn publish(&mut self, out: &Sender<Event>) -> bool {
        self.topology.empty()
            || out
                .send(Event::DevicesChanged(std::mem::take(&mut self.topology)))
                .is_ok()
    }
}

type FirmwareRead = dyn Fn(Request) -> Result<Response, Failure> + Send + Sync;

struct BackgroundFirmware {
    read: Arc<FirmwareRead>,
    wake: Weak<UnixStream>,
}

impl BackgroundFirmware {
    fn start(&self, request: Request) -> io::Result<Receiver<Result<Response, Failure>>> {
        let (send, receive) = mpsc::channel();
        let (read, wake) = (self.read.clone(), self.wake.clone());
        std::thread::Builder::new()
            .name("logilux-firmware-check".into())
            .spawn(move || {
                let _ = send.send(read(request));
                if let Some(wake) = wake.upgrade() {
                    let _ = (&*wake).write(&[1]);
                }
            })?;
        Ok(receive)
    }
}

struct PendingFirmware {
    request: Request,
    generation: u64,
    result: Receiver<Result<Response, Failure>>,
}

fn run_worker<M: DeviceMonitor>(
    rx: Receiver<WorkerCommand>,
    mut wake: UnixStream,
    mut subscribe: impl FnMut() -> io::Result<M>,
    out: Sender<Event>,
    (interval, background): (Duration, Option<BackgroundFirmware>),
    mut execute: impl FnMut(WorkerCommand) -> Result<Response, Failure>,
    repaint: impl Fn(),
) {
    // Subscribe before the first snapshot, including after a lost socket.
    let monitor = subscribe()
        .inspect_err(|error| {
            eprintln!("Device events unavailable; using periodic discovery: {error}");
        })
        .ok();
    let mut next_subscribe = Instant::now();
    if monitor.is_none() {
        next_subscribe += interval;
    }
    let mut hotplug = HotplugState {
        monitor,
        pending: Default::default(),
        topology: Default::default(),
        failed: false,
        recovering_inventory: false,
        generation: 0,
    };
    let publish = |pending, result| {
        let event = match pending {
            Some(Request::AutomaticReadDevice {
                device_id,
                connection_epoch,
            }) => Event::AutomaticReadReply {
                device_id,
                connection_epoch,
                result,
                completed_at: Instant::now(),
            },
            request => Event::Reply { request, result },
        };
        let alive = out.send(event).is_ok();
        repaint();
        alive
    };
    let send = |pending: Option<Request>,
                execute: &mut dyn FnMut(WorkerCommand) -> Result<Response, Failure>,
                hotplug: &mut HotplugState<M>| {
        let mutation = matches!(
            &pending,
            Some(
                Request::SetCameraControl(_)
                    | Request::PairingStart { .. }
                    | Request::PairingRemove { .. }
                    | Request::AdjustWheel { .. }
                    | Request::CalibrateWheel { .. }
                    | Request::WheelCombinedPedals {
                        change: Some(_),
                        ..
                    }
                    | Request::WheelAccessory {
                        change: Some(_),
                        ..
                    }
                    | Request::WheelPedalCurve {
                        change: Some(_),
                        ..
                    }
                    | Request::WheelProfileNames {
                        change: Some(_),
                        ..
                    }
                    | Request::ApplyOnboardProfile { .. }
                    | Request::SetOnboardProfileEnabled { .. }
                    | Request::SelectOnboardProfile { .. }
                    | Request::ApplyDevice { .. }
                    | Request::SetHostControl { .. }
                    | Request::ArmButtonMacro { .. }
                    | Request::AssignmentReporting {
                        change: Some(_),
                        ..
                    }
                    | Request::ApplyButtonMappings { .. }
                    | Request::HeadsetMic {
                        change: Some(_),
                        ..
                    }
            )
        );
        let device_bound = mutation
            || matches!(
                &pending,
                Some(
                    Request::ProbeDevice { .. }
                        | Request::FirmwareVersions { .. }
                        | Request::FirmwareUpdates { .. }
                        | Request::PairingInventory { .. }
                        | Request::OnboardProfiles { .. }
                        | Request::AssignmentControls { .. }
                        | Request::AssignmentReporting { .. }
                        | Request::HeadsetMic { .. }
                        | Request::WheelAxes { .. }
                        | Request::WheelCombinedPedals { .. }
                        | Request::WheelPedalCurve { .. }
                        | Request::WheelAccessory { .. }
                        | Request::WheelProfileNames { .. }
                        | Request::CameraControls { .. }
                        | Request::AutomaticReadDevice { .. }
                )
            );
        let queued_change = mutation && {
            let drained = hotplug.drain();
            drained || !hotplug.topology.empty()
        };
        let recovery_snapshot =
            hotplug.recovering_inventory && matches!(&pending, None | Some(Request::Snapshot));
        let generation = hotplug.generation;
        let dispatched = !queued_change && !(device_bound && hotplug.recovering_inventory);
        let mut result = if queued_change {
            Err("Device topology changed before this adjustment; refresh controls before continuing.".into())
        } else if device_bound && hotplug.recovering_inventory {
            let mut failure: Failure =
                "Refreshing device inventory. Try again when the device is ready.".into();
            failure.adjustment_dispatched = mutation.then_some(false);
            failure.topology_invalidated = true;
            Err(failure)
        } else {
            execute(WorkerCommand::Request(
                pending.clone().unwrap_or(Request::Snapshot),
            ))
        };
        let changed = device_bound && {
            let drained = hotplug.drain();
            drained || !hotplug.topology.empty()
        };
        if recovery_snapshot {
            hotplug.drain();
            if hotplug.generation != generation {
                result = Err(
                    "Device topology changed during this refresh; checking devices again.".into(),
                );
            } else if matches!(&result, Ok(Response::Snapshot(_))) {
                hotplug.recovering_inventory = false;
            }
            if !hotplug.publish(&out) {
                return false;
            }
        }
        if queued_change || changed {
            // Reject conservatively even for a simultaneous change on another
            // interface: no observation from before queued hotplug becomes fresh.
            if !hotplug.publish(&out) {
                return false;
            }
            let mut failure: Failure = if queued_change {
                "Device topology changed before this adjustment; refresh controls before continuing."
            } else if mutation {
                "Device topology changed during this adjustment; refresh controls before continuing."
            } else {
                "Device topology changed during this read; refreshing inventory before retry."
            }.into();
            failure.adjustment_dispatched = mutation.then_some(dispatched);
            failure.topology_invalidated = true;
            result = Err(failure);
        }
        publish(pending, result)
    };
    if !send(None, &mut execute, &mut hotplug) {
        return;
    }
    let mut next_status = Instant::now() + interval;
    let mut firmware: Option<PendingFirmware> = None;

    loop {
        if hotplug.monitor.is_none() && Instant::now() >= next_subscribe {
            next_subscribe = Instant::now() + interval;
            if let Ok(monitor) = subscribe() {
                hotplug.monitor = Some(monitor);
                hotplug.invalidate_inventory();
                next_status = Instant::now();
            }
        }
        if std::mem::take(&mut hotplug.failed) {
            next_status = Instant::now();
        }
        if let Some(check) = &firmware {
            let result = match check.result.try_recv() {
                Ok(result) => Some(result),
                Err(TryRecvError::Disconnected) => Some(Err("Firmware check ended early".into())),
                Err(TryRecvError::Empty) => None,
            };
            if let Some(mut result) = result {
                let check = firmware.take().expect("finished firmware check");
                hotplug.drain();
                if check.generation != hotplug.generation || !hotplug.topology.empty() {
                    if !hotplug.publish(&out) {
                        return;
                    }
                    result = Err("Device topology changed during this read; refreshing inventory before retry.".into());
                }
                if !publish(Some(check.request), result) {
                    return;
                }
            }
        }
        // All device observations still pass through this worker's topology fence.
        // Only the read-only firmware socket waits outside the command queue.
        match rx.try_recv() {
            Ok(WorkerCommand::Restart(peer)) => {
                if !publish(
                    Some(Request::Snapshot),
                    execute(WorkerCommand::Restart(peer)),
                ) {
                    return;
                }
                continue;
            }
            Ok(WorkerCommand::Request(command @ Request::FirmwareUpdates { .. }))
                if background.is_some() =>
            {
                let result = if firmware.is_some() {
                    Err("A firmware update check is already running.".into())
                } else {
                    hotplug.drain();
                    if hotplug.recovering_inventory || !hotplug.topology.empty() {
                        if !hotplug.publish(&out) {
                            return;
                        }
                        Err("Device topology changed before this read; refreshing inventory before retry.".into())
                    } else {
                        background
                            .as_ref()
                            .expect("firmware reader")
                            .start(command.clone())
                            .map_err(|error| error.to_string().into())
                    }
                };
                match result {
                    Ok(result) => {
                        firmware = Some(PendingFirmware {
                            request: command,
                            generation: hotplug.generation,
                            result,
                        });
                    }
                    Err(error) => {
                        if !publish(Some(command), Err(error)) {
                            return;
                        }
                    }
                }
                continue;
            }
            Ok(WorkerCommand::Request(command)) => {
                if !send(Some(command), &mut execute, &mut hotplug) {
                    return;
                }
                continue;
            }
            Err(TryRecvError::Disconnected) => return,
            Err(TryRecvError::Empty) => {}
        }
        // Drain wake bytes, then recheck the queue. A concurrent send between
        // try_recv and drain must not leave a queued command asleep in poll.
        let mut bytes = [0; 256];
        match wake.read(&mut bytes) {
            Ok(0) => return,
            Ok(_) => continue,
            Err(error) if error.kind() == io::ErrorKind::WouldBlock => {}
            Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
            Err(_) => return,
        }
        let now = Instant::now();
        if hotplug.pending.take_due(now) || now >= next_status {
            if !hotplug.publish(&out) {
                return;
            }
            repaint();
            if !send(None, &mut execute, &mut hotplug) {
                return;
            }
            next_status = Instant::now() + interval;
            continue;
        }
        let deadline = hotplug
            .pending
            .deadline()
            .into_iter()
            .chain(hotplug.monitor.is_none().then_some(next_subscribe))
            .fold(next_status, Instant::min);
        let mut descriptors = [
            libc::pollfd {
                fd: wake.as_raw_fd(),
                events: libc::POLLIN,
                revents: 0,
            },
            libc::pollfd {
                fd: hotplug.monitor.as_ref().map_or(-1, DeviceMonitor::fd),
                events: libc::POLLIN,
                revents: 0,
            },
        ];
        let timeout = deadline
            .saturating_duration_since(now)
            .as_millis()
            .max(1)
            .min(i32::MAX as u128) as i32;
        // SAFETY: descriptors is a live two-element pollfd array; all nonnegative
        // fds are owned by this worker for the entire call. poll does not retain it.
        let ready = unsafe {
            libc::poll(
                descriptors.as_mut_ptr(),
                descriptors.len() as libc::nfds_t,
                timeout,
            )
        };
        if ready < 0 {
            if io::Error::last_os_error().kind() == io::ErrorKind::Interrupted {
                continue;
            }
            return;
        }
        let events = descriptors[1].revents;
        if events != 0 {
            if events & (libc::POLLERR | libc::POLLHUP | libc::POLLNVAL) != 0 {
                hotplug.consume(Err(io::Error::other("device event socket closed")));
            } else {
                hotplug.drain();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        io,
        os::{
            fd::{AsRawFd, RawFd},
            unix::net::UnixDatagram,
        },
        sync::{Arc, Mutex},
        time::Instant,
    };

    fn expected_request(command: WorkerCommand) -> Request {
        match command {
            WorkerCommand::Request(request) => request,
            WorkerCommand::Restart(_) => panic!("unexpected restart"),
        }
    }

    struct FakeMonitor(UnixDatagram);
    impl DeviceMonitor for FakeMonitor {
        fn fd(&self) -> RawFd {
            self.0.as_raw_fd()
        }
        fn drain(&mut self) -> io::Result<Vec<DeviceChange>> {
            let mut changed = Vec::new();
            loop {
                let mut byte = [0];
                match self.0.recv(&mut byte) {
                    Ok(_) if byte[0] == 255 => {
                        return Err(io::Error::other("monitor disconnected"));
                    }
                    Ok(_) => changed.push(DeviceChange {
                        node: Some("/dev/fixture".into()),
                        path: "/sys/fixture".into(),
                    }),
                    Err(e) if e.kind() == io::ErrorKind::WouldBlock => return Ok(changed),
                    Err(e) => return Err(e),
                }
            }
        }
    }
    fn monitor_once(monitor: UnixDatagram) -> impl FnMut() -> io::Result<FakeMonitor> {
        let mut monitor = Some(FakeMonitor(monitor));
        move || monitor.take().ok_or_else(monitor_unavailable)
    }

    fn monitor_unavailable() -> io::Error {
        io::Error::other("fixture monitor unavailable")
    }
    type Fixture = (
        RequestSender,
        Receiver<Event>,
        UnixDatagram,
        std::thread::JoinHandle<()>,
        Arc<Mutex<Vec<Request>>>,
    );
    fn fixture(interval: Duration) -> Fixture {
        let (tx, rx, wake) = request_channel().unwrap();
        let (monitor, trigger) = UnixDatagram::pair().unwrap();
        monitor.set_nonblocking(true).unwrap();
        let (out, events) = mpsc::channel();
        let calls = Arc::new(Mutex::new(Vec::new()));
        let seen = calls.clone();
        let worker = std::thread::spawn(move || {
            run_worker(
                rx,
                wake,
                monitor_once(monitor),
                out,
                (interval, None),
                move |command| {
                    let request = expected_request(command);
                    seen.lock().unwrap().push(request);
                    Ok(Response::Snapshot(Box::default()))
                },
                || {},
            );
        });
        events.recv_timeout(Duration::from_secs(1)).unwrap(); // Initial snapshot.
        (tx, events, trigger, worker, calls)
    }
    #[test]
    fn restart_approval_belongs_to_the_queued_restart() {
        let (tx, rx, wake) = request_channel().unwrap();
        let (out, events) = mpsc::channel();
        let peer = ServicePeer {
            pid: 12,
            uid: 1000,
            device: 42,
            inode: 99,
        };
        tx.send(Request::CancelMacro).unwrap();
        tx.restart_service(peer.clone()).unwrap();
        tx.send(Request::Snapshot).unwrap();
        drop(tx);

        let mut executed = Vec::new();
        run_worker::<FakeMonitor>(
            rx,
            wake,
            || Err(monitor_unavailable()),
            out,
            (Duration::from_secs(60), None),
            |command| {
                executed.push(command);
                Ok(Response::Snapshot(Box::default()))
            },
            || {},
        );
        assert!(matches!(
            executed.as_slice(),
            [
                WorkerCommand::Request(Request::Snapshot),
                WorkerCommand::Request(Request::CancelMacro),
                WorkerCommand::Restart(observed),
                WorkerCommand::Request(Request::Snapshot)
            ] if observed == &peer
        ));
        assert_eq!(events.try_iter().count(), 4);
    }

    #[test]
    fn pending_firmware_keeps_commands_responsive_and_rejects_replaced_devices() {
        let (tx, rx, wake) = request_channel().unwrap();
        let (monitor, trigger) = UnixDatagram::pair().unwrap();
        monitor.set_nonblocking(true).unwrap();
        let (out, events) = mpsc::channel();
        let (entered_tx, entered) = mpsc::channel();
        let (release, resume) = mpsc::channel();
        let resume = Mutex::new(resume);
        let background = BackgroundFirmware {
            wake: Arc::downgrade(tx.wake.as_ref().unwrap()),
            read: Arc::new(move |request| {
                let Request::FirmwareUpdates { device_id, .. } = request else {
                    panic!("expected a firmware lookup");
                };
                entered_tx.send(()).unwrap();
                resume
                    .lock()
                    .unwrap()
                    .recv_timeout(Duration::from_secs(3))
                    .unwrap();
                Ok(Response::FirmwareUpdates {
                    device_id,
                    updates: crate::devices::firmware::updates::UpdateCheck::NotListed,
                    approval: None,
                })
            }),
        };
        let worker = std::thread::spawn(move || {
            run_worker(
                rx,
                wake,
                monitor_once(monitor),
                out,
                (Duration::from_secs(60), Some(background)),
                |command| match expected_request(command) {
                    Request::Snapshot => Ok(Response::Snapshot(Box::default())),
                    Request::CancelMacro => Ok(Response::Message("Macro stopped".into())),
                    _ => panic!("firmware lookup blocked the command queue"),
                },
                || {},
            );
        });
        let reply = || events.recv_timeout(Duration::from_secs(1)).unwrap();
        let check = || Request::FirmwareUpdates {
            device_id: "camera".into(),
            connection_epoch: 1,
        };
        assert!(matches!(reply(), Event::Reply { request: None, .. }));
        for disconnect in [true, false] {
            tx.send(check()).unwrap();
            entered.recv_timeout(Duration::from_secs(1)).unwrap();
            tx.send(Request::CancelMacro).unwrap();
            assert!(matches!(
                reply(),
                Event::Reply {
                    request: Some(Request::CancelMacro),
                    result: Ok(Response::Message(_)),
                }
            ));
            tx.send(check()).unwrap();
            assert!(matches!(reply(), Event::Reply {
                request: Some(Request::FirmwareUpdates { .. }), result: Err(error),
            } if error.message.contains("already running")));
            if disconnect {
                trigger.send(&[1]).unwrap();
                assert!(matches!(reply(), Event::DevicesChanged(_)));
                assert!(matches!(reply(), Event::Reply { request: None, .. }));
            }
            release.send(()).unwrap();
            let Event::Reply {
                request: Some(Request::FirmwareUpdates { .. }),
                result,
            } = reply()
            else {
                panic!("expected firmware result");
            };
            if disconnect {
                assert!(result.unwrap_err().message.contains("topology changed"));
            } else {
                assert!(matches!(result, Ok(Response::FirmwareUpdates { .. })));
            }
        }
        drop(tx);
        worker.join().unwrap();
    }

    #[test]
    fn microphone_status_requests_and_hotplug_have_independent_refreshes() {
        let (tx, events, trigger, join, calls) = fixture(Duration::from_secs(60));
        for _ in 0..4 {
            tx.send(Request::MicrophoneStatus).unwrap();
            assert!(matches!(
                events.recv_timeout(Duration::from_secs(1)).unwrap(),
                Event::Reply {
                    request: Some(Request::MicrophoneStatus),
                    ..
                }
            ));
        }
        trigger.send(&[1]).unwrap();
        assert!(matches!(
            events.recv_timeout(Duration::from_secs(1)).unwrap(),
            Event::DevicesChanged(_)
        ));
        assert!(matches!(
            events.recv_timeout(Duration::from_secs(1)).unwrap(),
            Event::Reply { request: None, .. }
        ));
        drop(tx);
        join.join().unwrap();
        assert!(matches!(
            calls.lock().unwrap().as_slice(),
            [
                Request::Snapshot,
                Request::MicrophoneStatus,
                Request::MicrophoneStatus,
                Request::MicrophoneStatus,
                Request::MicrophoneStatus,
                Request::Snapshot,
            ]
        ));
    }

    #[test]
    fn hotplug_wakes_idle_worker_and_coalesces_events_before_three_second_poll() {
        let (tx, events, trigger, join, calls) = fixture(Duration::from_secs(3));
        let start = Instant::now();
        for _ in 0..20 {
            trigger.send(&[1]).unwrap();
        }
        let changed = events.recv_timeout(Duration::from_secs(1));
        let event = events.recv_timeout(Duration::from_secs(1));
        drop(tx);
        join.join().unwrap();
        assert!(
            matches!(changed, Ok(Event::DevicesChanged(_))),
            "missing topology invalidation"
        );
        assert!(
            matches!(event, Ok(Event::Reply { .. })),
            "hotplug did not wake the worker"
        );
        assert!(start.elapsed() < Duration::from_secs(1));
        let calls = calls.lock().unwrap();
        assert_eq!(calls.len(), 2, "event burst made redundant requests");
        assert!(calls.iter().all(|r| matches!(r, Request::Snapshot)));
    }
    #[test]
    fn queued_hotplug_prevents_device_mutations_from_being_forwarded() {
        for operation in [
            Request::SetCameraControl(crate::camera::control_helper::ControlCommand {
                connection: "fixture-connection-1".into(),
                device_id: "fixture".into(),
                intent: uuid::Uuid::new_v4(),
                id: 123,
                value: 30,
                expected_current: 10,
            }),
            wheel_range_request(),
            Request::AssignmentReporting {
                device_id: "fixture".into(),
                connection_epoch: 1,
                control_id: 0xc3,
                change: Some(crate::devices::assignment_controls::Remap {
                    observation: uuid::Uuid::new_v4(),
                    target_id: 0x50,
                }),
            },
            headset_mic_request(Some(crate::headset_mic::Change::Gain(100))),
        ] {
            queued_device_mutation_is_fenced(operation);
        }
    }

    fn receiver_and_lighting_mutations() -> [Request; 2] {
        [
            Request::SetHostControl {
                device_id: "fixture".into(),
                enabled: true,
            },
            Request::ArmButtonMacro {
                id: uuid::Uuid::from_u128(42),
                device_id: "fixture".into(),
                control_id: 0xc3,
                proof: None,
            },
        ]
    }

    #[test]
    fn queued_hotplug_prevents_lighting_takeover_and_macro_arming() {
        for operation in receiver_and_lighting_mutations() {
            queued_device_mutation_is_fenced(operation);
        }
    }

    #[test]
    fn hotplug_during_lighting_takeover_or_macro_arming_invalidates_the_reply() {
        for operation in receiver_and_lighting_mutations() {
            blocked_device_operation_is_fenced(operation);
        }
    }

    fn headset_mic_request(change: Option<crate::headset_mic::Change>) -> Request {
        Request::HeadsetMic {
            device_id: "fixture".into(),
            connection_epoch: 1,
            change: change.map(|change| {
                let observed = serde_json::from_value(serde_json::json!({
                    "connection": [1, 2, 3], "gain_raw": {"numid": 6, "count": 1, "min": 0, "max": 74, "step": 1, "raw": [37, 0]}, "switch_raw": {"numid": 5, "count": 1, "min": 0, "max": 1, "step": 1, "raw": [1, 0]}, "gain": 50, "muted": false, "partly_muted": false
                }))
                .unwrap();
                (observed, change)
            }),
        }
    }

    fn queued_device_mutation_is_fenced(operation: Request) {
        let (tx, rx, wake) = request_channel().unwrap();
        let (monitor, trigger) = UnixDatagram::pair().unwrap();
        monitor.set_nonblocking(true).unwrap();
        let (out, events) = mpsc::channel();
        tx.send(operation).unwrap();
        trigger.send(&[1]).unwrap();
        let writes = Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let seen = writes.clone();
        let join = std::thread::spawn(move || {
            run_worker(
                rx,
                wake,
                monitor_once(monitor),
                out,
                (Duration::from_secs(60), None),
                move |command| {
                    let request = expected_request(command);
                    if !matches!(request, Request::Snapshot) {
                        seen.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                    }
                    Ok(Response::Snapshot(Box::default()))
                },
                || {},
            )
        });
        events.recv_timeout(Duration::from_secs(1)).unwrap();
        let changed = events.recv_timeout(Duration::from_secs(1)).unwrap();
        let reply = events.recv_timeout(Duration::from_secs(1)).unwrap();
        drop(tx);
        join.join().unwrap();
        assert_eq!(
            writes.load(std::sync::atomic::Ordering::SeqCst),
            0,
            "old queued intent reached the device service"
        );
        assert!(matches!(changed, Event::DevicesChanged(_)));
        assert!(matches!(reply, Event::Reply { result: Err(_), .. }));
    }
    #[test]
    fn hotplug_during_blocked_getter_invalidates_before_rejecting_its_old_reply() {
        for request in [
            Request::ProbeDevice {
                device_id: "fixture".into(),
            },
            Request::FirmwareVersions {
                device_id: "fixture".into(),
                connection_epoch: 1,
            },
            Request::FirmwareUpdates {
                device_id: "fixture".into(),
                connection_epoch: 1,
            },
            Request::PairingInventory {
                device_id: "fixture".into(),
                connection_epoch: 1,
            },
            Request::OnboardProfiles {
                device_id: "fixture".into(),
                connection_epoch: 1,
            },
            Request::AssignmentControls {
                device_id: "fixture".into(),
                connection_epoch: 1,
            },
            Request::AssignmentReporting {
                device_id: "fixture".into(),
                connection_epoch: 1,
                control_id: 0xc3,
                change: None,
            },
            headset_mic_request(None),
        ] {
            blocked_device_operation_is_fenced(request);
        }
    }
    #[test]
    fn hotplug_during_camera_adjustment_invalidates_before_its_reply() {
        blocked_device_operation_is_fenced(Request::SetCameraControl(
            crate::camera::control_helper::ControlCommand {
                connection: "fixture-connection-1".into(),
                device_id: "fixture".into(),
                intent: uuid::Uuid::from_u128(42),
                id: 123,
                value: 30,
                expected_current: 10,
            },
        ));
    }
    #[test]
    fn hotplug_during_headset_mic_adjustment_invalidates_before_its_reply() {
        blocked_device_operation_is_fenced(headset_mic_request(Some(
            crate::headset_mic::Change::Mute(true),
        )));
    }

    #[test]
    fn hotplug_during_wheel_adjustment_invalidates_before_its_reply() {
        blocked_device_operation_is_fenced(wheel_range_request());
    }

    #[test]
    fn hotplug_during_wheel_calibration_invalidates_before_its_reply() {
        blocked_device_operation_is_fenced(Request::CalibrateWheel {
            device_id: "fixture".into(),
            connection_epoch: 1,
            connection: [1, 2, 3, 4, 5, 6],
        });
    }

    #[test]
    fn hotplug_during_combined_pedal_adjustment_invalidates_before_its_reply() {
        use crate::devices::wheel::{PedalChange, PedalMode};
        blocked_device_operation_is_fenced(Request::WheelCombinedPedals {
            device_id: "fixture".into(),
            connection_epoch: 1,
            connection: [1, 2, 3, 4, 5, 6],
            change: Some(PedalChange {
                connection: [1, 2, 3, 4, 5, 6],
                expected_mode: PedalMode::Separate,
                mode: PedalMode::AcceleratorBrake,
            }),
        });
    }

    #[test]
    fn hotplug_during_pedal_curve_read_marks_the_reply_retryable() {
        blocked_device_operation_is_fenced(Request::WheelPedalCurve {
            device_id: "fixture".into(),
            connection_epoch: 1,
            axis: crate::devices::wheel::PedalAxis::Throttle,
            connection: [1, 2, 3, 4, 5, 6],
            change: None,
        });
    }

    #[test]
    fn hotplug_during_pedal_curve_adjustment_invalidates_before_its_reply() {
        use crate::devices::wheel::{PedalAxis, PedalCurve, PedalCurveChange, PedalCurveEdit};
        blocked_device_operation_is_fenced(Request::WheelPedalCurve {
            device_id: "fixture".into(),
            connection_epoch: 1,
            axis: PedalAxis::Throttle,
            connection: [1, 2, 3, 4, 5, 6],
            change: Some(Box::new(PedalCurveChange {
                expected: PedalCurve {
                    connection: [1, 2, 3, 4, 5, 6],
                    loaded_points: 0,
                    maximum_points: 64,
                    sensitivity: None,
                    deadzone: None,
                },
                edit: PedalCurveEdit::Sensitivity(65),
            })),
        });
    }

    #[test]
    fn hotplug_during_wheel_accessory_adjustment_invalidates_before_its_reply() {
        use crate::devices::wheel::{AccessoryChange, AccessoryState};
        blocked_device_operation_is_fenced(Request::WheelAccessory {
            device_id: "fixture".into(),
            connection_epoch: 1,
            connection: [1, 2, 3, 4, 5, 6],
            change: Some(Box::new(AccessoryChange {
                expected: AccessoryState {
                    connection: [1, 2, 3, 4, 5, 6],
                    connected: None,
                    mode: None,
                    desktop: true,
                    control: None,
                },
                value: 55,
            })),
        });
    }

    fn wheel_range_request() -> Request {
        Request::AdjustWheel {
            device_id: "fixture".into(),
            change: crate::devices::wheel::Adjustment::Range(crate::devices::wheel::RangeChange {
                connection: [1, 2, 3, 4, 5, 6],
                expected_slot: None,
                expected_degrees: 540,
                degrees: 720,
            }),
        }
    }
    fn blocked_device_operation_is_fenced(operation: Request) {
        let expected_dispatch = match &operation {
            Request::WheelPedalCurve { change, .. } => Some(change.as_ref().map(|_| true)),
            Request::WheelAccessory { change, .. } => Some(change.as_ref().map(|_| true)),
            _ => None,
        };
        let (tx, rx, wake) = request_channel().unwrap();
        let (monitor, trigger) = UnixDatagram::pair().unwrap();
        monitor.set_nonblocking(true).unwrap();
        let (out, events) = mpsc::channel();
        let (entered_tx, entered) = mpsc::channel();
        let (release, resume) = mpsc::channel();
        let join = std::thread::spawn(move || {
            run_worker(
                rx,
                wake,
                monitor_once(monitor),
                out,
                (Duration::from_secs(60), None),
                move |command| {
                    let request = expected_request(command);
                    if !matches!(request, Request::Snapshot) {
                        entered_tx.send(()).unwrap();
                        resume.recv().unwrap();
                        Ok(Response::Message("obsolete unit reading".into()))
                    } else {
                        Ok(Response::Snapshot(Box::default()))
                    }
                },
                || {},
            )
        });
        events.recv_timeout(Duration::from_secs(1)).unwrap();
        tx.send(operation).unwrap();
        entered.recv_timeout(Duration::from_secs(1)).unwrap();
        trigger.send(&[1]).unwrap();
        release.send(()).unwrap();
        let first = events.recv_timeout(Duration::from_secs(1)).unwrap();
        let second = events.recv_timeout(Duration::from_secs(1)).unwrap();
        let fresh = events.recv_timeout(Duration::from_secs(1)).unwrap();
        drop(tx);
        join.join().unwrap();
        assert!(
            matches!(first, Event::DevicesChanged(_)),
            "old getter reply beat its queued topology invalidation"
        );
        assert!(
            matches!(
                second,
                Event::Reply {
                    result: Err(Failure {
                        topology_invalidated: true,
                        adjustment_dispatched,
                        ..
                    }),
                    ..
                } if expected_dispatch.is_none_or(|expected| adjustment_dispatched == expected)
            ),
            "read from an old unit was published or lost its topology marker"
        );
        assert!(matches!(
            fresh,
            Event::Reply {
                result: Ok(Response::Snapshot(_)),
                ..
            }
        ));
    }
    #[test]
    fn hotplug_seen_during_an_automatic_read_blocks_the_queued_camera_apply() {
        let (tx, rx, wake) = request_channel().unwrap();
        let (monitor, trigger) = UnixDatagram::pair().unwrap();
        monitor.set_nonblocking(true).unwrap();
        let (out, events) = mpsc::channel();
        let (entered_tx, entered) = mpsc::channel();
        let (release, resume) = mpsc::channel();
        let worker = std::thread::spawn(move || {
            run_worker(
                rx,
                wake,
                monitor_once(monitor),
                out,
                (Duration::from_secs(60), None),
                move |command| match expected_request(command) {
                    Request::Snapshot => Ok(Response::Snapshot(Box::default())),
                    Request::AutomaticReadDevice { .. } => {
                        entered_tx.send(()).unwrap();
                        resume.recv_timeout(Duration::from_secs(2)).unwrap();
                        Ok(Response::Message("Reading completed".into()))
                    }
                    Request::ApplyDevice {
                        camera_connection: Some(connection),
                        ..
                    } if connection == "fixture-new-connection" => {
                        Ok(Response::Message("Saved settings applied".into()))
                    }
                    other => panic!("Queued adjustment reached the service: {other:?}"),
                },
                || {},
            )
        });
        let next = || events.recv_timeout(Duration::from_secs(2)).unwrap();
        assert!(matches!(
            next(),
            Event::Reply {
                request: None,
                result: Ok(Response::Snapshot(_))
            }
        ));
        tx.send(Request::AutomaticReadDevice {
            device_id: "fixture".into(),
            connection_epoch: 1,
        })
        .unwrap();
        entered.recv_timeout(Duration::from_secs(2)).unwrap();

        tx.send(Request::ApplyDevice {
            device_id: "fixture".into(),
            profile_id: uuid::Uuid::from_u128(42),
            expected_revision: 3,
            camera_connection: Some("fixture-connection".into()),
        })
        .unwrap();
        trigger.send(&[1]).unwrap();
        release.send(()).unwrap();

        assert!(matches!(next(), Event::DevicesChanged(_)));
        assert!(matches!(
            next(),
            Event::AutomaticReadReply { result: Err(_), .. }
        ));
        assert!(matches!(
            next(),
            Event::Reply {
                request: Some(Request::ApplyDevice { .. }),
                result: Err(Failure {
                    adjustment_dispatched: Some(false),
                    ..
                })
            }
        ));
        assert!(matches!(
            next(),
            Event::Reply {
                request: None,
                result: Ok(Response::Snapshot(_))
            }
        ));
        tx.send(Request::ApplyDevice {
            device_id: "fixture".into(),
            profile_id: uuid::Uuid::from_u128(42),
            expected_revision: 3,
            camera_connection: Some("fixture-new-connection".into()),
        })
        .unwrap();
        assert!(matches!(
            next(),
            Event::Reply {
                request: Some(Request::ApplyDevice { .. }),
                result: Ok(Response::Message(_))
            }
        ));
        drop(tx);
        worker.join().unwrap();
    }

    #[test]
    fn commands_wake_worker_and_last_sender_drop_releases_it_promptly() {
        let (tx, events, _trigger, join, calls) = fixture(Duration::from_secs(60));
        let last = tx.clone();
        drop(tx);
        last.send(Request::StopMicrophone).unwrap();
        let event = events.recv_timeout(Duration::from_secs(1));
        let start = Instant::now();
        drop(last);
        join.join().unwrap();
        assert!(event.is_ok());
        assert!(start.elapsed() < Duration::from_secs(1));
        assert!(matches!(
            calls.lock().unwrap().last(),
            Some(Request::StopMicrophone)
        ));
    }
    #[test]
    fn monitor_failure_retains_periodic_discovery_and_manual_requests() {
        let (tx, events, trigger, join, _calls) = fixture(Duration::from_millis(100));
        trigger.send(&[255]).unwrap();
        let invalidated = events.recv_timeout(Duration::from_secs(1));
        let fallback = events.recv_timeout(Duration::from_secs(1));
        let periodic = events.recv_timeout(Duration::from_secs(1));
        tx.send(Request::StopMicrophone).unwrap();
        let deadline = Instant::now() + Duration::from_secs(1);
        let mut command_seen = false;
        while Instant::now() < deadline {
            if let Ok(event) = events.recv_timeout(Duration::from_millis(100))
                && matches!(
                    event,
                    Event::Reply {
                        request: Some(Request::StopMicrophone),
                        ..
                    }
                )
            {
                command_seen = true;
                break;
            }
        }
        drop(tx);
        join.join().unwrap();
        assert!(matches!(
            invalidated,
            Ok(Event::DevicesChanged(TopologyChanges { all: true, .. }))
        ));
        assert!(
            matches!(fallback, Ok(Event::Reply { .. }))
                && matches!(periodic, Ok(Event::Reply { .. }))
        );
        assert!(command_seen);
    }

    #[test]
    fn event_subscription_retries_after_startup_failure() {
        let (tx, rx, wake) = request_channel().unwrap();
        let (monitor, trigger) = UnixDatagram::pair().unwrap();
        monitor.set_nonblocking(true).unwrap();
        let (out, events) = mpsc::channel();
        let (subscribed, subscription) = mpsc::channel();
        let join = std::thread::spawn(move || {
            let mut attempts = [Err(monitor_unavailable()), Ok(FakeMonitor(monitor))].into_iter();
            run_worker(
                rx,
                wake,
                move || {
                    let result = attempts.next().unwrap();
                    if result.is_ok() {
                        subscribed.send(()).unwrap();
                    }
                    result
                },
                out,
                (Duration::from_millis(40), None),
                |_| Ok(Response::Snapshot(Box::default())),
                || {},
            );
        });
        let next = || events.recv_timeout(Duration::from_secs(2)).unwrap();
        assert!(matches!(
            next(),
            Event::Reply {
                request: None,
                result: Ok(_)
            }
        ));
        subscription.recv_timeout(Duration::from_secs(2)).unwrap();
        assert!(matches!(
            next(),
            Event::DevicesChanged(TopologyChanges { all: true, .. })
        ));
        assert!(matches!(
            next(),
            Event::Reply {
                request: None,
                result: Ok(_)
            }
        ));
        trigger.send(&[1]).unwrap();
        let deadline = Instant::now() + Duration::from_secs(2);
        loop {
            if let Event::DevicesChanged(changes) = next() {
                assert!(!changes.all);
                assert_eq!(changes.nodes, [PathBuf::from("/dev/fixture")]);
                break;
            }
            assert!(Instant::now() < deadline);
        }
        drop(tx);
        join.join().unwrap();
    }

    #[test]
    fn reconnects_and_rejects_inventory_from_before_a_new_usb_event() {
        let (tx, rx, wake) = request_channel().unwrap();
        let (monitor, lost) = UnixDatagram::pair().unwrap();
        let (replacement, trigger) = UnixDatagram::pair().unwrap();
        monitor.set_nonblocking(true).unwrap();
        replacement.set_nonblocking(true).unwrap();
        let (out, events) = mpsc::channel();
        let (reading, entered) = mpsc::channel();
        let (release, resume) = mpsc::channel();
        let join = std::thread::spawn(move || {
            let mut attempts = [monitor, replacement].into_iter();
            let mut snapshots = 0;
            run_worker(
                rx,
                wake,
                move || {
                    attempts
                        .next()
                        .map(FakeMonitor)
                        .ok_or_else(monitor_unavailable)
                },
                out,
                (Duration::from_secs(60), None),
                move |command| match expected_request(command) {
                    Request::Snapshot => {
                        snapshots += 1;
                        if snapshots == 2 {
                            reading.send(()).unwrap();
                            resume.recv_timeout(Duration::from_secs(2)).unwrap();
                        }
                        Ok(Response::Snapshot(Box::default()))
                    }
                    Request::StopMicrophone => Ok(Response::Message("stopped".into())),
                    other => panic!("Stale device adjustment reached the service: {other:?}"),
                },
                || {},
            );
        });
        let next = || events.recv_timeout(Duration::from_secs(2)).unwrap();
        assert!(matches!(
            next(),
            Event::Reply {
                request: None,
                result: Ok(_)
            }
        ));
        lost.send(&[255]).unwrap();
        assert!(matches!(
            next(),
            Event::DevicesChanged(TopologyChanges { all: true, .. })
        ));
        entered.recv_timeout(Duration::from_secs(2)).unwrap();
        trigger.send(&[1]).unwrap();
        tx.send(wheel_range_request()).unwrap();
        tx.send(Request::StopMicrophone).unwrap();
        release.send(()).unwrap();
        assert!(matches!(
            next(),
            Event::DevicesChanged(TopologyChanges { all: false, .. })
        ));
        assert!(matches!(
            next(),
            Event::Reply {
                request: None,
                result: Err(_)
            }
        ));
        assert!(matches!(
            next(),
            Event::Reply {
                request: Some(Request::AdjustWheel { .. }),
                result: Err(_)
            }
        ));
        assert!(matches!(
            next(),
            Event::Reply {
                request: Some(Request::StopMicrophone),
                result: Ok(_)
            }
        ));
        assert!(matches!(
            next(),
            Event::Reply {
                request: None,
                result: Ok(_)
            }
        ));
        trigger.send(&[1]).unwrap();
        assert!(matches!(
            next(),
            Event::DevicesChanged(TopologyChanges { all: false, .. })
        ));
        assert!(matches!(
            next(),
            Event::Reply {
                request: None,
                result: Ok(_)
            }
        ));
        drop(tx);
        join.join().unwrap();
    }

    #[test]
    fn topology_metadata_coalesces_duplicates_and_overflow_requests_full_invalidation() {
        let mut changes = TopologyChanges::default();
        for n in 0..128 {
            changes.add(DeviceChange {
                node: None,
                path: format!("/sys/device-{n}").into(),
            });
        }
        changes.add(DeviceChange {
            node: None,
            path: "/sys/device-0".into(),
        });
        assert!(!changes.all, "a duplicate at capacity is not overflow");
        changes.add(DeviceChange {
            node: None,
            path: "/sys/one-more-device".into(),
        });
        assert!(changes.all);
        assert!(changes.paths.is_empty() && changes.nodes.is_empty());
    }
}
