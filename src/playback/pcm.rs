//! Bounded raw PCM admission for the native transport under construction.
//! Observe every graph mutation on the same thread as render; an invalidated
//! proof stays closed. This component does not start a helper or read a device.
use super::links::{ReadyRoute, RoutePlan};
use crate::error::{Error, Result};
use std::io::{self, Read};

const MAX_BYTES: usize = 64 * 1024;
#[derive(Debug)]
pub struct Rendered {
    pub input_frames: usize,
    pub end: bool,
}
pub struct PcmGate {
    plan: RoutePlan,
    ready: Option<ReadyRoute>,
    failure: Option<String>,
    ended: bool,
    buffer: Vec<u8>,
    tail: usize,
}
impl PcmGate {
    pub fn new(plan: RoutePlan) -> Self {
        Self {
            plan,
            ready: None,
            failure: None,
            ended: false,
            buffer: vec![0; MAX_BYTES],
            tail: 0,
        }
    }
    pub fn is_ready(&self) -> bool {
        self.ready.is_some() && self.failure.is_none() && !self.ended
    }
    fn latch(&mut self, error: Error) -> Error {
        self.failure = Some(error.to_string());
        self.ready = None;
        error
    }
    fn failure(&self) -> Result<()> {
        if let Some(message) = &self.failure {
            Err(Error::Unavailable(message.clone()))
        } else {
            Ok(())
        }
    }
    pub fn observe(&mut self, dump: &[u8]) -> Result<()> {
        self.failure()?;
        if self.ended {
            return Err(Error::Unavailable("Playback PCM input has ended".into()));
        }
        let result = if let Some(ready) = &self.ready {
            ready.verify_dump(dump)
        } else {
            self.plan
                .ready_from_dump(dump)
                .map(|ready| self.ready = ready)
        };
        result.map_err(|error| self.latch(error))
    }
    /// One nonblocking read at most, with at most seven retained partial bytes.
    /// The caller must set its pipe descriptor nonblocking before using render.
    /// Silence keeps an unlinked/pending graph clockable without consuming PCM.
    pub fn render(&mut self, input: &mut impl Read, output: &mut [u8]) -> Result<Rendered> {
        output.fill(0);
        self.failure()?;
        if output.len() > MAX_BYTES || !output.len().is_multiple_of(8) {
            let error = Error::Protocol(
                "Playback buffer must contain at most 64 KiB of stereo frames".into(),
            );
            return Err(self.latch(error));
        }
        if self.ended || self.ready.is_none() || output.is_empty() {
            return Ok(Rendered {
                input_frames: 0,
                end: self.ended,
            });
        }
        let available = output.len() - self.tail;
        let count = match input.read(&mut self.buffer[self.tail..output.len()]) {
            Ok(count) if count <= available => count,
            Ok(_) => {
                return Err(self.latch(Error::Protocol(
                    "Playback reader returned an invalid size".into(),
                )));
            }
            Err(error)
                if matches!(
                    error.kind(),
                    io::ErrorKind::WouldBlock | io::ErrorKind::Interrupted
                ) =>
            {
                return Ok(Rendered {
                    input_frames: 0,
                    end: false,
                });
            }
            Err(error) => return Err(self.latch(error.into())),
        };
        if count == 0 {
            if self.tail != 0 {
                return Err(self.latch(Error::Protocol(
                    "Playback PCM ended within a stereo frame".into(),
                )));
            }
            self.ended = true;
            self.ready = None;
            return Ok(Rendered {
                input_frames: 0,
                end: true,
            });
        }
        let total = self.tail + count;
        let complete = total / 8 * 8;
        if self.buffer[..complete]
            .as_chunks::<4>()
            .0
            .iter()
            .any(|&word| !f32::from_le_bytes(word).is_finite())
        {
            return Err(self.latch(Error::Protocol(
                "Playback PCM contains a nonfinite sample".into(),
            )));
        }
        output[..complete].copy_from_slice(&self.buffer[..complete]);
        self.buffer.copy_within(complete..total, 0);
        self.tail = total - complete;
        Ok(Rendered {
            input_frames: complete / 8,
            end: false,
        })
    }
}
