//! Owned user-session service upgrades. Never touches another state directory.
pub(super) mod io;
mod systemd;
use crate::{
    error::{Error, Result},
    protocol::*,
};
pub use io::Peer as ServicePeer;
pub(crate) use io::{remove_stale_service_socket, rename_no_replace, service_socket_address};
use std::{
    fmt, fs,
    io::Read,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    time::{Duration, Instant},
};

#[derive(Clone, Debug)]
pub struct UpgradeNotice {
    pub peer: ServicePeer,
    pub reason: String,
    pub can_restart: bool,
}
impl fmt::Display for UpgradeNotice {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        out.write_str(&self.reason)
    }
}
#[derive(Debug)]
enum Kind {
    Modern(ServiceInfo),
    Legacy { idle: bool, activity: &'static str },
}
#[derive(Debug)]
struct Inspection {
    peer: ServicePeer,
    kind: Kind,
    executable_unlinked: bool,
}
impl Inspection {
    fn matching(&self) -> bool {
        !self.executable_unlinked
            && matches!(&self.kind, Kind::Modern(info)
                if info.build_version == BUILD_VERSION && info.protocol_version == VERSION)
    }
    fn notice(&self) -> UpgradeNotice {
        let (can_restart, reason) = match &self.kind {
            Kind::Modern(info) if info.protocol_version > VERSION || compare_version(&info.build_version,BUILD_VERSION) == Some(std::cmp::Ordering::Greater) =>
                (false, format!("A newer Logilux service ({}) is running. Reopen the newer installed app; this window cannot downgrade it.",info.build_version)),
            Kind::Modern(info) if compare_version(&info.build_version,BUILD_VERSION).is_none() =>
                (false,"The service build is unknown. Reopen the installed app; this window cannot safely replace it.".into()),
            Kind::Modern(info) if info.firmware_install_active => (
                false,
                "A firmware installation is running. Keep the device connected and reopen Logilux after it finishes.".into(),
            ),
            Kind::Modern(info) => {
                let active: Vec<_> = [
                    (info.voice_active, "microphone processing"),
                    (info.playback_active, "playback EQ"),
                    (info.macro_active, "macro playback"),
                    (info.button_mapping_active, "automatic button mappings"),
                    (info.pairing_active, "receiver pairing"),
                    (info.preview_active, "camera preview"),
                    (info.camera_control_active, "camera adjustment"),
                    (info.headset_mic_active, "headset microphone adjustment"),
                    (info.wheel_range_active, "wheel adjustment"),
                ]
                .into_iter()
                .filter_map(|(reserved, name)| reserved.then_some(name))
                .collect();
                let reason = if self.executable_unlinked && active.is_empty() {
                    "The running service's executable was removed. Logilux needs to start the service from the current installation.".into()
                } else if self.executable_unlinked {
                    format!(
                        "The service still has {} reserved. Its executable was removed. Restarting ends that work and starts the service from the current installation.",
                        active.join(", ")
                    )
                } else if active.is_empty() {
                    format!("The older service ({}) is idle and needs upgrading.", info.build_version)
                } else {
                    format!(
                        "The older service ({}) still has {} reserved. Restarting ends that work and finishes the upgrade.",
                        info.build_version,
                        active.join(", ")
                    )
                };
                (true, reason)
            }
            Kind::Legacy {activity,..} => (true,format!("The older service has {activity}. Restart service to stop any microphone or macro work and finish upgrading.")),
        };
        UpgradeNotice {
            peer: self.peer.clone(),
            reason,
            can_restart,
        }
    }
    fn idle(&self) -> bool {
        match &self.kind {
            Kind::Modern(info) => info.idle(),
            Kind::Legacy { idle, .. } => *idle,
        }
    }
}
fn compare_version(a: &str, b: &str) -> Option<std::cmp::Ordering> {
    fn components(text: &str) -> Option<[u64; 3]> {
        let mut out = [0; 3];
        let mut parts = text.split('.');
        for value in &mut out {
            let part = parts.next()?;
            if part.is_empty()
                || (part.len() > 1 && part.starts_with('0'))
                || !part.bytes().all(|b| b.is_ascii_digit())
            {
                return None;
            }
            *value = part.parse().ok()?;
        }
        parts.next().is_none().then_some(out)
    }
    Some(components(a)?.cmp(&components(b)?))
}
#[derive(serde::Deserialize)]
struct Reply {
    version: u32,
    id: u64,
    result: std::result::Result<serde_json::Value, RemoteError>,
}
fn exchange(
    path: &Path,
    request: Request,
    version: u32,
    expected: Option<&ServicePeer>,
    deadline: Instant,
) -> Result<(ServicePeer, Reply)> {
    let (mut stream, peer) = io::connect(path, deadline)?;
    if expected.is_some_and(|expected| expected != &peer) {
        return Err(Error::Unavailable(
            "The service changed while checking it. Refresh its status before restarting.".into(),
        ));
    }
    let id = super::NEXT_ID.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let info_request = matches!(request, Request::ServiceInfo);
    let wire = WireRequest {
        client_version: Some(BUILD_VERSION.into()),
        deadline_monotonic_ns: None,
        version,
        id,
        request,
    };
    let body = serde_json::to_vec(&wire)?;
    io::write_until(&mut stream, &body, deadline)?;
    io::write_until(&mut stream, b"\n", deadline)?;
    stream.set_read_timeout(Some(io::remaining(deadline)?))?;
    let bytes = read_reply(&mut stream, deadline)?;
    let reply: Reply = serde_json::from_slice(&bytes)?;
    // A legacy server cannot deserialize ServiceInfo and reports id0/IPC7. This
    // exception only permits a subsequent read-only, explicitly version7 snapshot.
    if reply.id != id && !(info_request && reply.version == 7 && reply.result.is_err()) {
        return Err(Error::Protocol(
            "Service management response identity mismatch".into(),
        ));
    }
    Ok((peer, reply))
}
pub(super) fn read_reply(
    stream: &mut std::os::unix::net::UnixStream,
    deadline: Instant,
) -> Result<Vec<u8>> {
    let mut message = Vec::new();
    let mut chunk = [0; 4096];
    loop {
        stream.set_read_timeout(Some(io::remaining(deadline)?))?;
        let count = match stream.read(&mut chunk) {
            Ok(0) => {
                return Err(Error::Protocol(
                    "Incomplete service management response".into(),
                ));
            }
            Ok(count) => count,
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(e) => return Err(e.into()),
        };
        let newline = chunk[..count].iter().position(|byte| *byte == b'\n');
        let append = newline.unwrap_or(count);
        if message.len() + append > MAX_MESSAGE {
            return Err(Error::Protocol(
                "Service management response exceeds size limit".into(),
            ));
        }
        message.extend_from_slice(&chunk[..append]);
        if newline.is_some() {
            return Ok(message);
        }
    }
}

fn inspect(path: &Path, expected: Option<&ServicePeer>, deadline: Instant) -> Result<Inspection> {
    let (peer, reply) = exchange(path, Request::ServiceInfo, 1, expected, deadline)?;
    if reply.version == 1 {
        let value = reply.result.map_err(|e| Error::Remote {
            kind: e.kind,
            message: e.message,
        })?;
        let info: ServiceInfo = serde_json::from_value(
            value
                .get("ServiceInfo")
                .cloned()
                .ok_or_else(|| Error::Protocol("Unexpected service-info response".into()))?,
        )?;
        let executable_unlinked =
            io::executable_unlinked(&Path::new("/proc").join(peer.pid.to_string()).join("exe"));
        return Ok(Inspection {
            peer,
            kind: Kind::Modern(info),
            executable_unlinked,
        });
    }
    if reply.version != 7 {
        return Err(Error::Unavailable("The service protocol is unknown or newer. Reopen the installed app; no service was stopped.".into()));
    }
    let (_, reply) = exchange(path, Request::Snapshot, 7, Some(&peer), deadline)?;
    if reply.version != 7 {
        return Err(Error::Unavailable(
            "The service changed during legacy inspection".into(),
        ));
    }
    let result = reply.result.map_err(|e| Error::Remote {
        kind: e.kind,
        message: e.message,
    })?;
    let snapshot = result.get("Snapshot");
    let phase = snapshot
        .and_then(|s| s.pointer("/voice/phase"))
        .and_then(serde_json::Value::as_str);
    let macro_state = snapshot.and_then(|s| s.get("macro_status"));
    let idle = matches!(phase, Some("" | "Stopped"))
        && macro_state.is_some_and(serde_json::Value::is_null);
    let activity = if idle {
        "no active work"
    } else if phase.is_some_and(|p| !matches!(p, "" | "Stopped")) {
        "active microphone work"
    } else {
        "unknown or active macro activity"
    };
    Ok(Inspection {
        peer,
        kind: Kind::Legacy { idle, activity },
        executable_unlinked: false,
    })
}
struct Quiesced {
    public: PathBuf,
    private: PathBuf,
    peer: ServicePeer,
    restore: bool,
}
impl Quiesced {
    fn take(public: &Path, peer: &ServicePeer) -> Result<Self> {
        if !io::same_socket(public, peer) {
            return Err(Error::Unavailable(
                "Service socket changed before upgrade".into(),
            ));
        }
        for _ in 0..8 {
            let name = format!(".u-{}", &uuid::Uuid::new_v4().simple().to_string()[..8]);
            let private = public.with_file_name(name);
            match io::rename_no_replace(public, &private) {
                Ok(()) => {
                    return Ok(Self {
                        public: public.into(),
                        private,
                        peer: peer.clone(),
                        restore: true,
                    });
                }
                Err(Error::Io(e)) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
                Err(e) => return Err(e),
            }
        }
        Err(Error::Unavailable(
            "Could not reserve a private upgrade socket".into(),
        ))
    }
    fn finish(mut self) -> Result<()> {
        if io::same_socket(&self.private, &self.peer) {
            fs::remove_file(&self.private)?;
        }
        self.restore = false;
        Ok(())
    }
}
impl Drop for Quiesced {
    fn drop(&mut self) {
        if self.restore && io::same_socket(&self.private, &self.peer) {
            // No overwrite: if another peer occupies the public path, retain the
            // private recovery key for the next launch rather than deleting it.
            let _ = io::rename_no_replace(&self.private, &self.public);
        }
    }
}
fn recovery_name(name: &std::ffi::OsStr) -> bool {
    name.to_str().is_some_and(|s| {
        s.len() == 11
            && s.starts_with(".u-")
            && s[3..]
                .bytes()
                .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
    })
}
fn recover(state: &Path, deadline: Instant) -> Result<()> {
    let public = state.join("service.sock");
    let mut live = Vec::new();
    let mut dead = Vec::new();
    for entry in fs::read_dir(state)? {
        let entry = entry?;
        if !recovery_name(&entry.file_name()) {
            continue;
        }
        let path = entry.path();
        // Only our exact private-socket namespace, type, UID and permissions.
        // Occupied non-socket paths are left untouched and reported.
        let metadata = io::owned_socket(&path)?;
        match io::connect(&path, deadline) {
            Ok((_, peer)) => live.push((path, peer)),
            Err(e) if io::absent(&e) => dead.push((path, metadata)),
            Err(e) => return Err(e),
        }
    }
    if live.len() > 1 {
        return Err(Error::Unavailable(
            "Multiple abandoned service upgrades need inspection; no socket was replaced".into(),
        ));
    }
    if let Some((path, _)) = live.first() {
        match io::connect(&public, deadline) {
            Ok(_) => {
                return Err(Error::Unavailable(
                    "A public service and an abandoned upgrade are both alive; neither was stopped"
                        .into(),
                ));
            }
            Err(e) if io::absent(&e) => {
                if public.exists() {
                    io::owned_socket(&public)?;
                    fs::remove_file(&public)?;
                }
                io::rename_no_replace(path, &public)?;
            }
            Err(e) => return Err(e),
        }
    }
    use std::os::unix::fs::MetadataExt;
    for (path, before) in dead {
        if io::owned_socket(&path)
            .is_ok_and(|now| (now.dev(), now.ino()) == (before.dev(), before.ino()))
        {
            fs::remove_file(path)?;
        }
    }
    Ok(())
}
fn stop_old(state: &Path, inspection: &Inspection, forced: bool, deadline: Instant) -> Result<()> {
    let public = state.join("service.sock");
    let quiesced = if matches!(inspection.kind, Kind::Legacy { .. }) {
        Some(Quiesced::take(&public, &inspection.peer)?)
    } else {
        None
    };
    let path = quiesced
        .as_ref()
        .map_or(public.as_path(), |q| q.private.as_path());
    let current = inspect(path, Some(&inspection.peer), deadline)?;
    if !current.notice().can_restart {
        return Err(Error::Upgrade(Box::new(current.notice())));
    }
    if !forced && !current.idle() {
        return Err(Error::Upgrade(Box::new(current.notice())));
    }
    let require_idle = !forced && matches!(current.kind, Kind::Modern(_));
    let operation = if require_idle {
        Request::ShutdownIfIdle
    } else {
        Request::Shutdown
    };
    let (_, reply) = exchange(path, operation, 1, Some(&inspection.peer), deadline)?;
    if reply.version != 1 {
        return Err(Error::Protocol("Unexpected shutdown protocol".into()));
    }
    if let Err(error) = reply.result {
        // Work can start after inspection but before the daemon checks ShutdownIfIdle.
        if require_idle
            && let Ok(updated) = inspect(path, Some(&inspection.peer), deadline)
            && !updated.matching()
            && !updated.idle()
        {
            return Err(Error::Upgrade(Box::new(updated.notice())));
        }
        return Err(Error::Remote {
            kind: error.kind,
            message: error.message,
        });
    }
    // The old instance removes its public socket before releasing service.lock.
    // Do not mistake the missing socket alone for completed shutdown.
    let instance = io::private_lock(&state.join("service.lock"))?;
    io::lock_until(&instance, deadline)?;
    drop(instance);
    if let Some(quiesced) = quiesced {
        quiesced.finish()?;
    }
    Ok(())
}
#[derive(Debug)]
struct Launch {
    executable: PathBuf,
    appimage: bool,
}
impl Launch {
    fn resolve(
        executable: PathBuf,
        appimage: Option<std::ffi::OsString>,
        appdir: Option<std::ffi::OsString>,
    ) -> Result<Self> {
        // A terminal can export its own APPIMAGE. Only use this executable's AppDir.
        let own_image = appdir
            .map(PathBuf::from)
            .filter(|dir| dir.is_absolute())
            .is_some_and(|dir| {
                let expected = dir.join("usr/bin");
                executable.parent().is_some_and(|parent| {
                    parent.canonicalize().unwrap_or_else(|_| parent.into())
                        == expected.canonicalize().unwrap_or(expected)
                })
            });
        if let Some(appimage) = appimage.filter(|_| own_image) {
            let path = PathBuf::from(appimage);
            if !path.is_absolute() || !path.is_file() {
                return Err(Error::Unavailable("The original AppImage launcher is unavailable. Reopen the AppImage from its saved location.".into()));
            }
            Ok(Self {
                executable: path,
                appimage: true,
            })
        } else {
            Ok(Self {
                executable,
                appimage: false,
            })
        }
    }
    fn executable_command(&self) -> Command {
        let mut command = Command::new(&self.executable);
        if self.appimage {
            command
                .arg("--appimage-extract-and-run")
                .env_remove("APPDIR");
        }
        command
    }
    fn command(&self, state: &Path) -> Command {
        let mut command = self.executable_command();
        command
            .arg("daemon")
            .arg("--state-dir")
            .arg(state)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        command
    }
}
pub(crate) fn current_administrator_command() -> Result<Command> {
    let launch = Launch::resolve(
        std::env::current_exe()?,
        std::env::var_os("APPIMAGE"),
        std::env::var_os("APPDIR"),
    )?;
    if !launch.appimage {
        return Ok(launch.executable_command());
    }
    // This trusted system shell is elevated first. Only the root process creates
    // the extraction directory; no user-chosen/shared cache crosses that boundary.
    let mut command = Command::new("/bin/sh");
    command.args(["-c", "umask 077; logilux_setup=$(/usr/bin/mktemp -d /tmp/logilux-setup.XXXXXXXXXX) || exit 1; trap '/bin/rm -rf -- \"$logilux_setup\"' EXIT; trap 'exit 143' TERM HUP INT; TMPDIR=$logilux_setup; export TMPDIR; unset APPDIR NO_CLEANUP TARGET_APPIMAGE; \"$@\"", "logilux-device-setup"])
        .arg(launch.executable).arg("--appimage-extract-and-run");
    Ok(command)
}
fn wait_owned(state: &Path, deadline: Instant) -> Result<()> {
    loop {
        match inspect(&state.join("service.sock"), None, deadline) {
            Ok(info) if info.matching() => return Ok(()),
            Ok(info) => return Err(Error::Upgrade(Box::new(info.notice()))),
            Err(error) if io::absent(&error) => io::pause(deadline)?,
            Err(error) => return Err(error),
        }
    }
}
fn launch(state: &Path, deadline: Instant) -> Result<()> {
    if systemd::start_owned(state, deadline)? {
        return wait_owned(state, deadline);
    }
    let source = Launch::resolve(
        std::env::current_exe()?,
        std::env::var_os("APPIMAGE"),
        std::env::var_os("APPDIR"),
    )?;
    launch_with(state, &source, deadline)
}
fn launch_with(state: &Path, source: &Launch, deadline: Instant) -> Result<()> {
    use std::os::unix::{fs::MetadataExt, process::CommandExt};
    io::remaining(deadline)?;
    let socket = state.join("service.sock");
    let before = io::pin_owned_socket(&socket).ok();
    let mut command = source.command(state);
    let cache = if source.appimage {
        use std::os::unix::fs::DirBuilderExt;
        let cache = state.join(format!(".appimage-{}", uuid::Uuid::new_v4().simple()));
        fs::DirBuilder::new().mode(0o700).create(&cache)?;
        // Keep a daemon-owned parent even with per-launch runtime extraction.
        // Its supervisor preserves cleanup ownership beyond the GUI/CLI client
        // and keeps the existing helper and administrator lifetime boundaries.
        let mut supervisor = Command::new("/bin/sh");
        supervisor.args(["-c", "logilux_cache=$1; shift; trap '/bin/rm -rf -- \"$logilux_cache\"' EXIT; trap 'exit 143' TERM HUP INT; \"$@\"", "logilux-appimage-daemon"])
            .arg(&cache).arg(command.get_program()).args(command.get_args())
            .env("TMPDIR", &cache).env_remove("APPDIR").env_remove("NO_CLEANUP")
            .stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
        command = supervisor;
        Some(cache)
    } else {
        None
    };
    // Extraction wrappers may spawn the real daemon. Own the complete startup
    // process group so a pre-bind timeout cannot leave wrapper children behind.
    command.process_group(0);
    let mut child = match command.spawn() {
        Ok(child) => child,
        Err(error) => {
            if let Some(cache) = cache {
                let _ = fs::remove_dir_all(cache);
            }
            return Err(error.into());
        }
    };
    let result = loop {
        match inspect(&socket, None, deadline) {
            Ok(info) if info.matching() => break Ok(()),
            Ok(info) => break Err(Error::Upgrade(Box::new(info.notice()))),
            Err(e) if io::absent(&e) => {}
            Err(e) => break Err(e),
        }
        match child.try_wait() {
            Ok(Some(status)) => {
                break Err(Error::Unavailable(format!(
                    "Device service failed to start ({status}); run the daemon command for details"
                )));
            }
            Err(e) => break Err(e.into()),
            Ok(None) => {}
        }
        if let Err(e) = io::pause(deadline) {
            break Err(e);
        }
    };
    if result.is_err() {
        let newly_exported = io::owned_socket(&socket).is_ok_and(|current| {
            before
                .as_ref()
                .is_none_or(|(_, old)| (current.dev(), current.ino()) != (old.dev(), old.ino()))
        });
        let live = io::connect(&socket, Instant::now() + Duration::from_millis(100)).is_ok();
        if !newly_exported && !live {
            // SAFETY: this PID remains reserved by our unreaped child and was
            // made a fresh process-group leader by CommandExt::process_group.
            // Only descendants of this owned startup group can be signalled.
            let group = -(child.id() as i32);
            unsafe {
                libc::kill(group, libc::SIGTERM);
            }
            std::thread::sleep(Duration::from_millis(30));
            unsafe {
                libc::kill(group, libc::SIGKILL);
            }
            let _ = child.wait();
            if let Some(cache) = cache {
                let _ = fs::remove_dir_all(cache);
            }
            return result;
        }
    }
    // Reap both successful long-lived daemons and failed wrappers without
    // blocking the UI worker indefinitely in waitpid.
    std::thread::spawn(move || {
        let _ = child.wait();
    });
    result
}

fn wait_for_service_slot(
    state: &Path,
    socket: &Path,
    deadline: Instant,
) -> Result<Option<Inspection>> {
    // Shutdown removes the socket before releasing the instance lock. A
    // daemon that is still starting can also hold the lock before binding.
    let instance = io::private_lock(&state.join("service.lock"))?;
    while !io::try_lock(&instance)? {
        io::pause(deadline)?;
        match inspect(socket, None, deadline) {
            Ok(info) => return Ok(Some(info)),
            Err(error) if io::absent(&error) => {}
            Err(error) => return Err(error),
        }
    }
    Ok(None)
}

fn ensure(state: &Path, forced: Option<&ServicePeer>) -> Result<()> {
    io::validate_state(state)?;
    // A verified lighting write and its rollback can occupy the service thread.
    let deadline = Instant::now() + HOST_CONTROL_BUDGET + Duration::from_secs(8);
    let lock = io::private_lock(&state.join("upgrade.lock"))?;
    io::lock_until(&lock, deadline)?;
    recover(state, deadline)?;
    let socket = state.join("service.sock");
    let info = match inspect(&socket, forced, deadline) {
        Ok(info) => info,
        Err(e) if io::absent(&e) && forced.is_none() => {
            match wait_for_service_slot(state, &socket, deadline)? {
                Some(info) => info,
                None => return launch(state, deadline),
            }
        }
        Err(e) => return Err(e),
    };
    if info.matching() {
        if forced.is_some() {
            return Err(Error::Unavailable(
                "The service has already changed to the current build. No restart was performed."
                    .into(),
            ));
        }
        return Ok(());
    }
    let notice = info.notice();
    if !notice.can_restart || (!info.idle() && forced.is_none()) {
        return Err(Error::Upgrade(Box::new(notice)));
    }
    systemd::remember(state, &info.peer, deadline)?;
    stop_old(state, &info, forced.is_some(), deadline)?;
    launch(state, deadline)
}
pub fn ensure_service(state: &Path) -> Result<()> {
    ensure(state, None)
}
pub fn restart_service(state: &Path, expected: &ServicePeer) -> Result<()> {
    ensure(state, Some(expected))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        io::{BufReader, Write},
        os::unix::{fs::PermissionsExt, net::UnixListener},
    };
    #[test]
    fn service_inspection_verifies_build_and_allows_queued_lighting_work() {
        for (build, protocol, accepted, busy) in [
            (BUILD_VERSION, VERSION, true, false),
            ("0.8.3", VERSION, false, false),
            (BUILD_VERSION, VERSION - 1, false, false),
            (BUILD_VERSION, VERSION, true, true),
        ] {
            let t = tempfile::Builder::new()
                .permissions(fs::Permissions::from_mode(0o700))
                .tempdir()
                .unwrap();
            let path = t.path().join("service.sock");
            let socket = UnixListener::bind(&path).unwrap();
            fs::set_permissions(&path, fs::Permissions::from_mode(0o600)).unwrap();
            let server = std::thread::spawn(move || {
                let (mut stream, _) = socket.accept().unwrap();
                let mut line = String::new();
                use std::io::BufRead;
                BufReader::new(&stream).read_line(&mut line).unwrap();
                let wire: WireRequest = serde_json::from_str(&line).unwrap();
                if busy {
                    std::thread::sleep(Duration::from_millis(8_100));
                }
                let response = WireResponse {
                    service_version: Some(build.into()),
                    version: 1,
                    id: wire.id,
                    result: Ok(Response::ServiceInfo(ServiceInfo {
                        build_version: build.into(),
                        protocol_version: protocol,
                        voice_active: false,
                        macro_active: false,
                        playback_active: false,
                        preview_active: false,
                        camera_control_active: false,
                        headset_mic_active: false,
                        wheel_range_active: false,
                        button_mapping_active: false,
                        pairing_active: false,
                        firmware_install_active: false,
                    })),
                };
                stream
                    .write_all(&serde_json::to_vec(&response).unwrap())
                    .unwrap();
                stream.write_all(b"\n").unwrap();
            });
            let result = if busy {
                ensure_service(t.path())
            } else {
                wait_owned(t.path(), Instant::now() + Duration::from_secs(1))
            };
            assert_eq!(
                result.is_ok(),
                accepted,
                "replacement build {build} protocol {protocol} was not checked: {result:?}"
            );
            server.join().unwrap();
        }
    }
    #[test]
    fn original_appimage_launcher_is_used_instead_of_the_extracted_executable() {
        let t = tempfile::tempdir().unwrap();
        let image = t.path().join("Logilux test.AppImage");
        fs::write(&image, b"fixture").unwrap();
        let launch = Launch::resolve(
            PathBuf::from("/deleted/extraction/usr/bin/logilux"),
            Some(image.clone().into_os_string()),
            Some("/deleted/extraction".into()),
        )
        .unwrap();
        let command = launch.command(t.path());
        assert_eq!(command.get_program(), image.as_os_str());
        let args: Vec<_> = command.get_args().collect();
        assert_eq!(args[0], "--appimage-extract-and-run");
        assert_eq!(args[1], "daemon");
        assert!(
            command
                .get_envs()
                .any(|(key, value)| key == "APPDIR" && value.is_none())
        );
        assert!(
            Launch::resolve(
                PathBuf::from("/deleted/extraction/usr/bin/logilux"),
                Some(t.path().join("missing").into_os_string()),
                Some("/deleted/extraction".into())
            )
            .is_err()
        );
    }
    #[test]
    fn service_management_deadline_is_shared_across_partial_reads() {
        let t = tempfile::Builder::new()
            .permissions(fs::Permissions::from_mode(0o700))
            .tempdir()
            .unwrap();
        let path = t.path().join("service.sock");
        let listener = UnixListener::bind(&path).unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o600)).unwrap();
        let server = std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let mut reader = BufReader::new(&stream);
            let mut line = String::new();
            use std::io::BufRead;
            reader.read_line(&mut line).unwrap();
            drop(reader);
            for _ in 0..15 {
                if stream.write_all(b" ").is_err() {
                    break;
                }
                std::thread::sleep(Duration::from_millis(20));
            }
        });
        let start = Instant::now();
        let result = exchange(
            &path,
            Request::ServiceInfo,
            1,
            None,
            start + Duration::from_millis(60),
        );
        let elapsed = start.elapsed();
        server.join().unwrap();
        assert!(result.is_err());
        assert!(
            elapsed < Duration::from_millis(200),
            "partial replies extended management deadline to {elapsed:?}"
        );
    }
    #[test]
    fn non_semver_or_newer_builds_are_never_assumed_older() {
        assert_eq!(
            compare_version("0.10.0", "0.9.9"),
            Some(std::cmp::Ordering::Greater)
        );
        for version in ["0.8.4-dev", "0.08.4", "unknown", "0.8", "1.0.0.0"] {
            assert_eq!(compare_version(version, BUILD_VERSION), None);
        }
    }
    #[test]
    fn an_unlinked_socket_stays_distinct_from_its_replacement_while_pinned() {
        use std::os::unix::fs::MetadataExt;

        let state = tempfile::tempdir().unwrap();
        let path = state.path().join("service.sock");
        let listener = UnixListener::bind(&path).unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o600)).unwrap();
        let (pin, original) = io::pin_owned_socket(&path).unwrap();
        drop(listener);
        fs::remove_file(&path).unwrap();
        let _replacement = UnixListener::bind(&path).unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o600)).unwrap();

        let unlinked = pin.metadata().unwrap();
        assert_eq!(unlinked.nlink(), 0);
        assert_eq!(
            (unlinked.dev(), unlinked.ino()),
            (original.dev(), original.ino())
        );
        let current = io::owned_socket(&path).unwrap();
        assert_ne!(
            (original.dev(), original.ino()),
            (current.dev(), current.ino())
        );
    }

    #[test]
    fn timed_out_appimage_launcher_reaps_its_owned_child_group() {
        let t = tempfile::Builder::new()
            .permissions(fs::Permissions::from_mode(0o700))
            .tempdir()
            .unwrap();
        let script = t.path().join("fake.AppImage");
        fs::write(
            &script,
            b"#!/bin/sh\nsleep 60 &\nprintf '%s %s\\n' \"$$\" \"$!\" > \"$4/children.tmp\"\nmv \"$4/children.tmp\" \"$4/children\"\nwait\n",
        )
        .unwrap();
        fs::set_permissions(&script, fs::Permissions::from_mode(0o700)).unwrap();
        let launch = Launch {
            executable: script,
            appimage: true,
        };
        let result = launch_with(t.path(), &launch, Instant::now() + Duration::from_secs(2));
        let ids = fs::read_to_string(t.path().join("children"))
            .expect("fake AppImage must finish starting its child before the deadline");
        let ids: Vec<i32> = ids
            .split_whitespace()
            .map(|id| id.parse().unwrap())
            .collect();
        let [_, child_id]: [i32; 2] = ids.try_into().expect("launcher and helper PIDs");
        let until = Instant::now() + Duration::from_millis(200);
        let was_running = loop {
            let state = fs::read_to_string(format!("/proc/{}/stat", child_id)).unwrap_or_default();
            let running = state
                .rsplit_once(") ")
                .is_some_and(|(_, state)| !state.starts_with('Z'));
            if !running || Instant::now() >= until {
                break running;
            }
            std::thread::sleep(Duration::from_millis(5));
        };
        // Cleanup this test-owned PID even when the regression fails.
        unsafe {
            libc::kill(child_id, libc::SIGKILL);
        }
        assert!(matches!(result, Err(Error::Timeout)), "{result:?}");
        assert!(
            !was_running,
            "launcher timeout left its extraction/helper child alive"
        );
    }
    #[test]
    fn native_binary_does_not_reuse_an_unrelated_inherited_appimage_launcher() {
        let t = tempfile::tempdir().unwrap();
        let foreign = t.path().join("Terminal.AppImage");
        fs::write(&foreign, b"fixture").unwrap();
        let native = PathBuf::from("/usr/bin/logilux");
        let launch = Launch::resolve(
            native.clone(),
            Some(foreign.into_os_string()),
            Some(t.path().join("Terminal.AppDir").into_os_string()),
        )
        .unwrap();
        assert!(
            !launch.appimage,
            "inherited terminal APPIMAGE must not become the daemon launcher"
        );
        assert_eq!(launch.executable, native);
    }
}
