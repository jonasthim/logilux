//! AppImage entry point for the same unprivileged setup used by the archive.
use crate::error::{Error, Result};
use std::{path::PathBuf, process::Command};

const MODULE: &str = "liblogilux_pipewire_dsp.so";

#[derive(Clone)]
pub struct Installer {
    package: PathBuf,
    script: PathBuf,
    prefix: PathBuf,
    config: PathBuf,
}

impl Installer {
    pub fn from_running_app() -> Option<Self> {
        let exe = std::env::current_exe().ok()?;
        let package = exe.parent()?.parent()?.to_path_buf();
        let script = package.join("libexec/logilux/install-user-audio.sh");
        // The helper is included only in the AppImage's payload.
        if !script.is_file() || unsafe { libc::geteuid() } == 0 {
            return None;
        }
        let home = PathBuf::from(std::env::var_os("HOME")?);
        if !home.is_absolute() {
            return None;
        }
        let config = std::env::var_os("XDG_CONFIG_HOME")
            .map(PathBuf::from)
            .filter(|path| path.is_absolute())
            .unwrap_or_else(|| home.join(".config"));
        Some(Self {
            package,
            script,
            prefix: home.join(".local"),
            config,
        })
    }

    pub fn installed(&self) -> bool {
        let current = self.prefix.join("share/logilux/audio/current");
        std::fs::read_link(
            self.config
                .join("environment.d/70-logilux-portable-audio.conf"),
        )
        .is_ok_and(|link| link == current.join("environment.conf"))
            && current.join("ladspa").join(MODULE).is_file()
    }

    pub fn apply(&self, install: bool) -> Result<()> {
        let mut command = Command::new("/bin/sh");
        command
            .arg(&self.script)
            .arg(if install { "install" } else { "remove" })
            .arg(&self.prefix)
            .env("XDG_CONFIG_HOME", &self.config);
        if install {
            command
                .arg(self.package.join("lib/ladspa").join(MODULE))
                .arg(self.package.join("share/wireplumber"));
        }
        let output = command.output()?;
        if output.status.success() {
            return Ok(());
        }
        let error = String::from_utf8_lossy(&output.stderr);
        Err(Error::Unavailable(if error.trim().is_empty() {
            format!("Direct audio setup ended with {}", output.status)
        } else {
            error.trim().into()
        }))
    }
}
