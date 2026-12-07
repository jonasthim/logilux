use crate::{
    client::read_message,
    error::{Error, Result},
    protocol::*,
    store::Store,
};
use std::{
    fs::{self, File, OpenOptions},
    io::{BufReader, Write},
    os::{
        fd::AsRawFd,
        unix::{
            fs::{DirBuilderExt, FileTypeExt, MetadataExt, OpenOptionsExt, PermissionsExt},
            net::{UnixListener, UnixStream},
        },
    },
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};
type MacroJob = (
    Arc<AtomicBool>,
    std::thread::JoinHandle<Result<crate::macros::ExecutionReport>>,
);
pub static TERMINATE: AtomicBool = AtomicBool::new(false);
pub struct Service {
    listener: UnixListener,
    store: Store,
    state_dir: PathBuf,
    _lock: File,
    headset_states: std::collections::BTreeMap<String, crate::devices::centurion::HeadsetState>,
    macro_job: Option<MacroJob>,
    macro_id: Option<uuid::Uuid>,
    macro_status: Option<String>,
    macro_error: Option<String>,
    macro_output: Arc<Mutex<Option<crate::input::LinuxInputSink>>>,
}
impl Service {
    pub fn bind(state: &Path) -> Result<Self> {
        if state.exists() {
            let metadata = fs::symlink_metadata(state)?;
            if !metadata.is_dir()
                || metadata.file_type().is_symlink()
                || metadata.uid() != unsafe { libc::geteuid() }
                || metadata.permissions().mode() & 0o077 != 0
            {
                return Err(Error::Unavailable(
                    "State directory must be a private directory owned by this user (mode 0700)"
                        .into(),
                ));
            }
        } else {
            let mut builder = fs::DirBuilder::new();
            builder.recursive(true).mode(0o700).create(state)?;
        }
        let lock = OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .mode(0o600)
            .custom_flags(libc::O_NOFOLLOW | libc::O_CLOEXEC)
            .open(state.join("service.lock"))?;
        // SAFETY: the lock file descriptor remains alive for this service's lifetime.
        if unsafe { libc::flock(lock.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) } != 0 {
            return Err(Error::Unavailable(
                "The device service is already running".into(),
            ));
        }
        let socket = state.join("service.sock");
        if let Ok(metadata) = fs::symlink_metadata(&socket) {
            if !metadata.file_type().is_socket() || metadata.uid() != unsafe { libc::geteuid() } {
                return Err(Error::Unavailable(
                    "Service socket path is occupied by another file".into(),
                ));
            }
            if UnixStream::connect(&socket).is_ok() {
                return Err(Error::Unavailable(
                    "An existing service is using this socket".into(),
                ));
            }
            fs::remove_file(&socket)?;
        }
        let store = Store::open(&state.join("profiles.db"))?;
        fs::set_permissions(state.join("profiles.db"), fs::Permissions::from_mode(0o600))?;
        let listener = UnixListener::bind(&socket)?;
        fs::set_permissions(&socket, fs::Permissions::from_mode(0o600))?;
        listener.set_nonblocking(true)?;
        Ok(Self {
            listener,
            store,
            state_dir: state.into(),
            _lock: lock,
            headset_states: std::collections::BTreeMap::new(),
            macro_job: None,
            macro_id: None,
            macro_status: None,
            macro_error: None,
            macro_output: Arc::new(Mutex::new(None)),
        })
    }
    pub fn run_until(mut self, stop: Arc<AtomicBool>) -> Result<()> {
        while !stop.load(Ordering::Relaxed) && !TERMINATE.load(Ordering::Relaxed) {
            match self.listener.accept() {
                Ok((stream, _)) => {
                    if let Err(error) = self.handle_connection(stream) {
                        eprintln!("Service request: {error}");
                    }
                }
                Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                    std::thread::sleep(Duration::from_millis(10))
                }
                Err(e) => return Err(e.into()),
            }
        }
        Ok(())
    }
    fn finish_macro(
        &mut self,
        job: std::thread::JoinHandle<Result<crate::macros::ExecutionReport>>,
    ) -> Result<()> {
        self.macro_id = None;
        let result = job
            .join()
            .map_err(|_| Error::Protocol("Macro worker terminated unexpectedly".into()))
            .and_then(|r| r);
        match result {
            Ok(report) => {
                self.macro_status = Some(format!(
                    "Macro {} · {} cycles · {} events; key cleanup completed",
                    if report.cancelled {
                        "stopped"
                    } else {
                        "completed"
                    },
                    report.iterations,
                    report.events_sent
                ));
                self.macro_error = None;
                Ok(())
            }
            Err(error) => {
                self.macro_status = Some("Macro failed".into());
                self.macro_error = Some(error.to_string());
                Err(error)
            }
        }
    }
    fn stop_macro(&mut self) -> Result<()> {
        if let Some((cancel, job)) = self.macro_job.take() {
            cancel.store(true, Ordering::Relaxed);
            self.finish_macro(job)?;
        }
        Ok(())
    }
    fn reap_macro(&mut self) {
        if self
            .macro_job
            .as_ref()
            .is_some_and(|(_, job)| job.is_finished())
            && let Some((_, job)) = self.macro_job.take()
        {
            let _ = self.finish_macro(job);
        }
    }
    fn snapshot(&mut self) -> Result<Snapshot> {
        self.reap_macro();
        let mut diagnostics = Vec::new();
        if let Some(error) = &self.macro_error {
            diagnostics.push(format!("Macro: {error}"));
        }
        let audio = match crate::audio::sinks() {
            Ok(a) => a,
            Err(e) => {
                diagnostics.push(e.to_string());
                vec![]
            }
        };
        let mut devices = crate::devices::discover(Path::new("/sys"));
        for device in &mut devices {
            if let Some(state) = self.headset_states.get(&device.id) {
                device.battery = Some(state.battery);
                device.status = if state.charging {
                    "Last reading: charging".into()
                } else {
                    "Last battery reading".into()
                };
            }
        }
        Ok(Snapshot {
            profiles: self.store.profiles()?,
            selected: self.store.selected_profile()?,
            macros: self.store.macros()?,
            devices,
            audio,
            diagnostics,
            macro_status: self.macro_status.clone(),
        })
    }
    fn dispatch(&mut self, request: Request) -> Result<Response> {
        match request {
            Request::Shutdown => {
                TERMINATE.store(true, Ordering::Relaxed);
                return Ok(Response::Message("Device service stopped".into()));
            }
            Request::Snapshot => {}
            Request::SaveProfile {
                profile,
                expected_revision,
            } => {
                self.store.save_profile(&profile, expected_revision)?;
            }
            Request::DeleteProfile { id } => {
                if self.store.selected_profile()? == Some(id) {
                    self.stop_macro()?;
                }
                self.store.delete_profile(id)?;
            }
            Request::SelectProfile { id } => {
                self.stop_macro()?;
                self.store.select_profile(id)?;
            }
            Request::ImportProfile { json } => {
                self.store.import_profile(json.as_bytes())?;
            }
            Request::ExportProfile { id } => {
                return Ok(Response::ProfileExport(
                    String::from_utf8(self.store.export_profile(id)?)
                        .map_err(|e| Error::Protocol(e.to_string()))?,
                ));
            }
            Request::SaveMacro { definition } => self.store.save_macro(&definition)?,
            Request::DeleteMacro { id } => {
                if self.macro_id == Some(id) {
                    self.stop_macro()?;
                }
                self.store.delete_macro(id)?;
            }
            Request::ApplyDevice {
                device_id,
                profile_id,
            } => {
                let profile = self.store.profile(profile_id)?;
                let settings = profile.devices.get(&device_id).ok_or_else(|| {
                    Error::Protocol("No saved configuration for this device".into())
                })?;
                let devices = crate::devices::discover(Path::new("/sys"));
                let device = devices
                    .iter()
                    .find(|d| d.id == device_id)
                    .ok_or_else(|| Error::Unavailable("Device is disconnected".into()))?;
                let mut report = crate::devices::ApplyReport {
                    device_id: device_id.clone(),
                    ..Default::default()
                };
                if device.kind == "CAMERA" {
                    return Ok(Response::Applied(crate::camera::apply(
                        device,
                        &settings.camera,
                    )?));
                }
                if device.usb_id == "046d:0af7" {
                    let mut headset = crate::devices::centurion::Centurion::open(
                        device
                            .hid_path
                            .as_deref()
                            .ok_or_else(|| Error::Unavailable("HID path is missing".into()))?,
                    )?;
                    match headset.set_sidetone(settings.headset.sidetone) {
                        Ok(()) => report.applied.push("Sidetone (readback verified)".into()),
                        Err(e) => report.errors.push(format!("Sidetone: {e}")),
                    }
                    match headset.set_sleep_minutes(settings.headset.sleep_minutes) {
                        Ok(()) => report
                            .applied
                            .push("Sleep timer (readback verified)".into()),
                        Err(e) => report.errors.push(format!("Sleep timer: {e}")),
                    }
                    if let Some(gains) = settings.onboard_eq {
                        match headset.set_equalizer(gains) {
                            Ok(()) => report
                                .applied
                                .push("Onboard EQ (parameter readback verified)".into()),
                            Err(e) => report.errors.push(format!("Onboard EQ: {e}")),
                        }
                    }
                    report.unavailable.push("Microphone effects and spatial audio are not yet connected to this device.".into());
                    if let Ok(state) = headset.state() {
                        self.headset_states.insert(device_id, state);
                    }
                } else {
                    report.unavailable.push("Configuration is saved. This model's hardware controls are not yet verified.".into());
                }
                return Ok(Response::Applied(report));
            }
            Request::CameraControls { device_id } => {
                let devices = crate::devices::discover(Path::new("/sys"));
                let device = devices
                    .iter()
                    .find(|d| d.id == device_id && d.kind == "CAMERA")
                    .ok_or_else(|| Error::Unavailable("Camera is disconnected".into()))?;
                let controls = crate::camera::controls(&crate::camera::find_node(device)?)?;
                return Ok(Response::CameraControls {
                    device_id,
                    controls,
                });
            }
            Request::SetAudioVolume { sink, percent } => crate::audio::set_volume(&sink, percent)?,
            Request::ProbeDevice { device_id } => {
                let devices = crate::devices::discover(Path::new("/sys"));
                let device = devices
                    .iter()
                    .find(|d| d.id == device_id)
                    .ok_or_else(|| Error::Unavailable("Device is disconnected".into()))?;
                if device.usb_id != "046d:0af7" {
                    return Err(Error::Unavailable(
                        "Live protocol inspection is currently implemented for PRO X 2 LIGHTSPEED."
                            .into(),
                    ));
                }
                let mut headset = crate::devices::centurion::Centurion::open(
                    device
                        .hid_path
                        .as_deref()
                        .ok_or_else(|| Error::Unavailable("HID path is missing".into()))?,
                )?;
                let state = headset.state()?;
                self.headset_states.insert(device_id.clone(), state.clone());
                return Ok(Response::HeadsetState { device_id, state });
            }
            Request::RunMacro { id } => {
                if self
                    .macro_job
                    .as_ref()
                    .is_some_and(|(_, job)| !job.is_finished())
                {
                    return Err(Error::Unavailable(
                        "A macro is running; stop it before starting another".into(),
                    ));
                }
                self.reap_macro();
                let definition = self
                    .store
                    .macros()?
                    .into_iter()
                    .find(|m| m.id == id)
                    .ok_or(crate::store::StoreError::NotFound)?;
                if matches!(definition.mode, crate::model::RepeatMode::WhileHeld) {
                    return Err(Error::Unavailable(
                        "While-held playback needs a physical assignment trigger".into(),
                    ));
                }
                if definition
                    .steps
                    .iter()
                    .any(|s| matches!(s, crate::model::MacroStep::Text(_)))
                {
                    return Err(Error::Unavailable("Text playback needs a keyboard-layout adapter; key-code sequences are supported".into()));
                }
                let cancel = Arc::new(AtomicBool::new(false));
                let flag = cancel.clone();
                let output = self.macro_output.clone();
                let job = std::thread::spawn(move || {
                    // The worker owns the device while executing; errors/panics destroy it
                    // as a final release fallback. Only a successful cleanup returns it.
                    let existing = output
                        .lock()
                        .map_err(|_| Error::Protocol("Macro output lock failed".into()))?
                        .take();
                    let fresh = existing.is_none();
                    let mut sink = match existing {
                        Some(sink) => sink,
                        None => crate::input::LinuxInputSink::open(&(1..=767).collect::<Vec<_>>())?,
                    };
                    if fresh {
                        let ready = std::time::Instant::now() + Duration::from_secs(1);
                        while std::time::Instant::now() < ready && !flag.load(Ordering::Relaxed) {
                            std::thread::sleep(Duration::from_millis(5));
                        }
                    }
                    // A cancelled startup never makes an uninitialized handle reusable.
                    if fresh && flag.load(Ordering::Relaxed) {
                        return Ok(crate::macros::ExecutionReport {
                            cancelled: true,
                            ..Default::default()
                        });
                    }
                    let result = crate::macros::execute(&definition, &mut sink, &flag);
                    if result.is_ok() {
                        *output
                            .lock()
                            .map_err(|_| Error::Protocol("Macro output lock failed".into()))? =
                            Some(sink);
                    }
                    result
                });
                self.macro_job = Some((cancel, job));
                self.macro_id = Some(id);
                self.macro_status = Some("Macro starting / running".into());
                self.macro_error = None;
                return Ok(Response::Message(
                    "Macro queued; playback status appears in the macro editor".into(),
                ));
            }
            Request::CancelMacro => {
                self.stop_macro()?;
                return Ok(Response::Message(
                    "Macro stopped; key cleanup completed".into(),
                ));
            }
        }
        Ok(Response::Snapshot(self.snapshot()?))
    }
    fn handle_connection(&mut self, mut stream: UnixStream) -> Result<()> {
        stream.set_read_timeout(Some(Duration::from_millis(500)))?;
        stream.set_write_timeout(Some(Duration::from_secs(2)))?;
        let mut credentials: libc::ucred = unsafe { std::mem::zeroed() };
        let mut size = std::mem::size_of::<libc::ucred>() as libc::socklen_t;
        // SAFETY: credentials/size have the exact SO_PEERCRED ABI and valid writable storage.
        if unsafe {
            libc::getsockopt(
                stream.as_raw_fd(),
                libc::SOL_SOCKET,
                libc::SO_PEERCRED,
                (&mut credentials as *mut libc::ucred).cast(),
                &mut size,
            )
        } != 0
            || credentials.uid != unsafe { libc::geteuid() }
        {
            return Err(Error::Unavailable(
                "Service peer belongs to a different user".into(),
            ));
        }
        let mut id = 0;
        let result = (|| {
            let bytes = read_message(BufReader::new(&stream))?;
            let wire: WireRequest = serde_json::from_slice(&bytes)?;
            id = wire.id;
            if wire.version != VERSION {
                return Err(Error::Protocol("Unsupported protocol version".into()));
            }
            self.dispatch(wire.request)
        })();
        let mut response = WireResponse {
            version: VERSION,
            id,
            result: result.map_err(|e: Error| RemoteError {
                kind: "request_failed".into(),
                message: e.to_string(),
            }),
        };
        let mut body = serde_json::to_vec(&response)?;
        if body.len() > MAX_MESSAGE - 1 {
            response.result = Err(RemoteError {
                kind: "size_limit".into(),
                message: "Response exceeds service size limit".into(),
            });
            body = serde_json::to_vec(&response)?;
        }
        stream.write_all(&body)?;
        stream.write_all(b"\n")?;
        Ok(())
    }
}
impl Drop for Service {
    fn drop(&mut self) {
        if let Some((cancel, job)) = self.macro_job.take() {
            cancel.store(true, Ordering::Relaxed);
            let _ = job.join();
        }
        let _ = fs::remove_file(self.state_dir.join("service.sock"));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn deleting_active_profile_cancels_running_macro() {
        let t = tempfile::Builder::new()
            .permissions(fs::Permissions::from_mode(0o700))
            .tempdir()
            .unwrap();
        let mut service = Service::bind(t.path()).unwrap();
        let profile = service
            .store
            .save_profile(&crate::model::Profile::new("Active").unwrap(), 0)
            .unwrap();
        service.store.select_profile(profile.id).unwrap();
        let cancel = Arc::new(AtomicBool::new(false));
        let flag = cancel.clone();
        let job = std::thread::spawn(move || {
            while !flag.load(Ordering::Relaxed) {
                std::thread::sleep(Duration::from_millis(1));
            }
            Ok(crate::macros::ExecutionReport {
                cancelled: true,
                ..Default::default()
            })
        });
        service.macro_job = Some((cancel.clone(), job));
        service
            .dispatch(Request::DeleteProfile { id: profile.id })
            .unwrap();
        assert!(cancel.load(Ordering::Relaxed));
        assert!(service.macro_job.is_none());
    }
    #[test]
    fn finished_macro_failure_is_preserved_in_diagnostics() {
        let t = tempfile::Builder::new()
            .permissions(fs::Permissions::from_mode(0o700))
            .tempdir()
            .unwrap();
        let mut service = Service::bind(t.path()).unwrap();
        let job = std::thread::spawn(|| Err(Error::Unavailable("injected output failure".into())));
        while !job.is_finished() {
            std::thread::yield_now();
        }
        service.macro_job = Some((Arc::new(AtomicBool::new(false)), job));
        for _ in 0..2 {
            assert!(
                service
                    .snapshot()
                    .unwrap()
                    .diagnostics
                    .iter()
                    .any(|d| d.contains("injected output failure"))
            );
        }
    }
}
