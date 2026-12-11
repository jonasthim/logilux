//! Parent-side ownership of the private staged surround helper.
use super::process::AudioHelper;
use crate::error::Result;
use std::{path::Path, process::Command, sync::atomic::AtomicBool, time::Instant};

pub struct StagedSurround(AudioHelper);

impl StagedSurround {
    /// Call from a long-lived audio worker. The helper is restricted to the private fixture.
    pub fn start(
        helper: &Path,
        spec: &str,
        deadline: Instant,
        cancel: &AtomicBool,
    ) -> Result<Self> {
        let mut command = Command::new(helper);
        command.args(["stage-surround", spec]);
        let mut child = AudioHelper::spawn(command, deadline, cancel)?;
        child.wait_ready(deadline, cancel)?;
        Ok(Self(child))
    }

    /// Call after the policy coordinator verifies the staged endpoint's visibility.
    pub fn activate(mut self, deadline: Instant, cancel: &AtomicBool) -> Result<ActiveSurround> {
        self.0.activate_surround(deadline, cancel)?;
        Ok(ActiveSurround(self.0))
    }

    pub fn release(mut self, deadline: Instant) -> Result<()> {
        self.0.release(deadline)
    }
}

pub struct ActiveSurround(AudioHelper);

impl ActiveSurround {
    pub fn ensure_live(&mut self) -> Result<()> {
        self.0.ensure_live()
    }

    pub fn release(mut self, deadline: Instant) -> Result<()> {
        self.0.release(deadline)
    }
}
