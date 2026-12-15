use super::{
    ApplicationDetection, RETRY_INTERVAL, SAMPLE_INTERVAL, Sample, local_application, publish,
};
use std::{
    ffi::OsStr,
    fs,
    os::unix::fs::MetadataExt,
    path::{Path, PathBuf},
    sync::{
        Mutex,
        atomic::{AtomicBool, Ordering},
    },
    thread,
    time::Duration,
};
use zbus::blocking::{Proxy, connection::Builder, fdo::DBusProxy};

const SHELL: &str = "org.gnome.Shell";
const PATH: &str = "/io/github/jonasthim/Logilux/GnomeFocus";
const INTERFACE: &str = "io.github.jonasthim.Logilux.GnomeFocus";

pub(crate) fn is_desktop() -> bool {
    std::env::var("XDG_CURRENT_DESKTOP").is_ok_and(|desktop| {
        desktop
            .split(':')
            .any(|name| name.eq_ignore_ascii_case("GNOME"))
    })
}

pub(crate) fn display_path(runtime: Option<&Path>, display: &OsStr) -> Option<PathBuf> {
    let path = Path::new(display);
    if path.is_absolute() {
        return Some(path.to_path_buf());
    }
    if path.components().count() != 1 || path.file_name() != Some(display) {
        return None;
    }
    Some(runtime.filter(|dir| dir.is_absolute())?.join(path))
}

pub(super) fn watch(sample: &Mutex<Sample>, stop: &AtomicBool, steam_links: &AtomicBool) {
    let runtime = std::env::var_os("XDG_RUNTIME_DIR").map(PathBuf::from);
    let display = std::env::var_os("WAYLAND_DISPLAY").unwrap_or_else(|| "wayland-0".into());
    let Some(display) = display_path(runtime.as_deref(), &display) else {
        publish(sample, ApplicationDetection::Unavailable, None);
        return;
    };
    while !stop.load(Ordering::Relaxed) {
        let _ = observe_session(runtime.as_deref(), &display, sample, stop, steam_links);
        publish(sample, ApplicationDetection::Unavailable, None);
        if !stop.load(Ordering::Relaxed) {
            thread::park_timeout(RETRY_INTERVAL);
        }
    }
}

fn observe_session(
    runtime: Option<&Path>,
    display: &Path,
    sample: &Mutex<Sample>,
    stop: &AtomicBool,
    steam_links: &AtomicBool,
) -> Result<(), Box<dyn std::error::Error>> {
    let connection = Builder::session()?
        .method_timeout(Duration::from_millis(500))
        .build()?;
    let bus = DBusProxy::new(&connection)?;
    let owner = bus.get_name_owner(SHELL.try_into()?)?;
    let shell_pid = bus.get_connection_unix_process_id(owner.clone().into())?;
    let shell = PathBuf::from(format!("/proc/{shell_pid}"));
    // The compositor PID and PIDs it reports must belong to this session's local user and namespace.
    if fs::metadata(&shell)?.uid() != unsafe { libc::geteuid() }
        || fs::read_link(shell.join("ns/pid"))? != fs::read_link("/proc/self/ns/pid")?
    {
        return Err("GNOME Shell is outside this service's user or process namespace".into());
    }
    let proxy = Proxy::new(&connection, owner.as_str(), PATH, INTERFACE)?;
    while !stop.load(Ordering::Relaxed) {
        let (reported_display, pid): (String, u32) = proxy.call("GetFocusedProcessV1", &())?;
        if display_path(runtime, OsStr::new(&reported_display)).as_deref() != Some(display)
            || bus.get_name_owner(SHELL.try_into()?)? != owner
        {
            return Err("GNOME focus belongs to another display or Shell process".into());
        }
        if stop.load(Ordering::Relaxed) {
            break;
        }
        let foreground = (pid != 0)
            .then(|| local_application(pid, steam_links.load(Ordering::Relaxed)))
            .flatten();
        publish(sample, ApplicationDetection::Ready, foreground);
        thread::park_timeout(SAMPLE_INTERVAL);
    }
    Ok(())
}

#[cfg(feature = "desktop")]
mod installation;
#[cfg(feature = "desktop")]
pub(crate) use installation::{install, install_text};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalizes_absolute_and_session_relative_display_names() {
        let runtime = Path::new("/run/user/1000");
        let normalize = |name| display_path(Some(runtime), OsStr::new(name));
        assert_eq!(
            normalize("wayland-7"),
            normalize("/run/user/1000/wayland-7")
        );
        assert_ne!(normalize("wayland-7"), normalize("wayland-8"));
        assert!(normalize("").is_none());
        assert!(normalize("../wayland-7").is_none());
        assert!(normalize("wayland-7/").is_none());
        assert!(display_path(Some(Path::new("tmp")), OsStr::new("wayland-7")).is_none());
    }
}
