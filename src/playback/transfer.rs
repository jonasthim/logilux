//! Bounded nonblocking transfer from the virtual sink to its playback child.
use super::{PlaybackMix, export::InputLayout, processor::StereoEqStream, spatial::SurroundStream};
use crate::error::{Error, Result};
use std::{
    io::{self, Read, Write},
    os::fd::AsRawFd,
    sync::atomic::{AtomicBool, Ordering},
    time::Duration,
};

#[derive(Default)]
pub(super) struct Progress {
    pub(super) frames: u64,
    pub(super) peak: f32,
}
pub(super) struct PlaybackTransfer {
    processor: StereoEqStream,
    surround: Option<SurroundStream>,
    pending: Vec<u8>,
    written: usize,
}
fn ready(fd: i32, events: i16, cancel: &AtomicBool) -> Result<bool> {
    if cancel.load(Ordering::Acquire) {
        return Ok(false);
    }
    let mut poll = libc::pollfd {
        fd,
        events,
        revents: 0,
    };
    // SAFETY: the caller keeps the owned descriptor open for this bounded poll.
    if unsafe { libc::poll(&mut poll, 1, Duration::from_millis(10).as_millis() as i32) } < 0 {
        let error = io::Error::last_os_error();
        if error.kind() == io::ErrorKind::Interrupted {
            return Ok(false);
        }
        return Err(error.into());
    }
    if cancel.load(Ordering::Acquire) {
        return Ok(false);
    }
    if poll.revents & (libc::POLLHUP | libc::POLLERR | libc::POLLNVAL) != 0 {
        return Err(Error::Unavailable(
            "Playback audio stream disconnected".into(),
        ));
    }
    Ok(poll.revents & events != 0)
}
impl PlaybackTransfer {
    pub(super) fn new(layout: InputLayout, mix: impl Into<PlaybackMix>) -> Result<Self> {
        let mix = mix.into();
        mix.validate()?;
        let mut surround = SurroundStream::for_layout(layout);
        if let Some(renderer) = &mut surround {
            renderer.set_mix(mix.levels, mix.room)?;
        }
        Ok(Self {
            processor: if surround.is_some() {
                StereoEqStream::new(mix.gains)?
            } else {
                StereoEqStream::with_presentation(mix.gains, mix.stereo_presentation)?
            },
            surround,
            pending: Vec::new(),
            written: 0,
        })
    }
    pub(super) fn update(&mut self, mix: impl Into<PlaybackMix>) -> Result<()> {
        let mix = mix.into();
        mix.validate()?;
        self.processor.update(mix.gains)?;
        self.processor.set_presentation(mix.stereo_presentation);
        if let Some(renderer) = &mut self.surround {
            renderer.set_mix(mix.levels, mix.room)?;
        }
        Ok(())
    }
    /// Both descriptors must be owned and nonblocking. Queue at most one8KiB
    /// processed block; cancellation is checked before each I/O and after poll.
    pub(super) fn tick(
        &mut self,
        input: &mut (impl Read + AsRawFd),
        output: &mut (impl Write + AsRawFd),
        cancel: &AtomicBool,
    ) -> Result<Progress> {
        if self.pending.is_empty() {
            if !ready(input.as_raw_fd(), libc::POLLIN, cancel)? {
                return Ok(Progress::default());
            }
            let mut bytes = [0u8; 8192];
            match input.read(&mut bytes) {
                Ok(0) => return Err(Error::Unavailable("Playback input closed".into())),
                Ok(count) => {
                    self.pending = if let Some(surround) = &mut self.surround {
                        let stereo = surround.process_pcm(&bytes[..count])?;
                        self.processor.process_pcm(&stereo)?
                    } else {
                        self.processor.process_pcm(&bytes[..count])?
                    };
                    self.written = 0;
                }
                Err(e)
                    if matches!(
                        e.kind(),
                        io::ErrorKind::WouldBlock | io::ErrorKind::Interrupted
                    ) => {}
                Err(e) => return Err(e.into()),
            }
            return Ok(Progress::default());
        }
        if !ready(output.as_raw_fd(), libc::POLLOUT, cancel)? {
            return Ok(Progress::default());
        }
        match output.write(&self.pending[self.written..]) {
            Ok(0) => return Err(Error::Unavailable("Playback output closed".into())),
            Ok(count) => self.written += count,
            Err(e)
                if matches!(
                    e.kind(),
                    io::ErrorKind::WouldBlock | io::ErrorKind::Interrupted
                ) => {}
            Err(e) => return Err(e.into()),
        }
        if self.written < self.pending.len() {
            return Ok(Progress::default());
        }
        let peak = self
            .pending
            .as_chunks::<4>()
            .0
            .iter()
            .map(|b| f32::from_le_bytes(*b).abs())
            .fold(0., f32::max);
        let progress = Progress {
            frames: (self.pending.len() / 8) as u64,
            peak,
        };
        self.pending.clear();
        self.written = 0;
        Ok(progress)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        io::{Read, Write},
        os::unix::net::UnixStream,
        time::Instant,
    };
    fn endpoints() -> (UnixStream, UnixStream) {
        let (a, b) = UnixStream::pair().unwrap();
        a.set_nonblocking(true).unwrap();
        b.set_nonblocking(true).unwrap();
        (a, b)
    }
    // Dropping fragments or claiming frames before full output would corrupt Flat.
    #[test]
    fn fragmented_stereo_is_transferred_exactly_with_complete_frame_accounting() {
        let (mut input, mut producer) = endpoints();
        let (mut output, mut consumer) = endpoints();
        let mut pump = PlaybackTransfer::new(InputLayout::Stereo, [0.; 10]).unwrap();
        let bytes: Vec<u8> = [0.25f32, -0.5, -0., 2., 0.125, -0.25]
            .into_iter()
            .flat_map(f32::to_le_bytes)
            .collect();
        let stop = AtomicBool::new(false);
        let mut frames = 0;
        let mut peak = 0f32;
        let mut received = Vec::new();
        for chunk in bytes.chunks(5) {
            producer.write_all(chunk).unwrap();
            for _ in 0..3 {
                let progress = pump.tick(&mut input, &mut output, &stop).unwrap();
                frames += progress.frames;
                peak = peak.max(progress.peak);
                let mut buffer = [0; 256];
                if let Ok(n) = consumer.read(&mut buffer) {
                    received.extend_from_slice(&buffer[..n]);
                }
            }
        }
        assert_eq!(received, bytes);
        assert_eq!(frames, 3);
        assert_eq!(peak, 2.);
    }
    // A blocking descriptor operation would hang Stop despite the cancellation flag.
    #[test]
    fn blocked_input_and_output_return_to_cancellation_without_waiting_for_audio() {
        let (mut input, mut producer) = endpoints();
        let (mut output, _consumer) = endpoints();
        let stop = AtomicBool::new(false);
        let mut pump = PlaybackTransfer::new(InputLayout::Stereo, [0.; 10]).unwrap();
        let now = Instant::now();
        assert_eq!(pump.tick(&mut input, &mut output, &stop).unwrap().frames, 0);
        assert!(now.elapsed() < Duration::from_millis(100));
        let block = [0u8; 8192];
        loop {
            match output.write(&block) {
                Ok(_) => {}
                Err(e) if e.kind() == io::ErrorKind::WouldBlock => break,
                Err(e) => panic!("{e}"),
            }
        }
        producer.write_all(&block).unwrap();
        pump.tick(&mut input, &mut output, &stop).unwrap();
        let now = Instant::now();
        assert_eq!(pump.tick(&mut input, &mut output, &stop).unwrap().frames, 0);
        assert!(now.elapsed() < Duration::from_millis(100));
        stop.store(true, Ordering::Release);
        let now = Instant::now();
        assert_eq!(pump.tick(&mut input, &mut output, &stop).unwrap().frames, 0);
        assert!(now.elapsed() < Duration::from_millis(100));
    }
    // Invalid floats / rejected edits must not leak PCM or replace the active EQ.
    #[test]
    fn invalid_pcm_and_gain_updates_do_not_emit_or_replace_the_valid_configuration() {
        let (mut input, mut producer) = endpoints();
        let (mut output, mut consumer) = endpoints();
        let mut pump = PlaybackTransfer::new(InputLayout::Stereo, [0.; 10]).unwrap();
        let stop = AtomicBool::new(false);
        assert!(pump.update([f32::NAN; 10]).is_err());
        producer.write_all(&f32::NAN.to_le_bytes()).unwrap();
        assert!(pump.tick(&mut input, &mut output, &stop).is_err());
        let mut buffer = [0; 64];
        assert_eq!(
            consumer.read(&mut buffer).unwrap_err().kind(),
            io::ErrorKind::WouldBlock
        );
        producer.write_all(&[0; 8]).unwrap();
        pump.tick(&mut input, &mut output, &stop).unwrap();
        let progress = pump.tick(&mut input, &mut output, &stop).unwrap();
        assert_eq!(progress.frames, 1);
        assert_eq!(consumer.read(&mut buffer).unwrap(), 8);
        assert_eq!(&buffer[..8], &[0; 8]);
    }
    // Buffered samples must not turn a dead child into successful output.
    #[test]
    fn closed_output_rejects_pending_pcm_before_reporting_frames() {
        let (mut input, mut producer) = endpoints();
        let (mut output, consumer) = endpoints();
        let mut pump = PlaybackTransfer::new(InputLayout::Stereo, [0.; 10]).unwrap();
        let stop = AtomicBool::new(false);
        producer.write_all(&[0; 8]).unwrap();
        assert_eq!(pump.tick(&mut input, &mut output, &stop).unwrap().frames, 0);
        drop(consumer);
        // Other parallel tests may be between fork and exec. CLOEXEC does not
        // retire their inherited peer until exec, so establish actual closure.
        let deadline = Instant::now() + Duration::from_secs(2);
        loop {
            let mut state = libc::pollfd {
                fd: output.as_raw_fd(),
                events: libc::POLLOUT,
                revents: 0,
            };
            // SAFETY: this test owns the live output socket throughout the poll.
            let rc = unsafe { libc::poll(&mut state, 1, 1) };
            assert!(rc >= 0);
            if state.revents & (libc::POLLHUP | libc::POLLERR) != 0 {
                break;
            }
            assert!(Instant::now() < deadline, "Output peer was not closed");
            std::thread::yield_now();
        }
        assert!(pump.tick(&mut input, &mut output, &stop).is_err());
    }
}
