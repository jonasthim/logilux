//! Service-owned lifetime of a verified in-place PipeWire playback graph.
use super::{EQ_POLICY, PlaybackConfig, process, target::OutputTarget};
use crate::{
    error::{Error, Result},
    model::PlaybackLayout,
};
use serde_json::json;
use std::{
    path::{Path, PathBuf},
    process::Command,
    sync::atomic::AtomicBool,
    thread,
    time::{Duration, Instant},
};
use uuid::Uuid;

pub(super) struct InPlaceRoute {
    endpoint: OutputTarget,
    instance: Uuid,
    helper: PathBuf,
    child: process::AudioHelper,
    surround: bool,
}

fn command(
    helper: &Path,
    action: &str,
    target: &OutputTarget,
    instance: Uuid,
    gains: [f32; 10],
) -> Command {
    let mut command = Command::new(helper);
    command.arg(action).arg(
        json!({ "sink": target.name, "serial": target.serial, "graph": instance, "gains": gains })
            .to_string(),
    );
    command
}

impl InPlaceRoute {
    pub(super) fn try_start(
        helper: &Path,
        endpoint: OutputTarget,
        config: PlaybackConfig,
        deadline: Instant,
        cancel: &AtomicBool,
    ) -> Result<Option<Self>> {
        if config.layout != PlaybackLayout::Stereo {
            return Self::try_start_surround(helper, endpoint, config, deadline, cancel);
        }
        let instance = Uuid::new_v4();
        let reply = process::output(
            command(helper, "probe-eq", &endpoint, instance, config.gains),
            deadline.min(Instant::now() + Duration::from_secs(1)),
            cancel,
        )?;
        if reply == format!("{EQ_POLICY} no\n").as_bytes() {
            return Ok(None);
        }
        if reply != format!("{EQ_POLICY} yes\n").as_bytes() {
            return Err(Error::Protocol(
                "Unexpected in-place EQ policy reply".into(),
            ));
        }
        let mut child = process::AudioHelper::spawn(
            command(helper, "start-eq", &endpoint, instance, config.gains),
            deadline,
            cancel,
        )?;
        child.wait_ready(deadline, cancel)?;
        Ok(Some(Self {
            endpoint,
            instance,
            helper: helper.to_owned(),
            child,
            surround: false,
        }))
    }

    fn try_start_surround(
        helper: &Path,
        endpoint: OutputTarget,
        config: PlaybackConfig,
        deadline: Instant,
        cancel: &AtomicBool,
    ) -> Result<Option<Self>> {
        let now = Instant::now();
        let fallback_start = deadline - Duration::from_secs(2);
        if fallback_start < now + Duration::from_millis(1600) {
            return Ok(None);
        }
        let instance = Uuid::new_v4();
        let spec = json!({
            "sink": endpoint.name,
            "serial": endpoint.serial,
            "graph": instance,
            "request": Uuid::new_v4(),
            "layout": config.layout,
            "gains": config.gains,
        })
        .to_string();
        let command = |action| {
            let mut command = Command::new(helper);
            command.arg(action).arg(&spec);
            command
        };
        let setup_end = now + Duration::from_millis(500);
        match process::output(command("status-surround"), setup_end, cancel) {
            Ok(reply) if reply == b"unavailable\n" => return Ok(None),
            Ok(reply) if reply == b"inactive\n" => {}
            Err(Error::Timeout) => return Ok(None),
            Err(error) => return Err(error),
            _ => return Err(Error::Protocol("Unexpected direct surround status".into())),
        }
        let mut child = process::AudioHelper::spawn(command("start-surround"), setup_end, cancel)?;
        child.wait_ready(setup_end, cancel)?;

        // Let the policy finish attaching to an existing stream. Applications
        // that discover channels from the device still need the export.
        let attach_end = Instant::now() + Duration::from_millis(350);
        while Instant::now() < attach_end {
            child.ensure_live()?;
            match process::output(command("status-surround"), attach_end, cancel) {
                Ok(reply) if reply == b"attached\n" => {
                    child.ensure_live()?;
                    return Ok(Some(Self {
                        endpoint,
                        instance,
                        helper: helper.to_owned(),
                        child,
                        surround: true,
                    }));
                }
                Ok(reply) if reply == b"ready\n" => {
                    thread::sleep(
                        Duration::from_millis(50)
                            .min(attach_end.saturating_duration_since(Instant::now())),
                    );
                }
                Err(Error::Timeout) => break,
                Err(error) => return Err(error),
                _ => return Err(Error::Protocol("Unexpected direct surround status".into())),
            }
        }
        child.release(fallback_start.min(Instant::now() + Duration::from_millis(750)))?;
        Ok(None)
    }

    pub(super) fn endpoint(&self) -> &OutputTarget {
        &self.endpoint
    }

    pub(super) fn update(
        &mut self,
        gains: [f32; 10],
        deadline: Instant,
        cancel: &AtomicBool,
    ) -> Result<()> {
        if self.surround {
            return self.child.update_surround(gains, deadline, cancel);
        }
        self.child.ensure_live()?;
        let reply = process::output(
            command(&self.helper, "set-eq", &self.endpoint, self.instance, gains),
            deadline,
            cancel,
        )?;
        if reply != b"Verified\n" {
            return Err(Error::Protocol("Unexpected in-place EQ readback".into()));
        }
        self.child.ensure_live()
    }

    pub(super) fn tick(&mut self) -> Result<()> {
        self.child.ensure_live()?;
        thread::sleep(Duration::from_millis(10));
        Ok(())
    }

    pub(super) fn close(&mut self, deadline: Instant) -> Result<()> {
        self.child.release(deadline)
    }
}
