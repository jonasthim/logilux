//! Callback data remain pinned until their hooks are detached. Callbacks only
//! update this loop-thread state; they never create/destroy registry bindings.
use super::ffi;
use libspa_sys as spa;
use logilux::{
    error::{Error, Result},
    playback::pcm::PcmGate,
};
use pipewire_sys as pw;
use serde_json::{Map, Value, json};
use std::{
    collections::{HashMap, HashSet, VecDeque},
    ffi::{CStr, c_void},
    fs::File,
    ptr,
};

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Node,
    Port,
    Client,
    Link,
}
impl Kind {
    pub fn from_cstr(s: &CStr) -> Option<Self> {
        match s.to_bytes() {
            b"PipeWire:Interface:Node" => Some(Self::Node),
            b"PipeWire:Interface:Port" => Some(Self::Port),
            b"PipeWire:Interface:Client" => Some(Self::Client),
            b"PipeWire:Interface:Link" => Some(Self::Link),
            _ => None,
        }
    }
    pub fn name(self) -> &'static CStr {
        match self {
            Self::Node => c"PipeWire:Interface:Node",
            Self::Port => c"PipeWire:Interface:Port",
            Self::Client => c"PipeWire:Interface:Client",
            Self::Link => c"PipeWire:Interface:Link",
        }
    }
}
#[derive(Clone)]
pub struct Global {
    pub kind: Kind,
    pub version: u32,
    pub properties: Map<String, Value>,
    pub generation: u64,
}
pub struct State {
    pub globals: HashMap<u32, Global>,
    pub rows: HashMap<u32, Value>,
    generation: u64,
    pub revision: u64,
    pub checked: u64,
    pub error: Option<String>,
    pub completed: VecDeque<i32>,
    pub needed_resources: HashMap<u32, u32>,
    pub link_resources: HashSet<u32>,
    pub subscription_errors: HashSet<u32>,
    pub restart_links: bool,
    pub stream: *mut pw::pw_stream,
    pub rate_match: *mut spa::spa_io_rate_match,
    pub position: *mut spa::spa_io_position,
    pub scheduler: super::timing::FrameScheduler,
    pub timing_ready: bool,
    pub source_tick: Option<(std::time::Instant, usize)>,
    pub gate: Option<PcmGate>,
    pub capture_gate: Option<logilux::capture::CaptureGate>,
    pub capture_layout: Option<logilux::capture::SourceLayout>,
    pub source_gate: Option<logilux::source::SourceGate>,
    pub publishing: bool,
    pub output: Option<File>,
    pub announced: bool,
    pub connected: bool,
    pub end: bool,
    pub drained: bool,
    pub input: File,
}
impl State {
    pub fn new(input: File) -> Self {
        Self {
            globals: HashMap::new(),
            rows: HashMap::new(),
            generation: 0,
            revision: 0,
            checked: u64::MAX,
            error: None,
            completed: VecDeque::new(),
            needed_resources: HashMap::new(),
            link_resources: HashSet::new(),
            subscription_errors: HashSet::new(),
            restart_links: false,
            stream: ptr::null_mut(),
            rate_match: ptr::null_mut(),
            position: ptr::null_mut(),
            scheduler: super::timing::FrameScheduler::default(),
            timing_ready: false,
            source_tick: None,
            gate: None,
            capture_gate: None,
            capture_layout: None,
            source_gate: None,
            publishing: false,
            output: None,
            announced: false,
            connected: false,
            end: false,
            drained: false,
            input,
        }
    }
    pub fn fail(&mut self, message: impl ToString) {
        self.error.get_or_insert_with(|| message.to_string());
    }
    pub fn dump(&self) -> Result<Vec<u8>> {
        let bytes = serde_json::to_vec(&self.rows.values().collect::<Vec<_>>())?;
        if bytes.len() > 1024 * 1024 {
            return Err(Error::Protocol(
                "Native audio graph exceeds its limit".into(),
            ));
        }
        Ok(bytes)
    }
    pub fn relevant_ids(&self, source: &str, target: &str) -> HashSet<u32> {
        let value = |id: u32, key: &str| {
            self.rows
                .get(&id)
                .and_then(|r| r["info"]["props"].get(key))
                .or_else(|| self.globals.get(&id).and_then(|g| g.properties.get(key)))
        };
        let number = |v: &Value| {
            v.as_u64()
                .and_then(|v| u32::try_from(v).ok())
                .or_else(|| v.as_str()?.parse::<u32>().ok())
        };
        let mut nodes = HashSet::new();
        let mut result = HashSet::new();
        let mut own = None;
        for (&id, g) in &self.globals {
            if g.kind == Kind::Node {
                match value(id, "node.name").and_then(Value::as_str) {
                    Some(name) if name == source => {
                        nodes.insert(id);
                        own = Some(id);
                        result.insert(id);
                        if let Some(client) = value(id, "client.id").and_then(number) {
                            result.insert(client);
                        }
                    }
                    Some(name) if name == target => {
                        nodes.insert(id);
                        result.insert(id);
                    }
                    _ => {}
                }
            }
        }
        for (&id, g) in &self.globals {
            if g.kind == Kind::Port
                && value(id, "node.id")
                    .and_then(number)
                    .is_some_and(|node| nodes.contains(&node))
                || g.kind == Kind::Link
                    && !self.publishing
                    && own.is_some()
                    && value(
                        id,
                        if self.capture_layout.is_some() {
                            "link.input.node"
                        } else {
                            "link.output.node"
                        },
                    )
                    .and_then(number)
                        == own
            {
                result.insert(id);
            }
        }
        result
    }
    fn update(&mut self, id: u32, row: Value) {
        if self.rows.get(&id) != Some(&row) {
            self.rows.insert(id, row);
            self.revision = self.revision.wrapping_add(1);
        }
    }
}
pub struct Observer {
    pub state: *mut State,
    pub id: u32,
    pub generation: u64,
}

pub unsafe extern "C" fn global(
    data: *mut c_void,
    id: u32,
    _permissions: u32,
    type_: *const std::ffi::c_char,
    version: u32,
    properties: *const spa::spa_dict,
) {
    if data.is_null() || type_.is_null() {
        return;
    }
    let Some(kind) = Kind::from_cstr(unsafe { CStr::from_ptr(type_) }) else {
        return;
    };
    let state = unsafe { &mut *data.cast::<State>() };
    let properties = match unsafe { ffi::dictionary(properties) } {
        Ok(v) => v,
        Err(e) => {
            state.fail(e);
            return;
        }
    };
    if state.globals.len() >= 4096 && !state.globals.contains_key(&id) {
        state.fail("Native audio object limit exceeded");
        return;
    }
    let generation = if let Some(old) = state.globals.get(&id).filter(|old| {
        old.kind == kind
            && properties.get("object.serial").is_some()
            && old.properties.get("object.serial") == properties.get("object.serial")
    }) {
        old.generation
    } else {
        state.generation = state.generation.wrapping_add(1);
        state.rows.remove(&id);
        state.generation
    };
    if let Some(mut row) = state.rows.get(&id).cloned()
        && let Some(props) = row["info"]["props"].as_object_mut()
    {
        props.extend(properties.clone());
        state.update(id, row);
    }
    state.globals.insert(
        id,
        Global {
            kind,
            version,
            properties,
            generation,
        },
    );
    state.revision = state.revision.wrapping_add(1);
}
pub unsafe extern "C" fn global_remove(data: *mut c_void, id: u32) {
    if data.is_null() {
        return;
    }
    let state = unsafe { &mut *data.cast::<State>() };
    state.globals.remove(&id);
    state.rows.remove(&id);
    state.revision = state.revision.wrapping_add(1);
}

unsafe fn row(
    data: *mut c_void,
    id: u32,
    properties: *const spa::spa_dict,
    properties_changed: bool,
    extra: impl FnOnce(&mut Value),
) {
    if data.is_null() {
        return;
    }
    let observer = unsafe { &*data.cast::<Observer>() };
    let state = unsafe { &mut *observer.state };
    let Some(global) = state
        .globals
        .get(&observer.id)
        .filter(|g| g.generation == observer.generation)
        .cloned()
    else {
        return;
    };
    if id != observer.id {
        state.fail("Native object callback identity changed");
        return;
    }
    let previous = state.rows.get(&id).cloned();
    // PROPS is a full dictionary replacement, not a patch. Retaining removed
    // authentication/channel keys would certify stale routing information.
    let mut props = if properties_changed {
        match unsafe { ffi::dictionary(properties) } {
            Ok(props) => props,
            Err(error) => {
                state.fail(error);
                return;
            }
        }
    } else {
        previous
            .as_ref()
            .and_then(|r| r["info"]["props"].as_object())
            .cloned()
            .unwrap_or_else(|| global.properties.clone())
    };
    if let Some(serial) = global.properties.get("object.serial") {
        props
            .entry("object.serial")
            .or_insert_with(|| serial.clone());
    }
    props.entry("object.id").or_insert(json!(id));
    let mut value = previous
        .unwrap_or_else(|| json!({"id":id,"type":global.kind.name().to_string_lossy(),"info":{}}));
    value["info"]["props"] = Value::Object(props);
    extra(&mut value);
    state.update(id, value);
}
pub unsafe extern "C" fn node_info(data: *mut c_void, info: *const pw::pw_node_info) {
    if let Some(info) = unsafe { info.as_ref() } {
        unsafe {
            row(
                data,
                info.id,
                info.props,
                info.change_mask & u64::from(pw::PW_NODE_CHANGE_MASK_PROPS) != 0,
                |_| {},
            )
        };
    }
}
pub unsafe extern "C" fn client_info(data: *mut c_void, info: *const pw::pw_client_info) {
    if let Some(info) = unsafe { info.as_ref() } {
        unsafe {
            row(
                data,
                info.id,
                info.props,
                info.change_mask & u64::from(pw::PW_CLIENT_CHANGE_MASK_PROPS) != 0,
                |_| {},
            )
        };
    }
}
pub unsafe extern "C" fn port_info(data: *mut c_void, info: *const pw::pw_port_info) {
    if let Some(info) = unsafe { info.as_ref() } {
        unsafe {
            row(
                data,
                info.id,
                info.props,
                info.change_mask & u64::from(pw::PW_PORT_CHANGE_MASK_PROPS) != 0,
                |r| {
                    if r["info"].get("direction").is_none() {
                        r["info"]["direction"] =
                            json!(if info.direction == spa::SPA_DIRECTION_OUTPUT {
                                "output"
                            } else {
                                "input"
                            });
                    }
                },
            )
        };
    }
}
pub unsafe extern "C" fn link_info(data: *mut c_void, info: *const pw::pw_link_info) {
    if let Some(info) = unsafe { info.as_ref() } {
        let state =
            unsafe { CStr::from_ptr(pw::pw_link_state_as_string(info.state)) }.to_string_lossy();
        unsafe {
            row(
                data,
                info.id,
                info.props,
                info.change_mask & u64::from(pw::PW_LINK_CHANGE_MASK_PROPS) != 0,
                |r| {
                    if r["info"].get("output-node-id").is_none() {
                        r["info"]["output-node-id"] = json!(info.output_node_id);
                        r["info"]["output-port-id"] = json!(info.output_port_id);
                        r["info"]["input-node-id"] = json!(info.input_node_id);
                        r["info"]["input-port-id"] = json!(info.input_port_id);
                    }
                    if info.change_mask & u64::from(pw::PW_LINK_CHANGE_MASK_STATE) != 0 {
                        r["info"]["state"] = json!(state);
                    }
                },
            )
        };
    }
}
pub unsafe extern "C" fn core_done(data: *mut c_void, id: u32, seq: i32) {
    if !data.is_null() && id == pw::PW_ID_CORE {
        let state = unsafe { &mut *data.cast::<State>() };
        if state.completed.len() >= 64 {
            state.completed.pop_front();
        }
        state.completed.push_back(seq);
    }
}
pub unsafe extern "C" fn core_error(
    data: *mut c_void,
    id: u32,
    _seq: i32,
    res: i32,
    _message: *const std::ffi::c_char,
) {
    if !data.is_null() {
        let state = unsafe { &mut *data.cast::<State>() };
        if id == pw::PW_ID_CORE
            || state.announced
                && (state.link_resources.contains(&id) || state.needed_resources.contains_key(&id))
        {
            state.fail(format!(
                "PipeWire selected connection/object {id} error ({res})"
            ));
        } else if state.link_resources.contains(&id) {
            state.restart_links = true;
        } else if let Some(&global) = state.needed_resources.get(&id) {
            state.rows.remove(&global);
            state.subscription_errors.insert(global);
            state.revision = state.revision.wrapping_add(1);
        }
    }
}

enum Events {
    Node(Box<pw::pw_node_events>),
    Port(Box<pw::pw_port_events>),
    Client(Box<pw::pw_client_events>),
    Link(Box<pw::pw_link_events>),
}
pub struct Binding {
    proxy: *mut pw::pw_proxy,
    hook: Box<spa::spa_hook>,
    _events: Events,
    _observer: Box<Observer>,
    pub generation: u64,
}
impl Binding {
    pub fn resource_id(&self) -> u32 {
        unsafe { pw::pw_proxy_get_id(self.proxy) }
    }
    pub unsafe fn new(
        registry: *mut pw::pw_registry,
        state: *mut State,
        id: u32,
        global: &Global,
    ) -> Result<Self> {
        let proxy = unsafe { ffi::bind(registry, id, global.kind.name(), global.version)? };
        if proxy.is_null() {
            return Err(Error::Unavailable("Native object binding failed".into()));
        }
        let mut observer = Box::new(Observer {
            state,
            id,
            generation: global.generation,
        });
        let data = (&mut *observer as *mut Observer).cast();
        let hook = Box::new(unsafe { std::mem::zeroed() });
        let events = unsafe {
            match global.kind {
                Kind::Node => {
                    let mut events: Box<pw::pw_node_events> = Box::new(std::mem::zeroed());
                    events.info = Some(node_info);
                    Events::Node(events)
                }
                Kind::Port => {
                    let mut events: Box<pw::pw_port_events> = Box::new(std::mem::zeroed());
                    events.info = Some(port_info);
                    Events::Port(events)
                }
                Kind::Client => {
                    let mut events: Box<pw::pw_client_events> = Box::new(std::mem::zeroed());
                    events.info = Some(client_info);
                    Events::Client(events)
                }
                Kind::Link => {
                    let mut events: Box<pw::pw_link_events> = Box::new(std::mem::zeroed());
                    events.info = Some(link_info);
                    Events::Link(events)
                }
            }
        };
        // Establish ownership before a fallible listener call so every exit
        // detaches the hook and destroys the proxy while callback data live.
        let mut result = Self {
            proxy: proxy.cast(),
            hook,
            _events: events,
            _observer: observer,
            generation: global.generation,
        };
        let code = unsafe {
            match &result._events {
                Events::Node(e) => ffi::node_listen(proxy, &mut *result.hook, &**e, data),
                Events::Port(e) => ffi::port_listen(proxy, &mut *result.hook, &**e, data),
                Events::Client(e) => ffi::client_listen(proxy, &mut *result.hook, &**e, data),
                Events::Link(e) => ffi::link_listen(proxy, &mut *result.hook, &**e, data),
            }
        }?;
        ffi::checked(code)?;
        Ok(result)
    }
}
impl Drop for Binding {
    fn drop(&mut self) {
        unsafe {
            ffi::remove_hook(&mut self.hook);
            pw::pw_proxy_destroy(self.proxy);
        }
    }
}

/// Refresh subscriptions on the entered loop. The caller keeps state pinned
/// and drops the bindings before releasing either state or the registry.
pub(super) unsafe fn refresh_bindings(
    registry: *mut pw::pw_registry,
    state: *mut State,
    bindings: &mut HashMap<u32, Binding>,
    relevant: &HashSet<u32>,
) -> Result<()> {
    let removed: Vec<_> = bindings
        .iter()
        .filter(|(id, binding)| {
            let state = unsafe { &*state };
            state
                .globals
                .get(id)
                .is_none_or(|g| g.generation != binding.generation)
                || state.subscription_errors.contains(id)
                || !relevant.contains(id)
        })
        .map(|(&id, _)| id)
        .collect();
    for id in removed {
        bindings.remove(&id);
        let state = unsafe { &mut *state };
        if state.rows.remove(&id).is_some() {
            state.revision = state.revision.wrapping_add(1);
        }
    }
    unsafe { &mut *state }.subscription_errors.clear();
    let pending: Vec<_> = unsafe { &*state }
        .globals
        .iter()
        .filter(|(id, _)| relevant.contains(id) && !bindings.contains_key(id))
        .map(|(&id, global)| (id, global.clone()))
        .collect();
    for (id, global) in pending {
        let binding = unsafe { Binding::new(registry, state, id, &global)? };
        bindings.insert(id, binding);
    }
    unsafe { &mut *state }.needed_resources = bindings
        .iter()
        .filter(|(id, _)| relevant.contains(id))
        .map(|(&id, binding)| (binding.resource_id(), id))
        .collect();
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_disappearing_unrelated_client_does_not_fail_the_route() {
        let mut state = State::new(File::open("/dev/null").unwrap());
        unsafe {
            core_error(
                (&mut state as *mut State).cast(),
                37,
                0,
                -libc::ENOENT,
                std::ptr::null(),
            );
        }
        assert!(state.error.is_none());
        unsafe {
            core_error(
                (&mut state as *mut State).cast(),
                pw::PW_ID_CORE,
                0,
                -libc::EPIPE,
                std::ptr::null(),
            );
        }
        assert!(state.error.is_some());
    }
    #[test]
    fn selected_subscription_failure_closes_running_route_but_rebinds_during_setup() {
        let mut state = State::new(File::open("/dev/null").unwrap());
        state.needed_resources.insert(37, 42);
        state.rows.insert(42, json!({"id":42}));
        unsafe {
            core_error(
                (&mut state as *mut State).cast(),
                37,
                0,
                -libc::ENOENT,
                ptr::null(),
            );
        }
        assert!(state.error.is_none());
        assert!(!state.rows.contains_key(&42));
        assert!(state.subscription_errors.contains(&42));
        state.announced = true;
        unsafe {
            core_error(
                (&mut state as *mut State).cast(),
                37,
                0,
                -libc::ENOENT,
                ptr::null(),
            );
        }
        assert!(state.error.is_some());
    }
    #[test]
    fn own_link_errors_can_retry_only_before_readiness() {
        let mut state = State::new(File::open("/dev/null").unwrap());
        state.link_resources.insert(37);
        unsafe {
            core_error(
                (&mut state as *mut State).cast(),
                37,
                0,
                -libc::EINVAL,
                ptr::null(),
            );
        }
        assert!(state.restart_links);
        assert!(state.error.is_none());
        state.restart_links = false;
        state.announced = true;
        unsafe {
            core_error(
                (&mut state as *mut State).cast(),
                37,
                0,
                -libc::EINVAL,
                ptr::null(),
            );
        }
        assert!(!state.restart_links);
        assert!(state.error.is_some());
    }
    #[test]
    fn global_updates_replace_routing_properties_and_old_generation_info_cannot_return() {
        let mut state = State::new(File::open("/dev/null").unwrap());
        let data = (&mut state as *mut State).cast();
        let mut items = [
            spa::spa_dict_item {
                key: c"object.serial".as_ptr(),
                value: c"17".as_ptr(),
            },
            spa::spa_dict_item {
                key: c"node.name".as_ptr(),
                value: c"old".as_ptr(),
            },
        ];
        let mut dict = spa::spa_dict {
            flags: 0,
            n_items: 2,
            items: items.as_ptr(),
        };
        unsafe {
            global(data, 7, 0, c"PipeWire:Interface:Node".as_ptr(), 3, &dict);
        }
        let generation = state.globals[&7].generation;
        state.rows.insert(7,json!({"id":7,"type":"PipeWire:Interface:Node","info":{"props":{"object.id":7,"object.serial":"17","node.name":"old"}}}));
        items[1].value = c"new".as_ptr();
        dict.items = items.as_ptr();
        unsafe {
            global(data, 7, 0, c"PipeWire:Interface:Node".as_ptr(), 3, &dict);
        }
        assert_eq!(state.rows[&7]["info"]["props"]["node.name"], "new");
        items[0].value = c"18".as_ptr();
        dict.items = items.as_ptr();
        unsafe {
            global(data, 7, 0, c"PipeWire:Interface:Node".as_ptr(), 3, &dict);
        }
        assert!(!state.rows.contains_key(&7));
        let mut observer = Observer {
            state: &mut state,
            id: 7,
            generation,
        };
        let mut info: pw::pw_node_info = unsafe { std::mem::zeroed() };
        info.id = 7;
        info.props = &mut dict;
        unsafe {
            node_info((&mut observer as *mut Observer).cast(), &info);
        }
        assert!(!state.rows.contains_key(&7));
    }
    #[test]
    fn full_client_property_updates_do_not_retain_a_removed_pid() {
        let mut state = State::new(File::open("/dev/null").unwrap());
        let properties = Map::from_iter([("object.serial".into(), json!(17))]);
        state.globals.insert(
            7,
            Global {
                kind: Kind::Client,
                version: 3,
                properties,
                generation: 1,
            },
        );
        state.rows.insert(7,json!({"id":7,"type":"PipeWire:Interface:Client","info":{"props":{"object.id":7,"object.serial":17,"pipewire.sec.pid":"123"}}}));
        let mut observer = Observer {
            state: &mut state,
            id: 7,
            generation: 1,
        };
        let items = [spa::spa_dict_item {
            key: c"object.serial".as_ptr(),
            value: c"17".as_ptr(),
        }];
        let mut dict = spa::spa_dict {
            flags: 0,
            n_items: 1,
            items: items.as_ptr(),
        };
        let mut info: pw::pw_client_info = unsafe { std::mem::zeroed() };
        info.id = 7;
        info.props = &mut dict;
        info.change_mask = u64::from(pw::PW_CLIENT_CHANGE_MASK_PROPS);
        unsafe {
            client_info((&mut observer as *mut Observer).cast(), &info);
        }
        assert!(
            state.rows[&7]["info"]["props"]
                .get("pipewire.sec.pid")
                .is_none()
        );
    }
    #[test]
    fn link_property_deltas_preserve_the_fixed_endpoints_and_unchanged_state() {
        let mut state = State::new(File::open("/dev/null").unwrap());
        let properties = Map::from_iter([("object.serial".into(), json!(17))]);
        state.globals.insert(
            7,
            Global {
                kind: Kind::Link,
                version: 3,
                properties,
                generation: 1,
            },
        );
        state.rows.insert(7,json!({"id":7,"type":"PipeWire:Interface:Link","info":{"props":{"object.id":7,"object.serial":17},"state":"active","output-node-id":20,"output-port-id":21,"input-node-id":30,"input-port-id":31}}));
        let mut observer = Observer {
            state: &mut state,
            id: 7,
            generation: 1,
        };
        let items = [spa::spa_dict_item {
            key: c"object.serial".as_ptr(),
            value: c"17".as_ptr(),
        }];
        let mut dict = spa::spa_dict {
            flags: 0,
            n_items: 1,
            items: items.as_ptr(),
        };
        let mut info: pw::pw_link_info = unsafe { std::mem::zeroed() };
        info.id = 7;
        info.props = &mut dict;
        info.change_mask = u64::from(pw::PW_LINK_CHANGE_MASK_PROPS);
        unsafe {
            link_info((&mut observer as *mut Observer).cast(), &info);
        }
        assert_eq!(state.rows[&7]["info"]["state"], "active");
        assert_eq!(state.rows[&7]["info"]["output-port-id"], 21);
        assert_eq!(state.rows[&7]["info"]["input-port-id"], 31);
    }
}
