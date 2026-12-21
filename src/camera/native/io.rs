use super::{
    Mode, PreviewFrameInterval, PreviewInventory, PreviewResolution, PreviewSelection,
    SizeSelection, abi::*, interval::Interval, pixel_format, ranked_modes, stepped, supported_mode,
    unavailable,
};
use crate::{
    camera::{
        capture::{Dequeued, StreamIo, preview_start_error},
        decode::{MAX_INPUT_BYTES, VideoFormat},
    },
    devices::Device,
    error::Result,
};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs::File,
    os::fd::AsRawFd,
    ptr::NonNull,
    sync::atomic::{AtomicBool, Ordering},
    time::{Duration, Instant},
};

#[cfg(test)]
type IoctlScript = Box<dyn Fn(libc::c_ulong, &mut dyn std::any::Any) -> std::io::Result<()>>;

const CAMERA_DISCONNECTED: &str = "Camera disconnected. Reconnect it and start preview again.";

struct Mapping {
    pointer: NonNull<u8>,
    length: usize,
}
#[derive(Clone, Copy)]
struct Original {
    format: Format,
    interval: Option<StreamParm>,
}
pub struct NativeStreamIo {
    file: File,
    #[cfg(test)]
    script: Option<IoctlScript>,
    extended: bool,
    resolution: Option<PreviewResolution>,
    frame_interval: Option<PreviewFrameInterval>,
    original: Option<Original>,
    restore_format: bool,
    mappings: BTreeMap<u32, Mapping>,
    dequeued: BTreeSet<u32>,
    requested: bool,
    queued: bool,
}
fn ranged_sizes(size: &FrameSize, selection: SizeSelection) -> Result<Vec<(u32, u32)>> {
    let (min_w, max_w, min_h, max_h) = (size.data[0], size.data[1], size.data[3], size.data[4]);
    let (step_w, step_h) = if size.kind == 2 {
        (1, 1)
    } else {
        (size.data[2], size.data[5])
    };
    let automatic = (
        stepped(1280, min_w, max_w, step_w)?,
        stepped(720, min_h, max_h, step_h)?,
    );
    let valid = |width: u32, height: u32| {
        (min_w..=max_w).contains(&width)
            && (min_h..=max_h).contains(&height)
            && (width - min_w).is_multiple_of(step_w)
            && (height - min_h).is_multiple_of(step_h)
    };
    Ok(match selection {
        SizeSelection::Automatic => vec![automatic],
        SizeSelection::Exact(resolution) => valid(resolution.width, resolution.height)
            .then_some((resolution.width, resolution.height))
            .into_iter()
            .collect(),
        SizeSelection::Inventory => [
            (min_w, min_h),
            (max_w, max_h),
            automatic,
            (640, 360),
            (640, 480),
            (960, 540),
            (1280, 720),
            (1920, 1080),
            (2560, 1440),
            (3840, 2160),
        ]
        .into_iter()
        .filter(|&(w, h)| valid(w, h))
        .collect(),
    })
}
enum FrameIntervals {
    Discrete(Vec<Interval>),
    Range {
        min: Interval,
        max: Interval,
        step: Option<Interval>,
    },
}
impl FrameIntervals {
    fn allows(&self, value: Interval) -> bool {
        match self {
            Self::Discrete(values) => values.iter().any(|interval| interval.cmp(value).is_eq()),
            Self::Range { min, max, step } => value.in_range(*min, *max, *step),
        }
    }
    fn preferred(&self) -> Result<Option<Interval>> {
        match self {
            Self::Discrete(values) => Ok(values.iter().copied().min_by(|a, b| a.preference(*b))),
            Self::Range { min, max, step } => Interval::within_range(*min, *max, *step)
                .map(Some)
                .ok_or_else(|| unavailable("Camera frame interval is invalid")),
        }
    }
    fn choices(&self) -> Result<Vec<Interval>> {
        match self {
            Self::Discrete(values) => Ok(values.clone()),
            Self::Range { min, max, step } => Interval::range_choices(*min, *max, *step)
                .ok_or_else(|| unavailable("Camera frame interval is invalid")),
        }
    }
}

impl NativeStreamIo {
    pub fn open(device: &Device, connection: &str) -> Result<Self> {
        Self::from_file(crate::camera::open_capture(device, connection)?)
    }
    pub(crate) fn with_selection(mut self, selection: PreviewSelection) -> Result<Self> {
        selection.validate()?;
        self.resolution = selection.resolution;
        self.frame_interval = selection.frame_interval;
        Ok(self)
    }
    fn from_file(file: File) -> Result<Self> {
        // SAFETY: integer/byte-array ABI structure, queried on the pinned FD.
        let mut cap: crate::camera::Capability = unsafe { std::mem::zeroed() };
        crate::camera::ioctl(&file, crate::camera::QUERY_CAP, &mut cap)?;
        let caps = if cap.capabilities & 0x80000000 != 0 {
            cap.device_caps
        } else {
            cap.capabilities
        };
        Ok(Self {
            file,
            #[cfg(test)]
            script: None,
            extended: caps & EXT_PIX_FORMAT != 0,
            resolution: None,
            frame_interval: None,
            original: None,
            restore_format: false,
            mappings: BTreeMap::new(),
            dequeued: BTreeSet::new(),
            requested: false,
            queued: false,
        })
    }
    fn call<T: 'static>(&self, request: libc::c_ulong, data: &mut T) -> std::io::Result<()> {
        #[cfg(test)]
        if let Some(script) = &self.script {
            return script(request, data);
        }
        crate::camera::ioctl(&self.file, request, data)
    }
    fn forget_disconnected_driver(&mut self) {
        // The driver can no longer accept commands on this descriptor. Keep
        // the userspace mappings until the normal teardown unmaps them.
        self.queued = false;
        self.dequeued.clear();
        self.requested = false;
        self.original = None;
        self.restore_format = false;
    }
    fn capture_ioctl<T: 'static>(&mut self, request: libc::c_ulong, data: &mut T) -> Result<()> {
        if self.connected_ioctl(request, data)? {
            Ok(())
        } else {
            Err(unavailable(CAMERA_DISCONNECTED))
        }
    }
    fn connected_ioctl<T: 'static>(
        &mut self,
        request: libc::c_ulong,
        data: &mut T,
    ) -> Result<bool> {
        match self.call(request, data) {
            Ok(()) => Ok(true),
            Err(error) if error.raw_os_error() == Some(libc::ENODEV) => {
                self.forget_disconnected_driver();
                Ok(false)
            }
            Err(error) => Err(error.into()),
        }
    }
    fn optional_unsupported(error: &std::io::Error) -> bool {
        matches!(error.raw_os_error(), Some(libc::EINVAL | libc::ENOTTY))
    }
    fn modes(&self, selection: SizeSelection) -> Result<Vec<Mode>> {
        let mut modes = vec![];
        for index in 0..64 {
            // SAFETY: all ABI fields are plain integers or zero-valid unions.
            let mut description: FormatDesc = unsafe { std::mem::zeroed() };
            description.index = index;
            description.kind = 1;
            match self.call(ENUM_FMT, &mut description) {
                Err(e) if e.raw_os_error() == Some(libc::EINVAL) => return Ok(modes),
                Err(e) => return Err(e.into()),
                Ok(()) => {}
            }
            if !matches!(description.pixel_format, MJPG | YUYV) {
                continue;
            }
            let mut found = false;
            for i in 0..256 {
                // SAFETY: integer-only ABI structure.
                let mut size: FrameSize = unsafe { std::mem::zeroed() };
                size.index = i;
                size.pixel_format = description.pixel_format;
                match self.call(ENUM_SIZES, &mut size) {
                    Err(e) if Self::optional_unsupported(&e) => {
                        found = true;
                        break;
                    }
                    Err(e) => return Err(e.into()),
                    Ok(()) => {}
                }
                let dimensions = match size.kind {
                    1 => vec![(size.data[0], size.data[1])],
                    2 | 3 => ranged_sizes(&size, selection)?,
                    _ => return Err(unavailable("Camera returned an unknown frame-size layout")),
                };
                for (width, height) in dimensions {
                    if let SizeSelection::Exact(resolution) = selection
                        && (width, height) != (resolution.width, resolution.height)
                    {
                        continue;
                    }
                    modes.push(Mode {
                        width,
                        height,
                        fourcc: description.pixel_format,
                    });
                }
                if size.kind != 1 {
                    found = true;
                    break;
                }
            }
            if !found {
                return Err(unavailable("Camera mode enumeration exceeded its limit"));
            }
            // Drivers without ENUM_FRAMESIZES still negotiate the bounded preference.
            if matches!(selection, SizeSelection::Automatic)
                && !modes.iter().any(|m| m.fourcc == description.pixel_format)
            {
                modes.push(Mode {
                    width: 1280,
                    height: 720,
                    fourcc: description.pixel_format,
                });
            }
        }
        Err(unavailable("Camera format enumeration exceeded its limit"))
    }
    pub(crate) fn read_preview_inventory(
        device: &Device,
        resolution: Option<PreviewResolution>,
    ) -> Result<(String, PreviewInventory)> {
        let (path, file) = crate::camera::open_capture_node(device, false, None)?;
        let sysfs = std::path::Path::new("/sys");
        let connection = crate::camera::connection_in(&file, &path, sysfs)?;
        let camera = Self::from_file(file)?;
        let resolutions = camera.preview_resolutions()?;
        let intervals = match resolution.filter(|size| resolutions.contains(size)) {
            Some(size) => camera.rates_for_resolution(size)?,
            None => Vec::new(),
        };
        if crate::camera::connection_in(&camera.file, &path, sysfs)? != connection {
            return Err(unavailable(
                "Camera connection changed while reading preview resolutions",
            ));
        }
        Ok((
            connection,
            PreviewInventory {
                resolutions,
                intervals,
            },
        ))
    }
    fn preview_resolutions(&self) -> Result<Vec<PreviewResolution>> {
        let resolutions: Vec<_> = self
            .modes(SizeSelection::Inventory)?
            .into_iter()
            .filter(|mode| supported_mode(*mode))
            .map(|mode| PreviewResolution {
                width: mode.width,
                height: mode.height,
            })
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect();
        if resolutions.len() > super::MAX_PREVIEW_RESOLUTIONS {
            return Err(unavailable(
                "Camera preview resolution inventory exceeded its limit",
            ));
        }
        Ok(resolutions)
    }
    fn frame_intervals(&self, mode: Mode) -> Result<FrameIntervals> {
        const MAX_INTERVALS: u32 = 128;
        let invalid = || unavailable("Camera frame interval is invalid");
        let mut discrete = Vec::new();
        for index in 0..=MAX_INTERVALS {
            // SAFETY: integer-only ABI structure.
            let mut interval: FrameInterval = unsafe { std::mem::zeroed() };
            interval.index = index;
            interval.pixel_format = mode.fourcc;
            interval.width = mode.width;
            interval.height = mode.height;
            match self.call(ENUM_INTERVALS, &mut interval) {
                Err(e) if index == 0 && Self::optional_unsupported(&e) => {
                    return Ok(FrameIntervals::Discrete(discrete));
                }
                Err(e) if e.raw_os_error() == Some(libc::EINVAL) => {
                    return Ok(FrameIntervals::Discrete(discrete));
                }
                Err(e) => return Err(e.into()),
                Ok(()) if index == MAX_INTERVALS => break,
                Ok(()) => {}
            }
            match (interval.kind, index) {
                (1, _) => discrete.push(Interval::read(&interval.data).ok_or_else(invalid)?),
                (2 | 3, 0) => {
                    let min = Interval::read(&interval.data[0..2]).ok_or_else(invalid)?;
                    let max = Interval::read(&interval.data[2..4]).ok_or_else(invalid)?;
                    let step = (interval.kind == 3)
                        .then(|| Interval::read(&interval.data[4..6]).ok_or_else(invalid))
                        .transpose()?;
                    if min.cmp(max).is_gt() {
                        return Err(invalid());
                    }
                    return Ok(FrameIntervals::Range { min, max, step });
                }
                _ => {
                    return Err(unavailable(
                        "Camera returned an unknown frame interval layout",
                    ));
                }
            }
        }
        Err(unavailable(
            "Camera interval enumeration exceeded its limit",
        ))
    }

    fn rates_for_resolution(
        &self,
        resolution: PreviewResolution,
    ) -> Result<Vec<PreviewFrameInterval>> {
        resolution.validate()?;
        let mut intervals = BTreeSet::new();
        for mode in self
            .modes(SizeSelection::Exact(resolution))?
            .into_iter()
            .filter(|mode| supported_mode(*mode))
        {
            for interval in self.frame_intervals(mode)?.choices()? {
                intervals.insert(interval.canonical());
            }
        }
        if intervals.len() > super::MAX_PREVIEW_INTERVALS {
            return Err(unavailable(
                "Camera preview frame-rate inventory exceeded its limit",
            ));
        }
        Ok(intervals.into_iter().collect())
    }

    fn stream_parameters(&self) -> Result<Option<StreamParm>> {
        // SAFETY: integer-only ABI structure.
        let mut parm: StreamParm = unsafe { std::mem::zeroed() };
        parm.kind = 1;
        match self.call(G_PARM, &mut parm) {
            Ok(()) if parm.kind != 1 => Err(unavailable("Camera changed capture buffer type")),
            Ok(()) if parm.data[0] & TIME_PER_FRAME == 0 => Ok(None),
            Ok(()) if Interval::read(&parm.data[2..4]).is_none() => {
                Err(unavailable("Camera reported an invalid frame interval"))
            }
            Ok(()) => Ok(Some(parm)),
            Err(error) if Self::optional_unsupported(&error) => Ok(None),
            Err(error) => Err(error.into()),
        }
    }

    fn rate(&self, mode: Mode) -> Result<()> {
        let requested = self.frame_interval.and_then(Interval::requested);
        let unsupported = || unavailable("Camera cannot verify the selected preview frame rate");
        // Never write a rate without a readable baseline.
        if self
            .original
            .is_none_or(|original| original.interval.is_none())
        {
            return if requested.is_some() {
                Err(unsupported())
            } else {
                Ok(())
            };
        }
        let intervals = self.frame_intervals(mode)?;
        let desired = if let Some(requested) = requested {
            if !intervals.allows(requested) {
                return Err(unavailable(
                    "Selected preview frame rate is no longer available",
                ));
            }
            Some(requested)
        } else {
            intervals.preferred()?
        };
        let Some(desired) = desired else {
            return Ok(());
        };
        let Some(mut parm) = self.stream_parameters()? else {
            return if requested.is_some() {
                Err(unsupported())
            } else {
                Ok(())
            };
        };
        let current = Interval::read(&parm.data[2..4]).expect("validated interval");
        if desired.cmp(current).is_eq() {
            return Ok(());
        }
        parm.data[2..4].copy_from_slice(&desired.words());
        self.call(S_PARM, &mut parm)?;
        let actual = Interval::read(&parm.data[2..4]);
        if parm.kind != 1 || actual.is_none() {
            return Err(unavailable("Camera negotiated an invalid frame interval"));
        }
        if requested.is_some() && actual.is_none_or(|value| !value.cmp(desired).is_eq()) {
            return Err(unavailable(
                "Camera did not accept the selected preview frame rate",
            ));
        }
        if requested.is_some() {
            let readback = self
                .stream_parameters()?
                .and_then(|parm| Interval::read(&parm.data[2..4]));
            if readback.is_none_or(|value| !value.cmp(desired).is_eq()) {
                return Err(unsupported());
            }
        }
        Ok(())
    }
    fn restore(&mut self) -> Result<()> {
        let Some(original) = self.original else {
            return Ok(());
        };
        if self.queued || self.requested || !self.mappings.is_empty() {
            return Err(unavailable(
                "Camera configuration restoration requires released buffers",
            ));
        }
        if self.restore_format {
            let mut raw = original.format;
            if !self.connected_ioctl(S_FMT, &mut raw)? {
                return Ok(());
            }
            // SAFETY: both formats use the single-planar capture variant.
            let (expected, actual) = unsafe { (original.format.data.pixels, raw.data.pixels) };
            if raw.kind != original.format.kind
                || (
                    expected.width,
                    expected.height,
                    expected.pixel_format,
                    expected.field,
                ) != (
                    actual.width,
                    actual.height,
                    actual.pixel_format,
                    actual.field,
                )
            {
                return Err(unavailable("Camera did not restore its original format"));
            }
            self.restore_format = false;
        }
        if let Some(expected) = original.interval {
            let mut parm = expected;
            if !self.connected_ioctl(S_PARM, &mut parm)? {
                return Ok(());
            }
            let interval = Interval::read(&expected.data[2..4]).expect("saved interval");
            let restored = Interval::read(&parm.data[2..4]);
            if parm.kind != expected.kind
                || parm.data[1] != expected.data[1]
                || restored.is_none_or(|value| !value.cmp(interval).is_eq())
            {
                return Err(unavailable(
                    "Camera did not restore its original frame interval",
                ));
            }
        }
        self.original = None;
        Ok(())
    }
    fn try_mode(&mut self, mode: Mode) -> Result<VideoFormat> {
        // SAFETY: integer/zero-valid union, including unused extended bytes.
        let mut raw: Format = unsafe { std::mem::zeroed() };
        raw.kind = 1;
        raw.data.pixels = PixFormat {
            width: mode.width,
            height: mode.height,
            pixel_format: mode.fourcc,
            field: 1,
            stride: 0,
            size_image: 0,
            colorspace: 0,
            private: if self.extended { PRIV_MAGIC } else { 0 },
            flags: 0,
            ycbcr_enc: 0,
            quantization: 0,
            transfer: 0,
        };
        if let Err(error) = self.call(S_FMT, &mut raw) {
            if error.raw_os_error() == Some(libc::EBUSY) {
                // A busy driver refused the change. Keep any restoration
                // already owed by an earlier negotiation attempt.
                if !self.restore_format {
                    self.original = None;
                }
            } else {
                // Other failures can leave the driver partially changed.
                self.restore_format = true;
            }
            return Err(error.into());
        }
        self.restore_format = true;
        if raw.kind != 1 {
            return Err(unavailable("Camera changed capture buffer type"));
        }
        // SAFETY: single-planar VIDIOC_S_FMT fills this union variant.
        let actual = unsafe { raw.data.pixels };
        let format = pixel_format(actual, self.extended)?;
        if let Some(resolution) = self.resolution
            && (actual.width, actual.height) != (resolution.width, resolution.height)
        {
            return Err(unavailable(
                "Camera did not accept the selected preview resolution",
            ));
        }
        self.rate(Mode {
            width: actual.width,
            height: actual.height,
            fourcc: actual.pixel_format,
        })?;
        Ok(format)
    }
    fn raw_buffer(index: u32) -> Buffer {
        // SAFETY: all fields are integers, a timeval or null-valid raw pointers.
        let mut b: Buffer = unsafe { std::mem::zeroed() };
        b.index = index;
        b.kind = 1;
        b.memory = 1;
        b
    }
}
impl StreamIo for NativeStreamIo {
    fn negotiate(&mut self) -> Result<VideoFormat> {
        let selection = self
            .resolution
            .map(SizeSelection::Exact)
            .unwrap_or(SizeSelection::Automatic);
        let modes = self.modes(selection)?;
        if self.resolution.is_some() && !modes.iter().any(|mode| supported_mode(*mode)) {
            return Err(unavailable(
                "Selected preview resolution is no longer available",
            ));
        }
        let mut modes = ranked_modes(&modes)?;
        if let Some(requested) = self.frame_interval.and_then(Interval::requested) {
            let mut matching = Vec::new();
            for mode in modes {
                if self.frame_intervals(mode)?.allows(requested) {
                    matching.push(mode);
                }
            }
            if matching.is_empty() {
                return Err(unavailable(
                    "Selected preview frame rate is no longer available",
                ));
            }
            modes = matching;
        }
        // SAFETY: union is zero-valid; pixels is the selected single-planar variant.
        let mut raw: Format = unsafe { std::mem::zeroed() };
        raw.kind = 1;
        if self.extended {
            raw.data.pixels.private = PRIV_MAGIC;
        }
        self.call(G_FMT, &mut raw)?;
        if raw.kind != 1 {
            return Err(unavailable("Camera changed capture buffer type"));
        }
        // S_FMT itself may change frame rate, so save G_PARM before writing.
        let interval = self.stream_parameters()?;
        if self.frame_interval.is_some() && interval.is_none() {
            return Err(unavailable(
                "Camera cannot verify the selected preview frame rate",
            ));
        }
        if self.original.is_some() {
            return Err(unavailable(
                "Camera configuration must be restored before renegotiation",
            ));
        }
        self.original = Some(Original {
            format: raw,
            interval,
        });
        let mut last = unavailable("Camera exposes no usable preview mode");
        for mode in modes {
            match self.try_mode(mode) {
                Ok(format) => return Ok(format),
                Err(error @ crate::error::Error::Unavailable(_)) => last = error,
                Err(crate::error::Error::Io(error))
                    if error.raw_os_error() == Some(libc::EINVAL) =>
                {
                    last = error.into()
                }
                Err(error) => return Err(preview_start_error(error)),
            }
        }
        Err(last)
    }
    fn request_buffers(&mut self, count: u32) -> Result<u32> {
        if count == 0 && !self.requested {
            return Ok(0);
        }
        // SAFETY: integer-only ABI structure.
        let mut req: RequestBuffers = unsafe { std::mem::zeroed() };
        req.count = count;
        req.kind = 1;
        req.memory = 1;
        if count == 0 {
            if !self.connected_ioctl(REQBUFS, &mut req)? {
                return Ok(0);
            }
        } else {
            self.capture_ioctl(REQBUFS, &mut req)?;
        }
        self.requested = req.count > 0;
        Ok(req.count)
    }
    fn map_buffer(&mut self, index: u32) -> Result<usize> {
        if !self.requested {
            return Err(unavailable("Camera buffers are not allocated"));
        }
        if self.mappings.contains_key(&index) {
            return Err(unavailable("Camera buffer is already mapped"));
        }
        let mut b = Self::raw_buffer(index);
        self.call(QUERYBUF, &mut b)?;
        if b.index != index
            || b.kind != 1
            || b.memory != 1
            || b.length == 0
            || b.length as usize > MAX_INPUT_BYTES
        {
            return Err(unavailable("Camera returned an invalid buffer mapping"));
        }
        // SAFETY: the validated single-planar MMAP buffer uses the offset variant.
        let offset = unsafe { b.m.offset };
        // SAFETY: length/offset come from QUERYBUF on this owned device FD.
        let pointer = unsafe {
            libc::mmap(
                std::ptr::null_mut(),
                b.length as usize,
                libc::PROT_READ | libc::PROT_WRITE,
                libc::MAP_SHARED,
                self.file.as_raw_fd(),
                offset.into(),
            )
        };
        if pointer == libc::MAP_FAILED {
            return Err(std::io::Error::last_os_error().into());
        }
        let Some(pointer) = NonNull::new(pointer.cast::<u8>()) else {
            // SAFETY: even a null-valued successful mmap owns this range.
            unsafe { libc::munmap(pointer, b.length as usize) };
            return Err(unavailable("Camera mapping has a null address"));
        };
        self.mappings.insert(
            index,
            Mapping {
                pointer,
                length: b.length as usize,
            },
        );
        Ok(b.length as usize)
    }
    fn queue(&mut self, index: u32) -> Result<()> {
        if !self.mappings.contains_key(&index) {
            return Err(unavailable("Camera queue index is not mapped"));
        }
        self.dequeued.remove(&index);
        self.queued = true;
        let mut b = Self::raw_buffer(index);
        self.capture_ioctl(QBUF, &mut b)
    }
    fn stream_on(&mut self) -> Result<()> {
        if !self.requested || !self.queued {
            return Err(unavailable("Camera buffers are not queued"));
        }
        let mut kind = 1u32;
        self.capture_ioctl(STREAMON, &mut kind)
    }
    fn next_buffer(&mut self, deadline: Instant, cancel: &AtomicBool) -> Result<Option<Dequeued>> {
        loop {
            if cancel.load(Ordering::Acquire) || Instant::now() >= deadline {
                return Ok(None);
            }
            let delay = deadline
                .saturating_duration_since(Instant::now())
                .min(Duration::from_millis(25));
            let mut p = libc::pollfd {
                fd: self.file.as_raw_fd(),
                events: libc::POLLIN | libc::POLLPRI,
                revents: 0,
            };
            // SAFETY: poll receives one live pollfd for the owned camera.
            let rc = unsafe { libc::poll(&mut p, 1, delay.as_millis().max(1) as i32) };
            if rc < 0 {
                let e = std::io::Error::last_os_error();
                if e.kind() == std::io::ErrorKind::Interrupted {
                    continue;
                }
                return Err(e.into());
            }
            if rc == 0 {
                continue;
            }
            if p.revents & libc::POLLHUP != 0 {
                return Err(unavailable(CAMERA_DISCONNECTED));
            }
            if p.revents & (libc::POLLERR | libc::POLLNVAL) != 0 {
                return Err(unavailable("Camera capture disconnected or failed"));
            }
            let mut b = Self::raw_buffer(0);
            match self.capture_ioctl(DQBUF, &mut b) {
                Err(crate::error::Error::Io(e))
                    if matches!(
                        e.kind(),
                        std::io::ErrorKind::WouldBlock | std::io::ErrorKind::Interrupted
                    ) =>
                {
                    continue;
                }
                Err(e) => return Err(e),
                Ok(()) => {}
            }
            if b.kind != 1
                || b.memory != 1
                || self
                    .mappings
                    .get(&b.index)
                    .is_none_or(|m| m.length != b.length as usize)
            {
                return Err(unavailable("Camera dequeued an invalid buffer"));
            }
            self.dequeued.insert(b.index);
            return Ok(Some(Dequeued {
                index: b.index,
                bytes_used: b.bytes_used as usize,
                error: b.flags & 0x40 != 0,
            }));
        }
    }
    fn buffer(&self, index: u32) -> Result<&[u8]> {
        if !self.dequeued.contains(&index) {
            return Err(unavailable("Camera buffer is not owned by the reader"));
        }
        let m = self
            .mappings
            .get(&index)
            .ok_or_else(|| unavailable("Camera buffer is not mapped"))?;
        // SAFETY: DQBUF transferred this mapping to us; mutable queue() cannot
        // run while this slice is borrowed, and the FD is never shared.
        Ok(unsafe { std::slice::from_raw_parts(m.pointer.as_ptr(), m.length) })
    }
    fn stream_off(&mut self) -> Result<()> {
        if !self.queued {
            return Ok(());
        }
        let mut kind = 1u32;
        self.connected_ioctl(STREAMOFF, &mut kind)?;
        self.queued = false;
        self.dequeued.clear();
        Ok(())
    }
    fn unmap_buffer(&mut self, index: u32) -> Result<()> {
        let m = self
            .mappings
            .get(&index)
            .ok_or_else(|| unavailable("Camera unmap index is not owned"))?;
        // SAFETY: exact address/length from the successful mmap, not yet unmapped.
        if unsafe { libc::munmap(m.pointer.as_ptr().cast(), m.length) } != 0 {
            return Err(std::io::Error::last_os_error().into());
        }
        self.mappings.remove(&index);
        self.dequeued.remove(&index);
        Ok(())
    }
    fn release_buffers(&mut self) -> Result<()> {
        if !self.mappings.is_empty() {
            return Err(unavailable("Camera buffers are still mapped"));
        }
        if self.request_buffers(0)? != 0 {
            return Err(unavailable("Camera buffers were not released"));
        }
        Ok(())
    }
    fn restore_configuration(&mut self) -> Result<()> {
        self.restore()
    }
}
impl Drop for NativeStreamIo {
    fn drop(&mut self) {
        let _ = self.stream_off();
        let indices: Vec<_> = self.mappings.keys().copied().collect();
        for i in indices {
            let _ = self.unmap_buffer(i);
        }
        let _ = self.release_buffers();
        let _ = self.restore();
    }
}

#[cfg(test)]
mod negotiation_tests;

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn no_buffer_ownership_means_no_stream_or_release_ioctl() {
        let file = tempfile::tempfile().unwrap();
        let mut io = NativeStreamIo {
            file,
            #[cfg(test)]
            script: None,
            extended: false,
            resolution: None,
            frame_interval: None,
            original: None,
            restore_format: false,
            mappings: BTreeMap::new(),
            dequeued: BTreeSet::new(),
            requested: false,
            queued: false,
        };
        // A regular file rejects V4L2 ioctls, so success requires avoiding them.
        let off = io.stream_off();
        let release = io.release_buffers();
        assert!(off.is_ok() && release.is_ok(), "{off:?}/{release:?}");
    }
}
