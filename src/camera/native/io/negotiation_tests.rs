//! Script the kernel boundary; exercise native negotiation and owned cleanup.
use super::*;
use std::{any::Any, cell::RefCell, rc::Rc};

struct Kernel {
    pixels: PixFormat,
    interval: (u32, u32),
    events: Vec<String>,
    optional_error: Option<i32>,
    optional_request: Option<libc::c_ulong>,
    reject_preferred: Option<i32>,
    invalid_preferred: bool,
    fail_buffers: bool,
    fail_restore: bool,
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
            return error(libc::EINVAL);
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
            v.data[0] = 0x1000;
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
            k.interval = (v.data[2], v.data[3]);
            k.events
                .push(format!("set-interval:{}/{}", v.data[2], v.data[3]));
        }
        REQBUFS => {
            let v = data.downcast_mut::<RequestBuffers>().unwrap();
            k.events.push(format!("buffers:{}", v.count));
            if k.fail_buffers && v.count > 0 {
                return error(libc::ENOMEM);
            }
        }
        _ => panic!("unexpected ioctl {request:x}"),
    }
    Ok(())
}
fn fixture() -> (NativeStreamIo, Rc<RefCell<Kernel>>) {
    let k = Rc::new(RefCell::new(Kernel {
        pixels: original(),
        interval: (1, 24),
        events: vec![],
        optional_error: None,
        optional_request: None,
        reject_preferred: None,
        invalid_preferred: false,
        fail_buffers: false,
        fail_restore: false,
    }));
    let captured = k.clone();
    let io = NativeStreamIo {
        file: tempfile::tempfile().unwrap(),
        extended: true,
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
    for errno in [libc::EBUSY, libc::ENODEV, libc::EACCES, libc::EIO] {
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
