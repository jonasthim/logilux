//! Script the kernel boundary; exercise native negotiation and owned cleanup.
use super::*;
use std::{any::Any, cell::RefCell, rc::Rc};

struct Kernel {
    pixels: PixFormat,
    interval: (u32, u32),
    advertised_intervals: Vec<(u32, [u32; 6])>,
    restored_interval: Option<(u32, u32)>,
    events: Vec<String>,
    optional_error: Option<i32>,
    optional_request: Option<libc::c_ulong>,
    reject_preferred: Option<i32>,
    busy_fallback: bool,
    busy_on: Option<libc::c_ulong>,
    invalid_preferred: bool,
    substituted_size: Option<(u32, u32)>,
    substituted_interval: Option<(u32, u32)>,
    fail_buffers: bool,
    fail_restore: bool,
    disconnect_on: Option<libc::c_ulong>,
    disconnected_requests: Vec<libc::c_ulong>,
}
fn original() -> PixFormat {
    PixFormat {
        width: 1920,
        height: 1080,
        pixel_format: MJPG,
        field: 1,
        stride: 0,
        size_image: 1024 * 1024,
        colorspace: 7,
        private: PRIV_MAGIC,
        flags: 0,
        ycbcr_enc: 0,
        quantization: 0,
        transfer: 0,
    }
}
fn kernel_call(k: &mut Kernel, request: libc::c_ulong, data: &mut dyn Any) -> std::io::Result<()> {
    let error = |errno| Err(std::io::Error::from_raw_os_error(errno));
    if k.disconnect_on == Some(request) || !k.disconnected_requests.is_empty() {
        k.disconnected_requests.push(request);
        return error(libc::ENODEV);
    }
    match request {
        ENUM_FMT => {
            let v = data.downcast_mut::<FormatDesc>().unwrap();
            v.pixel_format = match v.index {
                0 => MJPG,
                1 => YUYV,
                _ => return error(libc::EINVAL),
            };
        }
        ENUM_SIZES => {
            if let Some(errno) = k
                .optional_error
                .filter(|_| k.optional_request.is_none_or(|v| v == request))
            {
                return error(errno);
            }
            let v = data.downcast_mut::<FrameSize>().unwrap();
            if v.index > 0 {
                return error(libc::EINVAL);
            }
            v.kind = 1;
            (v.data[0], v.data[1]) = if v.pixel_format == MJPG {
                (1280, 720)
            } else {
                (640, 480)
            };
        }
        ENUM_INTERVALS => {
            if let Some(errno) = k
                .optional_error
                .filter(|_| k.optional_request.is_none_or(|v| v == request))
            {
                return error(errno);
            }
            let v = data.downcast_mut::<FrameInterval>().unwrap();
            assert!(
                matches!(
                    (v.width, v.height, v.pixel_format),
                    (1280, 720, MJPG) | (640, 480, YUYV)
                ) || (v.width, v.height, v.pixel_format)
                    == (k.pixels.width, k.pixels.height, k.pixels.pixel_format)
            );
            let Some(&(kind, data)) = k.advertised_intervals.get(v.index as usize) else {
                return error(libc::EINVAL);
            };
            (v.kind, v.data) = (kind, data);
        }
        G_FMT => {
            k.events.push("get-format".into());
            let v = data.downcast_mut::<Format>().unwrap();
            v.data.pixels = k.pixels;
        }
        G_PARM => {
            k.events.push("get-interval".into());
            if let Some(errno) = k
                .optional_error
                .filter(|_| k.optional_request.is_none_or(|v| v == request))
            {
                return error(errno);
            }
            let v = data.downcast_mut::<StreamParm>().unwrap();
            v.data[0] = TIME_PER_FRAME;
            (v.data[2], v.data[3]) = k.interval;
        }
        S_FMT => {
            let v = data.downcast_mut::<Format>().unwrap();
            // SAFETY: this test scripts only the single-planar format variant.
            let mut p = unsafe { v.data.pixels };
            let restoring = p.width == 1920;
            k.events.push(
                if restoring {
                    "restore-format"
                } else {
                    "set-format"
                }
                .into(),
            );
            if restoring && k.fail_restore {
                k.fail_restore = false;
                return error(libc::EIO);
            }
            if !restoring && p.pixel_format == MJPG {
                if let Some(errno) = k.reject_preferred {
                    return error(errno);
                }
                if k.invalid_preferred {
                    p.field = 2;
                }
            }
            if !restoring && p.pixel_format == YUYV && k.busy_fallback {
                return error(libc::EBUSY);
            }
            if !restoring && let Some(size) = k.substituted_size {
                (p.width, p.height) = size;
            }
            // S_FMT is permitted to change the frame interval.
            k.interval = (1, 15);
            p.stride = if p.pixel_format == YUYV {
                p.width * 2
            } else {
                0
            };
            p.size_image = if p.pixel_format == YUYV {
                p.stride * p.height
            } else {
                1024 * 1024
            };
            k.pixels = p;
            v.data.pixels = p;
        }
        S_PARM => {
            let v = data.downcast_mut::<StreamParm>().unwrap();
            k.events
                .push(format!("set-interval:{}/{}", v.data[2], v.data[3]));
            if k.pixels.width == 1920
                && let Some(interval) = k.restored_interval
            {
                (v.data[2], v.data[3]) = interval;
            }
            if k.pixels.width != 1920
                && let Some(interval) = k.substituted_interval
            {
                (v.data[2], v.data[3]) = interval;
            }
            k.interval = (v.data[2], v.data[3]);
        }
        REQBUFS => {
            let v = data.downcast_mut::<RequestBuffers>().unwrap();
            k.events.push(format!("buffers:{}", v.count));
            if v.count > 0 && k.busy_on == Some(request) {
                return error(libc::EBUSY);
            }
            if k.fail_buffers && v.count > 0 {
                return error(libc::ENOMEM);
            }
        }
        QUERYBUF => {
            let buffer = data.downcast_mut::<Buffer>().unwrap();
            buffer.length = 4096;
            buffer.m.offset = 0;
        }
        STREAMON if k.busy_on == Some(request) => return error(libc::EBUSY),
        QBUF | STREAMON => {}
        STREAMOFF => k.events.push("stream-off".into()),
        _ => panic!("unexpected ioctl {request:x}"),
    }
    Ok(())
}
fn fixture() -> (NativeStreamIo, Rc<RefCell<Kernel>>) {
    let k = Rc::new(RefCell::new(Kernel {
        pixels: original(),
        interval: (1, 24),
        advertised_intervals: vec![],
        restored_interval: None,
        events: vec![],
        optional_error: None,
        optional_request: None,
        reject_preferred: None,
        busy_fallback: false,
        busy_on: None,
        invalid_preferred: false,
        substituted_size: None,
        substituted_interval: None,
        fail_buffers: false,
        fail_restore: false,
        disconnect_on: None,
        disconnected_requests: vec![],
    }));
    let captured = k.clone();
    let io = NativeStreamIo {
        file: tempfile::tempfile().unwrap(),
        extended: true,
        resolution: None,
        frame_interval: None,
        original: None,
        restore_format: false,
        script: Some(Box::new(move |request, data| {
            kernel_call(&mut captured.borrow_mut(), request, data)
        })),
        mappings: BTreeMap::new(),
        dequeued: BTreeSet::new(),
        requested: false,
        queued: false,
    };
    (io, k)
}
fn assert_original(k: &Kernel) {
    assert_eq!(
        (k.pixels.width, k.pixels.height, k.pixels.pixel_format),
        (1920, 1080, MJPG),
        "original format was not restored"
    );
    assert_eq!(
        k.interval,
        (1, 24),
        "interval must be captured before S_FMT changes it"
    );
}
#[test]
fn advertised_resolutions_are_read_without_negotiation_and_explicit_choice_restores() {
    let (mut io, kernel) = fixture();
    let resolutions = io.preview_resolutions().unwrap();
    assert_eq!(
        resolutions,
        [
            PreviewResolution {
                width: 640,
                height: 480
            },
            PreviewResolution {
                width: 1280,
                height: 720
            }
        ]
    );
    assert!(kernel.borrow().events.is_empty());
    io.resolution = Some(resolutions[0]);
    let format = io.negotiate().unwrap();
    assert_eq!(
        (format.width, format.height, format.pixel_format),
        (640, 480, crate::camera::decode::PixelFormat::Yuyv)
    );
    io.restore().unwrap();
    assert_original(&kernel.borrow());
}

#[test]
fn unsupported_explicit_resolution_does_not_change_the_driver() {
    let (mut io, kernel) = fixture();
    io.resolution = Some(PreviewResolution {
        width: 1920,
        height: 1080,
    });
    assert!(
        io.negotiate()
            .unwrap_err()
            .to_string()
            .contains("no longer available")
    );
    assert!(kernel.borrow().events.is_empty());
    assert_original(&kernel.borrow());
}

#[test]
fn explicit_resolution_never_falls_back_to_a_different_camera_mode() {
    let (mut io, kernel) = fixture();
    io.resolution = Some(PreviewResolution {
        width: 1280,
        height: 720,
    });
    kernel.borrow_mut().reject_preferred = Some(libc::EINVAL);
    assert!(io.negotiate().is_err());
    io.restore().unwrap();
    assert_original(&kernel.borrow());
    assert_eq!(
        kernel
            .borrow()
            .events
            .iter()
            .filter(|event| *event == "set-format")
            .count(),
        1
    );
}

#[test]
fn driver_adjusted_explicit_size_is_rejected_and_restored() {
    let (mut io, kernel) = fixture();
    io.resolution = Some(PreviewResolution {
        width: 1280,
        height: 720,
    });
    kernel.borrow_mut().substituted_size = Some((640, 480));
    assert!(
        io.negotiate()
            .unwrap_err()
            .to_string()
            .contains("did not accept")
    );
    io.restore().unwrap();
    assert_original(&kernel.borrow());
}

#[test]
fn ranged_resolution_choices_obey_driver_steps_and_reject_invalid_exact_sizes() {
    let size = FrameSize {
        index: 0,
        pixel_format: MJPG,
        kind: 3,
        data: [320, 1920, 160, 240, 1080, 120],
        reserved: [0; 2],
    };
    let choices = ranged_sizes(&size, SizeSelection::Inventory).unwrap();
    assert!(choices.contains(&(640, 480)));
    assert!(choices.contains(&(1920, 1080)));
    assert!(
        choices
            .iter()
            .all(|&(w, h)| (w - 320).is_multiple_of(160) && (h - 240).is_multiple_of(120))
    );
    assert!(
        ranged_sizes(
            &size,
            SizeSelection::Exact(PreviewResolution {
                width: 641,
                height: 480
            })
        )
        .unwrap()
        .is_empty()
    );
}

#[test]
fn exact_rate_inventory_and_negotiation_preserve_fractional_intervals() {
    let (mut io, kernel) = fixture();
    kernel.borrow_mut().advertised_intervals = vec![
        (1, [1, 60, 0, 0, 0, 0]),
        (1, [1001, 30000, 0, 0, 0, 0]),
        (1, [2, 120, 0, 0, 0, 0]),
    ];
    let size = PreviewResolution {
        width: 1280,
        height: 720,
    };
    let rates = io.rates_for_resolution(size).unwrap();
    assert_eq!(
        rates,
        [
            PreviewFrameInterval {
                numerator: 1,
                denominator: 60
            },
            PreviewFrameInterval {
                numerator: 1001,
                denominator: 30000
            }
        ]
    );
    assert!(kernel.borrow().events.is_empty());
    io.resolution = Some(size);
    io.frame_interval = Some(rates[1]);
    io.negotiate().unwrap();
    assert_eq!(kernel.borrow().interval, (1001, 30000));
    io.restore().unwrap();
    assert_original(&kernel.borrow());
}

#[test]
fn unsupported_or_substituted_exact_rate_never_silently_uses_a_different_rate() {
    let (mut io, kernel) = fixture();
    kernel.borrow_mut().advertised_intervals = vec![(1, [1, 60, 0, 0, 0, 0])];
    io.resolution = Some(PreviewResolution {
        width: 1280,
        height: 720,
    });
    io.frame_interval = Some(PreviewFrameInterval {
        numerator: 1,
        denominator: 30,
    });
    assert!(
        io.negotiate()
            .unwrap_err()
            .to_string()
            .contains("no longer available")
    );
    assert!(kernel.borrow().events.is_empty());
    io.frame_interval = Some(PreviewFrameInterval {
        numerator: 1,
        denominator: 60,
    });
    kernel.borrow_mut().substituted_interval = Some((1, 30));
    assert!(
        io.negotiate()
            .unwrap_err()
            .to_string()
            .contains("did not accept")
    );
    io.restore().unwrap();
    assert_original(&kernel.borrow());
}

#[test]
fn interval_range_choices_and_exact_validation_respect_steps() {
    let min = Interval::read(&[1, 60]).unwrap();
    let max = Interval::read(&[1, 15]).unwrap();
    let step = Interval::read(&[1, 60]).unwrap();
    let choices = FrameIntervals::Range {
        min,
        max,
        step: Some(step),
    };
    assert!(choices.allows(Interval::read(&[1, 30]).unwrap()));
    assert!(!choices.allows(Interval::read(&[1, 24]).unwrap()));
    assert!(
        choices
            .choices()
            .unwrap()
            .into_iter()
            .all(|interval| choices.allows(interval))
    );
}

#[test]
fn original_format_and_interval_are_restored_after_releasing_owned_buffers() {
    let (mut io, k) = fixture();
    io.negotiate().unwrap();
    io.request_buffers(3).unwrap();
    io.release_buffers().unwrap();
    io.restore().unwrap();
    assert_original(&k.borrow());
    let events = k.borrow().events.clone();
    let pos = |text| events.iter().position(|v| v == text).unwrap();
    assert!(pos("get-interval") < pos("set-format"));
    assert!(pos("buffers:0") < pos("restore-format"));
    assert!(pos("restore-format") < pos("set-interval:1/24"));
    io.restore().unwrap();
    assert_eq!(k.borrow().events, events, "restoration must be idempotent");
}
#[test]
fn busy_camera_start_skips_unowned_restoration_and_can_retry() {
    let (mut io, k) = fixture();
    k.borrow_mut().reject_preferred = Some(libc::EBUSY);
    let error = io.negotiate().unwrap_err();
    io.restore_configuration().unwrap();
    assert_original(&k.borrow());
    assert_eq!(
        k.borrow().events,
        ["get-format", "get-interval", "set-format"],
        "a denied format change must not send restoration writes"
    );
    assert!(
        error.to_string().contains("Camera is busy"),
        "missing actionable preview error: {error}"
    );
    k.borrow_mut().reject_preferred = None;
    io.negotiate().unwrap();
    io.restore_configuration().unwrap();
    assert_original(&k.borrow());
}

#[test]
fn busy_fallback_preserves_restoration_owed_by_an_earlier_format_change() {
    let (mut io, k) = fixture();
    k.borrow_mut().invalid_preferred = true;
    k.borrow_mut().busy_fallback = true;
    let error = io.negotiate().unwrap_err();
    assert_ne!(k.borrow().pixels.width, original().width);
    io.restore_configuration().unwrap();
    assert_original(&k.borrow());
    assert!(error.to_string().contains("Camera is busy"), "{error}");
}

#[test]
fn busy_capture_start_reports_retry_and_restores_owned_configuration() {
    use crate::camera::capture::CaptureEngine;
    use std::sync::Arc;

    for request in [REQBUFS, STREAMON] {
        let (io, kernel) = fixture();
        io.file.set_len(4096).unwrap();
        kernel.borrow_mut().busy_on = Some(request);
        let Err(error) =
            CaptureEngine::start(io, uuid::Uuid::new_v4(), Arc::new(AtomicBool::new(false)))
        else {
            panic!("busy capture must not start");
        };
        assert!(error.to_string().contains("Camera is busy"), "{error}");
        let driver = kernel.borrow();
        assert_original(&driver);
        if request == REQBUFS {
            assert_eq!(
                driver.events,
                [
                    "get-format",
                    "get-interval",
                    "set-format",
                    "buffers:3",
                    "restore-format",
                    "set-interval:1/24",
                ],
                "the losing file descriptor never acquired capture buffers"
            );
        } else {
            let position = |name| {
                driver
                    .events
                    .iter()
                    .position(|event| event == name)
                    .unwrap()
            };
            assert!(position("stream-off") < position("buffers:0"));
            assert!(position("buffers:0") < position("restore-format"));
        }
    }
}

#[test]
fn failed_start_and_drop_restore_the_original_configuration() {
    for bad_format in [false, true] {
        let (io, k) = fixture();
        k.borrow_mut().fail_buffers = !bad_format;
        k.borrow_mut().invalid_preferred = bad_format;
        if bad_format {
            k.borrow_mut().reject_preferred = Some(libc::EIO);
        }
        let result = crate::camera::capture::CaptureEngine::start(
            io,
            uuid::Uuid::new_v4(),
            std::sync::Arc::new(AtomicBool::new(false)),
        );
        assert!(result.is_err());
        assert_original(&k.borrow());
    }
    let (mut io, k) = fixture();
    io.negotiate().unwrap();
    drop(io);
    assert_original(&k.borrow());
}
#[test]
fn restore_failure_is_reported_and_retained_for_retry() {
    let (mut io, k) = fixture();
    io.negotiate().unwrap();
    k.borrow_mut().fail_restore = true;
    assert!(
        io.restore().is_err(),
        "restoration failure must not be acknowledged"
    );
    io.restore().unwrap();
    assert_original(&k.borrow());
}

#[test]
fn optional_unsupported_ioctls_keep_supported_capture_usable() {
    for errno in [libc::EINVAL, libc::ENOTTY] {
        for request in [None, Some(ENUM_SIZES), Some(ENUM_INTERVALS), Some(G_PARM)] {
            let (mut io, k) = fixture();
            k.borrow_mut().optional_error = Some(errno);
            k.borrow_mut().optional_request = request;
            assert!(
                io.negotiate().is_ok(),
                "optional ioctl {request:?} errno {errno} must not reject preview"
            );
            io.restore().unwrap();
            if request.is_none() || request == Some(G_PARM) {
                assert!(
                    !k.borrow()
                        .events
                        .iter()
                        .any(|e| e.starts_with("set-interval:")),
                    "unknown original interval must not be overwritten"
                );
            } else {
                assert_original(&k.borrow());
            }
        }
    }
}

#[test]
fn preview_requests_only_advertised_discrete_or_ranged_intervals() {
    let discrete = |numerator, denominator| (1, [numerator, denominator, 0, 0, 0, 0]);
    let cases = [
        (vec![discrete(1, 36), discrete(1, 24)], (1, 24)),
        (vec![discrete(1, 24), discrete(1001, 30000)], (1001, 30000)),
        (vec![(2, [1, 60, 1, 15, 1, 1])], (1, 30)),
        (vec![(2, [1, 25, 1, 10, 1, 1])], (1, 25)),
        (vec![(3, [1, 60, 1, 15, 1, 100])], (11, 300)),
        (vec![(3, [1, 21, 1, 15, 1, 43])], (1, 21)),
        (
            vec![(3, [1, u32::MAX, u32::MAX, 1, 1, u32::MAX])],
            (47721859, 1431655765),
        ),
    ];
    for (advertised, expected) in cases {
        let (mut io, k) = fixture();
        k.borrow_mut().advertised_intervals = advertised;
        io.negotiate().unwrap();
        assert_eq!(k.borrow().interval, expected);
        io.restore().unwrap();
        assert_original(&k.borrow());
    }
}

#[test]
fn absent_interval_enumeration_keeps_the_negotiated_driver_default() {
    let (mut io, k) = fixture();
    io.negotiate().unwrap();
    assert_eq!(k.borrow().interval, (1, 15));
    assert!(
        !k.borrow()
            .events
            .iter()
            .any(|e| e.starts_with("set-interval:"))
    );
    io.restore().unwrap();
    assert_original(&k.borrow());
}

#[test]
fn discrete_enumeration_accepts_the_limit_and_rejects_an_unterminated_list() {
    let advertised = (1, [1, 24, 0, 0, 0, 0]);
    let (mut io, k) = fixture();
    k.borrow_mut().advertised_intervals = vec![advertised; 128];
    io.negotiate().unwrap();
    assert_eq!(k.borrow().interval, (1, 24));
    io.restore().unwrap();
    k.borrow_mut().advertised_intervals.push(advertised);
    let error = io.negotiate().unwrap_err().to_string();
    assert!(error.contains("interval enumeration exceeded its limit"));
    io.restore().unwrap();
    assert_original(&k.borrow());
}

#[test]
fn invalid_baselines_or_advertised_intervals_never_trigger_rate_changes() {
    for (kind, data) in [
        (1, [0, 30, 0, 0, 0, 0]),
        (2, [1, 10, 1, 20, 1, 1]),
        (3, [1, 60, 1, 15, 0, 100]),
        (4, [1, 30, 0, 0, 0, 0]),
    ] {
        let (mut io, k) = fixture();
        k.borrow_mut().advertised_intervals = vec![(kind, data)];
        assert!(io.negotiate().is_err());
        assert!(
            !k.borrow()
                .events
                .iter()
                .any(|e| e.starts_with("set-interval:"))
        );
        io.restore().unwrap();
        assert_original(&k.borrow());
    }
    let (mut io, k) = fixture();
    k.borrow_mut().interval = (0, 0);
    assert!(io.negotiate().is_err());
    assert!(!k.borrow().events.iter().any(|e| e == "set-format"));
}

#[test]
fn restoration_requires_the_saved_rate_and_accepts_equivalent_fractions() {
    let (mut io, k) = fixture();
    io.negotiate().unwrap();
    k.borrow_mut().restored_interval = Some((1, 25));
    assert!(io.restore().is_err());
    k.borrow_mut().restored_interval = Some((2, 48));
    io.restore().unwrap();
    assert_eq!(k.borrow().interval, (2, 48));
    assert_eq!(k.borrow().pixels.width, 1920);
    assert_eq!(
        k.borrow()
            .events
            .iter()
            .filter(|e| *e == "restore-format")
            .count(),
        1,
        "retry may restore the interval without writing the already restored format"
    );
}

#[test]
fn unusable_preferred_modes_fall_back_to_a_supported_negotiated_mode() {
    for reject in [false, true] {
        let (mut io, k) = fixture();
        if reject {
            k.borrow_mut().reject_preferred = Some(libc::EINVAL);
        } else {
            k.borrow_mut().invalid_preferred = true;
        }
        let actual = io
            .negotiate()
            .expect("a supported lower-ranked mode exists");
        assert_eq!(
            (actual.width, actual.height, actual.pixel_format),
            (640, 480, crate::camera::decode::PixelFormat::Yuyv)
        );
        assert_eq!(
            k.borrow()
                .events
                .iter()
                .filter(|v| *v == "set-format")
                .count(),
            2
        );
        io.restore().unwrap();
        assert_original(&k.borrow());
    }
}

#[test]
fn fatal_driver_errors_are_preserved_without_format_fallback() {
    for errno in [libc::ENODEV, libc::EACCES, libc::EIO] {
        let (mut io, k) = fixture();
        k.borrow_mut().reject_preferred = Some(errno);
        let error = io.negotiate().unwrap_err();
        assert!(matches!(error,crate::error::Error::Io(e) if e.raw_os_error() == Some(errno)));
        assert_eq!(
            k.borrow()
                .events
                .iter()
                .filter(|v| *v == "set-format")
                .count(),
            1
        );
        io.restore().unwrap();
        assert_original(&k.borrow());
    }
}

#[test]
fn errors_in_optional_queries_remain_fatal_and_original_state_is_preserved() {
    for request in [ENUM_SIZES, ENUM_INTERVALS, G_PARM] {
        let (mut io, k) = fixture();
        k.borrow_mut().optional_error = Some(libc::EACCES);
        k.borrow_mut().optional_request = Some(request);
        let error = io.negotiate().unwrap_err();
        assert!(
            matches!(error,crate::error::Error::Io(e) if e.raw_os_error() == Some(libc::EACCES))
        );
        if request == ENUM_SIZES || request == G_PARM {
            assert!(!k.borrow().events.iter().any(|v| v == "set-format"));
        }
        k.borrow_mut().optional_error = None;
        io.restore().unwrap();
        assert_original(&k.borrow());
    }
}
#[test]
fn restore_waits_for_buffer_release_and_keeps_failures_retryable() {
    let (mut io, k) = fixture();
    io.negotiate().unwrap();
    io.request_buffers(3).unwrap();
    assert!(io.restore().is_err());
    assert!(!k.borrow().events.iter().any(|v| v == "restore-format"));
    io.release_buffers().unwrap();
    io.restore().unwrap();
    assert_original(&k.borrow());
}

#[test]
fn unplugged_camera_releases_mappings_without_retrying_dead_driver() {
    use crate::camera::capture::CaptureEngine;
    use std::sync::Arc;

    for request in [STREAMOFF, REQBUFS, S_FMT, S_PARM, DQBUF] {
        let (io, kernel) = fixture();
        io.file.set_len(4096).unwrap();
        let mut engine =
            CaptureEngine::start(io, uuid::Uuid::new_v4(), Arc::new(AtomicBool::new(false)))
                .unwrap();
        kernel.borrow_mut().disconnect_on = Some(request);
        if request == DQBUF {
            let error = engine
                .next_frame(Instant::now() + Duration::from_secs(1))
                .unwrap_err();
            assert!(error.to_string().contains("Camera disconnected"), "{error}");
        }
        engine.finish().expect("only local capture cleanup remains");
        drop(engine);
        assert_eq!(kernel.borrow().disconnected_requests, [request]);
    }
}
