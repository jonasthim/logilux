use logilux::{
    camera::{
        CameraControl,
        control::{Adjustment, ControlIo, adjust},
    },
    error::{Error, Result},
};
use std::collections::BTreeMap;

fn brightness() -> CameraControl {
    CameraControl {
        id: 123,
        name: "Brightness".into(),
        kind: 1,
        minimum: 0,
        maximum: 100,
        step: 5,
        default: 10,
        current: Some(10),
        flags: 0,
        menu: BTreeMap::new(),
    }
}
struct Driver {
    controls: Vec<CameraControl>,
    refreshed: Option<Vec<CameraControl>>,
    value: i32,
    events: Vec<String>,
    fail_query: usize,
    queries: usize,
    fail_set: bool,
    fail_readback: bool,
}
impl Driver {
    fn new() -> Self {
        Self {
            controls: vec![brightness()],
            refreshed: None,
            value: 30,
            events: vec![],
            fail_query: 0,
            queries: 0,
            fail_set: false,
            fail_readback: false,
        }
    }
}
impl ControlIo for Driver {
    fn controls(&mut self) -> Result<Vec<CameraControl>> {
        self.events.push("query".into());
        self.queries += 1;
        if self.queries == self.fail_query {
            return Err(Error::Unavailable("query failed".into()));
        }
        if self.queries > 1 {
            if let Some(controls) = &self.refreshed {
                return Ok(controls.clone());
            }
            let mut controls = self.controls.clone();
            for c in &mut controls {
                c.current = Some(self.value);
            }
            return Ok(controls);
        }
        Ok(self.controls.clone())
    }
    fn set(&mut self, id: u32, value: i32) -> Result<()> {
        self.events.push(format!("set:{id}:{value}"));
        if self.fail_set {
            return Err(Error::Unavailable("set failed".into()));
        }
        Ok(())
    }
    fn current(&mut self, id: u32) -> Result<i32> {
        self.events.push(format!("read:{id}"));
        if self.fail_readback {
            return Err(Error::Unavailable("read failed".into()));
        }
        Ok(self.value)
    }
}

#[test]
fn one_io_owns_query_set_readback() {
    let mut driver = Driver::new();
    let Adjustment::Verified { controls, .. } = adjust(&mut driver, 123, 30) else {
        panic!("valid adjustment was not verified")
    };
    assert_eq!(controls[0].current, Some(30));
    assert_eq!(driver.events, ["query", "set:123:30", "read:123", "query"]);
}

#[test]
fn adjustment_validates_before_write() {
    let mut driver = Driver::new();
    assert!(matches!(
        adjust(&mut driver, 999, 30),
        Adjustment::Rejected { .. }
    ));
    assert_eq!(driver.events, ["query"]);
}

#[test]
fn flags_and_range_are_revalidated() {
    for (flags, value) in [
        (1, 30),
        (2, 30),
        (4, 30),
        (16, 30),
        (0, -5),
        (0, 105),
        (0, 31),
    ] {
        let mut driver = Driver::new();
        driver.controls[0].flags = flags;
        assert!(
            matches!(adjust(&mut driver, 123, value), Adjustment::Rejected { .. }),
            "flags {flags}, value {value}"
        );
        assert_eq!(driver.events, ["query"]);
    }
}

#[test]
fn initial_query_failure_does_not_attempt_write() {
    let mut driver = Driver::new();
    driver.fail_query = 1;
    assert!(matches!(
        adjust(&mut driver, 123, 30),
        Adjustment::Rejected { .. }
    ));
    assert_eq!(driver.events, ["query"]);
}

#[test]
fn write_failure_is_uncertain() {
    let mut driver = Driver::new();
    driver.fail_set = true;
    assert!(matches!(
        adjust(&mut driver, 123, 30),
        Adjustment::Uncertain { .. }
    ));
    assert_eq!(driver.events, ["query", "set:123:30"]);
}

#[test]
fn readback_failure_is_uncertain() {
    let mut driver = Driver::new();
    driver.fail_readback = true;
    assert!(matches!(
        adjust(&mut driver, 123, 30),
        Adjustment::Uncertain { .. }
    ));
    assert_eq!(driver.events, ["query", "set:123:30", "read:123"]);
}

#[test]
fn mismatched_readback_is_uncertain() {
    let mut driver = Driver::new();
    driver.value = 25;
    assert!(matches!(
        adjust(&mut driver, 123, 30),
        Adjustment::Uncertain { .. }
    ));
    assert_eq!(driver.events, ["query", "set:123:30", "read:123"]);
}

#[test]
fn metadata_refresh_failure_is_uncertain() {
    let mut driver = Driver::new();
    driver.fail_query = 2;
    assert!(matches!(
        adjust(&mut driver, 123, 30),
        Adjustment::Uncertain { .. }
    ));
    assert_eq!(driver.events, ["query", "set:123:30", "read:123", "query"]);
}

#[test]
fn metadata_that_loses_the_control_cannot_verify_it() {
    let mut driver = Driver::new();
    driver.refreshed = Some(vec![]);
    assert!(matches!(
        adjust(&mut driver, 123, 30),
        Adjustment::Uncertain { .. }
    ));
}

#[test]
fn later_metadata_cannot_contradict_verified_readback() {
    let mut driver = Driver::new();
    driver.refreshed = Some(vec![brightness()]);
    assert!(matches!(
        adjust(&mut driver, 123, 30),
        Adjustment::Uncertain { .. }
    ));
}

#[test]
fn successful_adjustment_refreshes_automatic_flags() {
    let mut driver = Driver::new();
    let mut updated = brightness();
    updated.current = Some(30);
    updated.flags = 16;
    driver.refreshed = Some(vec![updated]);
    let Adjustment::Verified { controls, .. } = adjust(&mut driver, 123, 30) else {
        panic!("readback should be verified")
    };
    assert_eq!(controls[0].current, Some(30));
    assert!(!controls[0].writable());
}

#[test]
fn preview_baseline_mismatch_does_not_write() {
    let mut driver = Driver::new();
    driver.controls[0].current = Some(20);
    assert!(matches!(
        logilux::camera::control::adjust_if_current(&mut driver, 123, 30, 10),
        Adjustment::Rejected { .. }
    ));
    assert_eq!(driver.events, ["query"]);
}

#[test]
fn unknown_preview_baseline_does_not_write() {
    let mut driver = Driver::new();
    driver.controls[0].current = None;
    assert!(matches!(
        logilux::camera::control::adjust_if_current(&mut driver, 123, 30, 10),
        Adjustment::Rejected { .. }
    ));
    assert_eq!(driver.events, ["query"]);
}

#[test]
fn already_restored_value_does_not_write_even_if_control_is_inactive() {
    let mut driver = Driver::new();
    driver.controls[0].flags = 16;
    driver.value = 10;
    let outcome = logilux::camera::control::adjust_if_current(&mut driver, 123, 10, 30);
    assert!(matches!(outcome, Adjustment::Verified { previous: 10, .. }));
    assert_eq!(driver.events, ["query"]);
}

#[test]
fn successful_preview_returns_actual_previous_value() {
    let mut driver = Driver::new();
    driver.controls[0].current = Some(20);
    let outcome = logilux::camera::control::adjust_if_current(&mut driver, 123, 30, 20);
    assert!(matches!(outcome, Adjustment::Verified { previous: 20, .. }));
    assert_eq!(driver.events, ["query", "set:123:30", "read:123", "query"]);
}
