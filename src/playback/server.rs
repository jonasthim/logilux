//! Bounded server operations for owned playback exports.
use super::{
    process,
    resources::{ExportRecord, RouteDirectory},
};
use crate::error::{Error, Result};
use std::{
    process::Command,
    sync::atomic::{AtomicBool, Ordering},
    time::Instant,
};

pub(super) trait Control {
    fn call(
        &mut self,
        arguments: &[&str],
        deadline: Instant,
        cancel: &AtomicBool,
    ) -> Result<Vec<u8>>;
}
pub(super) struct Pactl;
impl Control for Pactl {
    fn call(
        &mut self,
        arguments: &[&str],
        deadline: Instant,
        cancel: &AtomicBool,
    ) -> Result<Vec<u8>> {
        let mut command = Command::new("pactl");
        command.args(arguments);
        process::output(command, deadline, cancel)
    }
}
fn call(
    server: &mut impl Control,
    arguments: &[&str],
    deadline: Instant,
    cancel: &AtomicBool,
) -> Result<Vec<u8>> {
    if cancel.load(Ordering::Acquire) {
        return Err(Error::Unavailable("Playback setup cancelled".into()));
    }
    if Instant::now() >= deadline {
        return Err(Error::Timeout);
    }
    server.call(arguments, deadline, cancel)
}
fn modules(
    record: &ExportRecord,
    server: &mut impl Control,
    deadline: Instant,
    cancel: &AtomicBool,
) -> Result<Vec<u32>> {
    record.plan.matching_modules(&call(
        server,
        &["list", "short", "modules"],
        deadline,
        cancel,
    )?)
}
pub(super) fn load(
    record: &ExportRecord,
    server: &mut impl Control,
    deadline: Instant,
    cancel: &AtomicBool,
) -> Result<u32> {
    let mut args = vec!["load-module", record.plan.module_name()];
    args.extend(record.plan.arguments.iter().map(String::as_str));
    let bytes = call(server, &args, deadline, cancel)?;
    let text = std::str::from_utf8(&bytes).unwrap_or_default().trim();
    let id = (!text.is_empty() && text.bytes().all(|c| c.is_ascii_digit()))
        .then(|| text.parse::<u32>().ok())
        .flatten()
        .filter(|&n| n != u32::MAX)
        .ok_or_else(|| Error::Protocol("Audio server returned an invalid module ID".into()))?;
    if modules(record, server, deadline, cancel)? != [id] {
        return Err(Error::Unavailable(
            "Playback export ownership was not confirmed".into(),
        ));
    }
    Ok(id)
}
pub(super) fn cleanup(
    directory: &RouteDirectory,
    record: &ExportRecord,
    server: &mut impl Control,
    deadline: Instant,
) -> Result<()> {
    // A caller's Stop flag must not skip teardown. Cleanup has its own absolute
    // budget; errors retain the record for next-start recovery.
    let cancel = AtomicBool::new(false);
    for id in modules(record, server, deadline, &cancel)? {
        call(
            server,
            &["unload-module", &id.to_string()],
            deadline,
            &cancel,
        )?;
    }
    if !modules(record, server, deadline, &cancel)?.is_empty() {
        return Err(Error::Unavailable(
            "Playback export cleanup was not confirmed".into(),
        ));
    }
    directory.remove(record)
}
pub(super) fn recover(
    directory: &RouteDirectory,
    server: &mut impl Control,
    deadline: Instant,
) -> Result<()> {
    for record in directory.records()? {
        cleanup(directory, &record, server, deadline)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::playback::export::InputLayout;
    use std::{collections::VecDeque, fs, os::unix::fs::PermissionsExt, time::Duration};
    struct Script(VecDeque<(Vec<String>, Result<Vec<u8>>)>);
    impl Control for Script {
        fn call(&mut self, arguments: &[&str], _: Instant, _: &AtomicBool) -> Result<Vec<u8>> {
            let (expected, result) = self
                .0
                .pop_front()
                .expect("unexpected server mutation/query");
            assert_eq!(arguments, expected);
            result
        }
    }
    fn step(arguments: &[&str], bytes: &[u8]) -> (Vec<String>, Result<Vec<u8>>) {
        (
            arguments.iter().map(|s| s.to_string()).collect(),
            Ok(bytes.to_vec()),
        )
    }
    fn setup() -> (tempfile::TempDir, RouteDirectory, ExportRecord) {
        let root = tempfile::tempdir().unwrap();
        fs::set_permissions(root.path(), fs::Permissions::from_mode(0o700)).unwrap();
        let directory = RouteDirectory::open(root.path()).unwrap();
        let (record, reader) = directory.create(InputLayout::Stereo).unwrap();
        drop(reader);
        (root, directory, record)
    }
    fn end() -> Instant {
        Instant::now() + Duration::from_secs(1)
    }
    fn own(record: &ExportRecord, id: u32) -> Vec<u8> {
        format!(
            "{id}\tmodule-pipe-sink\t{}\t\n",
            record.plan.arguments.join(" ")
        )
        .into_bytes()
    }
    // Missing ownership query / reused-ID trust would unload the unrelated module.
    #[test]
    fn cleanup_unloads_only_current_exact_export_and_confirms_absence_before_removal() {
        let (_root, directory, record) = setup();
        let mut inventory = own(&record, 7);
        inventory.extend_from_slice(b"42\tmodule-null-sink\tsink_name=someone_else\t\n");
        let mut server = Script(VecDeque::from([
            step(&["list", "short", "modules"], &inventory),
            step(&["unload-module", "7"], b""),
            step(
                &["list", "short", "modules"],
                b"42\tmodule-null-sink\tsink_name=someone_else\t\n",
            ),
        ]));
        cleanup(&directory, &record, &mut server, end()).unwrap();
        assert!(!record.plan.fifo.exists());
        assert!(directory.records().unwrap().is_empty());
        assert!(server.0.is_empty());
    }

    #[test]
    fn recovery_accepts_the_exact_previous_priority_without_confirming_it_as_a_new_export() {
        let (_root, directory, record) = setup();
        let previous = String::from_utf8(own(&record, 7))
            .unwrap()
            .replace("priority.session=-10000", "priority.session=0");
        let unrelated = previous
            .replace("7\t", "8\t")
            .replace("priority.session=0", "priority.session=-200");
        let inventory = format!("{previous}{unrelated}");
        assert!(
            record
                .plan
                .matching_modules(inventory.as_bytes())
                .unwrap()
                .is_empty()
        );
        let mut server = Script(VecDeque::from([
            step(&["list", "short", "modules"], inventory.as_bytes()),
            step(&["unload-module", "7"], b""),
            step(&["list", "short", "modules"], unrelated.as_bytes()),
        ]));
        recover(&directory, &mut server, end()).unwrap();
        assert!(!record.plan.fifo.exists());
        assert!(directory.records().unwrap().is_empty());
        assert!(server.0.is_empty());
    }
    // A successful CLI exit is insufficient when the server still advertises the export.
    #[test]
    fn failed_or_unconfirmed_unload_keeps_both_resources_for_next_start() {
        for fault in 0..3 {
            let (_root, directory, record) = setup();
            let inventory = own(&record, 7);
            let mut steps = VecDeque::new();
            steps.push_back(if fault == 0 {
                step(&["list", "short", "modules"], b"broken")
            } else {
                step(&["list", "short", "modules"], &inventory)
            });
            if fault != 0 {
                steps.push_back(if fault == 1 {
                    (
                        vec!["unload-module".into(), "7".into()],
                        Err(Error::Timeout),
                    )
                } else {
                    step(&["unload-module", "7"], b"")
                });
                if fault == 2 {
                    steps.push_back(step(&["list", "short", "modules"], &inventory));
                }
            }
            assert!(cleanup(&directory, &record, &mut Script(steps), end()).is_err());
            assert!(record.plan.fifo.exists());
            assert_eq!(directory.records().unwrap().len(), 1);
        }
    }
    // A lost load acknowledgement must leave enough state to find its actual module.
    #[test]
    fn invalid_load_acknowledgement_retains_recoverable_record() {
        let (_root, directory, record) = setup();
        let mut arguments = vec!["load-module", "module-pipe-sink"];
        arguments.extend(record.plan.arguments.iter().map(String::as_str));
        let mut server = Script(VecDeque::from([step(&arguments, b"not-an-id")]));
        assert!(load(&record, &mut server, end(), &AtomicBool::new(false)).is_err());
        assert!(record.plan.fifo.exists());
        assert_eq!(directory.records().unwrap().len(), 1);
        let mut recovery = Script(VecDeque::from([
            step(&["list", "short", "modules"], &own(&record, 91)),
            step(&["unload-module", "91"], b""),
            step(&["list", "short", "modules"], b""),
        ]));
        recover(&directory, &mut recovery, end()).unwrap();
        assert!(!record.plan.fifo.exists());
        assert!(directory.records().unwrap().is_empty());
    }
    // Accepting an ID without its fingerprint would mark an unrelated export ready.
    #[test]
    fn load_requires_its_fresh_fingerprint_and_deadline_blocks_mutation() {
        for actual in [7, 8] {
            let (_root, _directory, record) = setup();
            let mut arguments = vec!["load-module", "module-pipe-sink"];
            arguments.extend(record.plan.arguments.iter().map(String::as_str));
            let mut server = Script(VecDeque::from([
                step(&arguments, b"7\n"),
                step(&["list", "short", "modules"], &own(&record, actual)),
            ]));
            assert_eq!(
                load(&record, &mut server, end(), &AtomicBool::new(false)).is_ok(),
                actual == 7
            );
        }
        let (_root, directory, record) = setup();
        let mut no_commands = Script(VecDeque::new());
        assert!(
            load(
                &record,
                &mut no_commands,
                Instant::now(),
                &AtomicBool::new(false)
            )
            .is_err()
        );
        assert!(load(&record, &mut no_commands, end(), &AtomicBool::new(true)).is_err());
        assert!(cleanup(&directory, &record, &mut no_commands, Instant::now()).is_err());
        assert!(record.plan.fifo.exists());
    }
    #[test]
    #[ignore = "requires tests/private_audio.py; uses only private virtual outputs"]
    fn private_pipe_sink_load_recovery_preserves_other_instance_and_defaults() {
        assert_eq!(std::env::var("LOGILUX_PRIVATE_AUDIO").as_deref(), Ok("1"));
        let runtime = std::env::var("XDG_RUNTIME_DIR").unwrap();
        assert!(runtime.starts_with("/tmp/logilux-audio-qa-"));
        let cancel = AtomicBool::new(false);
        let mut server = Pactl;
        let dump = process::output(Command::new("pw-dump"), end(), &cancel).unwrap();
        let nodes: Vec<serde_json::Value> = serde_json::from_slice(&dump).unwrap();
        assert!(
            !nodes
                .iter()
                .any(|n| n["type"] == "PipeWire:Interface:Device")
        );
        let before = [
            server.call(&["get-default-sink"], end(), &cancel).unwrap(),
            server
                .call(&["get-default-source"], end(), &cancel)
                .unwrap(),
        ];
        let first = tempfile::Builder::new()
            .permissions(fs::Permissions::from_mode(0o700))
            .prefix("eq \"quoted\" \\ ")
            .tempdir_in(&runtime)
            .unwrap();
        let second = tempfile::Builder::new()
            .permissions(fs::Permissions::from_mode(0o700))
            .tempdir_in(&runtime)
            .unwrap();
        let a = RouteDirectory::open(first.path()).unwrap();
        let b = RouteDirectory::open(second.path()).unwrap();
        let (export_a, reader_a) = a.create(InputLayout::Stereo).unwrap();
        let (export_b, reader_b) = b.create(InputLayout::Stereo).unwrap();
        let loaded_a = load(&export_a, &mut server, end(), &cancel);
        if loaded_a.is_err() {
            eprintln!(
                "Expected arguments: {:?}",
                export_a.plan.arguments.join(" ")
            );
            eprintln!(
                "Actual modules: {:?}",
                String::from_utf8_lossy(
                    &server
                        .call(&["list", "short", "modules"], end(), &cancel)
                        .unwrap()
                )
            );
        }
        let module_a = loaded_a.unwrap();
        let module_b = load(&export_b, &mut server, end(), &cancel).unwrap();
        assert_ne!(module_a, module_b);
        let sinks: Vec<serde_json::Value> = serde_json::from_slice(
            &server
                .call(&["--format=json", "list", "sinks"], end(), &cancel)
                .unwrap(),
        )
        .unwrap();
        let row = sinks
            .iter()
            .find(|row| row["name"] == export_a.plan.sink)
            .unwrap();
        assert_eq!(row["owner_module"], module_a);
        assert_eq!(
            row["properties"]["device.string"].as_str(),
            export_a.plan.fifo.to_str()
        );
        cleanup(&a, &export_a, &mut server, end()).unwrap();
        assert!(!export_a.plan.fifo.exists());
        assert_eq!(
            modules(&export_b, &mut server, end(), &cancel).unwrap(),
            vec![module_b]
        );
        drop(reader_a);
        drop(reader_b);
        drop(b);
        let b = RouteDirectory::open(second.path()).unwrap();
        recover(&b, &mut server, end()).unwrap();
        assert!(!export_b.plan.fifo.exists());
        assert!(b.records().unwrap().is_empty());
        assert_eq!(
            before,
            [
                server.call(&["get-default-sink"], end(), &cancel).unwrap(),
                server
                    .call(&["get-default-source"], end(), &cancel)
                    .unwrap()
            ]
        );
    }
}
