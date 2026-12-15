//! Exercise keyboard consent over a private bus, including asynchronous portal responses.
use super::*;
use std::{
    io::{BufRead, BufReader, Write},
    process::{Child, Command, Stdio},
    sync::Mutex,
};
use zbus::message::Header;

struct Bus(Child);
impl Drop for Bus {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

#[derive(Clone, Copy)]
enum StartReply {
    Granted(Option<u32>),
    Denied,
    Waiting,
}

struct State {
    reply: Mutex<StartReply>,
    pending: AtomicBool,
    request_closed: Arc<AtomicBool>,
    session_closed: Arc<AtomicBool>,
    session: Mutex<Option<OwnedObjectPath>>,
    events: Mutex<Vec<(i32, u32)>>,
}

struct Registry;
#[zbus::interface(name = "org.freedesktop.host.portal.Registry")]
impl Registry {
    fn register(&self, app_id: &str, _options: Reply) {
        assert!(matches!(app_id, "logilux" | "io.github.jonasthim.logilux"));
    }
}

struct RequestClose(Arc<AtomicBool>);
#[zbus::interface(name = "org.freedesktop.portal.Request")]
impl RequestClose {
    fn close(&self) {
        self.0.store(true, Ordering::Release);
    }
}

struct SessionClose(Arc<AtomicBool>);
#[zbus::interface(name = "org.freedesktop.portal.Session")]
impl SessionClose {
    fn close(&self) {
        self.0.store(true, Ordering::Release);
    }
}

struct Portal(Arc<State>);
#[zbus::interface(name = "org.freedesktop.portal.RemoteDesktop")]
impl Portal {
    #[zbus(property)]
    fn available_device_types(&self) -> u32 {
        KEYBOARD | 2
    }

    async fn create_session(
        &self,
        options: Reply,
        #[zbus(header)] header: Header<'_>,
        #[zbus(connection)] connection: &Connection,
    ) -> zbus::fdo::Result<OwnedObjectPath> {
        let session = path(&header, &options, "session", "session_handle_token");
        *self.0.session.lock().unwrap() = Some(session.clone());
        connection
            .object_server()
            .at(session.clone(), SessionClose(self.0.session_closed.clone()))
            .await?;
        let reply = Reply::from([(
            "session_handle".to_owned(),
            OwnedValue::try_from(Value::from(session)).unwrap(),
        )]);
        respond(connection, &header, &options, 0, reply).await
    }

    async fn select_devices(
        &self,
        _session: OwnedObjectPath,
        options: Reply,
        #[zbus(header)] header: Header<'_>,
        #[zbus(connection)] connection: &Connection,
    ) -> zbus::fdo::Result<OwnedObjectPath> {
        assert_eq!(u32::try_from(&options["types"]).unwrap(), KEYBOARD);
        assert_eq!(u32::try_from(&options["persist_mode"]).unwrap(), 0);
        respond(connection, &header, &options, 0, Reply::new()).await
    }

    async fn start(
        &self,
        _session: OwnedObjectPath,
        _parent: &str,
        options: Reply,
        #[zbus(header)] header: Header<'_>,
        #[zbus(connection)] connection: &Connection,
    ) -> zbus::fdo::Result<OwnedObjectPath> {
        let reply = *self.0.reply.lock().unwrap();
        match reply {
            StartReply::Granted(mask) => {
                let reply = mask
                    .into_iter()
                    .map(|mask| ("devices".into(), mask.into()))
                    .collect();
                respond(connection, &header, &options, 0, reply).await
            }
            StartReply::Denied => respond(connection, &header, &options, 2, Reply::new()).await,
            StartReply::Waiting => {
                let request = path(&header, &options, "request", "handle_token");
                connection
                    .object_server()
                    .at(request.clone(), RequestClose(self.0.request_closed.clone()))
                    .await?;
                self.0.pending.store(true, Ordering::Release);
                Ok(request)
            }
        }
    }

    fn notify_keyboard_keysym(
        &self,
        _session: OwnedObjectPath,
        _options: Reply,
        key: i32,
        state: u32,
    ) {
        self.0.events.lock().unwrap().push((key, state));
    }
}

fn path(header: &Header<'_>, options: &Reply, kind: &str, token: &str) -> OwnedObjectPath {
    let caller = header.sender().unwrap();
    let caller = caller.as_str().trim_start_matches(':').replace('.', "_");
    let token = <&str>::try_from(&options[token]).unwrap();
    OwnedObjectPath::try_from(format!("{DESKTOP_PATH}/{kind}/{caller}/{token}")).unwrap()
}

async fn respond(
    connection: &Connection,
    header: &Header<'_>,
    options: &Reply,
    code: u32,
    reply: Reply,
) -> zbus::fdo::Result<OwnedObjectPath> {
    let request = path(header, options, "request", "handle_token");
    connection
        .emit_signal(
            header.sender().cloned(),
            &request,
            REQUEST,
            "Response",
            &(code, reply),
        )
        .await?;
    Ok(request)
}

struct Fixture {
    server: Connection,
    address: String,
    state: Arc<State>,
    _bus: Bus,
}

impl Fixture {
    fn new() -> Self {
        let mut bus = Bus(Command::new("dbus-daemon")
            .args([
                "--session",
                "--nofork",
                "--print-address=1",
                "--address=unix:tmpdir=/tmp",
            ])
            .stdout(Stdio::piped())
            .spawn()
            .expect("install dbus-daemon to run the private portal fixture"));
        let mut address = String::new();
        BufReader::new(bus.0.stdout.take().unwrap())
            .read_line(&mut address)
            .unwrap();
        let address = address.trim().to_owned();
        assert!(address.starts_with("unix:"), "{address}");
        let state = Arc::new(State {
            reply: Mutex::new(StartReply::Granted(Some(KEYBOARD))),
            pending: AtomicBool::new(false),
            request_closed: Default::default(),
            session_closed: Default::default(),
            session: Default::default(),
            events: Default::default(),
        });
        let server = block_on(
            Builder::address(address.as_str())
                .unwrap()
                .name(DESKTOP)
                .unwrap()
                .serve_at(DESKTOP_PATH, Registry)
                .unwrap()
                .serve_at(DESKTOP_PATH, Portal(state.clone()))
                .unwrap()
                .build(),
        )
        .unwrap();
        Self {
            server,
            address,
            state,
            _bus: bus,
        }
    }

    fn authorize(&self, reply: StartReply) -> Result<KeyboardSession> {
        *self.state.reply.lock().unwrap() = reply;
        let builder = Builder::address(self.address.as_str()).unwrap();
        block_on(KeyboardSession::authorize(builder, &AtomicBool::new(false)))
    }

    fn condition_reached(check: impl Fn() -> bool) -> bool {
        let deadline = Instant::now() + CALL_TIMEOUT;
        while !check() && Instant::now() < deadline {
            thread::sleep(Duration::from_millis(5));
        }
        check()
    }
}

#[test]
#[ignore = "requires dbus-daemon; run the portal transport fixtures explicitly"]
fn only_the_exact_keyboard_grant_can_send_input() {
    let fixture = Fixture::new();
    for mask in [None, Some(0), Some(2), Some(KEYBOARD | 2)] {
        assert!(
            fixture.authorize(StartReply::Granted(mask)).is_err(),
            "{mask:?}"
        );
    }
    assert!(fixture.authorize(StartReply::Denied).is_err());
    assert!(fixture.state.events.lock().unwrap().is_empty());
    let session = fixture
        .authorize(StartReply::Granted(Some(KEYBOARD)))
        .unwrap();
    session.tap(65).unwrap();
    assert_eq!(*fixture.state.events.lock().unwrap(), [(65, 1), (65, 0)]);
}

#[test]
#[ignore = "requires dbus-daemon; run the portal transport fixtures explicitly"]
fn cancelling_start_closes_the_request() {
    let fixture = Fixture::new();
    *fixture.state.reply.lock().unwrap() = StartReply::Waiting;
    let cancel = AtomicBool::new(false);
    thread::scope(|threads| {
        let job = threads.spawn(|| {
            let builder = Builder::address(fixture.address.as_str()).unwrap();
            block_on(KeyboardSession::authorize(builder, &cancel))
        });
        let pending = Fixture::condition_reached(|| fixture.state.pending.load(Ordering::Acquire));
        cancel.store(true, Ordering::Release);
        assert!(job.join().unwrap().is_err());
        assert!(pending, "the mock portal did not reach Start");
    });
    assert!(fixture.state.request_closed.load(Ordering::Acquire));
    assert!(fixture.state.events.lock().unwrap().is_empty());
}

#[test]
#[ignore = "requires dbus-daemon; run the portal transport fixtures explicitly"]
fn a_closed_or_revoked_session_stops_later_keys() {
    let fixture = Fixture::new();
    let closed = fixture
        .authorize(StartReply::Granted(Some(KEYBOARD)))
        .unwrap();
    closed.tap(64).unwrap();
    block_on(fixture.server.emit_signal(
        None::<&str>,
        match &closed.route {
            SessionRoute::Portal(path) => path,
            SessionRoute::Gnome => panic!("the mock portal returned a GNOME session"),
        },
        SESSION,
        "Closed",
        &(Reply::new(),),
    ))
    .unwrap();
    assert!(Fixture::condition_reached(|| !closed.active()));
    assert!(closed.tap(65).is_err());

    let revoked = Arc::new(
        fixture
            .authorize(StartReply::Granted(Some(KEYBOARD)))
            .unwrap(),
    );
    let mut portal = KeyboardPortal {
        grant: None,
        permission: Some(revoked.clone()),
        error: None,
    };
    portal.revoke();
    assert!(revoked.tap(66).is_err());
    assert!(Fixture::condition_reached(|| fixture
        .state
        .session_closed
        .load(Ordering::Acquire)));

    let lost = fixture
        .authorize(StartReply::Granted(Some(KEYBOARD)))
        .unwrap();
    assert!(block_on(fixture.server.release_name(DESKTOP)).unwrap());
    assert!(Fixture::condition_reached(|| !lost.active()));
    assert!(lost.tap(67).is_err());
    assert_eq!(*fixture.state.events.lock().unwrap(), [(64, 1), (64, 0)]);
}

// The emulated receiver guest reuses this portal across process boundaries.
pub(super) fn serve_emulated_receiver_guest() {
    assert!(
        std::fs::read_to_string("/proc/cmdline")
            .unwrap()
            .split_whitespace()
            .any(|argument| argument == "logilux_uinput_qa=1")
    );
    let fixture = Fixture::new();
    println!("PORTAL {}", fixture.address);
    std::io::stdout().flush().unwrap();
    for line in std::io::stdin().lock().lines() {
        match line.unwrap().as_str() {
            "keys" => println!(
                "{}",
                serde_json::to_string(&*fixture.state.events.lock().unwrap()).unwrap()
            ),
            "close" => {
                let session = fixture.state.session.lock().unwrap().clone().unwrap();
                block_on(fixture.server.emit_signal(
                    None::<&str>,
                    session,
                    SESSION,
                    "Closed",
                    &(Reply::new(),),
                ))
                .unwrap();
                println!("closed");
            }
            "quit" => return,
            command => panic!("unexpected portal fixture command {command}"),
        }
        std::io::stdout().flush().unwrap();
    }
}
