use logilux::{
    camera::control_helper::ControlHelpers,
    client::{Client, ensure_service},
    devices::{
        Device,
        pairing::{PairingProtocol, PairingSlot},
    },
    error::{Error, Result},
    protocol::{BUILD_VERSION, PairingPhase, PairingProgress, Request, Response, VERSION},
};
use serde_json::json;
use std::{
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};
fn main() {
    if let Err(error) = run() {
        eprintln!("{error}");
        std::process::exit(1);
    }
}
fn state_directory() -> Result<PathBuf> {
    if let Some(path) = std::env::var_os("XDG_STATE_HOME") {
        let path = PathBuf::from(path);
        if path.is_absolute() {
            return Ok(path.join("logilux"));
        }
    }
    let home = std::env::var_os("HOME").ok_or_else(|| {
        Error::Unavailable("Set HOME or XDG_STATE_HOME to a private state location".into())
    })?;
    Ok(PathBuf::from(home).join(".local/state/logilux"))
}
fn sole_camera_id(devices: &[Device]) -> Result<&str> {
    let mut cameras = devices.iter().filter(|device| device.kind == "CAMERA");
    let camera = cameras
        .next()
        .ok_or_else(|| Error::Unavailable("No camera detected".into()))?;
    if cameras.next().is_some() {
        return Err(Error::Unavailable(
            "Multiple cameras detected. Use logilux devices to find the ID, then run logilux camera DEVICE_ID.".into(),
        ));
    }
    Ok(&camera.id)
}
extern "C" fn terminate(_signal: libc::c_int) {
    logilux::service::TERMINATE.store(true, Ordering::Relaxed);
}
fn cancellation_signals() {
    // SAFETY: the handler only stores to a lock-free atomic flag.
    unsafe {
        libc::signal(libc::SIGTERM, terminate as *const () as libc::sighandler_t);
        libc::signal(libc::SIGINT, terminate as *const () as libc::sighandler_t);
    }
}
fn start_pairing(state: &Path, receiver_id: &str, model_id: Option<&str>) -> Result<PairingSlot> {
    ensure_service(state)?;
    let client = Client::new(state);
    let Response::PairingInventory {
        device_id,
        protocol,
        slots,
        approval,
        pairing_choices,
        ..
    } = client.request(Request::PairingInventory {
        device_id: receiver_id.to_owned(),
        connection_epoch: 0,
    })?
    else {
        return Err(Error::Protocol(
            "Unexpected pairing inventory response".into(),
        ));
    };
    if device_id != receiver_id {
        return Err(Error::Protocol(
            "Pairing inventory belongs to another receiver".into(),
        ));
    }
    if protocol == PairingProtocol::Legacy && !slots.is_empty() {
        return Err(Error::Unavailable(
            "Legacy pairing requires an empty receiver".into(),
        ));
    }
    let target = model_id.and_then(|model_id| {
        pairing_choices
            .iter()
            .find(|choice| choice.model_id == model_id)
            .cloned()
    });
    if target.is_none()
        && (model_id.is_some()
            || !pairing_choices.is_empty()
            || protocol == PairingProtocol::Modern)
    {
        let choices = pairing_choices
            .iter()
            .map(|choice| format!("{} ({})", choice.model_id, choice.name))
            .collect::<Vec<_>>();
        return Err(Error::Unavailable(if choices.is_empty() {
            "No pairing target is available for this receiver and observed inventory.".into()
        } else {
            format!(
                "Choose an available model ID for pairing: {}",
                choices.join(", ")
            )
        }));
    }
    let approval = approval.ok_or_else(|| {
        Error::Unavailable("Refresh the receiver inventory before pairing".into())
    })?;
    if logilux::service::TERMINATE.load(Ordering::Relaxed) {
        return Err(Error::Unavailable("Pairing cancelled".into()));
    }
    let Response::PairingProgress(progress) = client.request(Request::PairingStart {
        device_id: receiver_id.to_owned(),
        connection_epoch: 0,
        approval,
        target: target.clone(),
    })?
    else {
        return Err(Error::Protocol("Unexpected pairing start response".into()));
    };
    if progress.device_id != receiver_id || progress.target != target {
        return Err(Error::Protocol(
            "Pairing progress belongs to another receiver or model".into(),
        ));
    }
    wait_for_pairing(&client, progress, protocol)
}

fn wait_for_pairing(
    client: &Client,
    mut progress: PairingProgress,
    protocol: PairingProtocol,
) -> Result<PairingSlot> {
    let job_id = progress.job_id;
    let device_id = progress.device_id.clone();
    let target = progress.target.clone();
    let mut prompted = false;
    let mut cancel_requested = false;
    loop {
        match &progress.phase {
            PairingPhase::Paired(slot) if protocol == PairingProtocol::Legacy => {
                return Ok(slot.clone());
            }
            PairingPhase::ModernPairingObserved(slot) if protocol == PairingProtocol::Modern => {
                eprintln!("Selected device observed after pairing.");
                return Ok(slot.clone());
            }
            PairingPhase::Cancelled => return Err(Error::Unavailable("Pairing cancelled".into())),
            PairingPhase::Failed(message) => return Err(Error::Unavailable(message.clone())),
            PairingPhase::Open if !prompted => {
                if let Some(choice) = &target {
                    eprintln!(
                        "Pairing window open for {}. {}.",
                        choice.name,
                        choice.activation.instruction()
                    );
                } else {
                    eprintln!(
                        "Pairing window open. Put the device into LIGHTSPEED pairing mode now."
                    );
                }
                prompted = true;
            }
            PairingPhase::Preparing
            | PairingPhase::Open
            | PairingPhase::Cancelling
            | PairingPhase::Verifying => {}
            _ => return Err(Error::Protocol("Unexpected pairing operation state".into())),
        }
        let request = if !cancel_requested
            && progress.phase.cancellable()
            && logilux::service::TERMINATE.load(Ordering::Relaxed)
        {
            cancel_requested = true;
            Request::PairingCancel { job_id }
        } else {
            std::thread::sleep(Duration::from_millis(100));
            Request::PairingStatus { job_id }
        };
        let response = client.request(request);
        match response {
            Ok(Response::PairingProgress(next))
                if next.job_id == job_id
                    && next.device_id == device_id
                    && next.target == target =>
            {
                progress = next
            }
            other => {
                // The exact session is known, so ask the service to close it if
                // status becomes unavailable. The receiver window also has its own timeout.
                if !cancel_requested {
                    let _ = client.request(Request::PairingCancel { job_id });
                }
                let reason = other.err().map_or_else(
                    || "response did not match the started session".into(),
                    |error| error.to_string(),
                );
                return Err(Error::Unavailable(format!(
                    "Pairing status could not be verified: {reason}. Refresh the receiver inventory before retrying."
                )));
            }
        }
    }
}

fn run() -> Result<()> {
    let mut args: Vec<String> = std::env::args().skip(1).collect();
    if args.first().is_some_and(|arg| arg == "--version") {
        if args.len() != 1 {
            return Err(Error::Protocol("Usage: logilux --version".into()));
        }
        println!("logilux {BUILD_VERSION}");
        return Ok(());
    }
    if args
        .first()
        .is_some_and(|arg| arg == "keyboard-layout-helper")
    {
        if args.len() != 2 {
            return Err(Error::Protocol(
                "Invalid keyboard layout helper arguments".into(),
            ));
        }
        return logilux::input::keyboard_layout_helper(std::path::Path::new(&args[1]));
    }
    if args
        .first()
        .is_some_and(|arg| arg == "profile-script-helper")
    {
        if args.len() != 1 {
            return Err(Error::Protocol(
                "Invalid profile script helper arguments".into(),
            ));
        }
        return logilux::profile_script::run_helper();
    }
    if args
        .first()
        .is_some_and(|arg| arg == "camera-control-helper")
    {
        if args.len() != 1 {
            return Err(Error::Protocol(
                "Invalid camera control helper arguments".into(),
            ));
        }
        return logilux::camera::control_helper::run();
    }
    // Internal capture children do not initialize profile storage or the service.
    if args
        .first()
        .is_some_and(|arg| arg == "camera-preview-helper")
    {
        if !(3..=5).contains(&args.len())
            || args[1].is_empty()
            || args[1].len() > 4096
            || args
                .get(3)
                .is_some_and(|connection| connection.is_empty() || connection.len() > 128)
        {
            return Err(Error::Protocol(
                "Invalid camera preview helper arguments".into(),
            ));
        }
        let session = uuid::Uuid::parse_str(&args[2])
            .map_err(|_| Error::Protocol("Invalid camera preview session".into()))?;
        if session.is_nil() {
            return Err(Error::Protocol("Camera preview session is missing".into()));
        }
        let selection = args
            .get(4)
            .map(|value| serde_json::from_str::<logilux::camera::native::PreviewSelection>(value))
            .transpose()?
            .unwrap_or_default();
        return logilux::camera::helper::run(
            &args[1],
            session,
            args.get(3).map(String::as_str),
            selection,
        );
    }
    if args.first().is_some_and(|arg| arg == "help")
        || args
            .iter()
            .any(|arg| matches!(arg.as_str(), "--help" | "-h"))
    {
        println!(
            "Logilux\n\nUsage: logilux [gui|daemon|devices|probe|firmware|firmware-updates|firmware-install|onboard-profiles|pairing-receiver|pairing-slot|pairing-slots|pairing-start|camera|doctor|profiles|macros|stop|device-access|audio-setup] [--state-dir DIR]\n       logilux --version\n\nprofiles: list | create NAME | select UUID | persistent UUID/none | status | duplicate UUID NAME | export UUID | import FILE | delete UUID\nprobe [DEVICE_ID]: read headset or HID++ controls, selecting by ID when several endpoints are present\nfirmware-updates DEVICE_ID: check system firmware availability for a direct Logitech USB device\nfirmware-install DEVICE_ID INSTALLED_VERSION TARGET_VERSION --confirm: install the offered firmware through fwupd\nonboard-profiles DEVICE_ID: export verified user profile sectors as JSON\npairing-receiver RECEIVER_ID: read capabilities and information on a USB receiver advertising HID++ 0x1894\npairing-slot RECEIVER_ID SLOT: read one slot on a USB receiver advertising HID++ 0x1894\npairing-slots RECEIVER_ID: list paired slots on a supported register-based LIGHTSPEED receiver\npairing-start RECEIVER_ID [MODEL_ID] --confirm: pair a compatible model to a LIGHTSPEED receiver\ncamera [DEVICE_ID]: read camera controls as JSON; select an ID if multiple cameras are detected\nmacros: list | run UUID | arm UUID DEVICE_ID CONTROL_HEX | stop | authorize-text | text-status | revoke-text\ndevice-access: status | setup (administrator authentication)\naudio-setup: status | install | remove (AppImage, your user account)\nThe GUI starts a private user-session service. Device discovery/probe/doctor do not change hardware settings."
        );
        return Ok(());
    }
    // Administrator setup is independent of HOME, profiles and the user service.
    if args.first().is_some_and(|arg| arg == "device-access") {
        let usage = || {
            Error::Protocol(
                "Usage: logilux device-access status | setup | install-system | activate-system"
                    .into(),
            )
        };
        if args.len() != 2 {
            return Err(usage());
        }
        let value = match args[1].as_str() {
            "status" => serde_json::to_value(logilux::device_access::status())?,
            "setup" => serde_json::to_value(logilux::device_access::setup()?)?,
            "install-system" => serde_json::to_value(logilux::device_access::install_system()?)?,
            "claim-listener" => return logilux::device_access::run_hidpp_claim_listener(),
            "activate-system" => serde_json::to_value(logilux::device_access::activate_system()?)?,
            _ => return Err(usage()),
        };
        println!("{}", serde_json::to_string_pretty(&value)?);
        return Ok(());
    }
    if args.first().is_some_and(|arg| arg == "audio-setup") {
        let action = match args.as_slice() {
            [_, action] if matches!(action.as_str(), "status" | "install" | "remove") => action,
            _ => {
                return Err(Error::Protocol(
                    "Usage: logilux audio-setup status | install | remove".into(),
                ));
            }
        };
        let installer =
            logilux::portable_audio::Installer::from_running_app().ok_or_else(|| {
                Error::Unavailable("Run audio-setup from the AppImage as your normal user.".into())
            })?;
        if action != "status" {
            installer.apply(action == "install")?;
        }
        let status = installer.status();
        println!(
            "{}",
            serde_json::json!({
                "installed": status.installed(),
                "setup": status,
                "different_native_policy": installer.different_native_policy(),
            })
        );
        return Ok(());
    }
    let state = if let Some(index) = args.iter().position(|arg| arg == "--state-dir") {
        let Some(path) = args
            .get(index + 1)
            .filter(|path| !path.is_empty() && !path.starts_with("--"))
        else {
            return Err(Error::Protocol("--state-dir requires a directory".into()));
        };
        if args[index + 2..].iter().any(|arg| arg == "--state-dir") {
            return Err(Error::Protocol("Specify --state-dir once".into()));
        }
        let state = PathBuf::from(path);
        args.drain(index..index + 2);
        state
    } else {
        state_directory()?
    };
    let command = args.first().map(String::as_str).unwrap_or("gui");
    if args.len() > 1 && matches!(command, "daemon" | "devices" | "doctor" | "gui" | "stop") {
        return Err(Error::Protocol(format!(
            "Usage: logilux {command} [--state-dir DIR]"
        )));
    }
    match command {
        "daemon" => {
            cancellation_signals();
            logilux::service::Service::bind(&state)?.run_until(Arc::new(AtomicBool::new(false)))?;
        }
        "devices" => println!(
            "{}",
            serde_json::to_string_pretty(&logilux::devices::discover(std::path::Path::new(
                "/sys"
            )))?
        ),
        "camera" => {
            let devices;
            let device_id = match args.as_slice() {
                [_] => {
                    devices = logilux::devices::discover(std::path::Path::new("/sys"));
                    sole_camera_id(&devices)?
                }
                [_, id] if !id.is_empty() && id.len() <= 4096 => id,
                _ => return Err(Error::Protocol("Usage: logilux camera [DEVICE_ID]".into())),
            };
            let (_, controls) = ControlHelpers::new(std::env::current_exe()?)?.read(device_id)?;
            println!("{}", serde_json::to_string_pretty(&controls)?);
        }
        "probe" => {
            let requested = match args.as_slice() {
                [_] => None,
                [_, id] if !id.is_empty() && id.len() <= 4096 => Some(id.as_str()),
                _ => return Err(Error::Protocol("Usage: logilux probe [DEVICE_ID]".into())),
            };
            ensure_service(&state)?;
            let client = Client::new(&state);
            let Response::Snapshot(snapshot) = client.request(Request::Snapshot)? else {
                return Err(Error::Protocol("Unexpected inventory response".into()));
            };
            let eligible: Vec<_> = snapshot
                .devices
                .iter()
                .filter(|d| {
                    d.usb_id == "046d:0af7" || d.supports_centurion_read() || d.hidpp.is_some()
                })
                .collect();
            let device = match (requested, eligible.as_slice()) {
                (Some(id), _) => eligible.iter().copied().find(|device| device.id == id),
                (None, [device]) => Some(*device),
                _ => None,
            }
            .ok_or_else(|| {
                Error::Unavailable(
                    "Choose a device ID from devices; probe requires an explicit ID when several endpoints are present".into(),
                )
            })?;
            let response = client.request(Request::ProbeDevice {
                device_id: device.id.clone(),
            })?;
            println!("{}", serde_json::to_string_pretty(&response)?);
        }
        "firmware" => {
            let Some(device_id) = args.get(1).filter(|_| args.len() == 2) else {
                return Err(Error::Protocol("Usage: logilux firmware DEVICE_ID".into()));
            };
            ensure_service(&state)?;
            let response = Client::new(&state).request(Request::FirmwareVersions {
                device_id: device_id.clone(),
                connection_epoch: 0,
            })?;
            let Response::FirmwareVersions {
                device_id: returned,
                versions,
            } = response
            else {
                return Err(Error::Protocol("Unexpected firmware response".into()));
            };
            if returned != *device_id {
                return Err(Error::Protocol(
                    "Firmware response device did not match the request".into(),
                ));
            }
            println!("{}", serde_json::to_string_pretty(&versions)?);
        }
        "firmware-updates" => {
            let [_, device_id] = args.as_slice() else {
                return Err(Error::Protocol(
                    "Usage: logilux firmware-updates DEVICE_ID".into(),
                ));
            };
            ensure_service(&state)?;
            let response = Client::new(&state).request(Request::FirmwareUpdates {
                device_id: device_id.clone(),
                connection_epoch: 0,
            })?;
            match response {
                Response::FirmwareUpdates {
                    device_id: returned,
                    updates,
                    ..
                } if returned == *device_id => {
                    println!("{}", serde_json::to_string_pretty(&updates)?);
                }
                _ => {
                    return Err(Error::Protocol(
                        "The firmware update response did not match this device".into(),
                    ));
                }
            }
        }
        "firmware-install" => {
            let [_, device_id, installed, selected, confirmation] = args.as_slice() else {
                return Err(Error::Protocol("Usage: logilux firmware-install DEVICE_ID INSTALLED_VERSION TARGET_VERSION --confirm".into()));
            };
            if confirmation != "--confirm" {
                return Err(Error::Protocol(
                    "Firmware installation requires --confirm".into(),
                ));
            }
            cancellation_signals();
            match logilux::service::install_firmware(&state, device_id, installed, selected)? {
                logilux::devices::firmware::updates::InstallResult::Verified => {
                    println!("Firmware {selected} installed and verified.");
                }
                logilux::devices::firmware::updates::InstallResult::CheckAgain => {
                    println!(
                        "fwupd accepted firmware {selected}. Check the installed version again after any requested restart or reconnect."
                    );
                }
            }
        }
        "onboard-profiles" => {
            let Some(device_id) = args.get(1).filter(|_| args.len() == 2) else {
                return Err(Error::Protocol(
                    "Usage: logilux onboard-profiles DEVICE_ID".into(),
                ));
            };
            ensure_service(&state)?;
            let response = Client::new(&state).request(Request::OnboardProfiles {
                device_id: device_id.clone(),
                connection_epoch: 0,
            })?;
            match response {
                Response::OnboardProfiles {
                    device_id: returned,
                    backup,
                    ..
                } if returned == *device_id => {
                    println!("{}", serde_json::to_string_pretty(&backup)?);
                }
                _ => {
                    return Err(Error::Protocol(
                        "The onboard profile response did not match this device".into(),
                    ));
                }
            }
        }
        "pairing-receiver" => {
            let Some(receiver_id) = args
                .get(1)
                .filter(|id| args.len() == 2 && !id.is_empty() && id.len() <= 4096)
            else {
                return Err(Error::Protocol(
                    "Usage: logilux pairing-receiver RECEIVER_ID".into(),
                ));
            };
            let report = logilux::devices::pairing::read_receiver(
                std::path::Path::new("/sys"),
                receiver_id,
            )?;
            println!("{}", serde_json::to_string_pretty(&report)?);
        }
        "pairing-slot" => {
            let usage = || Error::Protocol("Usage: logilux pairing-slot RECEIVER_ID SLOT".into());
            let [_, receiver_id, slot] = args.as_slice() else {
                return Err(usage());
            };
            if receiver_id.is_empty() || receiver_id.len() > 4096 {
                return Err(usage());
            }
            let slot = slot.parse::<u8>().map_err(|_| usage())?;
            let report = logilux::devices::pairing::read_slot(
                std::path::Path::new("/sys"),
                receiver_id,
                slot,
            )?;
            println!("{}", serde_json::to_string_pretty(&report)?);
        }
        "pairing-slots" => {
            let usage = || Error::Protocol("Usage: logilux pairing-slots RECEIVER_ID".into());
            let [_, receiver_id] = args.as_slice() else {
                return Err(usage());
            };
            if receiver_id.is_empty() || receiver_id.len() > 4096 {
                return Err(usage());
            }
            let report =
                logilux::devices::pairing::read_slots(std::path::Path::new("/sys"), receiver_id)?;
            println!("{}", serde_json::to_string_pretty(&report)?);
        }
        "pairing-start" => {
            let usage = || {
                Error::Protocol(
                    "Usage: logilux pairing-start RECEIVER_ID [MODEL_ID] --confirm".into(),
                )
            };
            let (receiver_id, model_id) = match args.as_slice() {
                [_, receiver_id, confirm] if confirm == "--confirm" => (receiver_id, None),
                [_, receiver_id, model_id, confirm]
                    if confirm == "--confirm"
                        && !model_id.is_empty()
                        && !model_id.starts_with("--") =>
                {
                    (receiver_id, Some(model_id.as_str()))
                }
                _ => return Err(usage()),
            };
            if receiver_id.is_empty() || receiver_id.len() > 4096 {
                return Err(usage());
            }
            cancellation_signals();
            let paired = start_pairing(&state, receiver_id, model_id)?;
            println!("{}", serde_json::to_string_pretty(&paired)?);
        }
        "doctor" => {
            let service = match Client::new(&state).request(Request::ServiceInfo) {
                Ok(Response::ServiceInfo(info)) => json!({
                    "status": "running",
                    "version": info.build_version,
                    "protocol_version": info.protocol_version,
                    "matches_cli": info.build_version == BUILD_VERSION && info.protocol_version == VERSION,
                    "idle": info.idle(),
                }),
                Err(Error::Io(error))
                    if matches!(
                        error.kind(),
                        std::io::ErrorKind::NotFound | std::io::ErrorKind::ConnectionRefused
                    ) =>
                {
                    json!({"status": "stopped"})
                }
                Ok(_) => json!({"status": "unavailable", "error": "Unexpected service response"}),
                Err(error) => json!({"status": "unavailable", "error": error.to_string()}),
            };
            let audio = match logilux::audio::sinks() {
                Ok(outputs) => json!({"outputs": outputs}),
                Err(error) => json!({"error": error.to_string()}),
            };
            let report = json!({
                "version": BUILD_VERSION,
                "protocol_version": VERSION,
                "state_directory": state,
                "service_socket_present": state.join("service.sock").exists(),
                "service": service,
                "uinput_present": std::path::Path::new("/dev/uinput").exists(),
                "devices": logilux::devices::discover(std::path::Path::new("/sys")),
                "audio": audio,
            });
            println!("{}", serde_json::to_string_pretty(&report)?);
        }
        "stop" => match Client::new(&state).request(Request::Shutdown) {
            Ok(Response::Message(message)) => println!("{message}"),
            Ok(_) => return Err(Error::Protocol("Unexpected shutdown response".into())),
            Err(Error::Io(error))
                if matches!(
                    error.kind(),
                    std::io::ErrorKind::NotFound | std::io::ErrorKind::ConnectionRefused
                ) =>
            {
                println!("Logilux service is already stopped")
            }
            Err(error) => return Err(error),
        },
        "profiles" | "macros" => {
            let action = args.get(1).map(String::as_str).unwrap_or("list");
            let operands = args.get(2..).unwrap_or_default();
            let id = |value: &str| {
                uuid::Uuid::parse_str(value).map_err(|error| Error::Protocol(error.to_string()))
            };
            let request = if command == "macros" {
                match (action, operands) {
                    ("list" | "text-status", []) => Request::Snapshot,
                    ("authorize-text", []) => Request::AuthorizeMacroText,
                    ("revoke-text", []) => Request::RevokeMacroText,
                    ("run", [macro_id]) => Request::RunMacro {
                        id: id(macro_id)?,
                        expected_revision: None,
                    },
                    ("arm", [macro_id, device_id, control]) => Request::ArmButtonMacro {
                        id: id(macro_id)?,
                        device_id: device_id.clone(),
                        proof: None,
                        control_id: u16::from_str_radix(control.trim_start_matches("0x"), 16)
                            .map_err(|_| {
                                Error::Protocol("Enter the button control ID in hexadecimal".into())
                            })?,
                    },
                    ("stop", []) => Request::CancelMacro,
                    _ => {
                        return Err(Error::Protocol(
                            "Invalid macro command; run logilux macros --help".into(),
                        ));
                    }
                }
            } else {
                match (action, operands) {
                    ("list" | "status" | "persistent", []) => Request::Snapshot,
                    ("persistent", [target]) if target == "none" => {
                        Request::SetPersistentProfile { id: None }
                    }
                    ("persistent", [target]) => Request::SetPersistentProfile {
                        id: Some(id(target)?),
                    },
                    ("create", name @ [_, ..]) => Request::SaveProfile {
                        profile: logilux::model::Profile::new(&name.join(" "))?,
                        expected_revision: 0,
                    },
                    ("duplicate", [profile_id, name @ ..]) if !name.is_empty() => {
                        Request::DuplicateProfile {
                            id: id(profile_id)?,
                            name: name.join(" "),
                        }
                    }
                    ("select", [profile_id]) => Request::SelectProfile {
                        id: id(profile_id)?,
                    },
                    ("delete", [profile_id]) => Request::DeleteProfile {
                        id: id(profile_id)?,
                    },
                    ("export", [profile_id]) => Request::ExportProfile {
                        id: id(profile_id)?,
                    },
                    ("import", [path]) => {
                        use logilux::model::MAX_PROFILE_JSON;
                        use std::io::Read;
                        let mut bytes = Vec::new();
                        std::fs::File::open(path)?
                            .take((MAX_PROFILE_JSON + 2) as u64)
                            .read_to_end(&mut bytes)?;
                        // The CLI's profile export ends with one newline.
                        if bytes.last() == Some(&b'\n') {
                            bytes.pop();
                        }
                        if bytes.len() > MAX_PROFILE_JSON {
                            return Err(Error::Protocol("Import exceeds 1 MiB".into()));
                        }
                        Request::ImportProfile {
                            json: String::from_utf8(bytes)
                                .map_err(|e| Error::Protocol(e.to_string()))?,
                        }
                    }
                    _ => {
                        return Err(Error::Protocol(
                            "Invalid profile command; run logilux profiles --help".into(),
                        ));
                    }
                }
            };
            ensure_service(&state)?;
            match Client::new(&state).request(request)? {
                Response::ProfileExport(json) => println!("{json}"),
                Response::ProfileCreated(profile) => {
                    println!("{}", serde_json::to_string_pretty(&profile)?)
                }
                Response::Snapshot(snapshot) => {
                    if command == "macros" {
                        if matches!(action, "authorize-text" | "text-status" | "revoke-text") {
                            println!(
                                "{}",
                                serde_json::to_string_pretty(&snapshot.macro_text_access)?
                            );
                        } else {
                            println!("{}", serde_json::to_string_pretty(&snapshot.macros)?);
                        }
                    } else if matches!(action, "status" | "persistent") {
                        println!(
                            "{}",
                            serde_json::to_string_pretty(&serde_json::json!({
                                "selected": snapshot.selected,
                                "active_profile": snapshot.active_profile(),
                                "persistent_profile": snapshot.persistent_profile,
                                "foreground_profile": snapshot.foreground_profile,
                                "application_detection": snapshot.application_detection,
                            }))?
                        );
                    } else {
                        println!("{}", serde_json::to_string_pretty(&snapshot.profiles)?)
                    }
                }
                response => println!("{}", serde_json::to_string_pretty(&response)?),
            }
        }
        "gui" => {
            #[cfg(feature = "desktop")]
            logilux::desktop::run(state)?;
            #[cfg(not(feature = "desktop"))]
            return Err(Error::Unavailable(
                "This build excludes the desktop feature".into(),
            ));
        }
        _ => {
            return Err(Error::Protocol(
                "Unknown command; run logilux --help".into(),
            ));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn implicit_camera_selection_requires_one_camera_even_for_identical_models() {
        let camera = Device {
            id: "streamcam-port-1".into(),
            model_id: "streamcam".into(),
            name: "StreamCam".into(),
            kind: "CAMERA".into(),
            usb_id: "046d:0893".into(),
            hid_path: None,
            capabilities: Vec::new(),
            status: String::new(),
            battery: None,
            hidpp: None,
        };
        let headset = Device {
            id: "headset".into(),
            kind: "HEADSET".into(),
            ..camera.clone()
        };
        let second_camera = Device {
            id: "streamcam-port-2".into(),
            ..camera.clone()
        };
        assert!(sole_camera_id(std::slice::from_ref(&headset)).is_err());
        assert_eq!(
            sole_camera_id(&[headset, camera.clone()]).unwrap(),
            "streamcam-port-1"
        );
        assert!(sole_camera_id(&[camera, second_camera]).is_err());
    }
}
