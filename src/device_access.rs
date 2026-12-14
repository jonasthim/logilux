//! Installer-owned active-session access. No privileged service RPC.
mod system;
use crate::error::{Error, Result};
use serde::{Deserialize, Serialize};
use std::{
    fs,
    io::{self, Read},
    os::unix::fs::{MetadataExt, OpenOptionsExt},
    path::Path,
};
const RULES: &str = include_str!("../packaging/60-logilux.rules");
const MODULES: &str = include_str!("../packaging/logilux.conf");
const PREVIOUS_RULES: &str = include_str!("../packaging/device-access-v1.rules");
const V2_RULES: &str = include_str!("../packaging/device-access-v2.rules");
const LOCAL_RULES: &str = "etc/udev/rules.d/60-logilux.rules";
const LOCAL_MODULES: &str = "etc/modules-load.d/logilux.conf";
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Status {
    pub policy_installed: bool,
    pub module_load_configured: bool,
    pub blocked: bool,
    pub message: String,
}
impl Status {
    pub fn installed(&self) -> bool {
        self.policy_installed && self.module_load_configured && !self.blocked
    }
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct SetupReport {
    pub status: Status,
    pub activation_deferred: Vec<String>,
}
fn content(root: &Path, relative: &str, uid: u32) -> io::Result<Option<String>> {
    let path = root.join(relative);
    let file = match fs::OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK | libc::O_CLOEXEC)
        .open(&path)
    {
        Ok(file) => file,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(e) => {
            return Err(io::Error::new(
                e.kind(),
                format!(
                    "Cannot inspect /{relative}: {e}. Review any administrator mask or override before setup."
                ),
            ));
        }
    };
    let metadata = file.metadata()?;
    if !metadata.is_file()
        || metadata.uid() != uid
        || metadata.mode() & 0o022 != 0
        || metadata.len() > 65536
    {
        return Err(io::Error::other(format!(
            "Untrusted device policy: {}",
            path.display()
        )));
    }
    let mut value = String::new();
    file.take(65537).read_to_string(&mut value)?;
    if value.len() > 65536 {
        return Err(io::Error::other("Device policy exceeds size limit"));
    }
    Ok(Some(value))
}
fn effective(root: &Path, directory: &str, name: &str, uid: u32) -> io::Result<Option<String>> {
    for prefix in ["etc", "run", "usr/local/lib", "usr/lib"] {
        if let Some(value) = content(root, &format!("{prefix}/{directory}/{name}"), uid)? {
            return Ok(Some(value));
        }
    }
    Ok(None)
}
fn check(root: &Path, uid: u32) -> Result<Status> {
    // One basename per policy, matching udev/modules-load precedence exactly.
    // Only exact known installer revisions may be updated; custom regular files
    // and masks remain administrator decisions, regardless of their location.
    let rules = effective(root, "udev/rules.d", "60-logilux.rules", uid)?;
    if rules
        .as_deref()
        .is_some_and(|value| value != RULES && value != PREVIOUS_RULES && value != V2_RULES)
    {
        return Err(Error::Unavailable("Administrator override for 60-logilux.rules; review the effective /etc, /run or /usr/local/lib policy before setup.".into()));
    }
    let modules = effective(root, "modules-load.d", "logilux.conf", uid)?;
    if modules.as_deref().is_some_and(|value| value != MODULES) {
        return Err(Error::Unavailable("Administrator override for modules-load.d/logilux.conf; review the effective policy before setup.".into()));
    }
    let policy_installed = rules.as_deref() == Some(RULES);
    let module_load_configured = modules.as_deref() == Some(MODULES);
    Ok(Status {
        policy_installed,
        module_load_configured,
        blocked: false,
        message: if policy_installed && module_load_configured {
            "Logilux device policy installed. Access follows the active desktop session.".into()
        } else {
            "Set up access for device controls and macro playback. Administrator authentication is required once.".into()
        },
    })
}
fn status_at(root: &Path, uid: u32) -> Status {
    check(root, uid).unwrap_or_else(|e| Status {
        blocked: true,
        message: e.to_string(),
        ..Default::default()
    })
}
pub fn status() -> Status {
    status_at(Path::new("/"), 0)
}
fn install_files(root: &Path, uid: u32) -> Result<()> {
    let status = check(root, uid)?;
    if !status.policy_installed {
        system::write_fixed(root, LOCAL_RULES, RULES.as_bytes(), uid)?;
    }
    if !status.module_load_configured {
        system::write_fixed(root, LOCAL_MODULES, MODULES.as_bytes(), uid)?;
    }
    Ok(())
}
fn require_root() -> Result<()> {
    if unsafe { libc::geteuid() } != 0 || unsafe { libc::getuid() } != 0 {
        return Err(Error::Unavailable("Device policy installation requires administrator authentication. Use device-access setup or the GUI setup action.".into()));
    }
    Ok(())
}
pub fn install_system() -> Result<SetupReport> {
    require_root()?;
    install_files(Path::new("/"), 0)?;
    activate_system()
}
pub fn activate_system() -> Result<SetupReport> {
    require_root()?;
    activate_at(Path::new("/"), 0, system::activate)
}
fn activate_at(
    root: &Path,
    uid: u32,
    activate: impl FnOnce() -> Vec<String>,
) -> Result<SetupReport> {
    let mut status = check(root, uid)?;
    if !status.installed()
        && content(root, "usr/lib/udev/rules.d/60-logilux.rules", uid)?.as_deref() == Some(RULES)
        && content(root, "usr/lib/modules-load.d/logilux.conf", uid)?.as_deref() == Some(MODULES)
    {
        // A native upgrade also advances an exact known portable revision at
        // /etc; an administrative override was already rejected by check().
        install_files(root, uid)?;
        status = check(root, uid)?;
    }
    if !status.installed() {
        return Err(Error::Unavailable(
            "Device policy is missing or outdated; run device setup before activation.".into(),
        ));
    }
    Ok(SetupReport {
        status,
        activation_deferred: activate(),
    })
}

/// Explicit installer/GUI action. This never elevates the GUI or service.
pub fn setup() -> Result<SetupReport> {
    use std::{
        io::IsTerminal,
        process::{Command, Stdio},
    };
    if unsafe { libc::geteuid() } == 0 {
        return install_system();
    }
    let status = status();
    if status.blocked {
        return Err(Error::Unavailable(status.message));
    }
    // Explicit setup also repairs deferred activation of an existing policy.
    let source = crate::client::upgrade::current_administrator_command()?;
    let mut command = if Path::new("/usr/bin/pkexec").is_file() {
        Command::new("/usr/bin/pkexec")
    } else if std::io::stdin().is_terminal() && Path::new("/usr/bin/sudo").is_file() {
        let mut command = Command::new("/usr/bin/sudo");
        command.arg("--");
        command
    } else {
        return Err(Error::Unavailable("Administrator authentication is unavailable. Install your distribution's polkit package and desktop authentication agent, then retry device setup.".into()));
    };
    command
        .arg(source.get_program())
        .args(source.get_args())
        .args(["device-access", "install-system"])
        .env_remove("APPDIR")
        .stdin(Stdio::inherit())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    authenticated_setup(command)
}
fn authenticated_setup(mut command: std::process::Command) -> Result<SetupReport> {
    use std::time::{Duration, Instant};
    // Keep an interactive authenticator in its caller's foreground terminal
    // group. Only the owned child PID is cancelled; the root helper is bounded.
    let mut child = command.spawn()?;
    let stdout = child.stdout.take().expect("piped setup output");
    let stderr = child.stderr.take().expect("piped setup errors");
    let output = std::thread::spawn(move || {
        let mut bytes = Vec::new();
        stdout.take(32769).read_to_end(&mut bytes).map(|_| bytes)
    });
    let errors = std::thread::spawn(move || {
        let mut bytes = Vec::new();
        stderr.take(8193).read_to_end(&mut bytes).map(|_| bytes)
    });
    let deadline = Instant::now() + Duration::from_secs(120);
    let result = loop {
        match child.try_wait() {
            Ok(Some(status)) => break Ok(status),
            Ok(None) if Instant::now() < deadline => std::thread::sleep(Duration::from_millis(20)),
            error => {
                // The authentication wrapper is owned; the root helper itself has a
                // ten-second activation bound even if cancellation cannot signal it.
                let _ = child.kill();
                std::thread::spawn(move || {
                    let _ = child.wait();
                });
                break Err(match error {
                    Err(e) => Error::Io(e),
                    _ => Error::Timeout,
                });
            }
        }
    };
    let status = result?;
    let output = output
        .join()
        .map_err(|_| Error::Unavailable("Setup output reader stopped".into()))??;
    let errors = errors
        .join()
        .map_err(|_| Error::Unavailable("Setup error reader stopped".into()))??;
    if !status.success() {
        let detail = String::from_utf8_lossy(&errors[..errors.len().min(8192)]);
        return Err(Error::Unavailable(format!(
            "Device setup was cancelled or failed. You can retry without restarting Logilux. {detail}"
        )));
    }
    if output.len() > 32768 || errors.len() > 8192 {
        return Err(Error::Unavailable(
            "Device setup returned too much output".into(),
        ));
    }
    let report: SetupReport = serde_json::from_slice(&output)?;
    if !report.status.installed() {
        return Err(Error::Unavailable(report.status.message));
    }
    Ok(report)
}

#[cfg(test)]
mod tests;

#[cfg(test)]
mod tty_tests;
