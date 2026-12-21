use crate::{
    application_focus,
    error::{Error, Result},
    profile_device_settings,
    protocol::*,
    store::{Store, StoredButtonDiversion},
};
use std::{
    collections::{BTreeMap, VecDeque},
    fs::{self, File, OpenOptions, TryLockError},
    io,
    os::unix::{
        fs::{DirBuilderExt, FileTypeExt, MetadataExt, OpenOptionsExt, PermissionsExt},
        net::{UnixListener, UnixStream},
    },
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    time::{Duration, Instant},
};
mod firmware;
mod lighting_journal;
mod pairing;
mod profile_buttons;
mod profile_mappings;
mod profile_script_inputs;
mod reply_frame;
mod request_frame;
use reply_frame::{ReplyFrame, WriteProgress};
use request_frame::RequestFrame;
type MacroJob = (
    Arc<AtomicBool>,
    std::thread::JoinHandle<Result<crate::macros::ExecutionReport>>,
);
pub static TERMINATE: AtomicBool = AtomicBool::new(false);
const MAX_OPEN_CLIENTS: usize = 8;
const PROFILE_DEVICE_INTERVAL: Duration = Duration::from_millis(250);
const PROFILE_DEVICE_BUDGET: Duration = Duration::from_millis(300);
const PROFILE_BUTTON_DISCOVERY_BUDGET: Duration = Duration::from_millis(1200);
struct VoiceBinding {
    profile: crate::voice::VoiceProfile,
    device_id: String,
    automatic_source_serial: Option<u64>,
    selected_source_serial: Option<u64>,
}

struct HeadsetBattery {
    connection: crate::devices::HidConnection,
    percent: u8,
    charging: bool,
}

struct HeadsetPresetNames {
    connection: crate::devices::HidConnection,
    scan: crate::devices::centurion::ParametricNameScan,
}

type FirmwareLookup = Result<(
    crate::devices::Device,
    crate::devices::Connections,
    crate::devices::firmware::updates::CheckedUpdates,
)>;

struct PendingFirmwareCheck {
    reply: Option<(UnixStream, u64, u32)>,
    result: mpsc::Receiver<FirmwareLookup>,
    expires: Instant,
}

struct PendingWheelRead {
    reply: Option<(UnixStream, u64, u32)>,
    device_id: String,
    result: mpsc::Receiver<Result<crate::devices::wheel::ReadResult>>,
    expires: Instant,
}

#[derive(PartialEq, Eq)]
enum ProfileConnection {
    Hid(crate::devices::HidConnection),
    WheelRange([u64; 6]),
}

#[derive(Clone, Copy)]
enum HidppRead {
    Manual,
    Automatic,
    Profile,
    Refresh,
}

struct ServiceLock(File);

impl ServiceLock {
    fn acquire(path: &Path) -> Result<Self> {
        let file = OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .mode(0o600)
            .custom_flags(libc::O_NOFOLLOW | libc::O_CLOEXEC)
            .open(path)?;
        match file.try_lock() {
            Ok(()) => Ok(Self(file)),
            Err(TryLockError::WouldBlock) => Err(Error::Unavailable(
                "The device service is already running".into(),
            )),
            Err(TryLockError::Error(error)) => Err(error.into()),
        }
    }
}

impl Drop for ServiceLock {
    fn drop(&mut self) {
        // A concurrent child can still share this file description before exec.
        let _ = self.0.unlock();
    }
}

fn private_state_directory(state: &Path) -> Result<()> {
    if state.exists() {
        let metadata = fs::symlink_metadata(state)?;
        if !metadata.is_dir()
            || metadata.file_type().is_symlink()
            || metadata.uid() != unsafe { libc::geteuid() }
            || metadata.permissions().mode() & 0o077 != 0
        {
            return Err(Error::Unavailable(
                "State directory must be a private directory owned by this user (mode 0700)".into(),
            ));
        }
    } else {
        let mut builder = fs::DirBuilder::new();
        builder.recursive(true).mode(0o700).create(state)?;
    }
    Ok(())
}

fn publish_service_listener(socket: &Path) -> Result<UnixListener> {
    // The instance lock is held for staging, publication and cleanup.
    let staging = socket.with_file_name(".sock-new");
    match fs::symlink_metadata(&staging) {
        Ok(metadata)
            if metadata.file_type().is_socket()
                && metadata.uid() == rustix::process::geteuid().as_raw() =>
        {
            fs::remove_file(&staging)?;
        }
        Ok(_) => {
            return Err(Error::Unavailable(
                "Service socket staging path is occupied by another file".into(),
            ));
        }
        Err(error) if error.kind() == io::ErrorKind::NotFound => {}
        Err(error) => return Err(error.into()),
    }

    // Publishing the bound path before chmod lets clients observe the
    // initial permissions and reject a daemon that is still starting.
    let (address, _directory) = crate::client::upgrade::service_socket_address(&staging)?;
    let listener = UnixListener::bind_addr(&address)?;
    let publish = || -> Result<()> {
        fs::set_permissions(&staging, fs::Permissions::from_mode(0o600))?;
        listener.set_nonblocking(true)?;
        crate::client::upgrade::rename_no_replace(&staging, socket)
    };
    if let Err(error) = publish() {
        let _ = fs::remove_file(staging);
        return Err(error);
    }
    Ok(listener)
}

/// The standalone firmware command holds the service's hardware reservation
/// until fwupd finishes, allowing an ordinary user to authorize the update.
pub fn install_firmware(
    state: &Path,
    device_id: &str,
    installed: &str,
    selected: &str,
) -> Result<crate::devices::firmware::updates::InstallResult> {
    private_state_directory(state)?;
    let sysfs = Path::new("/sys");
    let (devices, connections) = crate::devices::discover_with_connections(sysfs);
    let mut matched = devices.iter().filter(|device| device.id == device_id);
    let device = matched
        .next()
        .filter(|_| matched.next().is_none())
        .filter(|device| crate::devices::firmware::updates::supported(device))
        .ok_or_else(|| {
            Error::Unavailable("Select one connected direct Logitech USB device".into())
        })?;
    let lock_path = state.join("service.lock");
    let _lock = match ServiceLock::acquire(&lock_path) {
        Ok(lock) => lock,
        Err(Error::Unavailable(_)) => {
            crate::client::Client::new(state).request(Request::ShutdownIfIdle)?;
            let deadline = Instant::now() + Duration::from_secs(2);
            loop {
                match ServiceLock::acquire(&lock_path) {
                    Ok(lock) => break lock,
                    Err(Error::Unavailable(_)) if Instant::now() < deadline => {
                        std::thread::sleep(Duration::from_millis(20));
                    }
                    Err(error) => return Err(error),
                }
            }
        }
        Err(error) => return Err(error),
    };
    crate::devices::firmware::updates::install(
        sysfs,
        &connections,
        device,
        installed,
        selected,
        None,
        || {
            eprintln!(
                "Lost the response from fwupd. Waiting for the firmware service to exit. Keep the device connected."
            )
        },
    )
}

pub struct Service {
    listener: UnixListener,
    store: Store,
    state_dir: PathBuf,
    application_focus: Option<application_focus::Monitor>,
    application_profiles: Vec<crate::model::Profile>,
    profile_devices: profile_device_settings::Controller,
    profile_connections: BTreeMap<String, ProfileConnection>,
    headset_batteries: BTreeMap<String, HeadsetBattery>,
    headset_preset_names: BTreeMap<String, HeadsetPresetNames>,
    headset_mic: crate::headset_mic::Worker,
    wheel_adjustment: crate::devices::wheel::AdjustmentWorker,
    wheel_read: Option<PendingWheelRead>,
    wheel_inputs: crate::devices::wheel::axes::Inputs,
    device_registry: crate::devices::registry::DeviceRegistry,
    onboard_writes: BTreeMap<String, crate::devices::onboard::WriteObservation>,
    onboard_selections: BTreeMap<String, crate::devices::onboard::SelectionObservation>,
    firmware_check: Option<PendingFirmwareCheck>,
    firmware_install: firmware::InstallController,
    replies: VecDeque<ReplyFrame>,
    pairing: pairing::Controller,
    assignment_observation: Option<crate::devices::assignment_controls::Observation>,
    button_macros: BTreeMap<String, crate::button_macro::ButtonMacro>,
    profile_buttons: profile_buttons::ProfileButtons,
    profile_mappings: profile_mappings::ProfileMappings,
    macro_job: Option<MacroJob>,
    profile_script: crate::profile_script::Controller,
    profile_script_inputs: profile_script_inputs::ProfileScriptInputs,
    script_macro: bool,
    script_queue: VecDeque<crate::model::MacroDefinition>,
    macro_uses_portal: bool,
    keyboard_portal: crate::input::keyboard_portal::KeyboardPortal,
    macro_id: Option<uuid::Uuid>,
    macro_status: Option<String>,
    macro_error: Option<String>,
    macro_output: Arc<Mutex<Option<crate::input::LinuxInputSink>>>,
    voice_job: Option<crate::voice::SessionJob>,
    voice_cleanup: Vec<crate::voice::DirectCleanup>,
    voice_recovery_unreadable: bool,
    legacy_voice_cleanup_error: Option<String>,
    voice_binding: Option<VoiceBinding>,
    voice_follow_notice: Option<&'static str>,
    last_voice_status: crate::voice::VoiceStatus,
    playback_job: Option<crate::playback::PlaybackJob>,
    playback_stereo_cleanup: Option<crate::playback::StereoCleanup>,
    last_playback_status: crate::playback::PlaybackStatus,
    playback_follow_notice: Option<&'static str>,
    audio_helper: PathBuf,
    sysfs: PathBuf,
    previews: crate::camera::preview::PreviewSessions,
    camera_inventory: Box<dyn Fn() -> Vec<crate::devices::Device> + Send>,
    camera_controls: crate::camera::control_helper::ControlHelpers,
    profile_cameras: crate::camera::profile::Controller,
    observe_native_cameras: bool,
    control_inventory: Box<dyn Fn() -> Vec<crate::devices::Device> + Send>,
    shutdown_requested: bool,
    // Release the instance lock after dropping the listener and remaining owners.
    _lock: ServiceLock,
}
impl Service {
    /// Alternate control backends provide fresh inventory and owned children.
    pub fn bind_with_camera_control_backend(
        state: &Path,
        audio_helper: impl Into<PathBuf>,
        inventory: impl Fn() -> Vec<crate::devices::Device> + Send + 'static,
        factory: Arc<dyn crate::camera::control_helper::ControlSourceFactory>,
    ) -> Result<Self> {
        let mut service = Self::bind_with_audio_helper(state, audio_helper)?;
        service.control_inventory = Box::new(inventory);
        service.observe_native_cameras = false;
        service.camera_controls =
            crate::camera::control_helper::ControlHelpers::with_factory(factory)?;
        Ok(service)
    }
    pub fn bind(state: &Path) -> Result<Self> {
        Self::bind_with_audio_helper(state, crate::playback::audio_helper_path()?)
    }
    /// Embedded service callers supply their installed, matching audio helper.
    pub fn bind_with_audio_helper(state: &Path, helper: impl Into<PathBuf>) -> Result<Self> {
        Self::bind_with_helpers(state, helper, Path::new("/proc/self/exe"))
    }
    /// Alternate Rust camera backends supply fresh inventory per Start and
    /// exclusively owned producer children. The desktop uses the native backend.
    pub fn bind_with_camera_backend(
        state: &Path,
        audio_helper: impl Into<PathBuf>,
        inventory: impl Fn() -> Vec<crate::devices::Device> + Send + 'static,
        factory: Arc<dyn crate::camera::preview::PreviewSourceFactory>,
    ) -> Result<Self> {
        let mut service = Self::bind_with_audio_helper(state, audio_helper)?;
        service.camera_inventory = Box::new(inventory);
        service.previews = crate::camera::preview::PreviewSessions::with_factory(factory);
        Ok(service)
    }
    /// Embedders provide the matching app binary for its internal camera helper.
    pub fn bind_with_helpers(
        state: &Path,
        audio_helper: impl Into<PathBuf>,
        camera_helper: impl AsRef<Path>,
    ) -> Result<Self> {
        Self::bind_with_platform(state, audio_helper, camera_helper, Path::new("/sys"))
    }
    /// Alternate platform roots support embedded services without changing IPC
    /// or the desktop's native /sys backend.
    pub fn bind_with_platform(
        state: &Path,
        audio_helper: impl Into<PathBuf>,
        camera_helper: impl AsRef<Path>,
        sysfs: &Path,
    ) -> Result<Self> {
        let sysfs = fs::canonicalize(sysfs)?;
        let camera_sysfs = sysfs.clone();
        let control_sysfs = sysfs.clone();
        private_state_directory(state)?;
        let lock = ServiceLock::acquire(&state.join("service.lock"))?;
        let socket = state.join("service.sock");
        crate::client::upgrade::remove_stale_service_socket(&socket)?;
        let store = Store::open(&state.join("profiles.db"))?;
        let mut profile_mappings = profile_mappings::ProfileMappings::default();
        profile_mappings.load(store.mapping_journal()?);
        let cleanup_error = crate::voice::recover_orphans(state)
            .err()
            .map(|error| error.to_string());
        let playback_cleanup_error = crate::playback::recover_orphans(state)
            .err()
            .map(|error| error.to_string());
        fs::set_permissions(state.join("profiles.db"), fs::Permissions::from_mode(0o600))?;
        let previews = crate::camera::preview::PreviewSessions::new_with_sysfs(
            camera_helper.as_ref(),
            &sysfs,
        )?;
        let camera_controls =
            crate::camera::control_helper::ControlHelpers::new(camera_helper.as_ref())?;
        let listener = publish_service_listener(&socket)?;
        let mut service = Self {
            listener,
            audio_helper: audio_helper.into(),
            sysfs,
            previews,
            camera_inventory: Box::new(move || crate::devices::discover(&camera_sysfs)),
            camera_controls,
            control_inventory: Box::new(move || crate::devices::discover(&control_sysfs)),
            shutdown_requested: false,
            _lock: lock,
            store,
            state_dir: state.into(),
            application_focus: None,
            application_profiles: Vec::new(),
            profile_devices: Default::default(),
            profile_cameras: Default::default(),
            observe_native_cameras: true,
            profile_connections: Default::default(),
            headset_batteries: BTreeMap::new(),
            headset_preset_names: BTreeMap::new(),
            headset_mic: Default::default(),
            wheel_adjustment: Default::default(),
            wheel_read: None,
            wheel_inputs: Default::default(),
            device_registry: Default::default(),
            onboard_writes: BTreeMap::new(),
            onboard_selections: BTreeMap::new(),
            firmware_check: None,
            firmware_install: Default::default(),
            replies: VecDeque::new(),
            pairing: Default::default(),
            assignment_observation: None,
            button_macros: BTreeMap::new(),
            profile_buttons: Default::default(),
            profile_mappings,
            macro_job: None,
            profile_script: Default::default(),
            profile_script_inputs: Default::default(),
            script_macro: false,
            script_queue: VecDeque::new(),
            macro_uses_portal: false,
            keyboard_portal: Default::default(),
            macro_id: None,
            macro_status: None,
            macro_error: None,
            macro_output: Arc::new(Mutex::new(None)),
            voice_job: None,
            voice_cleanup: Vec::new(),
            voice_recovery_unreadable: false,
            legacy_voice_cleanup_error: cleanup_error.clone(),
            voice_binding: None,
            voice_follow_notice: None,
            last_voice_status: crate::voice::VoiceStatus {
                phase: if cleanup_error.is_some() {
                    "Failed"
                } else {
                    "Stopped"
                }
                .into(),
                error: cleanup_error,
                ..Default::default()
            },
            playback_job: None,
            playback_stereo_cleanup: None,
            playback_follow_notice: None,
            last_playback_status: crate::playback::PlaybackStatus {
                phase: if playback_cleanup_error.is_some() {
                    "Failed"
                } else {
                    "Stopped"
                }
                .into(),
                error: playback_cleanup_error,
                ..Default::default()
            },
        };
        service.read_voice_recovery();
        service.verify_voice_recovery();
        Ok(service)
    }
    pub fn run_until(mut self, stop: Arc<AtomicBool>) -> Result<()> {
        if let Err(error) = self.restore_button_diversions(|_| true) {
            self.macro_error = Some(error.to_string());
        }
        self.restore_script_input_routes();
        if let Err(error) = self.refresh_application_focus() {
            eprintln!("Application profiles: {error}");
        }
        let mut next_profile_update = Instant::now();
        let mut next_connection_scan = next_profile_update;
        let mut incoming = VecDeque::new();
        loop {
            self.firmware_install.poll();
            let stopping = stop.load(Ordering::Relaxed)
                || TERMINATE.load(Ordering::Relaxed)
                || self.shutdown_requested;
            let installing = self.firmware_install.active();
            if stopping && !installing {
                break;
            }
            if let Err(error) = self.poll_wheel_read() {
                eprintln!("Wheel settings reply: {error}");
            }
            let now = Instant::now();
            self.wheel_inputs.expire(now);
            if !installing && now >= next_connection_scan {
                next_connection_scan = now + Duration::from_secs(1);
                self.refresh_profile_connections();
            }
            if !installing && now >= next_profile_update {
                next_profile_update = now + PROFILE_DEVICE_INTERVAL;
                if let Err(error) = self.update_application_profiles(now) {
                    eprintln!("Application device settings: {error}");
                }
            }
            if !installing {
                self.poll_profile_script();
            }
            self.poll_button_macro();
            if let Err(error) = self.poll_firmware_check() {
                eprintln!("Firmware check reply: {error}");
            }
            let mut progressed = self.flush_replies();
            let firmware_reader = self
                .firmware_check
                .as_ref()
                .is_some_and(|check| check.reply.is_some());
            if incoming.len()
                + self.replies.len()
                + usize::from(firmware_reader)
                + usize::from(self.wheel_read.is_some())
                < MAX_OPEN_CLIENTS
            {
                match self.listener.accept() {
                    Ok((stream, _)) => {
                        progressed = true;
                        match RequestFrame::new(stream) {
                            Ok(connection) => incoming.push_back(connection),
                            Err(error) => eprintln!("Service request: {error}"),
                        }
                    }
                    Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {}
                    Err(error) => return Err(error.into()),
                }
            }
            // Let complete requests pass clients that are still sending their frames.
            // Keep dispatch serial for device commands and profile writes.
            for _ in 0..incoming.len() {
                let mut connection = incoming.pop_front().expect("pending request");
                let Some(message) = connection.receive() else {
                    incoming.push_back(connection);
                    continue;
                };
                if let Err(error) = self.handle_request(connection.into_stream(), message) {
                    eprintln!("Service request: {error}");
                }
                progressed = true;
                break;
            }
            if !progressed {
                std::thread::sleep(Duration::from_millis(10));
            }
        }
        drop(incoming);
        self.replies.clear();
        self.firmware_check.take();
        self.pairing.stop();
        self.profile_script.replace(None);
        self.stop_script_macro();
        self.stop_profile_script_inputs();
        self.restore_profile_cameras();
        self.restore_profile_devices();
        if let Some(monitor) = self.application_focus.take() {
            monitor.finish();
        }
        Ok(())
    }
    fn restore_button_diversions(
        &self,
        include: impl Fn(&crate::devices::assignment_controls::DiversionRecovery) -> bool,
    ) -> Result<()> {
        self.restore_button_diversions_until(Instant::now() + Duration::from_secs(5), include)
    }

    fn restore_button_diversions_until(
        &self,
        deadline: Instant,
        include: impl Fn(&crate::devices::assignment_controls::DiversionRecovery) -> bool,
    ) -> Result<()> {
        let mut pending = self.store.button_diversions()?;
        pending.retain(|stored| include(&stored.recovery));
        let count = pending.len();
        let mut failure = None;
        for (index, stored) in pending.into_iter().enumerate() {
            let now = Instant::now();
            if now >= deadline {
                failure.get_or_insert(Error::Timeout);
                break;
            }
            // Share the remaining time so a busy interface leaves time for other buttons.
            let remaining = u32::try_from(count - index).unwrap_or(u32::MAX);
            let record_deadline = now + (deadline - now) / remaining;
            if let Err(error) = self.restore_button_diversion(stored, record_deadline) {
                failure.get_or_insert(error);
            }
        }
        failure.map_or(Ok(()), Err)
    }

    fn restore_button_diversion(
        &self,
        stored: StoredButtonDiversion,
        deadline: Instant,
    ) -> Result<()> {
        let StoredButtonDiversion { key, recovery } = stored;
        // A previous boot's inode values cannot establish connection ownership.
        if recovery.boot_id == boot_id()? {
            if !recovery.original_interface_present(&self.sysfs)? {
                self.store.clear_button_diversion(&key)?;
                return Err(Error::Unavailable(
                    "The original button connection is gone. Check the button on the reconnected device before arming it again.".into(),
                ));
            }
            let (_, connections) = crate::devices::discover_with_connections(&self.sysfs);
            recovery.restore(&self.sysfs, &connections, deadline)?;
        }
        self.store.clear_button_diversion(&key)?;
        Ok(())
    }

    fn arm_button_macro(
        &mut self,
        id: uuid::Uuid,
        device_id: &str,
        control_id: u16,
        proof: Option<ButtonMacroProof>,
    ) -> Result<()> {
        self.guard_manual_button_mappings(device_id, [control_id])?;
        self.reap_macro();
        if !self.button_macros.is_empty() || self.macro_job.is_some() {
            return Err(Error::Unavailable(
                "Stop the current macro before arming another".into(),
            ));
        }
        let definition = self.saved_macro(id)?;
        if proof
            .as_ref()
            .is_some_and(|proof| proof.macro_revision != definition.revision)
        {
            return Err(crate::store::StoreError::Conflict.into());
        }
        self.validate_playback_steps(&definition, false)?;
        if crate::macros::needs_uinput(&definition) {
            Self::require_macro_output()?;
        }
        let (physical, connections) = crate::devices::discover_with_connections(&self.sysfs);
        let device = self.device_registry.resolve(&physical, device_id)?;
        let expected = proof
            .map(|proof| {
                self.assignment_observation
                    .take()
                    .ok_or_else(crate::devices::assignment_controls::stale_mapping)?
                    .approved_reporting(&connections, &device, control_id, proof.observation)
            })
            .transpose()?;
        let deadline = Instant::now() + Duration::from_secs(5);
        self.restore_button_diversions_until(deadline, |record| {
            record.target() == (device_id, control_id)
        })?;
        let mut reservation =
            crate::devices::assignment_controls::TemporaryDiversion::prepare_until(
                &self.sysfs,
                &connections,
                &device,
                control_id,
                deadline,
            )?;
        if expected
            .as_ref()
            .is_some_and(|report| !reservation.matches_reporting(report))
        {
            return Err(crate::devices::assignment_controls::stale_mapping());
        }
        let events = crate::button_macro::ButtonMacro::observer(
            &self.sysfs,
            &connections,
            &device,
            deadline,
        )?;
        self.activate_button(&connections, &mut reservation, id, deadline, false)?;
        self.button_macros.insert(
            device.id.clone(),
            crate::button_macro::ButtonMacro::start(
                events,
                self.sysfs.clone(),
                device,
                connections,
                [(control_id, definition)].into(),
            ),
        );
        self.profile_buttons.set_manual(true);
        self.macro_status = Some("Button macro armed".into());
        self.macro_error = None;
        Ok(())
    }

    fn activate_button(
        &mut self,
        connections: &crate::devices::Connections,
        reservation: &mut crate::devices::assignment_controls::TemporaryDiversion,
        id: uuid::Uuid,
        deadline: Instant,
        profile_owned: bool,
    ) -> Result<()> {
        let record = reservation.recovery(boot_id()?, id);
        let mut recorded = None;
        if let Err(error) =
            reservation.activate_before_until(&self.sysfs, connections, deadline, || {
                if profile_owned && !self.can_dispatch_button_press()? {
                    return Err(Error::Unavailable(
                        "The active button profile changed".into(),
                    ));
                }
                recorded = Some(self.store.record_button_diversion(&record)?);
                Ok(())
            })
        {
            if let Some(key) = recorded {
                let restored = if reservation.needs_restore() {
                    self.restore_button_diversion(
                        StoredButtonDiversion {
                            key,
                            recovery: record,
                        },
                        deadline,
                    )
                } else {
                    self.store.clear_button_diversion(&key).map_err(Into::into)
                };
                if let Err(restore_error) = restored {
                    self.macro_error = Some(restore_error.to_string());
                }
            }
            return Err(error);
        }
        Ok(())
    }

    fn require_pairing_slot_idle(&self, receiver: &str, slot: u8) -> Result<()> {
        let prefix = format!("{receiver}:hidpp:{slot}:");
        let matches_slot = |device: &str| device.starts_with(&prefix);
        if self.button_macros.keys().any(|device| matches_slot(device)) {
            return Err(Error::Unavailable(
                "Stop the device’s button macro before removing its pairing".into(),
            ));
        }
        if self
            .store
            .button_diversions()?
            .iter()
            .any(|stored| matches_slot(stored.recovery.target().0))
        {
            return Err(Error::Unavailable(
                "Choose Restore button before removing this pairing".into(),
            ));
        }
        if self.script_input_route_matches(|device| matches_slot(&device.id))? {
            return Err(Error::Unavailable(
                "Stop the profile script input subscription before removing this pairing".into(),
            ));
        }
        if self.profile_mappings.has_pending_device(matches_slot) {
            return Err(Error::Unavailable(
                "Switch profiles or turn off automatic button mappings and let the device restore before removing its pairing".into(),
            ));
        }
        Ok(())
    }

    fn stop_button_macro(&mut self) -> Result<()> {
        let playback = self.stop_macro();
        if self.button_macros.is_empty() {
            self.restore_button_diversions(|_| true)?;
        } else {
            self.stop_button_groups(|_| true)?;
        }
        playback
    }

    fn stop_button_groups(
        &mut self,
        matches: impl Fn(&crate::button_macro::ButtonMacro) -> bool,
    ) -> Result<()> {
        let groups: Vec<_> = self
            .button_macros
            .values()
            .filter(|group| matches(group))
            .map(|group| group.device.id.clone())
            .collect();
        if groups.is_empty() {
            return Ok(());
        }
        let profile_owned = !self.profile_buttons.is_manual();
        for id in &groups {
            self.button_macros[id].request_stop();
        }
        let mut retired = BTreeMap::new();
        let mut failure = None;
        for id in groups {
            let group = self
                .button_macros
                .remove(&id)
                .expect("selected group exists");
            let playing = self
                .macro_job
                .as_ref()
                .is_some_and(|(cancel, _)| group.playback_control(cancel).is_some());
            if playing && let Err(error) = self.stop_macro() {
                failure.get_or_insert(error);
            }
            retired.insert(id, group.bindings.keys().copied().collect::<Vec<_>>());
            if let Err(error) = group.stop() {
                failure.get_or_insert(error);
            }
        }
        if self.button_macros.is_empty() {
            self.profile_buttons.set_manual(false);
        }
        let restored = self.restore_button_diversions(|record| {
            let (device_id, control) = record.target();
            retired
                .get(device_id)
                .is_some_and(|controls| controls.contains(&control))
        });
        if profile_owned && restored.is_err() {
            for (device_id, controls) in retired {
                for control in controls {
                    self.profile_buttons
                        .retry_restore(device_id.clone(), control);
                }
            }
        }
        restored?;
        failure.map_or(Ok(()), Err)
    }

    fn stop_portal_macros(&mut self) -> Result<()> {
        let playback = if self.macro_uses_portal {
            self.stop_macro()
        } else {
            Ok(())
        };
        let groups = self
            .stop_button_groups(|group| group.bindings.values().all(crate::macros::portal_text));
        let removed: BTreeMap<_, _> = self
            .button_macros
            .values_mut()
            .filter_map(|group| {
                let controls = group.remove_bindings(crate::macros::portal_text);
                (!controls.is_empty()).then(|| (group.device.id.clone(), controls))
            })
            .collect();
        let restored = if removed.is_empty() {
            Ok(())
        } else {
            self.restore_button_diversions(|record| {
                let (device, control) = record.target();
                removed
                    .get(device)
                    .is_some_and(|controls| controls.contains(&control))
            })
        };
        if restored.is_err() {
            for (device, controls) in removed {
                for control in controls {
                    self.profile_buttons.retry_restore(device.clone(), control);
                }
            }
        }
        groups.and(restored).and(playback)
    }

    fn poll_button_macro(&mut self) {
        let portal_playback = self.macro_uses_portal
            || self
                .button_macros
                .values()
                .any(|group| group.bindings.values().any(crate::macros::portal_text));
        if portal_playback && self.keyboard_portal.permission().is_none() {
            if let Err(error) = self.stop_portal_macros() {
                self.macro_error = Some(error.to_string());
            }
            self.macro_status = Some("Wayland keyboard permission ended".into());
        }
        if let Some(device_id) = self
            .button_macros
            .values()
            .find(|group| group.is_finished())
            .map(|group| group.device.id.clone())
        {
            if let Err(error) = self.stop_button_groups(|group| group.device.id == device_id) {
                self.macro_error = Some(error.to_string());
            }
            self.macro_status = Some("Button macro stopped".into());
            return;
        }
        let next = self.button_macros.values_mut().find_map(|group| {
            match group.next_verified_press(&self.sysfs) {
                Ok(Some(press)) => Some(Ok((group.device.id.clone(), press))),
                Ok(None) => None,
                Err(error) => Some(Err((group.device.id.clone(), error))),
            }
        });
        if let Some(next) = next {
            let (id, press) = match next {
                Ok(ready) => ready,
                Err((id, error)) => {
                    let result = self.stop_button_groups(|group| group.device.id == id);
                    self.macro_error = Some(result.err().unwrap_or(error).to_string());
                    self.macro_status = Some("Button macro stopped".into());
                    return;
                }
            };
            match self.can_dispatch_button_press() {
                Ok(true) => {}
                Ok(false) => return,
                Err(error) => {
                    self.macro_error = Some(error.to_string());
                    return;
                }
            }
            let session = &self.button_macros[&id];
            let definition = session.bindings[&press.control_id].clone();
            let owns_playback = self.macro_job.as_ref().is_some_and(|(cancel, _)| {
                session.playback_control(cancel) == Some(press.control_id)
            });
            self.reap_macro();
            if self
                .macro_job
                .as_ref()
                .is_some_and(|(previous, _)| previous.load(Ordering::Relaxed))
            {
                let _ = self.stop_macro();
            }
            if self.macro_job.is_some() {
                if owns_playback && definition.mode == crate::model::RepeatMode::Toggle {
                    let _ = self.stop_macro();
                }
            } else {
                match self.start_macro(definition, press.cancel.clone()) {
                    Ok(()) => self.button_macros[&id].track(press),
                    Err(error) => self.macro_error = Some(error.to_string()),
                }
            }
        }
    }

    fn saved_macro(&self, id: uuid::Uuid) -> Result<crate::model::MacroDefinition> {
        Ok(self.store.macro_by_id(id)?)
    }

    fn validate_playback_steps(
        &mut self,
        definition: &crate::model::MacroDefinition,
        manual: bool,
    ) -> Result<()> {
        let access = self.keyboard_portal.status();
        let limit = if manual {
            crate::macros::manual_playback_limit(definition, &access)
        } else {
            crate::macros::playback_limit(definition, &access)
        };
        if let Some(reason) = limit {
            return Err(Error::Unavailable(reason.into()));
        }
        if crate::macros::portal_text(definition) {
            crate::input::keyboard_portal::validate_text(definition)?;
        }
        Ok(())
    }

    fn require_macro_output() -> Result<()> {
        OpenOptions::new()
            .write(true)
            .open("/dev/uinput")
            .map_err(|error| Error::Unavailable(format!("Cannot open /dev/uinput: {error}")))?;
        Ok(())
    }

    fn start_macro(
        &mut self,
        definition: crate::model::MacroDefinition,
        cancel: Arc<AtomicBool>,
    ) -> Result<()> {
        let id = definition.id;
        let flag = cancel.clone();
        let output = self.macro_output.clone();
        let uses_portal = crate::macros::portal_text(&definition);
        let portal =
            if uses_portal {
                Some(self.keyboard_portal.permission().ok_or_else(|| {
                    Error::Unavailable("Wayland keyboard permission ended".into())
                })?)
            } else {
                None
            };
        let job = std::thread::spawn(move || {
            if crate::macros::delay_only(&definition) {
                return crate::macros::execute(&definition, &mut crate::macros::DelayOnly, &flag);
            }
            if let Some(session) = portal.as_ref()
                && !crate::macros::needs_uinput(&definition)
            {
                let mut playback = crate::input::keyboard_portal::Playback {
                    session,
                    keys: None,
                    cancel: &flag,
                };
                return crate::macros::execute(&definition, &mut playback, &flag);
            }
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
            let mut playback_started = false;
            let result = (|| {
                if let Some(session) = portal.as_ref() {
                    let mut playback = crate::input::keyboard_portal::Playback {
                        session,
                        keys: Some(&mut sink),
                        cancel: &flag,
                    };
                    playback_started = true;
                    return crate::macros::execute(&definition, &mut playback, &flag);
                }
                let output_node = crate::macros::has_text(&definition)
                    .then(|| sink.event_node())
                    .transpose()?;
                let mut read_keymap = || {
                    let node = output_node
                        .as_deref()
                        .ok_or_else(|| Error::Protocol("Missing X11 output identity".into()))?;
                    crate::input::keyboard::session_layout(node, &flag)
                };
                let keymap = if output_node.is_some() {
                    let layout = read_keymap();
                    if flag.load(Ordering::Relaxed) {
                        return Ok(crate::macros::ExecutionReport {
                            cancelled: true,
                            ..Default::default()
                        });
                    }
                    crate::macros::validate_text_steps(&definition, &layout?)?;
                    Some(&mut read_keymap as &mut dyn FnMut() -> Result<_>)
                } else {
                    None
                };
                playback_started = true;
                crate::macros::execute_with_keymap(&definition, &mut sink, &flag, keymap)
            })();
            // A preflight refusal has sent no keys and can safely keep the virtual keyboard.
            if !playback_started || result.is_ok() {
                *output
                    .lock()
                    .map_err(|_| Error::Protocol("Macro output lock failed".into()))? = Some(sink);
            }
            result
        });
        self.macro_job = Some((cancel, job));
        self.script_macro = false;
        self.macro_uses_portal = uses_portal;
        self.macro_id = Some(id);
        self.macro_status = Some("Macro starting / running".into());
        self.macro_error = None;
        Ok(())
    }

    fn finish_macro(
        &mut self,
        job: std::thread::JoinHandle<Result<crate::macros::ExecutionReport>>,
    ) -> Result<()> {
        self.macro_id = None;
        self.macro_uses_portal = false;
        let script_owned = std::mem::take(&mut self.script_macro);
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
                if script_owned {
                    self.script_queue.clear();
                    self.profile_script.command_error(error.to_string());
                }
                self.macro_status = Some("Macro failed".into());
                self.macro_error = Some(error.to_string());
                Err(error)
            }
        }
    }
    fn stop_macro(&mut self) -> Result<()> {
        self.script_queue.clear();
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
    fn reconcile_profile_script(&mut self, active: Option<uuid::Uuid>) -> bool {
        let desired = self
            .application_profiles
            .iter()
            .find(|profile| Some(profile.id) == active)
            .and_then(|profile| {
                profile
                    .script
                    .as_ref()
                    .filter(|script| script.enabled)
                    .map(|script| (profile.id, script.clone()))
            });
        let desired = desired.as_ref().map(|(id, script)| (*id, script.as_ref()));
        if !self.profile_script.matches(desired) {
            self.stop_script_macro();
            self.profile_script.replace(desired);
            self.stop_profile_script_inputs();
            return true;
        }
        false
    }

    fn script_profile(&self) -> Result<Option<uuid::Uuid>> {
        let persistent = self.store.persistent_profile()?;
        Ok(persistent
            .or(self.foreground_application(persistent))
            .or(self.store.selected_profile()?))
    }

    fn stop_script_macro(&mut self) {
        self.script_queue.clear();
        if self.script_macro
            && let Err(error) = self.stop_macro()
        {
            self.profile_script.command_error(error.to_string());
        }
    }

    fn start_script_macro(&mut self, definition: crate::model::MacroDefinition) -> Result<()> {
        self.validate_playback_steps(&definition, true)?;
        self.start_macro(definition, Arc::new(AtomicBool::new(false)))?;
        self.script_macro = true;
        Ok(())
    }

    fn play_named_script_macro(&mut self, name: &str) -> Result<()> {
        let definition = self
            .store
            .unique_macro_by_name(name)?
            .ok_or_else(|| Error::Unavailable(format!("No unique saved macro named {name:?}")))?;
        if self.macro_job.is_some() {
            // A repeat of the same script-owned macro can queue. Other playback
            // belongs to its original owner and is never interrupted by a script.
            if self.script_macro && self.macro_id == Some(definition.id) {
                if self.script_queue.len() >= 8 {
                    return Err(Error::Unavailable(
                        "Profile script macro queue is full".into(),
                    ));
                }
                self.script_queue.push_back(definition);
            }
            return Ok(());
        }
        if !self.button_macros.is_empty() {
            return Err(Error::Unavailable(
                "Stop armed button macros before playing a script macro".into(),
            ));
        }
        self.start_script_macro(definition)
    }

    fn script_profile_still_current(&mut self) -> bool {
        match self.script_profile() {
            Ok(active) => !self.reconcile_profile_script(active),
            Err(error) => {
                self.profile_script.replace(None);
                self.stop_script_macro();
                self.stop_profile_script_inputs();
                self.profile_script.command_error(error.to_string());
                false
            }
        }
    }

    fn poll_profile_script(&mut self) {
        if self.profile_script.starting_due() && !self.script_profile_still_current() {
            return;
        }
        let commands = self.profile_script.poll();
        if !self.profile_script.active() {
            self.poll_profile_script_inputs();
            self.stop_script_macro();
            return;
        }
        if (!commands.is_empty()
            || !self.script_queue.is_empty()
            || self.script_input_starting_due())
            && !self.script_profile_still_current()
        {
            return;
        }
        self.dispatch_script_commands(commands);
        self.poll_profile_script_inputs();
        if self.profile_script.pending_events() && self.script_profile_still_current() {
            self.profile_script.dispatch_event();
        }
    }

    fn dispatch_script_commands(&mut self, commands: Vec<crate::profile_script::ScriptOutput>) {
        // Reap and replay once for this batch so a PlayMacro preceding AbortMacro
        // cannot start an older queued repeat or reorder a newly queued one.
        if self.script_macro || !commands.is_empty() || !self.script_queue.is_empty() {
            self.reap_macro();
        }
        if commands.contains(&crate::profile_script::ScriptOutput::AbortMacro) {
            self.script_queue.clear();
        } else {
            self.play_next_script_macro();
        }
        for command in commands {
            match command {
                crate::profile_script::ScriptOutput::PlayMacro(name) => {
                    if let Err(error) = self.play_named_script_macro(&name) {
                        self.profile_script.command_error(error.to_string());
                    }
                }
                crate::profile_script::ScriptOutput::AbortMacro => self.stop_script_macro(),
                crate::profile_script::ScriptOutput::SetKeyboardBank(bank) => {
                    self.queue_script_keyboard_bank(bank)
                }
                _ => {}
            }
        }
    }

    fn play_next_script_macro(&mut self) {
        if self.macro_job.is_none()
            && self.button_macros.is_empty()
            && let Some(definition) = self.script_queue.pop_front()
        {
            let result = if self
                .saved_macro(definition.id)
                .is_ok_and(|saved| saved.revision == definition.revision)
            {
                self.start_script_macro(definition)
            } else {
                Err(Error::Unavailable(
                    "The queued script macro changed before playback".into(),
                ))
            };
            if let Err(error) = result {
                self.script_queue.clear();
                self.profile_script.command_error(error.to_string());
            }
        }
    }

    fn collect_voice_job(&mut self) {
        self.voice_binding = None;
        self.voice_follow_notice = None;
        if let Some(job) = self.voice_job.take() {
            (self.last_voice_status, self.voice_cleanup) = job.stop();
        }
    }
    fn voice_cleanup_pending(&self) -> bool {
        self.direct_voice_cleanup_pending() || self.legacy_voice_cleanup_error.is_some()
    }
    fn direct_voice_cleanup_pending(&self) -> bool {
        !self.voice_cleanup.is_empty() || self.voice_recovery_unreadable
    }
    fn read_voice_recovery(&mut self) {
        let (records, errors) =
            crate::voice::direct_journal::load(&self.state_dir, &self.audio_helper)
                .unwrap_or_else(|error| (Vec::new(), vec![error.to_string()]));
        let was_unreadable = self.voice_recovery_unreadable;
        self.voice_recovery_unreadable = !errors.is_empty();
        for record in records {
            if !self
                .voice_cleanup
                .iter()
                .any(|entry| entry.graph == record.graph)
            {
                self.voice_cleanup.push(record);
            }
        }
        if self.direct_voice_cleanup_pending() {
            if self.voice_recovery_unreadable {
                self.last_voice_status.error = Some(format!(
                    "Could not read microphone cleanup records: {}",
                    errors.join("; ")
                ));
            } else if was_unreadable
                || self.last_voice_status.error.is_none()
                || (!self.last_voice_status.in_place && self.legacy_voice_cleanup_error.is_some())
            {
                self.last_voice_status.error =
                    Some("Microphone cleanup is still unverified.".into());
            }
            self.last_voice_status.in_place = true;
            self.last_voice_status.phase = "Failed".into();
        }
    }
    fn verify_voice_recovery(&mut self) {
        let deadline = Instant::now() + Duration::from_secs(2);
        self.voice_cleanup.retain(|graph| {
            let check = (Instant::now() + Duration::from_millis(900)).min(deadline);
            graph.verify(check).is_err()
        });
        if !self.direct_voice_cleanup_pending() && self.last_voice_status.in_place {
            self.update_legacy_voice_status();
        }
    }
    fn update_legacy_voice_status(&mut self) {
        self.last_voice_status
            .error
            .clone_from(&self.legacy_voice_cleanup_error);
        self.last_voice_status.phase = if self.legacy_voice_cleanup_error.is_some() {
            self.last_voice_status.in_place = false;
            "Failed"
        } else {
            "Stopped"
        }
        .into();
    }
    fn stop_voice(&mut self) {
        self.collect_voice_job();
        let had_pending_cleanup = self.direct_voice_cleanup_pending();
        self.read_voice_recovery();
        if had_pending_cleanup || self.direct_voice_cleanup_pending() {
            self.verify_voice_recovery();
        }
        let check_legacy_cleanup = self.legacy_voice_cleanup_error.is_some()
            || (!self.last_voice_status.in_place && self.last_voice_status.error.is_some());
        if check_legacy_cleanup {
            self.legacy_voice_cleanup_error = crate::voice::recover_orphans(&self.state_dir)
                .err()
                .map(|error| error.to_string());
        }
        if !self.direct_voice_cleanup_pending()
            && (check_legacy_cleanup || self.last_voice_status.in_place)
        {
            self.update_legacy_voice_status();
        }
    }
    fn collect_finished_voice(&mut self) {
        if self.voice_job.as_ref().is_some_and(|job| job.is_finished()) {
            self.collect_voice_job();
            self.read_voice_recovery();
        }
    }
    fn voice_status(&mut self) -> crate::voice::VoiceStatus {
        self.collect_finished_voice();
        self.voice_job
            .as_ref()
            .map(|job| job.status())
            .unwrap_or_else(|| self.last_voice_status.clone())
    }
    fn describe_voice_settings(
        &self,
        voice: &mut crate::voice::VoiceStatus,
        profile: Option<&crate::model::Profile>,
    ) {
        if voice.running()
            && let (Some(job), Some(binding)) = (&self.voice_job, &self.voice_binding)
        {
            let update_pending = profile.is_some_and(|profile| {
                let already_following = voice.followed_profile.as_ref().is_some_and(|active| {
                    active.id == profile.id && active.revision == profile.revision
                });
                !already_following
                    && profile
                        .devices
                        .get(&binding.device_id)
                        .is_some_and(|settings| &settings.voice != job.baseline_config())
            });
            voice.settings = Some(crate::voice::VoiceSettingsStatus {
                profile_id: binding.profile.id,
                device_id: binding.device_id.clone(),
                revision: binding.profile.revision,
                update_pending,
                automatic_source_serial: binding.automatic_source_serial,
                selected_source_serial: binding.selected_source_serial,
            });
        }
    }

    fn microphone_status(&mut self) -> Result<crate::voice::VoiceStatus> {
        let mut voice = self.voice_status();
        if voice.running()
            && let Some(binding) = &self.voice_binding
        {
            let profile = match self.store.profile(binding.profile.id) {
                Ok(profile) => Some(profile),
                Err(crate::store::StoreError::NotFound) => None,
                Err(error) => return Err(error.into()),
            };
            self.describe_voice_settings(&mut voice, profile.as_ref());
        }
        Ok(voice)
    }
    fn stop_playback(&mut self) {
        self.playback_follow_notice = None;
        if let Some(mut job) = self.playback_job.take() {
            self.last_playback_status = job.stop();
            self.playback_stereo_cleanup = job.take_stereo_cleanup();
        } else if self.last_playback_status.phase == "Failed" {
            let cleanup = (|| {
                if let Some(stereo) = &self.playback_stereo_cleanup {
                    stereo.verify(
                        std::time::Instant::now() + std::time::Duration::from_millis(850),
                        &AtomicBool::new(false),
                    )?;
                    self.playback_stereo_cleanup = None;
                }
                crate::playback::recover_orphans(&self.state_dir)
            })();
            match cleanup {
                Ok(()) => {
                    self.last_playback_status.error = None;
                    self.last_playback_status.phase = "Stopped".into();
                    self.last_playback_status.peak = 0.;
                }
                Err(error) => self.last_playback_status.error = Some(error.to_string()),
            }
        } else if self.last_playback_status.phase == "Stopped" {
            self.last_playback_status.error = None;
        }
    }
    fn require_stereo_cleanup_for_shutdown(&self) -> Result<()> {
        if self.playback_stereo_cleanup.is_some() {
            return Err(Error::Unavailable(
                "Playback EQ cleanup is still unverified. Keep the service open and retry Stop EQ."
                    .into(),
            ));
        }
        Ok(())
    }

    fn playback_status(&mut self) -> crate::playback::PlaybackStatus {
        if self
            .playback_job
            .as_ref()
            .is_some_and(|job| job.is_finished())
        {
            self.stop_playback();
        }
        self.playback_job
            .as_ref()
            .map(|job| job.status())
            .unwrap_or_else(|| self.last_playback_status.clone())
    }
    fn microphone_settings(
        store: &crate::store::Store,
        profile_id: uuid::Uuid,
        device_id: &str,
        expected_revision: u64,
    ) -> Result<crate::dsp::VoiceConfig> {
        let profile = store.profile(profile_id)?;
        if profile.revision != expected_revision {
            return Err(crate::store::StoreError::Conflict.into());
        }
        let settings = profile.devices.get(device_id).ok_or_else(|| {
            Error::Unavailable("Save microphone settings in this profile first".into())
        })?;
        Ok(settings.voice.clone())
    }

    fn playback_settings(
        &self,
        profile_id: uuid::Uuid,
        device_id: &str,
        expected_revision: u64,
    ) -> Result<(
        crate::playback::PlaybackConfig,
        crate::playback::PlaybackOwner,
    )> {
        let profile = self.store.profile(profile_id)?;
        if profile.revision != expected_revision {
            return Err(crate::store::StoreError::Conflict.into());
        }
        let config = profile
            .devices
            .get(device_id)
            .map(|settings| crate::playback::PlaybackConfig {
                gains: settings.eq,
                layout: settings.playback_layout,
                levels: settings.surround_levels,
                room: settings.surround_room,
                stereo_presentation: settings.stereo_presentation,
                ..Default::default()
            })
            .unwrap_or_default();
        Ok((
            config,
            crate::playback::PlaybackOwner {
                profile_id,
                device_id: device_id.into(),
                revision: profile.revision,
            },
        ))
    }
    fn refresh_application_focus(&mut self) -> Result<()> {
        use crate::application_link::ApplicationLink;

        let profiles = self.store.profiles()?;
        let cache_profiles = self.profile_devices.has_work()
            || self.profile_cameras.has_work()
            || self.profile_buttons.has_work()
            || self.profile_mappings.has_work()
            || profiles.iter().any(|profile| {
                profile.apply_on_activation
                    || profile.follow_playback_eq
                    || profile.follow_microphone
                    || profile.follow_camera
                    || profile.follow_wheel_range
                    || profile.follow_button_macros
                    || profile.follow_button_mappings
                    || profile.script.as_ref().is_some_and(|script| script.enabled)
            });
        let mut links = profiles
            .iter()
            .filter_map(|profile| {
                profile
                    .application
                    .as_deref()
                    .and_then(ApplicationLink::parse)
            })
            .peekable();
        if links.peek().is_none() {
            if let Some(monitor) = self.application_focus.take() {
                monitor.finish();
            }
        } else {
            let read_steam_ids = links.any(|link| matches!(link, ApplicationLink::Steam(_)));
            if let Some(monitor) = &self.application_focus {
                monitor.set_read_steam_ids(read_steam_ids);
            } else {
                self.application_focus = application_focus::Monitor::start(read_steam_ids);
            }
        }
        self.application_profiles = if cache_profiles { profiles } else { Vec::new() };
        Ok(())
    }

    fn update_application_profiles(&mut self, now: Instant) -> Result<()> {
        let profiles = &self.application_profiles;
        if profiles.is_empty()
            && !self.profile_devices.has_work()
            && !self.profile_buttons.has_work()
            && !self.profile_mappings.has_work()
        {
            self.reconcile_profile_script(None);
            self.reconcile_profile_playback(None, now);
            self.reconcile_profile_microphone(None, now);
            self.reconcile_profile_cameras(None, now);
            return Ok(());
        }
        let persistent = self.store.persistent_profile()?;
        let foreground = self.foreground_application(persistent);
        self.reconcile_profile_script(persistent.or(foreground).or(self.store.selected_profile()?));
        self.reconcile_profile_devices(now, foreground, Self::apply_profile_control)?;
        self.reconcile_profile_playback(foreground, now);
        self.reconcile_profile_microphone(foreground, now);
        self.reconcile_profile_cameras(foreground, now);
        self.reconcile_profile_mappings(persistent, foreground, now)?;
        if let Err(error) = self.reconcile_profile_buttons(persistent, foreground, now) {
            self.macro_error = Some(error.to_string());
        }
        if !self.profile_devices.has_work()
            && !self.profile_cameras.has_work()
            && !self.profile_buttons.has_work()
            && !self.profile_mappings.has_work()
            && !self.application_profiles.iter().any(|profile| {
                profile.apply_on_activation
                    || profile.follow_playback_eq
                    || profile.follow_microphone
                    || profile.follow_camera
                    || profile.follow_wheel_range
                    || profile.follow_button_macros
                    || profile.follow_button_mappings
                    || profile.script.as_ref().is_some_and(|script| script.enabled)
            })
        {
            self.application_profiles.clear();
        }
        Ok(())
    }

    fn foreground_application(&self, persistent: Option<uuid::Uuid>) -> Option<uuid::Uuid> {
        if persistent.is_some() {
            return None;
        }
        let (detection, id) = self
            .application_focus
            .as_ref()?
            .resolve(&self.application_profiles);
        (detection == ApplicationDetection::Ready)
            .then_some(id)
            .flatten()
    }

    fn reconcile_profile_cameras(&mut self, foreground: Option<uuid::Uuid>, now: Instant) {
        let profile =
            foreground.and_then(|id| self.application_profiles.iter().find(|p| p.id == id));
        self.profile_cameras.update(profile, now);
        self.profile_cameras.tick(&mut self.camera_controls, now);
    }

    fn restore_profile_cameras(&mut self) {
        let start = Instant::now();
        self.profile_cameras.stop(start);
        while self.profile_cameras.has_work() && start.elapsed() < Duration::from_secs(4) {
            self.profile_cameras
                .tick(&mut self.camera_controls, Instant::now());
            if self.profile_cameras.has_work() {
                std::thread::sleep(Duration::from_millis(10));
            }
        }
    }

    fn camera_profile_idle(&self, device: &str) -> Result<()> {
        if self.profile_cameras.busy(device) {
            Err(Error::Unavailable("The linked camera profile is releasing its settings. Wait for the controls to refresh.".into()))
        } else {
            Ok(())
        }
    }

    fn reconcile_profile_playback(&mut self, foreground: Option<uuid::Uuid>, now: Instant) {
        self.playback_follow_notice = None;
        let Some(job) = &mut self.playback_job else {
            return;
        };
        let status = job.status();
        let mut desired = None;
        // Reconcile desired profiles during recovery so obsolete queued updates
        // are cancelled. The job submits new updates only while Running.
        if matches!(status.phase.as_str(), "Running" | "Recovering")
            && let Some(base) = &status.owner
            && let Some(profile) = self.application_profiles.iter().find(|profile| {
                Some(profile.id) == foreground
                    && profile.follow_playback_eq
                    && (profile.id != base.profile_id || profile.revision != base.revision)
            })
        {
            match profile.devices.get(&base.device_id) {
                Some(settings) if settings.playback_layout == status.layout => {
                    desired = Some(crate::playback::FollowProfile {
                        owner: crate::playback::PlaybackOwner {
                            profile_id: profile.id,
                            device_id: base.device_id.clone(),
                            revision: profile.revision,
                        },
                        mix: crate::playback::PlaybackMix {
                            gains: settings.eq,
                            levels: settings.surround_levels,
                            room: settings.surround_room,
                            stereo_presentation: settings.stereo_presentation,
                        },
                    });
                }
                Some(_) => {
                    self.playback_follow_notice = Some(
                        "The linked profile uses a different playback format. Keep the current format or stop and restart playback with the linked profile.",
                    )
                }
                None => {
                    self.playback_follow_notice =
                        Some("The linked profile has no saved playback settings for this output.")
                }
            }
        }
        job.follow_profile(desired, now);
    }

    fn reconcile_profile_microphone(&mut self, foreground: Option<uuid::Uuid>, now: Instant) {
        self.voice_follow_notice = None;
        let (Some(job), Some(base)) = (&mut self.voice_job, &self.voice_binding) else {
            return;
        };
        let mut desired = None;
        if let Some(profile) = self.application_profiles.iter().find(|profile| {
            Some(profile.id) == foreground
                && profile.follow_microphone
                && (profile.id != base.profile.id || profile.revision != base.profile.revision)
        }) {
            if let Some(settings) = profile.devices.get(&base.device_id) {
                desired = Some(crate::voice::FollowVoice {
                    profile: crate::voice::VoiceProfile {
                        id: profile.id,
                        revision: profile.revision,
                    },
                    config: settings.voice.clone(),
                });
            } else {
                self.voice_follow_notice =
                    Some("The linked profile has no saved processing for this microphone.");
            }
        }
        job.follow_profile(desired, now);
    }

    fn reconcile_profile_devices(
        &mut self,
        now: Instant,
        foreground: Option<uuid::Uuid>,
        apply: impl FnOnce(
            &mut Self,
            &profile_device_settings::Action,
            Instant,
        ) -> profile_device_settings::Outcome,
    ) -> Result<()> {
        let fallback_id = self.store.selected_profile()?;
        let profiles = &self.application_profiles;
        let fallback = profiles
            .iter()
            .find(|profile| Some(profile.id) == fallback_id);
        let foreground = profiles
            .iter()
            .find(|profile| Some(profile.id) == foreground);
        self.profile_devices.update(foreground, fallback, now);
        if let Some(action) = self
            .profile_devices
            .next_available(now, !self.wheel_adjustment.active())
        {
            let result = apply(self, &action, now + PROFILE_DEVICE_BUDGET);
            self.profile_devices.record(action, result, Instant::now());
        }
        Ok(())
    }

    fn apply_profile_control(
        &mut self,
        action: &profile_device_settings::Action,
        deadline: Instant,
    ) -> profile_device_settings::Outcome {
        use profile_device_settings::{LiveValue, Outcome, Value};
        let id = &action.key.device_id;
        let (devices, connections) = crate::devices::discover_with_connections(&self.sysfs);
        if let (Value::WheelRange(degrees), Value::WheelRange(fallback)) =
            (&action.value, &action.restore)
        {
            use crate::devices::wheel::{self, Adjustment};
            if self.wheel_adjustment.active() {
                return Outcome::Unavailable("Steering range: previous adjustment pending".into());
            }
            let change = match wheel::plan_saved_range(
                &self.sysfs,
                &devices,
                &connections,
                id,
                *degrees,
                Some(*fallback),
            ) {
                Ok(change) => change,
                Err(error) => return Outcome::Unavailable(format!("Steering range: {error}")),
            };
            if !self.track_profile_connection(id, ProfileConnection::WheelRange(change.connection))
            {
                return Outcome::ConnectionChanged;
            }
            let before = change.expected_degrees;
            let before = LiveValue::WheelRange(before);
            let requested = LiveValue::WheelRange(change.degrees);
            if !action.permits_write(before, requested) {
                return Outcome::Relinquished;
            }
            return match self.wheel_adjustment.request_until(
                self.sysfs.clone(),
                id.clone(),
                Adjustment::Range(change),
                deadline,
            ) {
                (Ok(_), _) => Outcome::Verified(requested),
                (Err(error), true) => Outcome::WriteUncertain {
                    before,
                    requested,
                    before_owned: false,
                    error: format!("Steering range: {error}"),
                },
                (Err(error), false) => Outcome::Unavailable(format!("Steering range: {error}")),
            };
        }
        let unavailable =
            |error| Outcome::Unavailable(format!("{}: {error}", action.value.label()));
        let device = match self.device_registry.resolve_profile_endpoint(&devices, id) {
            Ok(device) => device,
            Err(error) => return unavailable(error),
        };
        if device.hidpp.is_none()
            || matches!(
                device.kind.as_str(),
                "CAMERA" | "HEADSET" | "STEERING_WHEEL"
            )
        {
            return unavailable(Error::Unavailable(
                "HID++ profile controls are unavailable".into(),
            ));
        }
        let Some(connection) = connections.observed_hid(&device) else {
            return unavailable(Error::Unavailable(
                "Device connection could not be verified".into(),
            ));
        };
        let client = (|| {
            let mut client = crate::devices::registry::open_current_verified(
                &self.sysfs,
                &connections,
                &device,
                deadline,
            )?;
            if matches!(action.value, Value::Illumination(_)) && device.kind == "ILLUMINATION_LIGHT"
            {
                return Ok(client);
            }
            let observed_kind = client.device_kind()?;
            let kind = observed_kind.as_deref().unwrap_or(&device.kind);
            if matches!(action.value, Value::Illumination(_))
                || !matches!(kind, "MOUSE" | "KEYBOARD")
                || (matches!(&action.value, Value::Dpi(_)) && kind != "MOUSE")
            {
                return Err(Error::Unavailable(
                    "Control is unavailable for this HID++ device".into(),
                ));
            }
            if client.onboard_mode()? == Some(1) {
                return Err(Error::Unavailable("Device uses onboard mode".into()));
            }
            Ok(client)
        })();
        let mut client = match client {
            Ok(client) => client,
            Err(error) => return unavailable(error),
        };
        if !self.track_profile_connection(id, ProfileConnection::Hid(connection.clone())) {
            return Outcome::ConnectionChanged;
        }
        let address = device.hidpp.as_ref().unwrap();
        Self::apply_profile_hidpp(&mut client, action, |client| {
            if !connections.owns_hid(&self.sysfs, &device) {
                return Ok(false);
            }
            if address.parent_id.is_none() {
                return Ok(true);
            }
            let actual = client.identity()?.ok_or_else(|| {
                Error::Unavailable("Receiver could not verify the paired device".into())
            })?;
            Ok(address.identity.as_deref() == Some(actual.as_str())
                && connections.owns_hid(&self.sysfs, &device))
        })
    }

    fn apply_profile_hidpp<T: crate::devices::transport::Transport>(
        client: &mut crate::devices::hidpp::Hidpp<T>,
        action: &profile_device_settings::Action,
        mut check_connection: impl FnMut(&mut crate::devices::hidpp::Hidpp<T>) -> Result<bool>,
    ) -> profile_device_settings::Outcome {
        use profile_device_settings::{LiveValue, Outcome, Value};

        if let (Value::Illumination(target), Value::Illumination(fallback)) =
            (&action.value, &action.restore)
        {
            let mut connection_changed = false;
            let mut verify = |client: &mut crate::devices::hidpp::Hidpp<T>| {
                if !check_connection(client)? {
                    connection_changed = true;
                    return Err(Error::Unavailable("HID++ light connection changed".into()));
                }
                Ok(())
            };
            let mut attempted = None;
            let target = *target;
            let result = client
                .set_illumination_guarded(
                    target,
                    Some(*fallback),
                    &mut crate::devices::ApplyReport::default(),
                    &mut verify,
                    |current| {
                        action.permits_write(
                            LiveValue::Illumination(current),
                            LiveValue::Illumination(target),
                        )
                    },
                    |before, requested| {
                        let before_owned = attempted.is_some();
                        attempted = Some((
                            LiveValue::Illumination(before),
                            LiveValue::Illumination(requested),
                            before_owned,
                        ));
                    },
                )
                .and_then(|written| {
                    if written {
                        verify(client)?;
                        if client
                            .illumination()?
                            .is_none_or(|state| state.current != target)
                        {
                            return Err(Error::Unavailable(
                                "Final illumination readback differs".into(),
                            ));
                        }
                        verify(client)?;
                    }
                    Ok(written)
                });
            if connection_changed {
                return Outcome::ConnectionChanged;
            }
            return match (result, attempted) {
                (Ok(true), Some(_)) => Outcome::Verified(LiveValue::Illumination(target)),
                (Ok(true), None) => Outcome::Applied,
                (Ok(false), _) => Outcome::Relinquished,
                (Err(error), Some((before, requested, before_owned))) => Outcome::WriteUncertain {
                    before,
                    requested,
                    before_owned,
                    error: format!("White illumination: {error}"),
                },
                (Err(error), None) => Outcome::Unavailable(format!("White illumination: {error}")),
            };
        }

        let mut connection_changed = false;
        let mut write_started = false;
        let mut verify = |client: &mut crate::devices::hidpp::Hidpp<T>| {
            if !check_connection(client)? {
                connection_changed = true;
                return Err(Error::Unavailable("HID++ device connection changed".into()));
            }
            write_started = true;
            Ok(())
        };

        let mut attempted = None;
        let mut permit = |client: &mut crate::devices::hidpp::Hidpp<T>, before, requested| {
            verify(client)?;
            attempted = Some((before, requested));
            Ok(true)
        };
        let result = match &action.value {
            Value::Dpi(dpi) => {
                let values = |info: &crate::devices::hidpp_controls::DpiState| {
                    (
                        LiveValue::Dpi {
                            x: info.current,
                            y: info.y_current,
                        },
                        LiveValue::Dpi {
                            x: *dpi,
                            y: info.y_current.map(|_| *dpi),
                        },
                    )
                };
                client.set_dpi_for_owned_value(
                    *dpi,
                    |info| {
                        let (before, requested) = values(info);
                        action.permits_write(before, requested)
                    },
                    |client, info| {
                        let (before, requested) = values(info);
                        permit(client, before, requested)
                    },
                )
            }
            Value::ReportRate(rate) => {
                let requested = LiveValue::ReportRate(*rate);
                client.set_report_rate_for_owned_value(
                    *rate,
                    |info| action.permits_write(LiveValue::ReportRate(info.current), requested),
                    |client, info| permit(client, LiveValue::ReportRate(info.current), requested),
                )
            }
            Value::Lighting(lighting, zones) => client
                .set_lighting_guarded(lighting, zones, &mut verify)
                .map(|_| true),
            Value::Illumination(_) => unreachable!("illumination uses its own guarded transaction"),
            Value::WheelRange(_) => unreachable!("wheel adjustments use the wheel driver"),
        };
        let result = result.and_then(|written| {
            if written {
                verify(client)?;
            }
            Ok(written)
        });
        if connection_changed {
            return Outcome::ConnectionChanged;
        }
        let label = action.value.label();
        match (result, attempted) {
            (Ok(true), Some((_, requested))) => Outcome::Verified(requested),
            (Ok(false), _) => Outcome::Relinquished,
            (Ok(true), None) => Outcome::Applied,
            (Err(error), Some((before, requested))) => Outcome::WriteUncertain {
                before,
                requested,
                before_owned: false,
                error: format!("{label}: {error}"),
            },
            (Err(error), None) if write_started => {
                Outcome::WriteFailed(format!("{label}: {error}"))
            }
            (Err(error), None) => Outcome::Unavailable(format!("{label}: {error}")),
        }
    }

    fn track_profile_connection(&mut self, id: &str, observed: ProfileConnection) -> bool {
        use std::collections::btree_map::Entry;
        match self.profile_connections.entry(id.to_owned()) {
            Entry::Vacant(entry) => {
                entry.insert(observed);
                true
            }
            Entry::Occupied(entry) if entry.get() != &observed => {
                entry.remove();
                false
            }
            Entry::Occupied(_) => true,
        }
    }

    fn refresh_profile_connections(&mut self) {
        if self.observe_native_cameras
            && (self.profile_cameras.has_work()
                || self
                    .application_profiles
                    .iter()
                    .any(|profile| profile.follow_camera))
        {
            self.profile_cameras
                .observe(crate::devices::video::instances(&self.sysfs));
        }
        self.profile_mappings.observe(&self.sysfs);
        let tracked = self.profile_devices.tracked_devices();
        self.profile_connections
            .retain(|id, _| tracked.contains(id.as_str()));
        if self.profile_connections.is_empty() {
            return;
        }
        let (devices, connections) = crate::devices::discover_with_connections(&self.sysfs);
        let wheel_settings = self
            .profile_connections
            .values()
            .any(|connection| matches!(connection, ProfileConnection::WheelRange(_)))
            .then(|| crate::devices::wheel::readbacks(&self.sysfs, &devices, &connections));
        let mut replaced = Vec::new();
        for (id, previous) in &self.profile_connections {
            let observed = match previous {
                ProfileConnection::Hid(_) => self
                    .device_registry
                    .resolve_profile_endpoint(&devices, id)
                    .ok()
                    .and_then(|device| connections.observed_hid(&device).cloned())
                    .map(ProfileConnection::Hid),
                ProfileConnection::WheelRange(_) => wheel_settings
                    .as_ref()
                    .and_then(|settings| settings.get(id))
                    .and_then(|settings| settings.range_control)
                    .map(|range| ProfileConnection::WheelRange(range.connection)),
            };
            // A missing reading is inconclusive. Keep the original identity
            // so a later write still has to verify it or retire the override.
            if observed
                .as_ref()
                .is_some_and(|observed| observed != previous)
            {
                replaced.push(id.clone());
            }
        }
        for id in replaced {
            self.profile_connections.remove(&id);
            self.profile_devices.connection_changed(&id);
        }
    }

    fn restore_profile_devices(&mut self) {
        if !self.profile_devices.has_work() {
            return;
        }
        let now = Instant::now();
        let deadline = now + Duration::from_secs(2);
        self.profile_devices.release(now);
        while Instant::now() < deadline {
            let now = Instant::now();
            let Some(action) = self.profile_devices.next(now) else {
                break;
            };
            // Wait before recording an unavailable outcome. The ordinary
            // profile retry interval exceeds the shutdown budget.
            if matches!(action.value, profile_device_settings::Value::WheelRange(_)) {
                while self.wheel_adjustment.active() && Instant::now() < deadline {
                    if let Err(error) = self.poll_wheel_read() {
                        eprintln!("Wheel settings read: {error}");
                    }
                    if self.wheel_adjustment.active() {
                        std::thread::sleep(Duration::from_millis(5));
                    }
                }
            }
            let now = Instant::now();
            let result =
                self.apply_profile_control(&action, deadline.min(now + PROFILE_DEVICE_BUDGET));
            self.profile_devices.record(action, result, Instant::now());
        }
        if self.profile_devices.has_work() {
            for issue in self.profile_devices.diagnostics() {
                eprintln!("Application profile restoration: {issue}");
            }
            eprintln!(
                "Some application-controlled device settings could not be restored before shutdown."
            );
        }
    }

    fn remember_headset_battery(
        &mut self,
        connections: &crate::devices::Connections,
        device: &crate::devices::Device,
        state: &crate::devices::centurion::HeadsetState,
    ) {
        let Some(percent) = state.battery else {
            self.headset_batteries.remove(&device.id);
            return;
        };
        if let Some(connection) = connections.observed_hid(device) {
            self.headset_batteries.insert(
                device.id.clone(),
                HeadsetBattery {
                    connection: connection.clone(),
                    percent,
                    charging: state.charging,
                },
            );
        }
    }

    fn decorate_headset_batteries(
        &mut self,
        connections: &crate::devices::Connections,
        devices: &mut [crate::devices::Device],
    ) {
        self.headset_preset_names.retain(|id, names| {
            devices
                .iter()
                .find(|device| &device.id == id)
                .is_some_and(|device| {
                    connections.observed_hid(device) == Some(&names.connection)
                        && connections.owns_hid(&self.sysfs, device)
                })
        });
        self.headset_batteries.retain(|id, battery| {
            let Some(device) = devices.iter_mut().find(|device| &device.id == id) else {
                return false;
            };
            if connections.observed_hid(device) != Some(&battery.connection)
                || !connections.owns_hid(&self.sysfs, device)
            {
                return false;
            }
            device.battery = Some(battery.percent);
            device.status = if battery.charging {
                "Last reading: charging".into()
            } else {
                "Last battery reading".into()
            };
            true
        });
    }

    fn snapshot(&mut self) -> Result<Snapshot> {
        self.reap_macro();
        let mut voice = self.voice_status();
        let playback = self.playback_status();
        let mut diagnostics = Vec::new();
        diagnostics.extend(
            self.profile_devices
                .diagnostics()
                .map(|message| format!("Profile device settings: {message}")),
        );
        diagnostics.extend(
            self.profile_cameras
                .diagnostics()
                .map(|message| format!("Profile camera settings: {message}")),
        );
        diagnostics.extend(
            self.profile_mappings
                .diagnostics()
                .map(|message| format!("Profile button mappings: {message}")),
        );
        if let Some(error) = &self.macro_error {
            diagnostics.push(format!("Macro: {error}"));
        }
        for kind in crate::devices::script_inputs::ScriptInputKind::ALL {
            if self.store.script_input_route(kind)?.is_some()
                && !self.profile_script.input_active(kind)
            {
                diagnostics.push(format!(
                    "{} release is pending. Reconnect the original input device if needed.",
                    kind.label()
                ));
            }
        }
        let (physical, connections) = crate::devices::discover_with_connections(&self.sysfs);
        let mut devices = self.device_registry.devices(&physical);
        let audio = match crate::audio::sinks_for_devices(&self.sysfs, &devices, &connections) {
            Ok(a) => a,
            Err(e) => {
                diagnostics.push(e.to_string());
                vec![]
            }
        };
        let audio_sources =
            match crate::audio::sources_for_devices(&self.sysfs, &devices, &connections) {
                Ok(sources) => sources,
                Err(error) => {
                    diagnostics.push(error.to_string());
                    vec![]
                }
            };
        if let Some(error) = &voice.error {
            diagnostics.push(format!("Microphone processing: {error}"));
        }
        if let Some(message) = self.voice_follow_notice {
            diagnostics.push(message.into());
        }
        if let Some(error) = self.voice_job.as_ref().and_then(|job| job.follow_error()) {
            diagnostics.push(format!("Linked microphone processing: {error}"));
        }
        if let Some(error) = &playback.error {
            diagnostics.push(format!("Playback EQ: {error}"));
        }
        if let Some(message) = self.playback_follow_notice {
            diagnostics.push(message.into());
        }
        if let Some(error) = self
            .playback_job
            .as_ref()
            .and_then(|job| job.follow_error())
        {
            diagnostics.push(format!("Linked playback EQ: {error}"));
        }
        self.decorate_headset_batteries(&connections, &mut devices);
        let profiles = self.store.profiles()?;
        let voice_profile = self
            .voice_binding
            .as_ref()
            .and_then(|binding| profiles.iter().find(|p| p.id == binding.profile.id));
        self.describe_voice_settings(&mut voice, voice_profile);
        let persistent_profile = self.store.persistent_profile()?;
        let (application_detection, foreground_profile) =
            self.application_focus.as_ref().map_or_else(
                || {
                    let has_links = profiles.iter().any(|profile| {
                        profile
                            .application
                            .as_deref()
                            .and_then(crate::application_link::ApplicationLink::parse)
                            .is_some()
                    });
                    (
                        if has_links {
                            ApplicationDetection::Unavailable
                        } else {
                            ApplicationDetection::Unconfigured
                        },
                        None,
                    )
                },
                |monitor| monitor.resolve(&profiles),
            );
        let wheels = crate::devices::wheel::readbacks(&self.sysfs, &physical, &connections);
        Ok(Snapshot {
            profiles,
            selected: self.store.selected_profile()?,
            persistent_profile,
            foreground_profile: foreground_profile.filter(|_| persistent_profile.is_none()),
            application_detection,
            macros: self.store.macros()?,
            devices,
            hidpp_states: self.device_registry.states(),
            wheels,
            audio,
            audio_sources,
            voice,
            playback,
            diagnostics,
            macro_status: self.macro_status.clone(),
            script_status: self.profile_script.status.clone(),
            macro_text_access: self.keyboard_portal.status(),
            button_macros: self
                .button_macros
                .values()
                .flat_map(|session| {
                    session
                        .bindings
                        .iter()
                        .map(|(&control_id, definition)| ArmedButtonMacro {
                            device_id: session.device.id.clone(),
                            control_id,
                            macro_id: definition.id,
                        })
                })
                .collect(),
            pairing: self.pairing.progress(),
            firmware_install: self.firmware_install.progress(&self.sysfs),
            button_restore_pending: self.store.button_diversions()?.iter().any(|stored| {
                let (device_id, control_id) = stored.recovery.target();
                self.button_macros
                    .get(device_id)
                    .is_none_or(|session| !session.bindings.contains_key(&control_id))
            }),
        })
    }
    fn info(&mut self) -> ServiceInfo {
        self.collect_finished_voice();
        self.playback_status();
        ServiceInfo {
            build_version: BUILD_VERSION.into(),
            protocol_version: VERSION,
            preview_active: self.previews.active_count() != 0,
            camera_control_active: self.camera_controls.active_count() != 0,
            headset_mic_active: self.headset_mic.active(),
            wheel_range_active: self.wheel_adjustment.active(),
            button_mapping_active: self.profile_mappings.has_recoveries(),
            pairing_active: self.pairing.active(),
            firmware_install_active: self.firmware_install.active(),
            voice_active: self.voice_job.is_some() || self.voice_cleanup_pending(),
            playback_active: self.playback_job.is_some() || self.playback_stereo_cleanup.is_some(),
            macro_active: self.profile_script.active()
                || self.script_input_work()
                || !self.button_macros.is_empty()
                || matches!(
                    self.keyboard_portal.status(),
                    crate::protocol::MacroTextAccess::AwaitingPermission
                )
                || self
                    .macro_job
                    .as_ref()
                    .is_some_and(|(_, job)| !job.is_finished()),
        }
    }
    fn onboard_write_pending(
        &self,
        device: &crate::devices::Device,
        connections: &crate::devices::Connections,
    ) -> Result<bool> {
        let Some(record) = self.store.pending_onboard_write(&device.id)? else {
            return Ok(false);
        };
        Ok(record.boot_id == boot_id()?
            && connections
                .observed_hid(device)
                .and_then(|hid| hid.usb_instance())
                .is_none_or(|usb| usb.same_enumeration(record.usb)))
    }

    fn retain_onboard_approvals(
        &mut self,
        physical: &[crate::devices::Device],
        connections: &crate::devices::Connections,
        current: &str,
    ) {
        let registry = &mut self.device_registry;
        self.onboard_writes.retain(|id, observation| {
            id != current
                && registry
                    .resolve(physical, id)
                    .is_ok_and(|device| observation.matches(connections, &device))
        });
        self.onboard_selections.retain(|id, observation| {
            id != current
                && registry
                    .resolve(physical, id)
                    .is_ok_and(|device| observation.matches(connections, &device))
        });
    }

    #[cfg(test)]
    pub(crate) fn exercise_onboard_input_ownership_fixture(
        &mut self,
        device: &crate::devices::Device,
    ) {
        use crate::devices::{
            onboard::{ButtonLayer, ShiftEdit, WriteOutcome},
            script_inputs::{ScriptInputKind, ScriptInputRoute},
        };
        let device_id = &device.id;
        let read = |service: &mut Self| {
            let Response::OnboardProfiles {
                backup,
                approval: Some(approval),
                write_pending: false,
                ..
            } = service
                .dispatch(Request::OnboardProfiles {
                    device_id: device_id.clone(),
                    connection_epoch: 1,
                })
                .unwrap()
            else {
                panic!("Expected a fresh verified onboard approval");
            };
            (backup, approval)
        };
        let apply = |service: &mut Self, approval, slot, record| {
            service.dispatch(Request::ApplyOnboardProfile {
                device_id: device_id.clone(),
                connection_epoch: 1,
                approval,
                slot,
                edits: vec![ShiftEdit {
                    layer: ButtonLayer::Alternate,
                    button: 11,
                    action: serde_json::from_value(serde_json::json!(record)).unwrap(),
                }],
                sensitivity: None,
                name: None,
            })
        };
        let set_enabled = |service: &mut Self, value| {
            let (_, approval) = read(service);
            assert!(
                matches!(service.dispatch(Request::SetOnboardProfileEnabled {
                device_id: device_id.clone(), connection_epoch: 1, approval, slot: 4, enabled: value,
            }).unwrap(), Response::OnboardProfileEnabled { slot: 4, enabled, .. } if enabled == value)
            );
        };
        let right_click = [0x80_u8, 1, 0, 2];
        let left_click = [0x80_u8, 1, 0, 1];
        let blocked = |service: &mut Self, approval, slot| {
            let error = apply(service, approval, slot, right_click).unwrap_err();
            assert!(
                error
                    .to_string()
                    .contains("Restore active button mappings and stop device input subscriptions"),
                "Unexpected write result: {error}"
            );
            assert_eq!(service.onboard_writes[device_id].approval, approval);
            assert!(
                service
                    .store
                    .pending_onboard_write(device_id)
                    .unwrap()
                    .is_none()
            );
        };
        let exercise = |service: &mut Self, enabled: bool| {
            let (original, approval) = read(service);
            assert_eq!(original.selected_slot, Some(1));
            blocked(service, approval, 1);
            if enabled {
                blocked(service, approval, 4);
            } else {
                assert!(matches!(
                    apply(service, approval, 4, right_click).unwrap(),
                    Response::OnboardProfileApplied {
                        slot: 4,
                        outcome: WriteOutcome::Verified,
                        ..
                    }
                ));
                let (changed, approval) = read(service);
                assert_ne!(changed, original);
                assert!(matches!(
                    apply(service, approval, 4, left_click).unwrap(),
                    Response::OnboardProfileApplied {
                        slot: 4,
                        outcome: WriteOutcome::Verified,
                        ..
                    }
                ));
                assert_eq!(read(service).0, original);
            }
        };
        let (original, _) = read(self);
        for enabled in [false, true] {
            let (_, connections) = crate::devices::discover_with_connections(&self.sysfs);
            let connection = connections.observed_hid(device).unwrap();
            let mut recovery = serde_json::json!({
                "device": device, "connection": connection, "boot_id": boot_id().unwrap(),
                "baseline": {"control_id": 195, "flags": 0, "mapped_to": null},
            });
            let route =
                ScriptInputRoute::prepare(device, &connections, boot_id().unwrap()).unwrap();
            let macro_session =
                crate::button_macro::ButtonMacro::fixture_reservation(device.clone(), connections);
            self.button_macros.insert(device_id.clone(), macro_session);
            exercise(self, enabled);
            self.button_macros
                .remove(device_id)
                .unwrap()
                .stop()
                .unwrap();

            let diversion = serde_json::from_value(recovery.clone()).unwrap();
            let key = self.store.record_button_diversion(&diversion).unwrap();
            exercise(self, enabled);
            self.store.clear_button_diversion(&key).unwrap();

            self.store
                .record_script_input_route(ScriptInputKind::Mouse, &route)
                .unwrap();
            exercise(self, enabled);
            self.store
                .clear_script_input_route(ScriptInputKind::Mouse)
                .unwrap();

            recovery["applied"] =
                serde_json::json!({"control_id": 195, "flags": 0, "mapped_to": 196});
            let mapping = serde_json::from_value(recovery).unwrap();
            self.store.record_mapping_recovery(&mapping).unwrap();
            self.profile_mappings
                .load(self.store.mapping_journal().unwrap());
            exercise(self, enabled);
            self.store.clear_mapping_recovery(device_id, 195).unwrap();
            self.profile_mappings = profile_mappings::ProfileMappings::default();

            set_enabled(self, !enabled);
        }
        assert_eq!(read(self).0, original);
        println!(
            "Verified each input owner blocks active and enabled settings writes while permitting disabled-slot writes and restoration"
        );
    }

    fn dispatch(&mut self, request: Request) -> Result<Response> {
        self.dispatch_until(request, None)
    }

    fn dispatch_until(
        &mut self,
        request: Request,
        client_deadline: Option<Instant>,
    ) -> Result<Response> {
        self.firmware_install.poll();
        if self.firmware_install.active()
            && !matches!(request, Request::Snapshot | Request::ServiceInfo)
        {
            return Err(Error::Unavailable(
                "A firmware installation is running. Keep the device connected until it finishes."
                    .into(),
            ));
        }
        let target = match &request {
            Request::AutomaticReadDevice { device_id, .. }
            | Request::ProbeDevice { device_id }
            | Request::WheelAxes { device_id, .. }
            | Request::WheelCombinedPedals { device_id, .. }
            | Request::WheelPedalCurve { device_id, .. }
            | Request::WheelAccessory { device_id, .. }
            | Request::CalibrateWheel { device_id, .. }
            | Request::WheelProfileNames { device_id, .. }
            | Request::FirmwareVersions { device_id, .. }
            | Request::PairingInventory { device_id, .. }
            | Request::OnboardProfiles { device_id, .. }
            | Request::ApplyOnboardProfile { device_id, .. }
            | Request::SetOnboardProfileEnabled { device_id, .. }
            | Request::SelectOnboardProfile { device_id, .. }
            | Request::AssignmentControls { device_id, .. }
            | Request::AssignmentReporting { device_id, .. }
            | Request::ApplyDevice { device_id, .. }
            | Request::SetHostControl { device_id, .. }
            | Request::ArmButtonMacro { device_id, .. }
            | Request::ApplyButtonMappings { device_id, .. } => Some(device_id),
            _ => None,
        };
        if target.is_some_and(|device_id| self.pairing.blocks(device_id)) {
            return Err(Error::Unavailable(
                "Finish pairing before using other controls on this receiver".into(),
            ));
        }
        let automatic_read = matches!(request, Request::AutomaticReadDevice { .. });
        match request {
            Request::CameraEditing { session, devices } => {
                if session.is_nil()
                    || devices.len() > 256
                    || devices.iter().any(|id| id.is_empty() || id.len() > 4096)
                {
                    return Err(Error::Protocol("Invalid camera editing session".into()));
                }
                let ready = self.profile_cameras.edit(session, devices, Instant::now());
                return Ok(Response::CameraEditing { session, ready });
            }
            Request::SetCameraControl(command) => {
                self.camera_profile_idle(&command.device_id)?;
                let devices = (self.control_inventory)();
                let mut matching = devices.iter().filter(|d| d.id == command.device_id);
                let device = matching
                    .next()
                    .ok_or_else(|| Error::Unavailable("Selected camera is disconnected".into()))?;
                if device.kind != "CAMERA" || matching.next().is_some() {
                    return Err(Error::Unavailable(
                        "Selected camera identity is unavailable or ambiguous".into(),
                    ));
                }
                return Ok(Response::CameraControl(
                    self.camera_controls.execute(command)?,
                ));
            }
            Request::InstallFirmware {
                device_id,
                approval,
                version,
            } => {
                if TERMINATE.load(Ordering::Relaxed)
                    || !self.info().idle()
                    || self.profile_devices.has_work()
                    || self.profile_cameras.has_work()
                    || self.firmware_check.is_some()
                {
                    return Err(Error::Unavailable(
                        "Finish active device work, then try the firmware installation again."
                            .into(),
                    ));
                }
                return Ok(Response::FirmwareInstall(self.firmware_install.start(
                    &self.sysfs,
                    device_id,
                    approval,
                    version,
                )?));
            }
            Request::ServiceInfo => return Ok(Response::ServiceInfo(self.info())),
            Request::ShutdownIfIdle => {
                if !self.info().idle() {
                    return Err(Error::Unavailable(
                        "The service has active work reserved. Restart it explicitly to stop that work."
                            .into(),
                    ));
                }
                self.shutdown_requested = true;
                return Ok(Response::Message("Idle device service stopped".into()));
            }
            Request::Shutdown => {
                let playback = self.playback_status();
                let stop_playback_first = self.playback_stereo_cleanup.is_some()
                    || (self.playback_job.is_some()
                        && playback.in_place
                        && playback.layout == crate::model::PlaybackLayout::Stereo);
                if stop_playback_first {
                    self.stop_playback();
                    self.require_stereo_cleanup_for_shutdown()?;
                }
                self.stop_voice();
                if self.voice_cleanup_pending() {
                    return Err(Error::Unavailable(
                        "Microphone cleanup is still unverified. Keep the service open and retry Stop microphone.".into(),
                    ));
                }
                if !stop_playback_first {
                    self.stop_playback();
                }
                self.pairing.stop();
                self.restore_profile_cameras();
                self.camera_controls.shutdown()?;
                self.previews.stop_all(Duration::from_secs(1))?;
                self.shutdown_requested = true;
                return Ok(Response::Message("Device service stopped".into()));
            }
            Request::Snapshot => {}
            Request::MicrophoneStatus => {
                return Ok(Response::MicrophoneStatus(self.microphone_status()?));
            }
            Request::StartCameraPreview {
                device_id,
                session_id,
                selection,
            } => {
                let physical = (self.camera_inventory)();
                let device = physical
                    .into_iter()
                    .find(|d| d.id == device_id && d.kind == "CAMERA")
                    .ok_or_else(|| {
                        Error::Unavailable("Selected camera is no longer connected".into())
                    })?;
                return Ok(Response::CameraPreviewSession(
                    self.previews
                        .start_with_selection(device, session_id, selection)?,
                ));
            }
            Request::SaveProfile {
                profile,
                expected_revision,
            } => {
                self.store.save_profile(&profile, expected_revision)?;
                self.refresh_application_focus()?;
            }
            Request::DuplicateProfile { id, name } => {
                let copy = self.store.duplicate_profile(id, &name)?;
                self.refresh_application_focus()?;
                return Ok(Response::ProfileCreated(copy));
            }
            Request::DeleteProfile { id } => {
                if self.store.selected_profile()? == Some(id) {
                    self.stop_macro()?;
                }
                if self.store.selected_profile()? == Some(id)
                    || self
                        .voice_binding
                        .as_ref()
                        .is_some_and(|binding| binding.profile.id == id)
                {
                    self.stop_voice();
                }
                if self
                    .playback_status()
                    .owner
                    .as_ref()
                    .is_some_and(|owner| owner.profile_id == id)
                {
                    self.stop_playback();
                }
                self.store.delete_profile(id)?;
                self.refresh_application_focus()?;
            }
            Request::SetPersistentProfile { id } => {
                if let Some(id) = id {
                    self.store.profile(id)?;
                    if self.store.selected_profile()? != Some(id) {
                        self.stop_macro()?;
                        self.stop_voice();
                    }
                }
                self.store.set_persistent_profile(id)?;
                self.script_profile_still_current();
            }
            Request::SelectProfile { id } => {
                self.store.profile(id)?;
                if self.store.selected_profile()? != Some(id) {
                    self.stop_macro()?;
                    self.stop_voice();
                }
                self.store.select_profile(id)?;
                self.script_profile_still_current();
            }
            Request::ImportProfile { json } => {
                self.store.import_profile(json.as_bytes())?;
                self.refresh_application_focus()?;
            }
            Request::ExportProfile { id } => {
                return Ok(Response::ProfileExport(
                    String::from_utf8(self.store.export_profile(id)?)
                        .map_err(|e| Error::Protocol(e.to_string()))?,
                ));
            }
            Request::SaveMacro { definition } => {
                self.store.save_macro(&definition)?;
                if self
                    .button_macros
                    .values()
                    .any(|group| group.contains_macro(definition.id))
                {
                    if let Err(error) =
                        self.stop_button_groups(|group| group.contains_macro(definition.id))
                    {
                        self.macro_error = Some(error.to_string());
                    }
                    self.macro_status =
                        Some("Saved macro changed. Arm it again to use the new revision.".into());
                }
            }
            Request::DeleteMacro { id } => {
                let armed = self
                    .button_macros
                    .values()
                    .any(|group| group.contains_macro(id));
                let restore_macro =
                    |record: &crate::devices::assignment_controls::DiversionRecovery| {
                        record.macro_id.is_none_or(|owner| owner == id)
                    };
                let awaiting_restore = self
                    .store
                    .button_diversions()?
                    .iter()
                    .any(|stored| restore_macro(&stored.recovery));
                if armed || awaiting_restore || self.macro_id == Some(id) {
                    self.store.require_unassigned_macro(id)?;
                }
                if armed {
                    self.stop_button_groups(|group| group.contains_macro(id))?;
                } else if self.macro_id == Some(id) {
                    self.stop_macro()?;
                }
                if awaiting_restore {
                    self.restore_button_diversions(restore_macro)?;
                }
                self.store.delete_macro(id)?;
            }
            Request::ApplyDevice {
                device_id,
                profile_id,
                expected_revision,
                camera_connection,
            } => {
                let profile = self.store.profile(profile_id)?;
                if profile.revision != expected_revision {
                    return Err(crate::store::StoreError::Conflict.into());
                }
                let settings = profile.devices.get(&device_id).ok_or_else(|| {
                    Error::Protocol("No saved configuration for this device".into())
                })?;
                let cameras = (self.control_inventory)();
                if camera_connection.is_some()
                    || cameras
                        .iter()
                        .any(|device| device.id == device_id && device.kind == "CAMERA")
                {
                    crate::camera::control_helper::selected_camera(&cameras, &device_id)?;
                    let connection = camera_connection.ok_or_else(|| {
                        Error::Unavailable(
                            "Read the camera controls before applying saved settings.".into(),
                        )
                    })?;
                    self.camera_profile_idle(&device_id)?;
                    check_device_command_window(
                        client_deadline,
                        Instant::now(),
                        APPLY_DEVICE_WINDOW,
                    )?;
                    return Ok(Response::Applied(crate::protocol::AppliedDevice {
                        profile_id,
                        revision: profile.revision,
                        report: self.camera_controls.apply(
                            &device_id,
                            connection,
                            &settings.camera,
                        )?,
                    }));
                }
                let (devices, connections) = crate::devices::discover_with_connections(&self.sysfs);
                let device = self.device_registry.resolve(&devices, &device_id)?;
                check_device_command_window(client_deadline, Instant::now(), APPLY_DEVICE_WINDOW)?;
                let mut report = crate::devices::ApplyReport {
                    device_id: device_id.clone(),
                    ..Default::default()
                };
                if crate::devices::wheel::supported(&device) {
                    use crate::devices::wheel::{self, Adjustment};
                    if self.profile_devices.owns_wheel_range(&device_id) {
                        return Err(Error::Unavailable(
                            "An application profile is controlling the steering range.".into(),
                        ));
                    }
                    if let Some(degrees) = settings.wheel_range {
                        let change = wheel::plan_saved_range(
                            &self.sysfs,
                            &devices,
                            &connections,
                            &device_id,
                            degrees,
                            None,
                        )?;
                        let confirmed = self.wheel_adjustment.request(
                            self.sysfs.clone(),
                            device_id.clone(),
                            Adjustment::Range(change),
                        )?;
                        report.applied.push(format!(
                            "Steering range {}° (readback verified)",
                            confirmed.range_degrees
                        ));
                    } else {
                        report
                            .unavailable
                            .push("Save a steering range for this wheel first.".into());
                    }
                } else if device.supports_centurion_read() {
                    let state = crate::devices::centurion::Centurion::with_current(
                        &self.sysfs,
                        &connections,
                        &device,
                        Instant::now() + Duration::from_secs(6),
                        |headset| {
                            match headset.apply_sidetone(settings.headset.sidetone) {
                                Ok(true) => {
                                    report.applied.push("Sidetone (readback verified)".into())
                                }
                                Ok(false) => {}
                                Err(e) => report.errors.push(format!("Sidetone: {e}")),
                            }
                            match headset.apply_sleep_minutes(settings.headset.sleep_minutes) {
                                Ok(true) => report
                                    .applied
                                    .push("Sleep timer (readback verified)".into()),
                                Ok(false) => {}
                                Err(e) => report.errors.push(format!("Sleep timer: {e}")),
                            }
                            if let Some(enabled) = settings.headset.battery_saver {
                                match headset.set_battery_saver(enabled) {
                                    Ok(()) => report
                                        .applied
                                        .push("Battery saver (readback verified)".into()),
                                    Err(error) => {
                                        report.errors.push(format!("Battery saver: {error}"))
                                    }
                                }
                            }
                            if let Some(enabled) = settings.headset.mic_led {
                                match headset.set_mic_led(enabled) {
                                    Ok(()) => report
                                        .applied
                                        .push("Microphone LED (readback verified)".into()),
                                    Err(error) => {
                                        report.errors.push(format!("Microphone LED: {error}"))
                                    }
                                }
                            }
                            if let Some(frequency) = settings.headset.prompt_frequency {
                                match headset.set_prompt_frequency(frequency) {
                                    Ok(()) => report
                                        .applied
                                        .push("Prompt frequency (readback verified)".into()),
                                    Err(error) => {
                                        report.errors.push(format!("Prompt frequency: {error}"))
                                    }
                                }
                            }
                            if let Some(sound) = settings.headset.prompt_sound {
                                match headset.set_prompt_sound(sound) {
                                    Ok(()) => report
                                        .applied
                                        .push("Prompt sound (readback verified)".into()),
                                    Err(error) => {
                                        report.errors.push(format!("Prompt sound: {error}"))
                                    }
                                }
                            }
                            if device.has_pro_x2_hid()
                                && let Some(gains) = settings.onboard_eq
                            {
                                match headset.set_equalizer(gains) {
                                    Ok(()) => report
                                        .applied
                                        .push("Onboard EQ (parameter readback verified)".into()),
                                    Err(e) => report.errors.push(format!("Onboard EQ: {e}")),
                                }
                            }
                            if !device.has_pro_x2_hid() {
                                let selected = match settings.onboard_parametric_slot {
                                    Some(slot) => match headset.select_parametric_eq_slot(slot) {
                                        Ok(()) => {
                                            report
                                                .applied
                                                .push("Onboard EQ slot (readback verified)".into());
                                            true
                                        }
                                        Err(e) => {
                                            report.errors.push(format!("Onboard EQ slot: {e}"));
                                            false
                                        }
                                    },
                                    None => true,
                                };
                                if selected && let Some(equalizer) = settings.onboard_parametric_eq
                                {
                                    match headset.set_parametric_equalizer(equalizer) {
                                        Ok(()) => report.applied.push(
                                            "Onboard parametric EQ (parameter readback verified)"
                                                .into(),
                                        ),
                                        Err(e) => report
                                            .errors
                                            .push(format!("Onboard parametric EQ: {e}")),
                                    }
                                }
                            }
                            if device.is_g522() && !settings.lighting_zones.is_empty() {
                                if let Some(saved) = settings.lighting_zones.get(&0)
                                    && settings.lighting_zones.len() == 1
                                {
                                    match headset.set_lighting(saved) {
                                        Ok(()) => report
                                            .applied
                                            .push("Lighting (effect readback verified)".into()),
                                        Err(error) => {
                                            report.errors.push(format!("Lighting: {error}"))
                                        }
                                    }
                                } else {
                                    report.errors.push(
                                        "Lighting: Saved G522 cluster layout is unavailable".into(),
                                    );
                                }
                            }
                            if device.is_g522() && !settings.signature_lighting.is_empty() {
                                match headset.set_signature_lighting(&settings.signature_lighting) {
                                    Ok(()) => report
                                        .applied
                                        .push("Signature lighting (readback verified)".into()),
                                    Err(error) => {
                                        report.errors.push(format!("Signature lighting: {error}"))
                                    }
                                }
                            }
                            Ok(headset.state().ok())
                        },
                    )?;
                    if let Some(state) = state {
                        self.remember_headset_battery(&connections, &device, &state);
                    }
                } else if let Some(address) = &device.hidpp {
                    let deadline = Instant::now() + Duration::from_secs(6);
                    let open = || {
                        crate::devices::registry::open_current_verified(
                            &self.sysfs,
                            &connections,
                            &device,
                            deadline,
                        )
                    };
                    let client = open()?;
                    let verify = |client: &mut crate::devices::hidpp::Hidpp<
                        crate::devices::transport::Hidraw,
                    >| {
                        let check = || {
                            connections.owns_hid(&self.sysfs, &device).then_some(()).ok_or_else(|| {
                                Error::Unavailable("HID interface changed. Refresh the device before applying.".into())
                            })
                        };
                        check()?;
                        if address.parent_id.is_some() {
                            crate::devices::registry::verify_identity(client, address)?;
                            check()?;
                        }
                        Ok(())
                    };
                    if device.kind == "ILLUMINATION_LIGHT" {
                        let mut client = client;
                        if let Err(error) =
                            client.apply_light_guarded(settings, &mut report, verify)
                        {
                            report.errors.push(format!("Illumination: {error}"));
                        }
                    } else {
                        report = client.apply_settings_guarded(
                            &device_id,
                            settings,
                            device.kind == "MOUSE",
                            open,
                            verify,
                        )?;
                    }
                    if connections.owns_hid(&self.sysfs, &device)
                        && let Ok(entries) = self.read_hidpp_current(
                            &connections,
                            &device,
                            deadline,
                            HidppRead::Refresh,
                        )
                        && connections.owns_hid(&self.sysfs, &device)
                    {
                        self.record_receiver_protocol(&entries, &connections);
                        self.device_registry.replace(&device, entries);
                    }
                } else {
                    report.unavailable.push("Configuration is saved. This model's hardware controls are not yet verified.".into());
                }
                return Ok(Response::Applied(crate::protocol::AppliedDevice {
                    profile_id,
                    revision: profile.revision,
                    report,
                }));
            }
            Request::CameraControls { device_id } => {
                let devices = (self.control_inventory)();
                let mut matching = devices.iter().filter(|d| d.id == device_id);
                let device = matching
                    .next()
                    .ok_or_else(|| Error::Unavailable("Camera is disconnected".into()))?;
                if device.kind != "CAMERA" || matching.next().is_some() {
                    return Err(Error::Unavailable(
                        "Camera identity is unavailable or ambiguous".into(),
                    ));
                }
                let (connection, controls) = self.camera_controls.read(&device_id)?;
                return Ok(Response::CameraControls {
                    device_id,
                    connection,
                    controls,
                });
            }
            Request::CameraPreviewResolutions {
                device_id,
                rate_resolution,
            } => {
                let devices = (self.control_inventory)();
                let mut matching = devices.iter().filter(|d| d.id == device_id);
                let device = matching
                    .next()
                    .ok_or_else(|| Error::Unavailable("Camera is disconnected".into()))?;
                if device.kind != "CAMERA" || matching.next().is_some() {
                    return Err(Error::Unavailable(
                        "Camera identity is unavailable or ambiguous".into(),
                    ));
                }
                let (connection, inventory) = self
                    .camera_controls
                    .read_preview_resolutions(&device_id, rate_resolution)?;
                return Ok(Response::CameraPreviewResolutions {
                    device_id,
                    connection,
                    rate_resolution,
                    inventory,
                });
            }
            Request::SetAudioVolume {
                sink,
                target,
                percent,
            } => {
                crate::audio::set_volume(&sink, target, percent)?;
            }
            Request::AutomaticReadDevice { device_id, .. } | Request::ProbeDevice { device_id } => {
                let (devices, connections) = crate::devices::discover_with_connections(&self.sysfs);
                let device = self.device_registry.resolve(&devices, &device_id)?;
                if automatic_read && device.kind == "CAMERA" {
                    return self.dispatch(Request::CameraControls { device_id });
                }
                if !device.supports_centurion_read() {
                    if automatic_read
                        && !device
                            .hidpp
                            .as_ref()
                            .is_some_and(|address| address.reports.available())
                    {
                        return Err(Error::Unavailable(
                            "No read adapter is implemented for this device".into(),
                        ));
                    }
                    let entries = self.read_hidpp_current(
                        &connections,
                        &device,
                        Instant::now() + Duration::from_secs(5),
                        if automatic_read {
                            HidppRead::Automatic
                        } else {
                            HidppRead::Manual
                        },
                    );
                    let entries = match entries {
                        Err(Error::BackgroundHidppPaused) if automatic_read => {
                            return Ok(Response::AutomaticHidppReadPaused { device_id });
                        }
                        result => result?,
                    };
                    self.record_receiver_protocol(&entries, &connections);
                    self.device_registry.replace(&device, entries.clone());
                    return Ok(Response::HidppStates(entries));
                }
                let previous_names = self.headset_preset_names.remove(&device.id);
                let mut preset_names = if device.is_g522() {
                    connections.observed_hid(&device).map(|connection| {
                        previous_names
                            .filter(|names| &names.connection == connection)
                            .unwrap_or_else(|| HeadsetPresetNames {
                                connection: connection.clone(),
                                scan: Default::default(),
                            })
                    })
                } else {
                    None
                };
                let state = crate::devices::centurion::Centurion::with_current(
                    &self.sysfs,
                    &connections,
                    &device,
                    Instant::now() + Duration::from_secs(6),
                    |headset| {
                        let mut state = headset.state()?;
                        if let (Some(slots), Some(names)) =
                            (state.onboard_parametric_slots, &mut preset_names)
                        {
                            if !automatic_read {
                                names.scan = Default::default();
                            }
                            headset.read_parametric_names(slots, &mut names.scan)?;
                            state.onboard_parametric_names.clone_from(&names.scan.names);
                        }
                        Ok(state)
                    },
                );
                // Preserve both completed names and paused scans on transient errors
                // for this connection. An explicit offline result or replacement
                // retires the cache before the next request.
                if !matches!(&state, Err(Error::HeadsetOffline))
                    && connections.owns_hid(&self.sysfs, &device)
                    && let Some(names) = preset_names
                {
                    self.headset_preset_names.insert(device.id.clone(), names);
                }
                let state = state?;
                self.remember_headset_battery(&connections, &device, &state);
                return Ok(Response::HeadsetState { device_id, state });
            }
            Request::FirmwareVersions { device_id, .. } => {
                let (physical, connections) =
                    crate::devices::discover_with_connections(&self.sysfs);
                let device = self.device_registry.resolve(&physical, &device_id)?;
                if !crate::devices::firmware::supported(&device)
                    && !crate::devices::wheel::firmware_candidate(&device)
                {
                    return Err(Error::Unavailable(
                        "Firmware versions are unavailable for this connection".into(),
                    ));
                }
                let changed = || {
                    Error::Unavailable("Device connection changed during the firmware read".into())
                };
                let versions = if crate::camera::firmware_supported(&device) {
                    let usb = connections
                        .current_usb_path(&self.sysfs, &device)
                        .ok_or_else(changed)?;
                    let instance = crate::devices::video::UsbInstance::read(usb)?;
                    let firmware = self
                        .camera_controls
                        .read_firmware(&device_id, instance.to_string())?;
                    if connections.current_usb_path(&self.sysfs, &device) != Some(usb) {
                        return Err(changed());
                    }
                    vec![crate::devices::firmware::camera_version(firmware)]
                } else {
                    if !connections.owns_hid(&self.sysfs, &device) {
                        return Err(changed());
                    }
                    let versions =
                        crate::devices::firmware::read(&self.sysfs, &connections, &device)?;
                    if !connections.owns_hid(&self.sysfs, &device) {
                        return Err(changed());
                    }
                    versions
                };
                return Ok(Response::FirmwareVersions {
                    device_id,
                    versions,
                });
            }
            Request::FirmwareUpdates { .. } => {
                unreachable!("firmware checks are deferred at the socket")
            }
            Request::PairingInventory { device_id, .. } => {
                let (physical, connections) =
                    crate::devices::discover_with_connections(&self.sysfs);
                use crate::devices::pairing as receiver_pairing;
                let device = self
                    .device_registry
                    .resolve(&physical, &device_id)
                    .inspect_err(|_| self.pairing.invalidate_approval(&device_id))?;
                let legacy = receiver_pairing::legacy_supported(&device);
                let modern = receiver_pairing::ModernReceiverConnection::observe(
                    &self.sysfs,
                    &connections,
                    &device,
                );
                // Some receiver IDs also support the register-based protocol. Prefer the
                // live HID++ feature, including before the first full receiver probe.
                let modern_observed = self.pairing.modern_observed(&device_id, &connections);
                let modern = if legacy {
                    match modern.and_then(|receiver| {
                        receiver
                            .advertises_pairing()
                            .map(|advertises| advertises.then_some(receiver))
                    }) {
                        Ok(Some(receiver)) => {
                            self.pairing.record_modern(
                                device_id.clone(),
                                receiver.clone(),
                                &connections,
                            );
                            Some(receiver)
                        }
                        Ok(None) => {
                            self.pairing.forget_modern(&device_id);
                            None
                        }
                        Err(error) if modern_observed => {
                            self.pairing.invalidate_approval(&device_id);
                            return Err(error);
                        }
                        // Older receivers may reject the HID++2 ping. A fallback still
                        // requires the independent, verified legacy inventory below.
                        Err(_) => None,
                    }
                } else {
                    Some(modern.inspect_err(|_| self.pairing.invalidate_approval(&device_id))?)
                };
                if let Some(receiver) = modern {
                    let (slots, targets) = receiver
                        .inspect_slots()
                        .inspect_err(|_| self.pairing.invalidate_approval(&device_id))?;
                    if !legacy {
                        self.pairing.record_modern(
                            device_id.clone(),
                            receiver.clone(),
                            &connections,
                        );
                    }
                    let removable_slots = targets.iter().map(|target| target.slot).collect();
                    let pairing = receiver
                        .pairing_targets(&slots, &targets)
                        .unwrap_or_default();
                    let pairing_choices = pairing
                        .iter()
                        .map(|target| target.candidate.choice.clone())
                        .collect();
                    let approval = if targets.is_empty() && pairing.is_empty() {
                        self.pairing.invalidate_approval(&device_id);
                        None
                    } else {
                        Some(self.pairing.approve_modern(
                            device_id.clone(),
                            receiver,
                            targets,
                            pairing,
                        ))
                    };
                    return Ok(Response::PairingInventory {
                        device_id,
                        protocol: receiver_pairing::PairingProtocol::Modern,
                        slots,
                        approval,
                        removable_slots,
                        pairing_choices,
                    });
                }
                let (receiver, slots, targets) = receiver_pairing::ReceiverConnection::observe(
                    &self.sysfs,
                    &connections,
                    &device,
                )
                .and_then(|receiver| {
                    let (slots, targets) = receiver.inspect_slots()?;
                    Ok((receiver, slots, targets))
                })
                .inspect_err(|_| self.pairing.invalidate_approval(&device_id))?;
                let removable_slots = targets.iter().map(|target| target.slot).collect();
                let mut pairing_choices = Vec::new();
                let scope = if slots.is_empty() {
                    let pairing = receiver_pairing::candidate_targets(
                        &device.usb_id,
                        receiver_pairing::PairingMethod::Standard,
                    );
                    pairing_choices = pairing.iter().map(|target| target.choice.clone()).collect();
                    Some(pairing::ApprovalScope::Pair(pairing))
                } else if targets.is_empty() {
                    None
                } else {
                    Some(pairing::ApprovalScope::Remove(targets))
                };
                let approval = if let Some(scope) = scope {
                    Some(self.pairing.approve(device_id.clone(), receiver, scope))
                } else {
                    self.pairing.invalidate_approval(&device_id);
                    None
                };
                return Ok(Response::PairingInventory {
                    device_id,
                    protocol: receiver_pairing::PairingProtocol::Legacy,
                    slots,
                    approval,
                    removable_slots,
                    pairing_choices,
                });
            }
            Request::PairingStart {
                device_id,
                approval,
                target,
                ..
            } => {
                if self.script_input_route_matches(|device| {
                    device
                        .hidpp
                        .as_ref()
                        .and_then(|address| address.parent_id.as_ref())
                        == Some(&device_id)
                })? {
                    return Err(Error::Unavailable(
                        "Stop the profile script input subscription before pairing on this receiver"
                            .into(),
                    ));
                }
                return Ok(Response::PairingProgress(
                    self.pairing.start(device_id, approval, target)?,
                ));
            }
            Request::PairingRemove {
                device_id,
                approval,
                slot,
                ..
            } => {
                self.require_pairing_slot_idle(&device_id, slot)?;
                return Ok(Response::PairingProgress(
                    self.pairing.remove(device_id, approval, slot)?,
                ));
            }
            Request::PairingCancel { job_id } => {
                return Ok(Response::PairingProgress(self.pairing.cancel(job_id)?));
            }
            Request::PairingStatus { job_id } => {
                return self
                    .pairing
                    .progress()
                    .filter(|progress| progress.job_id == job_id)
                    .map(Response::PairingProgress)
                    .ok_or_else(|| {
                        Error::Unavailable("This pairing session is no longer current".into())
                    });
            }
            Request::OnboardProfiles { device_id, .. } => {
                let (physical, connections) =
                    crate::devices::discover_with_connections(&self.sysfs);
                let device = self.device_registry.resolve(&physical, &device_id)?;
                self.retain_onboard_approvals(&physical, &connections, &device_id);
                let (backup, write, selection) =
                    crate::devices::onboard::read(&self.sysfs, &connections, &device)?;
                let write_pending = self.onboard_write_pending(&device, &connections)?;
                let mut approval = None;
                if !write_pending && let Some(write) = write {
                    approval = Some(write.approval);
                    self.onboard_writes.insert(device_id.clone(), write);
                }
                let mut offer = None;
                if !write_pending && let Some(selection) = selection {
                    offer = Some(selection.offer.clone());
                    self.onboard_selections.insert(device_id.clone(), selection);
                }
                return Ok(Response::OnboardProfiles {
                    device_id,
                    backup,
                    approval,
                    selection: offer,
                    write_pending,
                });
            }
            Request::SelectOnboardProfile {
                device_id,
                approval,
                slot,
                ..
            } => {
                let (physical, connections) =
                    crate::devices::discover_with_connections(&self.sysfs);
                let device = self.device_registry.resolve(&physical, &device_id)?;
                if self.onboard_write_pending(&device, &connections)? {
                    return Err(Error::Unavailable(
                        "Reconnect the mouse before selecting an onboard profile.".into(),
                    ));
                }
                if self.button_macros.contains_key(&device_id)
                    || self
                        .store
                        .button_diversions()?
                        .iter()
                        .any(|stored| stored.recovery.target().0 == device_id)
                    || self.script_input_route_matches(|device| device.id == device_id)?
                    || self
                        .profile_mappings
                        .has_pending_device(|device| device == device_id)
                {
                    return Err(Error::Unavailable("Restore active button mappings and stop device input subscriptions before choosing an onboard profile.".into()));
                }
                let current = self
                    .onboard_selections
                    .get(&device_id)
                    .is_some_and(|selection| {
                        selection.offer.approval == approval
                            && selection.matches(&connections, &device)
                            && selection.offer.slots.contains(&slot)
                    });
                if !current {
                    return Err(Error::Unavailable(
                        "Read onboard profiles again before choosing a slot.".into(),
                    ));
                }
                let now = Instant::now();
                let budget = crate::devices::onboard::SELECT_BUDGET;
                check_device_command_window(client_deadline, now, budget)?;
                let selection = self.onboard_selections.remove(&device_id).unwrap();
                self.onboard_writes.remove(&device_id);
                selection.select(&self.sysfs, &connections, &device, slot, now + budget)?;
                return Ok(Response::OnboardProfileSelected { device_id, slot });
            }
            request @ (Request::ApplyOnboardProfile { .. }
            | Request::SetOnboardProfileEnabled { .. }) => {
                use crate::devices::onboard::ProfileWrite;
                let (device_id, approval, slot, change) = match request {
                    Request::ApplyOnboardProfile {
                        device_id,
                        approval,
                        slot,
                        edits,
                        sensitivity,
                        name,
                        ..
                    } => (
                        device_id,
                        approval,
                        slot,
                        ProfileWrite::Settings {
                            buttons: edits,
                            sensitivity,
                            name,
                        },
                    ),
                    Request::SetOnboardProfileEnabled {
                        device_id,
                        approval,
                        slot,
                        enabled,
                        ..
                    } => (device_id, approval, slot, ProfileWrite::Enabled(enabled)),
                    _ => unreachable!(),
                };
                let enabled = match &change {
                    ProfileWrite::Enabled(value) => Some(*value),
                    _ => None,
                };
                let (physical, connections) =
                    crate::devices::discover_with_connections(&self.sysfs);
                let device = self.device_registry.resolve(&physical, &device_id)?;
                if self.onboard_write_pending(&device, &connections)? {
                    return Err(Error::Unavailable(
                        "Reconnect the mouse before writing another onboard draft.".into(),
                    ));
                }
                let write_offer = self
                    .onboard_writes
                    .get(&device_id)
                    .filter(|write| {
                        write.approval == approval && write.matches(&connections, &device)
                    })
                    .ok_or_else(|| {
                        Error::Unavailable(
                            "Read onboard profiles again before applying this draft.".into(),
                        )
                    })?;
                let changes_enabled_profile = enabled.is_some()
                    || matches!(
                        write_offer.edit_target(slot),
                        Some(
                            crate::devices::onboard::ProfileEditTarget::Enabled
                                | crate::devices::onboard::ProfileEditTarget::Active
                        )
                    );
                if changes_enabled_profile
                    && (self.button_macros.contains_key(&device_id)
                        || self
                            .store
                            .button_diversions()?
                            .iter()
                            .any(|stored| stored.recovery.target().0 == device_id)
                        || self.script_input_route_matches(|device| device.id == device_id)?
                        || self
                            .profile_mappings
                            .has_pending_device(|device| device == device_id))
                {
                    return Err(Error::Unavailable("Restore active button mappings and stop device input subscriptions before changing enabled onboard profiles.".into()));
                }
                let now = Instant::now();
                let budget = crate::devices::onboard::WRITE_BUDGET;
                check_device_command_window(client_deadline, now, budget)?;
                let write = self.onboard_writes.remove(&device_id).unwrap();
                self.onboard_selections.remove(&device_id);
                let outcome = write.write(
                    &self.sysfs,
                    &connections,
                    &device,
                    slot,
                    change,
                    crate::devices::onboard::WriteStart {
                        started_at: now,
                        reserve: || {
                            self.store.record_onboard_write(
                                &device_id,
                                &crate::store::OnboardWriteRecord {
                                    boot_id: boot_id()?,
                                    usb: write.usb_instance(),
                                },
                            )?;
                            Ok(())
                        },
                    },
                )?;
                if outcome == crate::devices::onboard::WriteOutcome::Verified {
                    self.store.clear_onboard_write(&device_id)?;
                }
                if let Some(enabled) = enabled {
                    return Ok(Response::OnboardProfileEnabled {
                        device_id,
                        slot,
                        enabled,
                    });
                }
                return Ok(Response::OnboardProfileApplied {
                    device_id,
                    slot,
                    outcome,
                });
            }
            Request::AssignmentControls { device_id, .. } => {
                let (physical, connections) =
                    crate::devices::discover_with_connections(&self.sysfs);
                let device = self.device_registry.resolve(&physical, &device_id)?;
                let inventory =
                    crate::devices::assignment_controls::read(&self.sysfs, &connections, &device)?;
                return Ok(Response::AssignmentControls {
                    device_id,
                    inventory,
                });
            }
            Request::AssignmentReporting {
                device_id,
                control_id,
                change,
                ..
            } => {
                if change.is_some() {
                    self.guard_manual_button_mappings(&device_id, [control_id])?;
                }
                let (physical, connections) =
                    crate::devices::discover_with_connections(&self.sysfs);
                let device = self.device_registry.resolve(&physical, &device_id)?;
                let mapping = crate::devices::assignment_controls::mapping(
                    &self.sysfs,
                    &connections,
                    &device,
                    control_id,
                    change,
                    &mut self.assignment_observation,
                )?;
                return Ok(Response::AssignmentReporting { device_id, mapping });
            }
            Request::ApplyButtonMappings {
                device_id,
                profile_id,
                expected_revision,
            } => {
                let profile = self.store.profile(profile_id)?;
                if profile.revision != expected_revision {
                    return Err(crate::store::StoreError::Conflict.into());
                }
                let mappings = profile.button_mappings.get(&device_id).ok_or_else(|| {
                    Error::Unavailable("This profile has no saved mappings for the device.".into())
                })?;
                self.guard_manual_button_mappings(&device_id, mappings.keys().copied())?;
                let (physical, connections) =
                    crate::devices::discover_with_connections(&self.sysfs);
                let device = self.device_registry.resolve(&physical, &device_id)?;
                self.assignment_observation = None;
                let report = crate::devices::assignment_controls::apply_saved_mappings(
                    &self.sysfs,
                    &connections,
                    &device,
                    mappings,
                )?;
                return Ok(Response::Applied(crate::protocol::AppliedDevice {
                    profile_id,
                    revision: profile.revision,
                    report,
                }));
            }
            Request::HeadsetMic {
                device_id, change, ..
            } => {
                let state =
                    self.headset_mic
                        .request(self.sysfs.clone(), device_id.clone(), change)?;
                return Ok(Response::HeadsetMic { device_id, state });
            }
            Request::WheelAxes { device_id, .. } => {
                let (devices, connections) = crate::devices::discover_with_connections(&self.sysfs);
                let sample =
                    self.wheel_inputs
                        .read(&self.sysfs, &devices, &connections, &device_id)?;
                return Ok(Response::WheelAxes { device_id, sample });
            }
            Request::WheelCombinedPedals {
                device_id,
                connection,
                change,
                ..
            } => {
                self.wheel_inputs.clear_combined_pedals(&device_id);
                let state = self.wheel_adjustment.combined_pedals(
                    self.sysfs.clone(),
                    device_id.clone(),
                    connection,
                    change,
                    client_deadline,
                )?;
                self.wheel_inputs
                    .remember_combined_pedals(&device_id, state);
                return Ok(Response::WheelCombinedPedals { device_id, state });
            }
            Request::WheelPedalCurve {
                device_id,
                axis,
                connection,
                change,
                ..
            } => {
                if change.is_none() && self.wheel_adjustment.active() {
                    return Ok(Response::WheelPedalCurveBusy {
                        device_id,
                        axis,
                        connection,
                    });
                }
                let state = self.wheel_adjustment.pedal_curve(
                    self.sysfs.clone(),
                    device_id.clone(),
                    axis,
                    connection,
                    change.map(|change| *change),
                    client_deadline,
                )?;
                return Ok(Response::WheelPedalCurve {
                    device_id,
                    axis,
                    state: state.map(Box::new),
                });
            }
            Request::WheelAccessory {
                device_id,
                connection,
                change,
                ..
            } => {
                let state = self.wheel_adjustment.accessory(
                    self.sysfs.clone(),
                    device_id.clone(),
                    connection,
                    change.map(|change| *change),
                    client_deadline,
                )?;
                return Ok(Response::WheelAccessory {
                    device_id,
                    state: Box::new(state),
                });
            }
            Request::CalibrateWheel {
                device_id,
                connection,
                ..
            } => {
                if self.profile_devices.owns_wheel_range(&device_id) {
                    return Err(Error::Unavailable(
                        "Close the application controlling the wheel range before calibrating."
                            .into(),
                    ));
                }
                self.wheel_adjustment.calibrate(
                    self.sysfs.clone(),
                    device_id.clone(),
                    connection,
                    client_deadline,
                )?;
                return Ok(Response::WheelCalibrated {
                    device_id,
                    connection,
                });
            }
            Request::WheelProfileNames {
                device_id, change, ..
            } => {
                let names = self.wheel_adjustment.profile_names(
                    self.sysfs.clone(),
                    device_id.clone(),
                    change,
                    client_deadline,
                )?;
                return Ok(Response::WheelProfileNames { device_id, names });
            }
            Request::AdjustWheel { device_id, change } => {
                use crate::devices::wheel::Adjustment;
                let profile_change = matches!(change, Adjustment::Profile(_));
                let conflicts_with_range = match change {
                    Adjustment::Range(_) => true,
                    Adjustment::Profile(change) => change.slot != 0,
                    _ => false,
                };
                // A wheel may have been switched to an onboard slot physically
                // during application-range ownership. Returning to desktop mode
                // lets the owner restore its saved range.
                if conflicts_with_range && self.profile_devices.owns_wheel_range(&device_id) {
                    let message =
                        "An application profile is controlling the steering range.".to_owned();
                    if profile_change {
                        return Ok(Response::WheelProfileChangeRejected { device_id, message });
                    }
                    return Err(Error::Unavailable(message));
                }
                let settings = if profile_change {
                    let deadline = Instant::now() + Duration::from_secs(2);
                    let deadline = client_deadline.map_or(deadline, |client| client.min(deadline));
                    let (result, writing) = self.wheel_adjustment.request_until(
                        self.sysfs.clone(),
                        device_id.clone(),
                        change,
                        deadline,
                    );
                    if writing || result.is_ok() {
                        self.wheel_inputs.clear_combined_pedals(&device_id);
                    }
                    match result {
                        Err(error) if !writing => {
                            return Ok(Response::WheelProfileChangeRejected {
                                device_id,
                                message: error.to_string(),
                            });
                        }
                        result => result?,
                    }
                } else if matches!(
                    change,
                    Adjustment::FilterPair(_)
                        | Adjustment::LightingEffect(_)
                        | Adjustment::LightingSlot(_)
                ) {
                    let deadline = Instant::now() + Duration::from_secs(6);
                    let deadline = client_deadline.map_or(deadline, |client| client.min(deadline));
                    self.wheel_adjustment
                        .request_until(self.sysfs.clone(), device_id.clone(), change, deadline)
                        .0?
                } else {
                    self.wheel_adjustment
                        .request(self.sysfs.clone(), device_id.clone(), change)?
                };
                return Ok(Response::WheelSettings {
                    device_id,
                    settings: Box::new(settings),
                });
            }
            Request::SetHostControl { device_id, enabled } => {
                self.onboard_selections.remove(&device_id);
                self.onboard_writes.remove(&device_id);
                let (physical, connections) =
                    crate::devices::discover_with_connections(&self.sysfs);
                let device = self.device_registry.resolve(&physical, &device_id)?;
                let check_connection = || {
                    connections.owns_hid(&self.sysfs, &device).then_some(()).ok_or_else(||
                    Error::HidDeviceChanged("The lighting device reconnected. Read its settings to confirm the control mode.")
                )
                };
                let address = device
                    .hidpp
                    .as_ref()
                    .ok_or_else(|| Error::Unavailable("No HID++ endpoint was discovered".into()))?;
                let hid_path = device
                    .hid_path
                    .clone()
                    .ok_or_else(|| Error::Unavailable("HID path is missing".into()))?;
                let connection = connections.observed_hid(&device).ok_or_else(|| {
                    Error::Unavailable("The lighting device reconnected. Read its settings to confirm the control mode.".into())
                })?;
                use crate::devices::hidpp_controls::RECONNECT_LIGHTING_DEVICE;
                check_device_command_window(client_deadline, Instant::now(), HOST_CONTROL_WINDOW)?;
                let boot_id = boot_id()?;
                let journal = lighting_journal::Journal::acquire(
                    &hid_path,
                    address.index,
                    &boot_id,
                    connection,
                )?;
                check_connection()?;
                let mut software_ids = journal.read()?;
                let forward_id = software_ids
                    .available(None)
                    .ok_or_else(|| Error::Unavailable(RECONNECT_LIGHTING_DEVICE.into()))?;
                // Until the command finishes, any forward or recovery ID could
                // have a reply pending if the daemon exits in the middle.
                let now = Instant::now();
                check_device_command_window(client_deadline, now, HOST_CONTROL_WINDOW)?;
                journal.write(software_ids.reserve_lighting())?;
                let mut switch_and_read = || -> Result<_> {
                    let now = Instant::now();
                    check_device_command_window(client_deadline, now, HOST_CONTROL_WINDOW)?;
                    let deadline = now + HOST_CONTROL_RECOVERY_CUTOFF;
                    let forward = crate::devices::registry::open_lighting_verified(
                        &self.sysfs,
                        &connections,
                        &device,
                        now + HOST_CONTROL_FORWARD_BUDGET,
                        forward_id,
                        &mut software_ids,
                        true,
                    )?;
                    let verified = forward.set_host_mode(
                        enabled,
                        Some(deadline),
                        &mut software_ids,
                        |software_id, ids| {
                            crate::devices::registry::open_lighting_verified(
                                &self.sysfs,
                                &connections,
                                &device,
                                deadline,
                                software_id,
                                ids,
                                true,
                            )
                        },
                        |client| {
                            check_connection()?;
                            crate::devices::registry::verify_identity(client, address)?;
                            check_connection()
                        },
                    )?;
                    let refresh = (|| {
                        let software_id = software_ids
                            .available(None)
                            .ok_or_else(|| Error::Unavailable(RECONNECT_LIGHTING_DEVICE.into()))?;
                        let client = crate::devices::registry::open_lighting_verified(
                            &self.sysfs,
                            &connections,
                            &device,
                            deadline,
                            software_id,
                            &mut software_ids,
                            true,
                        )?;
                        let entries = crate::devices::registry::read_tracked_device(
                            client, &device, true, &mut software_ids
                        )?;
                        check_connection()?;
                        Ok(entries)
                    })().map_err(|error: Error| {
                        let outcome = if verified {
                            "The control mode was verified."
                        } else {
                            "The device acknowledged the change. Lighting ownership remains unverified."
                        };
                        Error::Unavailable(format!(
                            "{outcome} The settings refresh failed: {error}. Read live settings to refresh available controls."
                        ))
                    })?;
                    Ok((refresh, verified))
                };
                let result = switch_and_read();
                if let Err(connection_error) = check_connection() {
                    return Err(match result {
                        Err(command_error) => {
                            Error::Unavailable(format!("{command_error}\n{connection_error}"))
                        }
                        Ok(_) => connection_error,
                    });
                }
                let (entries, verified) = journal.finish_control(software_ids, result)?;
                drop(journal);
                for entry in &entries {
                    self.device_registry.observe_endpoint(entry.clone());
                }
                return Ok(if verified {
                    Response::HidppStates(entries)
                } else {
                    Response::LightingControlAcknowledged(entries)
                });
            }
            Request::AuthorizeMacroText => self.keyboard_portal.authorize()?,
            Request::RevokeMacroText => {
                self.keyboard_portal.revoke();
                self.stop_portal_macros()?;
            }
            Request::ArmButtonMacro {
                id,
                device_id,
                control_id,
                proof,
            } => {
                self.arm_button_macro(id, &device_id, control_id, proof)?;
                return Ok(Response::Message(
                    "Button macro armed. Use Stop playback to restore the button.".into(),
                ));
            }
            Request::RunMacro {
                id,
                expected_revision,
            } => {
                if !self.button_macros.is_empty() {
                    return Err(Error::Unavailable(
                        "Stop the armed button macro before running a macro manually".into(),
                    ));
                }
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
                let definition = self.saved_macro(id)?;
                if expected_revision.is_some_and(|revision| definition.revision != revision) {
                    return Err(Error::Unavailable(
                        "The saved macro changed before playback. Review it and try again.".into(),
                    ));
                }
                self.validate_playback_steps(&definition, true)?;
                self.script_queue.clear();
                self.start_macro(definition, Arc::new(AtomicBool::new(false)))?;
                return Ok(Response::Message(
                    "Macro queued; playback status appears in the macro editor".into(),
                ));
            }
            Request::StartMicrophone {
                source,
                profile_id,
                device_id,
                expected_revision,
            } => {
                self.voice_status();
                if self.voice_job.is_some() {
                    return Err(Error::Unavailable(
                        "Stop the running microphone processor first".into(),
                    ));
                }
                self.read_voice_recovery();
                if self.voice_cleanup_pending() {
                    return Err(Error::Unavailable(
                        "Choose Stop microphone to finish verifying the previous cleanup before starting again.".into(),
                    ));
                }
                let config = Self::microphone_settings(
                    &self.store,
                    profile_id,
                    &device_id,
                    expected_revision,
                )?;
                let job = match crate::voice::SessionJob::start_verified(
                    &self.state_dir,
                    source.name(),
                    &config,
                    &self.audio_helper,
                    |rows| source.verify(&self.sysfs, &device_id, rows),
                    &mut self.voice_cleanup,
                ) {
                    Ok(job) => job,
                    Err(error) => {
                        self.read_voice_recovery();
                        if !self.voice_cleanup_pending() {
                            return Err(error);
                        }
                        let message = format!("{error}. Microphone cleanup could not be verified.");
                        self.last_voice_status = crate::voice::VoiceStatus {
                            input: source.name().into(),
                            output: source.name().into(),
                            phase: "Failed".into(),
                            in_place: true,
                            error: Some(message.clone()),
                            ..Default::default()
                        };
                        return Err(Error::Unavailable(message));
                    }
                };
                self.last_voice_status = job.status();
                self.voice_job = Some(job);
                self.voice_binding = Some(VoiceBinding {
                    profile: crate::voice::VoiceProfile {
                        id: profile_id,
                        revision: expected_revision,
                    },
                    device_id,
                    automatic_source_serial: source.automatic_serial(),
                    selected_source_serial: source.selected_serial(),
                });
            }
            Request::RestartMicrophone {
                source,
                profile_id,
                device_id,
                expected_revision,
            } => {
                self.voice_status();
                let job = self.voice_job.as_mut().ok_or_else(|| {
                    Error::Unavailable(
                        "Microphone processing is no longer running; start it first".into(),
                    )
                })?;
                let config = Self::microphone_settings(
                    &self.store,
                    profile_id,
                    &device_id,
                    expected_revision,
                )?;
                job.restart_verified(source.name(), &config, |rows| {
                    source.verify(&self.sysfs, &device_id, rows)
                })?;
                self.last_voice_status = job.status();
                self.voice_binding = Some(VoiceBinding {
                    profile: crate::voice::VoiceProfile {
                        id: profile_id,
                        revision: expected_revision,
                    },
                    device_id,
                    automatic_source_serial: source.automatic_serial(),
                    selected_source_serial: source.selected_serial(),
                });
                let mut status = self.last_voice_status.clone();
                self.describe_voice_settings(&mut status, None);
                return Ok(Response::MicrophoneRestarted(status));
            }
            Request::StopMicrophone => {
                self.stop_voice();
                return Ok(Response::MicrophoneStatus(self.microphone_status()?));
            }
            Request::StartPlaybackEq {
                sink,
                expected_output,
                profile_id,
                device_id,
                expected_revision,
                surround_output,
            } => {
                let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
                let (mut config, owner) =
                    self.playback_settings(profile_id, &device_id, expected_revision)?;
                config.surround_output = surround_output;
                let previous = self.playback_status();
                if self.playback_job.is_some() {
                    return Err(Error::Unavailable(
                        "Stop the running playback EQ first".into(),
                    ));
                }
                if previous.phase == "Failed" {
                    return Err(Error::Unavailable(
                        "Stop EQ to finish cleanup before starting again.".into(),
                    ));
                }
                let (physical, connections) =
                    crate::devices::discover_with_connections(&self.sysfs);
                let devices = self.device_registry.devices(&physical);
                let mut candidates = devices.iter().filter(|device| {
                    device.id == device_id && crate::audio_device::playback_kind(&device.kind)
                });
                let device = candidates
                    .next()
                    .filter(|_| candidates.next().is_none())
                    .ok_or_else(|| {
                        Error::Unavailable(
                            "Selected audio output device is disconnected or ambiguous".into(),
                        )
                    })?;
                if config.layout != crate::model::PlaybackLayout::Stereo && device.kind != "HEADSET"
                {
                    return Err(Error::Unavailable(
                        "Surround playback requires a headset.".into(),
                    ));
                }
                let preflight_end = (std::time::Instant::now() + std::time::Duration::from_secs(2))
                    .min(deadline - std::time::Duration::from_millis(1100));
                let inventory =
                    crate::audio::pactl_until(&["--format=json", "list", "sinks"], preflight_end)?;
                let target = crate::playback::target::OutputTarget::from_pactl(&inventory, &sink)?;
                if target.identity() != expected_output {
                    return Err(Error::Unavailable(
                        "The selected audio output changed. Review the current output and try again.".into(),
                    ));
                }
                let rows: Vec<serde_json::Value> = serde_json::from_slice(&inventory)?;
                let selected = rows
                    .iter()
                    .find(|row| row["name"].as_str() == Some(sink.as_str()))
                    .ok_or_else(|| {
                        Error::Unavailable("Selected audio output disappeared".into())
                    })?;
                if crate::audio_device::sink_owner(&self.sysfs, &devices, &connections, selected)
                    .as_deref()
                    != Some(device_id.as_str())
                {
                    return Err(Error::Unavailable("This audio output is not associated with the selected device; refresh its audio profile".into()));
                }
                let mut pending_stereo = None;
                let job = match crate::playback::PlaybackJob::start_with_target_until(
                    &self.state_dir,
                    target,
                    config,
                    owner.clone(),
                    &self.audio_helper,
                    deadline,
                    &mut pending_stereo,
                ) {
                    Ok(job) => job,
                    Err(error) => {
                        self.playback_stereo_cleanup = pending_stereo;
                        // A failed start can leave an export awaiting confirmed
                        // cleanup. Keep the error visible and allow explicit
                        // Stop to retry recovery even though no job was returned.
                        self.last_playback_status = crate::playback::PlaybackStatus {
                            phase: "Failed".into(),
                            owner: Some(owner),
                            gains: config.gains,
                            levels: config.levels,
                            room: config.room,
                            stereo_presentation: config.stereo_presentation,
                            layout: config.layout,
                            error: Some(error.to_string()),
                            ..Default::default()
                        };
                        return Err(error);
                    }
                };
                self.last_playback_status = job.status();
                self.playback_job = Some(job);
                return Ok(Response::Playback(self.last_playback_status.clone()));
            }
            Request::UpdatePlaybackEq {
                profile_id,
                device_id,
                expected_revision,
            } => {
                let (config, owner) =
                    self.playback_settings(profile_id, &device_id, expected_revision)?;
                self.playback_status();
                let job = self.playback_job.as_mut().ok_or_else(|| {
                    Error::Unavailable("Playback EQ is no longer running; start it first".into())
                })?;
                let active = job.status();
                if active.owner.as_ref().is_none_or(|current| {
                    current.profile_id != owner.profile_id || current.device_id != owner.device_id
                }) {
                    return Err(Error::Unavailable(
                        "Stop playback EQ before changing its running owner".into(),
                    ));
                }
                if active.layout != config.layout {
                    return Err(Error::Unavailable(
                        "Stop playback and start again to change its format.".into(),
                    ));
                }
                job.update(config.mix(), owner.revision)?;
                self.last_playback_status = job.status();
                return Ok(Response::Playback(self.last_playback_status.clone()));
            }
            Request::StopPlaybackEq => {
                self.stop_playback();
                return Ok(Response::Playback(self.last_playback_status.clone()));
            }

            Request::CancelMacro => {
                let paused = self.pause_profile_buttons();
                self.stop_button_macro()?;
                paused?;
                return Ok(Response::Message(
                    "Macro stopped; key cleanup completed".into(),
                ));
            }
        }
        Ok(Response::Snapshot(Box::new(self.snapshot()?)))
    }
    fn resolve_profile_button_device(
        &mut self,
        physical: &[crate::devices::Device],
        connections: &crate::devices::Connections,
        device_id: &str,
    ) -> Result<crate::devices::Device> {
        let device = self
            .device_registry
            .resolve_profile_endpoint(physical, device_id)?;
        if device.kind != "UNKNOWN" {
            return Ok(device);
        }
        let endpoint = self
            .read_hidpp_current(
                connections,
                &device,
                Instant::now() + PROFILE_BUTTON_DISCOVERY_BUDGET,
                HidppRead::Profile,
            )?
            .into_iter()
            .find(|reply| reply.device.id == device_id)
            .ok_or_else(|| Error::Unavailable("The saved receiver unit is missing".into()))?;
        let device = endpoint.device.clone();
        self.device_registry.observe_endpoint(endpoint);
        Ok(device)
    }

    fn record_receiver_protocol(
        &mut self,
        entries: &[crate::devices::registry::ProbedDevice],
        connections: &crate::devices::Connections,
    ) {
        for entry in entries.iter().filter(|entry| entry.state.pairing.is_some()) {
            if let Ok(receiver) = crate::devices::pairing::ModernReceiverConnection::observe(
                &self.sysfs,
                connections,
                &entry.device,
            ) {
                self.pairing
                    .record_modern(entry.device.id.clone(), receiver, connections);
            } else {
                self.pairing.invalidate_legacy_approval(&entry.device.id);
            }
        }
    }

    fn read_hidpp_current(
        &self,
        connections: &crate::devices::Connections,
        device: &crate::devices::Device,
        deadline: Instant,
        read: HidppRead,
    ) -> Result<Vec<crate::devices::registry::ProbedDevice>> {
        use crate::devices::registry;
        let Some(address) = device
            .hidpp
            .as_ref()
            .filter(|address| address.parent_id.is_some() && address.identity.is_some())
        else {
            let mut entries = registry::probe_until(device, deadline)?;
            if entries.iter().any(|entry| entry.state.pairing.is_some())
                && !connections.owns_hid(&self.sysfs, device)
            {
                return Err(Error::Unavailable(
                    "USB receiver changed during the read".into(),
                ));
            }
            if let Some(index) = entries
                .iter()
                .position(|entry| entry.state.pairing.is_some())
            {
                let responding = entries
                    .iter()
                    .filter_map(|entry| {
                        let address = entry.device.hidpp.as_ref()?;
                        (address.parent_id.as_ref() == Some(&device.id)).then_some(address.index)
                    })
                    .collect::<Vec<_>>();
                let receiver = entries[index].device.clone();
                match crate::devices::pairing::read_observed_slots(
                    &self.sysfs,
                    connections,
                    &receiver,
                    &responding,
                    deadline,
                ) {
                    Ok(slots) => {
                        // All previously responding slots were considered by the
                        // inventory. Only an explicit removal notice can exclude one.
                        let removed = responding
                            .iter()
                            .copied()
                            .filter(|index| !slots.iter().any(|slot| slot.slot == *index))
                            .collect::<Vec<_>>();
                        // A stored pairing can be asleep. Only report an extra
                        // Gear endpoint after its own identity-bound read succeeds.
                        for slot in slots.iter().filter(|slot| (7..=0xfe).contains(&slot.slot)) {
                            if Instant::now() >= deadline {
                                break;
                            }
                            if let Ok(entry) = registry::probe_announced_slot(
                                &self.sysfs,
                                connections,
                                &receiver,
                                slot.slot,
                                deadline,
                            ) {
                                entries.push(entry);
                            }
                        }
                        entries[index].state.pairing_inventory = Some(slots);
                        entries.retain(|entry| {
                            !entry.device.hidpp.as_ref().is_some_and(|address| {
                                address.parent_id.as_ref() == Some(&device.id)
                                    && removed.contains(&address.index)
                            })
                        });
                    }
                    Err(error) => entries[index]
                        .state
                        .diagnostics
                        .push(format!("Pairing inventory: {error}")),
                }
                if !connections.owns_hid(&self.sysfs, device) {
                    return Err(Error::Unavailable(
                        "USB receiver changed during the read".into(),
                    ));
                }
            }
            return Ok(entries);
        };
        let check_connection = || {
            connections
                .owns_hid(&self.sysfs, device)
                .then_some(())
                .ok_or_else(|| {
                    Error::Unavailable("HID interface changed. Read the device again.".into())
                })
        };
        let endpoint = device
            .hid_path
            .as_deref()
            .ok_or_else(|| Error::Unavailable("HID path is missing".into()))?;
        let observed = connections.observed_hid(device).ok_or_else(|| {
            Error::Unavailable("HID interface changed. Read the device again.".into())
        })?;
        let boot = boot_id()?;
        let journal = lighting_journal::Journal::acquire(endpoint, address.index, &boot, observed)?;
        check_connection()?;
        let mut ids = journal.read()?;
        let id = match read {
            HidppRead::Manual => ids.available(None).ok_or_else(|| {
                Error::Unavailable(
                    "Reconnect the USB receiver, then read the paired device again.".into(),
                )
            }),
            HidppRead::Automatic | HidppRead::Profile | HidppRead::Refresh => ids
                .available_background()
                .ok_or(Error::BackgroundHidppPaused),
        }?;
        let mut in_flight = ids;
        in_flight.retire(id);
        journal.write(in_flight)?;
        let result = registry::open_lighting_verified(
            &self.sysfs,
            connections,
            device,
            deadline,
            id,
            &mut ids,
            matches!(read, HidppRead::Automatic | HidppRead::Manual),
        )
        .and_then(|client| {
            registry::read_tracked_device(
                client,
                device,
                !matches!(read, HidppRead::Profile),
                &mut ids,
            )
        });
        check_connection()?;
        journal.write(ids)?;
        result
    }

    fn start_firmware_check(
        &mut self,
        stream: UnixStream,
        id: u64,
        version: u32,
        device_id: &str,
    ) -> Result<()> {
        let mut start = || {
            if self.firmware_install.active() {
                return Err(Error::Unavailable(
                    "A firmware installation is running".into(),
                ));
            }
            if self.firmware_check.is_some() {
                return Err(Error::Unavailable(
                    "A firmware update check is already running.".into(),
                ));
            }
            self.firmware_install.invalidate(device_id);
            self.firmware_install.clear_result(device_id);
            let (physical, connections) = crate::devices::discover_with_connections(&self.sysfs);
            let device = self.device_registry.resolve(&physical, device_id)?;
            let sysfs = self.sysfs.clone();
            let (send, receive) = mpsc::sync_channel(1);
            std::thread::Builder::new()
                .name("firmware-lookup".into())
                .spawn(move || {
                    let result =
                        crate::devices::firmware::updates::check(&sysfs, &connections, &device);
                    let _ = send.send(result.map(|updates| (device, connections, updates)));
                })?;
            Ok(receive)
        };
        match start() {
            Ok(result) => {
                self.firmware_check = Some(PendingFirmwareCheck {
                    reply: Some((stream, id, version)),
                    result,
                    expires: Instant::now() + Duration::from_secs(7),
                });
                Ok(())
            }
            Err(error) => self.send_reply(stream, id, version, Err(error)),
        }
    }

    fn poll_firmware_check(&mut self) -> Result<()> {
        // The bus may stall before method timeouts start. Release the caller
        // within its deadline and retain one worker until it returns.
        if let Some(pending) = &mut self.firmware_check
            && Instant::now() >= pending.expires
            && let Some((stream, id, version)) = pending.reply.take()
        {
            self.send_reply(stream, id, version, Err(Error::Timeout))?;
        }
        let Some(pending) = &self.firmware_check else {
            return Ok(());
        };
        let result = match pending.result.try_recv() {
            Ok(result) => result,
            Err(mpsc::TryRecvError::Disconnected) => Err(Error::Unavailable(
                "The firmware update check ended early.".into(),
            )),
            Err(mpsc::TryRecvError::Empty) => return Ok(()),
        };
        if let Some((stream, id, version)) = self.firmware_check.take().unwrap().reply {
            let outcome = result.and_then(|(device, connections, checked)| {
                let updates = crate::devices::firmware::updates::verify_result(
                    &self.sysfs,
                    &connections,
                    &device,
                    checked.updates,
                )?;
                let device_id = device.id.clone();
                let approval = self.firmware_install.approve(
                    &self.sysfs,
                    device,
                    connections,
                    &updates,
                    checked.selected,
                );
                Ok(Response::FirmwareUpdates {
                    device_id,
                    updates,
                    approval,
                })
            });
            self.send_reply(stream, id, version, outcome)?;
        }
        Ok(())
    }

    fn poll_wheel_read(&mut self) -> Result<()> {
        use crate::devices::wheel::ReadResult;
        let Some(pending) = &mut self.wheel_read else {
            return Ok(());
        };
        let result = match pending.result.try_recv() {
            Ok(result) => {
                self.wheel_adjustment.finish_read();
                result
            }
            Err(mpsc::TryRecvError::Disconnected) => {
                self.wheel_adjustment.abandon_read();
                Err(Error::Unavailable(
                    "The wheel settings read ended early.".into(),
                ))
            }
            Err(mpsc::TryRecvError::Empty) => {
                if Instant::now() >= pending.expires
                    && let Some((stream, id, version)) = pending.reply.take()
                {
                    self.send_reply(stream, id, version, Err(Error::Timeout))?;
                }
                // The caller's deadline does not release the driver worker.
                return Ok(());
            }
        };
        let pending = self.wheel_read.take().expect("pending wheel read");
        let Some((stream, id, version)) = pending.reply else {
            return Ok(());
        };
        let response = result.map(|reading| match reading {
            ReadResult::Pedal { axis, state } => Response::WheelPedalCurve {
                device_id: pending.device_id,
                axis,
                state: state.map(Box::new),
            },
            ReadResult::Accessory(state) => Response::WheelAccessory {
                device_id: pending.device_id,
                state: Box::new(state),
            },
        });
        self.send_reply(stream, id, version, response)
    }

    fn start_wheel_read(
        &mut self,
        reply: (UnixStream, u64, u32),
        device_id: String,
        kind: crate::devices::wheel::ReadKind,
        deadline: Option<Instant>,
    ) -> Result<()> {
        use crate::devices::wheel::ReadKind;
        let (stream, id, version) = reply;
        self.firmware_install.poll();
        let result = if self.firmware_install.active() {
            Err(Error::Unavailable(
                "A firmware installation is running. Keep the device connected until it finishes."
                    .into(),
            ))
        } else if self.pairing.blocks(&device_id) {
            Err(Error::Unavailable(
                "Finish pairing before using other controls on this receiver".into(),
            ))
        } else if self.wheel_read.is_some() || self.wheel_adjustment.active() {
            let response = match kind {
                ReadKind::Pedal { axis, connection } => Response::WheelPedalCurveBusy {
                    device_id,
                    axis,
                    connection,
                },
                ReadKind::Accessory { connection } => Response::WheelAccessoryBusy {
                    device_id,
                    connection,
                },
            };
            return self.send_reply(stream, id, version, Ok(response));
        } else {
            self.wheel_adjustment
                .start_read(self.sysfs.clone(), device_id.clone(), kind, deadline)
        };
        match result {
            Ok((result, expires)) => {
                self.wheel_read = Some(PendingWheelRead {
                    reply: Some((stream, id, version)),
                    device_id,
                    result,
                    expires,
                });
                Ok(())
            }
            Err(error) => self.send_reply(stream, id, version, Err(error)),
        }
    }

    fn handle_request(&mut self, stream: UnixStream, message: Result<Vec<u8>>) -> Result<()> {
        let mut id = 0;
        let mut response_version = VERSION;
        let request = (|| {
            let bytes = message?;
            let wire: WireRequest = serde_json::from_slice(&bytes)?;
            id = wire.id;
            let bootstrap = wire.version == 1 && wire.request.is_bootstrap();
            if wire.version != VERSION && !bootstrap {
                return Err(Error::Protocol("Unsupported protocol version".into()));
            }
            response_version = wire.version;
            if !bootstrap && wire.client_version.as_deref() != Some(BUILD_VERSION) {
                return Err(Error::ServiceBuild {
                    protocol_version: VERSION,
                    build_version: Some(BUILD_VERSION.into()),
                });
            }
            let deadline = wire.dispatch_deadline()?;
            Ok((wire.request, deadline))
        })();
        match request {
            Ok((Request::FirmwareUpdates { device_id, .. }, _)) => {
                self.start_firmware_check(stream, id, response_version, &device_id)
            }
            Ok((
                Request::WheelPedalCurve {
                    device_id,
                    axis,
                    connection,
                    change: None,
                    ..
                },
                deadline,
            )) => self.start_wheel_read(
                (stream, id, response_version),
                device_id,
                crate::devices::wheel::ReadKind::Pedal { axis, connection },
                deadline,
            ),
            Ok((
                Request::WheelAccessory {
                    device_id,
                    connection,
                    change: None,
                    ..
                },
                deadline,
            )) => self.start_wheel_read(
                (stream, id, response_version),
                device_id,
                crate::devices::wheel::ReadKind::Accessory { connection },
                deadline,
            ),
            Ok((request, deadline)) => {
                let result = self.dispatch_until(request, deadline);
                self.send_reply(stream, id, response_version, result)
            }
            Err(error) => self.send_reply(stream, id, response_version, Err(error)),
        }
    }

    fn send_reply(
        &mut self,
        stream: UnixStream,
        id: u64,
        response_version: u32,
        result: Result<Response>,
    ) -> Result<()> {
        let mut response = WireResponse {
            service_version: Some(BUILD_VERSION.into()),
            version: response_version,
            id,
            result: result.map_err(|e: Error| RemoteError {
                kind: match e {
                    Error::ServiceBuild { .. } => "build_mismatch",
                    Error::HeadsetOffline => RemoteError::HEADSET_OFFLINE,
                    _ => "request_failed",
                }
                .into(),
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
        body.push(b'\n');
        let mut reply = ReplyFrame::new(stream, body)?;
        if self.shutdown_requested {
            // Complete the shutdown acknowledgement before tearing down the service.
            return reply.finish_shutdown();
        }
        if !matches!(reply.send()?, WriteProgress::Complete) {
            self.replies.push_back(reply);
        }
        Ok(())
    }

    fn flush_replies(&mut self) -> bool {
        let mut progressed = false;
        for _ in 0..self.replies.len() {
            let mut reply = self.replies.pop_front().expect("pending reply");
            match reply.send() {
                Ok(WriteProgress::Waiting) => self.replies.push_back(reply),
                Ok(WriteProgress::Partial) => {
                    self.replies.push_back(reply);
                    progressed = true;
                }
                Ok(WriteProgress::Complete) => progressed = true,
                Err(error) => {
                    eprintln!("Service reply: {error}");
                    progressed = true;
                }
            }
        }
        progressed
    }
}
pub(crate) fn boot_id() -> Result<String> {
    let value = fs::read_to_string("/proc/sys/kernel/random/boot_id")?;
    let id = uuid::Uuid::parse_str(value.trim())
        .map_err(|_| Error::Protocol("Invalid Linux boot identity".into()))?;
    Ok(id.to_string())
}

fn check_device_command_window(
    client_deadline: Option<Instant>,
    now: Instant,
    needed: Duration,
) -> Result<()> {
    // In-process callers already own the service thread. Socket callers must
    // still have their full window after discovery and identity resolution.
    if client_deadline.is_some_and(|deadline| deadline.saturating_duration_since(now) < needed) {
        return Err(Error::Timeout);
    }
    Ok(())
}

impl Drop for Service {
    fn drop(&mut self) {
        self.pairing.stop();
        self.profile_script.replace(None);
        self.stop_script_macro();
        self.stop_profile_script_inputs();
        let _ = self.stop_button_macro();
        self.keyboard_portal.revoke();
        self.release_profile_mappings(Instant::now() + Duration::from_secs(2));
        let _ = self.camera_controls.shutdown();
        // Keep the service lock until every preview owner is actually reaped.
        self.previews.shutdown();
        self.stop_playback();
        self.stop_voice();
        let _ = fs::remove_file(self.state_dir.join("service.sock"));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::client::read_message;
    use std::io::BufReader;
    use std::{
        io::{BufRead, Write},
        process::{Child, Command, Stdio},
    };

    #[test]
    fn unrelated_onboard_reads_keep_connection_bound_resolved_approvals() {
        use crate::devices::{
            Connections, Device, HidConnection,
            hidpp::ReportSupport,
            hidpp_controls::HidppState,
            onboard::{Backup, ProfileSector, SelectionObservation, WriteObservation},
            registry::{HidppAddress, ProbedDevice, endpoint_device},
        };
        let root = tempfile::tempdir().unwrap();
        let sysfs = root.path().join("sys");
        let mut connections = Connections::default();
        let mut fixture = |id: &str, model: &str, product: &str, kind: &str| {
            let usb = sysfs.join("devices").join(id);
            let endpoint = usb.join("hid");
            fs::create_dir_all(&endpoint).unwrap();
            fs::write(usb.join("idVendor"), "046d\n").unwrap();
            fs::write(usb.join("idProduct"), format!("{product}\n")).unwrap();
            fs::write(usb.join("busnum"), "1\n").unwrap();
            fs::write(usb.join("devnum"), "2\n").unwrap();
            fs::write(
                endpoint.join("uevent"),
                format!("HID_ID=0003:0000046D:0000{}\n", product.to_uppercase()),
            )
            .unwrap();
            let path = PathBuf::from(format!("/dev/fixture-{id}"));
            connections.insert(
                path.clone(),
                id.into(),
                HidConnection::read(&sysfs, &endpoint).unwrap(),
            );
            Device {
                id: id.into(),
                model_id: model.into(),
                name: id.into(),
                kind: kind.into(),
                usb_id: format!("046d:{product}"),
                hid_path: Some(path),
                capabilities: vec![],
                status: String::new(),
                battery: None,
                hidpp: Some(HidppAddress {
                    index: 255,
                    bluetooth: false,
                    reports: ReportSupport {
                        short: true,
                        long: true,
                        very_long: false,
                    },
                    parent_id: None,
                    identity: None,
                }),
            }
        };
        let wired = fixture("wired", "pro_x_2_wireless_mouse", "c09b", "MOUSE");
        let receiver = fixture("receiver", "", "c547", "RECEIVER");
        let exe = std::env::current_exe().unwrap();
        let mut service =
            Service::bind_with_platform(&root.path().join("state"), exe.clone(), &exe, &sysfs)
                .unwrap();
        let state = HidppState {
            identity: Some("0102030405060708090a".into()),
            ..Default::default()
        };
        let resolved = endpoint_device(&wired, 255, &state);
        let child = endpoint_device(&receiver, 2, &state);
        for device in [&resolved, &child] {
            service.device_registry.observe_endpoint(ProbedDevice {
                device: device.clone(),
                state: state.clone(),
            });
        }
        let backup = Backup {
            schema_version: 1,
            model_id: wired.model_id.clone(),
            usb_id: wired.usb_id.clone(),
            memory_model: 1,
            profile_format: 7,
            macro_format: 1,
            sector_size: 255,
            selected_slot: Some(1),
            onboard_mode: None,
            scalar_limits: None,
            directory_hex: String::new(),
            profiles: (1..=2)
                .map(|slot| ProfileSector {
                    slot,
                    address: u16::from(slot),
                    flag: 1,
                    data_hex: String::new(),
                    g_shift: None,
                })
                .collect(),
        };
        let write = WriteObservation::new(&connections, &resolved, &backup).unwrap();
        let approval = write.approval;
        service.onboard_writes.insert(resolved.id.clone(), write);
        for device in [&resolved, &child] {
            let selection = SelectionObservation::new(&connections, device, &backup).unwrap();
            service
                .onboard_selections
                .insert(device.id.clone(), selection);
        }
        let wired_selection = service.onboard_selections[&resolved.id].offer.approval;
        let child_selection = service.onboard_selections[&child.id].offer.approval;
        let physical = [wired.clone(), receiver.clone()];
        service.retain_onboard_approvals(&physical, &connections, "other");
        assert_eq!(service.onboard_writes[&resolved.id].approval, approval);
        assert_eq!(
            service.onboard_selections[&resolved.id].offer.approval,
            wired_selection
        );
        assert_eq!(
            service.onboard_selections[&child.id].offer.approval,
            child_selection
        );
        let replacement = HidppState {
            identity: Some("1112131415161718191a".into()),
            ..Default::default()
        };
        service.device_registry.observe_endpoint(ProbedDevice {
            device: endpoint_device(&receiver, 2, &replacement),
            state: replacement,
        });
        service.retain_onboard_approvals(&physical, &connections, "other");
        assert!(!service.onboard_selections.contains_key(&child.id));
        assert_eq!(service.onboard_writes[&resolved.id].approval, approval);
        service.retain_onboard_approvals(&physical, &connections, &resolved.id);
        assert!(service.onboard_writes.is_empty());
        assert!(service.onboard_selections.is_empty());
    }

    #[test]
    fn pending_lua_abort_does_not_start_a_finished_macros_queued_repeat() {
        let fixture = tempfile::tempdir().unwrap();
        let sysfs = fixture.path().join("sys");
        fs::create_dir(&sysfs).unwrap();
        let exe = std::env::current_exe().unwrap();
        let mut service =
            Service::bind_with_platform(&fixture.path().join("state"), exe.clone(), &exe, &sysfs)
                .unwrap();
        let mut definition = crate::model::MacroDefinition::new("Queued delay");
        definition.steps = vec![crate::model::MacroStep::Delay(1000)];
        service.store.save_macro(&definition).unwrap();
        service.script_queue.push_back(definition);
        service.dispatch_script_commands(vec![crate::profile_script::ScriptOutput::AbortMacro]);
        assert!(service.script_queue.is_empty());
        assert!(service.macro_job.is_none());
        assert!(service.macro_status.is_none());
    }

    #[test]
    fn named_script_repeats_are_bounded_and_revision_checked_in_order() {
        let fixture = tempfile::tempdir().unwrap();
        let sysfs = fixture.path().join("sys");
        fs::create_dir(&sysfs).unwrap();
        let exe = std::env::current_exe().unwrap();
        let mut service =
            Service::bind_with_platform(&fixture.path().join("state"), exe.clone(), &exe, &sysfs)
                .unwrap();
        let mut definition = crate::model::MacroDefinition::new("Repeat");
        definition.steps = vec![crate::model::MacroStep::Delay(100)];
        service.store.save_macro(&definition).unwrap();
        service.profile_script.replace(Some((
            uuid::Uuid::new_v4(),
            &crate::model::ProfileScript {
                source: String::new(),
                enabled: true,
                gaming_keyboard: None,
                gaming_mouse: None,
            },
        )));
        assert!(service.play_named_script_macro("repeat").is_err());
        for _ in 0..9 {
            service.play_named_script_macro("Repeat").unwrap();
        }
        assert_eq!(service.script_queue.len(), 8);
        assert!(
            service
                .play_named_script_macro("Repeat")
                .unwrap_err()
                .to_string()
                .contains("queue is full")
        );
        for remaining in (0..=8).rev() {
            assert_eq!(service.script_queue.len(), remaining);
            let (_, job) = service.macro_job.take().expect("queued macro started");
            service.finish_macro(job).unwrap();
            assert!(
                service
                    .macro_status
                    .as_deref()
                    .unwrap()
                    .contains("Macro completed")
            );
            service.play_next_script_macro();
        }
        assert!(service.macro_job.is_none());
        service.play_named_script_macro("Repeat").unwrap();
        service.play_named_script_macro("Repeat").unwrap();
        let mut changed = service.store.macro_by_id(definition.id).unwrap();
        changed.steps = vec![crate::model::MacroStep::Delay(200)];
        service.store.save_macro(&changed).unwrap();
        let (_, job) = service.macro_job.take().unwrap();
        service.finish_macro(job).unwrap();
        service.play_next_script_macro();
        assert!(service.macro_job.is_none());
        assert!(service.script_queue.is_empty());
        assert!(
            service
                .profile_script
                .status
                .as_ref()
                .unwrap()
                .error
                .as_deref()
                .unwrap()
                .contains("changed before playback")
        );
        // A stale queued repeat would report a revision error if replayed by
        // the PlayMacro command before the following abort.
        service.profile_script.status.as_mut().unwrap().error = None;
        service.script_queue.push_back(definition);
        service.dispatch_script_commands(vec![
            crate::profile_script::ScriptOutput::PlayMacro("Repeat".into()),
            crate::profile_script::ScriptOutput::AbortMacro,
        ]);
        assert!(service.script_queue.is_empty());
        assert!(service.macro_job.is_none());
        assert!(
            service
                .profile_script
                .status
                .as_ref()
                .unwrap()
                .error
                .is_none()
        );
        let mut duplicate = crate::model::MacroDefinition::new("Repeat");
        duplicate.steps = vec![crate::model::MacroStep::Delay(10)];
        service.store.save_macro(&duplicate).unwrap();
        assert!(
            service
                .play_named_script_macro("Repeat")
                .unwrap_err()
                .to_string()
                .contains("No unique")
        );
    }

    #[test]
    fn expired_firmware_check_closes_its_reply_but_owns_the_slot_until_completion() {
        let fixture = tempfile::tempdir().unwrap();
        let sysfs = fixture.path().join("sys");
        fs::create_dir(&sysfs).unwrap();
        let exe = std::env::current_exe().unwrap();
        let mut service =
            Service::bind_with_platform(&fixture.path().join("state"), exe.clone(), &exe, &sysfs)
                .unwrap();
        let error = |client, expected_id| {
            let mut reader = BufReader::new(client);
            let mut line = String::new();
            reader.read_line(&mut line).unwrap();
            let reply: WireResponse = serde_json::from_str(&line).unwrap();
            assert_eq!((reply.id, reply.version), (expected_id, VERSION));
            assert_eq!(reader.read_line(&mut line).unwrap(), 0);
            reply.result.unwrap_err().message
        };

        for result_already_queued in [false, true] {
            let (send, result) = mpsc::sync_channel(1);
            let (client, stream) = UnixStream::pair().unwrap();
            client
                .set_read_timeout(Some(Duration::from_secs(1)))
                .unwrap();
            service.firmware_check = Some(PendingFirmwareCheck {
                reply: Some((stream, 1, VERSION)),
                result,
                expires: Instant::now(),
            });
            let queue_result = || {
                send.send(Err(Error::Unavailable("Late firmware reply".into())))
                    .unwrap();
            };
            if result_already_queued {
                queue_result();
            }
            service.poll_firmware_check().unwrap();
            assert_eq!(error(client, 1), Error::Timeout.to_string());

            if !result_already_queued {
                let (client, stream) = UnixStream::pair().unwrap();
                service
                    .start_firmware_check(stream, 2, VERSION, "camera")
                    .unwrap();
                assert!(error(client, 2).contains("already running"));
                queue_result();
                service.poll_firmware_check().unwrap();
            }
            assert!(service.firmware_check.is_none());
            let (client, stream) = UnixStream::pair().unwrap();
            service
                .start_firmware_check(stream, 3, VERSION, "camera")
                .unwrap();
            assert!(error(client, 3).contains("Device is disconnected"));
        }
    }

    fn dispatch_preloaded(service: &mut Service, stream: UnixStream) {
        let mut connection = RequestFrame::new(stream).unwrap();
        let message = connection.receive().expect("the request was already sent");
        service
            .handle_request(connection.into_stream(), message)
            .unwrap();
    }

    #[test]
    fn previous_ipc_cannot_dispatch_a_lighting_write_even_with_the_same_build() {
        let state = tempfile::tempdir().unwrap();
        let mut service = Service::bind(&state.path().join("state")).unwrap();
        let (mut client, stream) = UnixStream::pair().unwrap();
        let wire = WireRequest {
            client_version: Some(BUILD_VERSION.into()),
            deadline_monotonic_ns: None,
            version: VERSION - 1,
            id: 1,
            request: Request::SetHostControl {
                device_id: "missing mouse".into(),
                enabled: true,
            },
        };
        serde_json::to_writer(&mut client, &wire).unwrap();
        client.write_all(b"\n").unwrap();
        dispatch_preloaded(&mut service, stream);
        let reply: WireResponse =
            serde_json::from_slice(&read_message(BufReader::new(client)).unwrap()).unwrap();
        assert_eq!(reply.id, wire.id);
        assert!(
            reply
                .result
                .unwrap_err()
                .message
                .contains("Unsupported protocol version")
        );
    }

    #[test]
    fn lighting_and_apply_socket_requests_require_a_deadline() {
        let state = tempfile::tempdir().unwrap();
        let mut service = Service::bind(&state.path().join("state")).unwrap();
        let device_id = "missing mouse".to_owned();
        for (index, request) in [
            Request::SetHostControl {
                device_id: device_id.clone(),
                enabled: true,
            },
            Request::ApplyDevice {
                device_id,
                profile_id: uuid::Uuid::nil(),
                expected_revision: 0,
                camera_connection: None,
            },
        ]
        .into_iter()
        .enumerate()
        {
            let (mut client, stream) = UnixStream::pair().unwrap();
            let wire = WireRequest {
                client_version: Some(BUILD_VERSION.into()),
                deadline_monotonic_ns: None,
                version: VERSION,
                id: index as u64 + 1,
                request,
            };
            serde_json::to_writer(&mut client, &wire).unwrap();
            client.write_all(b"\n").unwrap();
            dispatch_preloaded(&mut service, stream);
            let reply: WireResponse =
                serde_json::from_slice(&read_message(BufReader::new(client)).unwrap()).unwrap();
            assert_eq!(reply.id, wire.id);
            assert!(
                reply
                    .result
                    .unwrap_err()
                    .message
                    .contains("requires a deadline")
            );
        }
    }

    #[test]
    fn device_discovery_does_not_extend_the_socket_command_window() {
        let accepted = Instant::now();
        for window in [HOST_CONTROL_WINDOW, APPLY_DEVICE_WINDOW] {
            let deadline = Some(accepted + window + Duration::from_secs(1));
            assert!(check_device_command_window(deadline, accepted, window).is_ok());
            let resolved = accepted + Duration::from_secs(2);
            assert!(matches!(
                check_device_command_window(deadline, resolved, window),
                Err(Error::Timeout)
            ));
        }
    }

    #[test]
    fn expired_socket_request_cannot_write_after_waiting_for_dispatch() {
        let state = tempfile::tempdir().unwrap();
        let mut service = Service::bind(&state.path().join("state")).unwrap();
        let profile = crate::model::Profile::new("Queued profile").unwrap();
        let (mut client, stream) = UnixStream::pair().unwrap();
        let deadline = Instant::now() + Duration::from_millis(150);
        let wire = WireRequest {
            client_version: Some(BUILD_VERSION.into()),
            deadline_monotonic_ns: Some(WireRequest::deadline_at(deadline).unwrap()),
            version: VERSION,
            id: 1,
            request: Request::SaveProfile {
                profile: profile.clone(),
                expected_revision: 0,
            },
        };
        serde_json::to_writer(&mut client, &wire).unwrap();
        client.write_all(b"\n").unwrap();
        std::thread::sleep(deadline.saturating_duration_since(Instant::now()));
        dispatch_preloaded(&mut service, stream);
        let reply: WireResponse =
            serde_json::from_slice(&read_message(BufReader::new(client)).unwrap()).unwrap();
        assert_eq!(reply.id, wire.id);
        assert!(reply.result.unwrap_err().message.contains("timed out"));
        assert!(service.store.profile(profile.id).is_err());
    }

    #[test]
    fn apply_with_insufficient_client_time_is_rejected_before_profile_lookup() {
        let state = tempfile::tempdir().unwrap();
        let mut service = Service::bind(&state.path().join("state")).unwrap();
        let (mut client, stream) = UnixStream::pair().unwrap();
        let wire = WireRequest {
            client_version: Some(BUILD_VERSION.into()),
            deadline_monotonic_ns: Some(
                WireRequest::deadline_at(Instant::now() + Duration::from_secs(1)).unwrap(),
            ),
            version: VERSION,
            id: 2,
            request: Request::ApplyDevice {
                device_id: "missing mouse".into(),
                profile_id: uuid::Uuid::nil(),
                expected_revision: 0,
                camera_connection: None,
            },
        };
        serde_json::to_writer(&mut client, &wire).unwrap();
        client.write_all(b"\n").unwrap();
        dispatch_preloaded(&mut service, stream);
        let reply: WireResponse =
            serde_json::from_slice(&read_message(BufReader::new(client)).unwrap()).unwrap();
        assert_eq!(reply.id, wire.id);
        assert!(reply.result.unwrap_err().message.contains("timed out"));
    }

    #[test]
    fn stopping_again_verifies_each_unresolved_direct_microphone_graph() {
        use std::os::unix::fs::PermissionsExt;

        let fixture = tempfile::tempdir().unwrap();
        let sysfs = fixture.path().join("sys");
        fs::create_dir(&sysfs).unwrap();
        let exe = std::env::current_exe().unwrap();
        let mut service =
            Service::bind_with_platform(&fixture.path().join("state"), exe.clone(), &exe, &sysfs)
                .unwrap();
        let helper = fixture.path().join("helper");
        fs::write(
            &helper,
            r#"#!/bin/sh
[ "$1" = verify-mic-detached ] || exit 2
case "$2" in
  *first-input*) marker=first;;
  *second-input*) marker=second;;
  *) exit 2;;
esac
touch "${0%/*}/$marker-checked"
if [ "$marker" = first ] && [ ! -e "${0%/*}/first" ]; then sleep 10; fi
[ -e "${0%/*}/$marker" ] || exit 3
printf 'Detached\n'
"#,
        )
        .unwrap();
        fs::set_permissions(&helper, fs::Permissions::from_mode(0o700)).unwrap();
        for (index, input) in [(1, "first-input"), (2, "second-input")] {
            service.voice_cleanup.push(crate::voice::DirectCleanup {
                helper: helper.clone(),
                source: crate::capture::SourceTarget {
                    source: input.into(),
                    node: input.into(),
                    serial: index,
                    monitor: false,
                    layout: crate::capture::SourceLayout::Mono,
                },
                graph: uuid::Uuid::new_v4(),
                server_cookie: Some(0xabc12345),
                config: crate::dsp::VoiceConfig::default(),
                receipt_required: false,
                journal: None,
            });
        }
        service.last_voice_status.phase = "Failed".into();
        let warning = "Direct microphone cleanup is still pending";
        service.last_voice_status.error = Some(warning.into());
        assert!(service.info().voice_active);
        assert!(service.dispatch(Request::ShutdownIfIdle).is_err());
        assert!(service.dispatch(Request::Shutdown).is_err());
        assert!(!service.shutdown_requested);
        assert!(fixture.path().join("second-checked").is_file());
        assert!(
            service
                .dispatch(Request::StartMicrophone {
                    source: "second-input".into(),
                    device_id: "fixture".into(),
                    profile_id: uuid::Uuid::nil(),
                    expected_revision: 0,
                })
                .unwrap_err()
                .to_string()
                .contains("previous cleanup")
        );

        fs::write(fixture.path().join("first"), "").unwrap();
        service.stop_voice();
        assert_eq!(service.voice_cleanup.len(), 1);
        assert_eq!(service.voice_cleanup[0].source.source, "second-input");
        assert_eq!(service.voice_status().error.as_deref(), Some(warning));
        fs::write(fixture.path().join("second"), "").unwrap();
        service.stop_voice();
        assert!(service.voice_cleanup.is_empty());
        assert_eq!(service.voice_status().phase, "Stopped");
        assert!(service.voice_status().error.is_none());
        assert!(service.info().idle());
    }

    #[test]
    fn direct_microphone_recovery_survives_replacing_the_service() {
        use std::os::unix::fs::PermissionsExt;

        let fixture = tempfile::tempdir().unwrap();
        let state = fixture.path().join("state");
        let sysfs = fixture.path().join("sys");
        fs::create_dir(&sysfs).unwrap();
        let exe = std::env::current_exe().unwrap();
        let helper = fixture.path().join("helper");
        fs::write(
            &helper,
            r#"#!/bin/sh
[ "$1" = verify-mic-detached ] || exit 2
printf '%s\n' "$2" > "${0%/*}/verified"
[ -e "${0%/*}/allow-detach" ] || exit 3
printf 'Detached\n'
"#,
        )
        .unwrap();
        fs::set_permissions(&helper, fs::Permissions::from_mode(0o700)).unwrap();
        let first = Service::bind_with_platform(&state, helper.clone(), &exe, &sysfs).unwrap();
        let graph = uuid::Uuid::new_v4();
        crate::voice::direct_journal::Record {
            source: crate::capture::SourceTarget {
                source: "fixture-input".into(),
                node: "fixture-input".into(),
                serial: 42,
                monitor: false,
                layout: crate::capture::SourceLayout::Mono,
            },
            graph,
            server_cookie: 0xabc12345,
            socket: fixture.path().join("pipewire.sock"),
            peer: None,
            config: crate::dsp::VoiceConfig::default(),
            receipt_required: false,
        }
        .write(&state)
        .unwrap();
        // Duplication keeps the same open-file description alive, just as a
        // concurrent fork does during the interval before close-on-exec.
        let inherited_lock = first._lock.0.try_clone().unwrap();
        assert!(matches!(
            Service::bind_with_platform(&state, helper.clone(), &exe, &sysfs),
            Err(Error::Unavailable(message)) if message == "The device service is already running"
        ));
        drop(first);
        let mut replacement =
            Service::bind_with_platform(&state, helper.clone(), &exe, &sysfs).unwrap();
        drop(inherited_lock);
        assert_eq!(replacement.last_voice_status.phase, "Failed");
        assert!(replacement.info().voice_active);
        assert!(replacement.dispatch(Request::ShutdownIfIdle).is_err());
        assert!(
            replacement
                .dispatch(Request::StartMicrophone {
                    source: "fixture-input".into(),
                    device_id: "device".into(),
                    profile_id: uuid::Uuid::nil(),
                    expected_revision: 0,
                })
                .unwrap_err()
                .to_string()
                .contains("previous cleanup")
        );
        let verified: serde_json::Value =
            serde_json::from_slice(&fs::read(fixture.path().join("verified")).unwrap()).unwrap();
        assert_eq!(verified["graph"], graph.to_string());
        assert_eq!(verified["server_cookie"], 0xabc12345u32);
        let invalid = state.join("direct-mic-invalid.json");
        fs::write(&invalid, "bad data").unwrap();
        fs::write(fixture.path().join("allow-detach"), "").unwrap();
        replacement.stop_voice();
        assert!(replacement.voice_recovery_unreadable);
        assert!(
            replacement
                .last_voice_status
                .error
                .as_ref()
                .unwrap()
                .contains("direct-mic-invalid.json")
        );
        assert!(
            replacement.voice_cleanup.is_empty(),
            "the intact record should be verified"
        );
        fs::remove_file(invalid).unwrap();
        replacement.legacy_voice_cleanup_error = Some("Legacy FIFO cleanup is pending".into());
        replacement.read_voice_recovery();
        replacement.verify_voice_recovery();
        assert_eq!(
            replacement.last_voice_status.error.as_deref(),
            Some("Legacy FIFO cleanup is pending")
        );
        assert!(replacement.info().voice_active);
        replacement.stop_voice();
        assert!(!replacement.info().voice_active);
        assert_eq!(replacement.last_voice_status.phase, "Stopped");
        assert!(
            crate::voice::direct_journal::load(&state, &helper)
                .unwrap()
                .0
                .is_empty()
        );
    }

    #[derive(Clone, Copy)]
    struct MouseSettings {
        x: u16,
        y: u16,
        period: u8,
        writes: u8,
    }

    #[derive(Clone, Copy)]
    enum MouseWriteFailure {
        LostReply((u8, u8)),
        WrongReadback((u8, u8)),
    }

    struct MouseHid {
        settings: std::rc::Rc<std::cell::Cell<MouseSettings>>,
        reply: Option<Vec<u8>>,
        unit: u8,
        replace_at: Option<((u8, u8), u8)>,
        failure: Option<MouseWriteFailure>,
        wrote: bool,
    }

    impl crate::devices::transport::Transport for MouseHid {
        fn send(&mut self, data: &[u8]) -> Result<()> {
            let mut s = self.settings.get();
            let request = (data[2], data[3] >> 4);
            let mut payload = match request {
                (0, 1) => vec![2, 0, data[6]],
                (0, 0) => match &data[4..6] {
                    [0x22, 0x02] => vec![6, 0, 0],
                    [0x80, 0x60] => vec![7, 0, 0],
                    [0x80, 0x61] | [0x80, 0x71] => vec![0, 0, 0],
                    [0x80, 0x70] => vec![10, 0, 1],
                    [0, 3] => vec![8, 0, 0],
                    [0x81, 0x00] => vec![0, 0, 0],
                    id => panic!("unexpected feature request {id:?}"),
                },
                (6, 1) => vec![0, 0, 1],
                (6, 2) => vec![0, data[5], 0, 3, 32, 6, 64, 12, 128, 0, 0],
                (6, 5) => {
                    let [xh, xl] = s.x.to_be_bytes();
                    let [yh, yl] = s.y.to_be_bytes();
                    vec![0, xh, xl, 3, 32, yh, yl, 3, 32, 0]
                }
                (6, 6) => {
                    s.x = u16::from_be_bytes([data[5], data[6]]);
                    s.y = u16::from_be_bytes([data[7], data[8]]);
                    s.writes += 1;
                    vec![]
                }
                (7, 0) => vec![0b10001011],
                (7, 1) => vec![s.period],
                (7, 2) => {
                    s.period = data[4];
                    s.writes += 1;
                    vec![]
                }
                (8, 0) => vec![0, self.unit, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0],
                (10, 0) => vec![2, 0, 0, 0, 0],
                (10, 1) => vec![data[4], 0, 1, 1, 0],
                (10, 2) => vec![data[4], data[5], 0, 0, 0, 0, 0, 0],
                (10, 3) => {
                    s.writes += 1;
                    vec![]
                }
                _ => panic!("unexpected HID++ request {data:?}"),
            };
            if let Some((command, remaining)) = self.replace_at.as_mut()
                && *command == request
            {
                *remaining -= 1;
                if *remaining == 0 {
                    self.unit = 2;
                    self.replace_at = None;
                }
            }
            self.wrote |= self.settings.get().writes != s.writes;
            self.settings.set(s);
            match self.failure {
                Some(MouseWriteFailure::LostReply(command)) if command == request => {
                    self.failure = None;
                    return Ok(());
                }
                Some(MouseWriteFailure::WrongReadback(command))
                    if self.wrote && command == request =>
                {
                    self.failure = None;
                    let last = if request == (6, 5) { 2 } else { 0 };
                    payload[last] ^= 1;
                }
                _ => {}
            }
            let mut reply = vec![0; 20];
            reply[0] = 17;
            reply[1..4].copy_from_slice(&data[1..4]);
            reply[4..4 + payload.len()].copy_from_slice(&payload);
            self.reply = Some(reply);
            Ok(())
        }

        fn receive(&mut self, _: Duration) -> Result<Vec<u8>> {
            self.reply.take().ok_or(Error::Timeout)
        }
    }

    fn mouse_fixture(
        settings: &std::rc::Rc<std::cell::Cell<MouseSettings>>,
        replace_at: Option<((u8, u8), u8)>,
    ) -> crate::devices::hidpp::Hidpp<MouseHid> {
        mouse_fixture_with_failure(settings, replace_at, None)
    }

    fn mouse_fixture_with_failure(
        settings: &std::rc::Rc<std::cell::Cell<MouseSettings>>,
        replace_at: Option<((u8, u8), u8)>,
        failure: Option<MouseWriteFailure>,
    ) -> crate::devices::hidpp::Hidpp<MouseHid> {
        use crate::devices::hidpp::{Hidpp, ReportSupport};
        Hidpp::connect(
            MouseHid {
                settings: settings.clone(),
                reply: None,
                unit: 1,
                replace_at,
                failure,
                wrote: false,
            },
            255,
            ReportSupport {
                short: true,
                long: true,
                very_long: false,
            },
        )
        .unwrap()
    }

    #[test]
    fn foreground_litra_restores_only_verified_or_partially_owned_settings() {
        use crate::devices::{
            hidpp::{Hidpp, ReportSupport},
            transport::Transport,
        };
        use crate::model::{DeviceSettings, IlluminationSettings, Profile};
        use profile_device_settings::{Controller, Outcome};
        use std::{cell::RefCell, rc::Rc};
        struct Light {
            current: IlluminationSettings,
            writes: Vec<u8>,
            maximum: u16,
            lose: Option<(u8, bool)>,
        }
        struct LightHid {
            state: Rc<RefCell<Light>>,
            reply: Option<Vec<u8>>,
        }
        impl Transport for LightHid {
            fn send(&mut self, data: &[u8]) -> Result<()> {
                let mut state = self.state.borrow_mut();
                let function = data[3] >> 4;
                let payload = match (data[2], function) {
                    (0, 1) => vec![2, 0, data[6]],
                    (0, 0) => {
                        assert_eq!(&data[4..6], &[0x19, 0x90]);
                        vec![6, 0, 1]
                    }
                    (6, 0) => vec![u8::from(state.current.enabled)],
                    (6, 2) => vec![3, 0, 20, 0, 250, 0, 1],
                    (6, 7) => vec![3, 0x0a, 0x8c, 0x19, 0x64, 0, 100],
                    (6, 3) => state.current.brightness_lm.to_be_bytes().to_vec(),
                    (6, 8) => state.current.temperature_kelvin.to_be_bytes().to_vec(),
                    (6, 12) => state.maximum.to_be_bytes().to_vec(),
                    (6, 1 | 4 | 9) => {
                        state.writes.push(function);
                        let lose = state.lose.filter(|(command, _)| *command == function);
                        if lose.is_some() {
                            state.lose = None;
                        }
                        if lose == Some((function, false)) {
                            return Ok(());
                        }
                        match function {
                            1 => state.current.enabled = data[4] != 0,
                            4 => {
                                state.current.brightness_lm = u16::from_be_bytes([data[4], data[5]])
                            }
                            9 => {
                                state.current.temperature_kelvin =
                                    u16::from_be_bytes([data[4], data[5]])
                            }
                            _ => unreachable!(),
                        }
                        if lose == Some((function, true)) {
                            return Ok(());
                        }
                        vec![]
                    }
                    _ => panic!("Unexpected illumination request {data:?}"),
                };
                let mut reply = data[..4].to_vec();
                reply.extend(payload);
                reply.resize(20, 0);
                self.reply = Some(reply);
                Ok(())
            }
            fn receive(&mut self, _: Duration) -> Result<Vec<u8>> {
                self.reply.take().ok_or(Error::Timeout)
            }
        }
        let baseline = IlluminationSettings {
            enabled: false,
            brightness_lm: 45,
            temperature_kelvin: 3500,
        };
        let target = IlluminationSettings {
            enabled: true,
            brightness_lm: 100,
            temperature_kelvin: 4600,
        };
        for (
            lose,
            external,
            maximum,
            replacement,
            already_target,
            retry,
            expected_apply,
            expected_restored,
        ) in [
            (None, false, 250, false, false, false, true, true),
            (None, true, 250, false, false, false, true, false),
            (
                Some((9, false)),
                false,
                250,
                false,
                false,
                false,
                false,
                true,
            ),
            (
                Some((9, true)),
                false,
                250,
                false,
                false,
                false,
                false,
                true,
            ),
            (
                Some((4, false)),
                false,
                250,
                false,
                false,
                false,
                false,
                false,
            ),
            (
                Some((4, true)),
                false,
                250,
                false,
                false,
                false,
                false,
                true,
            ),
            (None, false, 80, false, false, false, false, false),
            (None, false, 250, true, false, false, false, false),
            (None, false, 250, false, true, false, false, false),
            (Some((4, true)), true, 250, false, false, true, false, false),
            (Some((4, true)), false, 250, false, false, true, false, true),
            (
                Some((4, false)),
                false,
                250,
                false,
                false,
                true,
                false,
                false,
            ),
        ] {
            let initial = if already_target {
                target
            } else {
                IlluminationSettings {
                    brightness_lm: 60,
                    ..baseline
                }
            };
            let state = Rc::new(RefCell::new(Light {
                current: initial,
                writes: vec![],
                maximum,
                lose,
            }));
            let connect = || {
                Hidpp::connect(
                    LightHid {
                        state: state.clone(),
                        reply: None,
                    },
                    255,
                    ReportSupport {
                        short: false,
                        long: true,
                        very_long: false,
                    },
                )
                .unwrap()
            };
            let mut client = connect();
            let mut desktop = Profile::new("Desktop").unwrap();
            desktop.devices.insert(
                "light".into(),
                DeviceSettings {
                    illumination: Some(baseline),
                    ..Default::default()
                },
            );
            let mut linked = Profile::new("Meeting").unwrap();
            linked.apply_on_activation = true;
            linked.devices.insert(
                "light".into(),
                DeviceSettings {
                    illumination: Some(target),
                    ..Default::default()
                },
            );
            let mut controller = Controller::default();
            let now = Instant::now();
            controller.update(Some(&linked), Some(&desktop), now);
            let now = now + Duration::from_secs(1);
            let action = controller.next(now).unwrap();
            let outcome = Service::apply_profile_hidpp(&mut client, &action, |_| {
                Ok(!replacement || state.borrow().writes.is_empty())
            });
            assert_eq!(matches!(outcome, Outcome::Verified(_)), expected_apply);
            assert_eq!(matches!(outcome, Outcome::Applied), already_target);
            assert_eq!(matches!(outcome, Outcome::ConnectionChanged), replacement);
            controller.record(action, outcome, now);
            if expected_apply {
                assert_eq!(state.borrow().current, target);
                assert_eq!(state.borrow().writes, [4, 9, 1]);
            }
            if external {
                state.borrow_mut().current.temperature_kelvin = 4000;
            }
            let now = if retry {
                let now = now + Duration::from_secs(3);
                let writes = state.borrow().writes.clone();
                let action = controller.next(now).unwrap();
                let mut client = connect();
                let outcome = Service::apply_profile_hidpp(&mut client, &action, |_| Ok(true));
                if expected_restored {
                    assert!(matches!(outcome, Outcome::Verified(_)));
                    assert_eq!(state.borrow().current, target);
                } else {
                    assert!(matches!(outcome, Outcome::Relinquished));
                    assert_eq!(state.borrow().writes, writes);
                }
                controller.record(action, outcome, now);
                assert!(controller.next(now + Duration::from_secs(3)).is_none());
                now
            } else {
                now
            };
            let before_release = state.borrow().current;
            controller.release(now);
            if let Some(action) = controller.next(now) {
                let mut client = connect();
                let outcome = Service::apply_profile_hidpp(&mut client, &action, |_| Ok(true));
                controller.record(action, outcome, now);
            }
            assert_eq!(
                state.borrow().current,
                if expected_restored {
                    baseline
                } else {
                    before_release
                }
            );
            assert!(!controller.has_work());
            if expected_apply && !external {
                assert_eq!(state.borrow().writes, [4, 9, 1, 1, 4, 9]);
            }
            if maximum == 80 || already_target {
                assert!(state.borrow().writes.is_empty());
            }
            if replacement {
                assert_eq!(state.borrow().writes, [4]);
            }
        }
    }

    #[test]
    fn foreground_mouse_restores_only_still_owned_axes_and_polling_rate() {
        use crate::model::{DeviceSettings, Profile};
        use profile_device_settings::{Controller, Outcome};
        for (external_change, unavailable_baseline) in [(false, false), (true, false), (true, true)]
        {
            let hardware = std::rc::Rc::new(std::cell::Cell::new(MouseSettings {
                x: 800,
                y: 800,
                period: 1,
                writes: 0,
            }));
            let mut client = mouse_fixture(&hardware, None);
            let mut baseline = Profile::new("Desktop").unwrap();
            baseline.devices.insert(
                "mouse".into(),
                DeviceSettings {
                    dpi: vec![if unavailable_baseline { 1200 } else { 800 }],
                    active_dpi: 0,
                    report_rate: if unavailable_baseline { 200 } else { 1000 },
                    ..Default::default()
                },
            );
            let mut game = Profile::new("Game").unwrap();
            game.devices.insert(
                "mouse".into(),
                DeviceSettings {
                    active_dpi: 2,
                    report_rate: 500,
                    ..Default::default()
                },
            );
            game.apply_on_activation = true;
            let tick = Instant::now();
            let settled = tick + Duration::from_secs(1);
            let mut controller = Controller::default();
            controller.update(Some(&game), Some(&baseline), tick);
            for _ in 0..2 {
                let action = controller.next(settled).unwrap();
                let result = Service::apply_profile_hidpp(&mut client, &action, |_| Ok(true));
                assert!(matches!(result, Outcome::Verified(_)));
                controller.record(action, result, settled);
            }
            assert!(controller.next(settled).is_none());
            let mut live = hardware.get();
            assert_eq!(
                (live.x, live.y, live.period, live.writes),
                (1600, 1600, 2, 2)
            );
            if external_change {
                live.y = 1200;
                live.period = 4;
                hardware.set(live);
            }

            // Focus loss and graceful service shutdown use the same release
            // actions and live readback before writes.
            if external_change {
                controller.update(None, Some(&baseline), settled);
            } else {
                controller.release(settled);
            }
            let released = settled + Duration::from_secs(1);
            for _ in 0..2 {
                let action = controller.next(released).unwrap();
                let result = Service::apply_profile_hidpp(&mut client, &action, |_| Ok(true));
                if external_change {
                    assert!(matches!(result, Outcome::Relinquished));
                } else {
                    assert!(matches!(result, Outcome::Verified(_)));
                }
                controller.record(action, result, released);
            }
            assert!(!controller.has_work());
            let live = hardware.get();
            let expected = if external_change {
                (1600, 1200, 4, 2)
            } else {
                (800, 800, 1, 4)
            };
            assert_eq!((live.x, live.y, live.period, live.writes), expected);
        }
    }

    #[test]
    fn uncertain_mouse_writes_restore_only_values_the_profile_may_own() {
        use crate::model::{DeviceSettings, Profile};
        use profile_device_settings::{Control, Controller, Outcome};

        for (control, setter, reader) in [
            (Control::Dpi, (6, 6), (6, 5)),
            (Control::ReportRate, (7, 2), (7, 1)),
        ] {
            for failure in [
                MouseWriteFailure::LostReply(setter),
                MouseWriteFailure::WrongReadback(reader),
            ] {
                for (owned_before, live_source, restore) in [
                    (false, "attempted", true),
                    (true, "before", true),
                    (false, "before", false),
                    (true, "outside", false),
                ] {
                    let initial = MouseSettings {
                        x: 1200,
                        y: 1200,
                        period: 4,
                        writes: 0,
                    };
                    let hardware = std::rc::Rc::new(std::cell::Cell::new(initial));
                    let mut fallback = Profile::new("Desktop").unwrap();
                    let baseline = DeviceSettings {
                        dpi: vec![800, 1600, 3200],
                        active_dpi: 0,
                        report_rate: 1000,
                        ..Default::default()
                    };
                    fallback.devices.insert("mouse".into(), baseline.clone());
                    let mut linked = Profile::new("Game").unwrap();
                    linked.apply_on_activation = true;
                    linked.devices.insert("mouse".into(), baseline);
                    let mut controller = Controller::default();
                    let mut now = Instant::now();
                    if owned_before {
                        let settings = linked.devices.get_mut("mouse").unwrap();
                        match control {
                            Control::Dpi => settings.active_dpi = 1,
                            Control::ReportRate => settings.report_rate = 500,
                            _ => unreachable!(),
                        }
                        controller.update(Some(&linked), Some(&fallback), now);
                        now += Duration::from_secs(1);
                        let action = controller.next(now).unwrap();
                        let mut client = mouse_fixture(&hardware, None);
                        let outcome =
                            Service::apply_profile_hidpp(&mut client, &action, |_| Ok(true));
                        assert!(matches!(outcome, Outcome::Verified(_)));
                        controller.record(action, outcome, now);
                    }
                    let before = hardware.get();
                    let settings = linked.devices.get_mut("mouse").unwrap();
                    match control {
                        Control::Dpi => settings.active_dpi = 2,
                        Control::ReportRate => settings.report_rate = 125,
                        _ => unreachable!(),
                    }
                    controller.update(Some(&linked), Some(&fallback), now);
                    now += Duration::from_secs(1);
                    let action = controller.next(now).unwrap();
                    assert!(action.key.control == control);
                    let mut client = mouse_fixture_with_failure(&hardware, None, Some(failure));
                    let outcome = Service::apply_profile_hidpp(&mut client, &action, |_| Ok(true));
                    assert!(matches!(outcome, Outcome::WriteUncertain { .. }));
                    controller.record(action, outcome, now);
                    let mut live = hardware.get();
                    match (control, live_source) {
                        (Control::Dpi, "before") => (live.x, live.y) = (before.x, before.y),
                        (Control::Dpi, "outside") => live.y = 1200,
                        (Control::ReportRate, "before") => live.period = before.period,
                        (Control::ReportRate, "outside") => live.period = 5,
                        (_, "attempted") => {}
                        _ => unreachable!(),
                    }
                    hardware.set(live);
                    controller.release(now);
                    let action = controller.next(now).unwrap();
                    let mut client = mouse_fixture(&hardware, None);
                    let outcome = Service::apply_profile_hidpp(&mut client, &action, |_| Ok(true));
                    if restore {
                        assert!(matches!(outcome, Outcome::Verified(_)));
                        match control {
                            Control::Dpi => {
                                assert_eq!((hardware.get().x, hardware.get().y), (800, 800))
                            }
                            Control::ReportRate => assert_eq!(hardware.get().period, 1),
                            _ => unreachable!(),
                        }
                        assert_eq!(hardware.get().writes, live.writes + 1);
                    } else {
                        assert!(matches!(outcome, Outcome::Relinquished));
                        assert_eq!(hardware.get().writes, live.writes);
                    }
                    controller.record(action, outcome, now);
                    assert!(!controller.has_work());
                }
            }
        }
    }

    #[test]
    fn automatic_mouse_profile_checks_the_paired_unit_through_the_last_reply() {
        use crate::model::{DeviceSettings, LightingEffect, Profile};
        use profile_device_settings::{Control, Controller, Outcome};
        for (control, replace_at, allowed_writes) in [
            (Control::Dpi, ((6, 5), 1), 0),
            (Control::ReportRate, ((7, 1), 1), 0),
            (Control::Lighting, ((10, 3), 1), 1),
            (Control::Lighting, ((10, 3), 2), 2),
            (Control::Dpi, ((6, 6), 1), 1),
            (Control::ReportRate, ((7, 2), 1), 1),
        ] {
            let hardware = std::rc::Rc::new(std::cell::Cell::new(MouseSettings {
                x: 800,
                y: 800,
                period: 1,
                writes: 0,
            }));
            let mut client = mouse_fixture(&hardware, Some(replace_at));
            let original_unit = client.identity().unwrap().unwrap();
            let mut baseline = Profile::new("Desktop").unwrap();
            let original = DeviceSettings {
                report_rate: 1000,
                ..Default::default()
            };
            baseline.devices.insert("mouse".into(), original.clone());
            let mut linked = Profile::new("Game").unwrap();
            let mut changed = original;
            match control {
                Control::Dpi => changed.active_dpi = 2,
                Control::ReportRate => changed.report_rate = 500,
                Control::Lighting => changed.lighting.effect = LightingEffect::Off,
                Control::Illumination | Control::WheelRange => unreachable!(),
            }
            linked.devices.insert("mouse".into(), changed);
            linked.apply_on_activation = true;
            let tick = Instant::now();
            let mut controller = Controller::default();
            controller.update(Some(&linked), Some(&baseline), tick);
            let action = controller.next(tick + Duration::from_secs(1)).unwrap();
            assert!(action.key.control == control);
            let outcome = Service::apply_profile_hidpp(&mut client, &action, |client| {
                Ok(client.identity()?.as_deref() == Some(original_unit.as_str()))
            });
            assert!(
                matches!(outcome, Outcome::ConnectionChanged),
                "replacement during request {replace_at:?} went unreported"
            );
            assert_eq!(hardware.get().writes, allowed_writes);
            controller.record(action, outcome, tick + Duration::from_secs(1));
            controller.update(None, Some(&baseline), tick + Duration::from_secs(2));
            assert!(controller.next(tick + Duration::from_secs(3)).is_none());
        }
    }

    #[test]
    fn manual_apply_stops_at_a_receiver_slot_change_and_keeps_confirmed_results() {
        use crate::model::{DeviceSettings, LightingEffect};

        for (replacement, allowed_writes, applied, failed_control) in [
            ((6, 5), 0, 0, "DPI"),
            ((6, 6), 1, 0, "DPI"),
            ((7, 1), 1, 1, "Report rate"),
            ((10, 3), 3, 2, "Lighting"),
        ] {
            let hardware = std::rc::Rc::new(std::cell::Cell::new(MouseSettings {
                x: 800,
                y: 800,
                period: 1,
                writes: 0,
            }));
            let mut client = mouse_fixture(&hardware, Some((replacement, 1)));
            let original_unit = client.identity().unwrap().unwrap();
            let mut settings = DeviceSettings {
                active_dpi: 2,
                report_rate: 500,
                ..Default::default()
            };
            settings.lighting.effect = LightingEffect::Off;
            let report = client
                .apply_settings_guarded(
                    "mouse",
                    &settings,
                    true,
                    || panic!("a verified replacement must stop rather than reopen"),
                    |client| {
                        if client.identity()?.as_deref() != Some(original_unit.as_str()) {
                            return Err(Error::Unavailable("Receiver slot changed".into()));
                        }
                        Ok(())
                    },
                )
                .unwrap();
            assert_eq!(report.applied.len(), applied, "{report:?}");
            assert_eq!(
                report.errors,
                [format!("{failed_control}: Receiver slot changed")]
            );
            assert_eq!(hardware.get().writes, allowed_writes);
        }
    }

    #[test]
    fn pending_button_restore_blocks_only_the_selected_receiver_slot() {
        let fixture = tempfile::tempdir().unwrap();
        let sysfs = fixture.path().join("sys");
        let endpoint = sysfs.join("mock-hid");
        fs::create_dir_all(&endpoint).unwrap();
        fs::write(endpoint.join("uevent"), "HID_ID=0003:0000046D:0000C539\n").unwrap();
        let connection = crate::devices::HidConnection::read(&sysfs, &endpoint).unwrap();
        let exe = std::env::current_exe().unwrap();
        let mut service =
            Service::bind_with_platform(&fixture.path().join("state"), exe.clone(), &exe, &sysfs)
                .unwrap();
        let mut recovery_data = serde_json::json!({
            "device": {
                "id": "test-receiver:hidpp:2:unit",
                "model_id": "test-mouse",
                "name": "Fixture Mouse",
                "kind": "MOUSE",
                "usb_id": "046d:c539",
                "hid_path": null,
                "capabilities": [],
                "status": "Fixture",
                "battery": null
            },
            "connection": connection,
            "baseline": {"control_id": 195, "flags": 0, "mapped_to": null},
            "boot_id": "fixture",
        });
        let recovery = serde_json::from_value(recovery_data.clone()).unwrap();
        let key = service.store.record_button_diversion(&recovery).unwrap();
        let remove = |device_id: &str, slot| Request::PairingRemove {
            device_id: device_id.into(),
            slot,
            approval: uuid::Uuid::nil(),
            connection_epoch: 0,
        };
        assert!(
            service
                .dispatch(remove("test-receiver", 2))
                .unwrap_err()
                .to_string()
                .contains("Restore button")
        );
        for request in [remove("test-receiver", 7), remove("other-receiver", 2)] {
            assert!(
                service
                    .dispatch(request)
                    .unwrap_err()
                    .to_string()
                    .contains("Refresh this receiver’s pairing inventory")
            );
        }
        service.store.clear_button_diversion(&key).unwrap();
        assert!(
            service
                .require_pairing_slot_idle("test-receiver", 2)
                .is_ok()
        );
        recovery_data["applied"] =
            serde_json::json!({"control_id": 195, "flags": 0, "mapped_to": 196});
        let recovery = serde_json::from_value(recovery_data).unwrap();
        service.store.record_mapping_recovery(&recovery).unwrap();
        service
            .profile_mappings
            .load(service.store.mapping_journal().unwrap());
        assert!(
            service
                .dispatch(remove("test-receiver", 2))
                .unwrap_err()
                .to_string()
                .contains("turn off automatic button mappings")
        );
        assert!(
            service
                .require_pairing_slot_idle("test-receiver", 7)
                .is_ok()
        );
    }

    #[test]
    fn manual_button_writes_respect_profile_changes_before_the_next_tick() {
        use crate::{devices::assignment_controls::Remap, model::Profile};

        let fixture = tempfile::tempdir().unwrap();
        let sysfs = fixture.path().join("sys");
        fs::create_dir(&sysfs).unwrap();
        let exe = std::env::current_exe().unwrap();
        let mut service =
            Service::bind_with_platform(&fixture.path().join("state"), exe.clone(), &exe, &sysfs)
                .unwrap();
        let device_id = "test-mouse".to_owned();
        let control_id = 0xc3;
        let target_id = 0xc4;
        let desktop = service
            .store
            .save_profile(&Profile::new("Desktop").unwrap(), 0)
            .unwrap();
        let mut game = Profile::new("Game").unwrap();
        game.button_mappings
            .entry(device_id.clone())
            .or_default()
            .insert(control_id, target_id);
        let mut game = service.store.save_profile(&game, 0).unwrap();
        let owns_button = |service: &mut Service, profile_id, revision| {
            let requests = [
                Request::AssignmentReporting {
                    device_id: device_id.clone(),
                    control_id,
                    connection_epoch: 0,
                    change: Some(Remap {
                        observation: uuid::Uuid::nil(),
                        target_id,
                    }),
                },
                Request::ApplyButtonMappings {
                    device_id: device_id.clone(),
                    profile_id,
                    expected_revision: revision,
                },
            ];
            requests.map(|request| {
                matches!(service.dispatch(request), Err(Error::Unavailable(message))
                    if message.starts_with("An active profile owns this button mapping."))
            })
        };

        service
            .dispatch(Request::SelectProfile { id: game.id })
            .unwrap();
        assert_eq!(
            owns_button(&mut service, game.id, game.revision),
            [false; 2]
        );
        game.follow_button_mappings = true;
        service
            .dispatch(Request::SaveProfile {
                profile: game.clone(),
                expected_revision: game.revision,
            })
            .unwrap();
        game = service.store.profile(game.id).unwrap();
        assert_eq!(owns_button(&mut service, game.id, game.revision), [true; 2]);

        service
            .dispatch(Request::SelectProfile { id: desktop.id })
            .unwrap();
        assert_eq!(
            owns_button(&mut service, game.id, game.revision),
            [false; 2]
        );
        service
            .dispatch(Request::SetPersistentProfile { id: Some(game.id) })
            .unwrap();
        assert_eq!(owns_button(&mut service, game.id, game.revision), [true; 2]);
        assert!(!service.profile_mappings.has_recoveries());
    }

    #[test]
    fn foreground_camera_restores_before_editing_and_guards_restoration() {
        use crate::camera::control_helper::{ControlSourceFactory, spawn_command};
        use crate::devices::Device;
        let root = tempfile::tempdir().unwrap();
        let image = root.path().join("camera.json");
        let set = |connection: &str, value: i32| {
            let mut next = tempfile::NamedTempFile::new_in(root.path()).unwrap();
            serde_json::to_writer(
                &mut next,
                &serde_json::json!({"connection":connection, "value":value}),
            )
            .unwrap();
            next.persist(&image).unwrap();
        };
        let current = || {
            serde_json::from_slice::<serde_json::Value>(&fs::read(&image).unwrap())
            .unwrap()["value"].as_i64().unwrap() as i32
        };
        set("camera-1", 10);
        let source = image.clone();
        let factory: Arc<dyn ControlSourceFactory> = Arc::new(move || {
            let mut command = Command::new("python3");
            command.arg("-c").arg(r#"
import json, os, pathlib, sys, tempfile
p = pathlib.Path(sys.argv[1])
camera = json.loads(p.read_text())
request = json.load(sys.stdin)
def control():
    return dict(id=123, name='Brightness', kind=1, minimum=0, maximum=100,
                step=1, default=10, current=camera['value'], flags=0, menu={})
if 'saved_controls' not in request:
    controls = [control()]
    if p.with_name('unreadable-manual-focus').exists():
        controls.extend([
            dict(control(), id=0x009a090a, name='Manual focus', current=None),
            dict(control(), id=0x009a090c, name='Autofocus', kind=2, maximum=1, default=1, current=0),
        ])
    outcome = dict(status='verified', connection=camera['connection'], controls=controls)
else:
    guard = request['guard']
    if guard['connection'] != camera['connection'] or guard['expected'] != [[123, camera['value']]]:
        outcome = dict(status='rejected', message='Fixture camera changed')
    else:
        assert len(request['saved_controls']) == 1 and request['saved_controls'][0][0] == 123
        value = request['saved_controls'][0][1]
        if value == 10 and p.with_name('restore-fault').exists():
            outcome = dict(status='uncertain', message='Fixture restore interrupted')
        else:
            written = [123] if value != camera['value'] else []
            camera['value'] = value
            with tempfile.NamedTemporaryFile(mode='w', dir=p.parent, delete=False) as next_camera:
                json.dump(camera, next_camera)
            os.replace(next_camera.name, p)
            report = dict(device_id=request['device_id'], applied=['Brightness'], unavailable=[], errors=[])
            outcome = dict(status='verified', report=report, controls=[control()], written=written)
print(json.dumps(dict(command=request, outcome=outcome)))
"#).arg(&source);
            spawn_command(command)
        });
        let mut service = Service::bind_with_camera_control_backend(
            &root.path().join("service"),
            "/unused-audio-helper",
            || {
                vec![Device {
                    id: "fixture-camera".into(),
                    model_id: "fixture".into(),
                    name: "Fixture camera".into(),
                    kind: "CAMERA".into(),
                    usb_id: "046d:0893".into(),
                    hid_path: None,
                    capabilities: vec![],
                    status: "Connected".into(),
                    battery: None,
                    hidpp: None,
                }]
            },
            factory,
        )
        .unwrap();

        let mut profile = crate::model::Profile::new("Camera profile").unwrap();
        profile.follow_camera = true;
        profile.application = Some("/fixture/call".into());
        profile
            .devices
            .entry("fixture-camera".into())
            .or_default()
            .camera
            .insert(123, 80);
        let id = profile.id;
        service.application_profiles = vec![profile];
        let time = Instant::now();
        let settle = |service: &mut Service, foreground, now, value, busy| {
            service.reconcile_profile_cameras(foreground, now);
            let started = Instant::now();
            loop {
                service.reconcile_profile_cameras(
                    foreground,
                    now + Duration::from_millis(500) + started.elapsed(),
                );
                if current() == value
                    && service.camera_controls.active_count() == 0
                    && !service.profile_cameras.operation_pending()
                    && service.profile_cameras.busy("fixture-camera") == busy
                {
                    break;
                }
                assert!(
                    started.elapsed() < Duration::from_secs(3),
                    "camera stayed at {}, diagnostics: {:?}",
                    current(),
                    service.profile_cameras.diagnostics().collect::<Vec<_>>()
                );
                std::thread::sleep(Duration::from_millis(5));
            }
        };
        // A saved camera stays dormant while absent, then follows the same
        // foreground profile as soon as its USB instance appears.
        let usb = root.path().join("camera-usb");
        fs::create_dir(&usb).unwrap();
        fs::write(usb.join("busnum"), "5").unwrap();
        let observe = |service: &mut Service, devnum: &str| {
            fs::write(usb.join("devnum"), devnum).unwrap();
            let instance = crate::devices::video::UsbInstance::read(&usb).unwrap();
            service
                .profile_cameras
                .observe([("fixture-camera".into(), instance)].into());
        };
        service.profile_cameras.observe(Default::default());
        service.reconcile_profile_cameras(Some(id), time - Duration::from_secs(2));
        service.reconcile_profile_cameras(Some(id), time - Duration::from_secs(1));
        assert_eq!(service.camera_controls.active_count(), 0);
        assert!(service.profile_cameras.diagnostics().next().is_none());
        assert_eq!(current(), 10);
        observe(&mut service, "10");
        settle(&mut service, Some(id), time, 80, true);
        let session = uuid::Uuid::new_v4();
        let lease = |service: &mut Service, devices| {
            let Response::CameraEditing { ready, .. } = service
                .dispatch(Request::CameraEditing { session, devices })
                .unwrap()
            else {
                panic!("expected editing receipt")
            };
            ready
        };
        assert!(lease(&mut service, vec!["fixture-camera".into()]).is_empty());
        let fault = root.path().join("restore-fault");
        fs::write(&fault, []).unwrap();
        let started = Instant::now();
        while !service
            .profile_cameras
            .diagnostics()
            .any(|message| message == "Fixture restore interrupted")
        {
            assert!(started.elapsed() < Duration::from_secs(3));
            service.reconcile_profile_cameras(
                Some(id),
                time + Duration::from_secs(1) + started.elapsed(),
            );
            std::thread::sleep(Duration::from_millis(5));
        }
        assert_eq!(current(), 80);
        assert!(lease(&mut service, vec!["fixture-camera".into()]).is_empty());
        fs::remove_file(fault).unwrap();
        settle(
            &mut service,
            Some(id),
            time + Duration::from_secs(2),
            10,
            false,
        );
        assert_eq!(
            lease(&mut service, vec!["fixture-camera".into()]),
            ["fixture-camera"]
        );
        set("camera-1", 55);
        settle(
            &mut service,
            Some(id),
            time + Duration::from_secs(3),
            55,
            false,
        );
        assert!(lease(&mut service, vec![]).is_empty());
        settle(
            &mut service,
            Some(id),
            time + Duration::from_secs(4),
            80,
            true,
        );
        settle(&mut service, None, time + Duration::from_secs(5), 55, false);

        settle(
            &mut service,
            Some(id),
            time + Duration::from_secs(6),
            80,
            true,
        );
        set("replacement", 80);
        settle(&mut service, None, time + Duration::from_secs(7), 80, false);
        assert!(!service.profile_cameras.busy("fixture-camera"));
        assert!(
            service.profile_cameras.diagnostics().any(|message| message
                == "Camera connection changed before the profile could be restored")
        );

        // No empty inventory is observed between these USB generations.
        // The new connection gets the same foreground preset, while its
        // own current value is the one restored on exit.
        observe(&mut service, "11");
        set("camera-3", 15);
        settle(
            &mut service,
            Some(id),
            time + Duration::from_secs(8),
            80,
            true,
        );
        observe(&mut service, "12");
        set("camera-4", 63);
        settle(
            &mut service,
            Some(id),
            time + Duration::from_secs(9),
            80,
            true,
        );
        assert!(service.profile_cameras.diagnostics().next().is_none());
        settle(
            &mut service,
            None,
            time + Duration::from_secs(10),
            63,
            false,
        );

        fs::write(root.path().join("unreadable-manual-focus"), []).unwrap();
        service.application_profiles[0]
            .devices
            .get_mut("fixture-camera")
            .unwrap()
            .camera = [(0x009a090c, 1)].into();
        let now = time + Duration::from_secs(11);
        service.reconcile_profile_cameras(Some(id), now);
        let started = Instant::now();
        while !service
            .profile_cameras
            .diagnostics()
            .any(|message| message.contains("Manual focus has no reversible baseline"))
        {
            assert!(started.elapsed() < Duration::from_secs(3));
            service.reconcile_profile_cameras(
                Some(id),
                now + Duration::from_millis(500) + started.elapsed(),
            );
            std::thread::sleep(Duration::from_millis(5));
        }
        assert_eq!(current(), 63);
        assert!(!service.profile_cameras.busy("fixture-camera"));
    }

    struct OwnedAudio(Vec<Child>);
    impl Drop for OwnedAudio {
        fn drop(&mut self) {
            for child in &mut self.0 {
                if child.try_wait().ok().flatten().is_none() {
                    let _ = child.kill();
                }
                let _ = child.wait();
            }
        }
    }

    fn private_sound_server() -> tempfile::TempDir {
        assert_eq!(std::env::var("LOGILUX_PRIVATE_AUDIO").as_deref(), Ok("1"));
        let runtime = std::env::var("XDG_RUNTIME_DIR").unwrap();
        assert!(runtime.starts_with("/tmp/logilux-audio-qa-"));
        let dump = Command::new("pw-dump").output().unwrap();
        assert!(dump.status.success());
        let nodes: Vec<serde_json::Value> = serde_json::from_slice(&dump.stdout).unwrap();
        assert!(
            !nodes
                .iter()
                .any(|node| node["type"] == "PipeWire:Interface:Device")
        );
        tempfile::Builder::new()
            .permissions(fs::Permissions::from_mode(0o700))
            .tempdir_in(runtime)
            .unwrap()
    }

    #[test]
    #[ignore = "requires tests/private_audio.py and the matching LOGILUX_QA_PLAYBACK_HELPER"]
    fn manual_microphone_start_rejects_a_replacement_with_the_same_name() {
        use crate::audio::{CaptureChoice, pactl, sources};
        use crate::model::{DeviceSettings, Profile};

        let root = private_sound_server();
        let helper =
            fs::canonicalize(std::env::var_os("LOGILUX_QA_PLAYBACK_HELPER").unwrap()).unwrap();
        let mut service = Service::bind_with_audio_helper(root.path(), &helper).unwrap();
        let device = "fixture-microphone";
        let mut profile = Profile::new("Manual microphone").unwrap();
        profile
            .devices
            .insert(device.into(), DeviceSettings::default());
        let profile = service.store.save_profile(&profile, 0).unwrap();

        let module = |args: &[&str]| {
            String::from_utf8(pactl(args).unwrap())
                .unwrap()
                .trim()
                .to_owned()
        };
        let bus = module(&[
            "load-module",
            "module-null-sink",
            "sink_name=manual_test_bus",
            "channels=1",
            "channel_map=mono",
        ]);
        let source_name = "manual_test_input";
        let load_source = || {
            module(&[
                "load-module",
                "module-remap-source",
                "master=manual_test_bus.monitor",
                "source_name=manual_test_input",
                "channels=1",
                "channel_map=mono",
                "master_channel_map=mono",
            ])
        };
        let selection = || {
            let source = sources()
                .unwrap()
                .into_iter()
                .find(|source| source.name == source_name)
                .unwrap();
            assert!(!source.monitor && !source.processed);
            CaptureChoice::Selected {
                selected_source: source.name,
                serial: source.serial.unwrap(),
            }
        };
        let original = load_source();
        let stale = selection();
        pactl(&["unload-module", &original]).unwrap();
        let replacement = load_source();
        let current = selection();
        assert_ne!(stale, current);
        let start = |source| Request::StartMicrophone {
            source,
            profile_id: profile.id,
            device_id: device.into(),
            expected_revision: profile.revision,
        };
        let error = service.dispatch(start(stale.clone())).unwrap_err();
        assert!(
            error
                .to_string()
                .contains("The selected microphone changed"),
            "{error}"
        );
        assert!(service.voice_job.is_none());
        assert!(!sources().unwrap().iter().any(|source| source.processed));

        service.dispatch(start(current.clone())).unwrap();
        let active = service.microphone_status().unwrap();
        assert!(active.running(), "{active:?}");
        assert_eq!(
            active.settings.unwrap().selected_source_serial,
            current.selected_serial()
        );
        let error = service
            .dispatch(Request::RestartMicrophone {
                source: stale,
                profile_id: profile.id,
                device_id: device.into(),
                expected_revision: profile.revision,
            })
            .unwrap_err();
        assert!(
            error
                .to_string()
                .contains("The selected microphone changed"),
            "{error}"
        );
        let retained = service.microphone_status().unwrap();
        assert!(retained.running(), "{retained:?}");
        assert_eq!(retained.output, active.output);
        assert_eq!(
            retained.settings.unwrap().selected_source_serial,
            current.selected_serial()
        );

        service.dispatch(Request::StopMicrophone).unwrap();
        pactl(&["unload-module", &replacement]).unwrap();
        pactl(&["unload-module", &bus]).unwrap();
    }

    #[test]
    #[ignore = "requires tests/private_audio.py and the matching LOGILUX_QA_PLAYBACK_HELPER"]
    fn linked_microphone_changes_processing_without_replacing_capture_or_source() {
        use crate::model::{DeviceSettings, Profile};
        let root = private_sound_server();
        let helper =
            fs::canonicalize(std::env::var_os("LOGILUX_QA_PLAYBACK_HELPER").unwrap()).unwrap();
        let mut service = Service::bind_with_audio_helper(root.path(), &helper).unwrap();
        let device = "fixture-microphone";
        let mut baseline = Profile::new("Manual microphone").unwrap();
        let mut settings = DeviceSettings::default();
        settings.voice.bypass = true;
        baseline.devices.insert(device.into(), settings.clone());
        let baseline = service.store.save_profile(&baseline, 0).unwrap();
        let mut game = Profile::new("Linked microphone").unwrap();
        game.application = Some("steam:730".into());
        game.follow_microphone = true;
        settings.voice.bypass = false;
        settings.voice.eq[5] = 6.;
        settings.voice.ratio = 1.;
        settings.voice.gate_db = -70.;
        game.devices.insert(device.into(), settings);
        let game = service.store.save_profile(&game, 0).unwrap();
        service.refresh_application_focus().unwrap();
        service.reconcile_profile_microphone(Some(game.id), Instant::now());
        assert!(service.voice_status().output.is_empty());

        let input = "logilux_profile_mic_test";
        let source = format!("{input}.monitor");
        let module = crate::audio::pactl(&[
            "load-module",
            "module-null-sink",
            "sink_name=logilux_profile_mic_test",
            "rate=48000",
            "channels=1",
            "channel_map=mono",
        ])
        .unwrap();
        let module = std::str::from_utf8(&module).unwrap().trim();
        assert!(matches!(
            service.dispatch(Request::StartMicrophone {
                source: source.clone().into(),
                profile_id: baseline.id,
                device_id: device.into(),
                expected_revision: baseline.revision - 1,
            }),
            Err(Error::Store(crate::store::StoreError::Conflict))
        ));
        assert!(service.voice_job.is_none());
        service
            .dispatch(Request::StartMicrophone {
                source: source.clone().into(),
                profile_id: baseline.id,
                device_id: device.into(),
                expected_revision: baseline.revision,
            })
            .unwrap();
        let output = service.voice_status().output;
        let known_source = || {
            let rows: Vec<serde_json::Value> = serde_json::from_slice(
                &crate::audio::pactl(&["--format=json", "list", "sources"]).unwrap(),
            )
            .unwrap();
            let row = rows.iter().find(|row| row["name"] == output).unwrap();
            (
                row["index"].clone(),
                row["properties"]["object.serial"].clone(),
            )
        };
        let exported = known_source();
        let helper_pids = || {
            let mut matching = std::collections::BTreeSet::new();
            for entry in fs::read_dir("/proc/self/task").unwrap().flatten() {
                let children =
                    fs::read_to_string(entry.path().join("children")).unwrap_or_default();
                for pid in children.split_whitespace() {
                    if fs::read_link(format!("/proc/{pid}/exe")).ok().as_ref() == Some(&helper) {
                        matching.insert(pid.to_owned());
                    }
                }
            }
            matching
        };
        let pids = helper_pids();
        assert_eq!(pids.len(), 2);

        let tone = root.path().join("voice-tone.f32");
        let signal: Vec<u8> = (0..48000 * 10)
            .flat_map(|frame| {
                (0.04 * (std::f32::consts::TAU * 1000. * frame as f32 / 48000.).sin()).to_le_bytes()
            })
            .collect();
        fs::write(&tone, signal).unwrap();
        let captured = root.path().join("voice-capture.f32");
        let consumer = Command::new("parec")
            .args([
                "--raw",
                "--format=float32le",
                "--rate=48000",
                "--channels=1",
                "--latency-msec=10",
                "--property=node.dont-reconnect=true",
                "--device",
            ])
            .arg(&output)
            .stdin(Stdio::null())
            .stdout(Stdio::from(File::create(&captured).unwrap()))
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        let mut children = OwnedAudio(vec![consumer]);
        let producer = Command::new("pacat")
            .args([
                "--playback",
                "--raw",
                "--format=float32le",
                "--rate=48000",
                "--channels=1",
                "--channel-map=mono",
                "--latency-msec=10",
                "--device",
            ])
            .arg(input)
            .arg(&tone)
            .stdin(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        children.0.push(producer);

        const WINDOW_FRAMES: usize = 6000;
        let capture_len = || fs::metadata(&captured).unwrap().len() as usize;
        let mut measure = |foreground, expected: f32, after: usize| {
            let expected_rms = expected * std::f32::consts::FRAC_1_SQRT_2;
            let deadline = Instant::now() + Duration::from_secs(4);
            loop {
                service.reconcile_profile_microphone(foreground, Instant::now());
                let status = service.voice_status();
                assert!(status.error.is_none(), "{status:?}");
                let bytes = fs::read(&captured).unwrap();
                let total_frames = bytes.len() / 4;
                let followed = status.followed_profile.as_ref().map(|profile| profile.id);
                if total_frames >= after / 4 + 2 * WINDOW_FRAMES && followed == foreground {
                    let tail = &bytes[(total_frames - WINDOW_FRAMES) * 4..total_frames * 4];
                    let rms = (tail
                        .as_chunks::<4>()
                        .0
                        .iter()
                        .map(|frame| f32::from_le_bytes(*frame).powi(2))
                        .sum::<f32>()
                        / WINDOW_FRAMES as f32)
                        .sqrt();
                    if (rms - expected_rms).abs() < 0.006 {
                        assert_eq!(status.input, source);
                        assert_eq!(status.output, output);
                        assert_eq!(known_source(), exported);
                        assert_eq!(helper_pids(), pids);
                        return status.frames;
                    }
                }
                if Instant::now() >= deadline {
                    let captured_after = total_frames.saturating_sub(after / 4);
                    let window_count = (captured_after / WINDOW_FRAMES).min(8);
                    let first_frame = total_frames - window_count * WINDOW_FRAMES;
                    let recent = &bytes[first_frame * 4..total_frames * 4];
                    eprintln!(
                        "Linked microphone expected RMS {expected_rms:.6}. Frames since profile selection: {captured_after}."
                    );
                    let (windows, _) = recent.as_chunks::<{ WINDOW_FRAMES * 4 }>();
                    for (index, window) in windows.iter().enumerate() {
                        let (mut squared, mut peak) = (0., 0_f32);
                        let (mut quiet, mut longest_quiet) = (0, 0);
                        for &frame in window.as_chunks::<4>().0 {
                            let sample = f32::from_le_bytes(frame).abs();
                            squared += sample.powi(2);
                            peak = peak.max(sample);
                            quiet = if sample < 1e-8 { quiet + 1 } else { 0 };
                            longest_quiet = longest_quiet.max(quiet);
                        }
                        let rms = (squared / WINDOW_FRAMES as f32).sqrt();
                        let start = first_frame + index * WINDOW_FRAMES - after / 4;
                        eprintln!(
                            "capture +{start} frames: RMS {rms:.6}, peak {peak:.6}, longest quiet run {longest_quiet} frames"
                        );
                    }
                    panic!("linked microphone did not converge: {status:?}");
                }
                std::thread::sleep(Duration::from_millis(40));
            }
        };
        let before = measure(None, 0.04, 0);
        let linked = measure(Some(game.id), 0.08, capture_len());
        let restored = measure(None, 0.04, capture_len());
        assert!(restored > linked && linked > before);

        let mut unrelated = baseline.clone();
        let other_settings = &mut unrelated
            .devices
            .entry("another microphone".into())
            .or_default()
            .voice;
        other_settings.bypass = false;
        other_settings.eq[5] = 4.;
        let unrelated = service
            .store
            .save_profile(&unrelated, baseline.revision)
            .unwrap();
        let observed = service.snapshot().unwrap().voice.settings.unwrap();
        assert_eq!(observed.profile_id, baseline.id);
        assert_eq!(observed.device_id, device);
        assert!(!observed.update_pending);

        let mut changed = unrelated.clone();
        changed.devices.get_mut(device).unwrap().voice.eq[5] = 3.;
        let changed = service
            .store
            .save_profile(&changed, unrelated.revision)
            .unwrap();
        for _ in 0..2 {
            let Response::Snapshot(snapshot) = service.dispatch(Request::Snapshot).unwrap() else {
                panic!("expected microphone snapshot");
            };
            let observed = snapshot.voice.settings.unwrap();
            assert_eq!(observed.profile_id, changed.id);
            assert_eq!(observed.device_id, device);
            assert!(observed.update_pending);
        }

        assert!(matches!(
            service.dispatch(Request::RestartMicrophone {
                source: source.clone().into(),
                profile_id: changed.id,
                device_id: device.into(),
                expected_revision: unrelated.revision,
            }),
            Err(Error::Store(crate::store::StoreError::Conflict))
        ));
        let current = service.snapshot().unwrap().voice;
        let settings = current.settings.unwrap();
        assert_eq!(settings.revision, baseline.revision);
        assert!(settings.update_pending);
        assert_eq!(current.output, output);
        assert_eq!(known_source(), exported);

        let Response::MicrophoneRestarted(status) = service
            .dispatch(Request::RestartMicrophone {
                source: source.clone().into(),
                profile_id: changed.id,
                device_id: device.into(),
                expected_revision: changed.revision,
            })
            .unwrap()
        else {
            panic!("expected microphone restart status");
        };
        let settings = status.settings.unwrap();
        assert_eq!(settings.revision, changed.revision);
        assert!(!settings.update_pending);
        assert_eq!(status.input, source);
        assert_eq!(status.output, output);
        assert_eq!(known_source(), exported);

        service.stop_voice();
        let stopped = service.snapshot().unwrap().voice;
        assert_eq!(stopped.phase, "Stopped");
        assert!(stopped.settings.is_none());
        crate::audio::pactl(&["unload-module", module]).unwrap();
    }

    #[test]
    #[ignore = "requires tests/private_audio.py and the matching LOGILUX_QA_PLAYBACK_HELPER"]
    fn linked_playback_switches_live_audio_without_recreating_route_and_restores() {
        linked_playback_case(crate::model::PlaybackLayout::Stereo);
        linked_playback_case(crate::model::PlaybackLayout::Surround51);
    }

    fn linked_playback_case(layout: crate::model::PlaybackLayout) {
        use crate::model::{DeviceSettings, PlaybackLayout, Profile, SurroundRoom};
        let room_test = layout == PlaybackLayout::Surround51;
        let root = private_sound_server();
        let helper = PathBuf::from(std::env::var_os("LOGILUX_QA_PLAYBACK_HELPER").unwrap());
        let mut service = Service::bind_with_audio_helper(root.path(), &helper).unwrap();
        let device_id = "fixture-headset";
        let mut desktop = Profile::new("Playback baseline").unwrap();
        desktop.devices.insert(
            device_id.into(),
            DeviceSettings {
                playback_layout: layout,
                ..Default::default()
            },
        );
        let desktop = service.store.save_profile(&desktop, 0).unwrap();
        let mut game = Profile::new("Playback linked app").unwrap();
        game.application = Some("steam:730".into());
        game.follow_playback_eq = true;
        game.devices = desktop.devices.clone();
        let settings = game.devices.get_mut(device_id).unwrap();
        if room_test {
            settings.surround_room = SurroundRoom::Sports;
        } else {
            settings.eq[5] = 6.;
        }
        let game = service.store.save_profile(&game, 0).unwrap();
        let mut surround = Profile::new("Different format").unwrap();
        surround.application = Some("steam:440".into());
        surround.follow_playback_eq = true;
        surround.devices = desktop.devices.clone();
        surround.devices.get_mut(device_id).unwrap().playback_layout = if room_test {
            PlaybackLayout::Stereo
        } else {
            PlaybackLayout::Surround51
        };
        let surround = service.store.save_profile(&surround, 0).unwrap();
        service.refresh_application_focus().unwrap();
        let (baseline, owner) = service
            .playback_settings(desktop.id, device_id, desktop.revision)
            .unwrap();
        service.playback_job = Some(if room_test {
            let target = crate::playback::target::OutputTarget::from_pactl(
                &crate::audio::pactl(&["--format=json", "list", "sinks"]).unwrap(),
                "logilux_qa_baseline",
            )
            .unwrap();
            crate::playback::PlaybackJob::start_with_target_until(
                root.path(),
                target,
                crate::playback::PlaybackConfig {
                    surround_output: crate::playback::SurroundOutput::LogiluxHeadphones,
                    ..baseline
                },
                owner.clone(),
                &helper,
                Instant::now() + Duration::from_secs(5),
                &mut None,
            )
            .unwrap()
        } else {
            crate::playback::PlaybackJob::start_with_helper(
                root.path(),
                "logilux_qa_baseline",
                baseline.gains,
                owner.clone(),
                &helper,
            )
            .unwrap()
        });
        let first = service.playback_status();
        let endpoint = || {
            let rows: Vec<serde_json::Value> = serde_json::from_slice(
                &crate::audio::pactl(&["--format=json", "list", "sinks"]).unwrap(),
            )
            .unwrap();
            let row = rows.iter().find(|row| row["name"] == first.output).unwrap();
            (
                row["index"].clone(),
                row["properties"]["object.serial"].clone(),
            )
        };
        let sink_identity = endpoint();

        let tone = root.path().join("tone.f32");
        let tone_sample =
            |frame: usize| 0.08 * (std::f32::consts::TAU * 1000. * frame as f32 / 48000.).sin();
        let channels = if room_test { 6 } else { 2 };
        let samples: Vec<u8> = (0..48000 * 10)
            .flat_map(|frame| {
                let value = tone_sample(frame);
                (0..channels).flat_map(move |channel| {
                    if !room_test || channel == 2 {
                        value
                    } else {
                        0.
                    }
                    .to_le_bytes()
                })
            })
            .collect();
        let baseline_rms = if room_test {
            let mut renderer = crate::playback::SurroundStream::for_layout(layout).unwrap();
            let energy: f32 = (0..12000)
                .map(|frame| {
                    let mut input = [0.; 8];
                    input[2] = tone_sample(frame);
                    renderer.render_frame(&input)[0].powi(2)
                })
                .skip(6000)
                .sum();
            (energy / 6000.).sqrt()
        } else {
            0.08 * std::f32::consts::FRAC_1_SQRT_2
        };
        fs::write(&tone, samples).unwrap();
        let captured = root.path().join("capture.f32");
        let consumer = Command::new("parec")
            .args([
                "--raw",
                "--format=float32le",
                "--rate=48000",
                "--channels=2",
                "--device=logilux_qa_baseline.monitor",
                "--latency-msec=10",
            ])
            .stdin(Stdio::null())
            .stdout(Stdio::from(File::create(&captured).unwrap()))
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        let mut children = OwnedAudio(vec![consumer]);
        let producer = Command::new("pacat")
            .args([
                "--playback",
                "--raw",
                "--format=float32le",
                "--rate=48000",
                &format!("--channels={channels}"),
                if room_test {
                    "--channel-map=front-left,front-right,front-center,lfe,rear-left,rear-right"
                } else {
                    "--channel-map=front-left,front-right"
                },
                "--latency-msec=10",
                "--device",
            ])
            .arg(&first.output)
            .arg(&tone)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        children.0.push(producer);

        let capture_len = || fs::metadata(&captured).unwrap().len() as usize;
        let mut wait_gain = |foreground, expected: f32, after: usize| {
            let deadline = Instant::now() + Duration::from_secs(4);
            loop {
                service.reconcile_profile_playback(foreground, Instant::now());
                let status = service.playback_status();
                assert!(status.error.is_none(), "{status:?}");
                let bytes = fs::read(&captured).unwrap();
                let total_frames = bytes.len() / 8;
                let expected_profile = foreground.filter(|id| *id == game.id);
                let followed = status
                    .followed_profile
                    .as_ref()
                    .map(|profile| profile.profile_id);
                if total_frames >= after / 8 + 12000 && followed == expected_profile {
                    let start = (total_frames - 6000) * 8;
                    let tail = &bytes[start..total_frames * 8];
                    let rms = (tail
                        .as_chunks::<8>()
                        .0
                        .iter()
                        .map(|frame| f32::from_le_bytes(frame[..4].try_into().unwrap()).powi(2))
                        .sum::<f32>()
                        / 6000.)
                        .sqrt();
                    if (rms / expected - 1.).abs() < 0.1 {
                        if room_test {
                            assert_eq!(
                                status.room,
                                if expected_profile.is_some() {
                                    SurroundRoom::Sports
                                } else {
                                    SurroundRoom::Gaming
                                }
                            );
                            assert_eq!(status.gains, baseline.gains);
                            assert_eq!(status.levels, baseline.levels);
                        }
                        assert_eq!(status.owner.as_ref(), Some(&owner));
                        assert_eq!(status.output, first.output);
                        assert_eq!(status.target, first.target);
                        assert_eq!(endpoint(), sink_identity);
                        return status.frames;
                    }
                }
                assert!(
                    Instant::now() < deadline,
                    "linked EQ did not converge: {status:?}"
                );
                std::thread::sleep(Duration::from_millis(40));
            }
        };
        let before = wait_gain(None, baseline_rms, 0);
        let following = wait_gain(
            Some(game.id),
            baseline_rms * if room_test { 1.526 } else { 2. },
            capture_len(),
        );
        assert!(following > before);
        let restored = wait_gain(None, baseline_rms, capture_len());
        assert!(restored > following);
        let fallback = wait_gain(Some(surround.id), baseline_rms, capture_len());
        assert!(fallback > restored);
        assert!(service.playback_follow_notice.is_some());
        service.stop_playback();
        assert_eq!(service.playback_status().phase, "Stopped");
    }

    #[test]
    fn transient_g522_read_error_preserves_names_until_connection_changes() {
        use std::os::unix::fs::symlink;
        let fixture = tempfile::tempdir().unwrap();
        let sysfs = fixture.path().join("sys");
        let usb = sysfs.join("devices/usb5/5-2");
        let interface = usb.join("interface3");
        let class = sysfs.join("class/hidraw/hidraw9999");
        fs::create_dir_all(&class).unwrap();
        fs::create_dir_all(&interface).unwrap();
        fs::write(usb.join("idVendor"), "046d\n").unwrap();
        fs::write(usb.join("idProduct"), "0b18\n").unwrap();
        fs::write(usb.join("product"), "G522 LIGHTSPEED - Wireless Mode\n").unwrap();
        fs::write(interface.join("bInterfaceNumber"), "03\n").unwrap();
        let original = interface.join("HID-a");
        let replacement = interface.join("HID-b");
        for path in [&original, &replacement] {
            fs::create_dir_all(path).unwrap();
            fs::write(path.join("uevent"), "HID_ID=0003:0000046D:00000B18\n").unwrap();
            fs::write(
                path.join("report_descriptor"),
                [
                    0x06, 0xa0, 0xff, 0x85, 0x50, 0x75, 8, 0x95, 63, 0x81, 0, 0x91, 0,
                ],
            )
            .unwrap();
        }
        let endpoint = class.join("device");
        symlink(&original, &endpoint).unwrap();
        let (devices, connections) = crate::devices::discover_with_connections(&sysfs);
        let [device] = devices.as_slice() else {
            panic!("expected one headset")
        };
        assert!(!device.hid_path.as_ref().unwrap().exists());
        let id = device.id.clone();
        let connection = connections.observed_hid(device).unwrap().clone();
        let exe = std::env::current_exe().unwrap();
        let mut service =
            Service::bind_with_platform(&fixture.path().join("state"), exe.clone(), &exe, &sysfs)
                .unwrap();
        let mut scan = crate::devices::centurion::ParametricNameScan::default();
        scan.names.insert(0, "Reference".into());
        service.headset_preset_names.insert(
            id.clone(),
            HeadsetPresetNames {
                connection: connection.clone(),
                scan,
            },
        );
        for request in [
            Request::AutomaticReadDevice {
                device_id: id.clone(),
                connection_epoch: 1,
            },
            Request::ProbeDevice {
                device_id: id.clone(),
            },
        ] {
            assert!(service.dispatch(request).is_err());
            assert_eq!(
                service.headset_preset_names[&id].scan.names[&0],
                "Reference"
            );
            assert_eq!(service.headset_preset_names[&id].connection, connection);
        }
        fs::remove_file(&endpoint).unwrap();
        symlink(&replacement, &endpoint).unwrap();
        assert!(
            service
                .dispatch(Request::AutomaticReadDevice {
                    device_id: id.clone(),
                    connection_epoch: 2
                })
                .is_err()
        );
        assert!(
            service
                .headset_preset_names
                .get(&id)
                .is_none_or(|names| names.scan.names.is_empty())
        );
    }

    #[test]
    fn cached_headset_battery_is_cleared_on_same_id_reconnection() {
        use std::os::unix::fs::symlink;

        let fixture = tempfile::tempdir().unwrap();
        let sysfs = fixture.path().join("sys");
        let class = sysfs.join("class/hidraw/hidraw9999");
        let original = sysfs.join("devices/receiver-a");
        let replacement = sysfs.join("devices/receiver-b");
        fs::create_dir_all(&class).unwrap();
        for path in [&original, &replacement] {
            fs::create_dir_all(path).unwrap();
            fs::write(
                path.join("uevent"),
                "HID_ID=0003:0000046D:00000AF7\nHID_PHYS=usb-fixture/input0\n",
            )
            .unwrap();
        }
        let endpoint = class.join("device");
        symlink(original, &endpoint).unwrap();
        let exe = std::env::current_exe().unwrap();
        let mut service =
            Service::bind_with_platform(&fixture.path().join("state"), exe.clone(), &exe, &sysfs)
                .unwrap();
        let (mut devices, connections) = crate::devices::discover_with_connections(&sysfs);
        assert_eq!(devices.len(), 1);
        let id = devices[0].id.clone();
        let mut scan = crate::devices::centurion::ParametricNameScan::default();
        scan.names.insert(0, "Reference".into());
        service.headset_preset_names.insert(
            id.clone(),
            HeadsetPresetNames {
                connection: connections.observed_hid(&devices[0]).unwrap().clone(),
                scan,
            },
        );
        let live = crate::devices::centurion::HeadsetState {
            battery: Some(62),
            charging: true,
            sidetone: Some(40),
            sleep_minutes: None,
            battery_saver: None,
            mic_led: None,
            hardware_mic_muted: None,
            prompt_frequency: None,
            prompt_sound: None,
            diagnostics: Vec::new(),
            onboard_eq: None,
            onboard_parametric_eq: None,
            onboard_parametric_slots: None,
            onboard_parametric_names: BTreeMap::new(),
            lighting: None,
            signature_lighting: Default::default(),
        };
        service.remember_headset_battery(&connections, &devices[0], &live);
        service.decorate_headset_batteries(&connections, &mut devices);
        assert_eq!(devices[0].battery, Some(62));
        assert_eq!(devices[0].status, "Last reading: charging");
        assert_eq!(
            service.headset_preset_names[&id].scan.names[&0],
            "Reference"
        );

        let partial = crate::devices::centurion::HeadsetState {
            battery: None,
            charging: false,
            ..live.clone()
        };
        service.remember_headset_battery(&connections, &devices[0], &partial);
        assert!(service.headset_batteries.is_empty());
        let mut current = crate::devices::discover(&sysfs);
        service.decorate_headset_batteries(&connections, &mut current);
        assert!(current[0].battery.is_none());
        service.remember_headset_battery(&connections, &devices[0], &live);

        fs::remove_file(&endpoint).unwrap();
        symlink(replacement, &endpoint).unwrap();
        let (mut devices, connections) = crate::devices::discover_with_connections(&sysfs);
        assert_eq!(devices.len(), 1);
        assert_eq!(devices[0].id, id);
        service.decorate_headset_batteries(&connections, &mut devices);
        assert_eq!(devices[0].battery, None);
        assert!(service.headset_batteries.is_empty());
        assert!(service.headset_preset_names.is_empty());
    }

    #[test]
    fn wheel_lighting_requests_confirm_brightness_and_animation_independently() {
        use crate::devices::wheel::{
            Adjustment, LightingEffectChange, TuningChange, TuningKind, tests::interface,
        };
        let fixture = tempfile::tempdir().unwrap();
        let sysfs = fixture.path().join("sys");
        let wheel = interface(&sysfs, "hidraw1", "3-1", "C276", "logitech-dd");
        fs::write(
            wheel.parent().unwrap().join("product"),
            "RS50 Base for PlayStation/PC",
        )
        .unwrap();
        for (file, value) in [
            ("wheel_range", "540"),
            ("wheel_mode", "desktop"),
            ("wheel_led_brightness", "70"),
            ("wheel_led_effect", "3"),
            ("wheel_led_slot", "0"),
        ] {
            fs::write(wheel.join(file), format!("{value}\n")).unwrap();
        }
        let exe = std::env::current_exe().unwrap();
        let mut service =
            Service::bind_with_platform(&fixture.path().join("state"), exe.clone(), &exe, &sysfs)
                .unwrap();
        let id = crate::devices::discover(&sysfs)[0].id.clone();
        let before = service.snapshot().unwrap().wheels[&id];
        let brightness = before.tuning.led_brightness.unwrap();
        let adjust = |change| Request::AdjustWheel {
            device_id: id.clone(),
            change,
        };
        let brightness_request = adjust(Adjustment::Tuning(TuningChange {
            kind: TuningKind::LedBrightness,
            connection: brightness.connection.unwrap(),
            expected_slot: None,
            expected_value: 70,
            value: 45,
        }));
        let Response::WheelSettings {
            device_id,
            settings: after,
        } = service.dispatch(brightness_request).unwrap()
        else {
            panic!("expected lighting response")
        };
        assert_eq!(device_id, id);
        assert_eq!(after.tuning.led_brightness.unwrap().value, 45);
        assert_eq!(after.lighting_effect, before.lighting_effect);
        let effect_request = adjust(Adjustment::LightingEffect(LightingEffectChange {
            expected: after.lighting_effect.unwrap(),
            effect: 2,
        }));
        let Response::WheelSettings {
            settings: after, ..
        } = service.dispatch(effect_request).unwrap()
        else {
            panic!("expected lighting response")
        };
        assert_eq!(after.lighting_effect.unwrap().effect, 2);
        assert_eq!(after.tuning.led_brightness.unwrap().value, 45);
        assert_eq!(
            fs::read_to_string(wheel.join("wheel_led_brightness")).unwrap(),
            "45\n"
        );
        assert_eq!(
            fs::read_to_string(wheel.join("wheel_led_effect")).unwrap(),
            "2\n"
        );
        assert_eq!(
            fs::read_to_string(wheel.join("wheel_led_slot")).unwrap(),
            "0\n"
        );
    }

    #[test]
    fn wheel_rgb_slot_requests_apply_exact_pattern_and_name() {
        use crate::devices::wheel::{
            Adjustment, LightingSlotChange, SlotEdit, SlotName, tests::interface,
        };
        let fixture = tempfile::tempdir().unwrap();
        let sysfs = fixture.path().join("sys");
        let wheel = interface(&sysfs, "hidraw1", "3-1", "C276", "logitech-dd");
        fs::write(
            wheel.parent().unwrap().join("product"),
            "RS50 Base for PlayStation/PC",
        )
        .unwrap();
        for (file, value) in [
            ("wheel_range", "540"),
            ("wheel_mode", "desktop"),
            ("wheel_profile", "0"),
            ("wheel_led_effect", "5"),
            ("wheel_led_slot", "1"),
            ("wheel_led_slot_name", "Original"),
            ("wheel_led_direction", "0"),
            (
                "wheel_led_colors",
                "112233 112233 112233 112233 112233 112233 112233 112233 112233 112233",
            ),
        ] {
            fs::write(wheel.join(file), format!("{value}\n")).unwrap();
        }
        let exe = std::env::current_exe().unwrap();
        let mut service =
            Service::bind_with_platform(&fixture.path().join("state"), exe.clone(), &exe, &sysfs)
                .unwrap();
        let id = crate::devices::discover(&sysfs)[0].id.clone();
        let expected = service.snapshot().unwrap().wheels[&id]
            .lighting_slot
            .unwrap();
        let adjust = |change| Request::AdjustWheel {
            device_id: id.clone(),
            change: Adjustment::LightingSlot(Box::new(change)),
        };
        let pattern = LightingSlotChange {
            expected,
            edit: SlotEdit::Pattern {
                direction: 3,
                colors: [[0x12, 0x34, 0x56]; 10],
            },
        };
        let Response::WheelSettings {
            device_id,
            settings,
        } = service.dispatch(adjust(pattern)).unwrap()
        else {
            panic!("expected lighting response")
        };
        assert_eq!(device_id, id);
        let slot = settings.lighting_slot.unwrap();
        assert_eq!(slot.pattern.unwrap().colors, [[0x12, 0x34, 0x56]; 10]);
        assert_eq!(slot.pattern.unwrap().direction, 3);
        let rename = LightingSlotChange {
            expected: slot,
            edit: SlotEdit::Name(SlotName::encode("Race Day").unwrap()),
        };
        let Response::WheelSettings { settings, .. } = service.dispatch(adjust(rename)).unwrap()
        else {
            panic!("expected rename response")
        };
        assert_eq!(
            SlotName::decode(&settings.lighting_slot.unwrap().name.unwrap().name),
            Some("Race Day")
        );
        assert_eq!(settings.lighting_slot.unwrap().pattern, slot.pattern);
        assert!(service.dispatch(adjust(pattern)).is_err());
        assert_eq!(
            fs::read_to_string(wheel.join("wheel_led_slot")).unwrap(),
            "1\n"
        );
    }

    #[test]
    fn wheel_firmware_versions_use_the_bound_driver_and_selected_wheel() {
        use crate::devices::{firmware::Component, wheel::tests::interface};
        let fixture = tempfile::tempdir().unwrap();
        let sysfs = fixture.path().join("sys");
        let rs50 = interface(&sysfs, "hidraw1", "3-1", "C276", "logitech-dd");
        let pro = interface(&sysfs, "hidraw2", "3-2", "C272", "logitech-dd");
        for (wheel, product, versions) in [
            (
                &rs50,
                "RS50 Base for PlayStation/PC",
                "base: U1 65.03.B0038\nmotor: SC 02.01.B0042\n",
            ),
            (
                &pro,
                "Logitech PRO Racing Wheel",
                "base: U2 10.02.B0009\nmotor: ?\n",
            ),
        ] {
            fs::write(wheel.parent().unwrap().join("product"), product).unwrap();
            fs::write(wheel.join("wheel_range"), "540\n").unwrap();
            fs::write(wheel.join("wheel_mode"), "desktop\n").unwrap();
            fs::write(wheel.join("wheel_profile"), "0\n").unwrap();
            fs::write(wheel.join("wheel_firmware"), versions).unwrap();
        }
        let exe = std::env::current_exe().unwrap();
        let mut service =
            Service::bind_with_platform(&fixture.path().join("state"), exe.clone(), &exe, &sysfs)
                .unwrap();
        let devices = crate::devices::discover(&sysfs);
        let rs50_id = &devices
            .iter()
            .find(|device| device.usb_id == "046d:c276")
            .unwrap()
            .id;
        let pro_id = &devices
            .iter()
            .find(|device| device.usb_id == "046d:c272")
            .unwrap()
            .id;
        let snapshot = service.snapshot().unwrap();
        assert!(snapshot.wheels[rs50_id].firmware_access.is_some());
        assert!(snapshot.wheels[pro_id].firmware_access.is_some());
        let request = |id: &str| Request::FirmwareVersions {
            device_id: id.into(),
            connection_epoch: 1,
        };
        let Response::FirmwareVersions {
            device_id,
            versions,
        } = service.dispatch(request(rs50_id)).unwrap()
        else {
            panic!("expected wheel firmware versions");
        };
        assert_eq!(&device_id, rs50_id);
        assert_eq!(versions[0].component, Component::WheelBase);
        assert_eq!(versions[0].entities[0].version, "U1 65.03.B0038");
        assert_eq!(versions[1].component, Component::WheelMotor);
        assert_eq!(versions[1].entities[0].version, "SC 02.01.B0042");
        let Response::FirmwareVersions {
            device_id,
            versions,
        } = service.dispatch(request(pro_id)).unwrap()
        else {
            panic!("expected wheel firmware versions");
        };
        assert_eq!(&device_id, pro_id);
        assert_eq!(versions[0].entities[0].version, "U2 10.02.B0009");
        assert!(versions[1].entities.is_empty());
        assert!(versions[1].issue.is_some());
        fs::write(rs50.join("wheel_firmware"), "base: invalid\n").unwrap();
        assert!(service.dispatch(request(rs50_id)).is_err());
        // A second candidate on the same physical wheel must not supply an arbitrary version.
        let other = interface(&sysfs, "hidraw3", "3-2", "C272", "logitech-dd");
        // The extra firmware interface does not expose a range. It still
        // makes the firmware identity ambiguous.
        assert!(
            service.snapshot().unwrap().wheels[pro_id]
                .firmware_access
                .is_some()
        );
        fs::write(
            other.join("wheel_firmware"),
            "base: U3 11.02.B0009\nmotor: ?\n",
        )
        .unwrap();
        assert!(
            service.snapshot().unwrap().wheels[pro_id]
                .firmware_access
                .is_none()
        );
        assert!(service.dispatch(request(pro_id)).is_err());
    }

    #[test]
    fn wheel_accessory_requests_confirm_mode_specific_controls() {
        use crate::devices::wheel::{AccessoryChange, AccessoryMode, tests::interface};
        let fixture = tempfile::tempdir().unwrap();
        let sysfs = fixture.path().join("sys");
        let wheel = interface(&sysfs, "hidraw1", "3-1", "C276", "logitech-dd");
        fs::write(
            wheel.parent().unwrap().join("product"),
            "RS50 Base for PlayStation/PC",
        )
        .unwrap();
        for (file, value) in [
            ("wheel_range", "540\n"),
            ("wheel_mode", "desktop\n"),
            ("wheel_profile", "0\n"),
            ("wheel_accessory", "RS Shifter & Handbrake\n"),
            ("wheel_accessory_mode", "shifter\n"),
            ("wheel_shift_actuation", "40\n"),
            ("wheel_handbrake_actuation", "45\n"),
        ] {
            fs::write(wheel.join(file), value).unwrap();
        }
        let exe = std::env::current_exe().unwrap();
        let mut service =
            Service::bind_with_platform(&fixture.path().join("state"), exe.clone(), &exe, &sysfs)
                .unwrap();
        let id = crate::devices::discover(&sysfs)[0].id.clone();
        let connection = service.snapshot().unwrap().wheels[&id]
            .accessory_access
            .unwrap();
        let request = |change| Request::WheelAccessory {
            device_id: id.clone(),
            connection_epoch: 1,
            connection,
            change,
        };
        let (mut client, stream) = UnixStream::pair().unwrap();
        let wire = WireRequest {
            client_version: Some(BUILD_VERSION.into()),
            deadline_monotonic_ns: None,
            version: VERSION,
            id: 1,
            request: request(None),
        };
        serde_json::to_writer(&mut client, &wire).unwrap();
        client.write_all(b"\n").unwrap();
        dispatch_preloaded(&mut service, stream);
        assert!(service.wheel_read.is_some());
        assert!(matches!(
            service.dispatch(Request::Snapshot).unwrap(),
            Response::Snapshot(_)
        ));
        for (request, request_id) in [
            (request(None), 2),
            (
                Request::WheelPedalCurve {
                    device_id: id.clone(),
                    connection_epoch: 1,
                    axis: crate::devices::wheel::PedalAxis::Throttle,
                    connection,
                    change: None,
                },
                3,
            ),
        ] {
            let (mut second, stream) = UnixStream::pair().unwrap();
            serde_json::to_writer(
                &mut second,
                &WireRequest {
                    id: request_id,
                    request,
                    client_version: Some(BUILD_VERSION.into()),
                    deadline_monotonic_ns: None,
                    version: VERSION,
                },
            )
            .unwrap();
            second.write_all(b"\n").unwrap();
            dispatch_preloaded(&mut service, stream);
            let reply: WireResponse =
                serde_json::from_slice(&read_message(BufReader::new(second)).unwrap()).unwrap();
            assert!(match reply.result.unwrap() {
                Response::WheelAccessoryBusy {
                    device_id,
                    connection: reported,
                } => request_id == 2 && device_id == id && reported == connection,
                Response::WheelPedalCurveBusy {
                    device_id,
                    connection: reported,
                    ..
                } => request_id == 3 && device_id == id && reported == connection,
                _ => false,
            });
        }
        let until = Instant::now() + Duration::from_secs(2);
        while service.wheel_read.is_some() && Instant::now() < until {
            service.poll_wheel_read().unwrap();
            std::thread::sleep(Duration::from_millis(1));
        }
        assert!(service.wheel_read.is_none());
        let reply: WireResponse =
            serde_json::from_slice(&read_message(BufReader::new(client)).unwrap()).unwrap();
        let Response::WheelAccessory { device_id, state } = reply.result.unwrap() else {
            panic!("expected accessory state");
        };
        assert_eq!(device_id, id);
        assert_eq!(state.mode.unwrap().mode, AccessoryMode::Shifter);
        let change = AccessoryChange {
            expected: *state,
            value: 55,
        };
        let Response::WheelAccessory { state, .. } = service
            .dispatch(request(Some(Box::new(change.clone()))))
            .unwrap()
        else {
            panic!("expected shifter adjustment")
        };
        assert!(change.matches_after(&state));
        let stale = AccessoryChange {
            expected: *state,
            value: 60,
        };
        fs::write(wheel.join("wheel_accessory_mode"), "digital-handbrake\n").unwrap();
        assert!(service.dispatch(request(Some(Box::new(stale)))).is_err());
        let Response::WheelAccessory { state, .. } = service.dispatch(request(None)).unwrap()
        else {
            panic!("expected accessory state")
        };
        assert_eq!(state.mode.unwrap().mode, AccessoryMode::DigitalHandbrake);
        let change = AccessoryChange {
            expected: *state,
            value: 75,
        };
        let Response::WheelAccessory { state, .. } = service
            .dispatch(request(Some(Box::new(change.clone()))))
            .unwrap()
        else {
            panic!("expected handbrake adjustment")
        };
        assert!(change.matches_after(&state));
        assert_eq!(
            fs::read_to_string(wheel.join("wheel_shift_actuation")).unwrap(),
            "55\n"
        );
    }

    #[test]
    fn pedal_curve_service_requests_keep_axes_independent() {
        use crate::devices::wheel::{
            PedalAxis, PedalCurveChange, PedalCurveEdit, tests::interface,
        };
        let fixture = tempfile::tempdir().unwrap();
        let sysfs = fixture.path().join("sys");
        let wheel = interface(&sysfs, "hidraw1", "3-1", "C276", "logitech-dd");
        fs::write(
            wheel.parent().unwrap().join("product"),
            "RS50 Base for PlayStation/PC",
        )
        .unwrap();
        for (file, value) in [
            ("wheel_range", "540\n"),
            ("wheel_mode", "desktop\n"),
            ("wheel_profile", "0\n"),
            (
                "wheel_throttle_curve",
                "64/64 points loaded (0 = built-in curve)\n",
            ),
            ("wheel_throttle_sensitivity", "55\n"),
            ("wheel_throttle_deadzone", "0 0\n"),
            (
                "wheel_brake_curve",
                "0/64 points loaded (0 = built-in curve)\n",
            ),
            ("wheel_brake_sensitivity", "50\n"),
        ] {
            fs::write(wheel.join(file), value).unwrap();
        }
        let exe = std::env::current_exe().unwrap();
        let mut service =
            Service::bind_with_platform(&fixture.path().join("state"), exe.clone(), &exe, &sysfs)
                .unwrap();
        let id = crate::devices::discover(&sysfs)[0].id.clone();
        let access = service.snapshot().unwrap().wheels[&id].pedal_curve_access;
        let request = |axis: PedalAxis, change| Request::WheelPedalCurve {
            device_id: id.clone(),
            connection_epoch: 1,
            axis,
            connection: access[axis.index()].unwrap(),
            change,
        };
        let (mut client, stream) = UnixStream::pair().unwrap();
        let wire = WireRequest {
            client_version: Some(BUILD_VERSION.into()),
            deadline_monotonic_ns: None,
            version: VERSION,
            id: 1,
            request: request(PedalAxis::Throttle, None),
        };
        serde_json::to_writer(&mut client, &wire).unwrap();
        client.write_all(b"\n").unwrap();
        dispatch_preloaded(&mut service, stream);
        assert!(service.wheel_read.is_some());
        assert!(matches!(
            service.dispatch(Request::Snapshot).unwrap(),
            Response::Snapshot(_)
        ));
        let (mut second, stream) = UnixStream::pair().unwrap();
        serde_json::to_writer(
            &mut second,
            &WireRequest {
                id: 2,
                request: request(PedalAxis::Brake, None),
                ..wire
            },
        )
        .unwrap();
        second.write_all(b"\n").unwrap();
        dispatch_preloaded(&mut service, stream);
        let reply: WireResponse =
            serde_json::from_slice(&read_message(BufReader::new(second)).unwrap()).unwrap();
        assert!(matches!(
            reply.result.unwrap(),
            Response::WheelPedalCurveBusy {
                axis: PedalAxis::Brake,
                ..
            }
        ));
        let until = Instant::now() + Duration::from_secs(2);
        while service.wheel_read.is_some() && Instant::now() < until {
            service.poll_wheel_read().unwrap();
            std::thread::sleep(Duration::from_millis(1));
        }
        assert!(service.wheel_read.is_none());
        let reply: WireResponse =
            serde_json::from_slice(&read_message(BufReader::new(client)).unwrap()).unwrap();
        let Response::WheelPedalCurve {
            device_id,
            axis,
            state: Some(state),
        } = reply.result.unwrap()
        else {
            panic!("expected pedal response")
        };
        assert_eq!(device_id, id);
        assert_eq!(axis, PedalAxis::Throttle);
        let change = PedalCurveChange {
            expected: *state,
            edit: PedalCurveEdit::Sensitivity(65),
        };
        let Response::WheelPedalCurve {
            state: Some(after), ..
        } = service
            .dispatch(request(PedalAxis::Throttle, Some(Box::new(change))))
            .unwrap()
        else {
            panic!("expected pedal adjustment")
        };
        assert!(change.matches_after(*after));
        let change = PedalCurveChange {
            expected: *after,
            edit: PedalCurveEdit::Deadzone {
                lower: 5,
                upper: 10,
            },
        };
        let Response::WheelPedalCurve {
            state: Some(after), ..
        } = service
            .dispatch(request(PedalAxis::Throttle, Some(Box::new(change))))
            .unwrap()
        else {
            panic!("expected deadzone adjustment")
        };
        assert!(change.matches_after(*after));
        assert!(
            service
                .dispatch(request(PedalAxis::Throttle, Some(Box::new(change))))
                .is_err()
        );
        let Response::WheelPedalCurve {
            state: Some(brake),
            axis: PedalAxis::Brake,
            ..
        } = service.dispatch(request(PedalAxis::Brake, None)).unwrap()
        else {
            panic!("expected brake response")
        };
        assert_eq!(brake.loaded_points, 0);
        assert_eq!(brake.sensitivity.unwrap().value, 50);
        assert!(brake.deadzone.is_none());

        // With no settings to restore, shutdown need not await a driver read.
        let (release, held) = mpsc::channel();
        let result = service.wheel_adjustment.hold_test_read(held);
        service.wheel_read = Some(PendingWheelRead {
            reply: None,
            device_id: id.clone(),
            result,
            expires: Instant::now() + Duration::from_secs(6),
        });
        service.restore_profile_devices();
        assert!(service.wheel_adjustment.active());
        release.send(()).unwrap();
        let until = Instant::now() + Duration::from_secs(2);
        while service.wheel_read.is_some() && Instant::now() < until {
            service.poll_wheel_read().unwrap();
            std::thread::sleep(Duration::from_millis(1));
        }
        assert!(service.wheel_read.is_none());

        // A timed-out automatic read retains ownership until the driver returns.
        // Shutdown must still restore the fallback if it returns in time.
        let mut desktop = crate::model::Profile::new("Desktop").unwrap();
        desktop.devices.insert(
            id.clone(),
            crate::model::DeviceSettings {
                wheel_range: Some(540),
                ..Default::default()
            },
        );
        let desktop = service.store.save_profile(&desktop, 0).unwrap();
        service.store.select_profile(desktop.id).unwrap();
        let mut game = crate::model::Profile::new("Game").unwrap();
        game.application = Some("steam:730".into());
        game.follow_wheel_range = true;
        game.devices.insert(
            id.clone(),
            crate::model::DeviceSettings {
                wheel_range: Some(720),
                ..Default::default()
            },
        );
        let game = service.store.save_profile(&game, 0).unwrap();
        service.application_profiles = vec![desktop, game.clone()];
        let now = Instant::now();
        for at in [now, now + Duration::from_millis(400)] {
            service
                .reconcile_profile_devices(at, Some(game.id), Service::apply_profile_control)
                .unwrap();
        }
        assert_eq!(
            fs::read_to_string(wheel.join("wheel_range")).unwrap(),
            "720\n"
        );
        let (client, stream) = UnixStream::pair().unwrap();
        let (release, held) = mpsc::channel();
        let result = service.wheel_adjustment.hold_test_read(held);
        service.wheel_read = Some(PendingWheelRead {
            reply: Some((stream, 3, VERSION)),
            device_id: id.clone(),
            result,
            expires: Instant::now(),
        });
        service.poll_wheel_read().unwrap();
        assert!(service.wheel_read.as_ref().unwrap().reply.is_none());
        assert!(service.wheel_adjustment.active());
        let reply: WireResponse =
            serde_json::from_slice(&read_message(BufReader::new(client)).unwrap()).unwrap();
        assert!(reply.result.is_err());
        let release = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(50));
            release.send(()).unwrap();
        });
        service.restore_profile_devices();
        release.join().unwrap();
        assert!(!service.wheel_adjustment.active());
        assert_eq!(
            fs::read_to_string(wheel.join("wheel_range")).unwrap(),
            "540\n"
        );
    }

    #[test]
    fn direct_drive_combined_pedal_requests_read_and_verify_live_driver_state() {
        use crate::devices::wheel::{PedalChange, PedalMode, tests::interface};
        let fixture = tempfile::tempdir().unwrap();
        let sysfs = fixture.path().join("sys");
        let wheel = interface(&sysfs, "hidraw1", "3-1", "C272", "logitech-dd");
        fs::write(
            wheel.parent().unwrap().join("product"),
            "Logitech PRO Racing Wheel",
        )
        .unwrap();
        fs::write(wheel.join("wheel_range"), "540\n").unwrap();
        fs::write(wheel.join("wheel_mode"), "desktop\n").unwrap();
        let attribute = wheel.join("wheel_combined_pedals");
        fs::write(&attribute, "0\n").unwrap();
        let exe = std::env::current_exe().unwrap();
        let mut service =
            Service::bind_with_platform(&fixture.path().join("state"), exe.clone(), &exe, &sysfs)
                .unwrap();
        let id = crate::devices::discover(&sysfs)[0].id.clone();
        let access = service.snapshot().unwrap().wheels[&id]
            .combined_pedal_access
            .unwrap();
        let request = |change| Request::WheelCombinedPedals {
            device_id: id.clone(),
            connection_epoch: 1,
            connection: access,
            change,
        };
        assert!(
            matches!(service.dispatch(request(None)).unwrap(), Response::WheelCombinedPedals { device_id, state } if device_id == id && state.mode == PedalMode::Separate && state.connection == access && state.writable)
        );
        let change = PedalChange {
            connection: access,
            expected_mode: PedalMode::Separate,
            mode: PedalMode::AcceleratorBrake,
        };
        assert!(
            service
                .dispatch_until(request(Some(change)), Some(Instant::now()))
                .is_err()
        );
        assert_eq!(fs::read_to_string(&attribute).unwrap(), "0\n");
        assert!(
            matches!(service.dispatch(request(Some(change))).unwrap(), Response::WheelCombinedPedals {device_id, state} if device_id == id && state.mode == PedalMode::AcceleratorBrake)
        );
        assert_eq!(fs::read_to_string(&attribute).unwrap(), "1\n");
        assert!(service.dispatch(request(Some(change))).is_err());
        fs::write(&attribute, "0\n").unwrap();
        assert!(
            matches!(service.dispatch(request(None)).unwrap(), Response::WheelCombinedPedals {state, ..} if state.mode == PedalMode::Separate)
        );
    }

    #[test]
    fn calibrate_wheel_request_uses_the_observed_write_only_attribute() {
        use crate::devices::wheel::tests::interface;
        let fixture = tempfile::tempdir().unwrap();
        let sysfs = fixture.path().join("sys");
        let wheel = interface(&sysfs, "hidraw1", "3-1", "C272", "logitech-dd");
        fs::write(
            wheel.parent().unwrap().join("product"),
            "Logitech PRO Racing Wheel",
        )
        .unwrap();
        fs::write(wheel.join("wheel_range"), "540\n").unwrap();
        fs::write(wheel.join("wheel_mode"), "desktop\n").unwrap();
        let attribute = wheel.join("wheel_calibrate_here");
        fs::write(&attribute, "0\n").unwrap();
        let exe = std::env::current_exe().unwrap();
        let mut service =
            Service::bind_with_platform(&fixture.path().join("state"), exe.clone(), &exe, &sysfs)
                .unwrap();
        let id = crate::devices::discover(&sysfs)[0].id.clone();
        let connection = service.snapshot().unwrap().wheels[&id].calibration.unwrap();
        let request = |connection| Request::CalibrateWheel {
            device_id: id.clone(),
            connection_epoch: 1,
            connection,
        };
        assert!(
            service
                .dispatch_until(request(connection), Some(Instant::now()))
                .is_err()
        );
        assert!(service.dispatch(request([0; 6])).is_err());
        assert_eq!(fs::read_to_string(&attribute).unwrap(), "0\n");
        assert!(
            matches!(service.dispatch(request(connection)).unwrap(), Response::WheelCalibrated {device_id, connection: reported} if device_id == id && reported == connection)
        );
        assert_eq!(fs::read_to_string(&attribute).unwrap(), "1\n");
    }

    #[test]
    fn saved_wheel_range_applies_manually_and_restores_the_fallback_after_focus_loss() {
        use crate::devices::wheel::{Adjustment, RangeChange, tests::interface};
        use crate::model::{DeviceSettings, Profile};

        let fixture = tempfile::tempdir().unwrap();
        let sysfs = fixture.path().join("sys");
        let range =
            interface(&sysfs, "hidraw1", "3-1", "C262", "logitech-hidpp-device").join("range");
        fs::write(&range, "620\n").unwrap();
        let exe = std::env::current_exe().unwrap();
        let mut service =
            Service::bind_with_platform(&fixture.path().join("state"), exe.clone(), &exe, &sysfs)
                .unwrap();
        let id = crate::devices::discover(&sysfs)[0].id.clone();
        let mut desktop = Profile::new("Desktop").unwrap();
        desktop.devices.insert(
            id.clone(),
            DeviceSettings {
                wheel_range: Some(540),
                ..Default::default()
            },
        );
        let mut desktop = service.store.save_profile(&desktop, 0).unwrap();
        service.store.select_profile(desktop.id).unwrap();
        let mut game = Profile::new("Game").unwrap();
        game.application = Some("steam:730".into());
        game.follow_wheel_range = true;
        game.devices.insert(
            id.clone(),
            DeviceSettings {
                wheel_range: Some(720),
                ..Default::default()
            },
        );
        let game = service.store.save_profile(&game, 0).unwrap();
        let read = || fs::read_to_string(&range).unwrap();
        let saved_apply = |revision| Request::ApplyDevice {
            device_id: id.clone(),
            profile_id: desktop.id,
            expected_revision: revision,
            camera_connection: None,
        };
        assert!(service.dispatch(saved_apply(0)).is_err());
        assert_eq!(read(), "620\n");
        let Response::Applied(applied) = service.dispatch(saved_apply(desktop.revision)).unwrap()
        else {
            panic!("expected an Apply report");
        };
        assert_eq!(
            applied.report.applied,
            ["Steering range 540° (readback verified)"]
        );
        assert_eq!(read(), "540\n");

        let now = Instant::now();
        let settle = Duration::from_millis(400);
        let update = |service: &mut Service, foreground, at| {
            service
                .reconcile_profile_devices(at, foreground, Service::apply_profile_control)
                .unwrap();
        };
        // An imported fallback can be valid in storage but outside this driver's bounds.
        desktop.devices.get_mut(&id).unwrap().wheel_range = Some(90);
        service.application_profiles = vec![desktop.clone(), game.clone()];
        update(&mut service, Some(game.id), now);
        update(&mut service, Some(game.id), now + settle);
        assert_eq!(read(), "540\n");
        assert!(
            service
                .profile_devices
                .diagnostics()
                .any(|message| message.contains("180–900"))
        );

        desktop.devices.get_mut(&id).unwrap().wheel_range = Some(540);
        service.application_profiles = vec![desktop, game.clone()];
        update(&mut service, Some(game.id), now + settle * 2);
        update(&mut service, Some(game.id), now + settle * 3);
        assert_eq!(read(), "720\n");
        let observed = service.snapshot().unwrap().wheels[&id];
        let manual = Request::AdjustWheel {
            device_id: id.clone(),
            change: Adjustment::Range(RangeChange {
                connection: observed.range_control.unwrap().connection,
                expected_slot: None,
                expected_degrees: 720,
                degrees: 800,
            }),
        };
        assert!(
            service
                .dispatch(manual)
                .unwrap_err()
                .to_string()
                .contains("application profile")
        );
        assert!(
            service
                .dispatch(Request::CalibrateWheel {
                    device_id: id.clone(),
                    connection_epoch: 1,
                    connection: [0; 6]
                })
                .unwrap_err()
                .to_string()
                .contains("application controlling")
        );
        let onboard = Request::AdjustWheel {
            device_id: id.clone(),
            change: Adjustment::Profile(crate::devices::wheel::ProfileChange {
                connection: [0; 6],
                expected_slot: 0,
                slot: 1,
            }),
        };
        assert!(
            matches!(service.dispatch(onboard).unwrap(), Response::WheelProfileChangeRejected {device_id, message} if device_id == id && message.contains("application profile"))
        );
        // A request to return to desktop is passed to the guarded driver worker
        // even while application range ownership is active. The G29 fixture has
        // no slot attribute, so its worker rejects the unsupported selection.
        let desktop = Request::AdjustWheel {
            device_id: id.clone(),
            change: Adjustment::Profile(crate::devices::wheel::ProfileChange {
                connection: [0; 6],
                expected_slot: 3,
                slot: 0,
            }),
        };
        assert!(
            matches!(service.dispatch(desktop).unwrap(), Response::WheelProfileChangeRejected {device_id, message} if device_id == id && !message.contains("application profile"))
        );
        assert_eq!(read(), "720\n");
        service.application_profiles[0]
            .devices
            .get_mut(&id)
            .unwrap()
            .wheel_range = Some(90);
        update(&mut service, Some(game.id), now + settle * 4);
        update(&mut service, Some(game.id), now + settle * 5);
        assert_eq!(read(), "720\n");
        let temporarily_missing = fixture.path().join("range-offline");
        fs::rename(&range, &temporarily_missing).unwrap();
        service.refresh_profile_connections();
        update(&mut service, None, now + settle * 6);
        update(&mut service, None, now + settle * 7);
        assert!(service.profile_devices.owns_wheel_range(&id));
        fs::rename(temporarily_missing, &range).unwrap();
        service.refresh_profile_connections();
        let retry = Instant::now() + Duration::from_secs(3);
        update(&mut service, None, retry);
        assert_eq!(read(), "540\n");
        assert!(!service.profile_devices.owns_wheel_range(&id));

        service.application_profiles[0]
            .devices
            .get_mut(&id)
            .unwrap()
            .wheel_range = Some(540);
        service.application_profiles[1]
            .devices
            .get_mut(&id)
            .unwrap()
            .wheel_range = Some(540);
        fs::write(&range, "620\n").unwrap();
        update(&mut service, Some(game.id), retry + settle);
        update(&mut service, Some(game.id), retry + settle * 2);
        assert_eq!(read(), "540\n");
    }

    #[test]
    fn foreground_range_retires_restoration_on_replacement_and_reapplies_to_the_new_connection() {
        use crate::devices::wheel::tests::interface;
        use crate::model::{DeviceSettings, Profile};

        for (replace_usb, refresh, shutdown) in [
            (true, true, false),
            (true, false, false),
            (true, false, true),
            (false, true, false),
            (false, false, false),
        ] {
            let fixture = tempfile::tempdir().unwrap();
            let sysfs = fixture.path().join("sys");
            let original = interface(
                &sysfs,
                "hidraw987654",
                "3-1",
                "C262",
                "logitech-hidpp-device",
            );
            let range = original.join("range");
            fs::write(&range, "620\n").unwrap();
            let exe = std::env::current_exe().unwrap();
            let mut service = Service::bind_with_platform(
                &fixture.path().join("state"),
                exe.clone(),
                &exe,
                &sysfs,
            )
            .unwrap();
            let id = crate::devices::discover(&sysfs)[0].id.clone();
            let mut desktop = Profile::new("Desktop").unwrap();
            let mut game = Profile::new("Game").unwrap();
            game.application = Some("steam:730".into());
            game.follow_wheel_range = true;
            game.apply_on_activation = true;
            for (profile, degrees) in [(&mut desktop, 540), (&mut game, 720)] {
                profile.devices.insert(
                    id.clone(),
                    DeviceSettings {
                        active_dpi: if profile.apply_on_activation { 2 } else { 1 },
                        wheel_range: Some(degrees),
                        ..Default::default()
                    },
                );
                *profile = service.store.save_profile(profile, 0).unwrap();
            }
            service.store.select_profile(desktop.id).unwrap();
            service.application_profiles = vec![desktop, game.clone()];

            let start = Instant::now();
            let tick = |service: &mut Service, foreground, millis| {
                service
                    .reconcile_profile_devices(
                        start + Duration::from_millis(millis),
                        foreground,
                        Service::apply_profile_control,
                    )
                    .unwrap();
            };
            tick(&mut service, Some(game.id), 0);
            tick(&mut service, Some(game.id), 400);
            assert_eq!(fs::read_to_string(&range).unwrap(), "620\n");
            tick(&mut service, Some(game.id), 450);
            assert_eq!(
                fs::read_to_string(&range).unwrap(),
                "720\n",
                "unsupported mouse settings must not block a wheel range"
            );

            let retired = if replace_usb {
                let retired = fixture.path().join("retired-usb");
                fs::rename(original.parent().unwrap(), &retired).unwrap();
                fs::remove_file(sysfs.join("class/hidraw/hidraw987654/device")).unwrap();
                interface(
                    &sysfs,
                    "hidraw987654",
                    "3-1",
                    "C262",
                    "logitech-hidpp-device",
                );
                retired.join("hidraw987654/range")
            } else {
                let retired = fixture.path().join("retired-range");
                fs::rename(&range, &retired).unwrap();
                retired
            };
            fs::write(&range, "680\n").unwrap();
            assert_eq!(crate::devices::discover(&sysfs)[0].id, id);
            if refresh {
                service.refresh_profile_connections();
            }
            if shutdown {
                service.restore_profile_devices();
            } else {
                tick(&mut service, None, 500);
                tick(&mut service, None, 900);
            }
            assert_eq!(
                fs::read_to_string(&range).unwrap(),
                "680\n",
                "stale restoration wrote to the replacement (USB: {replace_usb}, scan: {refresh}, shutdown: {shutdown})"
            );
            assert_eq!(fs::read_to_string(&retired).unwrap(), "720\n");
            assert!(!service.profile_devices.owns_wheel_range(&id));

            tick(&mut service, Some(game.id), 1000);
            tick(&mut service, Some(game.id), 1400);
            tick(&mut service, Some(game.id), 1450);
            assert_eq!(fs::read_to_string(&range).unwrap(), "720\n");
            tick(&mut service, None, 1500);
            tick(&mut service, None, 1900);
            assert_eq!(fs::read_to_string(&range).unwrap(), "540\n");

            // A different tool can change the range on the very same connection.
            tick(&mut service, Some(game.id), 1950);
            tick(&mut service, Some(game.id), 2350);
            tick(&mut service, Some(game.id), 2400);
            assert_eq!(fs::read_to_string(&range).unwrap(), "720\n");
            fs::write(&range, "650\n").unwrap();
            if shutdown {
                service.restore_profile_devices();
            } else {
                tick(&mut service, None, 2450);
                tick(&mut service, None, 2850);
            }
            assert_eq!(fs::read_to_string(&range).unwrap(), "650\n");
            assert!(!service.profile_devices.owns_wheel_range(&id));
        }
    }

    #[test]
    fn foreground_profile_applies_only_the_difference_and_restores_saved_fallback() {
        use crate::model::{DeviceSettings, Profile};
        use profile_device_settings::{Control, Outcome, Value};

        let state = tempfile::Builder::new()
            .permissions(fs::Permissions::from_mode(0o700))
            .tempdir()
            .unwrap();
        let mut service = Service::bind(state.path()).unwrap();
        let mut desktop = Profile::new("Desktop").unwrap();
        desktop
            .devices
            .insert("fixture-mouse".into(), DeviceSettings::default());
        service.store.save_profile(&desktop, 0).unwrap();
        service.store.select_profile(desktop.id).unwrap();
        let mut game = Profile::new("Game").unwrap();
        game.apply_on_activation = true;
        game.application = Some("steam:730".into());
        game.devices = desktop.devices.clone();
        game.devices.get_mut("fixture-mouse").unwrap().active_dpi = 2;
        game.devices
            .insert("missing-fallback".into(), DeviceSettings::default());
        service.store.save_profile(&game, 0).unwrap();
        service.refresh_application_focus().unwrap();

        let now = Instant::now();
        let mut writes = Vec::new();
        let mut write = |_: &mut Service, action: &profile_device_settings::Action, _| {
            assert!(action.key.device_id == "fixture-mouse" && action.key.control == Control::Dpi);
            let Value::Dpi(value) = action.value else {
                panic!("expected DPI")
            };
            writes.push(value);
            Outcome::Applied
        };
        service
            .reconcile_profile_devices(now, Some(game.id), &mut write)
            .unwrap();
        service
            .reconcile_profile_devices(now + Duration::from_millis(100), None, &mut write)
            .unwrap();
        service
            .reconcile_profile_devices(now + Duration::from_millis(500), None, &mut write)
            .unwrap();
        service
            .reconcile_profile_devices(now + Duration::from_secs(1), Some(game.id), &mut write)
            .unwrap();
        service
            .reconcile_profile_devices(now + Duration::from_secs(2), Some(game.id), &mut write)
            .unwrap();
        service
            .reconcile_profile_devices(now + Duration::from_secs(3), Some(game.id), &mut write)
            .unwrap();
        service
            .reconcile_profile_devices(now + Duration::from_secs(4), None, &mut write)
            .unwrap();
        service
            .reconcile_profile_devices(now + Duration::from_secs(5), None, &mut write)
            .unwrap();
        service
            .reconcile_profile_devices(now + Duration::from_secs(6), None, &mut write)
            .unwrap();
        assert_eq!(writes, [1600, 800]);
        assert!(!service.profile_devices.has_work());
    }

    #[test]
    fn preview_rpc_is_fresh_and_active_work_survives_idle_shutdown() {
        use crate::camera::{
            frame::{self, Direction, PreviewPacket},
            preview::PreviewSessions,
        };
        use std::{
            os::linux::net::SocketAddrExt,
            process::{Command, Stdio},
            time::Instant,
        };
        let t = tempfile::Builder::new()
            .prefix("logilux-preview-service-")
            .tempdir()
            .unwrap();
        fs::set_permissions(t.path(), fs::Permissions::from_mode(0o700)).unwrap();
        let mut service = Service::bind(t.path()).unwrap();
        let device = crate::devices::Device {
            id: "generated-camera-a".into(),
            model_id: "generated".into(),
            name: "Generated".into(),
            kind: "CAMERA".into(),
            usb_id: "046d:086b".into(),
            hid_path: None,
            capabilities: vec![],
            status: "Synthetic".into(),
            battery: None,
            hidpp: None,
        };
        let available = Arc::new(AtomicBool::new(true));
        let present = available.clone();
        let hold = Arc::new(AtomicBool::new(false));
        let blocked = Arc::new(AtomicBool::new(false));
        let pause = hold.clone();
        let entered = blocked.clone();
        service.camera_inventory = Box::new(move || {
            if pause.load(Ordering::Acquire) {
                entered.store(true, Ordering::Release);
                while pause.load(Ordering::Acquire) {
                    std::thread::sleep(Duration::from_millis(2));
                }
            }
            if present.load(Ordering::Acquire) {
                vec![device.clone()]
            } else {
                vec![]
            }
        });
        let started = Arc::new(AtomicBool::new(false));
        let launched = started.clone();
        service.previews =
            PreviewSessions::with_factory(Arc::new(move |_: &crate::devices::Device, _| {
                let child = Command::new("sleep")
                    .arg("30")
                    .stdin(Stdio::piped())
                    .stdout(Stdio::piped())
                    .stderr(Stdio::null())
                    .spawn()?;
                launched.store(true, Ordering::Release);
                Ok(child)
            }));
        let stop = Arc::new(AtomicBool::new(false));
        let flag = stop.clone();
        let server = std::thread::spawn(move || service.run_until(flag).unwrap());
        struct OwnedServer {
            stop: Arc<AtomicBool>,
            hold: Arc<AtomicBool>,
            join: Option<std::thread::JoinHandle<()>>,
        }
        impl Drop for OwnedServer {
            fn drop(&mut self) {
                self.hold.store(false, Ordering::Release);
                self.stop.store(true, Ordering::Release);
                if let Some(join) = self.join.take() {
                    let _ = join.join();
                }
            }
        }
        let mut server_owner = OwnedServer {
            stop,
            hold: hold.clone(),
            join: Some(server),
        };
        let client = crate::client::Client::new(t.path());
        let Response::CameraPreviewSession(descriptor) = client
            .request(Request::StartCameraPreview {
                device_id: "generated-camera-a".into(),
                session_id: uuid::Uuid::new_v4(),
                selection: Default::default(),
            })
            .unwrap()
        else {
            panic!("Expected lease")
        };
        let Response::ServiceInfo(info) = client.request(Request::ServiceInfo).unwrap() else {
            panic!("Expected service info")
        };
        assert!(info.preview_active && !info.idle());
        assert!(client.request(Request::ShutdownIfIdle).is_err());
        // Every Start resolves again; a disappeared unit cannot reuse old inventory.
        available.store(false, Ordering::Release);
        assert!(
            client
                .request(Request::StartCameraPreview {
                    device_id: "generated-camera-a".into(),
                    session_id: uuid::Uuid::new_v4(),
                    selection: Default::default(),
                })
                .is_err()
        );
        let addr =
            std::os::unix::net::SocketAddr::from_abstract_name(descriptor.socket_name.as_bytes())
                .unwrap();
        let mut stream = UnixStream::connect_addr(&addr).unwrap();
        stream
            .set_read_timeout(Some(Duration::from_secs(2)))
            .unwrap();
        frame::write_packet(&mut stream, &PreviewPacket::Hello(descriptor.session_id)).unwrap();
        let deadline = Instant::now() + Duration::from_secs(2);
        while !started.load(Ordering::Acquire) {
            assert!(Instant::now() < deadline);
            std::thread::sleep(Duration::from_millis(2));
        }
        // Establish that a real ordinary request is inside its blocked backend.
        hold.store(true, Ordering::Release);
        let state = t.path().to_owned();
        let blocker = std::thread::spawn(move || {
            crate::client::Client::new(&state).request(Request::StartCameraPreview {
                device_id: "generated-camera-a".into(),
                session_id: uuid::Uuid::new_v4(),
                selection: Default::default(),
            })
        });
        while !blocked.load(Ordering::Acquire) {
            assert!(Instant::now() < deadline);
            std::thread::sleep(Duration::from_millis(2));
        }
        let now = Instant::now();
        frame::write_packet(&mut stream, &PreviewPacket::Stop(descriptor.session_id)).unwrap();
        assert_eq!(
            frame::read_packet(
                &mut stream,
                descriptor.session_id,
                Direction::ToConsumer,
                &mut 0
            )
            .unwrap(),
            PreviewPacket::Stopped(descriptor.session_id)
        );
        assert!(now.elapsed() < Duration::from_secs(1));
        hold.store(false, Ordering::Release);
        assert!(blocker.join().unwrap().is_err());
        client.request(Request::Shutdown).unwrap();
        server_owner.join.take().unwrap().join().unwrap();
    }

    #[test]
    fn explicit_shutdown_cleans_reserved_preview_before_success() {
        use crate::devices::Device;
        let t = tempfile::Builder::new()
            .prefix("logilux-preview-shutdown-")
            .tempdir()
            .unwrap();
        fs::set_permissions(t.path(), fs::Permissions::from_mode(0o700)).unwrap();
        let mut service = Service::bind(t.path()).unwrap();
        service
            .previews
            .start(
                Device {
                    id: "generated".into(),
                    model_id: "generated".into(),
                    name: "Generated".into(),
                    kind: "CAMERA".into(),
                    usb_id: "046d:086b".into(),
                    hid_path: None,
                    capabilities: vec![],
                    status: "Synthetic".into(),
                    battery: None,
                    hidpp: None,
                },
                uuid::Uuid::new_v4(),
            )
            .unwrap();
        assert!(service.info().preview_active);
        assert!(service.dispatch(Request::ShutdownIfIdle).is_err());
        assert!(service.dispatch(Request::Shutdown).is_ok());
        assert_eq!(service.previews.active_count(), 0);
    }
    #[test]
    fn atomic_idle_shutdown_preserves_work_started_after_service_inspection() {
        let t = tempfile::Builder::new()
            .permissions(fs::Permissions::from_mode(0o700))
            .tempdir()
            .unwrap();
        let mut service = Service::bind(t.path()).unwrap();
        assert!(service.info().idle());
        let cancel = Arc::new(AtomicBool::new(false));
        let flag = cancel.clone();
        let job = std::thread::spawn(move || {
            while !flag.load(Ordering::Relaxed) {
                std::thread::sleep(Duration::from_millis(1));
            }
            Ok(crate::macros::ExecutionReport::default())
        });
        service.macro_job = Some((cancel.clone(), job));
        assert!(service.dispatch(Request::ShutdownIfIdle).is_err());
        assert!(!service.shutdown_requested);
        assert!(!cancel.load(Ordering::Relaxed));
        assert!(service.dispatch(Request::Shutdown).is_ok());
        assert!(service.shutdown_requested);
        drop(service);
        assert!(cancel.load(Ordering::Relaxed));
    }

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
    fn stale_scheduled_macro_cannot_start_the_newer_revision() {
        use crate::model::{MacroDefinition, MacroStep};

        let t = tempfile::Builder::new()
            .permissions(fs::Permissions::from_mode(0o700))
            .tempdir()
            .unwrap();
        let mut service = Service::bind(t.path()).unwrap();
        let mut definition = MacroDefinition::new("Scheduled example");
        definition.steps = vec![MacroStep::Delay(50)];
        service.store.save_macro(&definition).unwrap();
        definition.revision = 1;
        definition.steps = vec![MacroStep::KeyDown(30), MacroStep::KeyUp(30)];
        service.store.save_macro(&definition).unwrap();
        let error = service
            .dispatch(Request::RunMacro {
                id: definition.id,
                expected_revision: Some(1),
            })
            .unwrap_err();
        assert!(error.to_string().contains("changed before playback"));
        assert!(service.macro_job.is_none());
        assert!(service.macro_output.lock().unwrap().is_none());
    }

    #[test]
    fn refusing_deletion_of_assigned_macro_keeps_its_running_job() {
        use crate::model::{Assignment, MacroDefinition, MacroStep, Profile};

        let t = tempfile::Builder::new()
            .permissions(fs::Permissions::from_mode(0o700))
            .tempdir()
            .unwrap();
        let mut service = Service::bind(t.path()).unwrap();
        let mut definition = MacroDefinition::new("Saved macro");
        definition.steps = vec![MacroStep::Delay(25)];
        service.store.save_macro(&definition).unwrap();
        let mut profile = Profile::new("Desktop").unwrap();
        profile
            .bindings
            .insert(30, Assignment::Macro(definition.id));
        let mut saved = service.store.save_profile(&profile, 0).unwrap();
        let cancel = Arc::new(AtomicBool::new(false));
        let flag = cancel.clone();
        let job = std::thread::spawn(move || {
            while !flag.load(Ordering::Relaxed) {
                std::thread::sleep(Duration::from_millis(1));
            }
            Ok(crate::macros::ExecutionReport::default())
        });
        service.macro_job = Some((cancel.clone(), job));
        service.macro_id = Some(definition.id);
        assert!(matches!(
            service.dispatch(Request::DeleteMacro { id: definition.id }),
            Err(Error::Store(crate::store::StoreError::MacroAssigned(name))) if name == "Desktop"
        ));
        assert!(!cancel.load(Ordering::Relaxed));
        assert!(service.macro_job.is_some());

        saved.bindings.clear();
        service.store.save_profile(&saved, saved.revision).unwrap();
        service
            .dispatch(Request::DeleteMacro { id: definition.id })
            .unwrap();
        assert!(cancel.load(Ordering::Relaxed));
        assert!(service.macro_job.is_none());
        assert!(service.store.macros().unwrap().is_empty());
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
