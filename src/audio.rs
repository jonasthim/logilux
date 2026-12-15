use crate::error::{Error, Result};
use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct CaptureAssociation {
    pub device_id: String,
    pub serial: u64,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum CaptureChoice {
    Named(String),
    Device {
        device_source: String,
        serial: u64,
    },
    Selected {
        selected_source: String,
        serial: u64,
    },
}

impl CaptureChoice {
    pub fn name(&self) -> &str {
        match self {
            Self::Named(source)
            | Self::Device {
                device_source: source,
                ..
            }
            | Self::Selected {
                selected_source: source,
                ..
            } => source,
        }
    }

    pub(crate) fn automatic_serial(&self) -> Option<u64> {
        match self {
            Self::Device { serial, .. } => Some(*serial),
            _ => None,
        }
    }

    pub(crate) fn selected_serial(&self) -> Option<u64> {
        match self {
            Self::Selected { serial, .. } => Some(*serial),
            _ => None,
        }
    }

    pub(crate) fn matches_source(&self, source: &AudioSource) -> bool {
        source.name == self.name()
            && !source.monitor
            && !source.processed
            && self
                .selected_serial()
                .is_none_or(|serial| source.serial == Some(serial))
    }

    pub(crate) fn verify(
        &self,
        sysfs: &std::path::Path,
        device_id: &str,
        rows: &[Value],
    ) -> Result<()> {
        match self {
            Self::Named(_) => Ok(()),
            Self::Device {
                device_source,
                serial,
            } => verify_device_source(sysfs, device_id, device_source, *serial, rows),
            Self::Selected { .. } => {
                let sources = parse_source_rows(rows)?;
                let mut matching = sources.iter().filter(|source| source.name == self.name());
                if matching
                    .next()
                    .is_some_and(|source| self.matches_source(source))
                    && matching.next().is_none()
                {
                    Ok(())
                } else {
                    Err(Error::Unavailable(
                        "The selected microphone changed. Choose the input again.".into(),
                    ))
                }
            }
        }
    }
}

impl From<String> for CaptureChoice {
    fn from(source: String) -> Self {
        Self::Named(source)
    }
}

impl From<&str> for CaptureChoice {
    fn from(source: &str) -> Self {
        Self::Named(source.into())
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct AudioSource {
    pub name: String,
    pub description: String,
    pub monitor: bool,
    pub processed: bool,
    pub target: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub serial: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub association: Option<CaptureAssociation>,
}
#[cfg(feature = "desktop")]
impl AudioSource {
    pub(crate) fn manual_choice(&self) -> Option<CaptureChoice> {
        Some(CaptureChoice::Selected {
            selected_source: self.name.clone(),
            serial: self.serial?,
        })
    }
}
pub fn is_processed_source(name: &str) -> bool {
    name.starts_with("logilux_microphone_") || name.starts_with("ghub_linux_microphone_")
}
pub fn parse_sources(json: &[u8]) -> Result<Vec<AudioSource>> {
    let rows: Vec<Value> = serde_json::from_slice(json)?;
    parse_source_rows(&rows)
}

fn parse_source_rows(rows: &[Value]) -> Result<Vec<AudioSource>> {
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
                serial: crate::playback::links::number(&row["properties"]["object.serial"])
                    .filter(|serial| *serial != 0),
                association: None,
            })
        })
        .collect()
}
pub fn sources() -> Result<Vec<AudioSource>> {
    parse_sources(&pactl(&["--format=json", "list", "sources"])?)
}

pub(crate) fn sources_for_devices(
    sysfs: &std::path::Path,
    devices: &[crate::devices::Device],
    connections: &crate::devices::Connections,
) -> Result<Vec<AudioSource>> {
    let rows: Vec<Value> = serde_json::from_slice(&pactl(&["--format=json", "list", "sources"])?)?;
    associate_capture_sources(&rows, sysfs, devices, connections)
}

fn associate_capture_sources(
    rows: &[Value],
    sysfs: &std::path::Path,
    devices: &[crate::devices::Device],
    connections: &crate::devices::Connections,
) -> Result<Vec<AudioSource>> {
    let mut sources = parse_source_rows(rows)?;
    for (row, source) in rows.iter().zip(&mut sources) {
        if source.monitor
            || source.processed
            || row["properties"]["node.name"].as_str() != Some(source.name.as_str())
            || crate::audio_layout::ChannelLayout::from_inventory(row).is_err()
        {
            continue;
        }
        if let Some(serial) = source.serial
            && let Some(device_id) =
                crate::audio_device::source_owner(sysfs, devices, connections, row)
        {
            source.association = Some(CaptureAssociation { device_id, serial });
        }
    }
    Ok(sources)
}

pub(crate) fn unique_device_source<'a>(
    sources: &'a [AudioSource],
    device_id: &str,
) -> Option<(&'a AudioSource, u64)> {
    let mut matches = sources.iter().filter_map(|source| {
        let association = source.association.as_ref()?;
        (!source.monitor && !source.processed && association.device_id == device_id)
            .then_some((source, association.serial))
    });
    let candidate = matches.next()?;
    matches.next().is_none().then_some(candidate)
}

fn verify_device_source(
    sysfs: &std::path::Path,
    device_id: &str,
    source_name: &str,
    serial: u64,
    rows: &[Value],
) -> Result<()> {
    let (devices, connections) = crate::devices::discover_with_connections(sysfs);
    let sources = associate_capture_sources(rows, sysfs, &devices, &connections)?;
    if !unique_device_source(&sources, device_id)
        .is_some_and(|(source, current)| source.name == source_name && current == serial)
    {
        return Err(Error::Unavailable(
            "The headset microphone connection changed. Review the input and try again.".into(),
        ));
    }
    Ok(())
}
#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct VolumeTarget {
    pub index: u32,
    pub serial: Option<u64>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct AudioSink {
    pub name: String,
    pub description: String,
    pub volume: u16,
    pub muted: bool,
    pub device_id: Option<String>,
    pub playback_error: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub volume_target: Option<VolumeTarget>,
}
fn channel_volumes(row: &Value) -> Result<Vec<u16>> {
    let channels = row
        .get("volume")
        .and_then(Value::as_object)
        .ok_or_else(|| Error::Protocol("Audio volume is missing".into()))?;
    if channels.is_empty() {
        return Err(Error::Protocol("Audio volume has no channels".into()));
    }
    channels
        .values()
        .map(|channel| {
            channel
                .get("value_percent")
                .and_then(Value::as_str)
                .and_then(|s| s.strip_suffix('%'))
                .and_then(|s| s.parse().ok())
                .ok_or_else(|| Error::Protocol("Audio channel volume is invalid".into()))
        })
        .collect()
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
            let values = channel_volumes(row)?;
            let average = values.iter().map(|v| u32::from(*v)).sum::<u32>() / values.len() as u32;
            Ok(AudioSink {
                name,
                description,
                volume: average as u16,
                muted,
                device_id: None,
                volume_target: output_identity(row).ok(),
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
pub fn set_volume(sink: &str, target: VolumeTarget, percent: u8) -> Result<()> {
    use std::time::{Duration, Instant};
    let deadline = Instant::now() + Duration::from_secs(5);
    set_volume_using(sink, target, percent, |args| pactl_until(args, deadline))
}

fn output_identity(row: &Value) -> Result<VolumeTarget> {
    let index = row["index"]
        .as_u64()
        .and_then(|index| u32::try_from(index).ok())
        .ok_or_else(|| Error::Protocol("Audio output index is missing or invalid".into()))?;
    let serial = crate::playback::links::number(&row["properties"]["object.serial"]);
    Ok(VolumeTarget { index, serial })
}

fn volume_output<'a>(rows: &'a [Value], sink: &str) -> Result<&'a Value> {
    let mut matching = rows.iter().filter(|row| row["name"].as_str() == Some(sink));
    matching
        .next()
        .filter(|_| matching.next().is_none())
        .ok_or_else(|| Error::Unavailable("Audio output is missing or ambiguous".into()))
}

fn set_volume_using(
    sink: &str,
    target: VolumeTarget,
    percent: u8,
    mut run: impl FnMut(&[&str]) -> Result<Vec<u8>>,
) -> Result<()> {
    if percent > 100 {
        return Err(Error::Protocol("Volume must be between 0 and 100".into()));
    }
    let inventory = ["--format=json", "list", "sinks"];
    let before: Vec<Value> = serde_json::from_slice(&run(&inventory)?)?;
    if output_identity(volume_output(&before, sink)?)? != target {
        return Err(Error::Unavailable(
            "The selected audio output changed. Review the current volume and try again".into(),
        ));
    }
    run(&[
        "set-sink-volume",
        &target.index.to_string(),
        &format!("{percent}%"),
    ])?;

    let verify = (|| {
        let after: Vec<Value> = serde_json::from_slice(&run(&inventory)?)?;
        let output = volume_output(&after, sink)?;
        if output_identity(output)? != target {
            return Err(Error::Unavailable("The audio output changed".into()));
        }
        if channel_volumes(output)?
            .iter()
            .any(|&value| value != u16::from(percent))
        {
            return Err(Error::Unavailable(
                "The reported channel levels differ".into(),
            ));
        }
        Ok(())
    })();
    if let Err(error) = verify {
        return Err(Error::Unavailable(format!(
            "The volume change could not be verified. {error}."
        )));
    }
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

#[cfg(test)]
mod volume_tests {
    use super::*;
    use serde_json::json;

    fn inventory(index: u32, serial: u32, left: u8, right: u8) -> Vec<u8> {
        serde_json::to_vec(&json!([{
            "name": "headset",
            "index": index,
            "properties": {"object.serial": serial},
            "volume": {
                "left": {"value_percent": format!("{left}%")},
                "right": {"value_percent": format!("{right}%")}
            },
        }]))
        .unwrap()
    }

    #[test]
    fn same_named_replacement_is_rejected_before_setting_volume() {
        for (index, serial) in [(7, 92), (8, 91)] {
            let mut reads = 0;
            let target = VolumeTarget {
                index: 7,
                serial: Some(91),
            };
            let result = set_volume_using("headset", target, 40, |args| {
                assert_eq!(args, ["--format=json", "list", "sinks"]);
                reads += 1;
                Ok(inventory(index, serial, 60, 60))
            });
            assert_eq!(reads, 1);
            assert!(
                result
                    .unwrap_err()
                    .to_string()
                    .contains("audio output changed")
            );
        }
    }

    #[test]
    fn verifies_the_original_output_and_every_channel_after_setting_volume() {
        for (index, serial, left, right, expected_error) in [
            (7, 91, 40, 40, None),
            (7, 91, 39, 41, Some("reported channel levels differ")),
            (8, 92, 40, 40, Some("audio output changed")),
            (7, 92, 40, 40, Some("audio output changed")),
        ] {
            let mut replies = [
                (["--format=json", "list", "sinks"], inventory(7, 91, 60, 60)),
                (["set-sink-volume", "7", "40%"], Vec::new()),
                (
                    ["--format=json", "list", "sinks"],
                    inventory(index, serial, left, right),
                ),
            ]
            .into_iter();
            let target = VolumeTarget {
                index: 7,
                serial: Some(91),
            };
            let result = set_volume_using("headset", target, 40, |args| {
                let (expected, reply) = replies.next().unwrap();
                assert_eq!(args, expected);
                Ok(reply)
            });
            assert!(replies.next().is_none());
            if let Some(message) = expected_error {
                assert!(result.unwrap_err().to_string().contains(message));
            } else {
                assert!(result.is_ok());
            }
        }
    }
}

#[cfg(test)]
mod capture_association_tests {
    use super::*;
    use serde_json::json;
    use std::{fs, os::unix::fs::symlink, path::Path};

    fn receiver(root: &Path, port: &str, card: u32) -> crate::devices::Device {
        let interface = root.join("devices/usb-test").join(port).join("interface");
        let hid = interface.join("hid");
        fs::create_dir_all(&hid).unwrap();
        let usb = interface.parent().unwrap();
        fs::write(usb.join("idVendor"), "046d\n").unwrap();
        fs::write(usb.join("idProduct"), "0af7\n").unwrap();
        fs::write(
            hid.join("uevent"),
            "HID_ID=0003:0000046D:00000AF7\nHID_UNIQ=duplicate\n",
        )
        .unwrap();
        let raw_node = format!("hidraw{card}");
        let raw_class = root.join("class/hidraw").join(&raw_node);
        let card_class = root.join("class/sound").join(format!("card{card}"));
        fs::create_dir_all(&raw_class).unwrap();
        fs::create_dir_all(&card_class).unwrap();
        symlink(hid, raw_class.join("device")).unwrap();
        symlink(interface, card_class.join("device")).unwrap();
        crate::devices::discover(root)
            .into_iter()
            .find(|device| {
                device
                    .hid_path
                    .as_ref()
                    .is_some_and(|path| path.ends_with(&raw_node))
            })
            .unwrap()
    }

    fn alsa_source(name: &str, serial: u64, card: u32) -> Value {
        json!({
            "name": name, "channel_map": "aux0",
            "properties": {
                "node.name": name, "media.class": "Audio/Source", "object.serial": serial,
                "device.api": "alsa", "device.bus": "usb", "api.alsa.pcm.card": card,
            },
        })
    }

    #[test]
    fn capture_association_uses_the_usb_receiver_instead_of_names_or_list_order() {
        let root = tempfile::tempdir().unwrap();
        let wanted = receiver(root.path(), "1-1", 0);
        let other = receiver(root.path(), "1-2", 1);
        let (devices, connections) = crate::devices::discover_with_connections(root.path());
        let rows = [
            alsa_source("PRO_X_2_other", 51, 1),
            alsa_source("anonymous", 52, 0),
        ];
        let sources =
            associate_capture_sources(&rows, root.path(), &devices, &connections).unwrap();
        let (source, serial) = unique_device_source(&sources, &wanted.id).unwrap();
        assert_eq!((&*source.name, serial), ("anonymous", 52));
        assert_eq!(
            unique_device_source(&sources, &other.id).unwrap().0.name,
            "PRO_X_2_other"
        );
        verify_device_source(root.path(), &wanted.id, "anonymous", 52, &rows).unwrap();
        assert!(verify_device_source(root.path(), &wanted.id, "PRO_X_2_other", 51, &rows).is_err());
    }

    #[test]
    fn ambiguous_and_replaced_inputs_fail_start_verification() {
        let root = tempfile::tempdir().unwrap();
        let wanted = receiver(root.path(), "1-1", 0);
        let original = alsa_source("microphone", 33, 0);
        verify_device_source(
            root.path(),
            &wanted.id,
            "microphone",
            33,
            std::slice::from_ref(&original),
        )
        .unwrap();
        for rows in [
            vec![alsa_source("microphone", 34, 0)],
            vec![original.clone(), alsa_source("alternate", 34, 0)],
            vec![],
        ] {
            assert!(
                verify_device_source(root.path(), &wanted.id, "microphone", 33, &rows).is_err()
            );
        }
        let card = root.path().join("class/sound/card0/device");
        fs::remove_file(card).unwrap();
        assert!(
            verify_device_source(root.path(), &wanted.id, "microphone", 33, &[original]).is_err()
        );
    }

    #[test]
    fn manual_only_capture_is_excluded_from_the_automatic_choice() {
        let root = tempfile::tempdir().unwrap();
        let device = receiver(root.path(), "1-1", 0);
        for (field, invalid) in [
            ("/monitor_of_sink", json!(1)),
            ("/properties/node.name", json!("other-node")),
            ("/properties/node.virtual", json!(true)),
            ("/properties/alsa.card", json!(1)),
            ("/properties/object.serial", json!(0)),
            ("/properties/media.class", json!("Audio/Sink")),
            ("/channel_map", json!("front-right,front-left")),
        ] {
            let mut row = alsa_source("microphone", 52, 0);
            let (path, key) = field.rsplit_once('/').unwrap();
            let target = if path.is_empty() {
                &mut row
            } else {
                row.pointer_mut(path).unwrap()
            };
            target[key] = invalid;
            assert!(
                verify_device_source(root.path(), &device.id, "microphone", 52, &[row]).is_err(),
                "{field}"
            );
        }
        let export = alsa_source("logilux_microphone_fixture", 52, 0);
        assert!(
            verify_device_source(
                root.path(),
                &device.id,
                "logilux_microphone_fixture",
                52,
                &[export]
            )
            .is_err()
        );
    }
}
