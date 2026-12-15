//! AppImage entry point for the same unprivileged setup used by the archive.
use crate::error::{Error, Result};
use serde::Serialize;
use std::{
    fs::{self, OpenOptions},
    io::{self, Read},
    os::unix::fs::OpenOptionsExt,
    path::{Path, PathBuf},
    process::Command,
};

const MODULE: &str = "liblogilux_pipewire_dsp.so";
const POLICY: &str = "scripts/logilux/eq-leases.lua";
const FRAGMENT: &str = "wireplumber.conf.d/51-logilux-eq.conf";

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum SetupStatus {
    #[default]
    NotInstalled,
    Current,
    NeedsUpdate,
}

impl SetupStatus {
    pub fn installed(self) -> bool {
        self != Self::NotInstalled
    }
}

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

    pub fn status(&self) -> SetupStatus {
        let current = self.prefix.join("share/logilux/audio/current");
        let environment = current.join("environment.conf");
        let registered = fs::read_link(
            self.config
                .join("environment.d/70-logilux-portable-audio.conf"),
        )
        .is_ok_and(|link| link == environment);
        if !registered {
            return SetupStatus::NotInstalled;
        }
        let bundled = self.package.join("share/wireplumber");
        let staged = current.join("share/wireplumber");
        if environment.is_file()
            && same_contents(
                &self.package.join("lib/ladspa").join(MODULE),
                &current.join("ladspa").join(MODULE),
            )
            && same_contents(&bundled.join(FRAGMENT), &staged.join(FRAGMENT))
            && same_contents(&bundled.join(POLICY), &staged.join(POLICY))
        {
            SetupStatus::Current
        } else {
            SetupStatus::NeedsUpdate
        }
    }

    pub fn different_native_policy(&self) -> bool {
        let bundled = self.package.join("share/wireplumber").join(POLICY);
        ["/usr/local/share/wireplumber", "/usr/share/wireplumber"]
            .iter()
            .map(|dir| Path::new(dir).join(POLICY))
            .find(|path| path.is_file())
            .is_some_and(|path| !same_contents(&bundled, &path))
    }

    #[cfg(feature = "desktop")]
    pub(crate) fn ready_to_reload(&self) -> bool {
        self.status() == SetupStatus::Current && !self.different_native_policy()
    }

    #[cfg(feature = "desktop")]
    pub(crate) fn registered_search_paths(&self) -> [(&'static str, PathBuf); 2] {
        let current = self.prefix.join("share/logilux/audio/current");
        [
            ("XDG_DATA_DIRS", current.join("share")),
            ("LADSPA_PATH", current.join("ladspa")),
        ]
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

fn same_contents(expected: &Path, observed: &Path) -> bool {
    (|| -> io::Result<bool> {
        let observed = OpenOptions::new()
            .read(true)
            .custom_flags(libc::O_NONBLOCK)
            .open(observed)?;
        let metadata = observed.metadata()?;
        if !metadata.is_file() || metadata.len() != expected.metadata()?.len() {
            return Ok(false);
        }
        let expected = fs::read(expected)?;
        let mut bytes = Vec::with_capacity(expected.len());
        observed
            .take(expected.len() as u64 + 1)
            .read_to_end(&mut bytes)?;
        Ok(bytes == expected)
    })()
    .unwrap_or(false)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::symlink;

    #[test]
    fn registered_setup_only_reports_current_when_all_bundled_audio_files_match() {
        let home = tempfile::tempdir().unwrap();
        let package = home.path().join("package");
        let installer = Installer {
            script: package.join("libexec/logilux/install-user-audio.sh"),
            package,
            prefix: home.path().join(".local"),
            config: home.path().join(".config"),
        };
        let current = installer.prefix.join("share/logilux/audio/current");
        let environment = current.join("environment.conf");
        let registration = installer
            .config
            .join("environment.d/70-logilux-portable-audio.conf");
        fs::create_dir_all(&current).unwrap();
        fs::create_dir_all(registration.parent().unwrap()).unwrap();
        fs::write(&environment, "fixture").unwrap();

        let files = [
            (format!("lib/ladspa/{MODULE}"), format!("ladspa/{MODULE}")),
            (
                format!("share/wireplumber/{FRAGMENT}"),
                format!("share/wireplumber/{FRAGMENT}"),
            ),
            (
                format!("share/wireplumber/{POLICY}"),
                format!("share/wireplumber/{POLICY}"),
            ),
        ];
        for (bundled, staged) in &files {
            for path in [installer.package.join(bundled), current.join(staged)] {
                fs::create_dir_all(path.parent().unwrap()).unwrap();
                fs::write(path, "bundled").unwrap();
            }
        }

        assert_eq!(installer.status(), SetupStatus::NotInstalled);
        symlink(&environment, &registration).unwrap();
        assert_eq!(installer.status(), SetupStatus::Current);
        for (_, staged) in files {
            let path = current.join(staged);
            fs::write(&path, "changed").unwrap();
            assert_eq!(installer.status(), SetupStatus::NeedsUpdate);
            fs::remove_file(&path).unwrap();
            assert_eq!(installer.status(), SetupStatus::NeedsUpdate);
            fs::write(path, "bundled").unwrap();
            assert_eq!(installer.status(), SetupStatus::Current);
        }
        fs::remove_file(&environment).unwrap();
        assert_eq!(installer.status(), SetupStatus::NeedsUpdate);
        fs::remove_file(&registration).unwrap();
        fs::write(registration, "unrelated user configuration").unwrap();
        assert_eq!(installer.status(), SetupStatus::NotInstalled);
    }
}
