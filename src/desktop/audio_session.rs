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

const WIREPLUMBER: &str = "wireplumber.service";
const PIPEWIRE: &str = "pipewire.service";
const PIPEWIRE_PULSE: &str = "pipewire-pulse.service";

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

#[derive(Debug, PartialEq, Eq)]
pub(super) enum DevicesAfterRestart {
    Returned,
    WaitingForPrevious,
    DefaultsChanged,
    PreviousUnknown,
}

pub(super) fn restart(program: &str, installer: Option<&Installer>) -> Result<DevicesAfterRestart> {
    let probe_before = Instant::now() + Duration::from_millis(800);
    let before =
        PreviousDevices::read(|arguments| crate::audio::pactl_until(arguments, probe_before));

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
    })?;
    let Some(before) = before else {
        return Ok(DevicesAfterRestart::PreviousUnknown);
    };
    let deadline = Instant::now() + Duration::from_secs(8);
    Ok(wait_for_devices(
        &before,
        |arguments| {
            crate::audio::pactl_until(
                arguments,
                deadline.min(Instant::now() + Duration::from_millis(800)),
            )
        },
        || {
            let time_left = deadline.saturating_duration_since(Instant::now());
            if time_left.is_zero() {
                return false;
            }
            std::thread::sleep(time_left.min(Duration::from_millis(250)));
            Instant::now() < deadline
        },
    ))
}

struct PreviousDevices {
    sinks: Vec<String>,
    sources: Vec<String>,
    defaults: AudioDefaults,
}

#[derive(Deserialize, Default)]
struct AudioDefaults {
    default_sink_name: Option<String>,
    default_source_name: Option<String>,
}

impl AudioDefaults {
    fn read(call: &mut impl FnMut(&[&str]) -> Result<Vec<u8>>) -> Result<Self> {
        Ok(serde_json::from_slice(&call(&["--format=json", "info"])?)?)
    }
}

impl PreviousDevices {
    fn read(mut call: impl FnMut(&[&str]) -> Result<Vec<u8>>) -> Option<Self> {
        let reported = AudioDefaults::read(&mut call).unwrap_or_default();
        let defaults = AudioDefaults {
            default_sink_name: reported.default_sink_name.filter(|name| regular_sink(name)),
            default_source_name: reported
                .default_source_name
                .filter(|name| regular_source(name)),
        };
        let sinks = previous_device_names(
            "sinks",
            defaults.default_sink_name.as_deref(),
            regular_sink,
            &mut call,
        )
        .ok()?;
        let sources = previous_device_names(
            "sources",
            defaults.default_source_name.as_deref(),
            regular_source,
            &mut call,
        )
        .ok()?;
        (!sinks.is_empty() || !sources.is_empty()).then_some(Self {
            sinks,
            sources,
            defaults,
        })
    }

    fn after_restart(
        &self,
        list: &mut impl FnMut(&[&str]) -> Result<Vec<u8>>,
    ) -> Result<DevicesAfterRestart> {
        let mut present = |kind, expected: &[String]| -> Result<bool> {
            if expected.is_empty() {
                return Ok(true);
            }
            let current = list_device_names(kind, list)?;
            Ok(expected.iter().all(|name| current.contains(name)))
        };
        if !present("sinks", &self.sinks)? || !present("sources", &self.sources)? {
            return Ok(DevicesAfterRestart::WaitingForPrevious);
        }
        let expected_sink = self.defaults.default_sink_name.as_deref();
        let expected_source = self.defaults.default_source_name.as_deref();
        if expected_sink.is_none() && expected_source.is_none() {
            return Ok(DevicesAfterRestart::Returned);
        }
        let current = AudioDefaults::read(list)?;
        if expected_sink.is_some_and(|name| current.default_sink_name.as_deref() != Some(name))
            || expected_source
                .is_some_and(|name| current.default_source_name.as_deref() != Some(name))
        {
            return Ok(DevicesAfterRestart::DefaultsChanged);
        }
        Ok(DevicesAfterRestart::Returned)
    }
}

fn previous_device_names(
    kind: &str,
    default: Option<&str>,
    regular: fn(&str) -> bool,
    call: &mut impl FnMut(&[&str]) -> Result<Vec<u8>>,
) -> Result<Vec<String>> {
    if let Some(name) = default {
        return Ok(vec![name.into()]);
    }
    let mut names = list_device_names(kind, call)?;
    names.retain(|name| regular(name));
    Ok(names)
}

fn list_device_names(
    kind: &str,
    call: &mut impl FnMut(&[&str]) -> Result<Vec<u8>>,
) -> Result<Vec<String>> {
    #[derive(Deserialize)]
    struct Device {
        name: String,
    }

    let output = call(&["--format=json", "list", "short", kind])?;
    let devices: Vec<Device> = serde_json::from_slice(&output)?;
    Ok(devices.into_iter().map(|device| device.name).collect())
}

fn regular_device(name: &str) -> bool {
    !name.is_empty() && !name.starts_with('@') && name != "auto_null"
}

fn regular_sink(name: &str) -> bool {
    regular_device(name) && !name.starts_with("logilux_headphones_")
}

fn regular_source(name: &str) -> bool {
    regular_device(name) && !name.ends_with(".monitor") && !crate::audio::is_processed_source(name)
}

fn wait_for_devices(
    before: &PreviousDevices,
    mut list: impl FnMut(&[&str]) -> Result<Vec<u8>>,
    mut retry: impl FnMut() -> bool,
) -> DevicesAfterRestart {
    let mut last = DevicesAfterRestart::PreviousUnknown;
    loop {
        if let Ok(observed) = before.after_restart(&mut list) {
            last = observed;
        }
        if last == DevicesAfterRestart::Returned || !retry() {
            return last;
        }
    }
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
    let wireplumber = unit_pid(WIREPLUMBER, &mut call)?
        .ok_or_else(|| Error::Unavailable("WirePlumber is not running as a user service".into()))?;
    if let Some(verify_environment) = verify_environment {
        call(&["daemon-reload"])?;
        verify_environment()?;
        let wireplumber = unit_pid(WIREPLUMBER, &mut call)?.ok_or_else(|| {
            Error::Unavailable("WirePlumber stopped while reloading the user configuration".into())
        })?;
        let pipewire = unit_pid(PIPEWIRE, &mut call)?.ok_or_else(|| {
            Error::Unavailable(
                "PipeWire is not running as a user service. Sign out and back in to enable the AppImage audio paths.".into(),
            )
        })?;
        let pulse = unit_pid(PIPEWIRE_PULSE, &mut call)?;
        // Restart in a single transaction so systemd can order the dependent services.
        let mut command = vec!["try-restart", PIPEWIRE, WIREPLUMBER];
        if pulse.is_some() {
            command.push(PIPEWIRE_PULSE);
        }
        call(&command)?;
        verify_restarted(PIPEWIRE, pipewire, &mut call)?;
        verify_restarted(WIREPLUMBER, wireplumber, &mut call)?;
        if let Some(pulse) = pulse {
            verify_restarted(PIPEWIRE_PULSE, pulse, &mut call)?;
        }
        return Ok(());
    }
    call(&["try-restart", WIREPLUMBER])?;
    verify_restarted(WIREPLUMBER, wireplumber, &mut call)
}

fn unit_pid(unit: &str, call: &mut impl FnMut(&[&str]) -> Result<Vec<u8>>) -> Result<Option<u32>> {
    let status = ["show", "--property=ActiveState", "--property=MainPID", unit];
    Ok(active_pid(&call(&status)?))
}

fn verify_restarted(
    unit: &str,
    before: u32,
    call: &mut impl FnMut(&[&str]) -> Result<Vec<u8>>,
) -> Result<()> {
    if unit_pid(unit, call)?.is_some_and(|after| after != before) {
        Ok(())
    } else {
        Err(Error::Unavailable(format!(
            "{unit} did not report a new running process"
        )))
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
    fn waits_for_the_previous_microphone_after_the_output_returns() {
        let before = PreviousDevices::read(|args| {
            assert_eq!(args, ["--format=json", "info"]);
            Ok(br#"{"default_source_name":"usb_mic","default_sink_name":"usb_headset"}"#.to_vec())
        })
        .unwrap();
        let mut sources = VecDeque::from([
            Ok(br#"[{"name":"logilux_microphone_new"},{"name":"usb_headset.monitor"}]"#.to_vec()),
            Err(Error::Timeout),
            Ok(br#"[{"name":"usb_mic"}]"#.to_vec()),
        ]);
        let mut retries = 0;
        let result = wait_for_devices(
            &before,
            |args| match args.last().copied() {
                Some("info") => Ok(
                    br#"{"default_source_name":"usb_mic","default_sink_name":"usb_headset"}"#
                        .to_vec(),
                ),
                Some("sinks") => Ok(br#"[{"name":"usb_headset"}]"#.to_vec()),
                Some("sources") => sources.pop_front().unwrap(),
                _ => panic!("unexpected inventory query"),
            },
            || {
                retries += 1;
                true
            },
        );
        assert_eq!(result, DevicesAfterRestart::Returned);
        assert!(sources.is_empty());
        assert_eq!(retries, 2);
    }

    #[test]
    fn remembers_regular_devices_when_the_active_defaults_are_virtual() {
        let before = PreviousDevices::read(|args| match args.last().copied() {
            Some("info") => Ok(br#"{"default_source_name":"logilux_microphone_1","default_sink_name":"auto_null"}"#.to_vec()),
            Some("sinks") => Ok(br#"[{"name":"auto_null"},{"name":"alsa_headset"},{"name":"logilux_headphones_X"}]"#.to_vec()),
            Some("sources") => Ok(br#"[{"name":"logilux_microphone_1"},{"name":"auto_null.monitor"},{"name":"usb_mic"},{"name":"bluetooth_mic"}]"#.to_vec()),
            _ => panic!("unexpected inventory query"),
        }).unwrap();
        assert_eq!(before.sinks, ["alsa_headset"]);
        assert_eq!(before.sources, ["usb_mic", "bluetooth_mic"]);
        let result = wait_for_devices(
            &before,
            |args| match args[3] {
                "sinks" => Ok(br#"[{"name":"auto_null"},{"name":"different_output"}]"#.to_vec()),
                _ => panic!("a substitute output does not pass"),
            },
            || false,
        );
        assert_eq!(result, DevicesAfterRestart::WaitingForPrevious);
    }

    #[test]
    fn waits_for_all_previous_regular_devices_when_the_defaults_were_virtual() {
        let before = PreviousDevices::read(|args| match args.last().copied() {
            Some("info") => Ok(br#"{"default_source_name":"logilux_microphone_1","default_sink_name":"logilux_headphones_1"}"#.to_vec()),
            Some("sinks") => Ok(br#"[{"name":"usb_headset"},{"name":"hdmi"}]"#.to_vec()),
            Some("sources") => Ok(br#"[{"name":"streamcam_mic"},{"name":"usb_mic"}]"#.to_vec()),
            _ => panic!("unexpected inventory query"),
        }).unwrap();
        let mut sinks = VecDeque::from([
            br#"[{"name":"hdmi"}]"#.as_slice(),
            br#"[{"name":"usb_headset"},{"name":"hdmi"}]"#.as_slice(),
            br#"[{"name":"usb_headset"},{"name":"hdmi"}]"#.as_slice(),
        ]);
        let mut sources = VecDeque::from([
            br#"[{"name":"streamcam_mic"}]"#.as_slice(),
            br#"[{"name":"usb_mic"},{"name":"streamcam_mic"}]"#.as_slice(),
        ]);
        let mut retries = 0;
        let result = wait_for_devices(
            &before,
            |args| match args.last().copied() {
                Some("sinks") => Ok(sinks.pop_front().unwrap().to_vec()),
                Some("sources") => Ok(sources.pop_front().unwrap().to_vec()),
                _ => panic!("unexpected inventory query"),
            },
            || {
                retries += 1;
                retries <= 2
            },
        );
        assert_eq!(result, DevicesAfterRestart::Returned);
        assert_eq!(retries, 2);
        assert!(sinks.is_empty() && sources.is_empty());
    }

    #[test]
    fn returned_devices_do_not_confirm_a_changed_default() {
        let before = PreviousDevices::read(|_| {
            Ok(br#"{"default_source_name":"usb_mic","default_sink_name":"usb_headset"}"#.to_vec())
        })
        .unwrap();
        let mut sinks = VecDeque::from([
            Ok(br#"[{"name":"usb_headset"}]"#.to_vec()),
            Err(Error::Timeout),
        ]);
        let mut retries = 0;
        let result = wait_for_devices(
            &before,
            |args| match args.last().copied() {
                Some("info") => Ok(
                    br#"{"default_source_name":"laptop_mic","default_sink_name":"usb_headset"}"#
                        .to_vec(),
                ),
                Some("sinks") => sinks.pop_front().unwrap(),
                Some("sources") => Ok(br#"[{"name":"usb_mic"},{"name":"laptop_mic"}]"#.to_vec()),
                _ => panic!("unexpected audio query"),
            },
            || {
                retries += 1;
                retries == 1
            },
        );
        assert_eq!(result, DevicesAfterRestart::DefaultsChanged);
        assert!(sinks.is_empty());
    }

    #[test]
    fn waits_for_the_default_to_return_after_devices_reappear() {
        let defaults = br#"{"default_source_name":"usb_mic","default_sink_name":"usb_headset"}"#;
        let before = PreviousDevices::read(|_| Ok(defaults.to_vec())).unwrap();
        let mut current = VecDeque::from([
            Ok(
                br#"{"default_source_name":"usb_mic","default_sink_name":"different_sink"}"#
                    .to_vec(),
            ),
            Err(Error::Timeout),
            Ok(defaults.to_vec()),
        ]);
        let result = wait_for_devices(
            &before,
            |args| match args.last().copied() {
                Some("info") => current.pop_front().unwrap(),
                Some("sinks") => Ok(br#"[{"name":"usb_headset"}]"#.to_vec()),
                Some("sources") => Ok(br#"[{"name":"usb_mic"}]"#.to_vec()),
                _ => panic!("unexpected audio query"),
            },
            || true,
        );
        assert_eq!(result, DevicesAfterRestart::Returned);
        assert!(current.is_empty());
    }

    #[test]
    fn distinguishes_no_observable_devices_from_a_playback_only_session() {
        let none = PreviousDevices::read(|args| match args.last().copied() {
            Some("sinks") => Ok(br#"[{"name":"auto_null"}]"#.to_vec()),
            Some("sources") => Ok(br#"[{"name":"auto_null.monitor"}]"#.to_vec()),
            _ => Err(Error::Timeout),
        });
        assert!(none.is_none());

        let output_only = PreviousDevices::read(|args| match args.last().copied() {
            Some("info") => {
                Ok(br#"{"default_sink_name":"hdmi","default_source_name":null}"#.to_vec())
            }
            Some("sources") => Ok(br#"[{"name":"hdmi.monitor"}]"#.to_vec()),
            _ => panic!("unexpected inventory query"),
        })
        .unwrap();
        assert!(output_only.sources.is_empty());
        let result = wait_for_devices(
            &output_only,
            |args| match args.last().copied() {
                Some("info") => {
                    Ok(br#"{"default_sink_name":"hdmi","default_source_name":null}"#.to_vec())
                }
                Some("sinks") => Ok(br#"[{"name":"hdmi"}]"#.to_vec()),
                _ => panic!("unexpected audio query"),
            },
            || false,
        );
        assert_eq!(result, DevicesAfterRestart::Returned);
    }

    #[test]
    fn checks_the_running_user_unit_before_and_after_the_restart() {
        let (result, calls) = run(false, &[ACTIVE, "", REPLACED]);
        assert!(result.is_ok());
        let status = [
            "show",
            "--property=ActiveState",
            "--property=MainPID",
            WIREPLUMBER,
        ];
        assert_eq!(calls[0], status);
        assert_eq!(calls[1], ["try-restart", WIREPLUMBER]);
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
    fn portable_setup_reloads_the_environment_before_restarting_the_audio_services() {
        let (result, calls) = run(
            true,
            &[
                ACTIVE, "", ACTIVE, ACTIVE, ACTIVE, "", REPLACED, REPLACED, REPLACED,
            ],
        );
        assert!(result.is_ok());
        assert_eq!(calls[1], ["daemon-reload"]);
        assert_eq!(calls[0], calls[2]);
        assert_eq!(calls[3][3], PIPEWIRE);
        assert_eq!(calls[4][3], PIPEWIRE_PULSE);
        assert_eq!(
            calls[5],
            ["try-restart", PIPEWIRE, WIREPLUMBER, PIPEWIRE_PULSE]
        );
        for (before, after) in [(3, 6), (2, 7), (4, 8)] {
            assert_eq!(calls[before], calls[after]);
        }
    }

    #[test]
    fn portable_setup_requires_pipewire_and_leaves_inactive_pulse_audio_alone() {
        let inactive = "ActiveState=inactive\nMainPID=0\n";
        for (replies, expected_calls) in [
            (vec![ACTIVE, "", inactive], 3),
            (vec![ACTIVE, "", ACTIVE, inactive], 4),
        ] {
            let (result, calls) = run(true, &replies);
            assert!(result.is_err());
            assert_eq!(calls.len(), expected_calls);
            assert!(!calls.iter().any(|args| args[0] == "try-restart"));
        }
        let (result, calls) = run(
            true,
            &[ACTIVE, "", ACTIVE, ACTIVE, inactive, "", REPLACED, REPLACED],
        );
        assert!(result.is_ok());
        assert_eq!(calls[5], ["try-restart", PIPEWIRE, WIREPLUMBER]);
        assert_eq!(calls.len(), 8);
    }

    #[test]
    fn portable_setup_rejects_an_unchanged_core_or_pulse_process() {
        let (result, _) = run(true, &[ACTIVE, "", ACTIVE, ACTIVE, ACTIVE, "", ACTIVE]);
        assert!(result.unwrap_err().to_string().contains(PIPEWIRE));
        let (result, _) = run(
            true,
            &[
                ACTIVE, "", ACTIVE, ACTIVE, ACTIVE, "", REPLACED, REPLACED, ACTIVE,
            ],
        );
        assert!(result.unwrap_err().to_string().contains(PIPEWIRE_PULSE));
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
