use logilux::{
    camera::{
        capture::{CaptureEngine, Dequeued, StreamIo},
        decode::{
            ColorEncoding, ColorRange, MAX_INPUT_AXIS, MAX_INPUT_BYTES, PixelFormat, VideoFormat,
        },
    },
    error::{Error, Result},
};
use std::{
    collections::VecDeque,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};
use uuid::Uuid;

struct State {
    events: Vec<String>,
    fail: Option<String>,
    format: VideoFormat,
    count: u32,
    length: usize,
    dequeued: Option<Dequeued>,
    frames: VecDeque<Dequeued>,
    deadlines: Vec<Instant>,
    cancel_on_read: Option<Arc<AtomicBool>>,
    cancel_on_queue: Option<Arc<AtomicBool>>,
}
#[derive(Clone)]
struct Script(Arc<Mutex<State>>, [Arc<[u8]>; 2]);
impl Script {
    fn new() -> Self {
        Self(
            Arc::new(Mutex::new(State {
                events: vec![],
                fail: None,
                format: VideoFormat {
                    width: 2,
                    height: 1,
                    stride: 4,
                    pixel_format: PixelFormat::Yuyv,
                    encoding: ColorEncoding::Bt601,
                    range: ColorRange::Limited,
                },
                count: 2,
                length: 4,
                cancel_on_read: None,
                cancel_on_queue: None,
                frames: VecDeque::new(),
                deadlines: vec![],
                dequeued: Some(Dequeued {
                    index: 0,
                    bytes_used: 4,
                    error: false,
                }),
            })),
            [
                Arc::from([16, 128, 235, 128]),
                Arc::from([16, 128, 235, 128]),
            ],
        )
    }
    fn with_mjpeg(mut self) -> Self {
        let mut bytes = Vec::new();
        image::codecs::jpeg::JpegEncoder::new(&mut bytes)
            .encode(&[128; 8 * 8 * 3], 8, 8, image::ExtendedColorType::Rgb8)
            .unwrap();
        {
            let mut state = self.0.lock().unwrap();
            state.format.width = 8;
            state.format.height = 8;
            state.format.stride = 0;
            state.format.pixel_format = PixelFormat::Mjpeg;
            state.length = bytes.len();
            state.dequeued.as_mut().unwrap().bytes_used = bytes.len();
        }
        let payload: Arc<[u8]> = bytes.into();
        self.1 = [payload.clone(), payload];
        self
    }
    fn with_alternate_jpeg(mut self, width: u32) -> (Self, Dequeued) {
        let mut alternate = Vec::new();
        let pixels = vec![64; width as usize * 8 * 3];
        image::codecs::jpeg::JpegEncoder::new(&mut alternate)
            .encode(&pixels, width, 8, image::ExtendedColorType::Rgb8)
            .unwrap();
        let frame = Dequeued {
            index: 1,
            bytes_used: alternate.len(),
            error: false,
        };
        let mut good = self.1[0].to_vec();
        let length = good.len().max(alternate.len());
        good.resize(length, 0);
        alternate.resize(length, 0);
        self.1 = [good.into(), alternate.into()];
        self.0.lock().unwrap().length = length;
        (self, frame)
    }
    fn event(&self, event: String) -> Result<()> {
        let mut s = self.0.lock().unwrap();
        s.events.push(event.clone());
        if s.fail.as_deref() == Some(&event) {
            return Err(Error::Unavailable(format!("scripted {event}")));
        }
        Ok(())
    }
    fn events(&self) -> Vec<String> {
        self.0.lock().unwrap().events.clone()
    }
}
impl StreamIo for Script {
    fn negotiate(&mut self) -> Result<VideoFormat> {
        self.event("negotiate".into())?;
        Ok(self.0.lock().unwrap().format)
    }
    fn request_buffers(&mut self, count: u32) -> Result<u32> {
        self.event(format!("request:{count}"))?;
        Ok(self.0.lock().unwrap().count)
    }
    fn map_buffer(&mut self, index: u32) -> Result<usize> {
        self.event(format!("map:{index}"))?;
        Ok(self.0.lock().unwrap().length)
    }
    fn queue(&mut self, index: u32) -> Result<()> {
        self.event(format!("queue:{index}"))?;
        if let Some(flag) = &self.0.lock().unwrap().cancel_on_queue {
            flag.store(true, Ordering::Release);
        }
        Ok(())
    }
    fn stream_on(&mut self) -> Result<()> {
        self.event("on".into())
    }
    fn next_buffer(&mut self, deadline: Instant, _cancel: &AtomicBool) -> Result<Option<Dequeued>> {
        self.event("next".into())?;
        let mut state = self.0.lock().unwrap();
        state.deadlines.push(deadline);
        Ok(state.frames.pop_front().or(state.dequeued))
    }
    fn buffer(&self, index: u32) -> Result<&[u8]> {
        self.event(format!("read:{index}"))?;
        if let Some(flag) = &self.0.lock().unwrap().cancel_on_read {
            flag.store(true, Ordering::Release);
        }
        Ok(&self.1[index as usize])
    }
    fn stream_off(&mut self) -> Result<()> {
        self.event("off".into())
    }
    fn unmap_buffer(&mut self, index: u32) -> Result<()> {
        self.event(format!("unmap:{index}"))
    }
    fn release_buffers(&mut self) -> Result<()> {
        self.event("release".into())
    }
}
fn start(io: Script) -> Result<CaptureEngine<Script>> {
    CaptureEngine::start(io, Uuid::from_u128(42), Arc::new(AtomicBool::new(false)))
}
fn deadline() -> Instant {
    Instant::now() + Duration::from_secs(1)
}
#[test]
fn transient_flagged_and_empty_frames_requeue_until_a_valid_frame() {
    let io = Script::new();
    let mut engine = start(io.clone()).unwrap();
    io.0.lock().unwrap().frames = VecDeque::from([
        Dequeued {
            index: 0,
            bytes_used: 4,
            error: true,
        },
        Dequeued {
            index: 0,
            bytes_used: 0,
            error: false,
        },
        Dequeued {
            index: 0,
            bytes_used: 4,
            error: false,
        },
    ]);
    let original_deadline = deadline();
    let frame = engine.next_frame(original_deadline).unwrap().unwrap();
    assert_eq!(frame.sequence, 1);
    assert_eq!(frame.rgb, [0, 0, 0, 255, 255, 255]);
    assert!(
        io.events().ends_with(
            &[
                "next", "queue:0", "next", "queue:0", "next", "read:0", "queue:0"
            ]
            .map(str::to_owned)
        )
    );
    assert_eq!(io.0.lock().unwrap().deadlines, [original_deadline; 3]);
    assert_eq!(engine.next_frame(deadline()).unwrap().unwrap().sequence, 2);
}
#[test]
fn unflagged_truncated_payloads_keep_the_same_session_and_sequence() {
    for io in [Script::new(), Script::new().with_mjpeg()] {
        let mut engine = start(io.clone()).unwrap();
        let mut state = io.0.lock().unwrap();
        let good = state.dequeued.unwrap();
        let short = Dequeued {
            bytes_used: good.bytes_used - 1,
            ..good
        };
        state.frames = VecDeque::from([good, short, good]);
        drop(state);

        let first = engine.next_frame(deadline()).unwrap().unwrap();
        let original_deadline = deadline();
        let second = engine.next_frame(original_deadline).unwrap().unwrap();
        assert_eq!(first.rgb, second.rgb);
        assert_eq!(first.session_id, second.session_id);
        assert_eq!((first.sequence, second.sequence), (1, 2));
        assert!(io.events().ends_with(
            &["next", "read:0", "queue:0", "next", "read:0", "queue:0"].map(str::to_owned)
        ));
        assert_eq!(io.0.lock().unwrap().deadlines[1..], [original_deadline; 2]);
    }
}

#[test]
fn flagged_frames_and_invalid_payloads_share_the_discard_limit() {
    let io = Script::new().with_mjpeg();
    let mut engine = start(io.clone()).unwrap();
    let mut state = io.0.lock().unwrap();
    let good = state.dequeued.unwrap();
    state.frames = VecDeque::from(vec![
        Dequeued {
            error: true,
            ..good
        };
        31
    ]);
    state.frames.push_back(Dequeued {
        bytes_used: good.bytes_used - 1,
        ..good
    });
    drop(state);

    let error = engine.next_frame(deadline()).unwrap_err();
    assert!(
        error
            .to_string()
            .contains("too many damaged or empty frames"),
        "{error}"
    );
    assert_eq!(io.events().iter().filter(|e| *e == "next").count(), 32);
    assert_eq!(io.events().iter().filter(|e| *e == "read:0").count(), 1);
    assert_eq!(io.events().last().unwrap(), "queue:0");
    assert_eq!(engine.next_frame(deadline()).unwrap().unwrap().sequence, 1);
}

#[test]
fn sustained_jpeg_dimension_mismatches_exhaust_the_discard_limit() {
    let io = Script::new().with_mjpeg();
    io.0.lock().unwrap().format.width = 10;
    let mut engine = start(io.clone()).unwrap();
    let error = engine.next_frame(deadline()).unwrap_err();
    assert!(
        error
            .to_string()
            .contains("too many damaged or empty frames")
    );
    assert_eq!(io.events().iter().filter(|e| *e == "next").count(), 32);
    assert_eq!(io.events().last().unwrap(), "queue:0");
}

#[test]
fn jpeg_at_the_old_resolution_does_not_end_preview() {
    let (io, stale) = Script::new().with_mjpeg().with_alternate_jpeg(16);
    let mut engine = start(io.clone()).unwrap();

    let first = engine.next_frame(deadline()).unwrap().unwrap();
    io.0.lock().unwrap().frames.push_back(stale);
    let second = engine.next_frame(deadline()).unwrap().unwrap();
    assert_eq!((second.width, second.height), (8, 8));
    assert_eq!(first.rgb, second.rgb);
    assert_eq!(first.session_id, second.session_id);
    assert_eq!((first.sequence, second.sequence), (1, 2));
    assert!(
        io.events().ends_with(
            &["next", "read:1", "queue:1", "next", "read:0", "queue:0"].map(str::to_owned)
        )
    );
}

#[test]
fn jpeg_beyond_the_axis_limit_ends_capture_without_trying_the_next_buffer() {
    let (io, oversized) = Script::new()
        .with_mjpeg()
        .with_alternate_jpeg(MAX_INPUT_AXIS + 1);
    io.0.lock().unwrap().frames.push_back(oversized);
    let mut engine = start(io.clone()).unwrap();

    let error = engine.next_frame(deadline()).unwrap_err();
    assert!(
        error
            .to_string()
            .contains("dimensions exceed preview input limits"),
        "{error}"
    );
    let events = io.events();
    assert_eq!(events.iter().filter(|event| *event == "next").count(), 1);
    assert!(events.ends_with(&["next", "read:1", "queue:1"].map(str::to_owned)));
}

#[test]
fn consecutive_bad_frames_are_bounded_without_reading_payloads() {
    let io = Script::new();
    let mut engine = start(io.clone()).unwrap();
    io.0.lock().unwrap().dequeued = Some(Dequeued {
        index: 0,
        bytes_used: 4,
        error: true,
    });
    assert!(engine.next_frame(deadline()).is_err());
    assert_eq!(io.events().iter().filter(|e| *e == "next").count(), 32);
    assert_eq!(io.events().iter().filter(|e| *e == "queue:0").count(), 33);
    assert!(!io.events().iter().any(|e| e.starts_with("read:")));
}
#[test]
fn recovery_budget_resets_after_each_valid_frame() {
    let io = Script::new();
    let mut engine = start(io.clone()).unwrap();
    for sequence in [1, 2] {
        let mut frames = VecDeque::from(vec![
            Dequeued {
                index: 0,
                bytes_used: 4,
                error: true
            };
            31
        ]);
        frames.push_back(Dequeued {
            index: 0,
            bytes_used: 4,
            error: false,
        });
        io.0.lock().unwrap().frames = frames;
        assert_eq!(
            engine.next_frame(deadline()).unwrap().unwrap().sequence,
            sequence
        );
    }
}
#[test]
fn recovery_cancellation_requeues_once_and_stops() {
    let io = Script::new();
    let cancel = Arc::new(AtomicBool::new(false));
    let mut engine = CaptureEngine::start(io.clone(), Uuid::from_u128(42), cancel.clone()).unwrap();
    {
        let mut state = io.0.lock().unwrap();
        state.dequeued = Some(Dequeued {
            index: 0,
            bytes_used: 4,
            error: true,
        });
        state.cancel_on_queue = Some(cancel);
    }
    assert!(engine.next_frame(deadline()).unwrap().is_none());
    assert!(io.events().ends_with(&["next".into(), "queue:0".into()]));
    assert_eq!(io.events().iter().filter(|e| *e == "next").count(), 1);
    assert!(!io.events().iter().any(|e| e.starts_with("read:")));
}
#[test]
fn oversized_flagged_frame_is_fatal() {
    let io = Script::new();
    let mut engine = start(io.clone()).unwrap();
    io.0.lock().unwrap().dequeued = Some(Dequeued {
        index: 0,
        bytes_used: 5,
        error: true,
    });
    assert!(engine.next_frame(deadline()).is_err());
    assert_eq!(io.events().iter().filter(|e| *e == "next").count(), 1);
    assert_eq!(io.events().last().unwrap(), "queue:0");
    assert!(!io.events().iter().any(|e| e.starts_with("read:")));
}
#[test]
fn failed_requeue_does_not_retry() {
    let io = Script::new();
    let mut engine = start(io.clone()).unwrap();
    {
        let mut state = io.0.lock().unwrap();
        state.dequeued = Some(Dequeued {
            index: 0,
            bytes_used: 4,
            error: true,
        });
        state.fail = Some("queue:0".into());
    }
    assert!(
        engine
            .next_frame(deadline())
            .unwrap_err()
            .to_string()
            .contains("scripted queue:0")
    );
    assert_eq!(io.events().iter().filter(|e| *e == "next").count(), 1);
}

#[test]
fn cancellation_during_decode_requeues_but_does_not_confirm_a_frame() {
    let io = Script::new();
    let flag = Arc::new(AtomicBool::new(false));
    let mut engine = CaptureEngine::start(io.clone(), Uuid::from_u128(42), flag.clone()).unwrap();
    io.0.lock().unwrap().cancel_on_read = Some(flag.clone());
    assert!(engine.next_frame(deadline()).unwrap().is_none());
    assert_eq!(io.events().last().unwrap(), "queue:0");
    io.0.lock().unwrap().cancel_on_read = None;
    flag.store(false, Ordering::Release);
    assert_eq!(engine.next_frame(deadline()).unwrap().unwrap().sequence, 1);
}

#[test]
fn negotiated_frames_are_requeued_before_return_and_finish_is_idempotent() {
    let io = Script::new();
    let mut engine = start(io.clone()).unwrap();
    assert_eq!(
        io.events(),
        [
            "negotiate",
            "request:3",
            "map:0",
            "map:1",
            "queue:0",
            "queue:1",
            "on"
        ]
    );
    for sequence in [1, 2] {
        let frame = engine.next_frame(deadline()).unwrap().unwrap();
        assert_eq!(
            (frame.width, frame.height, frame.sequence),
            (2, 1, sequence)
        );
        assert_eq!(frame.rgb, [0, 0, 0, 255, 255, 255]);
        assert_eq!(io.events().last().unwrap(), "queue:0");
    }
    engine.finish().unwrap();
    let events = io.events();
    engine.finish().unwrap();
    drop(engine);
    assert_eq!(io.events(), events);
    assert!(events.ends_with(&[
        "off".into(),
        "unmap:1".into(),
        "unmap:0".into(),
        "release".into()
    ]));
}
#[test]
fn every_partial_initialization_releases_only_acquired_resources() {
    for (failure, tail) in [
        ("negotiate", vec!["negotiate"]),
        ("request:3", vec!["request:3", "release"]),
        ("map:0", vec!["map:0", "release"]),
        ("map:1", vec!["map:1", "unmap:0", "release"]),
        (
            "queue:0",
            vec!["queue:0", "off", "unmap:1", "unmap:0", "release"],
        ),
        (
            "queue:1",
            vec!["queue:1", "off", "unmap:1", "unmap:0", "release"],
        ),
        ("on", vec!["on", "off", "unmap:1", "unmap:0", "release"]),
    ] {
        let io = Script::new();
        io.0.lock().unwrap().fail = Some(failure.into());
        assert!(start(io.clone()).is_err(), "{failure}");
        assert!(
            io.events()
                .ends_with(&tail.into_iter().map(str::to_owned).collect::<Vec<_>>()),
            "{failure}: {:?}",
            io.events()
        );
    }
}
#[test]
fn invalid_negotiated_layout_buffer_count_and_mapping_are_bounded() {
    let io = Script::new();
    io.0.lock().unwrap().format.width = 3;
    assert!(start(io.clone()).is_err());
    assert_eq!(io.events(), ["negotiate"]);
    for count in [0, 5, u32::MAX] {
        let io = Script::new();
        io.0.lock().unwrap().count = count;
        assert!(start(io.clone()).is_err());
        assert_eq!(io.events(), ["negotiate", "request:3", "release"]);
    }
    for length in [0, 2, MAX_INPUT_BYTES + 1] {
        let io = Script::new();
        io.0.lock().unwrap().length = length;
        assert!(start(io.clone()).is_err());
        assert!(io.events().ends_with(&["unmap:0".into(), "release".into()]));
    }
}
#[test]
fn bad_driver_frames_and_decode_errors_requeue_without_confirming_sequence() {
    for bad in [
        Dequeued {
            index: 0,
            bytes_used: 3,
            error: false,
        },
        Dequeued {
            index: 0,
            bytes_used: 5,
            error: false,
        },
        Dequeued {
            index: 0,
            bytes_used: 4,
            error: true,
        },
    ] {
        let io = Script::new();
        let mut engine = start(io.clone()).unwrap();
        io.0.lock().unwrap().dequeued = Some(bad);
        assert!(engine.next_frame(deadline()).is_err());
        assert_eq!(io.events().last().unwrap(), "queue:0");
        io.0.lock().unwrap().dequeued = Some(Dequeued {
            index: 0,
            bytes_used: 4,
            error: false,
        });
        assert_eq!(engine.next_frame(deadline()).unwrap().unwrap().sequence, 1);
    }
    let io = Script::new();
    io.0.lock().unwrap().format.pixel_format = PixelFormat::Mjpeg;
    let mut engine = start(io.clone()).unwrap();
    assert!(engine.next_frame(deadline()).is_err());
    assert_eq!(io.events().last().unwrap(), "queue:0");
}
#[test]
fn unknown_indices_never_access_or_requeue_an_unowned_mapping() {
    let io = Script::new();
    let mut engine = start(io.clone()).unwrap();
    io.0.lock().unwrap().dequeued = Some(Dequeued {
        index: 2,
        bytes_used: 4,
        error: false,
    });
    assert!(engine.next_frame(deadline()).is_err());
    assert_eq!(io.events().last().unwrap(), "next");
}
#[test]
fn cancellation_and_stalls_do_not_publish_frames() {
    let io = Script::new();
    let flag = Arc::new(AtomicBool::new(true));
    assert!(CaptureEngine::start(io.clone(), Uuid::from_u128(42), flag.clone()).is_err());
    assert!(io.events().is_empty());
    flag.store(false, Ordering::Release);
    let mut engine = CaptureEngine::start(io.clone(), Uuid::from_u128(42), flag.clone()).unwrap();
    flag.store(true, Ordering::Release);
    let before = io.events();
    assert!(engine.next_frame(deadline()).unwrap().is_none());
    assert_eq!(io.events(), before);
    flag.store(false, Ordering::Release);
    io.0.lock().unwrap().dequeued = None;
    assert!(engine.next_frame(deadline()).is_err());
}
#[test]
fn failed_cleanup_retains_mapping_ownership_and_can_be_retried() {
    for failure in ["off", "unmap:1", "release"] {
        let io = Script::new();
        let mut engine = start(io.clone()).unwrap();
        io.0.lock().unwrap().fail = Some(failure.into());
        assert!(engine.finish().is_err());
        let before = io.events();
        if failure == "off" {
            assert!(!before.iter().any(|e| e.starts_with("unmap:")));
        }
        io.0.lock().unwrap().fail = None;
        engine.finish().unwrap();
        let events = io.events();
        drop(engine);
        assert_eq!(events, io.events());
        assert_eq!(events.last().unwrap(), "release");
    }
}
