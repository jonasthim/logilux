//! Pipe-sink arguments and exact module ownership fingerprints.
use crate::error::{Error, Result};
use std::{
    collections::HashSet,
    path::{Path, PathBuf},
};

const FORMAT: &str = "float32le";
const RATE_HZ: &str = "48000";
const CHANNEL_COUNT: &str = "2";
const CHANNEL_MAP: &str = "front-left,front-right";

pub(super) struct ExportPlan {
    pub(super) fifo: PathBuf,
    pub(super) sink: String,
    pub(super) arguments: Vec<String>,
}
fn invalid(message: &str) -> Error {
    Error::Protocol(message.into())
}
fn quote(value: &str) -> Result<String> {
    if value.chars().any(char::is_control) {
        return Err(invalid("Playback export path contains control characters"));
    }
    Ok(format!(
        "\"{}\"",
        value.replace('\\', "\\\\").replace('"', "\\\"")
    ))
}
impl ExportPlan {
    pub(super) fn new(root: &Path, id: uuid::Uuid) -> Result<Self> {
        if !root.is_absolute() {
            return Err(invalid(
                "Playback export requires an absolute private state path",
            ));
        }
        let fifo = root.join(format!("playback-{}.fifo", id.simple()));
        let file = fifo
            .to_str()
            .ok_or_else(|| invalid("Playback export path must be UTF-8"))?;
        let sink = format!("logilux_headphones_{}", id.simple());
        let arguments = vec![
            format!("file={}", quote(file)?),
            format!("sink_name={sink}"),
            format!("format={FORMAT}"),
            format!("rate={RATE_HZ}"),
            format!("channels={CHANNEL_COUNT}"),
            format!("channel_map={CHANNEL_MAP}"),
            format!(
                "sink_properties={}",
                quote(
                    "device.description='Logilux Headphones' priority.session=0 node.virtual=true"
                )?
            ),
        ];
        Ok(Self {
            fifo,
            sink,
            arguments,
        })
    }
    pub(super) fn verify_input_format(row: &serde_json::Value) -> Result<()> {
        let spec = row["sample_specification"].as_str().unwrap_or_default();
        let mut words = spec.split_ascii_whitespace();
        if row["channel_map"].as_str() != Some(CHANNEL_MAP)
            || words.next() != Some(FORMAT)
            || words.next().and_then(|v| v.strip_suffix("ch")) != Some(CHANNEL_COUNT)
            || words.next().and_then(|v| v.strip_suffix("Hz")) != Some(RATE_HZ)
            || words.next().is_some()
        {
            return Err(Error::Unavailable(
                "Playback export input format changed or is unavailable".into(),
            ));
        }
        Ok(())
    }
    /// Pulse's JSON module list may omit IDs. The short format retains the
    /// ID/name/argument/empty-column tuple; compare our entire argument string, not a path
    /// substring or a remembered module ID that may belong to another route.
    pub(super) fn matching_modules(&self, bytes: &[u8]) -> Result<Vec<u32>> {
        if bytes.len() > 1024 * 1024 {
            return Err(invalid("Audio module inventory exceeds size limits"));
        }
        let text = std::str::from_utf8(bytes)
            .map_err(|_| invalid("Audio module inventory is not UTF-8"))?;
        let expected = self.arguments.join(" ");
        let mut ids = Vec::new();
        let mut unique = HashSet::new();
        let mut headers = 0;
        for line in text.lines() {
            let mut fields = line.splitn(4, '\t');
            let (Some(id), Some(name), Some(arguments)) =
                (fields.next(), fields.next(), fields.next())
            else {
                continue;
            };
            let parsed = (!id.is_empty() && id.bytes().all(|c| c.is_ascii_digit()))
                .then(|| id.parse::<u32>().ok())
                .flatten()
                .filter(|&n| n != u32::MAX);
            if parsed.is_some() && !name.is_empty() && !name.chars().any(char::is_whitespace) {
                headers += 1;
                if headers > 256 {
                    return Err(invalid("Too many audio modules"));
                }
            }
            if name != "module-pipe-sink" || arguments != expected {
                continue;
            }
            if fields.next() != Some("") {
                return Err(invalid(
                    "Owned audio module has an unknown inventory format",
                ));
            }
            let id = parsed.ok_or_else(|| invalid("Owned audio module has an invalid ID"))?;
            if !unique.insert(id) {
                return Err(invalid("Owned audio module inventory is ambiguous"));
            }
            ids.push(id);
        }
        if !text.trim().is_empty() && headers == 0 {
            return Err(invalid("Malformed audio module inventory"));
        }
        Ok(ids)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;
    const ARGS: &str = "file=\"/tmp/owned state/playback-00000000000000000000000000000000.fifo\" sink_name=logilux_headphones_00000000000000000000000000000000 format=float32le rate=48000 channels=2 channel_map=front-left,front-right sink_properties=\"device.description='Logilux Headphones' priority.session=0 node.virtual=true\"";
    fn plan() -> ExportPlan {
        ExportPlan::new(Path::new("/tmp/owned state"), uuid::Uuid::nil()).unwrap()
    }
    #[test]
    fn planned_export_matches_observed_pulse_argument_encoding() {
        assert_eq!(plan().arguments.join(" "), ARGS);
        assert_eq!(
            plan().fifo,
            Path::new("/tmp/owned state/playback-00000000000000000000000000000000.fifo")
        );
        assert_eq!(
            plan().sink,
            "logilux_headphones_00000000000000000000000000000000"
        );
        let quoted =
            ExportPlan::new(Path::new("/tmp/eq \"export\" \\"), uuid::Uuid::nil()).unwrap();
        assert!(quoted.arguments[0].starts_with("file=\"/tmp/eq \\\"export\\\" \\\\/playback-"));
    }
    #[test]
    fn ownership_requires_both_pipe_sink_type_and_exact_private_arguments() {
        let other = ARGS.replace("/tmp/owned state", "/tmp/other state");
        let input = format!(
            "7\tlibpipewire-module-rt\t{{\n nice.level = -11\n}}\n536870917\tmodule-pipe-sink\t{ARGS}\t\n536870918\tmodule-pipe-sink\t{other}\t\n536870919\tmodule-null-sink\t{ARGS}\t\n"
        );
        assert_eq!(
            plan().matching_modules(input.as_bytes()).unwrap(),
            vec![536870917]
        );
        assert!(
            plan()
                .matching_modules(format!("536870917\tmodule-pipe-sink\t{other}\t\n").as_bytes())
                .unwrap()
                .is_empty()
        );
    }
    #[test]
    fn malformed_or_duplicated_owned_ids_fail_before_any_cleanup_decision() {
        for id in ["-1", "+7", "oops", "4294967295", "4294967296"] {
            assert!(
                plan()
                    .matching_modules(format!("{id}\tmodule-pipe-sink\t{ARGS}\t\n").as_bytes())
                    .is_err()
            );
        }
        assert!(
            plan()
                .matching_modules(
                    format!("8\tmodule-pipe-sink\t{ARGS}\t\n8\tmodule-pipe-sink\t{ARGS}\t\n")
                        .as_bytes()
                )
                .is_err()
        );
    }
    #[test]
    fn native_short_inventory_retains_the_separate_empty_column() {
        // Raw pactl short output always has a fourth, empty column.
        let input = format!("536870917\tmodule-pipe-sink\t{ARGS}\t\n");
        assert_eq!(
            plan().matching_modules(input.as_bytes()).unwrap(),
            vec![536870917]
        );
        // Unknown rendering cannot masquerade as proof that our export is absent.
        for suffix in ["", "\tunexpected", "\textra\tcolumn"] {
            let input = format!("536870917\tmodule-pipe-sink\t{ARGS}{suffix}\n");
            assert!(plan().matching_modules(input.as_bytes()).is_err());
        }
    }
    #[test]
    fn invalid_paths_and_unbounded_or_malformed_inventory_are_rejected() {
        for root in ["relative/path", "/tmp/bad\npath"] {
            assert!(ExportPlan::new(Path::new(root), uuid::Uuid::nil()).is_err());
        }
        assert!(plan().matching_modules(&vec![b' '; 1048577]).is_err());
        assert!(plan().matching_modules(&[0xff]).is_err());
        assert!(plan().matching_modules(b"not a module inventory").is_err());
        assert!(plan().matching_modules(b"").unwrap().is_empty());
    }
}
