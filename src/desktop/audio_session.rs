use crate::{
    error::{Error, Result},
    playback::process,
};
use std::{
    path::Path,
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

pub(super) fn restart(program: &str) -> Result<()> {
    let deadline = Instant::now() + Duration::from_secs(12);
    let cancel = AtomicBool::new(false);
    restart_with(|arguments| {
        let mut command = Command::new(program);
        command
            .args(["--user", "--no-pager", "--no-ask-password"])
            .args(arguments);
        process::output(command, deadline, &cancel)
    })
}

fn restart_with(mut call: impl FnMut(&[&str]) -> Result<Vec<u8>>) -> Result<()> {
    let status = ["show", "--property=ActiveState", "--property=MainPID", UNIT];
    let before = active_pid(&call(&status)?)
        .ok_or_else(|| Error::Unavailable("WirePlumber is not running as a user service".into()))?;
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

    fn run(replies: &[&str]) -> (Result<()>, Vec<Vec<String>>) {
        let mut replies = VecDeque::from(replies.to_vec());
        let mut calls = Vec::new();
        let result = restart_with(|args| {
            calls.push(args.iter().map(|arg| arg.to_string()).collect());
            Ok(replies.pop_front().unwrap().as_bytes().to_vec())
        });
        assert!(replies.is_empty());
        (result, calls)
    }

    #[test]
    fn checks_the_running_user_unit_before_and_after_the_restart() {
        let (result, calls) = run(&[ACTIVE, "", REPLACED]);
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
            let (result, calls) = run(&[status]);
            assert!(result.is_err());
            assert_eq!(calls.len(), 1);
        }
        for after in [ACTIVE, "MainPID=42\nActiveState=failed\n"] {
            assert!(run(&[ACTIVE, "", after]).0.is_err());
        }
    }
}
