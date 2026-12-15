//! Capture ownership and cleanup shared by native V4L2 and scripted tests.
use super::{
    decode::{self, MAX_INPUT_BYTES, PixelFormat, VideoFormat},
    frame::RgbFrame,
};
use crate::error::{Error, Result};
use std::{
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::Instant,
};
use uuid::Uuid;

#[derive(Clone, Copy, Debug)]
pub struct Dequeued {
    pub index: u32,
    pub bytes_used: usize,
    pub error: bool,
}

/// Failed map calls must retain any acquired resource inside the IO owner.
/// A returned slice is valid only while its buffer is dequeued, before queue().
pub trait StreamIo {
    fn negotiate(&mut self) -> Result<VideoFormat>;
    fn request_buffers(&mut self, count: u32) -> Result<u32>;
    fn map_buffer(&mut self, index: u32) -> Result<usize>;
    fn queue(&mut self, index: u32) -> Result<()>;
    fn stream_on(&mut self) -> Result<()>;
    fn next_buffer(&mut self, deadline: Instant, cancel: &AtomicBool) -> Result<Option<Dequeued>>;
    fn buffer(&self, index: u32) -> Result<&[u8]>;
    fn stream_off(&mut self) -> Result<()>;
    fn unmap_buffer(&mut self, index: u32) -> Result<()>;
    fn release_buffers(&mut self) -> Result<()>;
    /// Restore configuration changed by negotiation, after all buffers are freed.
    fn restore_configuration(&mut self) -> Result<()> {
        Ok(())
    }
}

pub struct CaptureEngine<D: StreamIo> {
    io: D,
    format: Option<VideoFormat>,
    mapped: Vec<(u32, usize)>,
    requested: bool,
    queued: bool,
    active: bool,
    session: Uuid,
    sequence: u64,
    cancel: Arc<AtomicBool>,
}
fn invalid(s: &str) -> Error {
    Error::Unavailable(s.into())
}
pub(super) fn preview_start_error(error: Error) -> Error {
    match error {
        Error::Io(ref io) if io.raw_os_error() == Some(libc::EBUSY) => {
            invalid("Camera is busy. Close other apps using it and retry preview.")
        }
        error => error,
    }
}

impl<D: StreamIo> CaptureEngine<D> {
    pub fn start(io: D, session: Uuid, cancel: Arc<AtomicBool>) -> Result<Self> {
        let mut engine = Self {
            io,
            format: None,
            mapped: vec![],
            requested: false,
            queued: false,
            active: false,
            session,
            sequence: 0,
            cancel,
        };
        let init = engine.initialize().map_err(preview_start_error);
        if let Err(error) = init {
            return match engine.finish() {
                Ok(()) => Err(error),
                Err(cleanup) => Err(invalid(&format!(
                    "{error}; capture cleanup pending: {cleanup}"
                ))),
            };
        }
        Ok(engine)
    }
    fn check_cancel(&self) -> Result<()> {
        if self.cancel.load(Ordering::Acquire) {
            Err(std::io::Error::new(
                std::io::ErrorKind::ConnectionAborted,
                "Camera preview cancelled",
            )
            .into())
        } else {
            Ok(())
        }
    }
    fn initialize(&mut self) -> Result<()> {
        if self.session.is_nil() {
            return Err(invalid("Camera preview session is missing"));
        }
        self.check_cancel()?;
        let format = self.io.negotiate()?;
        format.validate()?;
        self.format = Some(format);
        self.check_cancel()?;
        self.requested = true;
        let count = self.io.request_buffers(3)?;
        if !(1..=4).contains(&count) {
            return Err(invalid("Camera returned an unsupported buffer count"));
        }
        for index in 0..count {
            self.check_cancel()?;
            let length = self.io.map_buffer(index)?;
            // Track successful mmap before validating its reported length.
            self.mapped.push((index, length));
            if length == 0
                || length > MAX_INPUT_BYTES
                || (format.pixel_format == PixelFormat::Yuyv && length < format.required_bytes()?)
            {
                return Err(invalid("Camera mapping exceeds supported frame bounds"));
            }
        }
        for index in 0..count {
            self.check_cancel()?;
            // A failed QBUF/STREAMON may still leave buffers queued.
            self.queued = true;
            self.io.queue(index)?;
        }
        self.check_cancel()?;
        self.io.stream_on()?;
        self.active = true;
        Ok(())
    }
    pub fn next_frame(&mut self, deadline: Instant) -> Result<Option<RgbFrame>> {
        if !self.active {
            return Err(invalid("Camera capture is not active"));
        }
        let mut discarded = 0;
        loop {
            if self.cancel.load(Ordering::Acquire) {
                return Ok(None);
            }
            if Instant::now() >= deadline {
                return Err(invalid("Camera frame deadline expired"));
            }
            let Some(buffer) = self.io.next_buffer(deadline, &self.cancel)? else {
                return if self.cancel.load(Ordering::Acquire) {
                    Ok(None)
                } else {
                    Err(invalid("Camera preview stalled"))
                };
            };
            let length = self
                .mapped
                .iter()
                .find(|(i, _)| *i == buffer.index)
                .map(|(_, n)| *n)
                .ok_or_else(|| invalid("Camera returned an unowned buffer index"))?;
            let result = (|| {
                if self.cancel.load(Ordering::Acquire) {
                    return Ok(None);
                }
                if Instant::now() >= deadline {
                    return Err(invalid("Camera frame deadline expired"));
                }
                if buffer.bytes_used > length {
                    return Err(invalid("Camera frame exceeds the mapped buffer"));
                }
                if buffer.error || buffer.bytes_used == 0 {
                    return Ok(None);
                }
                let sequence = self
                    .sequence
                    .checked_add(1)
                    .ok_or_else(|| invalid("Camera sequence exhausted"))?;
                let input = self.io.buffer(buffer.index)?;
                if input.len() != length {
                    return Err(invalid("Camera mapping length changed"));
                }
                match decode::decode_frame(
                    self.format.expect("Initialized capture format"),
                    &input[..buffer.bytes_used],
                    self.session,
                    sequence,
                ) {
                    Ok(frame) => Ok(Some(frame)),
                    Err(decode::FrameDecodeError::Damaged(_)) => Ok(None),
                    Err(decode::FrameDecodeError::Fatal(error)) => Err(error),
                }
            })();
            // Even decode failures must return the owned buffer to the driver.
            self.io.queue(buffer.index)?;
            if self.cancel.load(Ordering::Acquire) {
                return Ok(None);
            }
            if let Some(frame) = result? {
                self.sequence = frame.sequence;
                return Ok(Some(frame));
            }
            if Instant::now() >= deadline {
                return Err(invalid("Camera frame deadline expired"));
            }
            discarded += 1;
            if discarded >= 32 {
                return Err(invalid("Camera returned too many damaged or empty frames"));
            }
        }
    }
    /// Cleanup failures retain the remaining resources for an explicit retry.
    pub fn finish(&mut self) -> Result<()> {
        self.active = false;
        if self.queued {
            self.io.stream_off()?;
            self.queued = false;
        }
        while let Some(&(index, _)) = self.mapped.last() {
            self.io.unmap_buffer(index)?;
            self.mapped.pop();
        }
        if self.requested {
            self.io.release_buffers()?;
            self.requested = false;
        }
        self.io.restore_configuration()?;
        Ok(())
    }
}
impl<D: StreamIo> Drop for CaptureEngine<D> {
    fn drop(&mut self) {
        let _ = self.finish();
    }
}
