//! Hold or update an in-place Logilux EQ graph on a verified PipeWire sink.
use super::{ffi, stream::Properties};
use libspa_sys as spa;
use logilux::{
    dsp::pipewire::EQ_NAMES,
    error::{Error, Result},
};
use pipewire_sys as pw;
use serde::Deserialize;
use std::{
    ffi::{CStr, CString, c_char, c_void},
    io::Write,
    mem::zeroed,
    ptr::{null, null_mut},
    time::{Duration, Instant},
};
use uuid::Uuid;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Spec {
    sink: String,
    serial: u64,
    graph: Uuid,
    gains: [f32; 10],
}

struct Watch {
    spec: Spec,
    controls: [CString; 10],
    target: Option<(u32, u32)>,
    bound: bool,
    values: [Option<f32>; 10],
    done: Option<i32>,
    error: Option<Error>,
}

fn unavailable(message: &str) -> Error {
    Error::Unavailable(message.into())
}

fn connect(spec: Spec, lease: bool) -> Result<Session> {
    if spec.serial == 0
        || spec.graph.is_nil()
        || spec.sink.is_empty()
        || spec.sink.len() > 1024
        || spec.sink.chars().any(char::is_control)
        || spec.sink.starts_with("logilux_headphones_")
        || !spec.gains.iter().all(|gain| (-12.0..=12.0).contains(gain))
    {
        return Err(Error::Protocol("Invalid in-place EQ request".into()));
    }
    let graph_name = logilux::dsp::pipewire::equalizer_instance_name(spec.graph);
    let controls = EQ_NAMES.map(|name| CString::new(format!("{graph_name}:{name}")).unwrap());
    let properties = if lease {
        Some(Properties::new(&[
            ("application.name", "Logilux playback EQ".into()),
            ("logilux.eq.sink", spec.sink.clone()),
            ("logilux.eq.serial", spec.serial.to_string()),
            ("logilux.eq.instance", spec.graph.simple().to_string()),
        ])?)
    } else {
        None
    };
    let mut session = Session::connect(
        Watch {
            spec,
            controls,
            target: None,
            bound: false,
            values: [None; 10],
            done: None,
            error: None,
        },
        properties,
    )?;
    session.bind_target()?;
    Ok(session)
}

pub(super) fn set(spec: Spec) -> Result<()> {
    let mut session = connect(spec, false)?;
    session.require_graph()?;
    session.apply_curve()?;
    println!("Verified");
    Ok(())
}

pub(super) fn start(spec: Spec) -> Result<()> {
    let mut session = connect(spec, true)?;
    session.wait_for_graph()?;
    session.apply_curve()?;
    writeln!(std::io::stdout(), "Verified")?;
    std::io::stdout().flush()?;
    session.hold_lease()
}

struct Session {
    state: Box<Watch>,
    main_loop: *mut pw::pw_main_loop,
    loop_: *mut pw::pw_loop,
    context: *mut pw::pw_context,
    core: *mut pw::pw_core,
    registry: *mut pw::pw_registry,
    node: *mut pw::pw_proxy,
    core_hook: Box<spa::spa_hook>,
    registry_hook: Box<spa::spa_hook>,
    node_hook: Box<spa::spa_hook>,
    _core_events: Box<pw::pw_core_events>,
    _registry_events: Box<pw::pw_registry_events>,
    _node_events: Box<pw::pw_node_events>,
    entered: bool,
    deadline: Instant,
}

impl Session {
    fn connect(state: Watch, mut properties: Option<Properties>) -> Result<Self> {
        let mut client = Self {
            state: Box::new(state),
            main_loop: null_mut(),
            loop_: null_mut(),
            context: null_mut(),
            core: null_mut(),
            registry: null_mut(),
            node: null_mut(),
            core_hook: Box::new(unsafe { zeroed() }),
            registry_hook: Box::new(unsafe { zeroed() }),
            node_hook: Box::new(unsafe { zeroed() }),
            _core_events: Box::new(unsafe { zeroed() }),
            _registry_events: Box::new(unsafe { zeroed() }),
            _node_events: Box::new(unsafe { zeroed() }),
            entered: false,
            deadline: Instant::now() + Duration::from_secs(3),
        };
        client._core_events.done = Some(done);
        client._core_events.error = Some(error);
        client._registry_events.global = Some(global);
        client._registry_events.global_remove = Some(removed);
        client._node_events.info = Some(info);
        client._node_events.param = Some(param);
        let data = (&mut *client.state as *mut Watch).cast();
        unsafe {
            pw::pw_init(null_mut(), null_mut());
            client.main_loop = pw::pw_main_loop_new(null());
            if client.main_loop.is_null() {
                return Err(unavailable("PipeWire main loop is unavailable"));
            }
            client.loop_ = pw::pw_main_loop_get_loop(client.main_loop);
            if client.loop_.is_null() {
                return Err(unavailable("PipeWire loop is unavailable"));
            }
            client.context = pw::pw_context_new(client.loop_, null_mut(), 0);
            if client.context.is_null() {
                return Err(unavailable("PipeWire context is unavailable"));
            }
            client.core = pw::pw_context_connect(
                client.context,
                properties.as_mut().map_or_else(null_mut, Properties::take),
                0,
            );
            if client.core.is_null() {
                return Err(unavailable("PipeWire connection is unavailable"));
            }
            ffi::checked(ffi::core_listen(
                client.core,
                &mut *client.core_hook,
                &*client._core_events,
                data,
            )?)?;
            client.registry = ffi::registry(client.core)?;
            if client.registry.is_null() {
                return Err(unavailable("PipeWire registry is unavailable"));
            }
            ffi::checked(ffi::registry_listen(
                client.registry,
                &mut *client.registry_hook,
                &*client._registry_events,
                data,
            )?)?;
            ffi::enter(client.loop_)?;
        }
        client.entered = true;
        Ok(client)
    }

    fn sync(&mut self) -> Result<()> {
        let seq = unsafe { ffi::barrier(self.core)? };
        ffi::checked(seq)?;
        loop {
            if let Some(error) = self.state.error.take() {
                return Err(error);
            }
            if self.state.done == Some(seq) {
                return Ok(());
            }
            if Instant::now() >= self.deadline {
                return Err(Error::Timeout);
            }
            ffi::checked(unsafe { ffi::iterate(self.loop_)? })?;
        }
    }

    fn bind_target(&mut self) -> Result<()> {
        self.sync()?;
        let (id, version) = self
            .state
            .target
            .ok_or_else(|| unavailable("Selected PipeWire sink disappeared"))?;
        self.node =
            unsafe { ffi::bind(self.registry, id, c"PipeWire:Interface:Node", version)? }.cast();
        if self.node.is_null() {
            return Err(unavailable("Could not bind the selected PipeWire sink"));
        }
        ffi::checked(unsafe {
            ffi::node_listen(
                self.node.cast(),
                &mut *self.node_hook,
                &*self._node_events,
                (&mut *self.state as *mut Watch).cast(),
            )?
        })?;
        self.sync()?;
        if !self.state.bound || unsafe { pw::pw_proxy_get_bound_id(self.node) } != id {
            return Err(unavailable(
                "Selected PipeWire sink identity could not be verified",
            ));
        }
        Ok(())
    }

    fn read_curve(&mut self) -> Result<bool> {
        self.state.values = [None; 10];
        ffi::checked(unsafe { ffi::enum_node_props(self.node)? })?;
        self.sync()?;
        Ok(self.state.values.iter().all(Option::is_some))
    }

    fn require_graph(&mut self) -> Result<()> {
        if !self.read_curve()? {
            return Err(unavailable(
                "Selected sink has no matching Logilux EQ graph",
            ));
        }
        Ok(())
    }

    fn wait_for_graph(&mut self) -> Result<()> {
        loop {
            match self.read_curve() {
                Ok(true) => return Ok(()),
                Ok(false) if Instant::now() < self.deadline => {
                    std::thread::sleep(Duration::from_millis(20));
                }
                Ok(false) | Err(Error::Timeout) => {
                    return Err(unavailable(
                        "WirePlumber did not attach the Logilux EQ graph",
                    ));
                }
                Err(error) => return Err(error),
            }
        }
    }

    fn apply_curve(&mut self) -> Result<()> {
        self.write_curve()?;
        self.require_graph()?;
        if self.state.values != self.state.spec.gains.map(Some) {
            return Err(unavailable(
                "PipeWire EQ control readback differs from the request",
            ));
        }
        Ok(())
    }

    fn hold_lease(&mut self) -> Result<()> {
        let mut stdin = libc::pollfd {
            fd: libc::STDIN_FILENO,
            events: libc::POLLIN,
            revents: 0,
        };
        loop {
            if let Some(error) = self.state.error.take() {
                return Err(error);
            }
            let result = unsafe { libc::poll(&mut stdin, 1, 0) };
            if result > 0 {
                // The caller holds stdin open for the life of the effect.
                // EOF or an unexpected message closes this connection.
                return Ok(());
            }
            if result < 0 {
                let error = std::io::Error::last_os_error();
                if error.kind() != std::io::ErrorKind::Interrupted {
                    return Err(error.into());
                }
            }
            ffi::checked(unsafe { ffi::iterate(self.loop_)? })?;
        }
    }

    fn write_curve(&mut self) -> Result<()> {
        // The aligned stack storage and all strings live until the native
        // client has copied the request. Only the ten owned controls are set.
        let mut storage = [0u64; 128];
        let mut builder = unsafe { zeroed() };
        let mut object = unsafe { zeroed() };
        let mut params = unsafe { zeroed() };
        unsafe {
            spa::spa_pod_builder_init(&mut builder, storage.as_mut_ptr().cast(), 1024);
            ffi::checked(spa::spa_pod_builder_push_object(
                &mut builder,
                &mut object,
                spa::SPA_TYPE_OBJECT_Props,
                spa::SPA_PARAM_Props,
            ))?;
            ffi::checked(spa::spa_pod_builder_prop(
                &mut builder,
                spa::SPA_PROP_params,
                0,
            ))?;
            ffi::checked(spa::spa_pod_builder_push_struct(&mut builder, &mut params))?;
            for (name, gain) in self.state.controls.iter().zip(self.state.spec.gains) {
                ffi::checked(spa::spa_pod_builder_string(&mut builder, name.as_ptr()))?;
                ffi::checked(spa::spa_pod_builder_float(&mut builder, gain))?;
            }
            if spa::spa_pod_builder_pop(&mut builder, &mut params).is_null() {
                return Err(unavailable("Cannot build the in-place EQ controls"));
            }
            let pod = spa::spa_pod_builder_pop(&mut builder, &mut object);
            if pod.is_null() {
                return Err(unavailable("Cannot build the in-place EQ controls"));
            }
            ffi::checked(ffi::set_node_props(self.node, pod.cast())?)?;
        }
        self.sync()
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        unsafe {
            ffi::remove_hook(&mut self.node_hook);
            ffi::remove_hook(&mut self.registry_hook);
            ffi::remove_hook(&mut self.core_hook);
            if !self.node.is_null() {
                pw::pw_proxy_destroy(self.node);
            }
            if !self.registry.is_null() {
                pw::pw_proxy_destroy(self.registry.cast());
            }
            if !self.core.is_null() {
                pw::pw_core_disconnect(self.core);
            }
            if !self.context.is_null() {
                pw::pw_context_destroy(self.context);
            }
            if self.entered {
                let _ = ffi::leave(self.loop_);
            }
            if !self.main_loop.is_null() {
                pw::pw_main_loop_destroy(self.main_loop);
            }
        }
    }
}

unsafe extern "C" fn done(data: *mut c_void, id: u32, seq: i32) {
    if id == pw::PW_ID_CORE {
        unsafe { &mut *data.cast::<Watch>() }.done = Some(seq);
    }
}

unsafe extern "C" fn error(data: *mut c_void, _id: u32, _seq: i32, status: i32, _: *const c_char) {
    unsafe { &mut *data.cast::<Watch>() }.error = Some(Error::Unavailable(format!(
        "PipeWire EQ operation failed ({status})"
    )));
}

unsafe extern "C" fn global(
    data: *mut c_void,
    id: u32,
    _: u32,
    kind: *const c_char,
    version: u32,
    props: *const spa::spa_dict,
) {
    if kind.is_null() || unsafe { CStr::from_ptr(kind) } != c"PipeWire:Interface:Node" {
        return;
    }
    let state = unsafe { &mut *data.cast::<Watch>() };
    match unsafe { ffi::dictionary(props) } {
        Ok(props) if serial(&props) == Some(state.spec.serial) => {
            if state.target.is_some() {
                state.error = Some(unavailable("Selected PipeWire sink identity is ambiguous"));
            } else {
                state.target = Some((id, version));
            }
        }
        Ok(_) => {}
        Err(error) => state.error = Some(error),
    }
}

unsafe extern "C" fn removed(data: *mut c_void, id: u32) {
    let state = unsafe { &mut *data.cast::<Watch>() };
    if state.target.is_some_and(|(target, _)| target == id) {
        state.error = Some(unavailable("Selected PipeWire sink disappeared"));
    }
}

unsafe extern "C" fn info(data: *mut c_void, info: *const pw::pw_node_info) {
    let state = unsafe { &mut *data.cast::<Watch>() };
    let Some(info) = (unsafe { info.as_ref() }) else {
        return;
    };
    if info.change_mask & u64::from(pw::PW_NODE_CHANGE_MASK_PROPS) == 0 {
        return;
    }
    let verified = unsafe { ffi::dictionary(info.props) }.is_ok_and(|props| {
        state.target.is_some_and(|(id, _)| id == info.id)
            && serial(&props) == Some(state.spec.serial)
            && props.get("node.name").and_then(|v| v.as_str()) == Some(&state.spec.sink)
            && props.get("media.class").and_then(|v| v.as_str()) == Some("Audio/Sink")
    });
    if verified {
        state.bound = true;
    } else {
        state.error = Some(unavailable("Selected PipeWire sink identity changed"));
    }
}

unsafe extern "C" fn param(
    data: *mut c_void,
    _: i32,
    id: u32,
    _: u32,
    _: u32,
    pod: *const spa::spa_pod,
) {
    if id != spa::SPA_PARAM_Props
        || pod.is_null()
        || !unsafe { spa::spa_pod_is_object_type(pod, spa::SPA_TYPE_OBJECT_Props) }
    {
        return;
    }
    let state = unsafe { &mut *data.cast::<Watch>() };
    let mut parser = unsafe { zeroed() };
    let mut frame = unsafe { zeroed() };
    unsafe {
        let property = spa::spa_pod_find_prop(pod, null(), spa::SPA_PROP_params);
        let Some(property) = property.as_ref() else {
            return;
        };
        spa::spa_pod_parser_pod(&mut parser, &property.value);
        if spa::spa_pod_parser_push_struct(&mut parser, &mut frame) < 0 {
            return;
        }
        loop {
            let mut name = null();
            let mut value = null_mut();
            if spa::spa_pod_parser_get_string(&mut parser, &mut name) < 0
                || spa::spa_pod_parser_get_pod(&mut parser, &mut value) < 0
                || name.is_null()
                || value.is_null()
            {
                break;
            }
            let name = CStr::from_ptr(name);
            if let Some(index) = state.controls.iter().position(|key| key.as_c_str() == name) {
                let mut gain = 0.;
                if spa::spa_pod_get_float(value, &mut gain) < 0
                    || !gain.is_finite()
                    || state.values[index].replace(gain).is_some()
                {
                    state.error = Some(unavailable(
                        "PipeWire returned invalid or duplicate EQ controls",
                    ));
                    return;
                }
            }
        }
    }
}

fn serial(props: &serde_json::Map<String, serde_json::Value>) -> Option<u64> {
    props.get("object.serial")?.as_str()?.parse().ok()
}
