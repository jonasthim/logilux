//! Fixed-path writes use directory descriptors; no shell or user-provided paths.
use crate::error::Result;
use std::{
    ffi::CString,
    fs::File,
    io::{self, Read},
    os::{
        fd::{AsRawFd, FromRawFd},
        unix::fs::MetadataExt,
    },
    path::Path,
    process::{Command, Stdio},
    time::{Duration, Instant},
};
fn trusted(file: &File, uid: u32, directory: bool) -> io::Result<()> {
    let m = file.metadata()?;
    if m.uid() != uid
        || m.mode() & 0o022 != 0
        || if directory {
            !m.is_dir()
        } else {
            !m.is_file() || m.nlink() != 1
        }
    {
        return Err(io::Error::other(
            "Device setup requires root-owned, non-writable directories and regular policy files",
        ));
    }
    Ok(())
}
fn open_directory(parent: Option<&File>, name: &std::ffi::CStr) -> io::Result<File> {
    let fd = unsafe {
        libc::openat(
            parent.map_or(libc::AT_FDCWD, AsRawFd::as_raw_fd),
            name.as_ptr(),
            libc::O_RDONLY | libc::O_DIRECTORY | libc::O_NOFOLLOW | libc::O_CLOEXEC,
        )
    };
    if fd < 0 {
        Err(io::Error::last_os_error())
    } else {
        Ok(unsafe { File::from_raw_fd(fd) })
    }
}
pub(super) fn write_fixed(root: &Path, relative: &str, bytes: &[u8], uid: u32) -> Result<()> {
    write_policy_file(root, relative, bytes, 0o644, uid)
}

pub(super) fn write_policy_file(
    root: &Path,
    relative: &str,
    mut source: impl Read,
    mode: libc::mode_t,
    uid: u32,
) -> Result<()> {
    use std::os::unix::ffi::OsStrExt;
    let mut directory = open_directory(
        None,
        &CString::new(root.as_os_str().as_bytes()).map_err(io::Error::other)?,
    )?;
    trusted(&directory, uid, true)?;
    let path = Path::new(relative);
    for component in path.parent().expect("fixed file parent").components() {
        let std::path::Component::Normal(name) = component else {
            return Err(io::Error::other("Invalid fixed policy path").into());
        };
        let name = CString::new(name.as_bytes()).map_err(io::Error::other)?;
        let result = unsafe { libc::mkdirat(directory.as_raw_fd(), name.as_ptr(), 0o755) };
        if result != 0 && io::Error::last_os_error().kind() != io::ErrorKind::AlreadyExists {
            return Err(io::Error::last_os_error().into());
        }
        directory = open_directory(Some(&directory), &name)?;
        trusted(&directory, uid, true)?;
        // Only directories just created by this installer get a public traversal
        // mode. Preserve every existing administrator-chosen directory mode.
        if result == 0 && unsafe { libc::fchmod(directory.as_raw_fd(), 0o755) } != 0 {
            return Err(io::Error::last_os_error().into());
        }
    }
    let name = CString::new(path.file_name().unwrap().as_bytes()).map_err(io::Error::other)?;
    let fd = unsafe {
        libc::openat(
            directory.as_raw_fd(),
            name.as_ptr(),
            libc::O_RDONLY | libc::O_NONBLOCK | libc::O_NOFOLLOW | libc::O_CLOEXEC,
        )
    };
    if fd >= 0 {
        trusted(&unsafe { File::from_raw_fd(fd) }, uid, false)?;
    } else if io::Error::last_os_error().kind() != io::ErrorKind::NotFound {
        return Err(io::Error::last_os_error().into());
    }
    let temporary = CString::new(format!(".logilux-{}", uuid::Uuid::new_v4().simple())).unwrap();
    let fd = unsafe {
        libc::openat(
            directory.as_raw_fd(),
            temporary.as_ptr(),
            libc::O_WRONLY | libc::O_CREAT | libc::O_EXCL | libc::O_NOFOLLOW | libc::O_CLOEXEC,
            0o600,
        )
    };
    if fd < 0 {
        return Err(io::Error::last_os_error().into());
    }
    let mut file = unsafe { File::from_raw_fd(fd) };
    let result = (|| -> io::Result<()> {
        io::copy(&mut source, &mut file)?;
        if unsafe { libc::fchmod(file.as_raw_fd(), mode) } != 0 {
            return Err(io::Error::last_os_error());
        }
        file.sync_all()?;
        if unsafe {
            libc::renameat(
                directory.as_raw_fd(),
                temporary.as_ptr(),
                directory.as_raw_fd(),
                name.as_ptr(),
            )
        } != 0
        {
            return Err(io::Error::last_os_error());
        }
        directory.sync_all()
    })();
    if result.is_err() {
        unsafe {
            libc::unlinkat(directory.as_raw_fd(), temporary.as_ptr(), 0);
        }
    }
    Ok(result?)
}
fn tool(paths: &[&str], args: &[&str], deadline: Instant) -> bool {
    use std::os::unix::process::CommandExt;
    let Some(path) = paths.iter().find(|path| Path::new(path).is_file()) else {
        return false;
    };
    if Instant::now() >= deadline {
        return false;
    }
    let Ok(mut child) = Command::new(path)
        .args(args)
        .env_clear()
        .env("PATH", "/usr/sbin:/usr/bin:/sbin:/bin")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .process_group(0)
        .spawn()
    else {
        return false;
    };
    loop {
        match child.try_wait() {
            Ok(Some(status)) => return status.success(),
            Ok(None) if Instant::now() < deadline => std::thread::sleep(Duration::from_millis(10)),
            _ => {
                unsafe {
                    libc::kill(-(child.id() as i32), libc::SIGKILL);
                }
                let _ = child.wait();
                return false;
            }
        }
    }
}
pub(super) fn activate(portable: bool) -> Vec<String> {
    let live_root = std::fs::metadata("/")
        .ok()
        .zip(std::fs::metadata("/proc/1/root").ok())
        .is_some_and(|(own, init)| own.dev() == init.dev() && own.ino() == init.ino());
    let mut notes = activate_claim_units(live_root, portable, tool);
    notes.extend(activate_for_root(live_root, tool));
    notes
}

fn activate_claim_units(
    live_root: bool,
    portable: bool,
    mut run: impl FnMut(&[&str], &[&str], Instant) -> bool,
) -> Vec<String> {
    let mut notes = Vec::new();
    let systemctl = ["/usr/bin/systemctl", "/bin/systemctl"];
    let deadline = Instant::now() + Duration::from_secs(8);
    if portable
        && !run(
            &systemctl,
            &["--root=/", "enable", "logilux-hidpp.socket"],
            deadline,
        )
    {
        notes.push("Could not enable the HID++ ownership socket for the next desktop boot.".into());
    }
    if live_root {
        let steps: [(&[&str], &str); 3] = [
            (&["daemon-reload"], "reload systemd unit configuration"),
            (
                &["start", "logilux-hidpp.socket"],
                "start the HID++ ownership socket",
            ),
            (
                &["try-restart", "logilux-hidpp.service"],
                "restart the running HID++ ownership service",
            ),
        ];
        for (command, action) in steps {
            if !run(&systemctl, command, deadline) {
                notes.push(format!(
                    "Could not {action}. Use Repair device access in Logilux Settings to retry."
                ));
                break;
            }
        }
    }
    notes
}
fn activate_for_root(
    live_root: bool,
    mut run: impl FnMut(&[&str], &[&str], Instant) -> bool,
) -> Vec<String> {
    if !live_root {
        return vec!["Activation deferred in an offline or chroot environment; policy applies on the next desktop boot.".into()];
    }
    let deadline = Instant::now() + Duration::from_secs(10);
    let mut notes = Vec::new();
    let udev = ["/usr/bin/udevadm", "/bin/udevadm", "/sbin/udevadm"];
    // Offline/chroot package operations must never load the host's modules.
    if !run(&udev, &["control", "--reload-rules"], deadline) {
        notes.push(
            "udev is unavailable; device policy is installed for the next desktop boot.".into(),
        );
        return notes;
    }
    if !run(
        &["/usr/sbin/modprobe", "/usr/bin/modprobe", "/sbin/modprobe"],
        &["uinput"],
        deadline,
    ) {
        notes.push("uinput could not be loaded now; macro playback may require a reboot or kernel module support.".into());
    }
    for subsystem in ["hidraw", "video4linux", "misc"] {
        let args = ["trigger", "--action=change", "--subsystem-match", subsystem];
        if !run(&udev, &args, deadline) {
            notes.push(format!(
                "Could not refresh {subsystem} access; reconnect gear or sign in again."
            ));
        }
    }
    if !run(&udev, &["settle", "--timeout=2"], deadline) {
        notes.push(
            "Device events are still settling; reconnect gear if controls remain unavailable."
                .into(),
        );
    }
    notes
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn claim_activation_reports_the_failed_step_and_stops_before_later_steps() {
        for (index, (failure, message)) in [
            ("daemon-reload", "reload systemd unit configuration"),
            ("start", "start the HID++ ownership socket"),
            ("try-restart", "restart the running HID++ ownership service"),
        ]
        .into_iter()
        .enumerate()
        {
            let mut observed = Vec::new();
            let notes = activate_claim_units(true, false, |_paths, args, _deadline| {
                observed.push(args[0].to_owned());
                args[0] != failure
            });
            assert_eq!(
                observed,
                ["daemon-reload", "start", "try-restart"][..=index]
            );
            assert_eq!(notes.len(), 1);
            assert!(notes[0].contains(message), "{notes:?}");
        }
    }

    #[test]
    fn offline_activation_does_not_attempt_to_load_host_kernel_modules() {
        let mut calls = Vec::new();
        let notes = activate_for_root(true, |_paths, args, _deadline| {
            calls.push(args.iter().map(|arg| arg.to_string()).collect::<Vec<_>>());
            false
        });
        assert_eq!(calls, vec![vec!["control", "--reload-rules"]]);
        assert!(
            notes
                .iter()
                .any(|message| message.contains("next desktop boot"))
        );
    }
}

#[cfg(test)]
mod chroot_tests {
    use super::*;
    #[test]
    fn chroot_activation_does_not_touch_even_a_reachable_udev_or_kernel() {
        let mut called = false;
        let notes = activate_for_root(false, |_paths, _args, _deadline| {
            called = true;
            true
        });
        assert!(!called);
        assert!(
            notes
                .iter()
                .any(|message| message.contains("offline or chroot"))
        );
    }
}
