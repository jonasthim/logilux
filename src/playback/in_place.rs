//! Service-owned lifetime of a verified in-place PipeWire playback graph.
use super::{EQ_POLICY, process, target::OutputTarget};
use crate::error::{Error, Result};
use serde_json::json;
use std::{
    path::{Path, PathBuf},
    process::Command,
    sync::atomic::{AtomicBool, Ordering},
    thread,
    time::{Duration, Instant},
};
use uuid::Uuid;

pub(super) struct InPlaceRoute {
    endpoint: OutputTarget,
    instance: Uuid,
    helper: PathBuf,
    child: process::PlaybackChild,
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
        gains: [f32; 10],
        deadline: Instant,
        cancel: &AtomicBool,
    ) -> Result<Option<Self>> {
        let instance = Uuid::new_v4();
        let reply = process::output(
            command(helper, "probe-eq", &endpoint, instance, gains),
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
        let mut child = process::PlaybackChild::spawn(
            command(helper, "start-eq", &endpoint, instance, gains),
            deadline,
            cancel,
        )?;
        while !child.is_ready()? {
            if cancel.load(Ordering::Acquire) {
                return Err(Error::Unavailable("Playback setup cancelled".into()));
            }
            if Instant::now() >= deadline {
                return Err(Error::Timeout);
            }
            thread::sleep(Duration::from_millis(5));
        }
        Ok(Some(Self {
            endpoint,
            instance,
            helper: helper.to_owned(),
            child,
        }))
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
