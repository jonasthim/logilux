//! Read the raw permissions of one client in the private audio fixture.
#[allow(dead_code)]
#[path = "../src/native_audio/ffi.rs"]
mod ffi;

use libspa_sys as spa;
use logilux::error::{Error, Result};
use pipewire_sys as pw;
use std::{
    ffi::{CStr, c_char, c_void},
    mem::zeroed,
    path::PathBuf,
    ptr::{null, null_mut},
    time::{Duration, Instant},
};

const MAX_ROWS: u32 = 4096;

#[derive(Default)]
struct Watch {
    serial: u64,
    client: Option<(u32, u32)>,
    fixture: bool,
    done: Option<i32>,
    error: Option<i32>,
    rows: Option<Vec<(u32, u32)>>,
}

fn unavailable(message: &str) -> Error {
    Error::Unavailable(message.into())
}

struct Connection {
    main_loop: *mut pw::pw_main_loop,
    loop_: *mut pw::pw_loop,
    context: *mut pw::pw_context,
    core: *mut pw::pw_core,
    registry: *mut pw::pw_registry,
    client: *mut pw::pw_proxy,
    entered: bool,
}

impl Drop for Connection {
    fn drop(&mut self) {
        unsafe {
            if !self.client.is_null() {
                pw::pw_proxy_destroy(self.client);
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

impl Connection {
    fn open() -> Result<Self> {
        let mut connection = Self {
            main_loop: null_mut(),
            loop_: null_mut(),
            context: null_mut(),
            core: null_mut(),
            registry: null_mut(),
            client: null_mut(),
            entered: false,
        };
        unsafe {
            pw::pw_init(null_mut(), null_mut());
            connection.main_loop = pw::pw_main_loop_new(null());
            if connection.main_loop.is_null() {
                return Err(unavailable("Cannot open the private PipeWire loop"));
            }
            connection.loop_ = pw::pw_main_loop_get_loop(connection.main_loop);
            if connection.loop_.is_null() {
                return Err(unavailable("Cannot get the private PipeWire loop"));
            }
            connection.context = pw::pw_context_new(connection.loop_, null_mut(), 0);
            if connection.context.is_null() {
                return Err(unavailable("Cannot open the private PipeWire context"));
            }
            connection.core = pw::pw_context_connect(connection.context, null_mut(), 0);
            if connection.core.is_null() {
                return Err(unavailable("Cannot connect to the private PipeWire server"));
            }
            connection.registry = ffi::registry(connection.core)?;
            if connection.registry.is_null() {
                return Err(unavailable("Cannot open the private PipeWire registry"));
            }
            ffi::enter(connection.loop_)?;
        }
        connection.entered = true;
        Ok(connection)
    }

    fn sync(&self, watch: *const Watch) -> Result<()> {
        let seq = unsafe { ffi::barrier(self.core)? };
        ffi::checked(seq)?;
        let deadline = Instant::now() + Duration::from_secs(3);
        loop {
            if let Some(error) = unsafe { (*watch).error } {
                return Err(unavailable(&format!(
                    "PipeWire rejected the permission probe ({error})"
                )));
            }
            if unsafe { (*watch).done } == Some(seq) {
                return Ok(());
            }
            if Instant::now() >= deadline {
                return Err(Error::Timeout);
            }
            ffi::checked(unsafe { ffi::iterate(self.loop_)? })?;
        }
    }
}

unsafe extern "C" fn done(data: *mut c_void, id: u32, seq: i32) {
    if id == pw::PW_ID_CORE {
        unsafe { &mut *data.cast::<Watch>() }.done = Some(seq);
    }
}

unsafe extern "C" fn failed(data: *mut c_void, _: u32, _: i32, status: i32, _: *const c_char) {
    unsafe { &mut *data.cast::<Watch>() }.error = Some(status);
}

unsafe extern "C" fn global(
    data: *mut c_void,
    id: u32,
    _: u32,
    kind: *const c_char,
    version: u32,
    props: *const spa::spa_dict,
) {
    let watch = unsafe { &mut *data.cast::<Watch>() };
    if !kind.is_null()
        && unsafe { CStr::from_ptr(kind) } == c"PipeWire:Interface:Client"
        && let Ok(props) = unsafe { ffi::dictionary(props) }
        && props
            .get("object.serial")
            .and_then(|value| value.as_str())
            .and_then(|value| value.parse::<u64>().ok())
            == Some(watch.serial)
    {
        watch.client = Some((id, version));
    }
}

unsafe extern "C" fn client_info(data: *mut c_void, info: *const pw::pw_client_info) {
    if let Some(info) = unsafe { info.as_ref() }
        && let Some(props) = unsafe { info.props.as_ref() }
        && props.n_items <= 4096
        && !props.items.is_null()
    {
        let lease = unsafe { spa::spa_dict_lookup(props, c"logilux.qa.filter-lease".as_ptr()) };
        unsafe { &mut *data.cast::<Watch>() }.fixture = !lease.is_null()
            && unsafe { CStr::from_ptr(lease) }
                .to_bytes()
                .starts_with(b"visibility-");
    }
}

unsafe fn request_permissions(client: *mut pw::pw_proxy) -> Result<()> {
    let interface = unsafe { &*client.cast::<spa::spa_interface>() };
    let methods = unsafe { interface.cb.funcs.cast::<pw::pw_client_methods>().as_ref() };
    let get = methods
        .and_then(|table| table.get_permissions)
        .ok_or_else(|| unavailable("PipeWire does not expose client permissions"))?;
    ffi::checked(unsafe { get(interface.cb.data, 0, MAX_ROWS) })
}

unsafe extern "C" fn removed(data: *mut c_void, id: u32) {
    let watch = unsafe { &mut *data.cast::<Watch>() };
    if watch.client.is_some_and(|(client, _)| client == id) {
        watch.error = Some(-libc::ENOENT);
    }
}

unsafe extern "C" fn permissions(
    data: *mut c_void,
    index: u32,
    count: u32,
    rows: *const pw::pw_permission,
) {
    let watch = unsafe { &mut *data.cast::<Watch>() };
    if index != 0 || count == 0 || count >= MAX_ROWS || rows.is_null() {
        watch.error = Some(-libc::EOVERFLOW);
        return;
    }
    let rows = unsafe { std::slice::from_raw_parts(rows, count as usize) };
    watch.rows = Some(rows.iter().map(|row| (row.id, row.permissions)).collect());
}

fn snapshot(serial: u64) -> Result<Vec<(u32, u32)>> {
    let mut watch = Watch {
        serial,
        ..Watch::default()
    };
    let data = (&mut watch as *mut Watch).cast();
    let mut core_hook: spa::spa_hook = unsafe { zeroed() };
    let mut registry_hook: spa::spa_hook = unsafe { zeroed() };
    let mut client_hook: spa::spa_hook = unsafe { zeroed() };
    let mut core_events: pw::pw_core_events = unsafe { zeroed() };
    core_events.done = Some(done);
    core_events.error = Some(failed);
    let mut registry_events: pw::pw_registry_events = unsafe { zeroed() };
    registry_events.global = Some(global);
    registry_events.global_remove = Some(removed);
    let mut client_events: pw::pw_client_events = unsafe { zeroed() };
    client_events.info = Some(client_info);
    client_events.permissions = Some(permissions);
    // Drop the connection while its hooks, callbacks and event tables still live.
    let mut connection = Connection::open()?;
    unsafe {
        ffi::checked(ffi::core_listen(
            connection.core,
            &mut core_hook,
            &core_events,
            data,
        )?)?;
        ffi::checked(ffi::registry_listen(
            connection.registry,
            &mut registry_hook,
            &registry_events,
            data,
        )?)?;
    }
    connection.sync(data.cast())?;
    let (id, version) = watch
        .client
        .ok_or_else(|| unavailable("Unknown private fixture client serial"))?;
    unsafe {
        connection.client = ffi::bind(
            connection.registry,
            id,
            c"PipeWire:Interface:Client",
            version,
        )?
        .cast();
        if connection.client.is_null() {
            return Err(unavailable("Cannot bind the private fixture client"));
        }
        ffi::checked(ffi::client_listen(
            connection.client.cast(),
            &mut client_hook,
            &client_events,
            data,
        )?)?;
    }
    connection.sync(data.cast())?;
    if !watch.fixture {
        return Err(unavailable(
            "The client is outside the private visibility fixture",
        ));
    }
    unsafe { request_permissions(connection.client)? };
    connection.sync(data.cast())?;
    drop(connection);
    watch
        .rows
        .take()
        .ok_or_else(|| unavailable("PipeWire returned no permission rows"))
}

fn main() -> std::result::Result<(), Box<dyn std::error::Error>> {
    let runtime = PathBuf::from(std::env::var("PIPEWIRE_RUNTIME_DIR")?);
    if std::env::var("LOGILUX_PRIVATE_AUDIO").as_deref() != Ok("1")
        || !runtime
            .parent()
            .and_then(|path| path.file_name())
            .is_some_and(|name| name.to_string_lossy().starts_with("logilux-audio-qa-"))
        || std::env::var("XDG_RUNTIME_DIR").map(PathBuf::from)? != runtime
        || std::env::var("PIPEWIRE_REMOTE").as_deref() != Ok("pipewire-0")
    {
        return Err("Run this client through tests/private_audio.py".into());
    }
    let serial = std::env::args()
        .nth(1)
        .ok_or("Missing fixture client serial")?
        .parse()?;
    println!("{}", serde_json::to_string(&snapshot(serial)?)?);
    Ok(())
}
