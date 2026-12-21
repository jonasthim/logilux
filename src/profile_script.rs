//! Profile-scoped Lua callbacks. The interpreter runs in a dedicated child.
use crate::{
    devices::{
        gaming_keys::GamingKey,
        script_inputs::{ScriptInputEvent, ScriptInputKind},
    },
    error::{Error, Result},
};
use mlua::{
    Function, HookTriggers, Lua, LuaOptions, MultiValue, StdLib, VmState, chunk::ChunkMode,
};
use serde::{Deserialize, Serialize};
use std::{
    cell::{Cell, RefCell},
    collections::VecDeque,
    io::{BufRead, BufReader, Read, Write},
    rc::Rc,
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicU16, Ordering},
    },
    time::{Duration, Instant},
};

mod direct_input;

pub(crate) const MAX_SOURCE_BYTES: usize = 64 * 1024;
const MAX_MEMORY: usize = 8 * 1024 * 1024;
const MAX_LOG_BYTES: usize = 4096;
const MAX_OUTPUTS: usize = 128;
const MESSAGE_CAPACITY: usize = MAX_OUTPUTS * 3 + 2;
const EVENT_CAPACITY: usize = 64;
const ACTIVATION_LIMIT: Duration = Duration::from_secs(5);
const DEACTIVATION_LIMIT: Duration = Duration::from_millis(200);

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(tag = "event", content = "data")]
pub enum ScriptOutput {
    Log(String),
    ClearLog,
    PlayMacro(String),
    AbortMacro,
    SetKeyboardBank(u8),
    Activated,
    EventFinished,
    Deactivated,
    Failed(String),
}

/// State frames may arrive during a callback. Only event frames enter the
/// single-flight Lua dispatch queue.
#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
enum HelperInput {
    Event(ScriptInputEvent),
    MouseButtons(u16),
}

// Physical slots 2 and 3 use the reverse order from the G-series Lua API.
// This conversion works in both directions.
fn mouse_button_number(button: u8) -> mlua::Result<u8> {
    match button {
        2 => Ok(3),
        3 => Ok(2),
        n if (1..=16).contains(&n) => Ok(n),
        _ => Err(mlua::Error::runtime("Invalid mouse-button callback number")),
    }
}

pub(crate) fn valid_source(source: &str) -> bool {
    !source.trim().is_empty() && source.len() <= MAX_SOURCE_BYTES && !source.contains('\0')
}

struct Budget {
    started: Instant,
    deadline: Cell<Instant>,
    outputs: Cell<usize>,
    input_actions: Cell<usize>,
    cancelled: Arc<AtomicBool>,
    deactivating: Cell<bool>,
    event_running: Cell<bool>,
}
impl Budget {
    fn check(&self) -> mlua::Result<()> {
        if !self.deactivating.get() && self.cancelled.load(Ordering::Relaxed) {
            return Err(mlua::Error::runtime("Profile script cancelled"));
        }
        if Instant::now() >= self.deadline.get() {
            return Err(mlua::Error::runtime(
                "Profile script callback exceeded its time limit",
            ));
        }
        Ok(())
    }
    fn output(&self) -> mlua::Result<()> {
        self.check()?;
        let count = self.outputs.get();
        if count >= MAX_OUTPUTS {
            return Err(mlua::Error::runtime(
                "Profile script callback emitted too many messages",
            ));
        }
        self.outputs.set(count + 1);
        Ok(())
    }
    fn input_action(&self, creates_input: bool, actions: usize) -> mlua::Result<()> {
        self.check()?;
        if !self.event_running.get() || (creates_input && self.deactivating.get()) {
            return Err(mlua::Error::runtime(
                "Send inputs from an active profile event",
            ));
        }
        let count = self.input_actions.get();
        if count + actions > 4096 {
            return Err(mlua::Error::runtime(
                "Profile script callback exceeded its input action limit",
            ));
        }
        self.input_actions.set(count + actions);
        Ok(())
    }
    fn callback(&self, deactivating: bool) {
        self.deactivating.set(deactivating);
        self.event_running.set(true);
        self.outputs.set(0);
        self.input_actions.set(0);
        self.deadline.set(
            Instant::now()
                + if deactivating {
                    DEACTIVATION_LIMIT
                } else {
                    ACTIVATION_LIMIT
                },
        );
    }
}

struct MKeyState {
    keyboard: Cell<u8>,
    mouse: Cell<u8>,
}

impl Default for MKeyState {
    fn default() -> Self {
        Self {
            keyboard: Cell::new(1),
            mouse: Cell::new(1),
        }
    }
}

impl MKeyState {
    fn bank(&self, family: Option<&str>) -> mlua::Result<&Cell<u8>> {
        match family.unwrap_or("kb") {
            "kb" => Ok(&self.keyboard),
            "mouse" => Ok(&self.mouse),
            _ => Err(mlua::Error::runtime("Invalid M-key device family")),
        }
    }
}

struct Interpreter {
    lua: Lua,
    budget: Rc<Budget>,
    input: Rc<RefCell<direct_input::DirectInput>>,
    primary_enabled: Rc<Cell<bool>>,
    primary_reported: Cell<bool>,
    m_keys: Rc<MKeyState>,
    emit: Rc<dyn Fn(ScriptOutput) -> mlua::Result<()>>,
}
impl Interpreter {
    fn new(
        cancelled: Arc<AtomicBool>,
        mouse_buttons: Arc<AtomicU16>,
        emit: impl Fn(ScriptOutput) -> mlua::Result<()> + 'static,
    ) -> mlua::Result<Self> {
        Self::with_input(
            cancelled,
            mouse_buttons,
            emit,
            direct_input::DirectInput::native(),
        )
    }

    fn with_input(
        cancelled: Arc<AtomicBool>,
        mouse_buttons: Arc<AtomicU16>,
        emit: impl Fn(ScriptOutput) -> mlua::Result<()> + 'static,
        input: direct_input::DirectInput,
    ) -> mlua::Result<Self> {
        let lua = Lua::new_with(
            StdLib::TABLE | StdLib::STRING | StdLib::MATH | StdLib::UTF8,
            LuaOptions::default(),
        )?;
        lua.set_memory_limit(MAX_MEMORY)?;
        let globals = lua.globals();
        // Base functions that load other code or can catch the instruction-limit
        // error are intentionally absent. I/O, OS, package and debug libraries
        // are never loaded into the profile environment.
        for name in [
            "load",
            "loadfile",
            "dofile",
            "require",
            "collectgarbage",
            "pcall",
            "xpcall",
            "print",
        ] {
            globals.set(name, mlua::Value::Nil)?;
        }
        let string = globals.get::<mlua::Table>("string")?;
        string.set("dump", mlua::Value::Nil)?;
        let format = string.get::<Function>("format")?;
        let started = Instant::now();
        let budget = Rc::new(Budget {
            started,
            deadline: Cell::new(started + ACTIVATION_LIMIT),
            outputs: Cell::new(0),
            input_actions: Cell::new(0),
            cancelled,
            deactivating: Cell::new(false),
            event_running: Cell::new(false),
        });
        let hook_budget = budget.clone();
        lua.set_hook(
            HookTriggers::new().every_nth_instruction(1000),
            move |_, _| {
                hook_budget.check()?;
                Ok(VmState::Continue)
            },
        )?;
        let emit: Rc<dyn Fn(ScriptOutput) -> mlua::Result<()>> = Rc::new(emit);
        let log_budget = budget.clone();
        let log_emit = emit.clone();
        let log = lua.create_function(move |_, args: MultiValue| {
            log_budget.output()?;
            let formatted: mlua::LuaString = format.call(args)?;
            let text = formatted.to_string_lossy();
            if text.len() > MAX_LOG_BYTES {
                return Err(mlua::Error::runtime(
                    "Profile script log message is too long",
                ));
            }
            log_emit(ScriptOutput::Log(text))
        })?;
        globals.set("OutputLogMessage", log.clone())?;
        globals.set("OutputDebugMessage", log)?;
        let clear_budget = budget.clone();
        let clear_emit = emit.clone();
        globals.set(
            "ClearLog",
            lua.create_function(move |_, ()| {
                clear_budget.output()?;
                clear_emit(ScriptOutput::ClearLog)
            })?,
        )?;
        let play_budget = budget.clone();
        let play_emit = emit.clone();
        globals.set(
            "PlayMacro",
            lua.create_function(move |_, name: String| {
                play_budget.output()?;
                if !play_budget.event_running.get() || play_budget.deactivating.get() {
                    return Err(mlua::Error::runtime(
                        "Start macros from an active profile event",
                    ));
                }
                crate::model::validate_name(&name).map_err(mlua::Error::external)?;
                play_emit(ScriptOutput::PlayMacro(name))
            })?,
        )?;
        let abort_budget = budget.clone();
        let abort_emit = emit.clone();
        globals.set(
            "AbortMacro",
            lua.create_function(move |_, ()| {
                abort_budget.output()?;
                abort_emit(ScriptOutput::AbortMacro)
            })?,
        )?;
        let m_keys = Rc::new(MKeyState::default());
        let query_keys = m_keys.clone();
        let query_budget = budget.clone();
        globals.set(
            "GetMKeyState",
            lua.create_function(move |_, family: Option<String>| {
                query_budget.check()?;
                Ok(query_keys.bank(family.as_deref())?.get())
            })?,
        )?;
        let set_keys = m_keys.clone();
        let set_budget = budget.clone();
        let set_emit = emit.clone();
        globals.set(
            "SetMKeyState",
            lua.create_function(move |_, (bank, family): (u8, Option<String>)| {
                if !(1..=3).contains(&bank) {
                    return Err(mlua::Error::runtime("Invalid M-key bank"));
                }
                set_budget.output()?;
                if !set_budget.event_running.get() || set_budget.deactivating.get() {
                    return Err(mlua::Error::runtime(
                        "Select M-key banks from an active profile event",
                    ));
                }
                set_keys.bank(family.as_deref())?.set(bank);
                if family.as_deref().unwrap_or("kb") == "kb" {
                    set_emit(ScriptOutput::SetKeyboardBank(bank))?;
                }
                Ok(())
            })?,
        )?;
        let sleep_budget = budget.clone();
        globals.set(
            "Sleep",
            lua.create_function(move |_, millis: u32| {
                sleep_budget.check()?;
                let until = Instant::now() + Duration::from_millis(u64::from(millis));
                while Instant::now() < until {
                    sleep_budget.check()?;
                    std::thread::sleep(
                        until
                            .saturating_duration_since(Instant::now())
                            .min(Duration::from_millis(5)),
                    );
                }
                sleep_budget.check()
            })?,
        )?;
        let clock_budget = budget.clone();
        globals.set(
            "GetRunningTime",
            lua.create_function(move |_, ()| {
                clock_budget.check()?;
                Ok(clock_budget
                    .started
                    .elapsed()
                    .as_millis()
                    .min(u128::from(u64::MAX)) as u64)
            })?,
        )?;
        let primary_enabled = Rc::new(Cell::new(false));
        let primary_setting = primary_enabled.clone();
        let primary_budget = budget.clone();
        globals.set(
            "EnablePrimaryMouseButtonEvents",
            lua.create_function(move |_, enabled: bool| {
                primary_budget.check()?;
                primary_setting.set(enabled);
                Ok(())
            })?,
        )?;
        let input = Rc::new(RefCell::new(input));
        direct_input::install(&lua, input.clone(), budget.clone())?;
        let query_input = input.clone();
        let query_budget = budget.clone();
        globals.set(
            "IsMouseButtonPressed",
            lua.create_function(move |_, button: u8| {
                query_budget.check()?;
                let synthetic = query_input.borrow().mouse_pressed(button)?;
                let slot = mouse_button_number(button)?;
                Ok(synthetic || mouse_buttons.load(Ordering::Relaxed) & (1 << (slot - 1)) != 0)
            })?,
        )?;
        drop(globals);
        Ok(Self {
            lua,
            budget,
            input,
            primary_enabled,
            primary_reported: Cell::new(false),
            m_keys,
            emit,
        })
    }

    fn load(&self, source: &str) -> mlua::Result<()> {
        if !valid_source(source) {
            return Err(mlua::Error::runtime("Invalid profile script source"));
        }
        self.lua
            .load(source)
            .set_name("profile script")
            .set_mode(ChunkMode::Text)
            .exec()?;
        self.lua.globals().get::<Function>("OnEvent")?;
        Ok(())
    }
    fn event(&self, event: &'static str, deactivating: bool) -> mlua::Result<()> {
        self.budget.callback(deactivating);
        let handler = self.lua.globals().get::<Function>("OnEvent")?;
        handler.call::<()>((event, mlua::Value::Nil, mlua::Value::Nil))
    }

    fn input_event(&self, event: ScriptInputEvent) -> mlua::Result<()> {
        let (name, number, family) = match event {
            ScriptInputEvent::Keyboard(event) => {
                let (name, number) = match (event.key, event.pressed) {
                    (GamingKey::G(n), true) if (1..=32).contains(&n) => ("G_PRESSED", n),
                    (GamingKey::G(n), false) if (1..=32).contains(&n) => ("G_RELEASED", n),
                    (GamingKey::M(n), true) if (1..=3).contains(&n) => ("M_PRESSED", n),
                    (GamingKey::M(n), false) if (1..=3).contains(&n) => ("M_RELEASED", n),
                    _ => return Err(mlua::Error::runtime("Invalid gaming-key callback number")),
                };
                (name, number, "kb")
            }
            ScriptInputEvent::Mouse(event) => {
                // The physical HID bitmap orders the first three slots as
                // left, right, middle. The G-series Lua API uses left, middle, right.
                let number = mouse_button_number(event.button)?;
                if number == 1 {
                    let report = if event.pressed {
                        let enabled = self.primary_enabled.get();
                        self.primary_reported.set(enabled);
                        enabled
                    } else {
                        // Deliver the matching release even if reporting was
                        // disabled by the script while the button was held.
                        self.primary_reported.replace(false)
                    };
                    if !report {
                        return Ok(());
                    }
                }
                let name = if event.pressed {
                    "MOUSE_BUTTON_PRESSED"
                } else {
                    "MOUSE_BUTTON_RELEASED"
                };
                (name, number, "mouse")
            }
        };
        self.budget.callback(false);
        if name == "M_PRESSED" {
            self.m_keys.keyboard.set(number);
            self.budget.output()?;
            (self.emit)(ScriptOutput::SetKeyboardBank(number))?;
        }
        self.lua
            .globals()
            .get::<Function>("OnEvent")?
            .call::<()>((name, number, family))
    }
}

fn report_error(error: impl std::fmt::Display) -> ScriptOutput {
    let mut message = error.to_string();
    if message.len() > MAX_LOG_BYTES {
        message.truncate(message.floor_char_boundary(MAX_LOG_BYTES));
    }
    ScriptOutput::Failed(message)
}

fn send(output: ScriptOutput) -> mlua::Result<()> {
    let mut stdout = std::io::stdout().lock();
    serde_json::to_writer(&mut stdout, &output).map_err(mlua::Error::external)?;
    stdout.write_all(b"\n").map_err(mlua::Error::external)?;
    stdout.flush().map_err(mlua::Error::external)
}

/// Private helper entry point. The parent supplies a JSON source line and
/// subsequent hardware button events, and closes stdin to deactivate it. The helper does not open profile storage or
/// physical devices. Explicit input calls use its owned virtual input devices.
pub fn run_helper() -> Result<()> {
    // The parent also arms its death signal before exec. Disable core dumps in
    // this interpreter and limit address space independently of Lua's allocator.
    for (resource, maximum) in [(libc::RLIMIT_AS, 512 * 1024 * 1024), (libc::RLIMIT_CORE, 0)] {
        let limit = libc::rlimit {
            rlim_cur: maximum,
            rlim_max: maximum,
        };
        if unsafe { libc::setrlimit(resource, &limit) } < 0 {
            return Err(std::io::Error::last_os_error().into());
        }
    }
    if unsafe { libc::prctl(libc::PR_SET_DUMPABLE, 0) } < 0 {
        return Err(std::io::Error::last_os_error().into());
    }
    let mut line = String::new();
    {
        let mut input = std::io::stdin()
            .lock()
            .take((MAX_SOURCE_BYTES * 6 + 4) as u64);
        input.read_line(&mut line)?;
    }
    let source: String = serde_json::from_str(&line)?;
    if !line.ends_with('\n') || !valid_source(&source) {
        return Err(Error::Unavailable("Invalid profile script source".into()));
    }
    let cancelled = Arc::new(AtomicBool::new(false));
    let stop = cancelled.clone();
    let input_failed = Arc::new(AtomicBool::new(false));
    let failed = input_failed.clone();
    let mouse_buttons = Arc::new(AtomicU16::new(0));
    let reader_mouse_buttons = mouse_buttons.clone();
    // Only one callback may be in flight. A second queued event or a malformed
    // private frame terminates the script instead of losing button releases.
    let (send_event, receive_event) = std::sync::mpsc::sync_channel::<ScriptInputEvent>(1);
    std::thread::spawn(move || {
        let mut input = std::io::stdin().lock();
        let mut line = Vec::new();
        loop {
            line.clear();
            match (&mut input).take(1024).read_until(b'\n', &mut line) {
                Ok(0) => break,
                Ok(_) if line.last() == Some(&b'\n') => {
                    match serde_json::from_slice::<HelperInput>(&line) {
                        Ok(HelperInput::Event(event)) if send_event.try_send(event).is_ok() => {
                            continue;
                        }
                        Ok(HelperInput::MouseButtons(mask)) => {
                            reader_mouse_buttons.store(mask, Ordering::Relaxed);
                            continue;
                        }
                        _ => {}
                    }
                }
                _ => {}
            }
            failed.store(true, Ordering::Relaxed);
            break;
        }
        reader_mouse_buttons.store(0, Ordering::Relaxed);
        stop.store(true, Ordering::Relaxed);
    });
    let run = || -> mlua::Result<()> {
        let interpreter = Interpreter::new(cancelled.clone(), mouse_buttons, send)?;
        if let Err(error) = interpreter.load(&source) {
            return if cancelled.load(Ordering::Relaxed) {
                if input_failed.load(Ordering::Relaxed) {
                    Err(mlua::Error::runtime(
                        "Profile script input event transport failed",
                    ))
                } else {
                    send(ScriptOutput::Deactivated)
                }
            } else {
                Err(error)
            };
        }
        let result = interpreter.event("PROFILE_ACTIVATED", false);
        if result.is_ok() {
            send(ScriptOutput::Activated)?;
            while !cancelled.load(Ordering::Relaxed) {
                match receive_event.recv_timeout(Duration::from_millis(10)) {
                    Ok(event) if !cancelled.load(Ordering::Relaxed) => {
                        match interpreter.input_event(event) {
                            Ok(()) => send(ScriptOutput::EventFinished)?,
                            Err(_) if cancelled.load(Ordering::Relaxed) => break,
                            Err(error) => return Err(error),
                        }
                    }
                    Ok(_) | Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => break,
                    Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {}
                }
            }
        } else if !cancelled.load(Ordering::Relaxed) {
            return result;
        }
        // Release all virtual input before giving deactivation code a final callback.
        let released = interpreter
            .input
            .borrow_mut()
            .release()
            .map_err(mlua::Error::external);
        let deactivated = interpreter.event("PROFILE_DEACTIVATED", true);
        released.and(deactivated)?;
        if input_failed.load(Ordering::Relaxed) {
            return Err(mlua::Error::runtime(
                "Profile script input event transport failed",
            ));
        }
        send(ScriptOutput::Deactivated)
    };
    if let Err(error) = run() {
        send(report_error(error)).map_err(|error| Error::Protocol(error.to_string()))?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    #[test]
    fn profile_callbacks_keep_state_and_emit_supported_commands() {
        let outputs = Rc::new(RefCell::new(Vec::new()));
        let observed = outputs.clone();
        let lua = Interpreter::new(
            Arc::new(AtomicBool::new(false)),
            Arc::new(AtomicU16::new(0)),
            move |output| {
                observed.borrow_mut().push(output);
                Ok(())
            },
        )
        .unwrap();
        lua.load(
            r#"
            local count = 0
            function OnEvent(event, arg, family)
                assert(arg == nil and family == nil)
                count = count + 1
                OutputLogMessage("%s %d\n", event, count)
                if event == "PROFILE_ACTIVATED" then
                    PlayMacro("Meeting shortcut")
                    local before = GetRunningTime()
                    Sleep(10)
                    assert(GetRunningTime() >= before + 10)
                else
                    AbortMacro()
                end
            end
        "#,
        )
        .unwrap();
        lua.event("PROFILE_ACTIVATED", false).unwrap();
        lua.event("PROFILE_DEACTIVATED", true).unwrap();
        assert_eq!(
            *outputs.borrow(),
            vec![
                ScriptOutput::Log("PROFILE_ACTIVATED 1\n".into()),
                ScriptOutput::PlayMacro("Meeting shortcut".into()),
                ScriptOutput::Log("PROFILE_DEACTIVATED 2\n".into()),
                ScriptOutput::AbortMacro
            ]
        );
    }

    #[test]
    fn m_key_state_tracks_independent_families_and_physical_mode_presses() {
        use crate::devices::gaming_keys::GamingKeyEvent;
        let outputs = Rc::new(RefCell::new(Vec::new()));
        let observed = outputs.clone();
        let lua = Interpreter::new(
            Arc::new(AtomicBool::new(false)),
            Arc::new(AtomicU16::new(0)),
            move |output| {
                observed.borrow_mut().push(output);
                Ok(())
            },
        )
        .unwrap();
        lua.load(
            r#"
            function OnEvent(event, arg, family)
                if event == 'PROFILE_ACTIVATED' then
                    assert(GetMKeyState() == 1 and GetMKeyState('mouse') == 1)
                    SetMKeyState(3)
                    SetMKeyState(2, 'mouse')
                    assert(GetMKeyState('kb') == 3 and GetMKeyState('mouse') == 2)
                elseif event == 'M_PRESSED' or event == 'M_RELEASED' then
                    assert(family == 'kb' and GetMKeyState() == arg)
                    assert(GetMKeyState('mouse') == 2)
                end
            end
        "#,
        )
        .unwrap();
        lua.event("PROFILE_ACTIVATED", false).unwrap();
        for pressed in [true, false] {
            lua.input_event(ScriptInputEvent::Keyboard(GamingKeyEvent {
                key: GamingKey::M(2),
                pressed,
            }))
            .unwrap();
        }
        assert_eq!(
            *outputs.borrow(),
            [
                ScriptOutput::SetKeyboardBank(3),
                ScriptOutput::SetKeyboardBank(2)
            ]
        );
        for script in [
            "SetMKeyState(0)",
            "SetMKeyState(4)",
            "SetMKeyState(1.5)",
            "SetMKeyState(2, 'other')",
            "GetMKeyState('other')",
        ] {
            lua.load(&format!("function OnEvent() {script} end"))
                .unwrap();
            assert!(lua.event("PROFILE_ACTIVATED", false).is_err(), "{script}");
        }
        lua.load("function OnEvent() SetMKeyState(1) end").unwrap();
        assert!(lua.event("PROFILE_DEACTIVATED", true).is_err());
    }

    #[test]
    fn mouse_callbacks_follow_lua_numbering_and_primary_opt_in() {
        use crate::devices::mouse_buttons::MouseButtonEvent;
        let outputs = Rc::new(RefCell::new(Vec::new()));
        let observed = outputs.clone();
        let lua = Interpreter::new(
            Arc::new(AtomicBool::new(false)),
            Arc::new(AtomicU16::new(0)),
            move |output| {
                observed.borrow_mut().push(output);
                Ok(())
            },
        )
        .unwrap();
        lua.load(
            r#"
            function OnEvent(event, arg, family)
                if arg then
                    OutputLogMessage('%s %d %s', event, arg, family)
                    if event == 'MOUSE_BUTTON_PRESSED' and arg == 3 then
                        EnablePrimaryMouseButtonEvents(true)
                    elseif event == 'MOUSE_BUTTON_PRESSED' and arg == 1 then
                        EnablePrimaryMouseButtonEvents(false)
                    end
                end
            end
        "#,
        )
        .unwrap();
        lua.event("PROFILE_ACTIVATED", false).unwrap();
        for (button, pressed) in [
            (1, true),
            (1, false),
            (2, true),
            (2, false),
            (1, true),
            (1, false),
            (1, true),
            (1, false),
            (3, true),
            (3, false),
            (16, true),
            (16, false),
        ] {
            lua.input_event(ScriptInputEvent::Mouse(MouseButtonEvent {
                button,
                pressed,
            }))
            .unwrap();
        }
        let expected = [
            (3, true),
            (3, false),
            (1, true),
            (1, false),
            (2, true),
            (2, false),
            (16, true),
            (16, false),
        ]
        .into_iter()
        .map(|(number, pressed)| {
            ScriptOutput::Log(format!(
                "MOUSE_BUTTON_{} {number} mouse",
                if pressed { "PRESSED" } else { "RELEASED" }
            ))
        })
        .collect::<Vec<_>>();
        assert_eq!(*outputs.borrow(), expected);
        assert!(
            lua.input_event(ScriptInputEvent::Mouse(MouseButtonEvent {
                button: 0,
                pressed: true
            }))
            .is_err()
        );
    }

    #[test]
    fn mouse_state_query_uses_lua_numbering_and_rejects_invalid_buttons() {
        let buttons = Arc::new(AtomicU16::new(0b11));
        let lua = Interpreter::new(
            Arc::new(AtomicBool::new(false)),
            buttons.clone(),
            |_| Ok(()),
        )
        .unwrap();
        lua.load(
            r#"
            function OnEvent(event)
                if event == 'PROFILE_ACTIVATED' then
                    assert(IsMouseButtonPressed(1))
                    assert(IsMouseButtonPressed(3))
                    assert(not IsMouseButtonPressed(2))
                else
                    assert(not IsMouseButtonPressed(1))
                    assert(IsMouseButtonPressed(2))
                    assert(not IsMouseButtonPressed(3))
                end
            end
        "#,
        )
        .unwrap();
        lua.event("PROFILE_ACTIVATED", false).unwrap();
        buttons.store(0b100, Ordering::Relaxed);
        lua.event("PROFILE_DEACTIVATED", true).unwrap();
        lua.load("function OnEvent() IsMouseButtonPressed(6) end")
            .unwrap();
        assert!(lua.event("PROFILE_ACTIVATED", false).is_err());
    }

    #[test]
    fn profile_script_limits_and_environment() {
        let flag = Arc::new(AtomicBool::new(false));
        let lua = Interpreter::new(flag.clone(), Arc::new(AtomicU16::new(0)), |_| Ok(())).unwrap();
        lua.load(
            r#"
            assert(io == nil and os == nil and package == nil and debug == nil)
            assert(load == nil and loadfile == nil and dofile == nil and require == nil)
            assert(pcall == nil and xpcall == nil and coroutine == nil)
            function OnEvent(event) while true do end end
        "#,
        )
        .unwrap();
        flag.store(true, Ordering::Relaxed);
        assert!(lua.event("PROFILE_ACTIVATED", false).is_err());
        assert!(lua.event("PROFILE_DEACTIVATED", true).is_err());
        let lua = Interpreter::new(
            Arc::new(AtomicBool::new(false)),
            Arc::new(AtomicU16::new(0)),
            |_| Ok(()),
        )
        .unwrap();
        assert!(
            lua.load("local huge = string.rep('x', 100 * 1024 * 1024)")
                .is_err()
        );
        assert!(lua.load("local x = 1").is_err());
        lua.load("function OnEvent() PlayMacro('No') end").unwrap();
        assert!(lua.event("PROFILE_DEACTIVATED", true).is_err());
        lua.load("function OnEvent() for i=1,129 do OutputLogMessage('x') end end")
            .unwrap();
        assert!(lua.event("PROFILE_ACTIVATED", false).is_err());
    }
}

/// The daemon owns the helper and drains its small, bounded message queue.
/// Closing the input requests deactivation. A hard timeout also covers a
/// script stuck inside a Lua library call rather than its instruction hook.
pub(crate) struct Process {
    child: crate::camera::control_helper::ControlChild,
    events: Option<std::sync::mpsc::SyncSender<HelperInput>>,
    event_queue: VecDeque<ScriptInputEvent>,
    mouse_buttons: u16,
    event_deadline: Option<Instant>,
    stopping: Arc<AtomicBool>,
    input: Option<std::thread::JoinHandle<()>>,
    output: Option<std::thread::JoinHandle<()>>,
    messages: std::sync::mpsc::Receiver<ScriptOutput>,
    failed_transport: Arc<AtomicBool>,
    activation_deadline: Instant,
    activated: bool,
}
impl Process {
    pub(crate) fn start(source: &str) -> Result<Self> {
        if !valid_source(source) {
            return Err(Error::Unavailable("Invalid profile script source".into()));
        }
        let mut command = std::process::Command::new("/proc/self/exe");
        command.arg("profile-script-helper");
        let mut child = crate::camera::control_helper::spawn_command(command)?;
        let (Some(mut input), Some(output)) = (child.stdin.take(), child.stdout.take()) else {
            let _ = child.process.kill();
            let _ = child.process.wait();
            return Err(Error::Protocol(
                "Missing profile script protocol pipe".into(),
            ));
        };
        let source = serde_json::to_string(source)?;
        let (events, incoming) = std::sync::mpsc::sync_channel::<HelperInput>(EVENT_CAPACITY + 1);
        let stopping = Arc::new(AtomicBool::new(false));
        let writer_stopping = stopping.clone();
        let failed_transport = Arc::new(AtomicBool::new(false));
        let failed_send = failed_transport.clone();
        let input = std::thread::spawn(move || {
            if writeln!(input, "{source}")
                .and_then(|_| input.flush())
                .is_err()
            {
                failed_send.store(true, Ordering::Relaxed);
                return;
            }
            // Dropping the sender closes stdin and interrupts any callback.
            while let Ok(event) = incoming.recv() {
                if writer_stopping.load(Ordering::Relaxed) {
                    break;
                }
                if serde_json::to_writer(&mut input, &event).is_err()
                    || input.write_all(b"\n").and_then(|_| input.flush()).is_err()
                {
                    failed_send.store(true, Ordering::Relaxed);
                    break;
                }
            }
        });
        let (tx, messages) = std::sync::mpsc::sync_channel(MESSAGE_CAPACITY);
        let failed_read = failed_transport.clone();
        let output = std::thread::spawn(move || {
            let mut reader = BufReader::new(output);
            let mut line = Vec::new();
            loop {
                line.clear();
                // JSON escaping can expand a log message by six times.
                let size = (&mut reader)
                    .take((MAX_LOG_BYTES * 6 + 512) as u64)
                    .read_until(b'\n', &mut line);
                match size {
                    Ok(0) => break,
                    Ok(_) if line.last() == Some(&b'\n') => {
                        if let Ok(message) = serde_json::from_slice::<ScriptOutput>(&line) {
                            if tx.try_send(message).is_err() {
                                failed_read.store(true, Ordering::Relaxed);
                            }
                        } else {
                            failed_read.store(true, Ordering::Relaxed);
                        }
                    }
                    _ => {
                        failed_read.store(true, Ordering::Relaxed);
                        break;
                    }
                }
            }
        });
        Ok(Self {
            child,
            events: Some(events),
            event_queue: VecDeque::new(),
            mouse_buttons: 0,
            event_deadline: None,
            stopping,
            input: Some(input),
            output: Some(output),
            messages,
            failed_transport,
            activation_deadline: Instant::now() + ACTIVATION_LIMIT * 2 + Duration::from_secs(2),
            activated: false,
        })
    }

    pub(crate) fn poll(&mut self) -> Vec<ScriptOutput> {
        let messages: Vec<_> = self.messages.try_iter().take(MESSAGE_CAPACITY).collect();
        self.activated |= messages
            .iter()
            .any(|message| matches!(message, ScriptOutput::Activated));
        if messages.contains(&ScriptOutput::EventFinished) {
            self.event_deadline = None;
        }
        messages
    }

    fn enqueue(&mut self, events: impl IntoIterator<Item = ScriptInputEvent>) -> Result<()> {
        let previous_mouse_buttons = self.mouse_buttons;
        for event in events {
            if self.event_queue.len() >= EVENT_CAPACITY {
                return Err(Error::Unavailable(
                    "Profile script input event queue is full".into(),
                ));
            }
            if let ScriptInputEvent::Mouse(event) = event {
                let bit = event
                    .button
                    .checked_sub(1)
                    .and_then(|slot| 1u16.checked_shl(u32::from(slot)))
                    .ok_or_else(|| Error::Protocol("Invalid mouse-button state update".into()))?;
                if event.pressed {
                    self.mouse_buttons |= bit;
                } else {
                    self.mouse_buttons &= !bit;
                }
            }
            self.event_queue.push_back(event);
        }
        if self.mouse_buttons != previous_mouse_buttons {
            self.send_input(HelperInput::MouseButtons(self.mouse_buttons))?;
        }
        Ok(())
    }

    fn send_input(&self, input: HelperInput) -> Result<()> {
        self.events
            .as_ref()
            .ok_or_else(|| Error::Unavailable("Profile script stopped".into()))?
            .try_send(input)
            .map_err(|_| Error::Unavailable("Profile script input transport failed".into()))
    }

    fn dispatch_event(&mut self) -> Result<()> {
        if self.activated
            && self.event_deadline.is_none()
            && let Some(event) = self.event_queue.pop_front()
        {
            self.send_input(HelperInput::Event(event))?;
            self.event_deadline = Some(Instant::now() + ACTIVATION_LIMIT + Duration::from_secs(2));
        }
        Ok(())
    }

    pub(crate) fn failed(&mut self) -> Option<String> {
        if self.failed_transport.load(Ordering::Relaxed) {
            return Some("Profile script helper message transport failed".into());
        }
        if !self.activated && Instant::now() >= self.activation_deadline {
            return Some("Profile script helper exceeded its activation deadline".into());
        }
        if self
            .event_deadline
            .is_some_and(|deadline| Instant::now() >= deadline)
        {
            return Some("Profile script exceeded its input callback deadline".into());
        }
        match self.child.process.try_wait() {
            Ok(Some(status)) => Some(format!("Profile script helper exited ({status})")),
            Ok(None) => None,
            Err(error) => Some(format!("Could not inspect profile script helper: {error}")),
        }
    }
    pub(crate) fn finish(&mut self) -> (Vec<ScriptOutput>, bool) {
        self.stopping.store(true, Ordering::Relaxed);
        self.event_queue.clear();
        let mut messages = self.poll();
        let mut timed_out = false;
        if self.events.take().is_some() {
            let until = Instant::now() + DEACTIVATION_LIMIT + Duration::from_millis(300);
            loop {
                messages.extend(self.poll());
                if matches!(self.child.process.try_wait(), Ok(Some(_))) {
                    break;
                }
                if Instant::now() >= until {
                    timed_out = true;
                    let _ = self.child.process.kill();
                    break;
                }
                std::thread::sleep(Duration::from_millis(5));
            }
            let _ = self.child.process.wait();
            if let Some(input) = self.input.take() {
                let _ = input.join();
            }
            if let Some(output) = self.output.take() {
                let _ = output.join();
            }
        }
        messages.extend(self.poll());
        (messages, timed_out)
    }
}
impl Drop for Process {
    fn drop(&mut self) {
        self.finish();
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ScriptPhase {
    Starting,
    Active,
    Stopped,
    Failed,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct ScriptStatus {
    pub profile_id: uuid::Uuid,
    pub phase: ScriptPhase,
    pub log: String,
    pub error: Option<String>,
    #[serde(default)]
    pub gaming_keys_active: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gaming_keys_error: Option<String>,
    #[serde(default)]
    pub mouse_buttons_active: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mouse_buttons_error: Option<String>,
}

#[derive(Default)]
pub(crate) struct Controller {
    desired: Option<(uuid::Uuid, crate::model::ProfileScript)>,
    process: Option<Process>,
    ready_at: Option<Instant>,
    pub(crate) status: Option<ScriptStatus>,
}

impl Controller {
    pub(crate) fn matches(
        &self,
        desired: Option<(uuid::Uuid, &crate::model::ProfileScript)>,
    ) -> bool {
        self.desired.as_ref().map(|(id, script)| (*id, script)) == desired
    }
    pub(crate) fn active(&self) -> bool {
        self.process.is_some() || self.ready_at.is_some()
    }
    pub(crate) fn starting_due(&self) -> bool {
        self.ready_at.is_some_and(|ready| Instant::now() >= ready)
    }
    pub(crate) fn replace(&mut self, desired: Option<(uuid::Uuid, &crate::model::ProfileScript)>) {
        self.stop();
        self.desired = desired.map(|(id, script)| (id, script.clone()));
        if let Some((id, _)) = desired {
            self.status = Some(ScriptStatus {
                profile_id: id,
                phase: ScriptPhase::Starting,
                log: String::new(),
                error: None,
                gaming_keys_active: false,
                gaming_keys_error: None,
                mouse_buttons_active: false,
                mouse_buttons_error: None,
            });
            self.ready_at = Some(Instant::now() + Duration::from_millis(350));
        }
    }
    fn record(&mut self, message: ScriptOutput) -> Option<ScriptOutput> {
        let status = self.status.as_mut()?;
        match message {
            ScriptOutput::Log(text) => {
                status.log.push_str(&text);
                const LOG_LIMIT: usize = 32 * 1024;
                if status.log.len() > LOG_LIMIT {
                    let trim = status.log.ceil_char_boundary(status.log.len() - LOG_LIMIT);
                    status.log.drain(..trim);
                }
            }
            ScriptOutput::ClearLog => status.log.clear(),
            ScriptOutput::Activated => status.phase = ScriptPhase::Active,
            ScriptOutput::EventFinished => {}
            ScriptOutput::Deactivated => status.phase = ScriptPhase::Stopped,
            ScriptOutput::Failed(message) => {
                status.phase = ScriptPhase::Failed;
                status.error = Some(message);
            }
            command @ (ScriptOutput::PlayMacro(_)
            | ScriptOutput::AbortMacro
            | ScriptOutput::SetKeyboardBank(_)) => {
                return Some(command);
            }
        }
        None
    }
    pub(crate) fn fail(&mut self, message: String) {
        if let Some(status) = self.status.as_mut() {
            status.phase = ScriptPhase::Failed;
            status.error = Some(message);
        }
    }
    pub(crate) fn command_error(&mut self, message: String) {
        if let Some(status) = self.status.as_mut() {
            status.error = Some(message);
        }
    }
    pub(crate) fn input_device(&self, kind: ScriptInputKind) -> Option<&str> {
        if !self
            .status
            .as_ref()
            .is_some_and(|status| status.phase == ScriptPhase::Active)
        {
            return None;
        }
        self.configured_input_device(kind)
    }

    pub(crate) fn configured_input_device(&self, kind: ScriptInputKind) -> Option<&str> {
        let script = &self.desired.as_ref()?.1;
        match kind {
            ScriptInputKind::Keyboard => script.gaming_keyboard.as_deref(),
            ScriptInputKind::Mouse => script.gaming_mouse.as_deref(),
        }
    }

    pub(crate) fn input_status(
        &mut self,
        kind: ScriptInputKind,
        active: bool,
        error: Option<String>,
    ) {
        if let Some(status) = self.status.as_mut() {
            match kind {
                ScriptInputKind::Keyboard => {
                    status.gaming_keys_active = active;
                    status.gaming_keys_error = error;
                }
                ScriptInputKind::Mouse => {
                    status.mouse_buttons_active = active;
                    status.mouse_buttons_error = error;
                }
            }
        }
    }

    pub(crate) fn input_active(&self, kind: ScriptInputKind) -> bool {
        self.status.as_ref().is_some_and(|status| match kind {
            ScriptInputKind::Keyboard => status.gaming_keys_active,
            ScriptInputKind::Mouse => status.mouse_buttons_active,
        })
    }

    pub(crate) fn restart(&mut self) {
        let desired = self.desired.clone();
        self.replace(desired.as_ref().map(|(id, script)| (*id, script)));
    }

    pub(crate) fn pending_events(&self) -> bool {
        self.process
            .as_ref()
            .is_some_and(|process| !process.event_queue.is_empty())
    }

    pub(crate) fn enqueue_input_events(
        &mut self,
        events: impl IntoIterator<Item = ScriptInputEvent>,
    ) {
        if let Some(process) = self.process.as_mut()
            && let Err(error) = process.enqueue(events)
        {
            self.stop();
            self.fail(error.to_string());
        }
    }

    pub(crate) fn dispatch_event(&mut self) {
        if let Some(process) = self.process.as_mut()
            && let Err(error) = process.dispatch_event()
        {
            self.stop();
            self.fail(error.to_string());
        }
    }

    pub(crate) fn poll(&mut self) -> Vec<ScriptOutput> {
        if self.ready_at.is_some_and(|ready| Instant::now() >= ready) {
            self.ready_at = None;
            if let Some((_, script)) = &self.desired {
                match Process::start(&script.source) {
                    Ok(process) => self.process = Some(process),
                    Err(error) => self.fail(error.to_string()),
                }
            }
        }
        let Some(process) = self.process.as_mut() else {
            return Vec::new();
        };
        let messages = process.poll();
        let failed = process.failed();
        let commands = messages
            .into_iter()
            .filter_map(|message| self.record(message))
            .collect();
        if let Some(error) = failed {
            self.stop();
            if self
                .status
                .as_ref()
                .is_some_and(|status| status.phase != ScriptPhase::Failed)
            {
                self.fail(error);
            }
            return Vec::new();
        }
        if self
            .status
            .as_ref()
            .is_some_and(|status| status.phase == ScriptPhase::Failed)
        {
            self.stop();
            return Vec::new();
        }
        commands
    }
    pub(crate) fn stop(&mut self) {
        let pending = self.ready_at.take().is_some();
        if let Some(mut process) = self.process.take() {
            let (messages, timed_out) = process.finish();
            for message in messages {
                self.record(message);
            }
            if timed_out {
                self.fail(
                    "Profile script helper exceeded its deactivation deadline and was stopped"
                        .into(),
                );
            }
            if let Some(status) = self.status.as_mut()
                && status.phase != ScriptPhase::Failed
            {
                status.phase = ScriptPhase::Stopped;
            }
        } else if pending && let Some(status) = self.status.as_mut() {
            status.phase = ScriptPhase::Stopped;
        }
    }
}
