//! Profile-owned G/M-key routing, with bounded input and a recovery record.
use super::{Service, boot_id};
use crate::{
    devices::{
        Connections, Device,
        gaming_keys::{GamingKeyDiversion, GamingKeyEvent, GamingKeyEvents},
        registry,
        transport::Hidraw,
    },
    error::{Error, Result},
};
use std::{
    path::Path,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc::{Receiver, TryRecvError, sync_channel},
    },
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};

const RETRY_DELAY: Duration = Duration::from_secs(3);
const COMMAND_BUDGET: Duration = Duration::from_millis(800);

#[derive(Default)]
pub(super) struct ProfileGamingKeys {
    listener: Option<Listener>,
    retry_at: Option<Instant>,
}

impl ProfileGamingKeys {
    pub(super) fn starting_due(&self) -> bool {
        self.listener.is_none() && self.retry_at.is_none_or(|retry| Instant::now() >= retry)
    }
}

struct Listener {
    device: Device,
    connections: Connections,
    stop: Arc<AtomicBool>,
    worker: Option<JoinHandle<Result<()>>>,
    events: Receiver<Vec<GamingKeyEvent>>,
    pending: Option<Vec<GamingKeyEvent>>,
    check_at: Instant,
    verification_deferred_since: Option<Instant>,
}

impl Listener {
    fn start(
        device: Device,
        connections: Connections,
        mut reader: GamingKeyEvents<Hidraw>,
    ) -> Self {
        let stop = Arc::new(AtomicBool::new(false));
        let cancelled = stop.clone();
        let (send, events) = sync_channel(16);
        let worker = thread::spawn(move || {
            while !cancelled.load(Ordering::Relaxed) {
                match reader.receive(Duration::from_millis(50)) {
                    Ok(events) if !events.is_empty() => send.try_send(events).map_err(|_| {
                        Error::Unavailable("The gaming-key event queue could not keep up".into())
                    })?,
                    Ok(_) | Err(Error::Timeout) => {}
                    Err(error) => return Err(error),
                }
            }
            Ok(())
        });
        Self {
            device,
            connections,
            stop,
            worker: Some(worker),
            events,
            pending: None,
            check_at: Instant::now(),
            verification_deferred_since: None,
        }
    }

    fn poll(&mut self, sysfs: &Path) -> Result<Option<Vec<GamingKeyEvent>>> {
        if self
            .worker
            .as_ref()
            .is_some_and(|worker| worker.is_finished())
        {
            self.finish()?;
            return Err(Error::Unavailable("Gaming-key reader stopped".into()));
        }
        if !self.connections.owns_hid(sysfs, &self.device) {
            return Err(Error::HidDeviceChanged("Gaming keyboard disconnected"));
        }
        if self.pending.is_none() {
            match self.events.try_recv() {
                Ok(events) => self.pending = Some(events),
                Err(TryRecvError::Empty) => {}
                Err(TryRecvError::Disconnected) => {
                    return Err(Error::Unavailable("Gaming-key reader stopped".into()));
                }
            }
        }
        // A receiver may replace a paired unit without replacing its hidraw
        // interface. Verify the unit before dispatch and periodically when idle.
        let now = Instant::now();
        if self
            .device
            .hidpp
            .as_ref()
            .is_some_and(|address| address.parent_id.is_some())
            && (self.pending.is_some() || now >= self.check_at)
        {
            match registry::try_open_current_verified(
                sysfs,
                &self.connections,
                &self.device,
                now + COMMAND_BUDGET,
            ) {
                Ok(_) => {
                    self.check_at = now + Duration::from_millis(250);
                    self.verification_deferred_since = None;
                }
                Err(Error::HidBusy) => {
                    let since = self.verification_deferred_since.get_or_insert(now);
                    if now.duration_since(*since) >= COMMAND_BUDGET {
                        return Err(Error::Timeout);
                    }
                    return Ok(None);
                }
                Err(error) => return Err(error),
            }
        }
        Ok(self.pending.take())
    }

    fn finish(&mut self) -> Result<()> {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(worker) = self.worker.take() {
            worker.join().map_err(|_| {
                Error::Protocol("Gaming-key reader terminated unexpectedly".into())
            })??;
        }
        Ok(())
    }
}

impl Drop for Listener {
    fn drop(&mut self) {
        let _ = self.finish();
    }
}

impl Service {
    pub(super) fn restore_gaming_key_diversion(&self) -> Result<()> {
        let Some(record) = self.store.gaming_key_diversion()? else {
            return Ok(());
        };
        // Inodes from another boot and replaced devices cannot establish ownership.
        if record.boot_id != boot_id()? || !record.original_interface_present(&self.sysfs)? {
            self.store.clear_gaming_key_diversion()?;
            return Ok(());
        }
        let (_, connections) = crate::devices::discover_with_connections(&self.sysfs);
        match record.set(
            &self.sysfs,
            &connections,
            false,
            Instant::now() + COMMAND_BUDGET,
            || Ok(()),
        ) {
            Ok(()) => self.store.clear_gaming_key_diversion()?,
            Err(error) => return Err(error),
        }
        Ok(())
    }

    fn start_gaming_keys(&mut self, keyboard: &str) -> Result<Listener> {
        // Complete any pending release before acquiring a new keyboard.
        self.restore_gaming_key_diversion()?;
        let (devices, connections) = crate::devices::discover_with_connections(&self.sysfs);
        let device = self
            .device_registry
            .resolve_profile_endpoint(&devices, keyboard)?;
        if self.pairing.blocks(&device.id) {
            return Err(Error::Unavailable(
                "Finish pairing before routing gaming keys".into(),
            ));
        }
        let deadline = Instant::now() + COMMAND_BUDGET;
        let mut client =
            registry::open_current_verified(&self.sysfs, &connections, &device, deadline)?;
        let kind = client.device_kind()?;
        if kind.as_deref().unwrap_or(&device.kind) != "KEYBOARD" {
            return Err(Error::Unavailable("Choose a HID++ gaming keyboard".into()));
        }
        if client.onboard_mode()? == Some(1) {
            return Err(Error::Unavailable(
                "Switch the keyboard out of onboard memory mode before routing gaming keys".into(),
            ));
        }
        // Discover the passive reader before asking the device to send input.
        let reader = client.into_gaming_key_events()?;
        let record = GamingKeyDiversion::prepare(&device, &connections, boot_id()?)?;
        record.set(
            &self.sysfs,
            &connections,
            true,
            Instant::now() + COMMAND_BUDGET,
            || Ok(self.store.record_gaming_key_diversion(&record)?),
        )?;
        Ok(Listener::start(device, connections, reader))
    }

    pub(super) fn stop_profile_gaming_keys(&mut self) {
        if let Some(mut listener) = self.profile_gaming_keys.listener.take() {
            let _ = listener.finish();
        }
        let restored = self.restore_gaming_key_diversion();
        self.profile_gaming_keys.retry_at = restored
            .as_ref()
            .err()
            .map(|_| Instant::now() + RETRY_DELAY);
        self.profile_script
            .gaming_status(false, restored.err().map(|error| error.to_string()));
    }

    pub(super) fn poll_profile_gaming_keys(&mut self) {
        let keyboard = self.profile_script.gaming_keyboard().map(str::to_owned);
        if self
            .profile_gaming_keys
            .listener
            .as_ref()
            .is_some_and(|listener| keyboard.as_deref() != Some(listener.device.id.as_str()))
        {
            self.stop_profile_gaming_keys();
        }
        let now = Instant::now();
        if self
            .profile_gaming_keys
            .retry_at
            .is_some_and(|retry| now >= retry)
        {
            self.profile_gaming_keys.retry_at = None;
            if let Err(error) = self.restore_gaming_key_diversion() {
                self.profile_gaming_keys.retry_at = Some(now + RETRY_DELAY);
                self.profile_script
                    .gaming_status(false, Some(error.to_string()));
            }
        }
        let Some(keyboard) = keyboard else {
            return;
        };
        if self.profile_gaming_keys.listener.is_none()
            && self.profile_gaming_keys.retry_at.is_none()
        {
            match self.start_gaming_keys(&keyboard) {
                Ok(listener) => {
                    self.profile_gaming_keys.listener = Some(listener);
                    self.profile_script.gaming_status(true, None);
                }
                Err(error) => {
                    // A missing setter reply may still have diverted the keyboard.
                    let cleanup = self.restore_gaming_key_diversion();
                    self.profile_gaming_keys.retry_at = Some(Instant::now() + RETRY_DELAY);
                    let message = cleanup.err().map_or_else(
                        || error.to_string(),
                        |cleanup| format!("{error}. Gaming-key release pending: {cleanup}"),
                    );
                    self.profile_script.gaming_status(false, Some(message));
                }
            }
        }
        if let Some(listener) = self.profile_gaming_keys.listener.as_mut() {
            match listener.poll(&self.sysfs) {
                Ok(Some(events)) => self.profile_script.enqueue_gaming_events(events),
                Ok(None) => {}
                Err(error) => {
                    // A missing release edge must never leave inputs held by a
                    // script. Restart its lifecycle before attempting to rearm.
                    self.stop_script_macro();
                    self.profile_script.restart();
                    self.stop_profile_gaming_keys();
                    self.profile_gaming_keys.retry_at = Some(Instant::now() + RETRY_DELAY);
                    self.profile_script
                        .gaming_status(false, Some(error.to_string()));
                }
            }
        }
    }

    pub(super) fn gaming_key_work(&self) -> bool {
        self.profile_gaming_keys.listener.is_some() || self.profile_gaming_keys.retry_at.is_some()
    }
}
