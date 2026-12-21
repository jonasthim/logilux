//! A private QA client that enables test rules or inspects a single endpoint.
#[path = "pipewire_policy_client/inspection.rs"]
mod inspection;
use pipewire_sys as pw;
use std::ffi::CString;
use std::path::PathBuf;
use std::ptr::{null, null_mut};

fn main() -> Result<(), Box<dyn std::error::Error>> {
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
    let mut args = std::env::args().skip(1);
    let mode = args
        .next()
        .ok_or("Missing test rule name or inspection mode")?;
    let inspect = if mode == "--inspect" {
        Some(args.next().ok_or("Missing endpoint name")?)
    } else {
        None
    };
    if args.next().is_some() {
        return Err("Unexpected test client arguments".into());
    }
    let lease = CString::new(mode)?;

    // The main loop owns the context and connection on this thread. Ownership
    // of the properties transfers to the connection when it is opened.
    unsafe {
        pw::pw_init(null_mut(), null_mut());
        let main_loop = pw::pw_main_loop_new(null());
        if main_loop.is_null() {
            return Err("Could not create the PipeWire main loop".into());
        }
        let context = pw::pw_context_new(pw::pw_main_loop_get_loop(main_loop), null_mut(), 0);
        if context.is_null() {
            pw::pw_main_loop_destroy(main_loop);
            return Err("Could not create the PipeWire context".into());
        }
        let properties = if inspect.is_some() {
            pw::pw_properties_new(
                c"application.name".as_ptr(),
                c"Logilux QA inspector".as_ptr(),
                null::<std::ffi::c_char>(),
            )
        } else {
            pw::pw_properties_new(
                c"application.name".as_ptr(),
                c"Logilux QA policy client".as_ptr(),
                c"logilux.qa.filter-lease".as_ptr(),
                lease.as_ptr(),
                null::<std::ffi::c_char>(),
            )
        };
        let core = pw::pw_context_connect(context, properties, 0);
        let result = if core.is_null() {
            Err("Could not open the private PipeWire connection".into())
        } else {
            let result = if let Some(target) = inspect {
                inspection::run(core, pw::pw_main_loop_get_loop(main_loop), &target)
                    .map_err(Into::into)
            } else {
                let status = pw::pw_main_loop_run(main_loop);
                if status < 0 {
                    Err(std::io::Error::from_raw_os_error(-status).into())
                } else {
                    Ok(())
                }
            };
            pw::pw_core_disconnect(core);
            result
        };
        pw::pw_context_destroy(context);
        pw::pw_main_loop_destroy(main_loop);
        result
    }
}
