use super::{
    ApplicationDetection, ForegroundProcess, RETRY_INTERVAL, SAMPLE_EXPIRY, SAMPLE_INTERVAL,
    Sample, publish,
};
use std::{
    collections::HashMap,
    env, fs, io,
    path::PathBuf,
    sync::{
        Mutex,
        atomic::{AtomicBool, Ordering},
    },
    thread,
    time::{Duration, Instant},
};
use wayland_client::{
    Connection, Dispatch, Proxy, QueueHandle,
    backend::{ObjectId, WaylandError},
    protocol::{wl_callback, wl_registry},
};
use wayland_protocols_plasma::plasma_window_management::client::{
    org_kde_plasma_window as window, org_kde_plasma_window_management as management,
};

const WINDOW_MANAGEMENT_VERSION: u32 = 13;
const PING_INTERVAL: Duration = Duration::from_millis(500);

#[derive(Default)]
struct Window {
    initialized: bool,
    active: bool,
    process: Option<ForegroundProcess>,
}

#[derive(Default)]
struct Windows {
    global: Option<u32>,
    registry_ready: bool,
    last_reply: Option<Instant>,
    windows: HashMap<ObjectId, Window>,
}

#[derive(Clone, Copy)]
enum Sync {
    Registry,
    Ping,
}

impl Dispatch<wl_callback::WlCallback, Sync> for Windows {
    fn event(
        state: &mut Self,
        _: &wl_callback::WlCallback,
        _: wl_callback::Event,
        kind: &Sync,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        match kind {
            Sync::Registry => state.registry_ready = true,
            Sync::Ping => state.last_reply = Some(Instant::now()),
        }
    }
}

impl Dispatch<wl_registry::WlRegistry, ()> for Windows {
    fn event(
        state: &mut Self,
        registry: &wl_registry::WlRegistry,
        event: wl_registry::Event,
        _: &(),
        _: &Connection,
        queue: &QueueHandle<Self>,
    ) {
        match event {
            wl_registry::Event::Global {
                name,
                interface,
                version,
            } if interface == management::OrgKdePlasmaWindowManagement::interface().name
                && version >= WINDOW_MANAGEMENT_VERSION
                && state.global.is_none() =>
            {
                registry.bind::<management::OrgKdePlasmaWindowManagement, _, _>(
                    name,
                    WINDOW_MANAGEMENT_VERSION,
                    queue,
                    (),
                );
                state.global = Some(name);
            }
            wl_registry::Event::GlobalRemove { name } if state.global == Some(name) => {
                state.global = None;
                state.windows.clear();
            }
            _ => {}
        }
    }
}

impl Dispatch<management::OrgKdePlasmaWindowManagement, ()> for Windows {
    fn event(
        state: &mut Self,
        manager: &management::OrgKdePlasmaWindowManagement,
        event: management::Event,
        _: &(),
        _: &Connection,
        queue: &QueueHandle<Self>,
    ) {
        if let management::Event::WindowWithUuid { uuid, .. } = event {
            let window = manager.get_window_by_uuid(uuid, queue, ());
            state.windows.insert(window.id(), Window::default());
        }
    }
}

impl Dispatch<window::OrgKdePlasmaWindow, ()> for Windows {
    fn event(
        state: &mut Self,
        window: &window::OrgKdePlasmaWindow,
        event: window::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let window::Event::Unmapped = event {
            state.windows.remove(&window.id());
            window.destroy();
            return;
        }
        let Some(entry) = state.windows.get_mut(&window.id()) else {
            return;
        };
        match event {
            window::Event::StateChanged { flags } => {
                entry.active = flags & (management::State::Active as u32) != 0;
            }
            window::Event::PidChanged { pid } => {
                entry.process = if pid > 0 {
                    ForegroundProcess::open(pid)
                } else {
                    None
                };
            }
            window::Event::InitialState => entry.initialized = true,
            _ => {}
        }
    }
}

pub(super) fn watch(sample: &Mutex<Sample>, stop: &AtomicBool, steam_links: &AtomicBool) {
    while !stop.load(Ordering::Relaxed) {
        let _ = observe_session(sample, stop, steam_links);
        publish(sample, ApplicationDetection::Unavailable, None);
        if !stop.load(Ordering::Relaxed) {
            thread::park_timeout(RETRY_INTERVAL);
        }
    }
}

fn ignore_would_block(result: Result<(), WaylandError>) -> Result<(), WaylandError> {
    match result {
        Err(WaylandError::Io(error)) if error.kind() == io::ErrorKind::WouldBlock => Ok(()),
        result => result,
    }
}

fn proc_pid_matches(status_path: &str, pid: u32) -> io::Result<bool> {
    let status = fs::read_to_string(status_path)?;
    Ok(status.lines().any(|line| {
        let Some(pids) = line.strip_prefix("NSpid:") else {
            return false;
        };
        let mut pids = pids.split_ascii_whitespace();
        pids.next().and_then(|value| value.parse::<u32>().ok()) == Some(pid)
            && pids.next().is_none()
    }))
}

fn connect() -> Result<Connection, Box<dyn std::error::Error>> {
    use rustix::net::{AddressFamily, SocketAddrUnix, SocketFlags, SocketType};

    // Open a separate connection for monitoring. WAYLAND_SOCKET may already
    // belong to another Wayland client in this process.
    let display = PathBuf::from(env::var_os("WAYLAND_DISPLAY").ok_or("No Wayland display name")?);
    let path = if display.is_absolute() {
        display
    } else {
        let runtime =
            PathBuf::from(env::var_os("XDG_RUNTIME_DIR").ok_or("No Wayland runtime directory")?);
        if !runtime.is_absolute() {
            return Err("The Wayland runtime directory is not absolute".into());
        }
        runtime.join(display)
    };
    let fd = rustix::net::socket_with(
        AddressFamily::UNIX,
        SocketType::STREAM,
        SocketFlags::NONBLOCK | SocketFlags::CLOEXEC,
        None,
    )?;
    rustix::net::connect(&fd, &SocketAddrUnix::new(path)?)?;
    Ok(Connection::from_socket(fd.into())?)
}

fn observe_session(
    sample: &Mutex<Sample>,
    stop: &AtomicBool,
    steam_links: &AtomicBool,
) -> Result<(), Box<dyn std::error::Error>> {
    let connection = connect()?;
    let peer = rustix::net::sockopt::socket_peercred(&connection)?;
    if peer.uid != rustix::process::geteuid()
        || !proc_pid_matches("/proc/self/status", std::process::id())?
        || !proc_pid_matches(
            &format!("/proc/{}/status", peer.pid.as_raw_nonzero()),
            peer.pid.as_raw_nonzero().get() as u32,
        )?
    {
        return Err("The Wayland compositor is outside the local user or process namespace".into());
    }
    let display = connection.display();
    let mut queue = connection.new_event_queue();
    let handle = queue.handle();
    let mut state = Windows::default();
    let _registry = display.get_registry(&handle, ());
    display.sync(&handle, Sync::Registry);
    let started = Instant::now();
    let mut next_ping = started;
    while !stop.load(Ordering::Relaxed) {
        ignore_would_block(connection.flush())?;
        // This connection has one reader. A read without pending data returns WouldBlock.
        if let Some(read) = queue.prepare_read() {
            ignore_would_block(read.read().map(|_| ()))?;
        }
        queue.dispatch_pending(&mut state)?;
        let now = Instant::now();
        if state.registry_ready && state.global.is_none() {
            return Err("The Wayland compositor does not provide KDE window management".into());
        }
        if now.duration_since(state.last_reply.unwrap_or(started)) >= SAMPLE_EXPIRY {
            return Err("KWin did not respond to the foreground monitor".into());
        }
        if state.registry_ready && now >= next_ping {
            display.sync(&handle, Sync::Ping);
            next_ping = now + PING_INTERVAL;
        }
        if state.last_reply.is_some() && state.windows.values().all(|window| window.initialized) {
            let mut active = state.windows.values().filter(|window| window.active);
            let foreground = active
                .next()
                .filter(|_| active.next().is_none())
                .and_then(|window| window.process.as_ref())
                .and_then(|process| process.application(steam_links.load(Ordering::Relaxed)));
            publish(sample, ApplicationDetection::Ready, foreground);
        }
        thread::park_timeout(SAMPLE_INTERVAL);
    }
    Ok(())
}
