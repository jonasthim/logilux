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
    pub definition: MacroDefinition,
    pub control_id: u16,
    presses: Receiver<Arc<AtomicBool>>,
    deferred_press: Option<Arc<AtomicBool>>,
    stop: Arc<AtomicBool>,
    active: Arc<Mutex<Option<Arc<AtomicBool>>>>,
    worker: JoinHandle<Result<()>>,
    identity_worker: Option<JoinHandle<Result<()>>>,
}

impl ButtonMacro {
    pub fn observer(
        sysfs: &Path,
        connections: &Connections,
        device: &Device,
    ) -> Result<ButtonEvents<Hidraw>> {
        registry::open_current_verified(
            sysfs,
            connections,
            device,
            Instant::now() + Duration::from_secs(2),
        )?
        .into_button_events()
    }

    pub fn start(
        mut events: ButtonEvents<Hidraw>,
        sysfs: PathBuf,
        device: Device,
        connections: Connections,
        control: u16,
        definition: MacroDefinition,
    ) -> Self {
        let stop = Arc::new(AtomicBool::new(false));
        let cancellation = stop.clone();
        let active = Arc::new(Mutex::new(None::<Arc<AtomicBool>>));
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
        let while_held = definition.mode == RepeatMode::WhileHeld;
        let (send, presses) = sync_channel(4);
        let worker = thread::spawn(move || {
            let mut held = None::<Arc<AtomicBool>>;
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
                        match edge {
                            ButtonEvent::Pressed(id) if id == control => {
                                let token = Arc::new(AtomicBool::new(false));
                                if while_held {
                                    held = Some(token.clone());
                                }
                                send.try_send(token).map_err(|_| {
                                    Error::Unavailable(
                                        "The button event queue could not keep up".into(),
                                    )
                                })?;
                            }
                            ButtonEvent::Released(id) if id == control => {
                                if let Some(token) = held.take() {
                                    token.store(true, Ordering::Relaxed);
                                }
                            }
                            _ => {}
                        }
                    }
                }
                Ok(())
            })();
            if let Some(token) = held {
                token.store(true, Ordering::Relaxed);
            }
            cancellation.store(true, Ordering::Relaxed);
            if let Some(token) = running
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .take()
            {
                token.store(true, Ordering::Relaxed);
            }
            result
        });
        Self {
            device,
            connections,
            definition,
            control_id: control,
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

    pub fn next_press(&mut self) -> Option<Arc<AtomicBool>> {
        self.deferred_press
            .take()
            .or_else(|| self.presses.try_recv().ok())
    }

    pub fn defer_press(&mut self, press: Arc<AtomicBool>) {
        self.deferred_press = Some(press);
    }

    pub fn verify(&self, sysfs: &Path) -> Result<()> {
        Self::verify_endpoint(sysfs, &self.connections, &self.device)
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

    pub fn track(&self, token: Arc<AtomicBool>) {
        let mut active = self
            .active
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if self.stop.load(Ordering::Relaxed) {
            token.store(true, Ordering::Relaxed);
        }
        *active = Some(token);
    }

    pub fn is_finished(&self) -> bool {
        self.stop.load(Ordering::Relaxed)
            || self.worker.is_finished()
            || self
                .identity_worker
                .as_ref()
                .is_some_and(JoinHandle::is_finished)
    }

    pub fn stop(self) -> Result<()> {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(worker) = &self.identity_worker {
            worker.thread().unpark();
        }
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
