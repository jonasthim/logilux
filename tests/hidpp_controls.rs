use logilux::{
    devices::{
        hidpp::{Hidpp, ReportSupport},
        hidpp_controls::parse_dpi_list,
        transport::Transport,
    },
    error::{Error, Result},
    model::{Lighting, LightingEffect},
};
use std::{collections::VecDeque, time::Duration};
// Real adapters run against literal wire transactions; only the hardware IO is substituted.
struct Wire {
    steps: VecDeque<(u8, u8, Vec<u8>, Vec<u8>)>,
    reply: Option<Vec<u8>>,
    timeout_at: Option<(u8, u8)>,
}
impl Transport for Wire {
    fn send(&mut self, data: &[u8]) -> Result<()> {
        if data[2] == 0 && data[3] == 28 {
            self.reply = Some(vec![16, 255, 0, 28, 2, 0, data[6]]);
            return Ok(());
        }
        let (feature, function, args, response) =
            self.steps.pop_front().expect("unexpected command");
        assert_eq!(&data[1..4], &[255, feature, (function << 4) | 12]);
        assert_eq!(&data[4..4 + args.len()], args);
        assert!(data[4 + args.len()..].iter().all(|n| *n == 0));
        if self.timeout_at == Some((feature, function)) {
            self.timeout_at = None;
            return Ok(());
        }
        let mut reply = vec![0; 20];
        reply[..4].copy_from_slice(&[17, 255, feature, (function << 4) | 12]);
        reply[4..4 + response.len()].copy_from_slice(&response);
        self.reply = Some(reply);
        Ok(())
    }
    fn receive(&mut self, _: Duration) -> Result<Vec<u8>> {
        self.reply.take().ok_or(Error::Timeout)
    }
}
type Step = (u8, u8, Vec<u8>, Vec<u8>);
fn device(steps: Vec<Step>) -> Hidpp<Wire> {
    device_with_timeout(steps, None)
}
fn device_with_timeout(steps: Vec<Step>, timeout_at: Option<(u8, u8)>) -> Hidpp<Wire> {
    Hidpp::connect(
        Wire {
            steps: steps.into(),
            reply: None,
            timeout_at,
        },
        255,
        ReportSupport {
            short: true,
            long: true,
            very_long: false,
        },
    )
    .unwrap()
}
fn dpi_steps(readback: u16) -> Vec<Step> {
    vec![
        (0, 0, vec![0x22, 2], vec![0, 0, 0]),
        (0, 0, vec![0x22, 1], vec![9, 0, 1]),
        (9, 0, vec![], vec![1]),
        (9, 1, vec![0], vec![0, 0, 100, 0xe0, 50, 0x0c, 0x80, 0, 0]),
        (9, 2, vec![0], vec![0, 0, 0, 3, 32]),
        (9, 3, vec![0, 6, 64], vec![0, 6, 64]),
        (
            9,
            2,
            vec![0],
            vec![0, (readback >> 8) as u8, readback as u8, 3, 32],
        ),
    ]
}
#[test]
fn button_inventory_keeps_control_identity_distinct_from_tasks_and_virtual_targets() {
    let mut device = device(vec![
        (0, 0, vec![0x1b, 4], vec![9, 0, 2]),
        (9, 0, vec![], vec![3]),
        (9, 1, vec![0], vec![0, 0x50, 0, 0x38, 0x01, 1, 1, 0, 0]),
        (9, 1, vec![1], vec![0, 0xc3, 0, 0x48, 0x31, 0, 2, 3, 1]),
        (9, 1, vec![2], vec![0, 0xc4, 0, 0x4a, 0x80, 0, 2, 0, 0]),
        (9, 0, vec![], vec![3]),
    ]);
    let inventory = device.assignment_controls().unwrap().unwrap();
    assert_eq!(inventory.feature_version, 2);
    let [left, side, virtual_target] = inventory.controls.as_slice() else {
        panic!("expected all three advertised controls");
    };
    assert_eq!((left.id, left.default_task), (0x50, 0x38));
    assert!(!left.can_reprogram());
    assert_eq!(side.id, 0xc3);
    assert_eq!(side.flags, 0x131);
    assert_eq!(side.group, Some(2));
    assert_eq!(side.remap_group_mask, Some(3));
    assert!(side.can_reprogram() && side.can_divert());
    assert!(virtual_target.is_virtual() && !virtual_target.can_reprogram());
}

#[test]
fn button_inventory_rejects_duplicate_rows_and_counts_changed_mid_read() {
    let row = vec![0, 0x51, 0, 0x39, 0x11, 0, 1, 1, 0];
    let common = vec![
        (0, 0, vec![0x1b, 4], vec![9, 0, 2]),
        (9, 0, vec![], vec![2]),
        (9, 1, vec![0], row.clone()),
    ];
    let mut duplicate = common.clone();
    duplicate.push((9, 1, vec![1], row));
    assert!(
        device(duplicate)
            .assignment_controls()
            .unwrap_err()
            .to_string()
            .contains("duplicate")
    );

    let mut changed = common;
    changed.extend([
        (9, 1, vec![1], vec![0, 0x52, 0, 0x3a, 0x01, 2, 1, 0, 0]),
        (9, 0, vec![], vec![1]),
    ]);
    assert!(
        device(changed)
            .assignment_controls()
            .unwrap_err()
            .to_string()
            .contains("changed")
    );
}

#[test]
fn button_inventory_distinguishes_unsupported_and_older_features() {
    assert!(
        device(vec![(0, 0, vec![0x1b, 4], vec![0, 0, 0])])
            .assignment_controls()
            .unwrap()
            .is_none()
    );
    let old = device(vec![
        (0, 0, vec![0x1b, 4], vec![9, 0, 0]),
        (9, 0, vec![], vec![1]),
        (9, 1, vec![0], vec![0, 0x52, 0, 0x39, 0x91, 2]),
        (9, 0, vec![], vec![1]),
    ])
    .assignment_controls()
    .unwrap()
    .unwrap();
    let control = &old.controls[0];
    assert_eq!(control.position, 2);
    assert_eq!(control.group, None);
    assert_eq!(control.remap_group_mask, None);
    assert!(control.can_reprogram() && !control.is_virtual());
}

#[test]
fn current_button_reporting_reads_only_the_requested_control() {
    let active = device(vec![
        (0, 0, vec![0x1b, 4], vec![9, 0, 2]),
        (9, 2, vec![0, 0xc3], vec![0, 0xc3, 0x11, 0, 0x50, 0x01]),
    ])
    .assignment_reporting(0xc3)
    .unwrap();
    assert_eq!(active.control_id, 0xc3);
    assert_eq!(active.mapped_to, Some(0x50));
    assert_eq!(active.flags, 0x111);
    assert!(active.temporarily_diverted() && active.raw_movement_diverted());
    assert!(!active.persistently_diverted());

    let default = device(vec![
        (0, 0, vec![0x1b, 4], vec![9, 0, 1]),
        (9, 2, vec![0, 0xc3], vec![0, 0xc3, 4, 0, 0]),
    ])
    .assignment_reporting(0xc3)
    .unwrap();
    assert_eq!(default.mapped_to, None);
    assert!(default.persistently_diverted());
    assert!(!default.temporarily_diverted());
}

#[test]
fn current_button_reporting_rejects_another_controls_reply() {
    let error = device(vec![
        (0, 0, vec![0x1b, 4], vec![9, 0, 2]),
        (9, 2, vec![0, 0xc3], vec![0, 0xc4, 0, 0, 0x50, 0]),
    ])
    .assignment_reporting(0xc3)
    .unwrap_err();
    assert!(error.to_string().contains("different control ID"));
    assert!(device(vec![]).assignment_reporting(0).is_err());
}

#[test]
fn dpi_ranges_expand_steps_but_preserve_discrete_holes() {
    assert_eq!(
        parse_dpi_list(&[0, 100, 0xe0, 50, 1, 44, 0, 0]).unwrap(),
        vec![100, 150, 200, 250, 300]
    );
    assert_eq!(
        parse_dpi_list(&[1, 144, 3, 32, 12, 128, 0, 0]).unwrap(),
        vec![400, 800, 3200]
    );
    for bad in [
        &[0xe0, 0, 1, 44, 0, 0][..],
        &[0, 100, 0xe0, 0, 1, 44, 0, 0],
        &[0, 100, 0xe0, 50, 0, 50, 0, 0],
    ] {
        assert!(parse_dpi_list(bad).is_err());
    }
}

#[test]
fn incomplete_dpi_page_is_not_treated_as_a_complete_device_range() {
    assert!(parse_dpi_list(&[0, 100, 0xe0, 50, 12, 128]).is_err());
}

#[test]
fn device_kind_comes_from_protocol_type_not_a_product_name_guess() {
    let mut d = device(vec![
        (0, 0, vec![0, 5], vec![2, 0, 0]),
        (2, 2, vec![], vec![0]),
    ]);
    assert_eq!(d.device_kind().unwrap().as_deref(), Some("KEYBOARD"));
}
#[test]
fn selected_dpi_is_written_to_sensor_zero_and_read_back() {
    let mut d = device(dpi_steps(1600));
    assert_eq!(d.set_dpi(1600).unwrap(), 1600);
    let mut d = device(dpi_steps(800));
    assert!(
        d.set_dpi(1600)
            .unwrap_err()
            .to_string()
            .contains("readback")
    );
}
#[test]
fn dpi_outside_advertised_values_never_reaches_a_setter() {
    let mut steps = dpi_steps(0);
    steps.truncate(5);
    let mut d = device(steps);
    assert!(d.set_dpi(1625).is_err());
}
#[test]
fn extended_rate_flags_allow_8khz_and_verify_selector_readback() {
    let mut d = device(vec![
        (0, 0, vec![0x80, 0x61], vec![7, 0, 1]),
        (7, 1, vec![], vec![0, 0x79]),
        (7, 2, vec![], vec![3]),
        (7, 3, vec![6], vec![6]),
        (7, 2, vec![], vec![6]),
    ]);
    assert_eq!(d.set_report_rate(8000).unwrap(), 8000);
}
#[test]
fn legacy_rate_rejects_high_rate_before_write() {
    let mut d = device(vec![
        (0, 0, vec![0x80, 0x61], vec![0, 0, 0]),
        (0, 0, vec![0x80, 0x60], vec![5, 0, 0]),
        (5, 0, vec![], vec![0x8b]),
        (5, 1, vec![], vec![1]),
    ]);
    assert!(d.set_report_rate(2000).is_err());
}
fn lighting_steps() -> Vec<Step> {
    vec![
        (0, 0, vec![0x80, 0x71], vec![0, 0, 0]),
        (0, 0, vec![0x80, 0x70], vec![6, 0, 4]),
        (6, 0, vec![], vec![1, 0, 0, 0, 1]),
        (6, 1, vec![0], vec![0, 0, 2, 2, 0]),
        (6, 2, vec![0, 0], vec![0, 0, 0, 0, 0, 0, 0, 0]),
        (6, 2, vec![0, 1], vec![0, 1, 0, 1, 0, 0, 0, 0]),
    ]
}
#[test]
fn lighting_uses_discovered_effect_index_and_ram_only_then_reads_back() {
    let mut steps = lighting_steps();
    steps.extend([
        (6, 3, vec![0, 1, 20, 40, 60, 0, 0, 0, 0, 0, 0, 0, 0], vec![]),
        (6, 14, vec![0], vec![0, 1, 20, 40, 60, 0, 0, 0, 0, 0, 0, 0]),
    ]);
    let mut d = device(steps);
    assert!(
        d.set_lighting(&Lighting {
            effect: LightingEffect::Static,
            color: [40, 80, 120],
            brightness: 50,
            period_ms: 3000
        })
        .unwrap()
    );
}
#[test]
fn wave_uses_the_advertised_rgb_slot_and_keeps_destination_in_ram() {
    let mut device = device(vec![
        (0, 0, vec![0x80, 0x71], vec![6, 0, 4]),
        (6, 0, vec![255, 255, 0], vec![255, 255, 2, 0, 0, 0, 0]),
        (6, 0, vec![0, 255, 0], vec![0, 255, 0, 2, 2, 0]),
        (6, 0, vec![0, 0, 0], vec![0, 0, 0, 0, 0, 0, 0, 0]),
        (6, 0, vec![0, 1, 0], vec![0, 1, 0, 0x16, 0, 0, 0, 0]),
        (6, 0, vec![1, 255, 0], vec![1, 255, 0, 4, 1, 0]),
        (6, 0, vec![1, 0, 0], vec![1, 0, 0, 0x16, 0, 0, 0, 0]),
        (
            6,
            1,
            vec![0, 1, 0, 255, 0, 0, 0, 0, 0x13, 0x88, 42, 0, 1],
            vec![],
        ),
        (
            6,
            1,
            vec![1, 0, 0, 255, 0, 0, 0, 0, 0x13, 0x88, 42, 0, 1],
            vec![],
        ),
    ]);
    assert!(
        !device
            .set_lighting(&Lighting {
                effect: LightingEffect::Wave,
                color: [15, 30, 45],
                brightness: 42,
                period_ms: 5000,
            })
            .unwrap()
    );
}

#[test]
fn wave_on_readable_color_leds_checks_the_exact_readback() {
    let mut steps = lighting_steps();
    steps[5].3[3] = 0x16;
    steps.extend([
        (
            6,
            3,
            vec![0, 1, 0, 255, 0, 0, 0, 0, 0x01, 0xf4, 80, 0, 0],
            vec![],
        ),
        (
            6,
            14,
            vec![0],
            vec![0, 1, 0, 255, 0, 0, 0, 0, 0x01, 0xf4, 80, 0],
        ),
    ]);
    assert!(
        device(steps)
            .set_lighting(&Lighting {
                effect: LightingEffect::Wave,
                brightness: 80,
                period_ms: 500,
                ..Lighting::default()
            })
            .unwrap()
    );
}

#[test]
fn wave_checks_each_zone_before_writing_and_does_not_use_base_wave() {
    let mut steps = lighting_steps();
    steps[2].3[0] = 2;
    steps[5].3[3] = 0x16;
    steps.extend([
        (6, 1, vec![1], vec![1, 0, 4, 1, 0]),
        (6, 2, vec![1, 0], vec![1, 0, 0, 4, 0, 0, 0, 0]),
    ]);
    let error = device(steps)
        .set_lighting(&Lighting {
            effect: LightingEffect::Wave,
            ..Lighting::default()
        })
        .unwrap_err();
    assert!(
        error
            .to_string()
            .contains("not available on every lighting zone")
    );
}

#[test]
fn unavailable_lighting_effect_does_not_send_any_setter() {
    let mut d = device(lighting_steps());
    assert!(
        d.set_lighting(&Lighting {
            effect: LightingEffect::Audio,
            ..Lighting::default()
        })
        .is_err()
    );
}
#[test]
fn unified_battery_reads_percentage_and_charging_without_a_setter() {
    let mut d = device(vec![
        (0, 0, vec![0x10, 4], vec![4, 0, 0]),
        (4, 1, vec![], vec![74, 4, 1, 0]),
    ]);
    let b = d.battery().unwrap().unwrap();
    assert_eq!(b.percent, Some(74));
    assert!(b.charging);
}

#[test]
fn extended_dpi_preserves_lift_off_distance_and_validates_both_axes() {
    let mut d = device(vec![
        (0, 0, vec![0x22, 2], vec![8, 0, 1]),
        (8, 1, vec![0], vec![0, 0, 3]),
        (
            8,
            2,
            vec![0, 0, 0],
            vec![0, 0, 0, 0, 100, 0xe0, 50, 12, 128, 0, 0],
        ),
        (
            8,
            2,
            vec![0, 1, 0],
            vec![0, 1, 0, 0, 100, 0xe0, 50, 12, 128, 0, 0],
        ),
        (8, 5, vec![0], vec![0, 3, 32, 3, 32, 3, 132, 3, 132, 2]),
        (8, 6, vec![0, 6, 64, 6, 64, 2], vec![]),
        (8, 5, vec![0], vec![0, 6, 64, 3, 32, 6, 64, 3, 132, 2]),
    ]);
    assert_eq!(d.set_dpi(1600).unwrap(), 1600);
}

#[test]
fn extended_dpi_reads_a_split_range_and_keeps_high_lift_off_distance() {
    let mut d = device(vec![
        (0, 0, vec![0x22, 2], vec![8, 0, 0]),
        (8, 1, vec![0], vec![0, 0, 3]),
        (
            8,
            2,
            vec![0, 0, 0],
            vec![0, 0, 0, 1, 144, 3, 32, 3, 132, 3, 232, 4, 176, 0xe1, 144, 7],
        ),
        (8, 2, vec![0, 0, 1], vec![0, 0, 1, 208, 0, 0]),
        (
            8,
            2,
            vec![0, 1, 0],
            vec![0, 1, 0, 1, 144, 3, 32, 0xe1, 144, 7, 208, 0, 0],
        ),
        (8, 5, vec![0], vec![0, 3, 32, 3, 32, 3, 32, 3, 32, 3]),
        (8, 6, vec![0, 6, 64, 6, 64, 3], vec![]),
        (8, 5, vec![0], vec![0, 6, 64, 3, 32, 6, 64, 3, 32, 3]),
    ]);
    assert_eq!(d.set_dpi(1600).unwrap(), 1600);
}

#[test]
fn extended_dpi_rejects_the_wrong_page_before_any_write() {
    let mut first_page = vec![0, 0, 0];
    first_page.extend([1; 13]);
    let mut d = device(vec![
        (0, 0, vec![0x22, 2], vec![8, 0, 0]),
        (8, 1, vec![0], vec![0, 0, 0]),
        (8, 2, vec![0, 0, 0], first_page),
        (8, 2, vec![0, 0, 1], vec![0, 1, 1, 1, 0, 0]),
    ]);
    assert!(
        d.set_dpi(257)
            .unwrap_err()
            .to_string()
            .contains("identity mismatch")
    );
}

#[test]
fn extended_dpi_keeps_reading_discrete_values_beyond_sixteen_pages() {
    let mut steps = vec![
        (0, 0, vec![0x22, 2], vec![8, 0, 0]),
        (8, 1, vec![0], vec![0, 0, 0]),
    ];
    let expected: Vec<u16> = (400..=504).collect();
    let values: Vec<_> = expected
        .iter()
        .copied()
        .chain([0])
        .flat_map(u16::to_be_bytes)
        .collect();
    for (page, values) in (0u8..).zip(values.chunks(13)) {
        let prefix = vec![0, 0, page];
        let mut reply = prefix.clone();
        reply.extend_from_slice(values);
        steps.push((8, 2, prefix, reply));
    }
    steps.push((8, 5, vec![0], vec![0, 1, 144, 1, 144, 0, 0, 0, 0, 0]));
    let state = device(steps).dpi().unwrap().unwrap();
    assert_eq!(state.current, 400);
    assert_eq!(state.values, expected);
}

#[test]
fn extended_dpi_rejects_an_unterminated_stream_without_a_write() {
    let mut steps = vec![
        (0, 0, vec![0x22, 2], vec![8, 0, 0]),
        (8, 1, vec![0], vec![0, 0, 0]),
    ];
    for page in 0..=u8::MAX {
        let prefix = vec![0, 0, page];
        let mut reply = prefix.clone();
        reply.extend([1; 13]);
        steps.push((8, 2, prefix, reply));
    }
    let mut d = device(steps);
    assert!(
        d.set_dpi(257)
            .unwrap_err()
            .to_string()
            .contains("page limit")
    );
}

#[test]
fn explicit_host_mode_verifies_active_mode_without_writing_flash() {
    let mut d = device(vec![
        (0, 0, vec![0x80, 0x71], vec![0, 0, 0]),
        (0, 0, vec![0x80, 0x70], vec![6, 0, 4]),
        (0, 0, vec![0x81, 0], vec![10, 0, 0]),
        (10, 1, vec![2], vec![]),
        (10, 2, vec![], vec![2]),
        (6, 8, vec![1], vec![]),
    ]);
    d.set_host_mode(true).unwrap();
}

#[test]
fn rgb_effect_uses_volatile_bit_without_eeprom_destination() {
    let mut d = device(vec![
        (0, 0, vec![0x80, 0x71], vec![6, 0, 4]),
        (6, 0, vec![255, 255, 0], vec![255, 255, 1, 0, 0, 0, 0]),
        (6, 0, vec![0, 255, 0], vec![0, 255, 0, 2, 1, 0]),
        (6, 0, vec![0, 0, 0], vec![0, 0, 0, 1, 0, 0, 0, 0]),
        (6, 1, vec![0, 0, 20, 40, 60, 0, 0, 0, 0, 0, 0, 0, 1], vec![]),
    ]);
    assert!(
        !d.set_lighting(&Lighting {
            effect: LightingEffect::Static,
            color: [20, 40, 60],
            brightness: 100,
            period_ms: 3000
        })
        .unwrap()
    );
}
#[test]
fn rgb_software_control_leaves_power_management_with_firmware() {
    let mut d = device(vec![
        (0, 0, vec![0x80, 0x71], vec![6, 0, 4]),
        (0, 0, vec![0x81, 0], vec![0, 0, 0]),
        (6, 5, vec![1, 1, 0], vec![1, 1, 0]),
        (6, 5, vec![0], vec![0, 1, 0]),
    ]);
    d.set_host_mode(true).unwrap();
}
#[test]
fn version_zero_led_control_is_rejected_before_any_mode_setter() {
    let mut d = device(vec![
        (0, 0, vec![0x80, 0x71], vec![0, 0, 0]),
        (0, 0, vec![0x80, 0x70], vec![6, 0, 0]),
    ]);
    assert!(d.set_host_mode(true).is_err());
}
#[test]
fn keyboard_report_rate_can_be_applied_without_a_mouse_dpi_write() {
    let d = device(vec![
        (0, 0, vec![0x81, 0], vec![0, 0, 0]),
        (0, 0, vec![0x80, 0x61], vec![0, 0, 0]),
        (0, 0, vec![0x80, 0x60], vec![5, 0, 0]),
        (5, 0, vec![], vec![0x8b]),
        (5, 1, vec![], vec![1]),
        (5, 2, vec![1], vec![]),
        (5, 1, vec![], vec![1]),
        (0, 0, vec![0x80, 0x71], vec![0, 0, 0]),
        (0, 0, vec![0x80, 0x70], vec![0, 0, 0]),
    ]);
    let report = d
        .apply_settings("keyboard", &Default::default(), false, || {
            panic!("a healthy session can apply every supported setting")
        })
        .unwrap();
    assert!(report.applied.iter().any(|a| a.contains("1000 Hz")));
}
fn mouse_with_timed_out_dpi() -> Hidpp<Wire> {
    let mut steps = vec![(0, 0, vec![0x81, 0], vec![0, 0, 0])];
    let mut dpi = dpi_steps(1600);
    dpi.pop(); // The setter receives no reply and this session cannot read back.
    steps.extend(dpi);
    device_with_timeout(steps, Some((9, 3)))
}

#[test]
fn apply_reconnects_without_repeating_a_timed_out_dpi_write() {
    let settings = logilux::model::DeviceSettings {
        dpi: vec![1600],
        active_dpi: 0,
        ..Default::default()
    };
    let mut reopened = false;
    let report = mouse_with_timed_out_dpi()
        .apply_settings("mouse", &settings, true, || {
            assert!(!reopened, "expected one new connection");
            reopened = true;
            Ok(device(vec![
                (0, 0, vec![0x81, 0], vec![0, 0, 0]),
                (0, 0, vec![0x80, 0x61], vec![0, 0, 0]),
                (0, 0, vec![0x80, 0x60], vec![5, 0, 0]),
                (5, 0, vec![], vec![0x8b]),
                (5, 1, vec![], vec![1]),
                (5, 2, vec![1], vec![]),
                (5, 1, vec![], vec![1]),
                (0, 0, vec![0x80, 0x71], vec![0, 0, 0]),
                (0, 0, vec![0x80, 0x70], vec![0, 0, 0]),
            ]))
        })
        .unwrap();
    assert!(reopened);
    assert_eq!(report.applied, ["Report rate 1000 Hz (readback verified)"]);
    assert_eq!(report.errors.len(), 2);
    assert!(report.errors[0].starts_with("DPI:"));
    assert!(report.errors[0].contains("timed out"));
    assert!(report.errors[1].starts_with("Lighting:"));
}

#[test]
fn apply_stops_if_the_reconnected_device_switched_to_onboard_mode() {
    let settings = logilux::model::DeviceSettings {
        dpi: vec![1600],
        active_dpi: 0,
        ..Default::default()
    };
    let report = mouse_with_timed_out_dpi()
        .apply_settings("mouse", &settings, true, || {
            Ok(device(vec![
                (0, 0, vec![0x81, 0], vec![7, 0, 0]),
                (7, 2, vec![], vec![1]),
            ]))
        })
        .unwrap();
    assert!(report.applied.is_empty());
    assert_eq!(report.errors.len(), 1);
    assert!(
        report
            .unavailable
            .iter()
            .any(|message| message.contains("onboard mode"))
    );
}

#[test]
fn apply_preserves_verified_changes_when_the_connection_changed() {
    let settings = logilux::model::DeviceSettings {
        dpi: vec![1600],
        active_dpi: 0,
        ..Default::default()
    };
    let mut steps = vec![(0, 0, vec![0x81, 0], vec![0, 0, 0])];
    steps.extend(dpi_steps(1600));
    steps.extend([
        (0, 0, vec![0x80, 0x61], vec![0, 0, 0]),
        (0, 0, vec![0x80, 0x60], vec![5, 0, 0]),
        (5, 0, vec![], vec![0x8b]),
        (5, 1, vec![], vec![1]),
        (5, 2, vec![1], vec![]),
    ]);
    let report = device_with_timeout(steps, Some((5, 2)))
        .apply_settings("mouse", &settings, true, || {
            Err(Error::Unavailable("HID interface changed".into()))
        })
        .unwrap();
    assert_eq!(report.applied, ["Active DPI 1600 (readback verified)"]);
    assert_eq!(report.errors.len(), 2);
    assert!(report.errors[0].starts_with("Report rate:"));
    assert!(report.errors[1].contains("HID interface changed"));
}

#[test]
fn battery_unknown_and_complete_states_are_not_fabricated() {
    for (feature, level, status, percent, charging) in [
        (0x1004, 0, 3, None, false),
        (0x1004, 4, 0, None, false),
        (0x1000, 0, 1, None, true),
        (0x0104, 0, 3, Some(0), false),
    ] {
        let mut steps = Vec::new();
        for id in [0x1004u16, 0x1000, 0x0104] {
            steps.push((
                0,
                0,
                id.to_be_bytes().to_vec(),
                if id == feature {
                    vec![4, 0, 0]
                } else {
                    vec![0, 0, 0]
                },
            ));
            if id == feature {
                break;
            }
        }
        steps.push((
            4,
            u8::from(feature == 0x1004),
            vec![],
            vec![0, level, status, 0],
        ));
        let battery = device(steps).battery().unwrap().unwrap();
        assert_eq!(battery.percent, percent);
        assert_eq!(battery.charging, charging);
    }
}
#[test]
fn invalid_extended_lift_off_distance_disables_dpi_setter() {
    let mut d = device(vec![
        (0, 0, vec![0x22, 2], vec![8, 0, 1]),
        (8, 1, vec![0], vec![0, 0, 2]),
        (
            8,
            2,
            vec![0, 0, 0],
            vec![0, 0, 0, 0, 100, 0xe0, 50, 12, 128, 0, 0],
        ),
        (8, 5, vec![0], vec![0, 3, 32, 3, 32, 0, 0, 0, 0, 255]),
    ]);
    assert!(d.set_dpi(1600).is_err());
}
