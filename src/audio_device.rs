//! Associate reported ALSA card metadata with the selected physical USB device.
use crate::devices::{Device, sound::Direction};
use serde_json::Value;
use std::{
    fs,
    io::Read,
    path::{Path, PathBuf},
};

fn card_number(value: &Value) -> Option<u32> {
    let number = value.as_u64().or_else(|| {
        let text = value.as_str()?;
        (!text.is_empty() && text.bytes().all(|c| c.is_ascii_digit()))
            .then(|| text.parse().ok())
            .flatten()
    })?;
    (number < 4096).then_some(number as u32)
}
pub(crate) fn usb_parent(root: &Path, path: &Path) -> Option<PathBuf> {
    let path = fs::canonicalize(path).ok()?;
    if !path.starts_with(root.join("devices")) {
        return None;
    }
    path.ancestors()
        .take(64)
        .take_while(|p| p.starts_with(root))
        .find(|p| p.join("idVendor").is_file() && p.join("idProduct").is_file())
        .map(Path::to_path_buf)
}
fn usb_word(path: &Path) -> Option<u16> {
    use std::os::unix::fs::OpenOptionsExt;
    let mut text = String::new();
    fs::OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW | libc::O_CLOEXEC)
        .open(path)
        .ok()?
        .take(17)
        .read_to_string(&mut text)
        .ok()?;
    if text.len() > 16 {
        return None;
    }
    let text = text.trim();
    if text.len() != 4 || !text.bytes().all(|c| c.is_ascii_hexdigit()) {
        return None;
    }
    u16::from_str_radix(text, 16).ok()
}
pub(crate) fn playback_kind(kind: &str) -> bool {
    matches!(kind, "HEADSET" | "SPEAKER" | "EARBUDS")
}

pub(crate) fn capture_kind(kind: &str) -> bool {
    matches!(kind, "HEADSET" | "MICROPHONE" | "EARBUDS")
}

/// A fresh, unique association from reported ALSA metadata and observed USB ancestry.
/// Product names, descriptions, defaults and VID/PID alone never establish an owner.
pub fn sink_owner(
    sysfs: &Path,
    devices: &[Device],
    connections: &crate::devices::Connections,
    sink: &Value,
) -> Option<String> {
    if sink["name"]
        .as_str()
        .is_some_and(|name| name.starts_with("logilux_headphones_"))
    {
        return None;
    }
    usb_audio_owner(
        sysfs,
        devices,
        connections,
        sink,
        Direction::Playback,
        playback_kind,
    )
}

pub(crate) fn source_owner(
    sysfs: &Path,
    devices: &[Device],
    connections: &crate::devices::Connections,
    source: &Value,
) -> Option<String> {
    usb_audio_owner(
        sysfs,
        devices,
        connections,
        source,
        Direction::Capture,
        capture_kind,
    )
}

fn usb_audio_owner(
    sysfs: &Path,
    devices: &[Device],
    connections: &crate::devices::Connections,
    row: &Value,
    direction: Direction,
    supports_kind: fn(&str) -> bool,
) -> Option<String> {
    let properties = row.get("properties")?.as_object()?;
    let media_class = match direction {
        Direction::Capture => "Audio/Source",
        Direction::Playback => "Audio/Sink",
    };
    if properties.get("media.class")?.as_str() != Some(media_class)
        || properties.get("device.api")?.as_str() != Some("alsa")
    {
        return None;
    }
    if let Some(bus) = properties.get("device.bus")
        && bus.as_str() != Some("usb")
    {
        return None;
    }
    if let Some(virtual_node) = properties.get("node.virtual")
        && !matches!(virtual_node, Value::Bool(false))
        && virtual_node != "false"
        && virtual_node != "0"
    {
        return None;
    }
    let mut card = None;
    for key in ["api.alsa.pcm.card", "api.alsa.card", "alsa.card"] {
        if let Some(value) = properties.get(key) {
            let current = card_number(value)?;
            if card.is_some_and(|card| card != current) {
                return None;
            }
            card = Some(current);
        }
    }
    let root = fs::canonicalize(sysfs).ok()?;
    let card = card?;
    let usb = usb_parent(&root, &root.join(format!("class/sound/card{card}/device")))?;
    let usb_id = format!(
        "{:04x}:{:04x}",
        usb_word(&usb.join("idVendor"))?,
        usb_word(&usb.join("idProduct"))?
    );
    let mut owner = None;
    for device in devices {
        if !supports_kind(&device.kind) || device.usb_id != usb_id {
            continue;
        }
        if !connections.owns_audio(&root, device, &usb, card, direction) {
            continue;
        }
        if owner.replace(device.id.clone()).is_some() {
            return None;
        }
    }
    owner
}
