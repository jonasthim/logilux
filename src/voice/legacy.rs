//! Recover only the exact pipe-source exports emitted by previous Logilux builds.
//! Optional source properties and remembered module IDs are not ownership proof.
use super::{control, inventory_until, quote};
use crate::error::{Error, Result};
use serde_json::Value;
use std::{
    collections::{HashMap, HashSet},
    fs,
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

struct Plan {
    path: PathBuf,
    names: [String; 2],
    arguments: [String; 2],
}
fn invalid(message: &str) -> Error {
    Error::Unavailable(message.into())
}
impl Plan {
    fn new(path: &Path) -> Result<Self> {
        let suffix = path
            .file_name()
            .and_then(|v| v.to_str())
            .and_then(|v| v.strip_prefix("microphone-"))
            .and_then(|v| v.strip_suffix(".fifo"))
            .filter(|v| v.len() == 32 && v.bytes().all(|c| c.is_ascii_hexdigit()))
            .ok_or_else(|| invalid("Legacy microphone marker name is invalid"))?;
        if !path.is_absolute() {
            return Err(invalid("Legacy microphone path must be absolute"));
        }
        let names = [
            format!("logilux_microphone_{suffix}"),
            format!("ghub_linux_microphone_{suffix}"),
        ];
        let file = quote(
            path.to_str()
                .ok_or_else(|| invalid("Legacy microphone path must be UTF-8"))?,
        )?;
        let arguments = std::array::from_fn(|i| {
            let description = if i == 0 {
                "Logilux Microphone"
            } else {
                "G HUB Linux Microphone"
            };
            format!(
                "file={file} source_name={} format=float32le rate=48000 channels=1 channel_map=mono source_properties=\"device.description='{description}' priority.session=0 node.virtual=true node.always-process=true\"",
                names[i]
            )
        });
        Ok(Self {
            path: path.into(),
            names,
            arguments,
        })
    }
    fn modules(&self, bytes: &[u8]) -> Result<Vec<u32>> {
        if bytes.len() > 1024 * 1024 {
            return Err(invalid("Audio module inventory exceeds limits"));
        }
        let text = std::str::from_utf8(bytes)
            .map_err(|_| invalid("Audio module inventory is not UTF-8"))?;
        let mut ids = Vec::new();
        let mut seen = HashSet::new();
        let mut native_continuation = false;
        for line in text.lines().filter(|s| !s.is_empty()) {
            let fields: Vec<_> = line.split('\t').collect();
            let name = fields.get(1).copied().unwrap_or("");
            let id = (!fields[0].is_empty() && fields[0].bytes().all(|c| c.is_ascii_digit()))
                .then(|| fields[0].parse::<u32>().ok())
                .flatten()
                .filter(|&v| v != u32::MAX);
            let header = id.is_some() && !name.is_empty() && !name.chars().any(char::is_whitespace);
            if !header {
                // Current Pulse also lists native PipeWire modules, whose
                // configuration arguments can contain multiple physical lines.
                if native_continuation && name != "module-pipe-source" {
                    continue;
                }
                return Err(invalid("Audio module inventory has an unknown format"));
            }
            native_continuation = name.starts_with("libpipewire-module-");
            let id = id.expect("validated module header");
            if !seen.insert(id) || seen.len() > 256 {
                return Err(invalid("Audio module inventory is ambiguous or too large"));
            }
            if fields[1] != "module-pipe-source" {
                if !native_continuation && let Some(args) = fields.get(2) {
                    let references_path = match arguments(args) {
                        Ok(keys) => keys
                            .get("file")
                            .is_some_and(|s| Some(s.as_str()) == self.path.to_str()),
                        // This only blocks deletion on uncertain evidence; it
                        // never authorizes unloading an unrelated module.
                        Err(_) => self.path.to_str().is_some_and(|path| args.contains(path)),
                    };
                    if references_path {
                        return Err(invalid(
                            "Another audio module references the legacy FIFO; marker retained",
                        ));
                    }
                }
                continue;
            }
            if fields.len() != 4 || !fields[3].is_empty() {
                return Err(invalid("Pipe-source inventory has an unknown format"));
            }
            let keys = arguments(fields[2])?;
            let relevant = keys
                .get("file")
                .is_some_and(|s| Some(s.as_str()) == self.path.to_str())
                || keys
                    .get("source_name")
                    .is_some_and(|s| self.names.contains(s));
            if relevant {
                if !self.arguments.iter().any(|a| a == fields[2]) {
                    return Err(invalid(
                        "Legacy microphone arguments changed; cleanup marker retained",
                    ));
                }
                ids.push(id);
            }
        }
        Ok(ids)
    }
    fn source_present(&self, sources: &[Value]) -> Result<bool> {
        if sources.len() > 256 {
            return Err(invalid("Audio source inventory exceeds limits"));
        }
        let mut present = false;
        for source in sources {
            let name = source["name"]
                .as_str()
                .filter(|s| !s.is_empty() && s.len() <= 1024)
                .ok_or_else(|| invalid("Audio source inventory has an unknown format"))?;
            let props = source["properties"]
                .as_object()
                .ok_or_else(|| invalid("Audio source properties have an unknown format"))?;
            present |= self.names.iter().any(|s| s == name)
                || props.get("device.string").and_then(Value::as_str) == self.path.to_str();
        }
        Ok(present)
    }
}
// Used only to detect exact path/name references with modified or reordered
// options. Unloading still requires the complete original argument fingerprint.
fn arguments(input: &str) -> Result<HashMap<String, String>> {
    let mut result = HashMap::new();
    let mut token = String::new();
    let mut quote = None;
    let mut escaped = false;
    let add = |token: &mut String, result: &mut HashMap<String, String>| -> Result<()> {
        if token.is_empty() {
            return Ok(());
        }
        let (key, value) = token
            .split_once('=')
            .filter(|(k, _)| !k.is_empty())
            .ok_or_else(|| invalid("Audio module arguments are malformed"))?;
        if result.insert(key.into(), value.into()).is_some() {
            return Err(invalid("Audio module argument is repeated"));
        }
        token.clear();
        Ok(())
    };
    for c in input.chars() {
        if escaped {
            token.push(c);
            escaped = false;
        } else if c == '\\' {
            escaped = true;
        } else if let Some(q) = quote {
            if c == q {
                quote = None;
            } else {
                token.push(c);
            }
        } else if c == '\'' || c == '"' {
            quote = Some(c);
        } else if c.is_whitespace() {
            add(&mut token, &mut result)?;
        } else {
            token.push(c);
        }
    }
    if escaped || quote.is_some() {
        return Err(invalid("Audio module arguments are unterminated"));
    }
    add(&mut token, &mut result)?;
    Ok(result)
}
struct Inventory {
    modules: Vec<u8>,
    sources: Vec<Value>,
}
fn permit_live_unload(info: &[u8]) -> Result<()> {
    let info: Value = serde_json::from_slice(info)?;
    let server = info["server_name"]
        .as_str()
        .filter(|name| !name.is_empty())
        .ok_or_else(|| invalid("Cannot identify the audio server; legacy microphone retained"))?;
    if server == "PulseAudio (on PipeWire 1.6.2)" {
        return Err(invalid(
            "An old Logilux microphone is still active on PipeWire 1.6.2. To clear it safely, sign out of your desktop session and sign back in.",
        ));
    }
    Ok(())
}

pub(super) fn cleanup(path: &Path, deadline: Instant) -> Result<()> {
    // Query the connected server before the module ownership inventory. A
    // package installed locally may differ from the server serving pactl.
    let server = control(&["--format=json", "info"], deadline)?;
    cleanup_with(
        path,
        deadline,
        || {
            Ok(Inventory {
                modules: control(&["list", "short", "modules"], deadline)?,
                sources: inventory_until(deadline)?,
            })
        },
        |id| {
            permit_live_unload(&server)?;
            control(&["unload-module", &id.to_string()], deadline).map(|_| ())
        },
    )
}
fn cleanup_with(
    path: &Path,
    deadline: Instant,
    mut inventory: impl FnMut() -> Result<Inventory>,
    mut unload: impl FnMut(u32) -> Result<()>,
) -> Result<()> {
    let plan = Plan::new(path)?;
    let mut attempted = HashSet::new();
    loop {
        if Instant::now() >= deadline {
            return Err(Error::Timeout);
        }
        let current = inventory()?;
        let modules = plan.modules(&current.modules)?;
        let present = plan.source_present(&current.sources)?;
        if modules.is_empty() && !present {
            return match fs::remove_file(path) {
                Ok(()) => Ok(()),
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
                Err(e) => Err(e.into()),
            };
        }
        for id in modules {
            if attempted.insert(id) {
                unload(id)?;
            }
        }
        // A successful unload acknowledgement alone does not prove that the
        // advertised source is gone. Confirm both inventories before deletion.
        std::thread::sleep(
            Duration::from_millis(5).min(deadline.saturating_duration_since(Instant::now())),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    const ID: &str = "00000000000000000000000000000000";
    #[test]
    fn known_affected_server_retains_active_legacy_export() {
        let info = |server: &str| serde_json::to_vec(&json!({"server_name":server})).unwrap();
        let err = permit_live_unload(&info("PulseAudio (on PipeWire 1.6.2)")).unwrap_err();
        assert!(err.to_string().contains("sign out"));
        for server in [
            "PulseAudio (on PipeWire 0.3.48)",
            "PulseAudio (on PipeWire 1.6.12)",
            "pulseaudio",
        ] {
            permit_live_unload(&info(server)).unwrap();
        }
        assert!(permit_live_unload(b"{}").is_err());
    }

    fn marker() -> (tempfile::TempDir, PathBuf) {
        let root = tempfile::Builder::new()
            .prefix("owned state ")
            .tempdir()
            .unwrap();
        let path = root.path().join(format!("microphone-{ID}.fifo"));
        fs::write(&path, []).unwrap();
        (root, path)
    }
    fn recorded_args(path: &Path, prototype: bool) -> String {
        let (prefix, description) = if prototype {
            ("ghub_linux_microphone_", "G HUB Linux Microphone")
        } else {
            ("logilux_microphone_", "Logilux Microphone")
        };
        format!(
            "file=\"{}\" source_name={prefix}{ID} format=float32le rate=48000 channels=1 channel_map=mono source_properties=\"device.description='{description}' priority.session=0 node.virtual=true node.always-process=true\"",
            path.display()
        )
    }
    fn module(args: &str) -> Vec<u8> {
        format!("42\tmodule-pipe-source\t{args}\t\n").into_bytes()
    }
    fn inventory(modules: Vec<u8>, present: bool) -> Inventory {
        Inventory {
            modules,
            sources: if present {
                vec![json!({"name":format!("logilux_microphone_{ID}"),"properties":{}})]
            } else {
                vec![]
            },
        }
    }
    fn deadline() -> Instant {
        Instant::now() + Duration::from_millis(40)
    }
    #[test]
    fn exact_current_and_prototype_exports_work_without_optional_metadata() {
        for prototype in [false, true] {
            let (_root, path) = marker();
            let mut calls = 0;
            let mut unloaded = Vec::new();
            let own = module(&recorded_args(&path, prototype));
            let foreign =
                b"43\tmodule-pipe-source\tfile=\"/other/state/file.fifo\" source_name=other\t\n";
            cleanup_with(
                &path,
                deadline(),
                || {
                    assert!(
                        path.exists(),
                        "marker deleted before confirming source removal"
                    );
                    calls += 1;
                    let mut modules = if calls == 1 { own.clone() } else { vec![] };
                    modules.extend_from_slice(foreign);
                    Ok(inventory(modules, calls < 3))
                },
                |id| {
                    unloaded.push(id);
                    Ok(())
                },
            )
            .unwrap();
            assert_eq!(unloaded, vec![42]);
            assert_eq!(calls, 3);
            assert!(!path.exists());
        }
    }
    #[test]
    fn failed_inventory_unload_or_confirmation_keeps_the_retry_marker() {
        for fault in ["inventory", "unload", "confirmation"] {
            let (_root, path) = marker();
            let mut calls = 0;
            let own = module(&recorded_args(&path, false));
            let result = cleanup_with(
                &path,
                deadline(),
                || {
                    calls += 1;
                    if fault == "inventory" || calls > 1 {
                        Err(Error::Timeout)
                    } else {
                        Ok(inventory(own.clone(), true))
                    }
                },
                |_| {
                    if fault == "unload" {
                        Err(Error::Timeout)
                    } else {
                        Ok(())
                    }
                },
            );
            assert!(result.is_err(), "{fault}");
            assert!(path.exists(), "{fault}");
        }
    }
    #[test]
    fn changed_reordered_or_repeated_options_never_unload_or_erase_evidence() {
        let (_root, path) = marker();
        let expected = recorded_args(&path, false);
        for changed in [
            expected.replace("rate=48000", "rate=44100"),
            expected.replace("channels=1", "channels=2"),
            expected.replace("source_properties=", "unexpected=1 source_properties="),
            format!("{expected} file=\"{}\"", path.display()),
            expected.replace("format=float32le rate=48000", "rate=48000 format=float32le"),
        ] {
            assert!(
                cleanup_with(
                    &path,
                    deadline(),
                    || Ok(inventory(module(&changed), false)),
                    |_| panic!("unconfirmed unload")
                )
                .is_err()
            );
            assert!(path.exists());
        }
    }
    #[test]
    fn metadata_alone_and_still_advertised_sources_cannot_confirm_cleanup() {
        let (_root, path) = marker();
        assert!(
            cleanup_with(
                &path,
                deadline(),
                || Ok(inventory(vec![], true)),
                |_| panic!("metadata used as ownership")
            )
            .is_err()
        );
        assert!(path.exists());
        let mut unloads = 0;
        let own = module(&recorded_args(&path, false));
        assert!(
            cleanup_with(
                &path,
                deadline(),
                || Ok(inventory(own.clone(), true)),
                |_| {
                    unloads += 1;
                    Ok(())
                }
            )
            .is_err()
        );
        assert_eq!(unloads, 1);
        assert!(path.exists());
    }
    #[test]
    fn pending_module_without_a_source_is_unloaded_then_confirmed() {
        let (_root, path) = marker();
        let mut calls = 0;
        let mut unloads = 0;
        let own = module(&recorded_args(&path, false));
        cleanup_with(
            &path,
            deadline(),
            || {
                calls += 1;
                Ok(inventory(
                    if calls == 1 { own.clone() } else { vec![] },
                    false,
                ))
            },
            |id| {
                assert_eq!(id, 42);
                unloads += 1;
                Ok(())
            },
        )
        .unwrap();
        assert_eq!(unloads, 1);
        assert_eq!(calls, 2);
        assert!(!path.exists());
    }
    #[test]
    fn malformed_inventories_do_not_prove_absence() {
        let (_root, path) = marker();
        let own = module(&recorded_args(&path, false));
        for modules in [
            b"not an inventory".to_vec(),
            own.iter().copied().chain(own.iter().copied()).collect(),
            own[..own.len() - 2].to_vec(),
            vec![b'x'; 1024 * 1024 + 1],
        ] {
            assert!(
                cleanup_with(
                    &path,
                    deadline(),
                    || Ok(inventory(modules.clone(), false)),
                    |_| panic!("invalid inventory used for unload")
                )
                .is_err()
            );
            assert!(path.exists());
        }
        assert!(
            cleanup_with(
                &path,
                deadline(),
                || Ok(Inventory {
                    modules: vec![],
                    sources: vec![json!({})]
                }),
                |_| panic!("invalid sources")
            )
            .is_err()
        );
        assert!(path.exists());
    }
    #[test]
    fn another_module_using_the_fifo_prevents_marker_removal() {
        let (_root, path) = marker();
        let modules = format!(
            "43\tmodule-pipe-sink\tfile=\"{}\" sink_name=foreign\t\n",
            path.display()
        );
        assert!(
            cleanup_with(
                &path,
                deadline(),
                || Ok(inventory(modules.as_bytes().to_vec(), false)),
                |_| panic!("foreign module unloaded")
            )
            .is_err()
        );
        assert!(path.exists());
    }
    #[test]
    fn native_module_arguments_can_span_lines_without_hiding_a_pulse_export() {
        let (_root, path) = marker();
        let plan = Plan::new(&path).unwrap();
        let mut bytes=b"1\tlibpipewire-module-rt\t{\n    nice.level = -11\n}\t\n536870912\tmodule-always-sink\t\t\n".to_vec();
        bytes.extend_from_slice(&module(&recorded_args(&path, false)));
        assert_eq!(plan.modules(&bytes).unwrap(), vec![42]);
    }
    #[test]
    fn ownership_detection_decodes_quoted_paths_without_accepting_modified_exports() {
        let values = arguments(
            "file=\"/tmp/owned \\\"quoted\\\" state/file.fifo\" source_name='our source'",
        )
        .unwrap();
        assert_eq!(values["file"], "/tmp/owned \"quoted\" state/file.fifo");
        assert_eq!(values["source_name"], "our source");
        for bad in ["file=\"unfinished", "file=\\", "file=a file=b", "file"] {
            assert!(arguments(bad).is_err());
        }
    }
}
