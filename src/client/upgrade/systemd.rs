//! Preserve an already-owned user unit across a binary replacement.
use super::{ServicePeer, io};
use crate::error::{Error, Result};
use serde::{Deserialize, Serialize};
use std::{
    fs::{self, OpenOptions},
    io::{Read, Write},
    os::unix::fs::{MetadataExt, OpenOptionsExt},
    path::{Path, PathBuf},
    process::{Command, Stdio},
    time::{Duration, Instant},
};
const UNIT: &str = "logilux.service";
const MARKER: &str = "systemd-owner.json";
trait Manager {
    fn run(&mut self, arguments: &[&str], deadline: Instant) -> Result<String>;
}
struct Systemctl;
impl Manager for Systemctl {
    fn run(&mut self, arguments: &[&str], deadline: Instant) -> Result<String> {
        use std::os::unix::process::CommandExt;
        io::remaining(deadline)?;
        let program = if Path::new("/usr/bin/systemctl").is_file() {
            "/usr/bin/systemctl"
        } else {
            "/bin/systemctl"
        };
        let mut child = Command::new(program)
            .arg("--user")
            .args(arguments)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .process_group(0)
            .spawn()?;
        let stdout = child.stdout.take().unwrap();
        let stderr = child.stderr.take().unwrap();
        let out = std::thread::spawn(move || {
            let mut data = Vec::new();
            stdout.take(4097).read_to_end(&mut data).map(|_| data)
        });
        let err = std::thread::spawn(move || {
            let mut data = Vec::new();
            stderr.take(4097).read_to_end(&mut data).map(|_| data)
        });
        let status = loop {
            match child.try_wait()? {
                Some(status) => break status,
                None if Instant::now() < deadline => std::thread::sleep(Duration::from_millis(10)),
                None => {
                    unsafe {
                        libc::kill(-(child.id() as i32), libc::SIGKILL);
                    }
                    let _ = child.wait();
                    return Err(Error::Timeout);
                }
            }
        };
        let bytes = out
            .join()
            .map_err(|_| Error::Unavailable("User service status reader stopped".into()))??;
        let errors = err
            .join()
            .map_err(|_| Error::Unavailable("User service error reader stopped".into()))??;
        if !status.success() || bytes.len() > 4096 || errors.len() > 4096 {
            return Err(Error::Unavailable(format!(
                "User service control failed: {}",
                String::from_utf8_lossy(&errors[..errors.len().min(4096)])
            )));
        }
        Ok(String::from_utf8(bytes)
            .map_err(|_| Error::Protocol("Invalid user service status".into()))?
            .trim()
            .to_owned())
    }
}
#[derive(Serialize, Deserialize)]
struct Owner {
    executable: PathBuf,
    previous_pid: i32,
}
fn same_executable(path: &Path) -> Result<bool> {
    let candidate = fs::metadata(path)?;
    let current = fs::metadata("/proc/self/exe")?;
    Ok((candidate.dev(), candidate.ino()) == (current.dev(), current.ino()))
}
fn inspect_owner(
    proc_root: &Path,
    peer: &ServicePeer,
    manager: &mut impl Manager,
    deadline: Instant,
) -> Result<Option<Owner>> {
    let mut group = String::new();
    if fs::File::open(proc_root.join(peer.pid.to_string()).join("cgroup"))
        .and_then(|f| f.take(8193).read_to_string(&mut group))
        .is_err()
    {
        return Ok(None);
    }
    if group.len() > 8192
        || !group
            .lines()
            .any(|line| line.split('/').any(|part| part == UNIT))
    {
        return Ok(None);
    }
    let pid = manager.run(&["show", "--property=MainPID", "--value", UNIT], deadline)?;
    if pid.parse::<i32>().ok() != Some(peer.pid) {
        return Err(Error::Unavailable("The user service has a different supervisor. Reopen its installed Logilux build to upgrade it.".into()));
    }
    use std::os::unix::ffi::{OsStrExt, OsStringExt};
    let proc_exe = proc_root.join(peer.pid.to_string()).join("exe");
    let running = fs::read_link(&proc_exe)?;
    let bytes = running.as_os_str().as_bytes();
    let executable = PathBuf::from(std::ffi::OsString::from_vec(
        bytes.strip_suffix(b" (deleted)").unwrap_or(bytes).to_vec(),
    ));
    match same_executable(&executable) {
        Ok(true) => {}
        Err(Error::Io(error))
            if error.kind() == std::io::ErrorKind::NotFound
                && io::executable_unlinked(&proc_exe) => {}
        Err(error) => return Err(error),
        Ok(false) => return Err(Error::Unavailable("This service is managed by logilux.service. Open the installed Logilux build to upgrade it; a different executable will not replace its unit.".into())),
    }
    Ok(Some(Owner {
        executable,
        previous_pid: peer.pid,
    }))
}
fn read_owner(state: &Path) -> Result<Option<Owner>> {
    let path = state.join(MARKER);
    let file = match OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW | libc::O_CLOEXEC)
        .open(path)
    {
        Ok(file) => file,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e.into()),
    };
    let m = file.metadata()?;
    if !m.is_file()
        || m.uid() != unsafe { libc::geteuid() }
        || m.mode() & 0o077 != 0
        || m.nlink() != 1
        || m.len() > 4096
    {
        return Err(Error::Unavailable(
            "Invalid private user-service owner record".into(),
        ));
    }
    let owner: Owner = serde_json::from_reader(file.take(4097))?;
    if !owner.executable.is_absolute() {
        return Err(Error::Unavailable(
            "Invalid user-service executable record".into(),
        ));
    }
    Ok(Some(owner))
}
fn remember_with(
    state: &Path,
    proc_root: &Path,
    peer: &ServicePeer,
    manager: &mut impl Manager,
    deadline: Instant,
) -> Result<()> {
    let Some(owner) = inspect_owner(proc_root, peer, manager, deadline)? else {
        return Ok(());
    };
    let _ = read_owner(state)?;
    let temporary = state.join(format!(".systemd-owner-{}", uuid::Uuid::new_v4().simple()));
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .custom_flags(libc::O_NOFOLLOW | libc::O_CLOEXEC)
        .open(&temporary)?;
    let written = (|| -> Result<()> {
        file.write_all(&serde_json::to_vec(&owner)?)?;
        file.sync_all()?;
        fs::rename(&temporary, state.join(MARKER))?;
        Ok(())
    })();
    if written.is_err() {
        let _ = fs::remove_file(temporary);
    }
    written
}
fn start_with(state: &Path, manager: &mut impl Manager, deadline: Instant) -> Result<bool> {
    let Some(owner) = read_owner(state)? else {
        return Ok(false);
    };
    match manager
        .run(&["show", "--property=LoadState", "--value", UNIT], deadline)?
        .as_str()
    {
        "not-found" => {
            fs::remove_file(state.join(MARKER))?;
            return Ok(false);
        }
        "loaded" => {}
        _ => {
            return Err(Error::Unavailable(
                "The owning user service is not loaded; reopen the installed app.".into(),
            ));
        }
    }
    let installed = match same_executable(&owner.executable) {
        Ok(true) => true,
        Err(Error::Io(error)) if error.kind() == std::io::ErrorKind::NotFound => false,
        Err(error) => return Err(error),
        Ok(false) => {
            return Err(Error::Unavailable(
                "Open the installed Logilux build to start its managed user service.".into(),
            ));
        }
    };
    let unit_pid = loop {
        let pid = manager.run(&["show", "--property=MainPID", "--value", UNIT], deadline)?;
        let pid = pid.parse::<i32>().ok();
        if pid != Some(owner.previous_pid) {
            break pid;
        }
        // The instance lock may close just before systemd observes process exit.
        // A Start against the still-active old unit would be a no-op. Conversely,
        // PID reuse/current replacement must never trigger a stop or restart.
        if installed
            && same_executable(&PathBuf::from(format!("/proc/{}/exe", owner.previous_pid)))
                .unwrap_or(false)
        {
            break pid;
        }
        io::pause(deadline)?;
    };
    if !installed {
        if unit_pid == Some(0) && owner.executable.try_exists().is_ok_and(|exists| !exists) {
            // A removed package can leave its loaded unit and daemon behind.
            // Drop ownership only after that unit no longer has a main process.
            fs::remove_file(state.join(MARKER))?;
            return Ok(false);
        }
        return Err(Error::Unavailable(
            "The previous Logilux user service still owns its installation. Reopen Logilux after it stops.".into(),
        ));
    }
    manager.run(&["start", UNIT], deadline)?;
    Ok(true)
}
pub(super) fn remember(state: &Path, peer: &ServicePeer, deadline: Instant) -> Result<()> {
    remember_with(state, Path::new("/proc"), peer, &mut Systemctl, deadline)
}
pub(super) fn start_owned(state: &Path, deadline: Instant) -> Result<bool> {
    start_with(state, &mut Systemctl, deadline)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::{PermissionsExt, symlink};
    #[derive(Default)]
    struct Fake {
        calls: Vec<Vec<String>>,
        pid: i32,
        stopping: usize,
    }
    impl Manager for Fake {
        fn run(&mut self, args: &[&str], _: Instant) -> Result<String> {
            self.calls
                .push(args.iter().map(|s| s.to_string()).collect());
            if args.contains(&"--property=MainPID") {
                if self.stopping > 0 {
                    self.stopping -= 1;
                    Ok("123".into())
                } else {
                    Ok(self.pid.to_string())
                }
            } else if args.contains(&"--property=LoadState") {
                Ok("loaded".into())
            } else {
                Ok(String::new())
            }
        }
    }
    fn fixture() -> (tempfile::TempDir, ServicePeer, Fake) {
        let t = tempfile::Builder::new()
            .permissions(fs::Permissions::from_mode(0o700))
            .tempdir()
            .unwrap();
        fs::create_dir(t.path().join("123")).unwrap();
        fs::write(
            t.path().join("123/cgroup"),
            "0::/user.slice/user-1000.slice/user@1000.service/app.slice/logilux.service\n",
        )
        .unwrap();
        symlink(std::env::current_exe().unwrap(), t.path().join("123/exe")).unwrap();
        (
            t,
            ServicePeer {
                pid: 123,
                uid: unsafe { libc::geteuid() },
                device: 1,
                inode: 2,
            },
            Fake {
                pid: 123,
                ..Default::default()
            },
        )
    }
    #[test]
    fn idle_unit_upgrade_keeps_ownership_and_starts_without_restart_or_enable() {
        let (t, peer, mut manager) = fixture();
        let deadline = Instant::now() + Duration::from_secs(1);
        remember_with(t.path(), t.path(), &peer, &mut manager, deadline).unwrap();
        manager.pid = 0;
        assert!(start_with(t.path(), &mut manager, deadline).unwrap());
        assert_eq!(manager.calls.last().unwrap(), &["start", "logilux.service"]);
        assert!(
            manager
                .calls
                .iter()
                .flatten()
                .all(|arg| arg != "restart" && arg != "enable")
        );
        // Retry after an interrupted handoff keeps the same manager route.
        assert!(start_with(t.path(), &mut manager, deadline).unwrap());
    }
    #[test]
    fn handoff_waits_for_the_old_unit_pid_to_leave_before_idempotent_start() {
        let (t, peer, mut manager) = fixture();
        let deadline = Instant::now() + Duration::from_secs(1);
        remember_with(t.path(), t.path(), &peer, &mut manager, deadline).unwrap();
        manager.calls.clear();
        manager.pid = 0;
        manager.stopping = 2;
        assert!(start_with(t.path(), &mut manager, deadline).unwrap());
        assert_eq!(
            manager.stopping, 0,
            "start raced a unit still exiting after its instance lock was released"
        );
        assert_eq!(manager.calls.last().unwrap(), &["start", "logilux.service"]);
    }
    #[test]
    fn another_installed_executable_cannot_take_over_or_downgrade_the_user_unit() {
        let (t, peer, mut manager) = fixture();
        fs::remove_file(t.path().join("123/exe")).unwrap();
        symlink("/bin/sleep", t.path().join("123/exe")).unwrap();
        assert!(
            remember_with(
                t.path(),
                t.path(),
                &peer,
                &mut manager,
                Instant::now() + Duration::from_secs(1)
            )
            .is_err()
        );
        assert!(!t.path().join(MARKER).exists());
        assert!(
            manager
                .calls
                .iter()
                .all(|args| !args.contains(&"start".to_owned()))
        );
    }

    #[test]
    fn a_removed_install_can_leave_its_inactive_unit_without_starting_it_again() {
        let (t, peer, mut manager) = fixture();
        let deadline = Instant::now() + Duration::from_secs(1);
        let executable = t.path().join("removed-logilux");
        let owner = Owner {
            executable,
            previous_pid: peer.pid,
        };
        let marker = t.path().join(MARKER);
        fs::write(&marker, serde_json::to_vec(&owner).unwrap()).unwrap();
        fs::set_permissions(&marker, fs::Permissions::from_mode(0o600)).unwrap();

        manager.pid = 456;
        assert!(start_with(t.path(), &mut manager, deadline).is_err());
        assert!(marker.exists());

        manager.stopping = 2;
        manager.pid = 0;
        assert!(!start_with(t.path(), &mut manager, deadline).unwrap());
        assert_eq!(manager.stopping, 0);
        assert!(!marker.exists());
        assert!(manager.calls.iter().all(|args| args[0] == "show"));
    }
}
