//! Desktop permission and text macro playback on Wayland.
use crate::{
    error::{Error, Result},
    macros::{self, EventSink},
    model::{MacroDefinition, MacroStep},
    protocol::MacroTextAccess,
};
use async_io::{Timer, block_on};
use futures_lite::{StreamExt, future::race};
use std::{
    collections::HashMap,
    path::PathBuf,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};
use zbus::zvariant::{OwnedObjectPath, OwnedValue, Value};
use zbus::{Connection, MatchRule, MessageStream, Proxy, connection::Builder, message::Type};

mod gnome;

const DESKTOP: &str = "org.freedesktop.portal.Desktop";
const DESKTOP_PATH: &str = "/org/freedesktop/portal/desktop";
const REMOTE: &str = "org.freedesktop.portal.RemoteDesktop";
const REQUEST: &str = "org.freedesktop.portal.Request";
const SESSION: &str = "org.freedesktop.portal.Session";
const CALL_TIMEOUT: Duration = Duration::from_secs(2);
const CONSENT_TIMEOUT: Duration = Duration::from_secs(90);
const KEYBOARD: u32 = 1;

type Options = HashMap<&'static str, Value<'static>>;
type Reply = HashMap<String, OwnedValue>;

pub(crate) fn desktop_supported() -> bool {
    crate::application_focus::wayland_session()
        && (crate::application_focus::gnome::is_desktop()
            || std::env::var("XDG_CURRENT_DESKTOP").is_ok_and(|desktop| {
                desktop
                    .split(':')
                    .any(|name| name.eq_ignore_ascii_case("KDE"))
            }))
}

fn desktop_id() -> &'static str {
    const NATIVE: &str = "logilux";
    const APPIMAGE: &str = "io.github.jonasthim.logilux";
    let home = std::env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
        .or_else(|| std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".local/share")));
    let system = std::env::var_os("XDG_DATA_DIRS")
        .filter(|value| !value.is_empty())
        .unwrap_or_else(|| "/usr/local/share:/usr/share".into());
    let mut appimage_entry = false;
    for directory in home
        .into_iter()
        .chain(std::env::split_paths(&system))
        .filter(|path| path.is_absolute())
    {
        let applications = directory.join("applications");
        if applications.join("logilux.desktop").is_file() {
            return NATIVE;
        }
        appimage_entry |= applications
            .join("io.github.jonasthim.logilux.desktop")
            .is_file();
    }
    if appimage_entry { APPIMAGE } else { NATIVE }
}

fn keysym(character: char) -> Option<i32> {
    match character {
        '\n' => Some(xkeysym::key::Return as i32),
        '\t' => Some(xkeysym::key::Tab as i32),
        c if c.is_control() => None,
        c => {
            let symbol = xkeysym::Keysym::from_char(c);
            (symbol != xkeysym::Keysym::NoSymbol).then_some(symbol.raw() as i32)
        }
    }
}

pub(crate) struct Playback<'a> {
    pub(crate) session: &'a KeyboardSession,
    pub(crate) keys: Option<&'a mut super::LinuxInputSink>,
    pub(crate) cancel: &'a AtomicBool,
    pub(crate) gnome_target: Option<u32>,
}

impl EventSink for Playback<'_> {
    fn key(&mut self, code: u16, pressed: bool) -> Result<()> {
        self.keys
            .as_mut()
            .ok_or_else(|| Error::Protocol("Macro keyboard is unavailable".into()))?
            .key(code, pressed)
    }

    fn text(&mut self, text: &str) -> Result<u32> {
        if matches!(self.session.route, SessionRoute::Gnome) {
            return self
                .session
                .type_gnome(text, self.cancel, &mut self.gnome_target);
        }
        let mut events = 0;
        for character in macros::text_chars(text) {
            if self.cancel.load(Ordering::Acquire) {
                break;
            }
            self.session.tap(text_keysym(character)?)?;
            events += 2;
        }
        Ok(events)
    }
}

fn text_keysym(character: char) -> Result<i32> {
    keysym(character).ok_or_else(|| {
        Error::Unavailable(format!(
            "The Wayland keyboard cannot type U+{:04X}",
            u32::from(character)
        ))
    })
}

pub(crate) fn validate_text(definition: &MacroDefinition) -> Result<()> {
    for step in &definition.steps {
        if let MacroStep::Text(text) = step {
            for character in macros::text_chars(text) {
                text_keysym(character)?;
            }
        }
    }
    Ok(())
}

fn portal_error(error: impl std::fmt::Display) -> Error {
    Error::Unavailable(format!("Wayland keyboard permission: {error}"))
}

struct Grant {
    cancel: Arc<AtomicBool>,
    job: JoinHandle<Result<KeyboardSession>>,
}

#[derive(Default)]
pub(crate) struct KeyboardPortal {
    grant: Option<Grant>,
    permission: Option<Arc<KeyboardSession>>,
    error: Option<String>,
}

impl KeyboardPortal {
    fn reap(&mut self) {
        if self
            .grant
            .as_ref()
            .is_some_and(|grant| grant.job.is_finished())
        {
            let grant = self.grant.take().expect("finished grant still owned");
            let result = grant
                .job
                .join()
                .map_err(|_| portal_error("permission worker stopped"))
                .and_then(|result| result);
            if !grant.cancel.load(Ordering::Acquire) {
                match result {
                    Ok(permission) => self.permission = Some(Arc::new(permission)),
                    Err(error) => self.error = Some(error.to_string()),
                }
            }
        }
        if self
            .permission
            .as_ref()
            .is_some_and(|permission| !permission.active())
        {
            self.permission = None;
            self.error = Some("The desktop closed keyboard access".into());
        }
    }

    pub(crate) fn authorize(&mut self) -> Result<()> {
        if !desktop_supported() {
            return Err(portal_error("this desktop is unavailable"));
        }
        self.reap();
        if self.grant.is_some() || self.permission.is_some() {
            return Ok(());
        }
        let cancel = Arc::new(AtomicBool::new(false));
        let worker_cancel = cancel.clone();
        let job = thread::Builder::new()
            .name("logilux-keyboard-consent".into())
            .spawn(move || {
                let builder = Builder::session().map_err(portal_error)?;
                if crate::application_focus::gnome::is_desktop() {
                    block_on(KeyboardSession::authorize_gnome(builder, &worker_cancel))
                } else {
                    block_on(KeyboardSession::authorize(builder, &worker_cancel))
                }
            })?;
        self.error = None;
        self.grant = Some(Grant { cancel, job });
        Ok(())
    }

    pub(crate) fn revoke(&mut self) {
        if let Some(grant) = &self.grant {
            grant.cancel.store(true, Ordering::Release);
        }
        if let Some(permission) = self.permission.take() {
            permission.live.store(false, Ordering::Release);
            // Stop accepting key events immediately; close the portal outside the service loop.
            let _ = thread::Builder::new()
                .name("logilux-keyboard-close".into())
                .spawn(move || permission.close());
        }
        self.error = None;
    }

    pub(crate) fn status(&mut self) -> MacroTextAccess {
        self.reap();
        if !desktop_supported() {
            MacroTextAccess::Unavailable
        } else if self.permission.is_some() {
            MacroTextAccess::Ready
        } else if self.grant.is_some() {
            MacroTextAccess::AwaitingPermission
        } else if let Some(error) = &self.error {
            MacroTextAccess::Failed(error.clone())
        } else {
            MacroTextAccess::NeedsPermission
        }
    }

    pub(crate) fn permission(&mut self) -> Option<Arc<KeyboardSession>> {
        self.reap();
        self.permission.clone()
    }
}

impl Drop for KeyboardPortal {
    fn drop(&mut self) {
        self.revoke();
    }
}

enum SessionRoute {
    Portal(OwnedObjectPath),
    Gnome,
}

pub(crate) struct KeyboardSession {
    connection: Connection,
    owner: zbus::names::OwnedUniqueName,
    route: SessionRoute,
    live: Arc<AtomicBool>,
    _closed: zbus::Task<()>,
}

impl KeyboardSession {
    async fn authorize(builder: Builder<'_>, cancel: &AtomicBool) -> Result<Self> {
        let builder = builder.method_timeout(CALL_TIMEOUT);
        let connection = race(
            async { builder.build().await.map_err(portal_error) },
            async { wait_for_cancellation(cancel, Instant::now() + CALL_TIMEOUT).await },
        )
        .await?;
        let bus = zbus::fdo::DBusProxy::new(&connection)
            .await
            .map_err(portal_error)?;
        let destination = zbus::names::WellKnownName::try_from(DESKTOP).map_err(portal_error)?;
        let owner = match bus.get_name_owner(destination.clone().into()).await {
            Ok(owner) => owner,
            Err(zbus::fdo::Error::NameHasNoOwner(_)) => {
                bus.start_service_by_name(destination.clone(), 0)
                    .await
                    .map_err(portal_error)?;
                bus.get_name_owner(destination.into())
                    .await
                    .map_err(portal_error)?
            }
            Err(error) => return Err(portal_error(error)),
        };
        let registry = Proxy::new(
            &connection,
            owner.as_str(),
            DESKTOP_PATH,
            "org.freedesktop.host.portal.Registry",
        )
        .await
        .map_err(portal_error)?;
        registry
            .call::<_, _, ()>("Register", &(desktop_id(), Options::new()))
            .await
            .map_err(portal_error)?;
        let remote = Proxy::new(&connection, owner.as_str(), DESKTOP_PATH, REMOTE)
            .await
            .map_err(portal_error)?;
        let available: u32 = remote
            .get_property("AvailableDeviceTypes")
            .await
            .map_err(portal_error)?;
        if available & KEYBOARD == 0 {
            return Err(portal_error("the desktop portal offers no keyboard access"));
        }
        let session_token = format!("logilux_{}", uuid::Uuid::new_v4().simple());
        let path = request_path(&connection, "session", &session_token)?;
        let create = Options::from([("session_handle_token", Value::from(session_token))]);
        let reply = request(&connection, &remote, cancel, Operation::Create, create).await?;
        let actual = reply
            .get("session_handle")
            .and_then(|value| match &**value {
                Value::Str(value) => Some(value.as_str()),
                Value::ObjectPath(value) => Some(value.as_str()),
                _ => None,
            })
            .ok_or_else(|| portal_error("missing session path"))?;
        if actual != path.as_str() {
            return Err(portal_error("unexpected session path"));
        }
        let close_rule = MatchRule::builder()
            .msg_type(Type::Signal)
            .sender(owner.clone())
            .map_err(portal_error)?
            .interface(SESSION)
            .map_err(portal_error)?
            .member("Closed")
            .map_err(portal_error)?
            .path(path.clone())
            .map_err(portal_error)?
            .build()
            .to_owned();
        let mut closed = MessageStream::for_match_rule(close_rule, &connection, Some(1))
            .await
            .map_err(portal_error)?;
        let mut owner_changed = bus
            .receive_name_owner_changed_with_args(&[(0, DESKTOP)])
            .await
            .map_err(portal_error)?;
        let opts = Options::from([
            ("types", Value::from(KEYBOARD)),
            ("persist_mode", Value::from(0u32)),
        ]);
        request(&connection, &remote, cancel, Operation::Select(&path), opts).await?;
        let accepted = request(
            &connection,
            &remote,
            cancel,
            Operation::Start(&path),
            Options::new(),
        )
        .await?;
        let devices = accepted
            .get("devices")
            .and_then(|value| u32::try_from(value).ok());
        if devices != Some(KEYBOARD) {
            return Err(portal_error(
                "the portal did not grant keyboard-only access",
            ));
        }
        let live = Arc::new(AtomicBool::new(true));
        let flag = live.clone();
        let owned_name = owner.clone();
        let _closed = connection.executor().spawn(
            async move {
                race(
                    async {
                        let _ = closed.next().await;
                    },
                    async move {
                        while let Some(signal) = owner_changed.next().await {
                            if signal.args().is_ok_and(|args| {
                                args.old_owner()
                                    .as_ref()
                                    .is_some_and(|old| old.as_str() == owned_name.as_str())
                            }) {
                                break;
                            }
                        }
                    },
                )
                .await;
                flag.store(false, Ordering::Release);
            },
            "logilux-portal-close",
        );
        Ok(Self {
            connection,
            owner,
            route: SessionRoute::Portal(path),
            live,
            _closed,
        })
    }

    pub(crate) fn active(&self) -> bool {
        self.live.load(Ordering::Acquire)
    }

    fn close(&self) {
        let SessionRoute::Portal(path) = &self.route else {
            self.close_gnome();
            return;
        };
        block_on(async {
            if let Ok(proxy) = Proxy::new(
                &self.connection,
                self.owner.as_str(),
                path.as_str(),
                SESSION,
            )
            .await
            {
                let _: zbus::Result<()> = proxy.call("Close", &()).await;
            }
        });
    }

    pub(crate) fn tap(&self, keysym: i32) -> Result<()> {
        let SessionRoute::Portal(path) = &self.route else {
            return Err(portal_error("the portal keyboard is unavailable"));
        };
        if !self.active() {
            return Err(portal_error("the desktop closed keyboard access"));
        }
        let result = block_on(async {
            let proxy =
                Proxy::new(&self.connection, self.owner.as_str(), DESKTOP_PATH, REMOTE).await?;
            let options = Options::new();
            let press: zbus::Result<()> = proxy
                .call("NotifyKeyboardKeysym", &(path, &options, keysym, 1u32))
                .await;
            let release: zbus::Result<()> = proxy
                .call("NotifyKeyboardKeysym", &(path, &options, keysym, 0u32))
                .await;
            press.and(release)
        });
        if result.is_err() {
            self.live.store(false, Ordering::Release);
        }
        result.map_err(portal_error)
    }
}

fn request_path(connection: &Connection, kind: &str, token: &str) -> Result<OwnedObjectPath> {
    let caller = connection
        .unique_name()
        .ok_or_else(|| portal_error("the connection has no unique name"))?;
    let sender = caller.as_str().trim_start_matches(':').replace('.', "_");
    OwnedObjectPath::try_from(format!("{DESKTOP_PATH}/{kind}/{sender}/{token}"))
        .map_err(portal_error)
}

async fn wait_for_cancellation<T>(cancel: &AtomicBool, deadline: Instant) -> Result<T> {
    while !cancel.load(Ordering::Acquire) && Instant::now() < deadline {
        Timer::after(Duration::from_millis(25)).await;
    }
    Err(if cancel.load(Ordering::Acquire) {
        portal_error("request cancelled")
    } else {
        portal_error("request timed out")
    })
}

#[derive(Clone, Copy)]
enum Operation<'a> {
    Create,
    Select(&'a OwnedObjectPath),
    Start(&'a OwnedObjectPath),
}

async fn request(
    connection: &Connection,
    remote: &Proxy<'_>,
    cancel: &AtomicBool,
    operation: Operation<'_>,
    mut options: Options,
) -> Result<Reply> {
    if cancel.load(Ordering::Acquire) {
        return Err(portal_error("request cancelled"));
    }
    let token = format!("logilux_{}", uuid::Uuid::new_v4().simple());
    let path = request_path(connection, "request", &token)?;
    options.insert("handle_token", Value::from(token));
    let signal = Proxy::new(
        connection,
        remote.destination().as_str(),
        path.as_str(),
        REQUEST,
    )
    .await
    .map_err(portal_error)?;
    let mut replies = signal
        .receive_signal("Response")
        .await
        .map_err(portal_error)?;
    let actual: OwnedObjectPath = match operation {
        Operation::Create => remote.call("CreateSession", &(options,)).await,
        Operation::Select(session) => remote.call("SelectDevices", &(session, options)).await,
        Operation::Start(session) => remote.call("Start", &(session, "", options)).await,
    }
    .map_err(portal_error)?;
    if actual != path {
        return Err(portal_error("unexpected request path"));
    }
    let interval = if matches!(operation, Operation::Start(_)) {
        CONSENT_TIMEOUT
    } else {
        CALL_TIMEOUT
    };
    let reply = race(
        async {
            let response = replies
                .next()
                .await
                .ok_or_else(|| portal_error("the portal disconnected"))?;
            response
                .body()
                .deserialize::<(u32, Reply)>()
                .map_err(portal_error)
        },
        wait_for_cancellation(cancel, Instant::now() + interval),
    )
    .await;
    let (code, fields) = match reply {
        Ok(reply) => reply,
        Err(error) => {
            let _: zbus::Result<()> = signal.call("Close", &()).await;
            return Err(error);
        }
    };
    match code {
        0 => Ok(fields),
        1 => Err(portal_error("request cancelled")),
        _ => Err(portal_error("permission was denied or unavailable")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_uses_canonical_keysyms_and_ignores_other_control_keys() {
        assert_eq!(keysym('A'), Some(xkeysym::key::A as i32));
        assert_eq!(keysym('€'), Some(xkeysym::key::EuroSign as i32));
        assert_eq!(keysym('🦀'), Some(0x0101_f980));
        assert_eq!(keysym('\n'), Some(xkeysym::key::Return as i32));
        assert_eq!(keysym('\t'), Some(xkeysym::key::Tab as i32));
        assert_eq!(keysym('\u{1b}'), None);
        assert_eq!(keysym('\u{ffff}'), None);
    }

    #[test]
    fn validates_all_text_before_playback() {
        let mut macro_definition = MacroDefinition::new("Whole macro validation");
        macro_definition.steps = vec![MacroStep::Text("A€🦀\r\n".into())];
        assert!(validate_text(&macro_definition).is_ok());
        macro_definition.steps.push(MacroStep::Delay(100));
        macro_definition
            .steps
            .push(MacroStep::Text("\u{1b}".into()));
        let error = validate_text(&macro_definition).unwrap_err();
        assert!(error.to_string().contains("U+001B"));
    }
}

#[cfg(test)]
#[path = "keyboard_portal_tests.rs"]
mod transport_tests;

#[cfg(test)]
mod receiver_guest {
    #[test]
    #[ignore = "test portal for the isolated HID++ guest"]
    fn serve_portal() {
        super::transport_tests::serve_emulated_receiver_guest();
    }
}
