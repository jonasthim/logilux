use crate::{
    devices::{
        Connections, Device,
        assignment_controls::{ButtonEvent, ButtonEvents},
        registry,
        transport::Hidraw,
    },
    error::{Error, Result},
    model::{MacroDefinition, RepeatMode},
};
use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
        mpsc::{Receiver, sync_channel},
    },
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};

pub(crate) struct ButtonMacro {
    pub device: Device,
    connections: Arc<Connections>,
    pub bindings: BTreeMap<u16, MacroDefinition>,
    modes: Arc<Mutex<BTreeMap<u16, RepeatMode>>>,
    presses: Receiver<ButtonPress>,
    deferred_press: Option<ButtonPress>,
    stop: Arc<AtomicBool>,
    active: Arc<Mutex<Option<ButtonPress>>>,
    worker: JoinHandle<Result<()>>,
    identity_worker: Option<JoinHandle<Result<()>>>,
}

#[derive(Clone)]
pub(crate) struct ButtonPress {
    pub control_id: u16,
    pub cancel: Arc<AtomicBool>,
}

struct ButtonTriggers {
    modes: Arc<Mutex<BTreeMap<u16, RepeatMode>>>,
    held: BTreeMap<u16, Arc<AtomicBool>>,
}

impl ButtonTriggers {
    fn edge(&mut self, edge: ButtonEvent) -> Option<ButtonPress> {
        match edge {
            ButtonEvent::Pressed(control_id) => {
                let mode = self
                    .modes
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner)
                    .get(&control_id)
                    .copied()?;
                let cancel = Arc::new(AtomicBool::new(false));
                if mode == RepeatMode::WhileHeld {
                    self.held.insert(control_id, cancel.clone());
                }
                Some(ButtonPress { control_id, cancel })
            }
            ButtonEvent::Released(control_id) => {
                if let Some(cancel) = self.held.remove(&control_id) {
                    cancel.store(true, Ordering::Relaxed);
                }
                None
            }
        }
    }
}

impl Drop for ButtonTriggers {
    fn drop(&mut self) {
        for cancel in self.held.values() {
            cancel.store(true, Ordering::Relaxed);
        }
    }
}

impl ButtonMacro {
    pub fn observer(
        sysfs: &Path,
        connections: &Connections,
        device: &Device,
        deadline: Instant,
    ) -> Result<ButtonEvents<Hidraw>> {
        registry::open_current_verified(sysfs, connections, device, deadline)?.into_button_events()
    }

    pub fn start(
        mut events: ButtonEvents<Hidraw>,
        sysfs: PathBuf,
        device: Device,
        connections: Connections,
        bindings: BTreeMap<u16, MacroDefinition>,
    ) -> Self {
        let stop = Arc::new(AtomicBool::new(false));
        let cancellation = stop.clone();
        let active = Arc::new(Mutex::new(None::<ButtonPress>));
        let running = active.clone();
        let connections = Arc::new(connections);
        let observed = connections.clone();
        let endpoint = device.clone();
        let identity_worker = device
            .hidpp
            .as_ref()
            .is_some_and(|address| address.parent_id.is_some())
            .then(|| {
                Self::watch_receiver(
                    sysfs.clone(),
                    connections.clone(),
                    device.clone(),
                    stop.clone(),
                )
            });
        let modes = Arc::new(Mutex::new(
            bindings
                .iter()
                .map(|(&id, macro_)| (id, macro_.mode))
                .collect(),
        ));
        let mut triggers = ButtonTriggers {
            modes: modes.clone(),
            held: BTreeMap::new(),
        };
        let (send, presses) = sync_channel(4);
        let worker = thread::spawn(move || {
            let mut next_connection_check = Instant::now();
            let result = (|| {
                while !cancellation.load(Ordering::Relaxed) {
                    if Instant::now() >= next_connection_check {
                        if !observed.owns_hid(&sysfs, &endpoint) {
                            return Err(Error::Unavailable(
                                "The button device disconnected".into(),
                            ));
                        }
                        next_connection_check = Instant::now() + Duration::from_millis(250);
                    }
                    let edges = match events.receive(Duration::from_millis(50)) {
                        Ok(edges) => edges,
                        Err(Error::Timeout) => continue,
                        Err(error) => return Err(error),
                    };
                    for edge in edges {
                        if let Some(press) = triggers.edge(edge) {
                            send.try_send(press).map_err(|_| {
                                Error::Unavailable(
                                    "The button event queue could not keep up".into(),
                                )
                            })?;
                        }
                    }
                }
                Ok(())
            })();
            drop(triggers);
            cancellation.store(true, Ordering::Relaxed);
            if let Some(press) = running
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .as_ref()
            {
                press.cancel.store(true, Ordering::Relaxed);
            }
            result
        });
        Self {
            device,
            connections,
            bindings,
            modes,
            presses,
            deferred_press: None,
            stop,
            active,
            worker,
            identity_worker,
        }
    }

    fn watch_receiver(
        sysfs: PathBuf,
        connections: Arc<Connections>,
        device: Device,
        stop: Arc<AtomicBool>,
    ) -> JoinHandle<Result<()>> {
        // Identity checks send commands. A slow or occupied receiver must not
        // hold up the passive reader's release notifications.
        thread::spawn(move || {
            loop {
                thread::park_timeout(Duration::from_millis(250));
                if stop.load(Ordering::Relaxed) {
                    return Ok(());
                }
                match Self::verify_endpoint(&sysfs, &connections, &device) {
                    Ok(()) | Err(Error::HidBusy) => {}
                    Err(error) => {
                        stop.store(true, Ordering::Relaxed);
                        return Err(error);
                    }
                }
            }
        })
    }

    pub fn next_verified_press(&mut self, sysfs: &Path) -> Result<Option<ButtonPress>> {
        let Some(press) = self
            .deferred_press
            .take()
            .or_else(|| self.presses.try_recv().ok())
        else {
            return Ok(None);
        };
        if press.cancel.load(Ordering::Relaxed) {
            return Ok(None);
        }
        match Self::verify_endpoint(sysfs, &self.connections, &self.device) {
            Ok(()) => Ok((!press.cancel.load(Ordering::Relaxed)).then_some(press)),
            Err(Error::HidBusy) => {
                self.deferred_press = Some(press);
                Ok(None)
            }
            Err(error) => Err(error),
        }
    }

    fn verify_endpoint(sysfs: &Path, connections: &Connections, device: &Device) -> Result<()> {
        if device
            .hidpp
            .as_ref()
            .is_some_and(|address| address.parent_id.is_some())
        {
            registry::try_open_current_verified(
                sysfs,
                connections,
                device,
                Instant::now() + Duration::from_secs(1),
            )?;
        } else if !connections.owns_hid(sysfs, device) {
            return Err(Error::Unavailable("The button device disconnected".into()));
        }
        Ok(())
    }

    pub fn track(&self, press: ButtonPress) {
        let mut active = self
            .active
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if self.stop.load(Ordering::Relaxed) {
            press.cancel.store(true, Ordering::Relaxed);
        }
        *active = Some(press);
    }

    pub fn playback_control(&self, cancel: &Arc<AtomicBool>) -> Option<u16> {
        self.active
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .as_ref()
            .filter(|press| Arc::ptr_eq(&press.cancel, cancel))
            .map(|press| press.control_id)
    }

    pub fn is_finished(&self) -> bool {
        self.stop.load(Ordering::Relaxed)
            || self.worker.is_finished()
            || self
                .identity_worker
                .as_ref()
                .is_some_and(JoinHandle::is_finished)
    }

    pub fn request_stop(&self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(worker) = &self.identity_worker {
            worker.thread().unpark();
        }
    }

    pub fn contains_macro(&self, id: uuid::Uuid) -> bool {
        self.bindings.values().any(|binding| binding.id == id)
    }

    pub fn add_binding(&mut self, control_id: u16, definition: MacroDefinition) {
        let mode = definition.mode;
        self.bindings.insert(control_id, definition);
        self.modes
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .insert(control_id, mode);
    }

    pub fn shares_connection(&self, connections: &Connections, device: &Device) -> bool {
        self.device.hidpp == device.hidpp
            && self
                .connections
                .observed_hid(&self.device)
                .is_some_and(|connection| connections.observed_hid(device) == Some(connection))
    }

    pub fn stop(self) -> Result<()> {
        self.request_stop();
        let monitor = self
            .worker
            .join()
            .map_err(|_| Error::Protocol("Button monitor stopped unexpectedly".into()))
            .and_then(|result| result);
        let identity = self.identity_worker.map(|worker| {
            worker
                .join()
                .map_err(|_| {
                    Error::Protocol("Receiver identity monitor stopped unexpectedly".into())
                })
                .and_then(|result| result)
        });
        monitor?;
        identity.transpose().map(|_| ())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn releasing_one_held_button_preserves_the_other_button_press() {
        let mut triggers = ButtonTriggers {
            modes: Arc::new(Mutex::new(
                [
                    (0x53, RepeatMode::WhileHeld),
                    (0x56, RepeatMode::WhileHeld),
                    (0xc3, RepeatMode::Toggle),
                ]
                .into(),
            )),
            held: BTreeMap::new(),
        };
        assert!(triggers.edge(ButtonEvent::Pressed(0x54)).is_none());
        let left = triggers.edge(ButtonEvent::Pressed(0x53)).unwrap();
        let right = triggers.edge(ButtonEvent::Pressed(0x56)).unwrap();
        let toggle = triggers.edge(ButtonEvent::Pressed(0xc3)).unwrap();
        assert_eq!(
            [left.control_id, right.control_id, toggle.control_id],
            [0x53, 0x56, 0xc3]
        );
        assert!(triggers.edge(ButtonEvent::Released(0x53)).is_none());
        assert!(left.cancel.load(Ordering::Relaxed));
        assert!(!right.cancel.load(Ordering::Relaxed));
        assert!(triggers.edge(ButtonEvent::Released(0xc3)).is_none());
        assert!(!toggle.cancel.load(Ordering::Relaxed));
        drop(triggers);
        assert!(right.cancel.load(Ordering::Relaxed));
    }
}
