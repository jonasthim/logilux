use logilux::{
    devices::{
        hidpp::{Hidpp, ReportSupport},
        hidpp_controls::{LightingSoftwareIds, parse_dpi_list},
        transport::Transport,
    },
    error::{Error, Result},
    model::{Lighting, LightingEffect, LightingWaveDirection, ZoneLighting},
    protocol::HOST_CONTROL_FORWARD_BUDGET,
};
use std::{
    collections::{BTreeMap, VecDeque},
    time::{Duration, Instant},
};
// Real adapters run against literal wire transactions; only the hardware IO is substituted.
type DelayedOwnershipReply = (u8, u8, [u8; 3]);
struct Wire {
    steps: VecDeque<(u8, u8, Vec<u8>, Vec<u8>)>,
    reply: Option<Vec<u8>>,
    timeout_at: Option<(u8, u8)>,
    software_id: u8,
    assert_consumed: bool,
    delayed_ownership: Option<DelayedOwnershipReply>,
    late_reply: Option<Vec<u8>>,
    reply_delay: Duration,
}
impl Drop for Wire {
    fn drop(&mut self) {
        if self.assert_consumed && !std::thread::panicking() {
            assert!(
                self.steps.is_empty(),
                "missing wire commands: {:?}",
                self.steps
            );
            assert!(self.late_reply.is_none());
            assert!(self.delayed_ownership.is_none());
        }
    }
}
impl Transport for Wire {
    fn send(&mut self, data: &[u8]) -> Result<()> {
        let ping = (1 << 4) | self.software_id;
        if data[2] == 0 && data[3] == ping {
            self.reply = Some(vec![16, 255, 0, ping, 2, 0, data[6]]);
            return Ok(());
        }
        let (feature, function, args, response) =
            self.steps.pop_front().expect("unexpected command");
        assert_eq!(
            &data[1..4],
            &[255, feature, (function << 4) | self.software_id]
        );
        assert_eq!(&data[4..4 + args.len()], args);
        assert!(data[4 + args.len()..].iter().all(|n| *n == 0));
        if function == 5
            && args == [0]
            && let Some((observed_feature, stale_id, payload)) = self.delayed_ownership
            && observed_feature == feature
        {
            self.delayed_ownership = None;
            let mut late = vec![0; 20];
            late[..4].copy_from_slice(&[17, 255, feature, (function << 4) | stale_id]);
            late[4..7].copy_from_slice(&payload);
            self.late_reply = Some(late);
        }
        if self.timeout_at == Some((feature, function))
            && (response.is_empty() || self.steps.is_empty())
        {
            self.timeout_at = None;
            return Ok(());
        }
        if let [0xff, error] = response[..] {
            self.reply = Some(vec![
                16,
                255,
                0xff,
                feature,
                (function << 4) | self.software_id,
                error,
                0,
            ]);
            return Ok(());
        }
        let mut reply = vec![0; 20];
        reply[..4].copy_from_slice(&[17, 255, feature, (function << 4) | self.software_id]);
        reply[4..4 + response.len()].copy_from_slice(&response);
        self.reply = Some(reply);
        Ok(())
    }
    fn receive(&mut self, remaining: Duration) -> Result<Vec<u8>> {
        if self.reply_delay >= remaining {
            return Err(Error::Timeout);
        }
        if !self.reply_delay.is_zero() {
            std::thread::sleep(self.reply_delay);
        }
        self.late_reply
            .take()
            .or_else(|| self.reply.take())
            .ok_or(Error::Timeout)
    }
}
type Step = (u8, u8, Vec<u8>, Vec<u8>);
fn device(steps: Vec<Step>) -> Hidpp<Wire> {
    device_with_timeout(steps, None)
}
fn device_with_timeout(steps: Vec<Step>, timeout_at: Option<(u8, u8)>) -> Hidpp<Wire> {
    mock_device(steps, 12, timeout_at, false, None)
}
fn mock_device(
    steps: Vec<Step>,
    software_id: u8,
    timeout_at: Option<(u8, u8)>,
    assert_consumed: bool,
    delayed_ownership: Option<DelayedOwnershipReply>,
) -> Hidpp<Wire> {
    Hidpp::connect_with_software_id(
        Wire {
            steps: steps.into(),
            reply: None,
            timeout_at,
            software_id,
            assert_consumed,
            delayed_ownership,
            late_reply: None,
            reply_delay: Duration::ZERO,
        },
        255,
        ReportSupport {
            short: true,
            long: true,
            very_long: false,
        },
        None,
        software_id,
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
    steps[3].3[3] = 3; // The preferred Static effect makes the third descriptor unnecessary.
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
            period_ms: 3000,
            ..Lighting::default()
        })
        .unwrap()
    );
}

fn mixed_zone_steps() -> Vec<Step> {
    let mut steps = lighting_steps();
    steps[2].3[0] = 2;
    steps.extend([
        (6, 1, vec![1], vec![1, 0, 4, 2, 0]),
        (6, 2, vec![1, 0], vec![1, 0, 0, 1, 0, 0, 0, 0]),
        (6, 2, vec![1, 1], vec![1, 1, 0, 10, 0, 0, 0, 0]),
    ]);
    steps
}

fn breathing_zone(location: u16) -> ZoneLighting {
    ZoneLighting {
        location,
        lighting: Lighting {
            effect: LightingEffect::Breathing,
            color: [1, 2, 3],
            brightness: 60,
            period_ms: 3000,
            ..Lighting::default()
        },
    }
}

#[test]
fn separate_zone_effects_use_their_own_slots_and_readback() {
    let mut steps = mixed_zone_steps();
    steps.extend([
        (6, 3, vec![0, 1, 20, 40, 60, 0, 0, 0, 0, 0, 0, 0, 0], vec![]),
        (
            6,
            3,
            vec![1, 1, 1, 2, 3, 0x0b, 0xb8, 0, 60, 0, 0, 0, 0],
            vec![],
        ),
        (6, 14, vec![0], vec![0, 1, 20, 40, 60, 0, 0, 0, 0, 0, 0, 0]),
        (
            6,
            14,
            vec![1],
            vec![1, 1, 1, 2, 3, 0x0b, 0xb8, 0, 60, 0, 0, 0],
        ),
    ]);
    let shared = Lighting {
        color: [40, 80, 120],
        brightness: 50,
        ..Lighting::default()
    };
    let zones = BTreeMap::from([(1, breathing_zone(4))]);
    assert!(device(steps).set_lighting_zones(&shared, &zones).unwrap());
}

#[test]
fn changed_or_unsupported_zone_layout_rejects_all_lighting_writes() {
    for (saved, reason) in [
        (breathing_zone(5), "layout changed"),
        (
            ZoneLighting {
                location: 4,
                lighting: Lighting {
                    effect: LightingEffect::Wave,
                    ..Lighting::default()
                },
            },
            "Selected effect",
        ),
    ] {
        let error = device(mixed_zone_steps())
            .set_lighting_zones(&Lighting::default(), &BTreeMap::from([(1, saved)]))
            .unwrap_err();
        assert!(error.to_string().contains(reason), "{error}");
    }
}

#[test]
fn rgb_zone_overrides_are_ram_only_and_can_differ_from_shared_effect() {
    let mut client = device(vec![
        (0, 0, vec![0x80, 0x71], vec![6, 0, 4]),
        (6, 0, vec![255, 255, 0], vec![255, 255, 2, 0, 0, 0, 0]),
        (6, 0, vec![0, 255, 0], vec![0, 255, 0, 2, 1, 0]),
        (6, 0, vec![0, 0, 0], vec![0, 0, 0, 1, 0, 0, 0, 0]),
        (6, 0, vec![1, 255, 0], vec![1, 255, 0, 4, 1, 0]),
        (6, 0, vec![1, 0, 0], vec![1, 0, 0, 0x15, 0, 0, 0, 0]),
        (6, 1, vec![0, 0, 20, 40, 60, 0, 0, 0, 0, 0, 0, 0, 1], vec![]),
        (
            6,
            1,
            vec![1, 0, 0, 0xff, 0, 0, 0, 0, 0x12, 0x34, 41, 0, 1],
            vec![],
        ),
    ]);
    let shared = Lighting {
        color: [40, 80, 120],
        brightness: 50,
        ..Lighting::default()
    };
    let zones = BTreeMap::from([(
        1,
        ZoneLighting {
            location: 4,
            lighting: Lighting {
                effect: LightingEffect::Cycle,
                brightness: 41,
                period_ms: 0x1234,
                ..Lighting::default()
            },
        },
    )]);
    assert!(!client.set_lighting_zones(&shared, &zones).unwrap());
}

#[test]
fn lighting_checks_earlier_zones_after_the_last_setter() {
    struct Zones {
        discovery: Wire,
        values: [[u8; 12]; 2],
        reset_first: bool,
    }

    impl Transport for Zones {
        fn send(&mut self, data: &[u8]) -> Result<()> {
            let function = data[3] >> 4;
            if data[2] != 6 || !matches!(function, 3 | 14) {
                return self.discovery.send(data);
            }
            assert!(self.discovery.steps.is_empty());
            let zone = usize::from(data[4]);
            let mut reply = vec![0; 20];
            reply[..4].copy_from_slice(&[17, data[1], data[2], data[3]]);
            if function == 3 {
                assert_eq!(data[16], 0);
                self.values[zone].copy_from_slice(&data[4..16]);
                if zone == 1 && self.reset_first {
                    self.values[0][2] = 0xff;
                }
            } else {
                reply[4..16].copy_from_slice(&self.values[zone]);
            }
            self.discovery.reply = Some(reply);
            Ok(())
        }

        fn receive(&mut self, remaining: Duration) -> Result<Vec<u8>> {
            self.discovery.receive(remaining)
        }
    }

    for reset_first in [false, true] {
        let mut steps = lighting_steps();
        steps[2].3[0] = 2;
        steps.extend([
            (6, 1, vec![1], vec![1, 0, 4, 1, 0]),
            (6, 2, vec![1, 0], vec![1, 0, 0, 1, 0, 0, 0, 0]),
        ]);
        let mut client = Hidpp::connect_with_software_id(
            Zones {
                discovery: Wire {
                    steps: steps.into(),
                    reply: None,
                    timeout_at: None,
                    software_id: 12,
                    assert_consumed: true,
                    delayed_ownership: None,
                    late_reply: None,
                    reply_delay: Duration::ZERO,
                },
                values: [[0; 12]; 2],
                reset_first,
            },
            255,
            ReportSupport {
                short: true,
                long: true,
                very_long: false,
            },
            None,
            12,
        )
        .unwrap();
        let outcome = client.set_lighting(&Lighting::default());
        if reset_first {
            assert!(outcome.unwrap_err().to_string().contains("readback"));
        } else {
            assert!(outcome.unwrap());
        }
    }
}

#[test]
fn cycle_uses_each_rgb_zones_advertised_variant_in_ram() {
    let mut device = device(vec![
        (0, 0, vec![0x80, 0x71], vec![6, 0, 4]),
        (6, 0, vec![255, 255, 0], vec![255, 255, 2, 0, 0, 0, 0]),
        (6, 0, vec![0, 255, 0], vec![0, 255, 0, 2, 4, 0]),
        (6, 0, vec![0, 0, 0], vec![0, 0, 0, 0x15, 0, 0, 0, 0]),
        (6, 0, vec![0, 1, 0], vec![0, 1, 0, 1, 0, 0, 0, 0]),
        (6, 0, vec![0, 2, 0], vec![0, 2, 0, 3, 0, 0, 0, 0]),
        (6, 0, vec![1, 255, 0], vec![1, 255, 0, 4, 2, 0]),
        (6, 0, vec![1, 0, 0], vec![1, 0, 0, 1, 0, 0, 0, 0]),
        (6, 0, vec![1, 1, 0], vec![1, 1, 0, 0x15, 0, 0, 0, 0]),
        (
            6,
            1,
            vec![0, 2, 0, 0, 0, 0, 0, 0x12, 0x34, 41, 0, 0, 1],
            vec![],
        ),
        (
            6,
            1,
            vec![1, 1, 0, 0xff, 0, 0, 0, 0, 0x12, 0x34, 41, 0, 1],
            vec![],
        ),
    ]);
    assert!(
        !device
            .set_lighting(&Lighting {
                effect: LightingEffect::Cycle,
                brightness: 41,
                period_ms: 0x1234,
                ..Lighting::default()
            })
            .unwrap()
    );
}

#[test]
fn cycle_with_saturation_prefers_saturated_variant_and_checks_readback() {
    let mut steps = lighting_steps();
    steps[3].3[3] = 3;
    steps[5].3[3] = 3;
    steps.push((6, 2, vec![0, 2], vec![0, 2, 0, 0x15, 0, 0, 0, 0]));
    steps.extend([
        (
            6,
            3,
            vec![0, 2, 0, 94, 0, 0, 0, 0, 0x12, 0x34, 41, 0, 0],
            vec![],
        ),
        (
            6,
            14,
            vec![0],
            vec![0, 2, 0, 94, 0, 0, 0, 0, 0x12, 0x34, 41, 0],
        ),
    ]);
    assert!(
        device(steps)
            .set_lighting(&Lighting {
                effect: LightingEffect::Cycle,
                brightness: 41,
                period_ms: 0x1234,
                saturation: Some(37),
                ..Lighting::default()
            })
            .unwrap()
    );
}

#[test]
fn partial_cycle_saturation_checks_all_zones_before_writing() {
    let mut steps = lighting_steps();
    steps[2].3[0] = 2;
    steps[5].3[3] = 0x15;
    steps.extend([
        (6, 1, vec![1], vec![1, 0, 4, 1, 0]),
        (6, 2, vec![1, 0], vec![1, 0, 0, 3, 0, 0, 0, 0]),
    ]);
    let error = device(steps)
        .set_lighting(&Lighting {
            effect: LightingEffect::Cycle,
            saturation: Some(60),
            ..Lighting::default()
        })
        .unwrap_err();
    assert!(error.to_string().contains("Cycle saturation"));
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
                ..Lighting::default()
            })
            .unwrap()
    );
}

#[test]
fn wave_on_readable_color_leds_checks_saturation_and_each_direction() {
    for (direction, wire_direction, saturation, wire_saturation) in [
        (None, 0, 100, 255),
        (Some(LightingWaveDirection::Horizontal), 1, 0, 0),
        (Some(LightingWaveDirection::Vertical), 2, 25, 64),
        (Some(LightingWaveDirection::ReverseHorizontal), 6, 50, 128),
        (Some(LightingWaveDirection::ReverseVertical), 7, 75, 191),
    ] {
        let mut steps = lighting_steps();
        steps[5].3[3] = 0x16;
        let data = vec![
            0,
            1,
            0,
            wire_saturation,
            0,
            0,
            0,
            0,
            0x01,
            0xf4,
            80,
            wire_direction,
        ];
        let mut write = data.clone();
        write.push(0);
        steps.extend([(6, 3, write, vec![]), (6, 14, vec![0], data)]);
        assert!(
            device(steps)
                .set_lighting(&Lighting {
                    effect: LightingEffect::Wave,
                    brightness: 80,
                    period_ms: 500,
                    saturation: Some(saturation),
                    wave_direction: direction,
                    ..Lighting::default()
                })
                .unwrap()
        );
    }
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
    let mut d = device(vec![]);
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
fn legacy_takeover_without_an_owner_getter_is_acknowledged_but_unverified() {
    let d = device(vec![
        (0, 0, vec![0x80, 0x71], vec![0, 0, 0]),
        (0, 0, vec![0x80, 0x70], vec![6, 0, 4]),
        (0, 0, vec![0x81, 0], vec![10, 0, 0]),
        (10, 2, vec![], vec![1]),
        (6, 7, vec![], vec![0xff, 0x07]),
        (10, 1, vec![2], vec![]),
        (10, 2, vec![], vec![2]),
        (6, 8, vec![1], vec![]),
    ]);
    let verified = d
        .set_host_mode(
            true,
            None,
            &mut LightingSoftwareIds::default(),
            |_, _| panic!("the first session succeeds"),
            |_| Ok(()),
        )
        .unwrap();
    assert!(!verified);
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
            period_ms: 3000,
            ..Lighting::default()
        })
        .unwrap()
    );
}
#[test]
fn a_device_without_onboard_or_lighting_controls_cannot_confirm_a_change() {
    let d = mock_device(
        vec![
            (0, 0, vec![0x80, 0x71], vec![0, 0, 0]),
            (0, 0, vec![0x80, 0x70], vec![0, 0, 0]),
            (0, 0, vec![0x81, 0x00], vec![0, 0, 0]),
        ],
        12,
        None,
        true,
        None,
    );
    let error = d
        .set_host_mode(
            true,
            None,
            &mut LightingSoftwareIds::default(),
            |_, _| panic!("the unsupported device needs no new session"),
            |_| Ok(()),
        )
        .unwrap_err();
    assert!(
        error
            .to_string()
            .contains("does not advertise onboard or software lighting control")
    );
}

#[test]
fn rgb_software_control_changes_only_cluster_ownership() {
    for (enabled, before, after) in [(true, 2, 3), (false, 3, 2)] {
        let d = mock_device(
            vec![
                (0, 0, vec![0x80, 0x71], vec![6, 0, 4]),
                (0, 0, vec![0x81, 0], vec![0, 0, 0]),
                (6, 5, vec![0], vec![0, before, 4]),
                (6, 5, vec![1, after, 4], vec![1, after, 4]),
                (6, 5, vec![0], vec![0, after, 4]),
            ],
            12,
            None,
            true,
            None,
        );
        assert!(
            d.set_host_mode(
                enabled,
                None,
                &mut LightingSoftwareIds::default(),
                |_, _| panic!("the first session succeeds"),
                |_| Ok(()),
            )
            .unwrap()
        );
    }
}

#[test]
fn rejected_rgb_takeover_restores_both_controls_on_the_locked_session() {
    let d = mock_device(
        vec![
            (0, 0, vec![0x80, 0x71], vec![6, 0, 4]),
            (0, 0, vec![0x81, 0], vec![10, 0, 0]),
            (10, 2, vec![], vec![1]),
            (6, 5, vec![0], vec![0, 1, 0]),
            (10, 1, vec![2], vec![]),
            (10, 2, vec![], vec![2]),
            (6, 5, vec![0], vec![0, 0, 4]),
            (6, 5, vec![1, 1, 4], vec![1, 1, 4]),
            (6, 5, vec![0], vec![0, 0, 4]),
            (0, 0, vec![0x81, 0], vec![10, 0, 0]),
            (10, 2, vec![], vec![2]),
            (10, 1, vec![1], vec![]),
            (10, 2, vec![], vec![1]),
            (0, 0, vec![0x80, 0x71], vec![6, 0, 4]),
            (6, 5, vec![0], vec![0, 0, 4]),
            (6, 5, vec![1, 1, 4], vec![1, 1, 4]),
            (6, 5, vec![0], vec![0, 1, 4]),
        ],
        12,
        None,
        true,
        None,
    );
    let mut verified = 0;
    let error = d
        .set_host_mode(
            true,
            None,
            &mut LightingSoftwareIds::default(),
            |_, _| panic!("the device returned complete replies"),
            |_| {
                verified += 1;
                Ok(())
            },
        )
        .unwrap_err()
        .to_string();
    assert_eq!(verified, 5);
    assert!(error.contains("RGB control readback did not match"));
    assert!(error.contains("Previous control restored"));
}

#[test]
fn timed_out_onboard_setter_restores_rgb_ownership_before_any_rgb_write() {
    let d = mock_device(
        vec![
            (0, 0, vec![0x80, 0x71], vec![6, 0, 4]),
            (0, 0, vec![0x81, 0], vec![10, 0, 0]),
            (10, 2, vec![], vec![1]),
            (6, 5, vec![0], vec![0, 1, 0]),
            (10, 1, vec![2], vec![]),
        ],
        12,
        Some((10, 1)),
        true,
        None,
    );
    let error = d
        .set_host_mode(
            true,
            None,
            &mut LightingSoftwareIds::default(),
            |id, _| {
                assert!(![7, 10, 11, 12, 13].contains(&id));
                Ok(mock_device(
                    vec![
                        (0, 0, vec![0x81, 0], vec![10, 0, 0]),
                        (10, 2, vec![], vec![2]),
                        (10, 1, vec![1], vec![]),
                        (10, 2, vec![], vec![1]),
                        (0, 0, vec![0x80, 0x71], vec![6, 0, 4]),
                        (6, 5, vec![0], vec![0, 0, 4]),
                        (6, 5, vec![1, 1, 4], vec![1, 1, 4]),
                        (6, 5, vec![0], vec![0, 1, 4]),
                    ],
                    id,
                    None,
                    true,
                    None,
                ))
            },
            |_| Ok(()),
        )
        .unwrap_err()
        .to_string();
    assert!(error.contains("timed out"));
    assert!(error.contains("Previous control restored"));
}

#[test]
fn matched_rgb_rejection_retains_the_command_lock_during_recovery() {
    let device = mock_device(
        vec![
            (0, 0, vec![0x80, 0x71], vec![6, 0, 4]),
            (0, 0, vec![0x81, 0], vec![0, 0, 0]),
            (6, 5, vec![0], vec![0, 0, 4]),
            (6, 5, vec![1, 1, 4], vec![0xff, 2]),
            (0, 0, vec![0x80, 0x71], vec![6, 0, 4]),
            (6, 5, vec![0], vec![0, 0, 4]),
        ],
        12,
        None,
        true,
        None,
    );
    let error = device
        .set_host_mode(
            true,
            None,
            &mut LightingSoftwareIds::default(),
            |_, _| panic!("The rejection identifies the completed request"),
            |_| Ok(()),
        )
        .unwrap_err()
        .to_string();
    assert!(error.contains("rejected: error 02"));
    assert!(error.contains("Previous control restored"));
}

#[test]
fn changed_receiver_slot_prevents_the_first_control_write() {
    let device = mock_device(
        vec![
            (0, 0, vec![0x80, 0x71], vec![6, 0, 4]),
            (0, 0, vec![0x81, 0], vec![0, 0, 0]),
            (6, 5, vec![0], vec![0, 0, 0]),
        ],
        12,
        None,
        true,
        None,
    );
    let error = device
        .set_host_mode(
            true,
            None,
            &mut LightingSoftwareIds::default(),
            |_, _| panic!("no write was attempted"),
            |_| Err(Error::Unavailable("Receiver slot changed".into())),
        )
        .unwrap_err()
        .to_string();
    assert!(error.contains("Receiver slot changed"));
    assert!(!error.contains("restor"));
}

fn timed_out_rgb_takeover() -> Hidpp<Wire> {
    mock_device(
        vec![
            (0, 0, vec![0x80, 0x71], vec![6, 0, 4]),
            (0, 0, vec![0x81, 0], vec![0, 0, 0]),
            (6, 5, vec![0], vec![0, 0, 0]),
            (6, 5, vec![1, 1, 0], vec![]),
        ],
        12,
        Some((6, 5)),
        true,
        None,
    )
}

#[test]
fn recovery_ignores_the_late_rgb_write_reply_and_preserves_flags() {
    let error = timed_out_rgb_takeover()
        .set_host_mode(
            true,
            None,
            &mut LightingSoftwareIds::default(),
            |id, _| {
                assert!(![7, 10, 11, 12, 13].contains(&id));
                Ok(mock_device(
                    vec![
                        (0, 0, vec![0x80, 0x71], vec![6, 0, 4]),
                        (6, 5, vec![0], vec![0, 3, 4]),
                        (6, 5, vec![1, 2, 4], vec![1, 2, 4]),
                        (6, 5, vec![0], vec![0, 2, 4]),
                    ],
                    id,
                    None,
                    true,
                    Some((6, 12, [1, 1, 0])),
                ))
            },
            |_| Ok(()),
        )
        .unwrap_err()
        .to_string();
    assert!(error.contains("timed out"));
    assert!(error.contains("Previous control restored"));
}

fn timed_out_rgb_read(id: u8) -> Hidpp<Wire> {
    mock_device(
        vec![
            (0, 0, vec![0x80, 0x71], vec![6, 0, 4]),
            (0, 0, vec![0x81, 0], vec![0, 0, 0]),
            (6, 5, vec![0], vec![]),
        ],
        id,
        Some((6, 5)),
        true,
        None,
    )
}

#[test]
fn an_unanswered_forward_read_cannot_satisfy_the_next_actions_read() {
    let mut ids = LightingSoftwareIds::default();
    let first = ids.available(None).unwrap();
    let result = timed_out_rgb_read(first).set_host_mode(
        true,
        None,
        &mut ids,
        |_, _| panic!("no write to restore"),
        |_| Ok(()),
    );
    assert!(matches!(result, Err(Error::Timeout)));

    let next = ids.available(None).unwrap();
    assert_ne!(first, next);
    mock_device(
        vec![
            (0, 0, vec![0x80, 0x71], vec![6, 0, 4]),
            (0, 0, vec![0x81, 0], vec![0, 0, 0]),
            (6, 5, vec![0], vec![0, 0, 2]),
            (6, 5, vec![1, 1, 2], vec![1, 1, 2]),
            (6, 5, vec![0], vec![0, 1, 2]),
        ],
        next,
        None,
        true,
        Some((6, first, [0, 0, 4])),
    )
    .set_host_mode(
        true,
        None,
        &mut ids,
        |_, _| panic!("readback succeeds"),
        |_| Ok(()),
    )
    .unwrap();
}

#[test]
fn rgb_read_ignores_a_set_acknowledgement_with_the_same_header() {
    mock_device(
        vec![
            (0, 0, vec![0x80, 0x71], vec![6, 0, 4]),
            (0, 0, vec![0x81, 0], vec![0, 0, 0]),
            (6, 5, vec![0], vec![0, 0, 2]),
            (6, 5, vec![1, 1, 2], vec![1, 1, 2]),
            (6, 5, vec![0], vec![0, 1, 2]),
        ],
        12,
        None,
        true,
        Some((6, 12, [1, 1, 0])),
    )
    .set_host_mode(
        true,
        None,
        &mut LightingSoftwareIds::default(),
        |_, _| panic!("the echoed acknowledgement and readback are valid"),
        |_| Ok(()),
    )
    .unwrap();
}

#[test]
fn contention_before_opening_a_recovery_session_does_not_retire_its_id() {
    let mut ids = LightingSoftwareIds::default();
    let next_recovery = ids.available(Some(12)).unwrap();
    for _ in 0..6 {
        let error = timed_out_rgb_takeover()
            .set_host_mode(
                true,
                None,
                &mut ids,
                |id, _| {
                    assert_eq!(id, next_recovery);
                    Err(Error::Timeout)
                },
                |_| Ok(()),
            )
            .unwrap_err();
        assert!(error.to_string().contains("Could not confirm restoration"));
        assert_eq!(ids.available(Some(12)), Some(next_recovery));
    }
}

fn readable_legacy_lighting_steps() -> Vec<Step> {
    vec![
        (0, 0, vec![0x80, 0x71], vec![0, 0, 0]),
        (0, 0, vec![0x80, 0x70], vec![6, 0, 4]),
        (0, 0, vec![0x81, 0], vec![0, 0, 0]),
        (6, 7, vec![], vec![0, 1]),
    ]
}

#[test]
fn legacy_takeover_preserves_and_checks_the_sync_event_setting() {
    let mut steps = readable_legacy_lighting_steps();
    steps.extend([(6, 8, vec![1, 1], vec![]), (6, 7, vec![], vec![1, 1])]);
    mock_device(steps, 12, None, true, None)
        .set_host_mode(
            true,
            None,
            &mut LightingSoftwareIds::default(),
            |_, _| panic!("the first session succeeds"),
            |_| Ok(()),
        )
        .unwrap();
}

#[test]
fn a_timed_out_legacy_takeover_restores_ownership_and_sync_events() {
    let mut steps = readable_legacy_lighting_steps();
    steps.push((6, 8, vec![1, 1], vec![]));
    let error = mock_device(steps, 12, Some((6, 8)), true, None)
        .set_host_mode(
            true,
            None,
            &mut LightingSoftwareIds::default(),
            |id, _| {
                Ok(mock_device(
                    vec![
                        (0, 0, vec![0x80, 0x70], vec![7, 0, 4]),
                        (7, 7, vec![], vec![1, 0]),
                        (7, 8, vec![0, 1], vec![]),
                        (7, 7, vec![], vec![0, 1]),
                    ],
                    id,
                    None,
                    true,
                    None,
                ))
            },
            |_| Ok(()),
        )
        .unwrap_err();
    assert!(error.to_string().contains("Previous control restored"));
}

#[test]
fn a_busy_legacy_owner_read_leaves_lighting_untouched() {
    let mut steps = readable_legacy_lighting_steps();
    steps.last_mut().unwrap().3 = vec![0xff, 0x08];
    let error = mock_device(steps, 12, None, true, None)
        .set_host_mode(
            true,
            None,
            &mut LightingSoftwareIds::default(),
            |_, _| panic!("no setter was attempted"),
            |_| Ok(()),
        )
        .unwrap_err();
    assert!(matches!(error, Error::HidppRejected { code: 0x08, .. }));
}

#[test]
fn legacy_deadline_leaves_unknown_lighting_unconfirmed_after_onboard_restore() {
    let cutoff = Instant::now() + Duration::from_millis(250);
    let mut checks = 0;
    let client = Hidpp::connect_with_software_id(
        Wire {
            steps: vec![
                (0, 0, vec![0x80, 0x71], vec![0, 0, 0]),
                (0, 0, vec![0x80, 0x70], vec![6, 0, 4]),
                (0, 0, vec![0x81, 0], vec![10, 0, 0]),
                (10, 2, vec![], vec![1]),
                (6, 7, vec![], vec![0xff, 0x07]),
                (10, 1, vec![2], vec![]),
                (10, 2, vec![], vec![2]),
                (0, 0, vec![0x81, 0], vec![10, 0, 0]),
                (10, 2, vec![], vec![2]),
                (10, 1, vec![1], vec![]),
                (10, 2, vec![], vec![1]),
            ]
            .into(),
            reply: None,
            timeout_at: None,
            software_id: 14,
            assert_consumed: true,
            delayed_ownership: None,
            late_reply: None,
            reply_delay: Duration::ZERO,
        },
        255,
        ReportSupport {
            short: true,
            long: true,
            very_long: false,
        },
        Some(cutoff),
        14,
    )
    .unwrap();
    let error = client
        .set_host_mode(
            true,
            Some(cutoff + Duration::from_secs(2)),
            &mut LightingSoftwareIds::default(),
            |_, _| panic!("the expired forward phase sent no legacy command"),
            |_| {
                checks += 1;
                if checks == 2 {
                    std::thread::sleep(cutoff.saturating_duration_since(Instant::now()));
                }
                Ok(())
            },
        )
        .unwrap_err();
    let message = error.to_string();
    assert!(message.contains("Could not confirm restoration"));
    assert!(message.contains("Legacy lighting control could not be verified"));
    assert_eq!(checks, 3);
}

#[test]
fn the_last_available_id_can_confirm_an_unchanged_control_mode() {
    let mut ids = LightingSoftwareIds::default();
    for expected in [0x0e, 0x09] {
        let id = ids.available(None).unwrap();
        assert_eq!(id, expected);
        assert!(matches!(
            timed_out_rgb_read(id).set_host_mode(
                true,
                None,
                &mut ids,
                |_, _| panic!("no write to restore"),
                |_| Ok(()),
            ),
            Err(Error::Timeout)
        ));
    }
    let id = ids.available(None).unwrap();
    assert_eq!(id, 0x06);
    assert!(ids.available(Some(id)).is_none());
    mock_device(
        vec![
            (0, 0, vec![0x80, 0x71], vec![6, 0, 4]),
            (0, 0, vec![0x81, 0], vec![0, 0, 0]),
            (6, 5, vec![0], vec![0, 1, 2]),
        ],
        id,
        None,
        true,
        None,
    )
    .set_host_mode(
        true,
        None,
        &mut ids,
        |_, _| panic!("control mode is already correct"),
        |_| Ok(()),
    )
    .unwrap();
}

#[test]
fn forward_budget_allows_slow_valid_paired_lighting_control_replies() {
    let identity = [
        (0, 0, vec![0, 3], vec![9, 0, 0]),
        (9, 0, vec![], vec![0, 1, 2, 3, 4, 0, 0, 6, 5, 4, 3, 2, 1]),
    ];
    let mut steps = identity.to_vec();
    steps.extend([
        (0, 0, vec![0x80, 0x71], vec![6, 0, 4]),
        (0, 0, vec![0x81, 0], vec![10, 0, 0]),
        (10, 2, vec![], vec![1]),
        (6, 5, vec![0], vec![0, 0, 2]),
    ]);
    steps.extend(identity.clone());
    steps.extend([
        (10, 1, vec![2], vec![]),
        (10, 2, vec![], vec![2]),
        (6, 5, vec![0], vec![0, 0, 2]),
    ]);
    steps.extend(identity.clone());
    steps.extend([
        (6, 5, vec![1, 1, 2], vec![1, 1, 2]),
        (6, 5, vec![0], vec![0, 1, 2]),
    ]);
    steps.extend(identity);
    let now = Instant::now();
    let client = Hidpp::connect_with_software_id(
        Wire {
            steps: steps.into(),
            reply: None,
            timeout_at: None,
            software_id: 14,
            assert_consumed: true,
            delayed_ownership: None,
            late_reply: None,
            reply_delay: Duration::from_millis(250),
        },
        255,
        ReportSupport {
            short: true,
            long: true,
            very_long: false,
        },
        Some(now + HOST_CONTROL_FORWARD_BUDGET),
        14,
    )
    .unwrap();
    let verify_identity = |client: &mut Hidpp<Wire>| {
        assert_eq!(client.identity()?.as_deref(), Some("01020304060504030201"));
        Ok(())
    };
    let mut client = client;
    verify_identity(&mut client).unwrap();
    client
        .set_host_mode(
            true,
            Some(now + Duration::from_secs(12)),
            &mut LightingSoftwareIds::default(),
            |_, _| panic!("each reply is within its timeout"),
            verify_identity,
        )
        .unwrap();
}

#[test]
fn ambiguous_recovery_id_is_unavailable_to_a_later_action() {
    let mut ids = LightingSoftwareIds::default();
    let mut ambiguous_id = None;
    let first = timed_out_rgb_takeover().set_host_mode(
        true,
        None,
        &mut ids,
        |id, _| {
            ambiguous_id = Some(id);
            Ok(mock_device(
                vec![
                    (0, 0, vec![0x80, 0x71], vec![6, 0, 4]),
                    (6, 5, vec![0], vec![0, 1, 0]),
                ],
                id,
                Some((6, 5)),
                true,
                None,
            ))
        },
        |_| Ok(()),
    );
    assert!(
        first
            .unwrap_err()
            .to_string()
            .contains("Could not confirm restoration")
    );
    let second = timed_out_rgb_takeover().set_host_mode(
        true,
        None,
        &mut ids,
        |id, _| {
            assert_ne!(Some(id), ambiguous_id);
            Ok(mock_device(
                vec![
                    (0, 0, vec![0x80, 0x71], vec![6, 0, 4]),
                    (6, 5, vec![0], vec![0, 0, 0]),
                ],
                id,
                None,
                true,
                None,
            ))
        },
        |_| Ok(()),
    );
    assert!(
        second
            .unwrap_err()
            .to_string()
            .contains("Previous control restored")
    );
}

#[test]
fn rgb_rollback_stops_before_writing_if_the_unit_identity_changed() {
    let mut verified = 0;
    let error = timed_out_rgb_takeover()
        .set_host_mode(
            true,
            None,
            &mut LightingSoftwareIds::default(),
            |id, _| {
                Ok(mock_device(
                    vec![
                        (0, 0, vec![0x80, 0x71], vec![6, 0, 4]),
                        (6, 5, vec![0], vec![0, 1, 0]),
                    ],
                    id,
                    None,
                    true,
                    None,
                ))
            },
            |_| {
                verified += 1;
                if verified == 1 {
                    Ok(())
                } else {
                    Err(Error::Unavailable(
                        "The original receiver unit changed".into(),
                    ))
                }
            },
        )
        .unwrap_err()
        .to_string();
    assert!(error.contains("Could not confirm restoration"));
    assert!(error.contains("The original receiver unit changed"));
}

#[test]
fn changed_receiver_slot_after_successful_readback_is_unconfirmed() {
    let device = device(vec![
        (0, 0, vec![0x80, 0x71], vec![6, 0, 4]),
        (0, 0, vec![0x81, 0], vec![0, 0, 0]),
        (6, 5, vec![0], vec![0, 0, 0]),
        (6, 5, vec![1, 1, 0], vec![1, 1, 0]),
        (6, 5, vec![0], vec![0, 1, 0]),
    ]);
    let mut verified = 0;
    let error = device
        .set_host_mode(
            true,
            None,
            &mut LightingSoftwareIds::default(),
            |_, _| panic!("a replacement unit must not receive a recovery write"),
            |_| {
                verified += 1;
                if verified == 1 {
                    Ok(())
                } else {
                    Err(Error::HidDeviceChanged(
                        "Receiver slot changed after readback",
                    ))
                }
            },
        )
        .unwrap_err()
        .to_string();
    assert!(error.contains("Could not confirm the control mode on the original device"));
    assert!(error.contains("Receiver slot changed after readback"));
    assert_eq!(verified, 2);
}

#[test]
fn busy_final_identity_check_restores_after_verifying_the_original_unit() {
    let forward = mock_device(
        vec![
            (0, 0, vec![0x80, 0x71], vec![6, 0, 4]),
            (0, 0, vec![0x81, 0], vec![0, 0, 0]),
            (6, 5, vec![0], vec![0, 0, 0]),
            (6, 5, vec![1, 1, 0], vec![1, 1, 0]),
            (6, 5, vec![0], vec![0, 1, 0]),
            (0, 0, vec![0, 3], vec![0xff, 0x08]),
            (0, 0, vec![0x80, 0x71], vec![6, 0, 4]),
            (6, 5, vec![0], vec![0, 1, 0]),
            (6, 5, vec![1, 0, 0], vec![1, 0, 0]),
            (6, 5, vec![0], vec![0, 0, 0]),
        ],
        14,
        None,
        true,
        None,
    );
    let mut verified = 0;
    let mut ids = LightingSoftwareIds::default();
    let error = forward
        .set_host_mode(
            true,
            None,
            &mut ids,
            |_, _| panic!("a matched busy rejection keeps the existing command lock"),
            |client| {
                verified += 1;
                if verified == 2 {
                    client.identity()?;
                }
                Ok(())
            },
        )
        .unwrap_err()
        .to_string();
    assert!(error.contains("error 08"));
    assert!(error.contains("Previous control restored"));
    assert_eq!(verified, 4);
    assert_eq!(ids.available(None), Some(14));
}

#[test]
fn timed_out_final_identity_check_restores_the_original_unit() {
    let forward = mock_device(
        vec![
            (0, 0, vec![0x80, 0x71], vec![6, 0, 4]),
            (0, 0, vec![0x81, 0], vec![0, 0, 0]),
            (6, 5, vec![0], vec![0, 0, 0]),
            (6, 5, vec![1, 1, 0], vec![1, 1, 0]),
            (6, 5, vec![0], vec![0, 1, 0]),
            (0, 0, vec![0, 3], vec![]),
        ],
        14,
        Some((0, 0)),
        true,
        None,
    );
    let mut verified = 0;
    let mut ids = LightingSoftwareIds::default();
    let error = forward
        .set_host_mode(
            true,
            None,
            &mut ids,
            |id, _| {
                assert_ne!(id, 14);
                let identity = [
                    (0, 0, vec![0, 3], vec![9, 0, 0]),
                    (9, 0, vec![], vec![0, 1, 2, 3, 4, 0, 0, 6, 5, 4, 3, 2, 1]),
                ];
                let mut steps = vec![
                    (0, 0, vec![0x80, 0x71], vec![6, 0, 4]),
                    (6, 5, vec![0], vec![0, 1, 0]),
                ];
                steps.extend(identity.clone());
                steps.extend([
                    (6, 5, vec![1, 0, 0], vec![1, 0, 0]),
                    (6, 5, vec![0], vec![0, 0, 0]),
                ]);
                steps.extend(identity);
                Ok(mock_device(steps, id, None, true, None))
            },
            |client| {
                verified += 1;
                if verified > 1 {
                    assert_eq!(client.identity()?.as_deref(), Some("01020304060504030201"));
                }
                Ok(())
            },
        )
        .unwrap_err()
        .to_string();
    assert!(error.contains("Operation timed out"));
    assert!(error.contains("Previous control restored"));
    assert_eq!(verified, 4);
    assert_ne!(ids.available(None), Some(14));
}

#[test]
fn changed_receiver_slot_after_restore_prevents_claiming_success() {
    let mut verified = 0;
    let error = timed_out_rgb_takeover()
        .set_host_mode(
            true,
            None,
            &mut LightingSoftwareIds::default(),
            |id, _| {
                Ok(mock_device(
                    vec![
                        (0, 0, vec![0x80, 0x71], vec![6, 0, 4]),
                        (6, 5, vec![0], vec![0, 1, 0]),
                        (6, 5, vec![1, 0, 0], vec![1, 0, 0]),
                        (6, 5, vec![0], vec![0, 0, 0]),
                    ],
                    id,
                    None,
                    true,
                    None,
                ))
            },
            |_| {
                verified += 1;
                if verified < 3 {
                    Ok(())
                } else {
                    Err(Error::Unavailable(
                        "Receiver slot changed after readback".into(),
                    ))
                }
            },
        )
        .unwrap_err()
        .to_string();
    assert!(error.contains("Could not confirm restoration"));
    assert!(error.contains("Receiver slot changed after readback"));
}

#[test]
fn version_zero_led_control_is_rejected_before_any_mode_setter() {
    let d = device(vec![
        (0, 0, vec![0x80, 0x71], vec![0, 0, 0]),
        (0, 0, vec![0x80, 0x70], vec![6, 0, 0]),
    ]);
    assert!(
        d.set_host_mode(
            true,
            None,
            &mut LightingSoftwareIds::default(),
            |_, _| panic!("there were no writes"),
            |_| Ok(())
        )
        .is_err()
    );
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
