//! SPA clock.rate is seconds per position/duration unit. The raw client runs
//! at48kHz; explicit RateMatch requests take precedence over the clock fallback.
use logilux::error::{Error, Result};
use std::time::{Duration, Instant};

/// A link may remain while its recorder pauses, and old stream states can stay
/// STREAMING without callbacks. Only recent process demand grants a live window.
pub fn source_quantum(
    tick: Option<(Instant, usize)>,
    consumers: bool,
    now: Instant,
) -> Option<usize> {
    let (at, frames) = tick?;
    if !consumers || !(1..=16384).contains(&frames) || now < at {
        return None;
    }
    let span = Duration::from_nanos(frames as u64 * 2 * 1_000_000_000 / 48000)
        .max(Duration::from_millis(20));
    (now.duration_since(at) <= span).then_some(frames)
}
#[derive(Clone, Copy)]
pub struct Clock {
    pub duration: u64,
    pub num: u32,
    pub denom: u32,
}
#[derive(Default)]
pub struct FrameScheduler {
    rate: Option<(u32, u32)>,
    fraction: u128,
}
impl FrameScheduler {
    pub fn frames(
        &mut self,
        capacity: u32,
        frame_bytes: u32,
        requested: Option<u32>,
        clock: Option<Clock>,
    ) -> Result<usize> {
        let (frames, rate, fraction) = if let Some(requested) = requested.filter(|&n| n > 0) {
            (u128::from(requested), None, 0)
        } else if let Some(clock) = clock.filter(|c| c.duration > 0 && c.num > 0 && c.denom > 0) {
            let rate = Some((clock.num, clock.denom));
            let remainder = if self.rate == rate { self.fraction } else { 0 };
            let total = u128::from(clock.duration) * 48000 * u128::from(clock.num) + remainder;
            (
                total / u128::from(clock.denom),
                rate,
                total % u128::from(clock.denom),
            )
        } else {
            (0, None, 0)
        };
        if !matches!(frame_bytes, 4 | 8) || frames > u128::from(capacity.min(65536) / frame_bytes) {
            return Err(Error::Unavailable(
                "Native audio frame demand exceeds buffer/64 KiB limits".into(),
            ));
        }
        self.rate = rate;
        self.fraction = fraction;
        Ok(frames as usize)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn idle_or_stale_callbacks_do_not_keep_a_large_live_window() {
        let now = Instant::now();
        assert_eq!(source_quantum(Some((now, 1024)), false, now), None);
        assert_eq!(source_quantum(None, true, now), None);
        assert_eq!(
            source_quantum(Some((now, 1024)), true, now + Duration::from_millis(40)),
            Some(1024)
        );
        assert_eq!(
            source_quantum(Some((now, 1024)), true, now + Duration::from_millis(44)),
            None
        );
        assert_eq!(
            source_quantum(Some((now, 256)), true, now + Duration::from_millis(19)),
            Some(256)
        );
        assert_eq!(
            source_quantum(Some((now, 256)), true, now + Duration::from_millis(21)),
            None
        );
        assert_eq!(source_quantum(Some((now, usize::MAX)), true, now), None);
    }
    #[test]
    fn mono_quantum_uses_four_bytes_per_frame_and_keeps_the_byte_bound() {
        let mut scheduler = FrameScheduler::default();
        assert_eq!(
            scheduler.frames(65536, 4, Some(16384), None).unwrap(),
            16384
        );
        assert!(scheduler.frames(65536, 4, Some(16385), None).is_err());
        assert!(scheduler.frames(1024, 4, Some(257), None).is_err());
        assert!(scheduler.frames(65536, 0, Some(1), None).is_err());
    }
    #[test]
    fn observed_old_capacity_is_not_the_requested_quantum() {
        let mut scheduler = FrameScheduler::default();
        assert_eq!(
            scheduler
                .frames(
                    131072,
                    8,
                    Some(0),
                    Some(Clock {
                        duration: 256,
                        num: 1,
                        denom: 48000
                    })
                )
                .unwrap(),
            256
        );
    }
    #[test]
    fn explicit_rate_match_has_precedence_and_zero_means_use_clock() {
        let mut scheduler = FrameScheduler::default();
        let clock = Some(Clock {
            duration: 256,
            num: 1,
            denom: 48000,
        });
        assert_eq!(scheduler.frames(131072, 8, Some(512), clock).unwrap(), 512);
        assert_eq!(scheduler.frames(131072, 8, Some(0), clock).unwrap(), 256);
    }
    #[test]
    fn fractional_fallback_has_no_long_term_frame_drift() {
        let mut scheduler = FrameScheduler::default();
        let frames: usize = (0..441)
            .map(|_| {
                scheduler
                    .frames(
                        131072,
                        8,
                        None,
                        Some(Clock {
                            duration: 100,
                            num: 1,
                            denom: 44100,
                        }),
                    )
                    .unwrap()
            })
            .sum();
        assert_eq!(frames, 48000);
        assert_eq!(
            scheduler
                .frames(
                    131072,
                    8,
                    None,
                    Some(Clock {
                        duration: 960,
                        num: 1,
                        denom: 96000
                    })
                )
                .unwrap(),
            480
        );
    }
    #[test]
    fn missing_initial_clock_does_not_invent_a_read_demand() {
        let mut scheduler = FrameScheduler::default();
        assert_eq!(scheduler.frames(131072, 8, Some(0), None).unwrap(), 0);
        for clock in [
            Clock {
                duration: 0,
                num: 1,
                denom: 48000,
            },
            Clock {
                duration: 256,
                num: 0,
                denom: 48000,
            },
            Clock {
                duration: 256,
                num: 1,
                denom: 0,
            },
        ] {
            assert_eq!(scheduler.frames(131072, 8, None, Some(clock)).unwrap(), 0);
        }
    }
    #[test]
    fn demands_must_fit_both_mapped_capacity_and_the_processing_bound() {
        let mut scheduler = FrameScheduler::default();
        assert!(scheduler.frames(2048, 8, Some(512), None).is_err());
        assert!(scheduler.frames(131072, 8, Some(8193), None).is_err());
        assert!(
            scheduler
                .frames(
                    u32::MAX,
                    8,
                    None,
                    Some(Clock {
                        duration: u64::MAX,
                        num: u32::MAX,
                        denom: 1
                    })
                )
                .is_err()
        );
        assert_eq!(scheduler.frames(65536, 8, Some(8192), None).unwrap(), 8192);
    }
}
