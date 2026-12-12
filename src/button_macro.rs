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
    pub presses: Receiver<Arc<AtomicBool>>,
    stop: Arc<AtomicBool>,
    active: Arc<Mutex<Option<Arc<AtomicBool>>>>,
    worker: JoinHandle<Result<()>>,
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
        let while_held = definition.mode == RepeatMode::WhileHeld;
        let (send, presses) = sync_channel(4);
        let worker = thread::spawn(move || {
            let mut held = None::<Arc<AtomicBool>>;
            let mut next_identity_check = Instant::now() + Duration::from_millis(250);
            let result = (|| {
                while !cancellation.load(Ordering::Relaxed) {
                    if Instant::now() >= next_identity_check {
                        Self::verify_endpoint(&sysfs, &observed, &endpoint)?;
                        next_identity_check = Instant::now() + Duration::from_millis(250);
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
            stop,
            active,
            worker,
        }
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
            registry::open_current_verified(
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
        self.worker.is_finished()
    }

    pub fn stop(self) -> Result<()> {
        self.stop.store(true, Ordering::Relaxed);
        self.worker
            .join()
            .map_err(|_| Error::Protocol("Button monitor stopped unexpectedly".into()))?
    }
}
