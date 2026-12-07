use ghub_linux::camera::CameraControl;
fn control() -> CameraControl {
    CameraControl {
        id: 0x00980900,
        name: "Brightness".into(),
        kind: 1,
        minimum: 0,
        maximum: 255,
        step: 1,
        default: 128,
        current: Some(128),
        flags: 0x1000,
        menu: Default::default(),
    }
}
#[test]
fn live_range_overrides_vendor_definition() {
    let mut c = control();
    c.name = "Pan".into();
    c.minimum = -36000;
    c.maximum = 36000;
    c.step = 3600;
    assert!(c.validate_value(72000).is_err());
    assert!(c.validate_value(3600).is_ok());
    assert!(c.validate_value(1).is_err());
}
#[test]
fn menu_holes_are_not_valid_options() {
    let mut c = control();
    c.kind = 3;
    c.minimum = 0;
    c.maximum = 3;
    c.menu = [(1, "Manual".into()), (3, "Aperture priority".into())].into();
    assert!(c.validate_value(0).is_err());
    assert!(c.validate_value(2).is_err());
    assert!(c.validate_value(1).is_ok());
    assert!(c.validate_value(3).is_ok());
}
#[test]
fn inactive_readonly_disabled_and_grabbed_controls_are_not_writable() {
    for flag in [1, 2, 4, 0x10] {
        let mut c = control();
        c.flags = flag;
        assert!(!c.writable());
        assert!(c.validate_value(128).is_err());
    }
}
#[test]
fn minmax_metadata_flag_does_not_disable_writes() {
    let c = control();
    assert!(c.writable());
    assert!(c.validate_value(128).is_ok());
}
#[test]
fn boolean_controls_only_accept_zero_or_one() {
    let mut c = control();
    c.kind = 2;
    c.minimum = 0;
    c.maximum = 1;
    assert!(c.validate_value(2).is_err());
    assert!(c.validate_value(0).is_ok());
    assert!(c.validate_value(1).is_ok());
}
