//! Owns the client, callbacks and native links. PipeWire callbacks run on this
//! entered loop thread: RT_PROCESS is deliberately absent. State uses UnsafeCell
//! so C may update it during iterate without aliasing a Rust state reference.
use super::{
    CaptureSpec, Spec, ffi,
    graph::{self, Binding, State},
};
use libspa_sys as spa;
use logilux::audio_layout::ChannelLayout;
use logilux::error::{Error, Result};
use pipewire_sys as pw;
use std::{
    cell::UnsafeCell,
    collections::HashMap,
    ffi::{CString, c_void},
    fs::File,
    os::fd::FromRawFd,
    ptr,
    time::{Duration, Instant},
};

pub(super) struct Properties(*mut pw::pw_properties);
#[derive(Clone, Copy)]
enum Role {
    Playback(ChannelLayout),
    Capture(logilux::capture::SourceLayout),
    Source,
}
pub(super) fn positions(layout: ChannelLayout) -> &'static [u32] {
    use spa::{
        SPA_AUDIO_CHANNEL_AUX0 as AUX0, SPA_AUDIO_CHANNEL_AUX1 as AUX1, SPA_AUDIO_CHANNEL_FC as FC,
        SPA_AUDIO_CHANNEL_FL as FL, SPA_AUDIO_CHANNEL_FR as FR, SPA_AUDIO_CHANNEL_LFE as LFE,
        SPA_AUDIO_CHANNEL_MONO as MONO, SPA_AUDIO_CHANNEL_RL as RL, SPA_AUDIO_CHANNEL_RR as RR,
        SPA_AUDIO_CHANNEL_SL as SL, SPA_AUDIO_CHANNEL_SR as SR,
    };
    match layout {
        ChannelLayout::Mono => &[MONO],
        ChannelLayout::Stereo => &[FL, FR],
        ChannelLayout::AuxMono => &[AUX0],
        ChannelLayout::AuxStereo => &[AUX0, AUX1],
        ChannelLayout::Surround51 => &[FL, FR, FC, LFE, RL, RR],
        ChannelLayout::Surround71 => &[FL, FR, FC, LFE, RL, RR, SL, SR],
    }
}
impl Properties {
    pub(super) fn new(pairs: &[(&str, String)]) -> Result<Self> {
        let keys = pairs
            .iter()
            .map(|(k, _)| CString::new(*k))
            .collect::<std::result::Result<Vec<_>, _>>()
            .map_err(|_| Error::Protocol("Native property key is invalid".into()))?;
        let values = pairs
            .iter()
            .map(|(_, v)| CString::new(v.as_str()))
            .collect::<std::result::Result<Vec<_>, _>>()
            .map_err(|_| Error::Protocol("Native property value is invalid".into()))?;
        let items: Vec<_> = keys
            .iter()
            .zip(values.iter())
            .map(|(k, v)| spa::spa_dict_item {
                key: k.as_ptr(),
                value: v.as_ptr(),
            })
            .collect();
        let dict = spa::spa_dict {
            flags: 0,
            n_items: items.len() as u32,
            items: items.as_ptr(),
        };
        let props = unsafe { pw::pw_properties_new_dict(&dict) };
        if props.is_null() {
            return Err(Error::Unavailable(
                "Native properties could not be allocated".into(),
            ));
        }
        Ok(Self(props))
    }
    pub(super) fn take(&mut self) -> *mut pw::pw_properties {
        std::mem::replace(&mut self.0, ptr::null_mut())
    }

    pub(super) unsafe fn update_core(&self, core: *mut pw::pw_core) -> Result<()> {
        ffi::checked(unsafe { pw::pw_core_update_properties(core, &(*self.0).dict) })
    }
}
impl Drop for Properties {
    fn drop(&mut self) {
        if !self.0.is_null() {
            unsafe { pw::pw_properties_free(self.0) };
        }
    }
}
fn nonblocking(fd: i32) -> Result<()> {
    let flags = unsafe { libc::fcntl(fd, libc::F_GETFL) };
    if flags < 0 || unsafe { libc::fcntl(fd, libc::F_SETFL, flags | libc::O_NONBLOCK) } < 0 {
        return Err(std::io::Error::last_os_error().into());
    }
    Ok(())
}
pub struct Native {
    state: Box<UnsafeCell<State>>,
    mainloop: *mut pw::pw_main_loop,
    loop_: *mut pw::pw_loop,
    core: *mut pw::pw_core,
    stream: *mut pw::pw_stream,
    registry: *mut pw::pw_registry,
    registry_hook: Box<spa::spa_hook>,
    core_hook: Box<spa::spa_hook>,
    _registry_events: Box<pw::pw_registry_events>,
    _core_events: Box<pw::pw_core_events>,
    _stream_events: Box<pw::pw_stream_events>,
    bindings: HashMap<u32, Binding>,
    links: Vec<*mut pw::pw_proxy>,
    barrier: Option<i32>,
    draining: Option<Instant>,
    entered: bool,
    names: (String, String),
}
impl Native {
    pub fn state(&self) -> &State {
        unsafe { &*self.state.get() }
    }
    pub fn state_mut(&mut self) -> &mut State {
        unsafe { &mut *self.state.get() }
    }
    pub fn source_has_consumers(&self) -> bool {
        let own = unsafe { pw::pw_stream_get_node_id(self.stream) };
        self.state().globals.values().any(|g| {
            g.kind == graph::Kind::Link
                && g.properties
                    .get("link.output.node")
                    .and_then(|v| v.as_u64().or_else(|| v.as_str()?.parse().ok()))
                    == Some(u64::from(own))
        })
    }
    pub fn new(spec: &Spec) -> Result<Self> {
        Self::new_stream(
            &spec.name,
            Some((&spec.target.name, spec.target.serial)),
            Role::Playback(spec.target.layout.require_stereo()?),
            false,
        )
    }
    pub fn capture(spec: &CaptureSpec) -> Result<Self> {
        Self::new_stream(
            &spec.name,
            Some((&spec.target.node, spec.target.serial)),
            Role::Capture(spec.target.layout),
            spec.target.monitor,
        )
    }
    pub fn source(name: &str) -> Result<Self> {
        Self::new_stream(name, None, Role::Source, false)
    }
    fn new_stream(
        name: &str,
        target: Option<(&str, u64)>,
        role: Role,
        monitor: bool,
    ) -> Result<Self> {
        let capture = matches!(role, Role::Capture(_));
        let source = matches!(role, Role::Source);
        let layout = match role {
            Role::Capture(layout) => layout,
            Role::Source => logilux::capture::SourceLayout::Mono,
            Role::Playback(layout) => layout,
        };
        let parent = unsafe { libc::getppid() };
        if parent <= 1
            || unsafe { libc::prctl(libc::PR_SET_PDEATHSIG, libc::SIGKILL) } < 0
            || unsafe { libc::getppid() } != parent
        {
            return Err(Error::Unavailable("Native audio owner is absent".into()));
        }
        nonblocking(0)?;
        nonblocking(1)?;
        let fd = unsafe { libc::fcntl(0, libc::F_DUPFD_CLOEXEC, 3) };
        if fd < 0 {
            return Err(std::io::Error::last_os_error().into());
        }
        let input = unsafe { File::from_raw_fd(fd) };
        let mut native = Self {
            state: Box::new(UnsafeCell::new(State::new(input))),
            mainloop: ptr::null_mut(),
            loop_: ptr::null_mut(),
            core: ptr::null_mut(),
            stream: ptr::null_mut(),
            registry: ptr::null_mut(),
            registry_hook: Box::new(unsafe { std::mem::zeroed() }),
            core_hook: Box::new(unsafe { std::mem::zeroed() }),
            _registry_events: Box::new(unsafe { std::mem::zeroed() }),
            _core_events: Box::new(unsafe { std::mem::zeroed() }),
            _stream_events: Box::new(unsafe { std::mem::zeroed() }),
            bindings: HashMap::new(),
            links: Vec::new(),
            barrier: None,
            draining: None,
            entered: false,
            names: (name.into(), target.map_or("", |t| t.0).into()),
        };
        native.state_mut().publishing = source;
        if capture {
            let fd = unsafe { libc::fcntl(1, libc::F_DUPFD_CLOEXEC, 3) };
            if fd < 0 {
                return Err(std::io::Error::last_os_error().into());
            }
            native.state_mut().capture_layout = Some(layout);
            native.state_mut().output = Some(unsafe { File::from_raw_fd(fd) });
        }
        unsafe {
            pw::pw_init(ptr::null_mut(), ptr::null_mut());
        }
        native.mainloop = unsafe { pw::pw_main_loop_new(ptr::null()) };
        if native.mainloop.is_null() {
            return Err(Error::Unavailable("Native loop creation failed".into()));
        }
        native.loop_ = unsafe { pw::pw_main_loop_get_loop(native.mainloop) };
        if native.loop_.is_null() {
            return Err(Error::Unavailable("Native loop is absent".into()));
        }
        let mut pairs = vec![
            ("media.type", "Audio".into()),
            (
                "media.category",
                if capture { "Capture" } else { "Playback" }.into(),
            ),
            ("media.role", "Music".into()),
            ("node.name", name.into()),
            ("stream.capture.sink", monitor.to_string()),
            ("node.autoconnect", "false".into()),
            ("node.dont-fallback", "true".into()),
            ("node.dont-reconnect", "true".into()),
            ("node.dont-move", "true".into()),
            ("node.follow-default-target", "false".into()),
            ("object.linger", "false".into()),
            ("node.latency", "256/48000".into()),
        ];
        if let Some((_, serial)) = target {
            pairs.push(("target.object", serial.to_string()));
        }
        if source {
            pairs.extend([
                ("media.class", "Audio/Source".into()),
                ("node.description", "Logilux Microphone".into()),
                ("device.description", "Logilux Microphone".into()),
                ("node.virtual", "true".into()),
                // Keep the opt-in export below real inputs in automatic routing.
                ("priority.session", "-10000".into()),
                ("node.always-process", "true".into()),
                ("node.pause-on-idle", "false".into()),
                ("node.want-driver", "true".into()),
                ("node.group", "pipewire.dummy".into()),
            ]);
        }
        let mut props = Properties::new(&pairs)?;
        native._stream_events.process = Some(if capture { capture_process } else { process });
        native._stream_events.io_changed = Some(io_changed);
        native._stream_events.state_changed = Some(changed);
        native._stream_events.drained = Some(drained);
        native.stream = unsafe {
            pw::pw_stream_new_simple(
                native.loop_,
                if capture || source {
                    c"Logilux microphone"
                } else {
                    c"Logilux playback"
                }
                .as_ptr(),
                props.take(),
                &*native._stream_events,
                native.state.get().cast(),
            )
        };
        if native.stream.is_null() {
            return Err(Error::Unavailable("Native stream creation failed".into()));
        }
        native.state_mut().stream = native.stream;
        // Context stream.properties may override initial constructor properties.
        // Reapply our routing contract before connecting; never autoconnect.
        let props = Properties::new(&pairs)?;
        ffi::checked(unsafe { pw::pw_stream_update_properties(native.stream, &(*props.0).dict) })?;
        let mut info: spa::spa_audio_info_raw = unsafe { std::mem::zeroed() };
        info.format = spa::SPA_AUDIO_FORMAT_F32_LE;
        info.rate = 48000;
        let positions = positions(layout);
        info.channels = positions.len() as u32;
        info.position[..positions.len()].copy_from_slice(positions);
        let mut storage = [0u64; 128];
        let mut builder: spa::spa_pod_builder = unsafe { std::mem::zeroed() };
        unsafe {
            spa::spa_pod_builder_init(
                &mut builder,
                storage.as_mut_ptr().cast(),
                std::mem::size_of_val(&storage) as u32,
            );
        }
        let param = unsafe {
            // Older headers take a mutable pointer; newer ones take const.
            spa::spa_format_audio_raw_build(
                &mut builder,
                spa::SPA_PARAM_EnumFormat,
                ptr::addr_of_mut!(info),
            )
        };
        if param.is_null() {
            return Err(Error::Unavailable(
                "Native PCM format creation failed".into(),
            ));
        }
        let mut params = [param.cast_const()];
        ffi::checked(unsafe {
            pw::pw_stream_connect(
                native.stream,
                if capture {
                    spa::SPA_DIRECTION_INPUT
                } else {
                    spa::SPA_DIRECTION_OUTPUT
                },
                u32::MAX,
                pw::pw_stream_flags_PW_STREAM_FLAG_MAP_BUFFERS
                    | pw::pw_stream_flags_PW_STREAM_FLAG_DONT_RECONNECT,
                params.as_mut_ptr(),
                1,
            )
        })?;
        native.core = unsafe { pw::pw_stream_get_core(native.stream) };
        if native.core.is_null() {
            return Err(Error::Unavailable("Native core is absent".into()));
        }
        native._core_events.done = Some(graph::core_done);
        native._core_events.error = Some(graph::core_error);
        ffi::checked(unsafe {
            ffi::core_listen(
                native.core,
                &mut *native.core_hook,
                &*native._core_events,
                native.state.get().cast(),
            )?
        })?;
        native.registry = unsafe { ffi::registry(native.core)? };
        if native.registry.is_null() {
            return Err(Error::Unavailable("Native registry is absent".into()));
        }
        native._registry_events.global = Some(graph::global);
        native._registry_events.global_remove = Some(graph::global_remove);
        ffi::checked(unsafe {
            ffi::registry_listen(
                native.registry,
                &mut *native.registry_hook,
                &*native._registry_events,
                native.state.get().cast(),
            )?
        })?;
        unsafe {
            ffi::enter(native.loop_)?;
        }
        native.entered = true;
        Ok(native)
    }
    pub fn iterate(&mut self) -> Result<()> {
        ffi::checked(unsafe { ffi::iterate(self.loop_)? })
    }
    pub fn bind_objects(&mut self) -> Result<()> {
        // Subscribe only to the route and its owning client/links. A short-lived
        // unrelated registry global can vanish before a bind reaches the server.
        let mut relevant = self.state().relevant_ids(&self.names.0, &self.names.1);
        relevant.extend(self.owned_link_ids());
        let removed: Vec<_> = self
            .bindings
            .iter()
            .filter(|(id, b)| {
                self.state()
                    .globals
                    .get(id)
                    .is_none_or(|g| g.generation != b.generation)
                    || self.state().subscription_errors.contains(id)
                    || !relevant.contains(id)
            })
            .map(|(&id, _)| id)
            .collect();
        for id in removed {
            self.bindings.remove(&id);
            if self.state_mut().rows.remove(&id).is_some() {
                self.state_mut().revision = self.state().revision.wrapping_add(1);
            }
        }
        self.state_mut().subscription_errors.clear();
        let pending: Vec<_> = self
            .state()
            .globals
            .iter()
            .filter(|(id, _)| relevant.contains(id) && !self.bindings.contains_key(id))
            .map(|(&id, g)| (id, g.clone()))
            .collect();
        for (id, global) in pending {
            let binding = unsafe { Binding::new(self.registry, self.state.get(), id, &global)? };
            self.bindings.insert(id, binding);
        }
        let resources = self
            .bindings
            .iter()
            .filter(|(id, _)| relevant.contains(id))
            .map(|(&id, b)| (b.resource_id(), id))
            .collect();
        self.state_mut().needed_resources = resources;
        Ok(())
    }
    pub fn owned_link_ids(&self) -> Vec<u32> {
        self.links
            .iter()
            .map(|&proxy| unsafe { pw::pw_proxy_get_bound_id(proxy) })
            .filter(|&id| id != u32::MAX)
            .collect()
    }
    pub fn create_links(&mut self, pairs: impl IntoIterator<Item = (u32, u32)>) -> Result<()> {
        for (output, input) in pairs {
            // With no node property, link-factory resolves these as GLOBAL port
            // IDs. Node-local port.id and global IDs must not be interchanged.
            let props = Properties::new(&[
                ("link.output.port", output.to_string()),
                ("link.input.port", input.to_string()),
                ("object.linger", "false".into()),
                ("link.passive", "false".into()),
            ])?;
            let proxy = unsafe { ffi::create_link(self.core, &(*props.0).dict)? };
            if proxy.is_null() {
                return Err(Error::Unavailable("Native link creation failed".into()));
            }
            self.links.push(proxy);
            let resource = unsafe { pw::pw_proxy_get_id(proxy) };
            self.state_mut().link_resources.insert(resource);
        }
        Ok(())
    }
    pub fn clear_links(&mut self) -> Result<()> {
        self.state_mut().link_resources.clear();
        for proxy in self.links.drain(..) {
            unsafe {
                pw::pw_proxy_destroy(proxy);
            }
        }
        self.barrier = Some(unsafe { ffi::barrier(self.core)? });
        Ok(())
    }
    pub fn barrier_pending(&mut self) -> bool {
        if let Some(seq) = self.barrier {
            if let Some(index) = self.state().completed.iter().position(|&s| s == seq) {
                self.state_mut().completed.remove(index);
                self.barrier = None;
            } else {
                return true;
            }
        }
        false
    }
    pub fn drain(&mut self) -> Result<()> {
        if self.draining.is_none() {
            ffi::checked(unsafe { pw::pw_stream_flush(self.stream, true) })?;
            self.draining = Some(Instant::now());
        }
        Ok(())
    }
    pub fn drain_timed_out(&self) -> bool {
        self.draining
            .is_some_and(|start| start.elapsed() > Duration::from_millis(800))
    }
}
impl Drop for Native {
    fn drop(&mut self) {
        self.state_mut().announced = false;
        self.state_mut().gate = None;
        self.state_mut().capture_gate = None;
        self.state_mut().source_gate = None;
        // Callback state/tables outlive every proxy and the stream. No state
        // reference is held while a library destructor can dispatch callbacks.
        for proxy in self.links.drain(..) {
            unsafe {
                pw::pw_proxy_destroy(proxy);
            }
        }
        self.bindings.clear();
        unsafe {
            ffi::remove_hook(&mut self.registry_hook);
            ffi::remove_hook(&mut self.core_hook);
            if !self.registry.is_null() {
                pw::pw_proxy_destroy(self.registry.cast());
            }
            if !self.stream.is_null() {
                pw::pw_stream_destroy(self.stream);
            }
            if self.entered {
                let _ = ffi::leave(self.loop_);
            }
            if !self.mainloop.is_null() {
                pw::pw_main_loop_destroy(self.mainloop);
            }
        }
    }
}

unsafe extern "C" fn changed(
    data: *mut c_void,
    _old: pw::pw_stream_state,
    new: pw::pw_stream_state,
    _error: *const std::ffi::c_char,
) {
    if data.is_null() {
        return;
    }
    let state = unsafe { &mut *data.cast::<State>() };
    if new < 0 || (new == 0 && state.connected) {
        state.fail("Native audio stream disconnected");
    }
    if new >= 2 {
        state.connected = true;
    }
}
unsafe extern "C" fn io_changed(data: *mut c_void, id: u32, pointer: *mut c_void, size: u32) {
    if data.is_null() {
        return;
    }
    let state = unsafe { &mut *data.cast::<State>() };
    if id == spa::SPA_IO_RateMatch {
        state.rate_match = if !pointer.is_null()
            && size as usize >= std::mem::size_of::<spa::spa_io_rate_match>()
        {
            pointer.cast()
        } else {
            ptr::null_mut()
        };
    }
    if id == spa::SPA_IO_Position {
        state.position =
            if !pointer.is_null() && size as usize >= std::mem::size_of::<spa::spa_io_position>() {
                pointer.cast()
            } else {
                ptr::null_mut()
            };
    }
}
unsafe extern "C" fn drained(data: *mut c_void) {
    if !data.is_null() {
        unsafe { &mut *data.cast::<State>() }.drained = true;
    }
}
unsafe extern "C" fn process(data: *mut c_void) {
    if data.is_null() {
        return;
    }
    let state_ptr = data.cast::<State>();
    let stream = unsafe { (*state_ptr).stream };
    if stream.is_null() {
        return;
    }
    let buffer = unsafe { pw::pw_stream_dequeue_buffer(stream) };
    if buffer.is_null() {
        return;
    }
    // The dequeued memory belongs to PipeWire until queue_buffer. No pointer
    // into it survives this callback, and no Rust state borrow spans that call.
    {
        let state = unsafe { &mut *state_ptr };
        let raw = unsafe { (*buffer).buffer };
        if raw.is_null() || unsafe { (*raw).n_datas } != 1 || unsafe { (*raw).datas.is_null() } {
            state.fail("Native playback buffer layout is invalid");
        } else {
            let audio = unsafe { &mut *(*raw).datas };
            if audio.chunk.is_null() || audio.data.is_null() {
                state.fail("Native playback buffer is not mapped");
            } else {
                let requested = if state.rate_match.is_null() {
                    None
                } else {
                    Some(unsafe { ptr::read_volatile(ptr::addr_of!((*state.rate_match).size)) })
                };
                let clock = if state.position.is_null() {
                    None
                } else {
                    Some(super::timing::Clock {
                        duration: unsafe {
                            ptr::read_volatile(ptr::addr_of!((*state.position).clock.duration))
                        },
                        num: unsafe {
                            ptr::read_volatile(ptr::addr_of!((*state.position).clock.rate.num))
                        },
                        denom: unsafe {
                            ptr::read_volatile(ptr::addr_of!((*state.position).clock.rate.denom))
                        },
                    })
                };
                let stride = if state.publishing { 4 } else { 8 };
                let frames = match state
                    .scheduler
                    .frames(audio.maxsize, stride, requested, clock)
                {
                    Ok(frames) => frames,
                    Err(error) => {
                        state.fail(error);
                        0
                    }
                };
                state.timing_ready = frames > 0;
                if state.publishing && frames > 0 {
                    state.source_tick = Some((Instant::now(), frames));
                }
                if state.announced && !state.timing_ready && !state.publishing {
                    state.fail("Native playback timing is unavailable");
                }
                let mut size = frames * stride as usize;
                let bytes =
                    unsafe { std::slice::from_raw_parts_mut(audio.data.cast::<u8>(), size) };
                bytes.fill(0);
                if state.error.is_some() || state.end {
                    size = 0;
                } else if state.announced && state.checked == state.revision {
                    if state.publishing {
                        if let Some(gate) = &mut state.source_gate {
                            match gate.render(bytes) {
                                Ok(true) => {
                                    state.end = true;
                                    size = 0;
                                }
                                Ok(false) => {}
                                Err(error) => {
                                    state.fail(error);
                                    size = 0;
                                }
                            }
                        } else {
                            state.fail("Native source gate is absent");
                            size = 0;
                        }
                    } else if let Some(gate) = &mut state.gate {
                        match gate.render(&mut state.input, bytes) {
                            Ok(report) => {
                                if report.end {
                                    state.end = true;
                                    size = 0;
                                }
                            }
                            Err(error) => {
                                state.fail(error);
                                size = 0;
                            }
                        }
                    } else {
                        state.fail("Native playback gate is absent");
                        size = 0;
                    }
                }
                unsafe {
                    (*audio.chunk).offset = 0;
                    (*audio.chunk).stride = stride as i32;
                    (*audio.chunk).size = size as u32;
                    (*buffer).size = (size / stride as usize) as u64;
                }
            }
        }
    }
    unsafe {
        pw::pw_stream_queue_buffer(stream, buffer);
    }
}

unsafe extern "C" fn capture_process(data: *mut c_void) {
    if data.is_null() {
        return;
    }
    let state_ptr = data.cast::<State>();
    let stream = unsafe { (*state_ptr).stream };
    if stream.is_null() {
        return;
    }
    let buffer = unsafe { pw::pw_stream_dequeue_buffer(stream) };
    if buffer.is_null() {
        return;
    }
    {
        let state = unsafe { &mut *state_ptr };
        let raw = unsafe { (*buffer).buffer };
        let result = (|| -> Result<()> {
            if raw.is_null() || unsafe { (*raw).n_datas } != 1 || unsafe { (*raw).datas.is_null() }
            {
                return Err(Error::Protocol("Capture buffer layout is invalid".into()));
            }
            let audio = unsafe { &*(*raw).datas };
            if audio.chunk.is_null() || audio.data.is_null() {
                return Err(Error::Protocol("Capture buffer is not mapped".into()));
            }
            let chunk = unsafe { &*audio.chunk };
            let layout = state
                .capture_layout
                .ok_or_else(|| Error::Protocol("Capture channel layout is absent".into()))?;
            let span = super::capture_chunk::span(
                audio.maxsize,
                chunk.offset,
                chunk.size,
                chunk.stride,
                chunk.flags,
                layout.frame_bytes(),
            )?;
            let (offset, size) = (span.offset, span.size);
            if size > 0 {
                state.timing_ready = true;
            }
            if state.error.is_none() && state.announced && state.revision == state.checked {
                static SILENCE: [u8; 65536] = [0; 65536];
                let bytes = if span.silence {
                    &SILENCE[..size]
                } else {
                    unsafe { std::slice::from_raw_parts(audio.data.cast::<u8>().add(offset), size) }
                };
                let gate = state
                    .capture_gate
                    .as_mut()
                    .ok_or_else(|| Error::Protocol("Capture PCM gate is absent".into()))?;
                let output = state
                    .output
                    .as_mut()
                    .ok_or_else(|| Error::Protocol("Capture output is absent".into()))?;
                gate.forward(bytes, output)?;
            }
            Ok(())
        })();
        if let Err(error) = result {
            state.fail(error);
        }
    }
    unsafe {
        pw::pw_stream_queue_buffer(stream, buffer);
    }
}
