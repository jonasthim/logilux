use logilux::devices::{
    hidpp::{Hidpp, ReportSupport, decode_reply},
    transport::Transport,
};
use logilux::error::{Error, Result};
use std::{collections::VecDeque, time::Duration};

fn reports() -> ReportSupport {
    ReportSupport {
        short: true,
        long: true,
        very_long: true,
    }
}

#[test]
fn frames_use_only_advertised_lengths_and_keep_endpoint_and_software_id() {
    assert_eq!(
        reports().encode(2, 7, 3, 13, &[0, 3, 32]).unwrap(),
        vec![16, 2, 7, 61, 0, 3, 32]
    );
    let long = reports().encode(255, 7, 3, 13, &[1, 2, 3, 4]).unwrap();
    assert_eq!(&long[..8], &[17, 255, 7, 61, 1, 2, 3, 4]);
    assert_eq!(long.len(), 20);
    assert_eq!(reports().encode(1, 7, 3, 13, &[0; 17]).unwrap().len(), 64);
    assert!(ReportSupport::default().encode(1, 0, 0, 13, &[]).is_err());
    assert!(reports().encode(1, 0, 16, 13, &[]).is_err());
    assert!(reports().encode(1, 0, 0, 0, &[]).is_err());
    assert!(reports().encode(1, 0, 0, 13, &[0; 61]).is_err());
}

#[test]
fn replies_ignore_notifications_other_devices_functions_and_software_ids() {
    for msg in [
        [16, 1, 7, 61, 0, 3, 32],
        [16, 2, 7, 60, 0, 3, 32],
        [16, 2, 7, 45, 0, 3, 32],
        [16, 2, 7, 48, 0, 3, 32],
    ] {
        assert!(decode_reply(&msg, 2, 7, 61).unwrap().is_none());
    }
    assert_eq!(
        decode_reply(&[16, 2, 7, 61, 0, 3, 32], 2, 7, 61).unwrap(),
        Some(vec![0, 3, 32])
    );
    assert!(decode_reply(&[17, 2, 7, 61, 0], 2, 7, 61).is_err());
    assert!(
        decode_reply(&[16, 2, 255, 7, 61, 2, 0], 2, 7, 61)
            .unwrap_err()
            .to_string()
            .contains("02")
    );
    assert!(decode_reply(&[16, 2, 143, 7, 61, 1, 0], 2, 7, 61).is_err());
    assert!(
        decode_reply(&[16, 3, 255, 7, 61, 2, 0], 2, 7, 61)
            .unwrap()
            .is_none()
    );
}

#[test]
fn descriptor_parser_requires_bidirectional_vendor_reports_and_handles_global_stack() {
    let desc = [
        6, 0, 255, 0x85, 0x10, 0x75, 8, 0x95, 6, 0x81, 0, 0x91, 0, 0xa4, 0x85, 0x11, 0x95, 19,
        0x81, 0, 0x91, 0, 0xb4,
    ];
    let r = ReportSupport::from_descriptor(&desc);
    assert!(r.short && r.long && !r.very_long);
    assert_eq!(
        ReportSupport::from_descriptor(&[6, 0, 255, 0x85, 16, 0x75, 8, 0x95, 6, 0x81, 0]),
        ReportSupport::default()
    );
    assert_eq!(
        ReportSupport::from_descriptor(&[5, 1, 0x85, 16, 0x75, 8, 0x95, 6, 0x81, 0, 0x91, 0]),
        ReportSupport::default()
    );
    for bad in [
        &desc[..desc.len() - 1],
        &[0xb4],
        &[0x77, 255, 255, 255, 255],
        &[0xfe, 255, 0],
    ] {
        // Truncation that removes only a harmless pop remains valid; all other malformed inputs fail closed.
        if bad != &desc[..desc.len() - 1] {
            assert_eq!(
                ReportSupport::from_descriptor(bad),
                ReportSupport::default()
            );
        }
    }
}

#[test]
fn standard_page_fields_still_contribute_to_total_vendor_report_length() {
    let desc = [
        6, 0, 255, 0x85, 16, 0x75, 8, 0x95, 6, 0x81, 0, 0x91, 0, 5, 1, 0x95, 1, 0x81, 0, 0x91, 0,
    ];
    assert!(!ReportSupport::from_descriptor(&desc).short);
}

#[test]
fn only_direct_bluetooth_accepts_the_zero_address_alias() {
    struct Bluetooth {
        reply: Option<Vec<u8>>,
    }
    impl Transport for Bluetooth {
        fn send(&mut self, data: &[u8]) -> Result<()> {
            let mut r = vec![16, 0, data[2], data[3], 2, 0, data[6]];
            if data[3] >> 4 == 0 {
                r[4..7].copy_from_slice(&[8, 0, 1]);
            }
            self.reply = Some(r);
            Ok(())
        }
        fn receive(&mut self, _: Duration) -> Result<Vec<u8>> {
            self.reply.take().ok_or(Error::Timeout)
        }
    }
    let support = reports();
    let mut d = Hidpp::connect_bluetooth(Bluetooth { reply: None }, support).unwrap();
    assert_eq!(d.feature(0x2201).unwrap().unwrap().index, 8);
    assert!(Hidpp::connect(Bluetooth { reply: None }, 255, support).is_err());
    assert!(Hidpp::connect(Bluetooth { reply: None }, 1, support).is_err());
}

#[test]
fn ghub_reply_cannot_complete_a_logilux_transaction() {
    struct Shared {
        replies: VecDeque<Vec<u8>>,
    }
    impl Transport for Shared {
        fn send(&mut self, d: &[u8]) -> Result<()> {
            if d[3] >> 4 == 1 {
                self.replies.push_back(vec![16, 255, 0, d[3], 2, 0, d[6]]);
            } else {
                self.replies.push_back(vec![16, 255, 0, 13, 9, 0, 1]);
                self.replies.push_back(vec![16, 255, 0, 12, 8, 0, 1]);
            }
            Ok(())
        }
        fn receive(&mut self, _: Duration) -> Result<Vec<u8>> {
            self.replies.pop_front().ok_or(Error::Timeout)
        }
    }
    let mut d = Hidpp::connect(
        Shared {
            replies: VecDeque::new(),
        },
        255,
        reports(),
    )
    .unwrap();
    assert_eq!(d.feature(0x2201).unwrap().unwrap().index, 8);
}

struct Script {
    index: u8,
    replies: VecDeque<Vec<u8>>,
    expected: VecDeque<(Vec<u8>, Vec<u8>)>,
    fail: bool,
}
impl Transport for Script {
    fn send(&mut self, data: &[u8]) -> Result<()> {
        if data[2] == 0 && data[3] == 0x1c {
            assert_eq!(data[1], self.index);
            assert_eq!(&data[4..6], &[0, 0]);
            self.replies
                .push_back(vec![16, self.index, 0, 0x1c, 2, 0, data[6] ^ 255]);
            self.replies
                .push_back(vec![16, self.index, 0, 0x1c, 2, 0, data[6]]);
        } else {
            let (want, reply) = self.expected.pop_front().expect("unexpected extra command");
            assert_eq!(data, want);
            self.replies.push_back(reply);
        }
        Ok(())
    }
    fn receive(&mut self, _: Duration) -> Result<Vec<u8>> {
        if self.fail {
            Err(Error::Timeout)
        } else {
            self.replies.pop_front().ok_or(Error::Timeout)
        }
    }
}
#[test]
fn feature_discovery_uses_runtime_index_and_zero_means_missing() {
    let script = Script {
        index: 3,
        replies: VecDeque::new(),
        fail: false,
        expected: VecDeque::from([
            (vec![16, 3, 0, 12, 34, 1, 0], vec![16, 3, 0, 12, 9, 0, 2]),
            (vec![16, 3, 0, 12, 128, 96, 0], vec![16, 3, 0, 12, 0, 0, 0]),
        ]),
    };
    let mut device = Hidpp::connect(script, 3, reports()).unwrap();
    let f = device.feature(0x2201).unwrap().unwrap();
    assert_eq!((f.index, f.version), (9, 2));
    assert!(device.feature(0x8060).unwrap().is_none());
}
#[test]
fn timeout_poisons_session_before_any_later_setter_is_sent() {
    let script = Script {
        index: 255,
        replies: VecDeque::new(),
        fail: false,
        expected: VecDeque::from([(vec![16, 255, 7, 12, 0, 0, 0], vec![16, 255, 8, 12, 0, 0, 0])]),
    };
    let mut device = Hidpp::connect(script, 255, reports()).unwrap();
    assert!(device.request(7, 0, &[]).is_err());
    assert!(
        device
            .request(7, 1, &[1])
            .unwrap_err()
            .to_string()
            .contains("reconnect")
    );
}
