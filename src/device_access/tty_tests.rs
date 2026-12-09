use super::*;
use std::{
    fs::File,
    io::Write,
    os::{
        fd::{AsRawFd, FromRawFd},
        unix::process::CommandExt,
    },
    process::{Command, Stdio},
    time::{Duration, Instant},
};
#[test]
fn terminal_authentication_keeps_the_foreground_process_group() {
    const CHILD: &str = "LOGILUX_AUTHENTICATION_PTY_TEST";
    if std::env::var_os(CHILD).is_some() {
        let mut command = Command::new("/bin/sh");
        command.args(["-c", "read -r word; test \"$word\" = authenticate || exit 7; printf '%s\\n' '{\"status\":{\"policy_installed\":true,\"module_load_configured\":true,\"blocked\":false,\"message\":\"Fixture\"},\"activation_deferred\":[]}'"])
            .stdin(Stdio::inherit()).stdout(Stdio::piped()).stderr(Stdio::piped());
        assert!(authenticated_setup(command).unwrap().status.installed());
        return;
    }
    let (mut master, mut slave) = (-1, -1);
    assert_eq!(
        unsafe {
            libc::openpty(
                &mut master,
                &mut slave,
                std::ptr::null_mut(),
                std::ptr::null(),
                std::ptr::null(),
            )
        },
        0
    );
    let mut master = unsafe { File::from_raw_fd(master) };
    let slave = unsafe { File::from_raw_fd(slave) };
    for fd in [master.as_raw_fd(), slave.as_raw_fd()] {
        assert_eq!(
            unsafe { libc::fcntl(fd, libc::F_SETFD, libc::FD_CLOEXEC) },
            0
        );
    }
    let mut command = Command::new(std::env::current_exe().unwrap());
    command
        .args([
            "--exact",
            "device_access::tty_tests::terminal_authentication_keeps_the_foreground_process_group",
            "--nocapture",
        ])
        .env(CHILD, "1")
        .stdin(slave.try_clone().unwrap())
        .stdout(slave.try_clone().unwrap())
        .stderr(slave.try_clone().unwrap());
    unsafe {
        command.pre_exec(|| {
            if libc::setsid() < 0
                || libc::ioctl(0, libc::TIOCSCTTY, 0) < 0
                || libc::tcsetpgrp(0, libc::getpid()) < 0
            {
                return Err(io::Error::last_os_error());
            }
            Ok(())
        });
    }
    let mut child = command.spawn().unwrap();
    drop(slave);
    master.write_all(b"authenticate\n").unwrap();
    let end = Instant::now() + Duration::from_secs(2);
    let status = loop {
        if let Some(status) = child.try_wait().unwrap() {
            break Some(status);
        }
        if Instant::now() >= end {
            break None;
        }
        std::thread::sleep(Duration::from_millis(10));
    };
    if status.is_none() {
        // Only this test session's direct authenticator children are signalled.
        if let Ok(tasks) = fs::read_dir(format!("/proc/{}/task", child.id())) {
            for task in tasks.flatten() {
                if let Ok(children) = fs::read_to_string(task.path().join("children")) {
                    for pid in children
                        .split_whitespace()
                        .filter_map(|s| s.parse::<i32>().ok())
                    {
                        unsafe {
                            libc::kill(pid, libc::SIGKILL);
                            libc::kill(-pid, libc::SIGKILL);
                        }
                    }
                }
            }
        }
        let _ = child.kill();
        let _ = child.wait();
    }
    assert!(
        status.is_some_and(|s| s.success()),
        "authentication could not read from its private foreground terminal"
    );
}
