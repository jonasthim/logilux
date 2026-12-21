//! Inspect only the selected QA node and registry identities. Binding every
//! global during a session-manager restart can stall generic registry tools.
#[allow(dead_code)]
#[path = "../../src/native_audio/ffi.rs"]
mod ffi;

use libspa_sys as spa;
use logilux::error::{Error, Result};
use pipewire_sys as pw;
use serde::Serialize;
use std::{
    cell::UnsafeCell,
    collections::{BTreeMap, BTreeSet},
    ffi::{CStr, c_char, c_void},
    mem::zeroed,
    ptr::{null, null_mut},
    time::{Duration, Instant},
};

#[derive(Serialize, Clone)]
struct Endpoint {
    id: u32,
    serial: String,
    name: String,
    class: String,
    #[serde(skip)]
    version: u32,
}

#[derive(Default)]
struct State {
    done: Option<i32>,
    error: Option<Error>,
    markers: BTreeMap<u32, String>,
    endpoints: BTreeMap<u32, Endpoint>,
    bound: Option<u32>,
    node_state: Option<String>,
    props_sequence: Option<i32>,
    props_seen: bool,
    controls: BTreeSet<String>,
}

unsafe extern "C" fn done(data: *mut c_void, id: u32, seq: i32) {
    if id == pw::PW_ID_CORE {
        unsafe { &mut *data.cast::<State>() }.done = Some(seq);
    }
}

unsafe extern "C" fn error(data: *mut c_void, _: u32, _: i32, status: i32, _: *const c_char) {
    unsafe { &mut *data.cast::<State>() }.error = Some(Error::Unavailable(format!(
        "PipeWire inspection failed ({status})"
    )));
}

unsafe extern "C" fn global(
    data: *mut c_void,
    id: u32,
    _: u32,
    kind: *const c_char,
    version: u32,
    properties: *const spa::spa_dict,
) {
    if kind.is_null() {
        return;
    }
    let kind = unsafe { CStr::from_ptr(kind) };
    if kind != c"PipeWire:Interface:Metadata" && kind != c"PipeWire:Interface:Node" {
        return;
    }
    let state = unsafe { &mut *data.cast::<State>() };
    let Ok(props) = (unsafe { ffi::dictionary(properties) }) else {
        return;
    };
    let property = |name| props.get(name).and_then(|value| value.as_str());
    let Some(serial) = property("object.serial") else {
        return;
    };
    if kind == c"PipeWire:Interface:Metadata" {
        if property("metadata.name") == Some("logilux-in-place-eq-v2") {
            state.markers.insert(id, serial.into());
        }
    } else if let (Some(name), Some(class @ ("Audio/Sink" | "Audio/Source"))) =
        (property("node.name"), property("media.class"))
    {
        state.endpoints.insert(
            id,
            Endpoint {
                id,
                serial: serial.into(),
                name: name.into(),
                class: class.into(),
                version,
            },
        );
    }
}

unsafe extern "C" fn removed(data: *mut c_void, id: u32) {
    let state = unsafe { &mut *data.cast::<State>() };
    state.markers.remove(&id);
    state.endpoints.remove(&id);
}

unsafe extern "C" fn info(data: *mut c_void, info: *const pw::pw_node_info) {
    let Some(info) = (unsafe { info.as_ref() }) else {
        return;
    };
    let state = unsafe { &mut *data.cast::<State>() };
    state.bound = Some(info.id);
    state.node_state = Some(
        match info.state {
            pw::pw_node_state_PW_NODE_STATE_RUNNING => "running",
            pw::pw_node_state_PW_NODE_STATE_IDLE => "idle",
            pw::pw_node_state_PW_NODE_STATE_SUSPENDED => "suspended",
            _ => "other",
        }
        .into(),
    );
}

unsafe extern "C" fn param(
    data: *mut c_void,
    sequence: i32,
    id: u32,
    _: u32,
    _: u32,
    pod: *const spa::spa_pod,
) {
    let state = unsafe { &mut *data.cast::<State>() };
    if id != spa::SPA_PARAM_Props || state.props_sequence != Some(sequence) || pod.is_null() {
        return;
    }
    unsafe {
        if !spa::spa_pod_is_object_type(pod, spa::SPA_TYPE_OBJECT_Props) {
            return;
        }
        let Some(property) = spa::spa_pod_find_prop(pod, null(), spa::SPA_PROP_params).as_ref()
        else {
            return;
        };
        let mut parser = zeroed();
        let mut frame = zeroed();
        spa::spa_pod_parser_pod(&mut parser, &property.value);
        if spa::spa_pod_parser_push_struct(&mut parser, &mut frame) < 0 {
            return;
        }
        state.props_seen = true;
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
            state
                .controls
                .insert(CStr::from_ptr(name).to_string_lossy().into_owned());
        }
    }
}

unsafe fn sync(
    core: *mut pw::pw_core,
    loop_: *mut pw::pw_loop,
    state: &UnsafeCell<State>,
    phase: &str,
) -> Result<()> {
    let seq = unsafe { ffi::barrier(core)? };
    ffi::checked(seq)?;
    let deadline = Instant::now() + Duration::from_secs(2);
    loop {
        {
            // No reference into this cell may cross iterate(): the callbacks
            // on this same thread can update its contents through user data.
            let state = unsafe { &mut *state.get() };
            if let Some(error) = state.error.take() {
                return Err(error);
            }
            if state.done == Some(seq) {
                return Ok(());
            }
            if Instant::now() >= deadline {
                return Err(Error::Unavailable(format!(
                    "PipeWire inspection timed out during {phase} (expected sync {seq}, last {:?}, {} endpoints, {} policy markers)",
                    state.done,
                    state.endpoints.len(),
                    state.markers.len()
                )));
            }
        }
        ffi::checked(unsafe { ffi::iterate(loop_)? })?;
    }
}

pub(super) unsafe fn run(
    core: *mut pw::pw_core,
    loop_: *mut pw::pw_loop,
    target: &str,
) -> Result<()> {
    // All callbacks execute on this loop's thread. Interior mutability keeps
    // their user-data pointer valid while normal Rust code reads the state.
    let state = UnsafeCell::new(State::default());
    let data = state.get().cast();
    let mut core_hook = unsafe { zeroed() };
    let mut registry_hook = unsafe { zeroed() };
    let mut node_hook = unsafe { zeroed() };
    let mut core_events: pw::pw_core_events = unsafe { zeroed() };
    core_events.version = pw::PW_VERSION_CORE_EVENTS;
    core_events.done = Some(done);
    core_events.error = Some(error);
    let mut registry_events: pw::pw_registry_events = unsafe { zeroed() };
    registry_events.version = pw::PW_VERSION_REGISTRY_EVENTS;
    registry_events.global = Some(global);
    registry_events.global_remove = Some(removed);
    let mut node_events: pw::pw_node_events = unsafe { zeroed() };
    node_events.version = pw::PW_VERSION_NODE_EVENTS;
    node_events.info = Some(info);
    node_events.param = Some(param);
    let mut registry: *mut pw::pw_registry = null_mut();
    let mut node: *mut pw::pw_proxy = null_mut();
    unsafe {
        ffi::enter(loop_)?;
        let result = (|| {
            ffi::checked(ffi::core_listen(core, &mut core_hook, &core_events, data)?)?;
            registry = ffi::registry(core)?;
            if registry.is_null() {
                return Err(Error::Unavailable("Missing PipeWire registry".into()));
            }
            ffi::checked(ffi::registry_listen(
                registry,
                &mut registry_hook,
                &registry_events,
                data,
            )?)?;
            sync(core, loop_, &state, "registry discovery")?;
            let selected = {
                let state = &*state.get();
                let mut matches = state
                    .endpoints
                    .values()
                    .filter(|endpoint| endpoint.name == target);
                let selected = matches
                    .next()
                    .cloned()
                    .ok_or_else(|| Error::Unavailable("Missing QA endpoint".into()))?;
                if matches.next().is_some() {
                    return Err(Error::Unavailable("Duplicate QA endpoint".into()));
                }
                selected
            };
            node = ffi::bind(
                registry,
                selected.id,
                c"PipeWire:Interface:Node",
                selected.version,
            )?
            .cast();
            if node.is_null() {
                return Err(Error::Unavailable("Missing QA endpoint proxy".into()));
            }
            ffi::checked(ffi::node_listen(
                node.cast(),
                &mut node_hook,
                &node_events,
                data,
            )?)?;
            sync(core, loop_, &state, "node binding")?;
            if (*state.get()).bound != Some(selected.id)
                || pw::pw_proxy_get_bound_id(node) != selected.id
            {
                return Err(Error::Unavailable("QA endpoint identity changed".into()));
            }
            let seq = ffi::enum_node_props(node)?;
            ffi::checked(seq)?;
            (*state.get()).props_sequence = Some(seq);
            sync(core, loop_, &state, "node property enumeration")?;
            let state = &*state.get();
            if state
                .endpoints
                .get(&selected.id)
                .is_none_or(|endpoint| endpoint.serial != selected.serial)
            {
                return Err(Error::Unavailable("QA endpoint identity changed".into()));
            }
            println!(
                "{}",
                serde_json::json!({
                    "markers": state.markers.values().collect::<Vec<_>>(),
                    "endpoints": state.endpoints.values().collect::<Vec<_>>(),
                    "selected": selected,
                    "state": state.node_state,
                    "props_seen": state.props_seen,
                    "controls": state.controls,
                })
            );
            Ok(())
        })();
        ffi::remove_hook(&mut node_hook);
        ffi::remove_hook(&mut registry_hook);
        ffi::remove_hook(&mut core_hook);
        if !node.is_null() {
            pw::pw_proxy_destroy(node);
        }
        if !registry.is_null() {
            pw::pw_proxy_destroy(registry.cast());
        }
        ffi::leave(loop_)?;
        result
    }
}
