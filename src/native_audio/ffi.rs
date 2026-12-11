//! Narrow PipeWire0.3/SPA interface calls. Every object is owned by Native and
//! used only on its entered loop thread; no borrowed table outlives that owner.
use libspa_sys as spa;
use logilux::error::{Error, Result};
use pipewire_sys as pw;
use serde_json::{Map, Value};
use std::ffi::{CStr, c_void};

macro_rules! invoke {
    ($obj:expr,$table:ty,$method:ident $(,$arg:expr)* $(,)?) => {{
        let iface=$obj.cast::<spa::spa_interface>();
        if iface.is_null() || unsafe {(*iface).cb.funcs.is_null()} { Err(Error::Unavailable("PipeWire interface is absent".into())) }
        else {
            let table=unsafe {(*iface).cb.funcs.cast::<$table>()};
            match unsafe {(*table).$method} {
                Some(function)=>Ok(unsafe { function((*iface).cb.data,$($arg),*) }),
                None=>Err(Error::Unavailable("Required PipeWire method is absent".into())),
            }
        }
    }};
}
pub unsafe fn registry(core: *mut pw::pw_core) -> Result<*mut pw::pw_registry> {
    invoke!(
        core,
        pw::pw_core_methods,
        get_registry,
        pw::PW_VERSION_REGISTRY,
        0
    )
}
pub unsafe fn registry_listen(
    registry: *mut pw::pw_registry,
    hook: *mut spa::spa_hook,
    events: *const pw::pw_registry_events,
    data: *mut c_void,
) -> Result<i32> {
    invoke!(
        registry,
        pw::pw_registry_methods,
        add_listener,
        hook,
        events,
        data
    )
}
pub unsafe fn core_listen(
    core: *mut pw::pw_core,
    hook: *mut spa::spa_hook,
    events: *const pw::pw_core_events,
    data: *mut c_void,
) -> Result<i32> {
    invoke!(core, pw::pw_core_methods, add_listener, hook, events, data)
}
pub unsafe fn bind(
    registry: *mut pw::pw_registry,
    id: u32,
    kind: &CStr,
    version: u32,
) -> Result<*mut c_void> {
    invoke!(
        registry,
        pw::pw_registry_methods,
        bind,
        id,
        kind.as_ptr(),
        version.min(3),
        0
    )
}
pub unsafe fn node_listen(
    proxy: *mut c_void,
    hook: *mut spa::spa_hook,
    events: *const pw::pw_node_events,
    data: *mut c_void,
) -> Result<i32> {
    invoke!(proxy, pw::pw_node_methods, add_listener, hook, events, data)
}

pub unsafe fn metadata_listen(
    proxy: *mut c_void,
    hook: *mut spa::spa_hook,
    events: *const pw::pw_metadata_events,
    data: *mut c_void,
) -> Result<i32> {
    invoke!(
        proxy,
        pw::pw_metadata_methods,
        add_listener,
        hook,
        events,
        data
    )
}

pub unsafe fn enum_node_props(proxy: *mut pw::pw_proxy) -> Result<i32> {
    invoke!(
        proxy,
        pw::pw_node_methods,
        enum_params,
        0,
        spa::SPA_PARAM_Props,
        0,
        64,
        std::ptr::null()
    )
}

pub unsafe fn set_node_props(proxy: *mut pw::pw_proxy, pod: *const spa::spa_pod) -> Result<i32> {
    invoke!(
        proxy,
        pw::pw_node_methods,
        set_param,
        spa::SPA_PARAM_Props,
        0,
        pod
    )
}
pub unsafe fn port_listen(
    proxy: *mut c_void,
    hook: *mut spa::spa_hook,
    events: *const pw::pw_port_events,
    data: *mut c_void,
) -> Result<i32> {
    invoke!(proxy, pw::pw_port_methods, add_listener, hook, events, data)
}
pub unsafe fn client_listen(
    proxy: *mut c_void,
    hook: *mut spa::spa_hook,
    events: *const pw::pw_client_events,
    data: *mut c_void,
) -> Result<i32> {
    invoke!(
        proxy,
        pw::pw_client_methods,
        add_listener,
        hook,
        events,
        data
    )
}
pub unsafe fn link_listen(
    proxy: *mut c_void,
    hook: *mut spa::spa_hook,
    events: *const pw::pw_link_events,
    data: *mut c_void,
) -> Result<i32> {
    invoke!(proxy, pw::pw_link_methods, add_listener, hook, events, data)
}
pub unsafe fn create_link(
    core: *mut pw::pw_core,
    props: *const spa::spa_dict,
) -> Result<*mut pw::pw_proxy> {
    invoke!(
        core,
        pw::pw_core_methods,
        create_object,
        c"link-factory".as_ptr(),
        c"PipeWire:Interface:Link".as_ptr(),
        pw::PW_VERSION_LINK,
        props,
        0
    )
    .map(|p| p.cast())
}
pub unsafe fn barrier(core: *mut pw::pw_core) -> Result<i32> {
    invoke!(core, pw::pw_core_methods, sync, pw::PW_ID_CORE, 0)
}
pub unsafe fn enter(loop_: *mut pw::pw_loop) -> Result<()> {
    invoke!(
        unsafe { (*loop_).control },
        spa::spa_loop_control_methods,
        enter
    )
}
pub unsafe fn leave(loop_: *mut pw::pw_loop) -> Result<()> {
    invoke!(
        unsafe { (*loop_).control },
        spa::spa_loop_control_methods,
        leave
    )
}
pub unsafe fn iterate(loop_: *mut pw::pw_loop) -> Result<i32> {
    invoke!(
        unsafe { (*loop_).control },
        spa::spa_loop_control_methods,
        iterate,
        10
    )
}
pub fn checked(value: i32) -> Result<()> {
    if value < 0 {
        Err(Error::Unavailable(format!(
            "PipeWire operation failed ({value})"
        )))
    } else {
        Ok(())
    }
}

/// Hook storage stays pinned until this unlinks it, before its proxy or data die.
pub unsafe fn remove_hook(hook: &mut spa::spa_hook) {
    unsafe {
        let prev = hook.link.prev;
        let next = hook.link.next;
        if !prev.is_null() && !next.is_null() {
            (*prev).next = next;
            (*next).prev = prev;
            hook.link.prev = std::ptr::null_mut();
            hook.link.next = std::ptr::null_mut();
            if let Some(removed) = hook.removed {
                removed(hook);
            }
        }
    }
}

/// API-owned dictionaries are valid for the callback. Copy only properties
/// required for routing, not application arguments or unrelated user state.
pub unsafe fn dictionary(dict: *const spa::spa_dict) -> Result<Map<String, Value>> {
    let mut result = Map::new();
    if dict.is_null() {
        return Ok(result);
    }
    let dict = unsafe { &*dict };
    if dict.n_items > 4096 || (dict.n_items > 0 && dict.items.is_null()) {
        return Err(Error::Protocol(
            "Native property dictionary exceeds limits".into(),
        ));
    }
    let items = if dict.n_items == 0 {
        &[][..]
    } else {
        unsafe { std::slice::from_raw_parts(dict.items, dict.n_items as usize) }
    };
    for item in items {
        if item.key.is_null() || item.value.is_null() {
            continue;
        }
        let key = unsafe { CStr::from_ptr(item.key) }.to_bytes();
        if !matches!(
            key,
            b"object.id"
                | b"object.serial"
                | b"client.id"
                | b"node.id"
                | b"node.name"
                | b"library.name"
                | b"media.class"
                | b"metadata.name"
                | b"port.direction"
                | b"port.monitor"
                | b"audio.channel"
                | b"pipewire.sec.pid"
                | b"link.output.node"
                | b"link.output.port"
                | b"link.input.node"
                | b"link.input.port"
        ) {
            continue;
        }
        let value = unsafe { CStr::from_ptr(item.value) }
            .to_str()
            .map_err(|_| Error::Protocol("Native routing property is not UTF-8".into()))?;
        if value.len() > 1024 {
            return Err(Error::Protocol(
                "Native routing property exceeds limits".into(),
            ));
        }
        result.insert(
            String::from_utf8_lossy(key).into_owned(),
            Value::String(value.into()),
        );
    }
    Ok(result)
}
