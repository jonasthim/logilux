//! Capture-to-parent PCM stays private until a live incoming-route proof exists.
use crate::{
    capture::{CapturePlan, ReadyCapture},
    error::{Error, Result},
};
use std::io::{self, Write};
const MAX_BYTES: usize = 64 * 1024;
pub struct CaptureGate {
    plan: CapturePlan,
    ready: Option<ReadyCapture>,
    failure: Option<String>,
    pending: Vec<u8>,
    preserve_channels: bool,
}
impl CaptureGate {
    pub fn new(plan: CapturePlan) -> Self {
        let preserve_channels = plan.layout().is_surround();
        Self::with_channel_mode(plan, preserve_channels)
    }
    pub fn preserving_channels(plan: CapturePlan) -> Self {
        Self::with_channel_mode(plan, true)
    }
    fn with_channel_mode(plan: CapturePlan, preserve_channels: bool) -> Self {
        Self {
            plan,
            ready: None,
            failure: None,
            pending: Vec::with_capacity(MAX_BYTES),
            preserve_channels,
        }
    }
    fn healthy(&self) -> Result<()> {
        match &self.failure {
            Some(e) => Err(Error::Unavailable(e.clone())),
            None => Ok(()),
        }
    }
    fn latch(&mut self, e: Error) -> Error {
        self.failure = Some(e.to_string());
        self.ready = None;
        self.pending.clear();
        e
    }
    pub fn observe(&mut self, dump: &[u8]) -> Result<()> {
        self.healthy()?;
        let result = if let Some(ready) = &self.ready {
            ready.verify_dump(dump)
        } else {
            self.plan.ready_from_dump(dump).map(|r| self.ready = r)
        };
        result.map_err(|e| self.latch(e))
    }
    /// The owner sets its pipe nonblocking. Each call writes at most once and
    /// retains at most64KiB, including partial words. No samples are clipped.
    pub fn forward(&mut self, input: &[u8], output: &mut impl Write) -> Result<usize> {
        self.healthy()?;
        if self.ready.is_none() {
            return Ok(0);
        }
        let stride = self.plan.layout().frame_bytes();
        if input.len() > MAX_BYTES
            || !input.len().is_multiple_of(stride)
            || input
                .as_chunks::<4>()
                .0
                .iter()
                .any(|w| !f32::from_le_bytes(*w).is_finite())
        {
            return Err(self.latch(Error::Protocol(
                "Capture PCM is oversized, incomplete or nonfinite".into(),
            )));
        }
        let frames = input.len() / stride;
        let downmix = !self.preserve_channels && stride == 8;
        let added = if downmix { frames * 4 } else { input.len() };
        if self.pending.len() + added > MAX_BYTES {
            return Err(self.latch(Error::Unavailable(
                "Capture output is not accepting audio".into(),
            )));
        }
        if downmix {
            for f in input.as_chunks::<8>().0 {
                let l = f32::from_le_bytes(f[..4].try_into().unwrap());
                let r = f32::from_le_bytes(f[4..].try_into().unwrap());
                // Use one final rounding and avoid overflow when finite channels have
                // headroom near f32::MAX. Identical subnormal inputs remain representable.
                let mono = ((f64::from(l) + f64::from(r)) * 0.5) as f32;
                self.pending.extend_from_slice(&mono.to_le_bytes());
            }
        } else {
            self.pending.extend_from_slice(input);
        }
        if !self.pending.is_empty() {
            match output.write(&self.pending) {
                Ok(0) => return Err(self.latch(Error::Unavailable("Capture output closed".into()))),
                Ok(n) if n <= self.pending.len() => {
                    self.pending.drain(..n);
                }
                Ok(_) => {
                    return Err(self.latch(Error::Protocol(
                        "Capture writer returned an invalid size".into(),
                    )));
                }
                Err(e)
                    if matches!(
                        e.kind(),
                        io::ErrorKind::WouldBlock | io::ErrorKind::Interrupted
                    ) => {}
                Err(e) => return Err(self.latch(e.into())),
            }
        }
        Ok(frames)
    }
}
