//! Profile-owned script input subscriptions with bounded events and recovery.
use super::{Service, boot_id};
use crate::{
    devices::{
        Connections, Device,
        gaming_keys::GamingKeyEvents,
        mouse_buttons::MouseButtonEvents,
        registry,
        script_inputs::{ScriptInputEvent, ScriptInputKind, ScriptInputRoute},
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
pub(super) struct ProfileScriptInputs {
    keyboard: Subscription,
    mouse: Subscription,
    pending_keyboard_bank: Option<u8>,
}

#[derive(Default)]
struct Subscription {
    listener: Option<Listener>,
    retry_at: Option<Instant>,
}

impl ProfileScriptInputs {
    fn subscription(&self, kind: ScriptInputKind) -> &Subscription {
        match kind {
            ScriptInputKind::Keyboard => &self.keyboard,
            ScriptInputKind::Mouse => &self.mouse,
        }
    }

    fn subscription_mut(&mut self, kind: ScriptInputKind) -> &mut Subscription {
        match kind {
            ScriptInputKind::Keyboard => &mut self.keyboard,
            ScriptInputKind::Mouse => &mut self.mouse,
        }
    }
}

impl Subscription {
    fn starting_due(&self) -> bool {
        self.listener.is_none() && self.retry_at.is_none_or(|retry| Instant::now() >= retry)
    }
}

enum Reader {
    Keyboard(GamingKeyEvents<Hidraw>),
    Mouse(MouseButtonEvents<Hidraw>),
}

impl Reader {
    fn receive(&mut self, timeout: Duration) -> Result<Vec<ScriptInputEvent>> {
        match self {
            Self::Keyboard(reader) => Ok(reader
                .receive(timeout)?
                .into_iter()
                .map(ScriptInputEvent::Keyboard)
                .collect()),
            Self::Mouse(reader) => Ok(reader
                .receive(timeout)?
                .into_iter()
                .map(ScriptInputEvent::Mouse)
                .collect()),
        }
    }
}

struct Listener {
    device: Device,
    connections: Connections,
    stop: Arc<AtomicBool>,
    worker: Option<JoinHandle<Result<()>>>,
    events: Receiver<Vec<ScriptInputEvent>>,
    pending: Option<Vec<ScriptInputEvent>>,
    check_at: Instant,
    verification_deferred_since: Option<Instant>,
    acknowledged_bank: Option<u8>,
}

impl Listener {
    fn start(device: Device, connections: Connections, mut reader: Reader) -> Self {
        let stop = Arc::new(AtomicBool::new(false));
        let cancelled = stop.clone();
        let (send, events) = sync_channel(16);
        let worker = thread::spawn(move || {
            while !cancelled.load(Ordering::Relaxed) {
                match reader.receive(Duration::from_millis(50)) {
                    Ok(events) if !events.is_empty() => send.try_send(events).map_err(|_| {
                        Error::Unavailable("The script input event queue could not keep up".into())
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
            acknowledged_bank: None,
        }
    }

    fn poll(&mut self, sysfs: &Path) -> Result<Option<Vec<ScriptInputEvent>>> {
        if self
            .worker
            .as_ref()
            .is_some_and(|worker| worker.is_finished())
        {
            self.finish()?;
            return Err(Error::Unavailable("Script input reader stopped".into()));
        }
        if !self.connections.owns_hid(sysfs, &self.device) {
            return Err(Error::HidDeviceChanged("Script input device disconnected"));
        }
        if self.pending.is_none() {
            match self.events.try_recv() {
                Ok(events) => self.pending = Some(events),
                Err(TryRecvError::Empty) => {}
                Err(TryRecvError::Disconnected) => {
                    return Err(Error::Unavailable("Script input reader stopped".into()));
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
                Error::Protocol("Script input reader terminated unexpectedly".into())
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
    fn restore_script_input_route(&self, kind: ScriptInputKind) -> Result<()> {
        let Some(record) = self.store.script_input_route(kind)? else {
            return Ok(());
        };
        // Inodes from another boot and replaced devices cannot establish ownership.
        if record.boot_id != boot_id()? || !record.original_interface_present(&self.sysfs)? {
            self.store.clear_script_input_route(kind)?;
            return Ok(());
        }
        let (_, connections) = crate::devices::discover_with_connections(&self.sysfs);
        match record.set(
            &self.sysfs,
            &connections,
            kind,
            false,
            Instant::now() + COMMAND_BUDGET,
            || Ok(()),
        ) {
            Ok(()) => self.store.clear_script_input_route(kind)?,
            Err(error) => return Err(error),
        }
        Ok(())
    }

    pub(super) fn restore_script_input_routes(&mut self) {
        for kind in ScriptInputKind::ALL {
            if let Err(error) = self.restore_script_input_route(kind) {
                eprintln!("{} recovery: {error}", kind.label());
                self.profile_script_inputs.subscription_mut(kind).retry_at =
                    Some(Instant::now() + RETRY_DELAY);
            }
        }
    }

    fn start_script_input(&mut self, kind: ScriptInputKind, device_id: &str) -> Result<Listener> {
        self.restore_script_input_route(kind)?;
        let (devices, connections) = crate::devices::discover_with_connections(&self.sysfs);
        let device = self
            .device_registry
            .resolve_profile_endpoint(&devices, device_id)?;
        if self.pairing.blocks(&device.id) {
            return Err(Error::Unavailable(
                "Finish pairing before starting script input events".into(),
            ));
        }
        let deadline = Instant::now() + COMMAND_BUDGET;
        let mut client =
            registry::open_current_verified(&self.sysfs, &connections, &device, deadline)?;
        let observed_kind = client.device_kind()?;
        if observed_kind.as_deref().unwrap_or(&device.kind) != kind.device_kind() {
            return Err(Error::Unavailable(format!(
                "Choose a compatible HID++ {}",
                kind.device_kind().to_lowercase()
            )));
        }
        let reader = match kind {
            ScriptInputKind::Keyboard => {
                if client.onboard_mode()? == Some(1) {
                    return Err(Error::Unavailable(
                        "Switch the keyboard out of onboard memory mode before routing gaming keys"
                            .into(),
                    ));
                }
                Reader::Keyboard(client.into_gaming_key_events()?)
            }
            // MouseButtonSpy reports physical input independently of the
            // current native mappings and onboard mode.
            ScriptInputKind::Mouse => Reader::Mouse(client.into_mouse_button_events()?),
        };
        let record = ScriptInputRoute::prepare(&device, &connections, boot_id()?)?;
        record.set(
            &self.sysfs,
            &connections,
            kind,
            true,
            Instant::now() + COMMAND_BUDGET,
            || Ok(self.store.record_script_input_route(kind, &record)?),
        )?;
        Ok(Listener::start(device, connections, reader))
    }

    fn stop_script_input(&mut self, kind: ScriptInputKind) {
        if kind == ScriptInputKind::Keyboard {
            self.profile_script_inputs.pending_keyboard_bank = None;
        }
        if let Some(mut listener) = self
            .profile_script_inputs
            .subscription_mut(kind)
            .listener
            .take()
        {
            let _ = listener.finish();
        }
        let restored = self.restore_script_input_route(kind);
        self.profile_script_inputs.subscription_mut(kind).retry_at = restored
            .as_ref()
            .err()
            .map(|_| Instant::now() + RETRY_DELAY);
        self.profile_script.input_status(
            kind,
            false,
            restored.err().map(|error| error.to_string()),
        );
    }

    pub(super) fn stop_profile_script_inputs(&mut self) {
        for kind in ScriptInputKind::ALL {
            self.stop_script_input(kind);
        }
    }

    pub(super) fn script_input_starting_due(&self) -> bool {
        ScriptInputKind::ALL.into_iter().any(|kind| {
            self.profile_script.input_device(kind).is_some()
                && self.profile_script_inputs.subscription(kind).starting_due()
        })
    }

    pub(super) fn queue_script_keyboard_bank(&mut self, bank: u8) {
        if self
            .profile_script
            .configured_input_device(ScriptInputKind::Keyboard)
            .is_some()
        {
            self.profile_script_inputs.pending_keyboard_bank = Some(bank);
        }
    }

    fn apply_script_keyboard_bank(&mut self) -> Result<bool> {
        let inputs = &mut self.profile_script_inputs;
        let Some(listener) = inputs.keyboard.listener.as_mut() else {
            return Ok(false);
        };
        let Some(bank) = inputs.pending_keyboard_bank.take() else {
            return Ok(false);
        };
        if listener.acknowledged_bank == Some(bank) {
            // A later selection may have failed before sending a command.
            // The requested bank is already confirmed; clear that stale error.
            return Ok(true);
        }
        if self.pairing.blocks(&listener.device.id) {
            return Err(Error::Unavailable(
                "Finish pairing before changing the keyboard bank".into(),
            ));
        }
        let record = self
            .store
            .script_input_route(ScriptInputKind::Keyboard)?
            .filter(|route| route.device.id == listener.device.id)
            .ok_or_else(|| Error::Unavailable("No active keyboard routing reservation".into()))?;
        let connection = listener
            .connections
            .observed_hid(&listener.device)
            .ok_or_else(|| Error::HidDeviceChanged("Script keyboard connection changed"))?;
        let endpoint = listener
            .device
            .hid_path
            .as_deref()
            .ok_or_else(|| Error::Unavailable("HID path is missing".into()))?;
        let address = listener
            .device
            .hidpp
            .as_ref()
            .ok_or_else(|| Error::Unavailable("No HID++ endpoint was discovered".into()))?;
        let boot = boot_id()?;
        let journal =
            super::lighting_journal::Journal::acquire(endpoint, address.index, &boot, connection)?;
        let mut ids = journal.read()?;
        let software_id = ids.available(None).ok_or_else(|| {
            Error::Unavailable(
                "Reconnect the keyboard before trying another M-key indicator command".into(),
            )
        })?;
        // A lost reply can outlive this helper or daemon. Persist the ID
        // reservation before sending, and retire it on an uncertain command.
        let mut in_flight = ids;
        in_flight.retire(software_id);
        journal.write(in_flight)?;
        listener.acknowledged_bank = None;
        let result = record.set_mkey_bank(
            &self.sysfs,
            &listener.connections,
            bank,
            Instant::now() + COMMAND_BUDGET,
            software_id,
            &mut ids,
        );
        if !listener.connections.owns_hid(&self.sysfs, &listener.device) {
            return Err(Error::HidDeviceChanged(
                "Script keyboard connection changed",
            ));
        }
        journal.write(ids)?;
        result?;
        listener.acknowledged_bank = Some(bank);
        Ok(true)
    }

    pub(super) fn poll_profile_script_inputs(&mut self) {
        for kind in ScriptInputKind::ALL {
            let selected = self.profile_script.input_device(kind).map(str::to_owned);
            if self
                .profile_script_inputs
                .subscription(kind)
                .listener
                .as_ref()
                .is_some_and(|listener| selected.as_deref() != Some(listener.device.id.as_str()))
            {
                self.stop_script_input(kind);
            }
            let now = Instant::now();
            if self
                .profile_script_inputs
                .subscription(kind)
                .retry_at
                .is_some_and(|retry| now >= retry)
            {
                self.profile_script_inputs.subscription_mut(kind).retry_at = None;
                if let Err(error) = self.restore_script_input_route(kind) {
                    self.profile_script_inputs.subscription_mut(kind).retry_at =
                        Some(now + RETRY_DELAY);
                    self.profile_script
                        .input_status(kind, false, Some(error.to_string()));
                }
            }
            let Some(device_id) = selected else {
                continue;
            };
            if self.profile_script_inputs.subscription(kind).starting_due() {
                match self.start_script_input(kind, &device_id) {
                    Ok(listener) => {
                        self.profile_script_inputs.subscription_mut(kind).listener = Some(listener);
                        self.profile_script.input_status(kind, true, None);
                    }
                    Err(error) => {
                        // A missing setter reply may still have activated the subscription.
                        let cleanup = self.restore_script_input_route(kind);
                        self.profile_script_inputs.subscription_mut(kind).retry_at =
                            Some(Instant::now() + RETRY_DELAY);
                        let message = cleanup.err().map_or_else(
                            || error.to_string(),
                            |cleanup| {
                                format!("{error}. {} release pending: {cleanup}", kind.label())
                            },
                        );
                        self.profile_script.input_status(kind, false, Some(message));
                    }
                }
            }
            if kind == ScriptInputKind::Keyboard {
                match self.apply_script_keyboard_bank() {
                    Ok(true) => self.profile_script.input_status(kind, true, None),
                    Ok(false) => {}
                    Err(error) => self.profile_script.input_status(
                        kind,
                        true,
                        Some(format!("M-key indicator: {error}")),
                    ),
                }
            }
            if let Some(listener) = self
                .profile_script_inputs
                .subscription_mut(kind)
                .listener
                .as_mut()
            {
                match listener.poll(&self.sysfs) {
                    Ok(Some(events)) => self.profile_script.enqueue_input_events(events),
                    Ok(None) => {}
                    Err(error) => {
                        // A missing release edge must never leave inputs held by
                        // the script. Its lifecycle owns output from both devices.
                        self.stop_script_macro();
                        self.profile_script.restart();
                        self.stop_profile_script_inputs();
                        self.profile_script_inputs.subscription_mut(kind).retry_at =
                            Some(Instant::now() + RETRY_DELAY);
                        self.profile_script
                            .input_status(kind, false, Some(error.to_string()));
                        return;
                    }
                }
            }
        }
    }

    pub(super) fn script_input_work(&self) -> bool {
        ScriptInputKind::ALL.into_iter().any(|kind| {
            let subscription = self.profile_script_inputs.subscription(kind);
            subscription.listener.is_some() || subscription.retry_at.is_some()
        })
    }

    pub(super) fn script_input_route_matches(
        &self,
        predicate: impl Fn(&Device) -> bool,
    ) -> Result<bool> {
        for kind in ScriptInputKind::ALL {
            if self
                .store
                .script_input_route(kind)?
                .is_some_and(|route| predicate(&route.device))
            {
                return Ok(true);
            }
        }
        Ok(false)
    }
}
