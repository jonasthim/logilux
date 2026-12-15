use super::{
    CALL_TIMEOUT, CONSENT_TIMEOUT, KeyboardSession, SessionRoute, portal_error, text_keysym,
    wait_for_cancellation,
};
use crate::{error::Result, macros};
use async_io::{Timer, block_on};
use futures_lite::future::race;
use std::{
    fs,
    os::unix::fs::MetadataExt,
    path::PathBuf,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};
use zbus::{Proxy, connection::Builder, names::OwnedUniqueName};

const SHELL: &str = "org.gnome.Shell";
const PATH: &str = "/io/github/jonasthim/Logilux/GnomeMacros";
const INTERFACE: &str = "io.github.jonasthim.Logilux.GnomeMacros";

async fn proxy<'a>(
    connection: &'a zbus::Connection,
    owner: &'a OwnedUniqueName,
) -> zbus::Result<Proxy<'a>> {
    Proxy::new(connection, owner.as_str(), PATH, INTERFACE).await
}

impl KeyboardSession {
    pub(super) async fn authorize_gnome(builder: Builder<'_>, cancel: &AtomicBool) -> Result<Self> {
        let connection = race(
            async {
                builder
                    .method_timeout(CALL_TIMEOUT)
                    .build()
                    .await
                    .map_err(portal_error)
            },
            wait_for_cancellation(cancel, Instant::now() + CALL_TIMEOUT),
        )
        .await?;
        let bus = zbus::fdo::DBusProxy::new(&connection)
            .await
            .map_err(portal_error)?;
        let owner = bus
            .get_name_owner(SHELL.try_into().map_err(portal_error)?)
            .await
            .map_err(portal_error)?;
        let pid = bus
            .get_connection_unix_process_id(owner.clone().into())
            .await
            .map_err(portal_error)?;
        let shell = PathBuf::from(format!("/proc/{pid}"));
        if fs::metadata(&shell)?.uid() != unsafe { libc::geteuid() }
            || fs::read_link(shell.join("ns/pid"))? != fs::read_link("/proc/self/ns/pid")?
        {
            return Err(portal_error("GNOME Shell is outside this user session"));
        }
        let remote = proxy(&connection, &owner).await.map_err(portal_error)?;
        let shell_display: String = remote.call("DisplayV1", &()).await.map_err(|_| {
            portal_error("install and enable Logilux Text Macros in GNOME Extensions")
        })?;
        let runtime = std::env::var_os("XDG_RUNTIME_DIR").map(PathBuf::from);
        let display = std::env::var_os("WAYLAND_DISPLAY").unwrap_or_else(|| "wayland-0".into());
        if crate::application_focus::gnome::display_path(runtime.as_deref(), &display).is_none_or(
            |path| {
                crate::application_focus::gnome::display_path(
                    runtime.as_deref(),
                    shell_display.as_ref(),
                ) != Some(path)
            },
        ) {
            return Err(portal_error("GNOME Shell belongs to a different display"));
        }
        let accepted: bool = remote
            .call("RequestConsentV1", &())
            .await
            .map_err(portal_error)?;
        if !accepted {
            return Err(portal_error(
                "GNOME text playback permission is unavailable",
            ));
        }
        let result = race(
            async {
                loop {
                    let state: String = remote.call("StatusV1", &()).await.map_err(portal_error)?;
                    match state.as_str() {
                        "ready" => return Ok(()),
                        "pending" => Timer::after(Duration::from_millis(100)).await,
                        _ => return Err(portal_error("GNOME text playback permission was denied")),
                    };
                }
            },
            wait_for_cancellation(cancel, Instant::now() + CONSENT_TIMEOUT),
        )
        .await;
        if let Err(error) = result {
            let _: zbus::Result<()> = remote.call("RevokeV1", &()).await;
            return Err(error);
        }
        let live = Arc::new(AtomicBool::new(true));
        let flag = live.clone();
        let monitor_connection = connection.clone();
        let monitor_owner = owner.clone();
        let closed = connection.executor().spawn(
            async move {
                if let Ok(remote) = proxy(&monitor_connection, &monitor_owner).await {
                    while flag.load(Ordering::Acquire) {
                        Timer::after(Duration::from_millis(400)).await;
                        let status: zbus::Result<String> = remote.call("StatusV1", &()).await;
                        if !status.is_ok_and(|state| state == "ready") {
                            break;
                        }
                    }
                }
                flag.store(false, Ordering::Release);
            },
            "logilux-gnome-text-grant",
        );
        drop(remote);
        Ok(Self {
            connection,
            owner,
            route: SessionRoute::Gnome,
            live,
            _closed: closed,
        })
    }

    pub(super) fn close_gnome(&self) {
        block_on(async {
            if let Ok(remote) = proxy(&self.connection, &self.owner).await {
                let _: zbus::Result<()> = remote.call("RevokeV1", &()).await;
            }
        });
    }

    pub(super) fn type_gnome(
        &self,
        text: &str,
        cancel: &AtomicBool,
        pinned: &mut Option<u32>,
    ) -> Result<u32> {
        block_on(async {
            let remote = proxy(&self.connection, &self.owner)
                .await
                .map_err(portal_error)?;
            if cancel.load(Ordering::Acquire) {
                return Ok(0);
            }
            let target: u32 = remote.call("TargetV1", &()).await.map_err(portal_error)?;
            if !self.active() || target == 0 {
                return Err(portal_error(
                    "the focused GNOME field is unavailable for text playback",
                ));
            }
            if pinned.is_some_and(|previous| previous != target) {
                return Err(portal_error("the GNOME text target changed"));
            }
            *pinned = Some(target);
            let mut events = 0;
            let mut plain_text = String::new();
            for character in macros::text_chars(text) {
                if cancel.load(Ordering::Acquire) {
                    return Ok(events);
                }
                if matches!(character, '\n' | '\t') {
                    events += self
                        .commit_gnome(&remote, target, &mut plain_text, cancel)
                        .await?;
                    if cancel.load(Ordering::Acquire) {
                        return Ok(events);
                    }
                    if !self.active() {
                        return Err(portal_error("GNOME text playback permission ended"));
                    }
                    let symbol = text_keysym(character)? as u32;
                    let accepted: bool = remote
                        .call("TapV1", &(target, symbol))
                        .await
                        .map_err(portal_error)?;
                    if !accepted {
                        return Err(portal_error("the GNOME text target changed"));
                    }
                    events += 2;
                } else {
                    plain_text.push(character);
                }
            }
            events += self
                .commit_gnome(&remote, target, &mut plain_text, cancel)
                .await?;
            Ok(events)
        })
    }

    async fn commit_gnome(
        &self,
        remote: &Proxy<'_>,
        target: u32,
        text: &mut String,
        cancel: &AtomicBool,
    ) -> Result<u32> {
        if text.is_empty() || cancel.load(Ordering::Acquire) {
            return Ok(0);
        }
        if !self.active() {
            return Err(portal_error("GNOME text playback permission ended"));
        }
        let accepted: bool = remote
            .call("CommitV1", &(target, text.as_str()))
            .await
            .map_err(portal_error)?;
        if !accepted {
            return Err(portal_error("the GNOME text target changed"));
        }
        let count = text.chars().count() as u32;
        text.clear();
        Ok(count * 2)
    }
}
