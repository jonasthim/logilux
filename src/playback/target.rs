//! Resolve a selected output to one current PipeWire object, never a default.
use crate::error::{Error, Result};
use serde_json::{Value, json};
use std::collections::HashSet;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OutputTarget {
    pub name: String,
    pub index: u32,
    pub serial: u64,
}
fn invalid(message: &str) -> Error {
    Error::Unavailable(message.into())
}
fn rows(bytes: &[u8]) -> Result<Vec<Value>> {
    if bytes.len() > 1024 * 1024 {
        return Err(invalid("Audio inventory exceeds the size limit"));
    }
    let rows: Vec<Value> = serde_json::from_slice(bytes)?;
    if rows.len() > 256 || rows.iter().any(|row| !row.is_object()) {
        return Err(invalid("Invalid or oversized audio inventory"));
    }
    Ok(rows)
}
fn decimal(value: &Value) -> Option<u64> {
    let text = value.as_str()?;
    (!text.is_empty() && text.bytes().all(|c| c.is_ascii_digit()))
        .then(|| text.parse().ok())
        .flatten()
}
fn index(value: &Value) -> Option<u32> {
    value
        .as_u64()
        .and_then(|n| u32::try_from(n).ok())
        .filter(|&n| n != u32::MAX)
}
fn valid_name(name: &str) -> bool {
    !name.is_empty() && name.len() <= 1024 && !name.chars().any(char::is_control)
}
impl OutputTarget {
    pub fn from_pactl(bytes: &[u8], selected: &str) -> Result<Self> {
        if !valid_name(selected) || selected.starts_with("logilux_headphones_") {
            return Err(invalid("Choose an output other than Logilux Headphones"));
        }
        let mut names = HashSet::new();
        let mut serials = HashSet::new();
        let mut indexes = HashSet::new();
        let mut target = None;
        for row in rows(bytes)? {
            let name = row["name"]
                .as_str()
                .filter(|name| valid_name(name))
                .ok_or_else(|| invalid("Audio output name is missing or invalid"))?;
            let id = index(&row["index"])
                .ok_or_else(|| invalid("Audio output index is missing or invalid"))?;
            let serial = row
                .pointer("/properties/object.serial")
                .and_then(decimal)
                .filter(|&n| n > 0)
                .ok_or_else(|| invalid("Audio output has no valid PipeWire object serial"))?;
            if !names.insert(name.to_owned()) || !serials.insert(serial) || !indexes.insert(id) {
                return Err(invalid("Audio output identity is ambiguous"));
            }
            if name == selected {
                if row
                    .pointer("/properties/media.class")
                    .and_then(Value::as_str)
                    != Some("Audio/Sink")
                {
                    return Err(invalid("Selected output is not a PipeWire audio sink"));
                }
                target = Some(Self {
                    name: name.into(),
                    index: id,
                    serial,
                });
            }
        }
        target.ok_or_else(|| invalid("Selected audio output no longer exists"))
    }
    pub fn stream_properties(&self, node_name: &str) -> Value {
        json!({
            "target.object": self.serial.to_string(),
            "node.name": node_name,
            "node.dont-fallback": true,
            "node.dont-reconnect": true,
            "node.dont-move": true,
            "node.follow-default-target": false,
            "node.linger": false,
        })
    }
    pub fn require_current(&self, bytes: &[u8]) -> Result<()> {
        if Self::from_pactl(bytes, &self.name)? != *self {
            return Err(invalid(
                "Selected audio output was replaced; choose it again",
            ));
        }
        Ok(())
    }
    /// False means not linked yet. A different target or owner is an error.
    pub fn playback_connected(&self, bytes: &[u8], node_name: &str, pid: u32) -> Result<bool> {
        let mut own = None;
        for row in rows(bytes)? {
            if row.pointer("/properties/node.name").and_then(Value::as_str) != Some(node_name) {
                continue;
            }
            if own.is_some()
                || row
                    .pointer("/properties/application.process.id")
                    .and_then(decimal)
                    != Some(u64::from(pid))
            {
                return Err(invalid("Playback stream ownership is ambiguous or changed"));
            }
            own = Some(match row["sink"].as_u64() {
                Some(n) if n == u64::from(u32::MAX) => false,
                Some(n) if n == u64::from(self.index) => true,
                _ => return Err(invalid("Playback stream linked to a different output")),
            });
        }
        Ok(own.unwrap_or(false))
    }
}
