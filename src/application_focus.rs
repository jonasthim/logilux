pub(crate) mod gnome;
mod kwin;

use crate::{
    application_link::{ApplicationLink, steam_app_id},
    model::Profile,
    protocol::ApplicationDetection,
};
use std::{
    fs,
    io::Read,
    num::NonZeroU32,
    os::{
        fd::AsRawFd,
        unix::{ffi::OsStrExt, fs::MetadataExt},
    },
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    thread,
    time::{Duration, Instant},
};
use uuid::Uuid;
use x11rb::{
    connection::Connection,
    errors::ReplyError,
    protocol::{
        res::{ClientIdMask, ClientIdSpec, ConnectionExt as _},
        xproto::{Atom, AtomEnum, ConnectionExt as _, Window},
    },
    rust_connection::RustConnection,
};

const SAMPLE_INTERVAL: Duration = Duration::from_millis(250);
const SAMPLE_EXPIRY: Duration = Duration::from_secs(2);
const RETRY_INTERVAL: Duration = Duration::from_secs(2);

struct Foreground {
    executable: PathBuf,
    steam_app: Option<NonZeroU32>,
}

fn matching_profile(profiles: &[Profile], foreground: &Foreground) -> Option<Uuid> {
    let links = profiles.iter().filter_map(|profile| {
        ApplicationLink::parse(profile.application.as_deref()?).map(|link| (link, profile.id))
    });
    if let Some(app_id) = foreground.steam_app {
        let mut matches = links.clone().filter_map(|(link, id)| match link {
            ApplicationLink::Steam(value) if value == app_id => Some(id),
            _ => None,
        });
        if let Some(id) = matches.next() {
            return matches.next().is_none().then_some(id);
        }
    }
    let mut matches = links.filter_map(|(link, id)| match link {
        ApplicationLink::Executable(path) if path == foreground.executable => Some(id),
        _ => None,
    });
    matches.next().filter(|_| matches.next().is_none())
}

struct Sample {
    detection: ApplicationDetection,
    foreground: Option<Foreground>,
    observed_at: Instant,
}

pub(crate) struct Monitor {
    sample: Arc<Mutex<Sample>>,
    stop: Arc<AtomicBool>,
    steam_links: Arc<AtomicBool>,
    worker: thread::JoinHandle<()>,
}

impl Monitor {
    pub(crate) fn start(state_dir: &Path, read_steam_ids: bool) -> Option<Self> {
        let sample = Arc::new(Mutex::new(Sample {
            detection: ApplicationDetection::Waiting,
            foreground: None,
            observed_at: Instant::now(),
        }));
        let stop = Arc::new(AtomicBool::new(false));
        let steam_links = Arc::new(AtomicBool::new(read_steam_ids));
        let worker = thread::Builder::new()
            .name("logilux-application-focus".into())
            .spawn({
                let sample = Arc::clone(&sample);
                let stop = Arc::clone(&stop);
                let steam_links = Arc::clone(&steam_links);
                let state_dir = state_dir.to_path_buf();
                move || {
                    if wayland_session() {
                        if gnome::is_desktop() {
                            gnome::watch(&sample, &stop, &steam_links);
                        } else {
                            kwin::watch(&state_dir, &sample, &stop, &steam_links);
                        }
                    } else {
                        watch_x11(&sample, &stop, &steam_links);
                    }
                }
            })
            .ok()?;
        Some(Self {
            sample,
            stop,
            steam_links,
            worker,
        })
    }

    pub(crate) fn set_read_steam_ids(&self, enabled: bool) {
        self.steam_links.store(enabled, Ordering::Relaxed);
    }

    pub(crate) fn resolve(&self, profiles: &[Profile]) -> (ApplicationDetection, Option<Uuid>) {
        let Ok(sample) = self.sample.lock() else {
            return (ApplicationDetection::Unavailable, None);
        };
        if sample.observed_at.elapsed() >= SAMPLE_EXPIRY {
            return (ApplicationDetection::Unavailable, None);
        }
        let profile = sample
            .foreground
            .as_ref()
            .and_then(|foreground| matching_profile(profiles, foreground));
        (sample.detection, profile)
    }

    pub(crate) fn finish(self) {
        self.stop.store(true, Ordering::Relaxed);
        self.worker.thread().unpark();
        let deadline = Instant::now() + Duration::from_secs(2);
        while !self.worker.is_finished() && Instant::now() < deadline {
            thread::sleep(Duration::from_millis(10));
        }
    }
}

impl Drop for Monitor {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        self.worker.thread().unpark();
    }
}

fn publish(
    sample: &Mutex<Sample>,
    detection: ApplicationDetection,
    foreground: Option<Foreground>,
) {
    if let Ok(mut sample) = sample.lock() {
        *sample = Sample {
            detection,
            foreground,
            observed_at: Instant::now(),
        };
    }
}

pub(crate) fn wayland_session() -> bool {
    // Xwayland has only X11 surfaces. Its foreground can outlast Wayland focus.
    std::env::var_os("WAYLAND_DISPLAY").is_some()
        || std::env::var_os("WAYLAND_SOCKET").is_some()
        || std::env::var_os("XDG_SESSION_TYPE").is_some_and(|session| session == "wayland")
}

fn watch_x11(sample: &Mutex<Sample>, stop: &AtomicBool, steam_links: &AtomicBool) {
    if std::env::var_os("DISPLAY").is_none() {
        publish(sample, ApplicationDetection::Unavailable, None);
        return;
    }
    while !stop.load(Ordering::Relaxed) {
        if let Ok(x11) = X11::connect() {
            while !stop.load(Ordering::Relaxed) {
                let Ok(pid) = x11.foreground_pid() else {
                    break;
                };
                let foreground =
                    pid.and_then(|pid| local_application(pid, steam_links.load(Ordering::Relaxed)));
                publish(sample, ApplicationDetection::Ready, foreground);
                thread::park_timeout(SAMPLE_INTERVAL);
            }
        }
        publish(sample, ApplicationDetection::Unavailable, None);
        thread::park_timeout(RETRY_INTERVAL);
    }
}

struct X11 {
    connection: RustConnection,
    root: Window,
    active_window: Atom,
}

impl X11 {
    fn connect() -> Result<Self, Box<dyn std::error::Error>> {
        let (connection, screen) = x11rb::connect(None)?;
        let root = connection.setup().roots[screen].root;
        let active_window = connection
            .intern_atom(true, b"_NET_ACTIVE_WINDOW")?
            .reply()?
            .atom;
        let supported = connection
            .intern_atom(true, b"_NET_SUPPORTED")?
            .reply()?
            .atom;
        if active_window == 0 || supported == 0 {
            return Err("The X11 window manager has no foreground property".into());
        }
        let supported = connection
            .get_property(false, root, supported, AtomEnum::ATOM, 0, 2048)?
            .reply()?;
        if !supported
            .value32()
            .is_some_and(|mut atoms| atoms.any(|atom| atom == active_window))
        {
            return Err("The X11 window manager does not advertise foreground detection".into());
        }
        let version = connection.res_query_version(1, 2)?.reply()?;
        if (version.server_major, version.server_minor) < (1, 2) {
            return Err("The X11 server cannot identify local window owners".into());
        }
        if client_pid(&connection, connection.setup().resource_id_base)? != Some(std::process::id())
        {
            return Err(
                "The X11 server does not share the service's local process namespace".into(),
            );
        }
        Ok(Self {
            connection,
            root,
            active_window,
        })
    }

    fn foreground_pid(&self) -> Result<Option<u32>, ReplyError> {
        let window = self
            .connection
            .get_property(false, self.root, self.active_window, AtomEnum::WINDOW, 0, 1)?
            .reply()?;
        let Some(window) = window
            .value32()
            .and_then(|mut values| values.next())
            .filter(|window| *window != 0 && *window != self.root)
        else {
            return Ok(None);
        };
        match client_pid(&self.connection, window) {
            Ok(pid) => Ok(pid),
            // The foreground may close between the two requests.
            Err(ReplyError::X11Error(_)) => Ok(None),
            Err(error) => Err(error),
        }
    }
}

fn client_pid(connection: &RustConnection, client: u32) -> Result<Option<u32>, ReplyError> {
    let response = connection
        .res_query_client_ids(&[ClientIdSpec {
            client,
            mask: ClientIdMask::LOCAL_CLIENT_PID,
        }])?
        .reply()?;
    let mut pids = response
        .ids
        .iter()
        .filter_map(|owner| match owner.value.as_slice() {
            [pid] if owner.spec.mask == ClientIdMask::LOCAL_CLIENT_PID && *pid > 0 => Some(*pid),
            _ => None,
        });
    Ok(pids.next().filter(|_| pids.next().is_none()))
}

struct ForegroundProcess(fs::File);

impl ForegroundProcess {
    fn open(pid: u32) -> Option<Self> {
        fs::File::open(format!("/proc/{pid}")).ok().map(Self)
    }

    fn application(&self, read_steam_id: bool) -> Option<Foreground> {
        if self.0.metadata().ok()?.uid() != unsafe { libc::geteuid() } {
            return None;
        }
        // Resolve both properties through the original process directory.
        let proc = PathBuf::from(format!("/proc/self/fd/{}", self.0.as_raw_fd()));
        let executable = fs::read_link(proc.join("exe")).ok()?;
        if !executable.is_absolute() || executable.as_os_str().as_bytes().ends_with(b" (deleted)") {
            return None;
        }
        let steam_app = if read_steam_id {
            process_steam_app(&proc)
        } else {
            None
        };
        Some(Foreground {
            executable,
            steam_app,
        })
    }
}

fn local_application(pid: u32, read_steam_id: bool) -> Option<Foreground> {
    ForegroundProcess::open(pid)?.application(read_steam_id)
}

fn process_steam_app(proc: &Path) -> Option<NonZeroU32> {
    const LIMIT: u64 = 256 * 1024;
    let mut bytes = Vec::new();
    fs::File::open(proc.join("environ"))
        .ok()?
        .take(LIMIT + 1)
        .read_to_end(&mut bytes)
        .ok()?;
    if bytes.len() as u64 > LIMIT {
        return None;
    }
    steam_id_from_environment(&bytes)
}

fn steam_id_from_environment(bytes: &[u8]) -> Option<NonZeroU32> {
    let mut found = None;
    for entry in bytes.split(|byte| *byte == 0) {
        let value = entry
            .strip_prefix(b"SteamAppId=")
            .or_else(|| entry.strip_prefix(b"STEAM_COMPAT_APP_ID="))
            .or_else(|| entry.strip_prefix(b"SteamGameId="));
        if let Some(value) = value {
            let id = steam_app_id(std::str::from_utf8(value).ok()?)?;
            if found.is_some_and(|prior| prior != id) {
                return None;
            }
            found = Some(id);
        }
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn application_match_requires_unique_absolute_executable() {
        let mut first = Profile::new("First").unwrap();
        let mut second = Profile::new("Second").unwrap();
        first.application = Some("/app/first/game".into());
        second.application = Some("/app/second/game".into());
        let id = first.id;
        assert_eq!(
            matching_profile(
                &[first.clone(), second.clone()],
                &foreground("/app/first/game", None)
            ),
            Some(id)
        );
        assert_eq!(
            matching_profile(
                &[first.clone(), second.clone()],
                &foreground("/app/third/game", None)
            ),
            None
        );
        second.application = first.application.clone();
        assert_eq!(
            matching_profile(
                &[first, second.clone()],
                &foreground("/app/first/game", None)
            ),
            None
        );
        second.application = Some("game".into());
        assert_eq!(matching_profile(&[second], &foreground("game", None)), None);
    }

    #[test]
    fn local_process_lookup_reads_the_real_executable() {
        assert_eq!(
            local_application(std::process::id(), false).map(|app| app.executable),
            std::env::current_exe().ok()
        );
        assert!(local_application(u32::MAX, true).is_none());
    }

    #[test]
    fn foreground_process_does_not_follow_a_reused_process_directory() {
        use std::os::unix::fs::symlink;

        let root = tempfile::tempdir().unwrap();
        let pid = root.path().join("42");
        let previous = root.path().join("previous");
        fs::create_dir(&pid).unwrap();
        symlink("/fixture/game", pid.join("exe")).unwrap();
        fs::write(pid.join("environ"), b"SteamAppId=730\0").unwrap();
        let process = ForegroundProcess(fs::File::open(&pid).unwrap());

        fs::rename(&pid, &previous).unwrap();
        fs::create_dir(&pid).unwrap();
        symlink("/fixture/replacement", pid.join("exe")).unwrap();
        fs::write(pid.join("environ"), b"SteamAppId=440\0").unwrap();

        let observed = process.application(true).unwrap();
        assert_eq!(observed.executable, Path::new("/fixture/game"));
        assert_eq!(observed.steam_app, NonZeroU32::new(730));
        fs::remove_dir_all(&previous).unwrap();
        assert!(process.application(true).is_none());

        let replacement = ForegroundProcess(fs::File::open(&pid).unwrap());
        let observed = replacement.application(true).unwrap();
        assert_eq!(observed.executable, Path::new("/fixture/replacement"));
        assert_eq!(observed.steam_app, NonZeroU32::new(440));
    }

    fn foreground(path: &str, steam_app: Option<u32>) -> Foreground {
        Foreground {
            executable: path.into(),
            steam_app: steam_app.and_then(NonZeroU32::new),
        }
    }

    #[test]
    fn steam_link_takes_priority_over_a_generic_proton_executable() {
        let mut proton = Profile::new("Proton").unwrap();
        proton.application = Some("/usr/bin/proton".into());
        let mut game = Profile::new("Game").unwrap();
        game.application = Some("steam:730".into());
        let known = foreground("/usr/bin/proton", Some(730));
        let another = foreground("/usr/bin/proton", Some(440));
        assert_eq!(
            matching_profile(&[proton.clone(), game.clone()], &known),
            Some(game.id)
        );
        assert_eq!(
            matching_profile(&[proton.clone(), game.clone()], &another),
            Some(proton.id)
        );
        let mut duplicate = Profile::new("Duplicate").unwrap();
        duplicate.application = Some("steam:0730".into());
        assert_eq!(matching_profile(&[proton, game, duplicate], &known), None);
    }

    #[test]
    fn steam_environment_requires_consistent_numeric_ids_and_exact_keys() {
        assert_eq!(
            steam_id_from_environment(
                b"SteamAppId=730\0STEAM_COMPAT_APP_ID=730\0SteamGameId=730\0OTHER=\xff\0"
            ),
            NonZeroU32::new(730)
        );
        assert_eq!(
            steam_id_from_environment(b"SomethingSteamAppId=730\0"),
            None
        );
        assert_eq!(
            steam_id_from_environment(b"SteamAppId=730\0SteamAppId=440\0"),
            None
        );
        assert_eq!(
            steam_id_from_environment(b"SteamAppId=730\0SteamGameId=440\0"),
            None
        );
        for value in [
            b"SteamAppId=0\0".as_slice(),
            b"SteamAppId=+730\0",
            b"SteamGameId=1141318444433215488\0",
            b"SteamAppId=\xff\0",
        ] {
            assert_eq!(steam_id_from_environment(value), None);
        }
    }
}
