//! Owned playback route factory and teardown, run on the persistent worker thread.
use super::{
    PlaybackConfig,
    export::InputLayout,
    process::AudioHelper,
    resources::{ExportRecord, RouteDirectory},
    server::{self, Control, Pactl},
    target::OutputTarget,
    transfer::{PlaybackTransfer, Progress},
};
use crate::{
    capture::{SourceLayout, SourceTarget},
    error::{Error, Result},
    voice::CaptureStream,
};
use std::{
    fs::File,
    path::{Path, PathBuf},
    process::Command,
    sync::atomic::{AtomicBool, Ordering},
    time::{Duration, Instant},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct ExportIdentity {
    index: u32,
    serial: u64,
}
enum RouteInput {
    Pipe(File),
    Monitor(CaptureStream),
}
pub(super) struct OwnedRoute {
    directory: RouteDirectory,
    export: ExportRecord,
    input: Option<RouteInput>,
    child: Option<AudioHelper>,
    transfer: PlaybackTransfer,
    pub(super) target: OutputTarget,
    module: Option<u32>,
    export_identity: Option<ExportIdentity>,
    node_name: String,
    closed: bool,
    cleanup_error: Option<String>,
}
fn budget(deadline: Instant, cancel: &AtomicBool) -> Result<()> {
    if cancel.load(Ordering::Acquire) {
        return Err(Error::Unavailable("Playback setup cancelled".into()));
    }
    if Instant::now() >= deadline {
        return Err(Error::Timeout);
    }
    Ok(())
}
impl OwnedRoute {
    /// All stages share the caller's overall budget, reserving its final second
    /// for rollback. Invoke on the thread that will retain the live child.
    pub(super) fn start(
        root: &Path,
        helper: &Path,
        selected: &str,
        pinned: Option<OutputTarget>,
        config: PlaybackConfig,
        deadline: Instant,
        cancel: &AtomicBool,
    ) -> Result<Self> {
        budget(deadline, cancel)?;
        let transfer = PlaybackTransfer::new(config.layout, config.gains)?;
        let setup_end = deadline
            .checked_sub(Duration::from_secs(1))
            .ok_or(Error::Timeout)?;
        budget(setup_end, cancel)?;
        let directory = RouteDirectory::open(root)?;
        let mut server = Pactl;
        server::recover(&directory, &mut server, setup_end)?;
        budget(setup_end, cancel)?;
        let inventory = server.call(&["--format=json", "list", "sinks"], setup_end, cancel)?;
        let target = match pinned {
            Some(target) => {
                if target.name != selected {
                    return Err(Error::Unavailable(
                        "Selected output identity disagrees".into(),
                    ));
                }
                target.require_current(&inventory)?;
                target
            }
            None => OutputTarget::from_pactl(&inventory, selected)?,
        };
        let (export, input) = if config.layout == InputLayout::Stereo {
            let (export, input) = directory.create(config.layout)?;
            (export, Some(RouteInput::Pipe(input)))
        } else {
            (directory.create_monitor(config.layout)?, None)
        };
        let node_name = format!("{}_playback", export.plan.sink);
        let mut route = Self {
            directory,
            export,
            input,
            child: None,
            transfer,
            target,
            module: None,
            export_identity: None,
            node_name,
            closed: false,
            cleanup_error: None,
        };
        let result = route.initialize(helper, setup_end, cancel);
        if let Err(error) = result {
            return match route.close(deadline) {
                Ok(()) => Err(error),
                Err(cleanup) => Err(Error::Unavailable(format!(
                    "{error}; playback cleanup pending: {cleanup}"
                ))),
            };
        }
        Ok(route)
    }
    fn initialize(&mut self, helper: &Path, deadline: Instant, cancel: &AtomicBool) -> Result<()> {
        let mut server = Pactl;
        self.module = Some(server::load(&self.export, &mut server, deadline, cancel)?);
        let sinks = server.call(&["--format=json", "list", "sinks"], deadline, cancel)?;
        self.target.require_current(&sinks)?;
        let identity = self.read_export(&sinks)?;
        self.export_identity = Some(identity);
        budget(deadline, cancel)?;
        let mut command = Command::new(helper);
        command.args([
            "playback",
            &serde_json::json!({"target":self.target,"name":self.node_name}).to_string(),
        ]);
        self.child = Some(if self.export.plan.monitor {
            // A stereo period can exceed an anonymous pipe's capacity as well.
            AudioHelper::spawn_with_pcm_socket(command, deadline, cancel)?
        } else {
            AudioHelper::spawn(command, deadline, cancel)?
        });
        loop {
            budget(deadline, cancel)?;
            if self.check(deadline, cancel)? {
                if self.export.plan.monitor {
                    let node = self.export.plan.sink.clone();
                    let target = SourceTarget {
                        source: format!("{node}.monitor"),
                        node,
                        serial: identity.serial,
                        monitor: true,
                        layout: match self.export.plan.layout {
                            InputLayout::Surround51 => SourceLayout::Surround51,
                            InputLayout::Surround71 => SourceLayout::Surround71,
                            InputLayout::Stereo => unreachable!("surround monitor layout"),
                        },
                    };
                    self.input = Some(RouteInput::Monitor(CaptureStream::surround_monitor(
                        &target, helper, deadline, cancel,
                    )?));
                }
                return Ok(());
            }
            std::thread::sleep(
                Duration::from_millis(10).min(deadline.saturating_duration_since(Instant::now())),
            );
        }
    }
    fn read_export(&self, bytes: &[u8]) -> Result<ExportIdentity> {
        read_export(
            bytes,
            &self.export.plan.sink,
            self.module
                .ok_or_else(|| Error::Unavailable("Playback module is absent".into()))?,
            (!self.export.plan.monitor).then_some(self.export.plan.fifo.as_path()),
            self.export.plan.layout,
        )
    }
    pub(super) fn observer(&self) -> Result<RouteObserver> {
        Ok(RouteObserver {
            target: self.target.clone(),
            sink: self.export.plan.sink.clone(),
            fifo: (!self.export.plan.monitor).then(|| self.export.plan.fifo.clone()),
            layout: self.export.plan.layout,
            module: self
                .module
                .ok_or_else(|| Error::Unavailable("Playback module is absent".into()))?,
            identity: self
                .export_identity
                .ok_or_else(|| Error::Unavailable("Playback export identity is absent".into()))?,
            node_name: self.node_name.clone(),
            pid: self
                .child
                .as_ref()
                .map(AudioHelper::pid)
                .filter(|&n| n > 0)
                .ok_or_else(|| Error::Unavailable("Playback child is absent".into()))?,
        })
    }
    pub(super) fn check(&mut self, deadline: Instant, cancel: &AtomicBool) -> Result<bool> {
        budget(deadline, cancel)?;
        let ready = self
            .child
            .as_mut()
            .ok_or_else(|| Error::Unavailable("Playback child is absent".into()))?
            .is_ready()?;
        Ok(ready && self.observer()?.check(deadline, cancel)?)
    }
    pub(super) fn sink(&self) -> &str {
        &self.export.plan.sink
    }
    pub(super) fn update(&mut self, gains: [f32; 10]) -> Result<()> {
        self.transfer.update(gains)
    }
    pub(super) fn tick(&mut self, cancel: &AtomicBool) -> Result<Progress> {
        let child = self
            .child
            .as_mut()
            .ok_or_else(|| Error::Unavailable("Playback child is absent".into()))?;
        child.ensure_live()?;
        let reader = match self.input.as_mut() {
            Some(RouteInput::Pipe(reader)) => reader,
            Some(RouteInput::Monitor(capture)) => {
                if let Err(error) = capture.ensure_live() {
                    let details = capture.finish();
                    return Err(if details.is_empty() {
                        error
                    } else {
                        Error::Unavailable(format!("{error}: {details}"))
                    });
                }
                &mut capture.reader
            }
            None => return Err(Error::Unavailable("Playback input is absent".into())),
        };
        self.transfer.tick(reader, child.writer()?, cancel)
    }
    pub(super) fn close(&mut self, deadline: Instant) -> Result<()> {
        if self.closed {
            return match &self.cleanup_error {
                Some(error) => Err(Error::Unavailable(error.clone())),
                None => Ok(()),
            };
        }
        self.closed = true;
        if matches!(self.input, Some(RouteInput::Monitor(_))) {
            drop(self.input.take());
        }
        let stopped = self.child.as_mut().map(AudioHelper::stop).unwrap_or(Ok(()));
        let unloaded = server::cleanup(&self.directory, &self.export, &mut Pactl, deadline);
        let result = stopped.and(unloaded);
        if let Err(error) = &result {
            self.cleanup_error = Some(error.to_string());
        }
        result
    }
}
fn read_export(
    bytes: &[u8],
    sink: &str,
    module: u32,
    fifo: Option<&Path>,
    layout: InputLayout,
) -> Result<ExportIdentity> {
    // target.require_current has already bounded and validated the complete
    // sink inventory, including distinct indices/names/serials.
    let sinks: Vec<serde_json::Value> = serde_json::from_slice(bytes)?;
    let row = sinks
        .iter()
        .find(|row| row["name"] == sink)
        .ok_or_else(|| Error::Unavailable("Playback export disappeared".into()))?;
    let properties = &row["properties"];
    let expected_module = module.to_string();
    let module_link = properties.get("pulse.module.id");
    let linked = module_link.is_some_and(|value| value.as_str() == Some(expected_module.as_str()));
    // Older PipeWire exports omit device.string. The exact module arguments
    // (including the private FIFO) were verified by server::load; its explicit
    // owner link remains required here and index/serial stay pinned afterwards.
    let path_matches = fifo.is_none_or(|path| match properties.get("device.string") {
        Some(value) => value.as_str() == path.to_str(),
        None => linked,
    });
    if row["owner_module"].as_u64() != Some(u64::from(module))
        || module_link.is_some() && !linked
        || !path_matches
    {
        return Err(Error::Unavailable(
            "Playback export ownership changed".into(),
        ));
    }
    layout.verify(row)?;
    let index = row["index"]
        .as_u64()
        .and_then(|n| u32::try_from(n).ok())
        .filter(|&n| n != u32::MAX)
        .ok_or_else(|| Error::Protocol("Playback export index is invalid".into()))?;
    let serial = row["properties"]["object.serial"]
        .as_str()
        .and_then(|n| n.parse::<u64>().ok())
        .filter(|&n| n > 0)
        .ok_or_else(|| Error::Protocol("Playback export serial is invalid".into()))?;
    Ok(ExportIdentity { index, serial })
}
pub(super) struct RouteObserver {
    target: OutputTarget,
    sink: String,
    fifo: Option<PathBuf>,
    layout: InputLayout,
    module: u32,
    identity: ExportIdentity,
    node_name: String,
    pid: u32,
}
impl RouteObserver {
    pub(super) fn check(&self, deadline: Instant, cancel: &AtomicBool) -> Result<bool> {
        budget(deadline, cancel)?;
        let mut server = Pactl;
        let sinks = server.call(&["--format=json", "list", "sinks"], deadline, cancel)?;
        self.target.require_current(&sinks)?;
        if read_export(
            &sinks,
            &self.sink,
            self.module,
            self.fifo.as_deref(),
            self.layout,
        )? != self.identity
        {
            return Err(Error::Unavailable("Playback export was replaced".into()));
        }
        let streams = server.call(&["--format=json", "list", "sink-inputs"], deadline, cancel)?;
        let clients = server.call(&["--format=json", "list", "clients"], deadline, cancel)?;
        self.target
            .playback_connected(&streams, &clients, &self.node_name, self.pid)
    }
}

impl Drop for OwnedRoute {
    fn drop(&mut self) {
        if !self.closed {
            let _ = self.close(Instant::now() + Duration::from_secs(1));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::playback::process;
    use std::{fs, os::unix::fs::PermissionsExt};
    fn start_route(
        root: &Path,
        selected: &str,
        gains: [f32; 10],
        deadline: Instant,
        cancel: &AtomicBool,
    ) -> Result<OwnedRoute> {
        // Cargo unit executables live under target/{profile}/deps. Only this
        // test adapter resolves the separately built sibling binary there.
        let exe = std::env::current_exe().unwrap();
        let helper = exe
            .parent()
            .unwrap()
            .parent()
            .unwrap()
            .join("logilux-audio");
        OwnedRoute::start(
            root,
            &helper,
            selected,
            None,
            PlaybackConfig {
                gains,
                ..Default::default()
            },
            deadline,
            cancel,
        )
    }
    #[test]
    fn legacy_export_metadata_retains_ownership_without_optional_device_string() {
        // Observed PW0.3.48/pactl15.99 export: module arguments retain the FIFO,
        // while sink metadata has owner_module + pulse.module.id but no device.string.
        let row = serde_json::json!([{"index":54,"name":"logilux_headphones_fixture","owner_module":536870914,"channel_map":"front-left,front-right","sample_specification":"float32le 2ch 48000Hz","properties":{"pulse.module.id":"536870914","object.serial":"54"}}]);
        let identity = read_export(
            &serde_json::to_vec(&row).unwrap(),
            "logilux_headphones_fixture",
            536870914,
            Some(Path::new("/tmp/owned/playback-fixture.fifo")),
            InputLayout::Stereo,
        )
        .unwrap();
        assert_eq!(
            identity,
            ExportIdentity {
                index: 54,
                serial: 54
            }
        );
    }
    #[test]
    fn legacy_export_still_rejects_wrong_module_missing_link_and_conflicting_fifo() {
        for properties in [
            serde_json::json!({"object.serial":"54"}),
            serde_json::json!({"pulse.module.id":"536870915","object.serial":"54"}),
            serde_json::json!({"pulse.module.id":"536870914","object.serial":"54","device.string":"/tmp/foreign.fifo"}),
            serde_json::json!({"pulse.module.id":"536870915","object.serial":"54","device.string":"/tmp/owned/playback-fixture.fifo"}),
        ] {
            let row = serde_json::json!([{"index":54,"name":"logilux_headphones_fixture","owner_module":536870914,"channel_map":"front-left,front-right","sample_specification":"float32le 2ch 48000Hz","properties":properties}]);
            assert!(
                read_export(
                    &serde_json::to_vec(&row).unwrap(),
                    "logilux_headphones_fixture",
                    536870914,
                    Some(Path::new("/tmp/owned/playback-fixture.fifo")),
                    InputLayout::Stereo,
                )
                .is_err()
            );
        }
        let row = serde_json::json!([{"index":54,"name":"logilux_headphones_fixture","owner_module":536870915,"channel_map":"front-left,front-right","sample_specification":"float32le 2ch 48000Hz","properties":{"pulse.module.id":"536870914","object.serial":"54"}}]);
        assert!(
            read_export(
                &serde_json::to_vec(&row).unwrap(),
                "logilux_headphones_fixture",
                536870914,
                Some(Path::new("/tmp/owned/playback-fixture.fifo")),
                InputLayout::Stereo,
            )
            .is_err()
        );
    }
    #[test]
    fn refuses_renegotiated_playback_input_without_an_identity_change() {
        let baseline = serde_json::json!([{
            "index":54,
            "name":"logilux_headphones_fixture",
            "owner_module":536870914,
            "channel_map":"front-left,front-right",
            "sample_specification":"float32le 2ch 48000Hz",
            "properties":{"pulse.module.id":"536870914","object.serial":"54"}
        }]);
        let observe = |inventory: &serde_json::Value| {
            read_export(
                &serde_json::to_vec(inventory).unwrap(),
                "logilux_headphones_fixture",
                536870914,
                Some(Path::new("/tmp/owned/playback-fixture.fifo")),
                InputLayout::Stereo,
            )
        };
        assert!(observe(&baseline).is_ok());
        for (field, invalid) in [
            ("channel_map", serde_json::json!("front-right,front-left")),
            ("channel_map", serde_json::json!("aux0,aux1")),
            (
                "sample_specification",
                serde_json::json!("s16le 2ch 48000Hz"),
            ),
            (
                "sample_specification",
                serde_json::json!("float32le 2ch 44100Hz"),
            ),
            (
                "sample_specification",
                serde_json::json!("float32le 6ch 48000Hz"),
            ),
            ("sample_specification", serde_json::Value::Null),
        ] {
            let mut inventory = baseline.clone();
            inventory[0][field] = invalid;
            assert!(
                observe(&inventory).is_err(),
                "{field}: {}",
                inventory[0][field]
            );
        }
    }
    #[test]
    fn invalid_cancelled_or_expired_factory_never_allocates_resources() {
        let root = tempfile::Builder::new()
            .permissions(fs::Permissions::from_mode(0o700))
            .tempdir()
            .unwrap();
        for (gains, cancel, deadline) in [
            (
                [f32::NAN; 10],
                false,
                Instant::now() + Duration::from_secs(5),
            ),
            ([0.; 10], true, Instant::now() + Duration::from_secs(5)),
            ([0.; 10], false, Instant::now()),
        ] {
            assert!(
                start_route(
                    root.path(),
                    "unused",
                    gains,
                    deadline,
                    &AtomicBool::new(cancel)
                )
                .is_err()
            );
            assert_eq!(fs::read_dir(root.path()).unwrap().count(), 0);
        }
    }
    fn end() -> Instant {
        Instant::now() + Duration::from_secs(5)
    }
    #[test]
    #[ignore = "requires tests/private_audio.py; private virtual outputs only"]
    fn private_factory_readiness_stable_update_target_loss_and_cleanup() {
        assert_eq!(std::env::var("LOGILUX_PRIVATE_AUDIO").as_deref(), Ok("1"));
        let runtime = std::env::var("XDG_RUNTIME_DIR").unwrap();
        assert!(runtime.starts_with("/tmp/logilux-audio-qa-"));
        let cancel = AtomicBool::new(false);
        let mut server = Pactl;
        let nodes: Vec<serde_json::Value> = serde_json::from_slice(
            &process::output(Command::new("pw-dump"), end(), &cancel).unwrap(),
        )
        .unwrap();
        assert!(
            !nodes
                .iter()
                .any(|n| n["type"] == "PipeWire:Interface:Device")
        );
        let root = tempfile::Builder::new()
            .permissions(fs::Permissions::from_mode(0o700))
            .tempdir_in(runtime)
            .unwrap();
        assert!(start_route(root.path(), "absent-output", [0.; 10], end(), &cancel).is_err());
        let mut route =
            start_route(root.path(), "logilux_qa_baseline", [0.; 10], end(), &cancel).unwrap();
        let observer = route.observer().unwrap();
        assert!(observer.check(end(), &cancel).unwrap());
        let sink = route.sink().to_owned();
        let identity = route.export_identity;
        assert!(route.check(end(), &cancel).unwrap());
        assert!(route.update([f32::NAN; 10]).is_err());
        route.update([3.; 10]).unwrap();
        assert_eq!(route.sink(), sink);
        assert_eq!(route.export_identity, identity);
        assert!(route.check(end(), &cancel).unwrap());
        assert_eq!(route.tick(&cancel).unwrap().frames, 0);
        let now = Instant::now();
        route.close(now + Duration::from_secs(1)).unwrap();
        assert!(now.elapsed() < Duration::from_secs(1));
        route.close(end()).unwrap();
        drop(route);
        assert!(
            RouteDirectory::open(root.path())
                .unwrap()
                .records()
                .unwrap()
                .is_empty()
        );
        let id = server
            .call(
                &[
                    "load-module",
                    "module-null-sink",
                    "sink_name=logilux_qa_loss",
                    "rate=48000",
                    "channels=2",
                    "sink_properties=priority.session=0",
                ],
                end(),
                &cancel,
            )
            .unwrap();
        let id = std::str::from_utf8(&id).unwrap().trim();
        let mut route =
            start_route(root.path(), "logilux_qa_loss", [0.; 10], end(), &cancel).unwrap();
        server.call(&["unload-module", id], end(), &cancel).unwrap();
        let replacement = server
            .call(
                &[
                    "load-module",
                    "module-null-sink",
                    "sink_name=logilux_qa_loss",
                    "rate=48000",
                    "channels=2",
                    "sink_properties=priority.session=0",
                ],
                end(),
                &cancel,
            )
            .unwrap();
        assert!(route.check(end(), &cancel).is_err());
        route
            .close(Instant::now() + Duration::from_secs(1))
            .unwrap();
        server
            .call(
                &[
                    "unload-module",
                    std::str::from_utf8(&replacement).unwrap().trim(),
                ],
                end(),
                &cancel,
            )
            .unwrap();
    }
}
