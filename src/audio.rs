use crate::error::{Error, Result};
use serde::{Deserialize, Serialize};
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct AudioSource {
    pub name: String,
    pub description: String,
    pub monitor: bool,
    pub processed: bool,
    pub target: String,
}
pub(crate) fn is_processed_source(name: &str) -> bool {
    name.starts_with("logilux_microphone_") || name.starts_with("ghub_linux_microphone_")
}
pub fn parse_sources(json: &[u8]) -> Result<Vec<AudioSource>> {
    let data: serde_json::Value = serde_json::from_slice(json)?;
    let rows = data
        .as_array()
        .ok_or_else(|| Error::Protocol("Audio source inventory is not an array".into()))?;
    rows.iter()
        .map(|row| {
            let name = row
                .get("name")
                .and_then(|v| v.as_str())
                .ok_or_else(|| Error::Protocol("Audio source name is missing".into()))?
                .to_owned();
            let description = row
                .get("description")
                .and_then(|v| v.as_str())
                .unwrap_or(&name)
                .to_owned();
            let monitor = name.ends_with(".monitor")
                || row
                    .get("monitor_of_sink")
                    .and_then(|v| v.as_u64())
                    .is_some_and(|id| id < u64::from(u32::MAX))
                || row
                    .pointer("/properties/device.class")
                    .and_then(|v| v.as_str())
                    == Some("monitor");
            let processed = is_processed_source(&name);
            let target = row
                .pointer("/properties/node.name")
                .and_then(|v| v.as_str())
                .unwrap_or_else(|| name.strip_suffix(".monitor").unwrap_or(&name))
                .to_owned();
            Ok(AudioSource {
                name,
                description,
                monitor,
                processed,
                target,
            })
        })
        .collect()
}
pub fn sources() -> Result<Vec<AudioSource>> {
    parse_sources(&pactl(&["--format=json", "list", "sources"])?)
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct AudioSink {
    pub name: String,
    pub description: String,
    pub volume: u8,
    pub muted: bool,
    pub device_id: Option<String>,
    pub playback_error: Option<String>,
}
pub fn parse_sinks(json: &[u8]) -> Result<Vec<AudioSink>> {
    let data: serde_json::Value = serde_json::from_slice(json)?;
    let rows = data
        .as_array()
        .ok_or_else(|| Error::Protocol("Audio server returned a non-array sink list".into()))?;
    rows.iter()
        .map(|row| {
            let name = row
                .get("name")
                .and_then(|v| v.as_str())
                .ok_or_else(|| Error::Protocol("Audio sink name is missing".into()))?
                .to_owned();
            let description = row
                .get("description")
                .and_then(|v| v.as_str())
                .unwrap_or(&name)
                .to_owned();
            let muted = row
                .get("mute")
                .and_then(|v| v.as_bool())
                .ok_or_else(|| Error::Protocol("Audio mute state is missing".into()))?;
            let channels = row
                .get("volume")
                .and_then(|v| v.as_object())
                .ok_or_else(|| Error::Protocol("Audio volume is missing".into()))?;
            let values: Vec<u16> = channels
                .values()
                .map(|channel| {
                    channel
                        .get("value_percent")
                        .and_then(|v| v.as_str())
                        .and_then(|s| s.strip_suffix('%'))
                        .and_then(|s| s.parse::<u16>().ok())
                        .ok_or_else(|| Error::Protocol("Audio channel volume is invalid".into()))
                })
                .collect::<Result<_>>()?;
            if values.is_empty() {
                return Err(Error::Protocol("Audio volume has no channels".into()));
            }
            let average = values.iter().map(|v| u32::from(*v)).sum::<u32>() / values.len() as u32;
            Ok(AudioSink {
                name,
                description,
                volume: average.min(100) as u8,
                muted,
                device_id: None,
                playback_error: crate::audio_layout::ChannelLayout::from_inventory(row)
                    .and_then(crate::audio_layout::ChannelLayout::require_stereo)
                    .err()
                    .map(|error| error.to_string()),
            })
        })
        .collect()
}
pub fn sinks() -> Result<Vec<AudioSink>> {
    parse_sinks(&pactl(&["--format=json", "list", "sinks"])?)
}
pub fn sinks_for_devices(
    sysfs: &std::path::Path,
    devices: &[crate::devices::Device],
    connections: &crate::devices::Connections,
) -> Result<Vec<AudioSink>> {
    let bytes = pactl(&["--format=json", "list", "sinks"])?;
    let mut sinks = parse_sinks(&bytes)?;
    let rows: Vec<serde_json::Value> = serde_json::from_slice(&bytes)?;
    for (sink, row) in sinks.iter_mut().zip(rows.iter()) {
        sink.device_id = crate::audio_device::sink_owner(sysfs, devices, connections, row);
    }
    Ok(sinks)
}
pub fn set_volume(sink: &str, percent: u8) -> Result<()> {
    if percent > 100 {
        return Err(Error::Protocol("Volume must be between 0 and 100".into()));
    }
    if !sinks()?.iter().any(|s| s.name == sink) {
        return Err(Error::Unavailable("Audio output no longer exists".into()));
    }
    pactl(&["set-sink-volume", sink, &format!("{percent}%")])?;
    Ok(())
}
/// A service Start passes its original deadline, including device preflight.
pub(crate) fn pactl_until(args: &[&str], deadline: std::time::Instant) -> Result<Vec<u8>> {
    let mut command = std::process::Command::new("pactl");
    command.args(args);
    crate::playback::process::output(
        command,
        deadline,
        &std::sync::atomic::AtomicBool::new(false),
    )
}
pub(crate) fn pactl(args: &[&str]) -> Result<Vec<u8>> {
    use std::{
        io::Read,
        os::unix::process::CommandExt,
        process::{Command, Stdio},
        time::{Duration, Instant},
    };
    let mut child = Command::new("pactl")
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .process_group(0)
        .spawn()
        .map_err(|e| Error::Unavailable(format!("Audio server access: {e}")))?;
    let stdout = child.stdout.take().expect("piped stdout");
    let stderr = child.stderr.take().expect("piped stderr");
    let out = std::thread::spawn(move || {
        let mut b = Vec::new();
        stdout.take(1048577).read_to_end(&mut b).map(|_| b)
    });
    let err = std::thread::spawn(move || {
        let mut b = Vec::new();
        stderr.take(8193).read_to_end(&mut b).map(|_| b)
    });
    let deadline = Instant::now() + Duration::from_secs(2);
    let status = loop {
        if let Some(status) = child.try_wait()? {
            break status;
        }
        if Instant::now() >= deadline {
            // SAFETY: child was placed in its own process group; it is still unreaped here.
            unsafe {
                libc::kill(-(child.id() as i32), libc::SIGKILL);
            }
            let _ = child.wait();
            let _ = out.join();
            let _ = err.join();
            return Err(Error::Timeout);
        }
        std::thread::sleep(Duration::from_millis(10));
    };
    let output = out
        .join()
        .map_err(|_| Error::Protocol("Audio output reader failed".into()))??;
    let errors = err
        .join()
        .map_err(|_| Error::Protocol("Audio error reader failed".into()))??;
    if output.len() > 1048576 || errors.len() > 8192 {
        return Err(Error::Protocol(
            "Audio server response exceeded size limits".into(),
        ));
    }
    if !status.success() {
        return Err(Error::Unavailable(format!(
            "Audio server: {}",
            String::from_utf8_lossy(&errors).trim()
        )));
    }
    Ok(output)
}
