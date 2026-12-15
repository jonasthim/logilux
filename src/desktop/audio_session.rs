use crate::{
    error::{Error, Result},
    playback::process,
    portable_audio::Installer,
};
use serde::Deserialize;
use std::{
    path::{Path, PathBuf},
    process::Command,
    sync::atomic::AtomicBool,
    time::{Duration, Instant},
};

const UNIT: &str = "wireplumber.service";

pub(super) fn systemctl() -> Option<&'static str> {
    if unsafe { libc::geteuid() } == 0 {
        return None;
    }
    ["/usr/bin/systemctl", "/bin/systemctl"]
        .into_iter()
        .find(|path| Path::new(path).is_file())
}

fn busctl() -> Option<&'static str> {
    ["/usr/bin/busctl", "/bin/busctl"]
        .into_iter()
        .find(|path| Path::new(path).is_file())
}

pub(super) fn portable_restart_available() -> bool {
    busctl().is_some()
}

pub(super) fn restart(program: &str, installer: Option<&Installer>) -> Result<()> {
    let deadline = Instant::now() + Duration::from_secs(12);
    let cancel = AtomicBool::new(false);
    let verify_environment =
        installer.map(|installer| || verify_portable_paths(installer, deadline, &cancel));
    restart_with(verify_environment, |arguments| {
        let mut command = Command::new(program);
        command
            .args(["--user", "--no-pager", "--no-ask-password"])
            .args(arguments);
        process::output(command, deadline, &cancel)
    })
}

fn verify_portable_paths(
    installer: &Installer,
    deadline: Instant,
    cancel: &AtomicBool,
) -> Result<()> {
    if !installer.ready_to_reload() {
        return Err(Error::Unavailable(
            "Audio setup changed. Check Settings and try again.".into(),
        ));
    }
    let busctl = busctl()
        .ok_or_else(|| Error::Unavailable("Cannot check the user audio configuration.".into()))?;
    let mut command = Command::new(busctl);
    command.args([
        "--user",
        "--json=short",
        "get-property",
        "org.freedesktop.systemd1",
        "/org/freedesktop/systemd1",
        "org.freedesktop.systemd1.Manager",
        "Environment",
    ]);
    let environment = process::output(command, deadline, cancel)?;
    if !includes_paths(&environment, &installer.registered_search_paths()) {
        return Err(Error::Unavailable(
            "The user service manager did not load the AppImage audio paths. Sign out and back in to enable them.".into(),
        ));
    }
    Ok(())
}

fn includes_paths(output: &[u8], expected: &[(&str, PathBuf)]) -> bool {
    #[derive(Deserialize)]
    struct Environment {
        data: Vec<String>,
    }
    serde_json::from_slice::<Environment>(output).is_ok_and(|environment| {
        expected.iter().all(|(name, path)| {
            environment.data.iter().any(|entry| {
                entry.split_once('=').is_some_and(|(key, value)| {
                    key == *name && std::env::split_paths(value).any(|entry| entry == *path)
                })
            })
        })
    })
}

fn restart_with(
    verify_environment: Option<impl FnOnce() -> Result<()>>,
    mut call: impl FnMut(&[&str]) -> Result<Vec<u8>>,
) -> Result<()> {
    let status = ["show", "--property=ActiveState", "--property=MainPID", UNIT];
    let before = active_pid(&call(&status)?)
        .ok_or_else(|| Error::Unavailable("WirePlumber is not running as a user service".into()))?;
    let before = if let Some(verify_environment) = verify_environment {
        call(&["daemon-reload"])?;
        verify_environment()?;
        active_pid(&call(&status)?).ok_or_else(|| {
            Error::Unavailable("WirePlumber stopped while reloading the user configuration".into())
        })?
    } else {
        before
    };
    call(&["try-restart", UNIT])?;
    if active_pid(&call(&status)?).is_some_and(|after| after != before) {
        Ok(())
    } else {
        Err(Error::Unavailable(
            "WirePlumber did not report a new running process".into(),
        ))
    }
}

fn active_pid(output: &[u8]) -> Option<u32> {
    let status = std::str::from_utf8(output).ok()?;
    if !status.lines().any(|line| line == "ActiveState=active") {
        return None;
    }
    status
        .lines()
        .find_map(|line| line.strip_prefix("MainPID="))?
        .parse::<u32>()
        .ok()
        .filter(|&pid| pid != 0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::VecDeque;

    const ACTIVE: &str = "ActiveState=active\nMainPID=41\n";
    const REPLACED: &str = "MainPID=42\nActiveState=active\n";

    fn run(reload_environment: bool, replies: &[&str]) -> (Result<()>, Vec<Vec<String>>) {
        let mut replies = VecDeque::from(replies.to_vec());
        let mut calls = Vec::new();
        let result = restart_with(reload_environment.then_some(|| Ok(())), |args| {
            calls.push(args.iter().map(|arg| arg.to_string()).collect());
            Ok(replies.pop_front().unwrap().as_bytes().to_vec())
        });
        assert!(replies.is_empty());
        (result, calls)
    }

    #[test]
    fn checks_the_running_user_unit_before_and_after_the_restart() {
        let (result, calls) = run(false, &[ACTIVE, "", REPLACED]);
        assert!(result.is_ok());
        let status = ["show", "--property=ActiveState", "--property=MainPID", UNIT];
        assert_eq!(calls[0], status);
        assert_eq!(calls[1], ["try-restart", UNIT]);
        assert_eq!(calls[2], status);
    }

    #[test]
    fn skips_inactive_units_and_rejects_unverified_restarts() {
        for status in [
            "ActiveState=inactive\nMainPID=0\n",
            "ActiveState=deactivating\nMainPID=41\n",
            "ActiveState=active\nMainPID=0\n",
            "",
        ] {
            let (result, calls) = run(false, &[status]);
            assert!(result.is_err());
            assert_eq!(calls.len(), 1);
        }
        for after in [ACTIVE, "MainPID=42\nActiveState=failed\n"] {
            assert!(run(false, &[ACTIVE, "", after]).0.is_err());
        }
    }

    #[test]
    fn portable_setup_reloads_the_environment_before_restarting_wireplumber() {
        let (result, calls) = run(true, &[ACTIVE, "", ACTIVE, "", REPLACED]);
        assert!(result.is_ok());
        assert_eq!(calls[1], ["daemon-reload"]);
        assert_eq!(calls[0], calls[2]);
        assert_eq!(calls[3], ["try-restart", UNIT]);
        assert_eq!(calls[0], calls[4]);

        let (result, calls) = run(true, &[ACTIVE, "", "ActiveState=inactive\nMainPID=0\n"]);
        assert!(result.is_err());
        assert_eq!(calls.len(), 3);
    }

    #[test]
    fn refuses_to_restart_when_the_user_manager_did_not_load_the_audio_paths() {
        let mut calls = Vec::new();
        let result = restart_with(
            Some(|| Err(Error::Unavailable("Missing AppImage audio paths".into()))),
            |args| {
                calls.push(args.join(" "));
                Ok(ACTIVE.as_bytes().to_vec())
            },
        );
        assert!(result.is_err());
        assert_eq!(calls.len(), 2);
        assert_eq!(calls[1], "daemon-reload");

        let expected = [
            ("XDG_DATA_DIRS", "/tmp/my setup/share".into()),
            ("LADSPA_PATH", "/tmp/my setup/ladspa".into()),
        ];
        assert!(includes_paths(
            br#"{"type":"as","data":["XDG_DATA_DIRS=/usr/share:/tmp/my setup/share","LADSPA_PATH=/tmp/my setup/ladspa:/usr/lib/ladspa"]}"#,
            &expected
        ));
        assert!(!includes_paths(
            br#"{"type":"as","data":["XDG_DATA_DIRS=/usr/share:/tmp/my setup/share","LADSPA_PATH=/tmp/my setup/ladspa.old"]}"#,
            &expected
        ));
    }
}
