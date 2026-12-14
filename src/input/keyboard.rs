//! Translate text into temporary key strokes using the desktop's XKB state.
use crate::error::{Error, Result};
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeMap,
    process::Command,
    ptr::NonNull,
    sync::atomic::AtomicBool,
    time::{Duration, Instant},
};
use xkbcommon_dl::{
    XkbCommon, keysyms, x11,
    xkb_context_flags::XKB_CONTEXT_NO_FLAGS,
    xkb_key_direction::{XKB_KEY_DOWN, XKB_KEY_UP},
    xkb_keymap_compile_flags::XKB_KEYMAP_COMPILE_NO_FLAGS,
    xkb_state_component as state_part, xkbcommon_option,
};

const XKB_EVDEV_OFFSET: u32 = 8;
const MAX_X11_KEYCODE: u32 = u8::MAX as u32;

#[derive(Clone, Copy, Debug, Eq, PartialEq, Deserialize, Serialize)]
pub(crate) struct Stroke {
    pub(crate) key: u16,
    pub(crate) modifiers: [Option<u16>; 2],
}

pub(crate) type Keymap = BTreeMap<char, Stroke>;

#[derive(Serialize, Deserialize)]
enum LayoutReply {
    Layout(Keymap),
    Unavailable(String),
}

pub(crate) fn session_layout(cancel: &AtomicBool) -> Result<Keymap> {
    let mut helper = Command::new(std::env::current_exe()?);
    helper.arg("keyboard-layout-helper");
    let bytes =
        crate::playback::process::output(helper, Instant::now() + Duration::from_secs(2), cancel)?;
    match serde_json::from_slice(&bytes)? {
        LayoutReply::Layout(map) => Ok(map),
        LayoutReply::Unavailable(message) => Err(Error::Unavailable(message)),
    }
}

#[doc(hidden)]
pub fn layout_helper() -> Result<()> {
    let reply = match read_x11_layout() {
        Ok(layout) => LayoutReply::Layout(layout),
        Err(error) => LayoutReply::Unavailable(error.to_string()),
    };
    serde_json::to_writer(std::io::stdout().lock(), &reply)?;
    Ok(())
}

struct Owned<T> {
    pointer: NonNull<T>,
    release: unsafe extern "C" fn(*mut T),
}

impl<T> Owned<T> {
    fn new(pointer: *mut T, release: unsafe extern "C" fn(*mut T), name: &str) -> Result<Self> {
        let pointer = NonNull::new(pointer)
            .ok_or_else(|| Error::Unavailable(format!("Could not read the XKB {name}")))?;
        Ok(Self { pointer, release })
    }

    fn get(&self) -> *mut T {
        self.pointer.as_ptr()
    }
}

impl<T> Drop for Owned<T> {
    fn drop(&mut self) {
        // Each handle originates from its matching constructor and is unref'd once.
        unsafe { (self.release)(self.get()) };
    }
}

fn xkb() -> Result<&'static XkbCommon> {
    xkbcommon_option().ok_or_else(|| Error::Unavailable("The XKB library is unavailable".into()))
}

fn read_x11_layout() -> Result<Keymap> {
    if crate::application_focus::wayland_session() {
        return Err(Error::Unavailable(
            "Text playback needs an active X11 keyboard layout".into(),
        ));
    }
    let xkb = xkb()?;
    let x11 = x11::xkbcommon_x11_option()
        .ok_or_else(|| Error::Unavailable("The X11 XKB library is unavailable".into()))?;
    use x11rb::xcb_ffi::XCBConnection;
    let (connection, _) = XCBConnection::connect(None)
        .map_err(|error| Error::Unavailable(format!("Cannot query the X11 keyboard: {error}")))?;
    let local = rustix::net::getpeername(&connection).is_ok_and(|peer| {
        peer.is_some_and(|address| address.address_family() == rustix::net::AddressFamily::UNIX)
    });
    if !local {
        return Err(Error::Unavailable(
            "Text playback needs a local X11 display".into(),
        ));
    }
    let raw = connection.get_raw_xcb_connection();
    // The XCB connection outlives each request and XKB handle created below.
    let available = unsafe {
        (x11.xkb_x11_setup_xkb_extension)(
            raw,
            x11::XKB_X11_MIN_MAJOR_XKB_VERSION,
            x11::XKB_X11_MIN_MINOR_XKB_VERSION,
            x11::xkb_x11_setup_xkb_extension_flags::XKB_X11_SETUP_XKB_EXTENSION_NO_FLAGS,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            std::ptr::null_mut(),
        )
    };
    if available == 0 {
        return Err(Error::Unavailable(
            "The X11 server has no XKB extension".into(),
        ));
    }
    let device = unsafe { (x11.xkb_x11_get_core_keyboard_device_id)(raw) };
    if device < 0 {
        return Err(Error::Unavailable("No X11 keyboard is available".into()));
    }
    let context = Owned::new(
        unsafe { (xkb.xkb_context_new)(XKB_CONTEXT_NO_FLAGS) },
        *xkb.xkb_context_unref,
        "context",
    )?;
    let keymap = Owned::new(
        unsafe {
            (x11.xkb_x11_keymap_new_from_device)(
                context.get(),
                raw,
                device,
                XKB_KEYMAP_COMPILE_NO_FLAGS,
            )
        },
        *xkb.xkb_keymap_unref,
        "keymap",
    )?;
    let state = Owned::new(
        unsafe { (x11.xkb_x11_state_new_from_device)(keymap.get(), raw, device) },
        *xkb.xkb_state_unref,
        "keyboard state",
    )?;
    let clean_modifiers = unsafe {
        (xkb.xkb_state_serialize_mods)(
            state.get(),
            state_part::XKB_STATE_MODS_DEPRESSED | state_part::XKB_STATE_MODS_LATCHED,
        ) == 0
    };
    if !clean_modifiers {
        return Err(Error::Unavailable(
            "Release the keyboard modifiers before playing a text macro".into(),
        ));
    }
    let (lock, group) = unsafe {
        (
            (xkb.xkb_state_serialize_mods)(state.get(), state_part::XKB_STATE_MODS_LOCKED),
            (xkb.xkb_state_serialize_layout)(state.get(), state_part::XKB_STATE_LAYOUT_EFFECTIVE),
        )
    };
    inverse_map(xkb, &keymap, lock, group)
}

fn inverse_map(
    xkb: &XkbCommon,
    keymap: &Owned<xkbcommon_dl::xkb_keymap>,
    locked_mods: u32,
    group: u32,
) -> Result<Keymap> {
    let (min, max, groups) = unsafe {
        (
            (xkb.xkb_keymap_min_keycode)(keymap.get()),
            (xkb.xkb_keymap_max_keycode)(keymap.get()),
            (xkb.xkb_keymap_num_layouts)(keymap.get()),
        )
    };
    if group >= groups {
        return Err(Error::Unavailable(
            "The active keyboard layout is unavailable".into(),
        ));
    }
    let state = Owned::new(
        unsafe { (xkb.xkb_state_new)(keymap.get()) },
        *xkb.xkb_state_unref,
        "mapping state",
    )?;
    let keys = min.max(XKB_EVDEV_OFFSET + 1)..=max.min(MAX_X11_KEYCODE);
    // Work on an independent XKB state. This never updates the desktop's keyboard.
    unsafe { (xkb.xkb_state_update_mask)(state.get(), 0, 0, locked_mods, 0, 0, group) };
    let symbol = |key| unsafe { (xkb.xkb_state_key_get_one_sym)(state.get(), key) };
    // XKB also defines a virtual <LVL3> key. Select a physical modifier
    // that the Linux input device can actually emit.
    let shift = [42, 54]
        .map(|code| code + XKB_EVDEV_OFFSET)
        .into_iter()
        .find(|&key| {
            keys.contains(&key) && matches!(symbol(key), keysyms::Shift_L | keysyms::Shift_R)
        });
    let level_three = [100, 56, 97, 125, 126, 139, 58]
        .map(|code| code + XKB_EVDEV_OFFSET)
        .into_iter()
        .find(|&key| keys.contains(&key) && symbol(key) == keysyms::ISO_Level3_Shift);
    let mut result = BTreeMap::new();
    for (use_shift, use_level_three) in [(false, false), (true, false), (false, true), (true, true)]
    {
        if (use_shift && shift.is_none()) || (use_level_three && level_three.is_none()) {
            continue;
        }
        let modifiers = [
            shift.filter(|_| use_shift),
            level_three.filter(|_| use_level_three),
        ];
        unsafe { (xkb.xkb_state_update_mask)(state.get(), 0, 0, locked_mods, 0, 0, group) };
        for key in modifiers.iter().flatten() {
            unsafe { (xkb.xkb_state_update_key)(state.get(), *key, XKB_KEY_DOWN) };
        }
        for key in keys.clone() {
            let character = match symbol(key) {
                keysyms::Return => '\n',
                keysyms::Tab => '\t',
                _ => {
                    let value = unsafe { (xkb.xkb_state_key_get_utf32)(state.get(), key) };
                    let Some(character) = char::from_u32(value).filter(|c| !c.is_control()) else {
                        continue;
                    };
                    character
                }
            };
            let code = |key| (key - XKB_EVDEV_OFFSET) as u16;
            result.entry(character).or_insert(Stroke {
                key: code(key),
                modifiers: modifiers.map(|key| key.map(code)),
            });
        }
        for key in modifiers.iter().rev().flatten() {
            unsafe { (xkb.xkb_state_update_key)(state.get(), *key, XKB_KEY_UP) };
        }
    }
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn layout(names: &std::ffi::CStr, group: u32, locked: bool) -> Keymap {
        let xkb = xkb().unwrap();
        let context = Owned::new(
            unsafe { (xkb.xkb_context_new)(XKB_CONTEXT_NO_FLAGS) },
            *xkb.xkb_context_unref,
            "context",
        )
        .unwrap();
        let rules = xkbcommon_dl::xkb_rule_names {
            rules: c"evdev".as_ptr(),
            model: c"pc105".as_ptr(),
            layout: names.as_ptr(),
            variant: std::ptr::null(),
            options: c"".as_ptr(),
        };
        let keymap = Owned::new(
            unsafe {
                (xkb.xkb_keymap_new_from_names)(context.get(), &rules, XKB_KEYMAP_COMPILE_NO_FLAGS)
            },
            *xkb.xkb_keymap_unref,
            "keymap",
        )
        .unwrap();
        let locked = if locked {
            1 << unsafe { (xkb.xkb_keymap_mod_get_index)(keymap.get(), c"Lock".as_ptr()) }
        } else {
            0
        };
        inverse_map(xkb, &keymap, locked, group).unwrap()
    }

    #[test]
    fn text_strokes_follow_the_active_layout_and_shift_level() {
        let us = layout(c"us,de", 0, false);
        let de = layout(c"us,de", 1, false);
        assert_eq!(
            us[&'y'],
            Stroke {
                key: 21,
                modifiers: [None, None]
            }
        );
        assert_eq!(
            de[&'y'],
            Stroke {
                key: 44,
                modifiers: [None, None]
            }
        );
        assert_eq!(
            de[&'Y'],
            Stroke {
                key: 44,
                modifiers: [Some(42), None]
            }
        );
        assert_eq!(
            de[&'€'],
            Stroke {
                key: 18,
                modifiers: [None, Some(100)]
            }
        );
        assert_eq!(us[&'\n'].key, 28);
        assert_eq!(us[&'\t'].key, 15);
        assert!(!us.contains_key(&'\u{1b}'));
        assert!(!us.contains_key(&'🦀'));
    }

    #[test]
    fn locked_caps_inverts_the_preferred_shift_for_letters() {
        let keys = layout(c"us", 0, true);
        assert_eq!(keys[&'A'].modifiers, [None, None]);
        assert_eq!(keys[&'a'].modifiers, [Some(42), None]);
        assert_eq!(keys[&'!'].modifiers, [Some(42), None]);
    }
}
