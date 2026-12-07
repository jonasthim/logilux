use ghub_linux::{
    error::{Error, Result},
    macros::*,
    model::*,
};
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};
#[derive(Default)]
struct Sink {
    events: Vec<(u16, bool)>,
    fail: Option<u16>,
    cancel: Option<Arc<AtomicBool>>,
}
impl EventSink for Sink {
    fn key(&mut self, code: u16, pressed: bool) -> Result<()> {
        if pressed && self.fail == Some(code) {
            self.fail = None;
            return Err(Error::Unavailable("input failure".into()));
        }
        self.events.push((code, pressed));
        if pressed && let Some(c) = &self.cancel {
            c.store(true, Ordering::Relaxed);
        }
        Ok(())
    }
}
#[test]
fn macro_orders_events_and_releases_open_keys() {
    let mut m = MacroDefinition::new("Chord");
    m.steps = vec![MacroStep::KeyDown(29), MacroStep::KeyDown(30)];
    let mut s = Sink::default();
    let r = execute(&m, &mut s, &AtomicBool::new(false)).unwrap();
    assert_eq!(
        s.events,
        vec![(29, true), (30, true), (30, false), (29, false)]
    );
    assert_eq!(r.iterations, 1);
}
#[test]
fn cancellation_releases_every_pressed_key() {
    let mut m = MacroDefinition::new("Cancel");
    m.steps = vec![
        MacroStep::KeyDown(29),
        MacroStep::Delay(60000),
        MacroStep::KeyUp(29),
    ];
    let cancel = Arc::new(AtomicBool::new(false));
    let mut s = Sink {
        cancel: Some(cancel.clone()),
        ..Default::default()
    };
    let r = execute(&m, &mut s, &cancel).unwrap();
    assert!(r.cancelled);
    assert_eq!(s.events, vec![(29, true), (29, false)]);
}
#[test]
fn input_failure_still_attempts_release() {
    let mut m = MacroDefinition::new("Fail");
    m.steps = vec![MacroStep::KeyDown(29), MacroStep::KeyDown(30)];
    let mut s = Sink {
        fail: Some(30),
        ..Default::default()
    };
    assert!(execute(&m, &mut s, &AtomicBool::new(false)).is_err());
    assert!(s.events.contains(&(29, false)));
    assert!(s.events.contains(&(30, false)));
}
#[test]
fn repeat_count_runs_complete_cycles() {
    let mut m = MacroDefinition::new("Repeat");
    m.mode = RepeatMode::Count(3);
    m.steps = vec![MacroStep::KeyDown(57), MacroStep::KeyUp(57)];
    let mut s = Sink::default();
    let r = execute(&m, &mut s, &AtomicBool::new(false)).unwrap();
    assert_eq!(r.iterations, 3);
    assert_eq!(s.events.len(), 6);
}
#[test]
fn invalid_macro_has_no_input_side_effects() {
    let mut m = MacroDefinition::new("Invalid");
    m.steps = vec![MacroStep::KeyUp(1)];
    let mut s = Sink::default();
    assert!(execute(&m, &mut s, &AtomicBool::new(false)).is_err());
    assert!(s.events.is_empty());
}
