use crate::{
    error::{Error, Result},
    macros::EventSink,
};
use std::{
    fs::{File, OpenOptions},
    io::Write,
    os::{fd::AsRawFd, unix::fs::OpenOptionsExt},
};
pub(crate) mod keyboard;
pub(crate) mod keyboard_portal;
#[doc(hidden)]
pub use keyboard::layout_helper as keyboard_layout_helper;

const UI_SET_EVBIT: libc::c_ulong = 0x40045564;
const UI_SET_KEYBIT: libc::c_ulong = 0x40045565;
const UI_DEV_SETUP: libc::c_ulong = 0x405c5503;
const UI_DEV_CREATE: libc::c_ulong = 0x5501;
const UI_DEV_DESTROY: libc::c_ulong = 0x5502;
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
        let mut setup = Setup {
            id: InputId {
                bus: 0x03,
                vendor: 0x1209,
                product: 1,
                version: 1,
            },
            name: [0; 80],
            ff_effects_max: 0,
        };
        let name = b"Logilux macro output";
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
