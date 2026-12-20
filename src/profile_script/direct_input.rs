//! Translate G-series key names and scan codes into Linux input events. Each
//! virtual device owns its held keys independently of the macro player.
use super::Budget;
use crate::{error::Result, input::LinuxInputSink, macros::EventSink};
use mlua::{MultiValue, Value};
use std::time::{Duration, Instant};

// Documented G-series scan codes (including the 0x100 extended prefix) are
// distinct from evdev key codes. Keep both in the same allowlisted entry.
const KEYS: &[(&str, u16, u16)] = &[
    ("escape", 0x01, 1),
    ("1", 0x02, 2),
    ("2", 0x03, 3),
    ("3", 0x04, 4),
    ("4", 0x05, 5),
    ("5", 0x06, 6),
    ("6", 0x07, 7),
    ("7", 0x08, 8),
    ("8", 0x09, 9),
    ("9", 0x0a, 10),
    ("0", 0x0b, 11),
    ("minus", 0x0c, 12),
    ("equal", 0x0d, 13),
    ("backspace", 0x0e, 14),
    ("tab", 0x0f, 15),
    ("q", 0x10, 16),
    ("w", 0x11, 17),
    ("e", 0x12, 18),
    ("r", 0x13, 19),
    ("t", 0x14, 20),
    ("y", 0x15, 21),
    ("u", 0x16, 22),
    ("i", 0x17, 23),
    ("o", 0x18, 24),
    ("p", 0x19, 25),
    ("lbracket", 0x1a, 26),
    ("rbracket", 0x1b, 27),
    ("enter", 0x1c, 28),
    ("lctrl", 0x1d, 29),
    ("a", 0x1e, 30),
    ("s", 0x1f, 31),
    ("d", 0x20, 32),
    ("f", 0x21, 33),
    ("g", 0x22, 34),
    ("h", 0x23, 35),
    ("j", 0x24, 36),
    ("k", 0x25, 37),
    ("l", 0x26, 38),
    ("semicolon", 0x27, 39),
    ("quote", 0x28, 40),
    ("tilde", 0x29, 41),
    ("lshift", 0x2a, 42),
    ("backslash", 0x2b, 43),
    ("z", 0x2c, 44),
    ("x", 0x2d, 45),
    ("c", 0x2e, 46),
    ("v", 0x2f, 47),
    ("b", 0x30, 48),
    ("n", 0x31, 49),
    ("m", 0x32, 50),
    ("comma", 0x33, 51),
    ("period", 0x34, 52),
    ("slash", 0x35, 53),
    ("rshift", 0x36, 54),
    ("numstar", 0x37, 55),
    ("lalt", 0x38, 56),
    ("spacebar", 0x39, 57),
    ("capslock", 0x3a, 58),
    ("f1", 0x3b, 59),
    ("f2", 0x3c, 60),
    ("f3", 0x3d, 61),
    ("f4", 0x3e, 62),
    ("f5", 0x3f, 63),
    ("f6", 0x40, 64),
    ("f7", 0x41, 65),
    ("f8", 0x42, 66),
    ("f9", 0x43, 67),
    ("f10", 0x44, 68),
    ("numlock", 0x45, 69),
    ("scrolllock", 0x46, 70),
    ("num7", 0x47, 71),
    ("num8", 0x48, 72),
    ("num9", 0x49, 73),
    ("numminus", 0x4a, 74),
    ("num4", 0x4b, 75),
    ("num5", 0x4c, 76),
    ("num6", 0x4d, 77),
    ("numplus", 0x4e, 78),
    ("num1", 0x4f, 79),
    ("num2", 0x50, 80),
    ("num3", 0x51, 81),
    ("num0", 0x52, 82),
    ("numperiod", 0x53, 83),
    ("non_us_slash", 0x56, 86),
    ("f11", 0x57, 87),
    ("f12", 0x58, 88),
    ("f13", 0x64, 183),
    ("f14", 0x65, 184),
    ("f15", 0x66, 185),
    ("f16", 0x67, 186),
    ("f17", 0x68, 187),
    ("f18", 0x69, 188),
    ("f19", 0x6a, 189),
    ("f20", 0x6b, 190),
    ("f21", 0x6c, 191),
    ("f22", 0x6d, 192),
    ("f23", 0x6e, 193),
    ("f24", 0x76, 194),
    ("numenter", 0x11c, 96),
    ("rctrl", 0x11d, 97),
    ("numslash", 0x135, 98),
    ("printscreen", 0x137, 99),
    ("ralt", 0x138, 100),
    ("pause", 0x146, 119),
    ("home", 0x147, 102),
    ("up", 0x148, 103),
    ("pageup", 0x149, 104),
    ("left", 0x14b, 105),
    ("right", 0x14d, 106),
    ("end", 0x14f, 107),
    ("down", 0x150, 108),
    ("pagedown", 0x151, 109),
    ("insert", 0x152, 110),
    ("delete", 0x153, 111),
    ("lgui", 0x15b, 125),
    ("rgui", 0x15c, 126),
    ("appkey", 0x15d, 127),
];

fn key_codes(args: MultiValue) -> mlua::Result<Vec<u16>> {
    if args.is_empty() || args.len() > KEYS.len() {
        return Err(mlua::Error::runtime(
            "Supply one or more documented keyboard keys",
        ));
    }
    let mut codes = Vec::with_capacity(args.len());
    for arg in args {
        let found = match arg {
            Value::String(name) => {
                let name = name.to_str()?;
                KEYS.iter()
                    .find(|(key, _, _)| key.eq_ignore_ascii_case(name.as_ref()))
            }
            Value::Integer(scan) => u16::try_from(scan)
                .ok()
                .and_then(|scan| KEYS.iter().find(|(_, value, _)| *value == scan)),
            Value::Number(scan)
                if scan.is_finite()
                    && scan.fract() == 0.0
                    && (0.0..=u16::MAX as f64).contains(&scan) =>
            {
                KEYS.iter().find(|(_, value, _)| *value == scan as u16)
            }
            _ => None,
        }
        .ok_or_else(|| mlua::Error::runtime("Unsupported G-series key name or scan code"))?;
        if !codes.contains(&found.2) {
            codes.push(found.2);
        }
    }
    Ok(codes)
}

fn mouse_code(button: u8) -> mlua::Result<u16> {
    match button {
        1 => Ok(0x110),
        2 => Ok(0x112),
        3 => Ok(0x111),
        4 => Ok(0x113),
        5 => Ok(0x114),
        _ => Err(mlua::Error::runtime("Mouse button must be 1 through 5")),
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Kind {
    Keyboard,
    Mouse,
}

trait ScriptSink: EventSink {
    fn relative(&mut self, x: i32, y: i32) -> Result<()>;
    fn wheel(&mut self, clicks: i32) -> Result<()>;
}
impl ScriptSink for LinuxInputSink {
    fn relative(&mut self, x: i32, y: i32) -> Result<()> {
        LinuxInputSink::relative(self, x, y)
    }
    fn wheel(&mut self, clicks: i32) -> Result<()> {
        LinuxInputSink::wheel(self, clicks)
    }
}

#[derive(Default)]
struct HeldOutput {
    sink: Option<Box<dyn ScriptSink>>,
    held: Vec<u16>,
}
impl HeldOutput {
    fn release_all(&mut self) -> Result<()> {
        let Some(mut sink) = self.sink.take() else {
            return Ok(());
        };
        let mut error = None;
        for code in self.held.drain(..).rev() {
            if let Err(failure) = sink.key(code, false) {
                error.get_or_insert(failure);
            }
        }
        // Dropping the uinput descriptor also retires the device if an explicit
        // release could not be delivered.
        error.map_or(Ok(()), Err)
    }
}
impl Drop for HeldOutput {
    fn drop(&mut self) {
        let _ = self.release_all();
    }
}

type Factory = Box<dyn FnMut(Kind) -> Result<Box<dyn ScriptSink>>>;
pub(super) struct DirectInput {
    keyboard: HeldOutput,
    mouse: HeldOutput,
    factory: Factory,
    startup_delay: Duration,
}
#[derive(Clone, Copy)]
enum Action {
    Press,
    Release,
    Tap,
}
impl DirectInput {
    pub(super) fn native() -> Self {
        Self {
            keyboard: Default::default(),
            mouse: Default::default(),
            startup_delay: Duration::from_secs(1),
            factory: Box::new(|kind| {
                let sink = match kind {
                    Kind::Keyboard => LinuxInputSink::open_script_keyboard(
                        &KEYS.iter().map(|(_, _, code)| *code).collect::<Vec<_>>(),
                    )?,
                    Kind::Mouse => LinuxInputSink::open_script_mouse()?,
                };
                Ok(Box::new(sink))
            }),
        }
    }

    fn output(
        &mut self,
        kind: Kind,
        budget: &Budget,
        create: bool,
    ) -> mlua::Result<&mut HeldOutput> {
        let output = match kind {
            Kind::Keyboard => &mut self.keyboard,
            Kind::Mouse => &mut self.mouse,
        };
        if create && output.sink.is_none() {
            budget.check()?;
            let sink = (self.factory)(kind).map_err(mlua::Error::external)?;
            let until = Instant::now() + self.startup_delay;
            while Instant::now() < until {
                budget.check()?;
                std::thread::sleep(
                    until
                        .saturating_duration_since(Instant::now())
                        .min(Duration::from_millis(5)),
                );
            }
            budget.check()?;
            output.sink = Some(sink);
        }
        Ok(output)
    }

    fn keys(
        &mut self,
        kind: Kind,
        codes: &[u16],
        action: Action,
        budget: &Budget,
    ) -> mlua::Result<()> {
        let actions = codes.len() * if matches!(action, Action::Tap) { 2 } else { 1 };
        budget.input_action(!matches!(action, Action::Release), actions)?;
        let output = self.output(kind, budget, !matches!(action, Action::Release))?;
        let Some(sink) = output.sink.as_mut() else {
            return Ok(());
        };
        if matches!(action, Action::Press | Action::Tap) {
            for &code in codes {
                budget.check()?;
                if !output.held.contains(&code) {
                    // Track before writing so a partially-delivered press is
                    // released even when the subsequent SYN fails.
                    output.held.push(code);
                    sink.key(code, true).map_err(mlua::Error::external)?;
                }
            }
        }
        if matches!(action, Action::Release | Action::Tap) {
            for &code in codes.iter().rev() {
                budget.check()?;
                if output.held.contains(&code) {
                    sink.key(code, false).map_err(mlua::Error::external)?;
                    output.held.retain(|held| *held != code);
                }
            }
        }
        Ok(())
    }

    pub(super) fn mouse_pressed(&self, button: u8) -> mlua::Result<bool> {
        Ok(self.mouse.held.contains(&mouse_code(button)?))
    }

    pub(super) fn release(&mut self) -> Result<()> {
        let keyboard = self.keyboard.release_all();
        let mouse = self.mouse.release_all();
        keyboard.and(mouse)
    }
}

pub(super) fn install(
    lua: &mlua::Lua,
    input: std::rc::Rc<std::cell::RefCell<DirectInput>>,
    budget: std::rc::Rc<Budget>,
) -> mlua::Result<()> {
    let globals = lua.globals();
    for (name, action) in [
        ("PressKey", Action::Press),
        ("ReleaseKey", Action::Release),
        ("PressAndReleaseKey", Action::Tap),
    ] {
        let input = input.clone();
        let budget = budget.clone();
        globals.set(
            name,
            lua.create_function(move |_, args: MultiValue| {
                let codes = key_codes(args)?;
                input
                    .borrow_mut()
                    .keys(Kind::Keyboard, &codes, action, &budget)
            })?,
        )?;
    }
    for (name, action) in [
        ("PressMouseButton", Action::Press),
        ("ReleaseMouseButton", Action::Release),
        ("PressAndReleaseMouseButton", Action::Tap),
    ] {
        let input = input.clone();
        let budget = budget.clone();
        globals.set(
            name,
            lua.create_function(move |_, button: u8| {
                let code = mouse_code(button)?;
                input
                    .borrow_mut()
                    .keys(Kind::Mouse, &[code], action, &budget)
            })?,
        )?;
    }
    let move_input = input.clone();
    let move_budget = budget.clone();
    globals.set(
        "MoveMouseRelative",
        lua.create_function(move |_, (x, y): (i32, i32)| {
            move_budget.input_action(true, 1)?;
            if x != 0 || y != 0 {
                let mut input = move_input.borrow_mut();
                let output = input.output(Kind::Mouse, &move_budget, true)?;
                output
                    .sink
                    .as_mut()
                    .expect("created mouse output")
                    .relative(x, y)
                    .map_err(mlua::Error::external)?;
            }
            Ok(())
        })?,
    )?;
    globals.set(
        "MoveMouseWheel",
        lua.create_function(move |_, clicks: i32| {
            budget.input_action(true, 1)?;
            if clicks != 0 {
                let mut input = input.borrow_mut();
                let output = input.output(Kind::Mouse, &budget, true)?;
                output
                    .sink
                    .as_mut()
                    .expect("created mouse output")
                    .wheel(clicks)
                    .map_err(mlua::Error::external)?;
            }
            Ok(())
        })?,
    )?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{error::Error, profile_script::Interpreter};
    use std::{
        cell::RefCell,
        rc::Rc,
        sync::{Arc, atomic::AtomicBool},
    };

    #[derive(Debug, PartialEq, Eq)]
    enum Event {
        Key(Kind, u16, bool),
        Relative(i32, i32),
        Wheel(i32),
        Closed(Kind),
    }

    type Events = Rc<RefCell<Vec<Event>>>;
    struct Recorder {
        kind: Kind,
        events: Events,
        fail_press: bool,
    }
    impl EventSink for Recorder {
        fn key(&mut self, code: u16, pressed: bool) -> Result<()> {
            self.events
                .borrow_mut()
                .push(Event::Key(self.kind, code, pressed));
            if pressed && self.fail_press {
                return Err(Error::Unavailable(
                    "Synthetic incomplete input event".into(),
                ));
            }
            Ok(())
        }
    }
    impl ScriptSink for Recorder {
        fn relative(&mut self, x: i32, y: i32) -> Result<()> {
            self.events.borrow_mut().push(Event::Relative(x, y));
            Ok(())
        }
        fn wheel(&mut self, clicks: i32) -> Result<()> {
            self.events.borrow_mut().push(Event::Wheel(clicks));
            Ok(())
        }
    }
    impl Drop for Recorder {
        fn drop(&mut self) {
            self.events.borrow_mut().push(Event::Closed(self.kind));
        }
    }
    fn interpreter(fail_press: bool) -> (Interpreter, Events) {
        let events: Events = Default::default();
        let recorded = events.clone();
        let input = DirectInput {
            keyboard: Default::default(),
            mouse: Default::default(),
            startup_delay: Duration::ZERO,
            factory: Box::new(move |kind| {
                Ok(Box::new(Recorder {
                    kind,
                    events: recorded.clone(),
                    fail_press,
                }))
            }),
        };
        let interpreter = Interpreter::with_input(
            Arc::new(AtomicBool::new(false)),
            std::sync::Arc::new(std::sync::atomic::AtomicU16::new(0)),
            |_| Ok(()),
            input,
        )
        .unwrap();
        (interpreter, events)
    }

    #[test]
    fn script_keys_and_pointer_use_documented_codes_and_release_owned_inputs() {
        let (lua, events) = interpreter(false);
        lua.load(
            r#"
            function OnEvent(event)
                if event == 'PROFILE_ACTIVATED' then
                    PressKey('lctrl', 'A', 0x1e)
                    ReleaseKey('a')
                    PressAndReleaseKey(0x11d, 'f24')
                    assert(not IsMouseButtonPressed(1))
                    PressMouseButton(1)
                    assert(IsMouseButtonPressed(1))
                    PressAndReleaseMouseButton(2)
                    assert(not IsMouseButtonPressed(2))
                    PressAndReleaseMouseButton(3)
                    PressAndReleaseMouseButton(4)
                    PressAndReleaseMouseButton(5)
                    MoveMouseRelative(-12, 8)
                    MoveMouseWheel(-3)
                else
                    assert(not IsMouseButtonPressed(1))
                    ReleaseMouseButton(1)
                    ReleaseKey('lctrl')
                end
            end
        "#,
        )
        .unwrap();
        lua.event("PROFILE_ACTIVATED", false).unwrap();
        lua.input.borrow_mut().release().unwrap();
        lua.event("PROFILE_DEACTIVATED", true).unwrap();
        use Event::{Closed, Key, Relative, Wheel};
        use Kind::{Keyboard, Mouse};
        assert_eq!(
            *events.borrow(),
            vec![
                Key(Keyboard, 29, true),
                Key(Keyboard, 30, true),
                Key(Keyboard, 30, false),
                Key(Keyboard, 97, true),
                Key(Keyboard, 194, true),
                Key(Keyboard, 194, false),
                Key(Keyboard, 97, false),
                Key(Mouse, 0x110, true),
                Key(Mouse, 0x112, true),
                Key(Mouse, 0x112, false),
                Key(Mouse, 0x111, true),
                Key(Mouse, 0x111, false),
                Key(Mouse, 0x113, true),
                Key(Mouse, 0x113, false),
                Key(Mouse, 0x114, true),
                Key(Mouse, 0x114, false),
                Relative(-12, 8),
                Wheel(-3),
                Key(Keyboard, 29, false),
                Closed(Keyboard),
                Key(Mouse, 0x110, false),
                Closed(Mouse),
            ]
        );
    }

    #[test]
    fn invalid_arguments_and_inactive_events_emit_nothing() {
        for source in [
            "PressKey('a'); function OnEvent() end",
            "function OnEvent() PressKey('a', 'unknown') end",
            "function OnEvent() PressKey(1.5) end",
            "function OnEvent() PressMouseButton(6) end",
            "function OnEvent() PressMouseButton(1.5) end",
        ] {
            let (lua, events) = interpreter(false);
            let result = lua
                .load(source)
                .and_then(|_| lua.event("PROFILE_ACTIVATED", false));
            assert!(result.is_err(), "{source}");
            assert!(events.borrow().is_empty(), "{source}");
        }
        let (lua, events) = interpreter(false);
        lua.load("function OnEvent() MoveMouseRelative(1, 2) end")
            .unwrap();
        assert!(lua.event("PROFILE_DEACTIVATED", true).is_err());
        assert!(events.borrow().is_empty());
    }

    #[test]
    fn partial_press_failure_releases_on_interpreter_drop() {
        let (lua, events) = interpreter(true);
        lua.load("function OnEvent() PressKey('a') end").unwrap();
        assert!(lua.event("PROFILE_ACTIVATED", false).is_err());
        drop(lua);
        assert_eq!(
            *events.borrow(),
            vec![
                Event::Key(Kind::Keyboard, 30, true),
                Event::Key(Kind::Keyboard, 30, false),
                Event::Closed(Kind::Keyboard)
            ]
        );
    }

    #[test]
    fn large_key_batches_respect_the_event_limit() {
        let (lua, events) = interpreter(false);
        lua.load("function OnEvent() for i=1,1000 do PressAndReleaseKey('a','b','c') end end")
            .unwrap();
        assert!(
            lua.event("PROFILE_ACTIVATED", false)
                .unwrap_err()
                .to_string()
                .contains("input action limit")
        );
        assert_eq!(events.borrow().len(), 4092);
    }
}
