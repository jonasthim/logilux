use crate::{
    error::{Error, Result},
    macros::EventSink,
};
use std::{
    fs::{self, File, OpenOptions},
    io::Write,
    os::{fd::AsRawFd, unix::fs::OpenOptionsExt},
    path::{Path, PathBuf},
};
pub(crate) mod keyboard;
pub(crate) mod keyboard_portal;
#[doc(hidden)]
pub use keyboard::layout_helper as keyboard_layout_helper;

const UI_SET_EVBIT: libc::c_ulong = 0x40045564;
const UI_SET_KEYBIT: libc::c_ulong = 0x40045565;
const UI_SET_RELBIT: libc::c_ulong = 0x40045566;
const UI_DEV_SETUP: libc::c_ulong = 0x405c5503;
const UI_DEV_CREATE: libc::c_ulong = 0x5501;
const UI_DEV_DESTROY: libc::c_ulong = 0x5502;
const SYSNAME_SIZE: usize = 64;
const UI_GET_SYSNAME: libc::c_ulong = 0x8000552c | ((SYSNAME_SIZE as libc::c_ulong) << 16);
#[repr(C)]
struct InputId {
    bus: u16,
    vendor: u16,
    product: u16,
    version: u16,
}
#[repr(C)]
struct Setup {
    id: InputId,
    name: [u8; 80],
    ff_effects_max: u32,
}
#[repr(C)]
struct InputEvent {
    time: libc::timeval,
    event_type: u16,
    code: u16,
    value: i32,
}
pub struct LinuxInputSink {
    file: File,
    created: bool,
}
impl LinuxInputSink {
    pub fn open(codes: &[u16]) -> Result<Self> {
        Self::open_device(codes, &[], b"Logilux macro output", 1)
    }

    pub(crate) fn open_script_keyboard(codes: &[u16]) -> Result<Self> {
        Self::open_device(codes, &[], b"Logilux script keyboard", 2)
    }

    pub(crate) fn open_script_mouse() -> Result<Self> {
        Self::open_device(
            &[0x110, 0x111, 0x112, 0x113, 0x114],
            &[0, 1, 8],
            b"Logilux script mouse",
            3,
        )
    }

    fn open_device(codes: &[u16], relative: &[u16], name: &[u8], product: u16) -> Result<Self> {
        let file = OpenOptions::new()
            .write(true)
            .custom_flags(libc::O_NONBLOCK | libc::O_CLOEXEC)
            .open("/dev/uinput")
            .map_err(|e| Error::Unavailable(format!("Cannot open /dev/uinput: {e}")))?;
        let mut sink = Self {
            file,
            created: false,
        };
        // SAFETY: all requests below use Linux uinput's fixed ABI; integer bit arguments are values.
        if unsafe { libc::ioctl(sink.file.as_raw_fd(), UI_SET_EVBIT, 1 as libc::c_ulong) } < 0 {
            return Err(std::io::Error::last_os_error().into());
        }
        for code in codes {
            if !(1..=767).contains(code) {
                return Err(Error::Protocol("Invalid input key".into()));
            }
            if unsafe { libc::ioctl(sink.file.as_raw_fd(), UI_SET_KEYBIT, *code as libc::c_ulong) }
                < 0
            {
                return Err(std::io::Error::last_os_error().into());
            }
        }
        if !relative.is_empty() {
            // EV_REL and its axis bits advertise a normal relative pointer.
            if unsafe { libc::ioctl(sink.file.as_raw_fd(), UI_SET_EVBIT, 2 as libc::c_ulong) } < 0 {
                return Err(std::io::Error::last_os_error().into());
            }
            for code in relative {
                if unsafe {
                    libc::ioctl(sink.file.as_raw_fd(), UI_SET_RELBIT, *code as libc::c_ulong)
                } < 0
                {
                    return Err(std::io::Error::last_os_error().into());
                }
            }
        }
        let mut setup = Setup {
            id: InputId {
                bus: 0x03,
                vendor: 0x1209,
                product,
                version: 1,
            },
            name: [0; 80],
            ff_effects_max: 0,
        };
        setup.name[..name.len()].copy_from_slice(name);
        if unsafe { libc::ioctl(sink.file.as_raw_fd(), UI_DEV_SETUP, &setup) } < 0 {
            return Err(std::io::Error::last_os_error().into());
        }
        if unsafe { libc::ioctl(sink.file.as_raw_fd(), UI_DEV_CREATE) } < 0 {
            return Err(std::io::Error::last_os_error().into());
        }
        sink.created = true;
        Ok(sink)
    }
    pub(crate) fn event_node(&self) -> Result<PathBuf> {
        let mut bytes = [0u8; SYSNAME_SIZE];
        // UI_GET_SYSNAME writes at most the length encoded in the ioctl number.
        if unsafe { libc::ioctl(self.file.as_raw_fd(), UI_GET_SYSNAME, bytes.as_mut_ptr()) } < 0 {
            return Err(std::io::Error::last_os_error().into());
        }
        let valid_number = |name: &str, prefix: &str| {
            name.strip_prefix(prefix).is_some_and(|number| {
                !number.is_empty() && number.bytes().all(|byte| byte.is_ascii_digit())
            })
        };
        let input = std::ffi::CStr::from_bytes_until_nul(&bytes)
            .ok()
            .and_then(|name| name.to_str().ok())
            .filter(|name| valid_number(name, "input"))
            .ok_or_else(|| Error::Protocol("Invalid macro input device name".into()))?;
        let folder = Path::new("/sys/devices/virtual/input").join(input);
        let mut nodes = fs::read_dir(folder)?.filter_map(|entry| {
            let name = entry.ok()?.file_name().into_string().ok()?;
            valid_number(&name, "event").then_some(name)
        });
        let event = nodes
            .next()
            .filter(|_| nodes.next().is_none())
            .ok_or_else(|| {
                Error::Unavailable("Could not identify the Logilux input event node".into())
            })?;
        Ok(Path::new("/dev/input").join(event))
    }

    pub(crate) fn relative(&mut self, x: i32, y: i32) -> Result<()> {
        if x != 0 {
            self.event(2, 0, x)?;
        }
        if y != 0 {
            self.event(2, 1, y)?;
        }
        self.event(0, 0, 0)
    }

    pub(crate) fn wheel(&mut self, clicks: i32) -> Result<()> {
        self.event(2, 8, clicks)?;
        self.event(0, 0, 0)
    }

    fn event(&mut self, event_type: u16, code: u16, value: i32) -> Result<()> {
        // SAFETY: zero initialization gives a valid timeval/input_event, including any padding.
        let mut event: InputEvent = unsafe { std::mem::zeroed() };
        event.event_type = event_type;
        event.code = code;
        event.value = value;
        // SAFETY: repr(C) matches Linux input_event on the supported x86-64 host; all bytes are initialized.
        let bytes = unsafe {
            std::slice::from_raw_parts(
                (&event as *const InputEvent).cast::<u8>(),
                std::mem::size_of::<InputEvent>(),
            )
        };
        self.file.write_all(bytes)?;
        Ok(())
    }
}
impl EventSink for LinuxInputSink {
    fn key(&mut self, code: u16, pressed: bool) -> Result<()> {
        self.event(1, code, i32::from(pressed))?;
        self.event(0, 0, 0)
    }
}
impl Drop for LinuxInputSink {
    fn drop(&mut self) {
        if self.created {
            unsafe {
                libc::ioctl(self.file.as_raw_fd(), UI_DEV_DESTROY);
            }
        }
    }
}
