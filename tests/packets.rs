use logilux::{
    devices::{centurion::*, transport::Transport},
    error::{Error, Result},
};
use std::{cell::Cell, collections::VecDeque, time::Duration};

struct ScriptedReceiver<'a> {
    requests: VecDeque<Vec<u8>>,
    responses: VecDeque<Vec<u8>>,
    writes: &'a Cell<usize>,
}

impl Transport for ScriptedReceiver<'_> {
    fn send(&mut self, frame: &[u8]) -> Result<()> {
        let mut expected = self.requests.pop_front().expect("unexpected HID request");
        expected.resize(64, 0);
        assert_eq!(frame, expected);
        self.writes.set(self.writes.get() + 1);
        Ok(())
    }
    fn receive(&mut self, _: Duration) -> Result<Vec<u8>> {
        self.responses.pop_front().ok_or(Error::Timeout)
    }
}
#[test]
fn battery_query_matches_independent_reference_vector() {
    let frames = encode_bridge(3, 2, 0, 1, &[]).unwrap();
    assert_eq!(frames.len(), 1);
    assert_eq!(&frames[0][..10], &[0x51, 8, 0, 3, 0x11, 0, 3, 0, 2, 1]);
    assert!(frames[0][10..].iter().all(|b| *b == 0));
}
#[test]
fn long_equalizer_message_fragments_without_truncating_data() {
    let params: Vec<u8> = (0..253).map(|i| i as u8).collect();
    let frames = encode_bridge(3, 7, 2, 1, &params).unwrap();
    assert_eq!(frames.len(), 5);
    assert_eq!(&frames[0][..10], &[0x51, 61, 1, 3, 0x11, 1, 0, 0, 7, 0x21]);
    assert_eq!(frames[1][2], 3);
    assert_eq!(frames[4][2], 8);
    let mut inner = frames[0][7..63].to_vec();
    for (i, f) in frames.iter().enumerate().skip(1) {
        let length = f[1] as usize - 1;
        assert_eq!(f[2] >> 1, i as u8);
        inner.extend_from_slice(&f[3..3 + length]);
    }
    assert_eq!(&inner[..3], &[0, 7, 0x21]);
    assert_eq!(&inner[3..], params.as_slice());
}
#[test]
fn bridge_ack_is_not_a_completed_setting() {
    let mut r = [0; 64];
    r[..5].copy_from_slice(&[0x51, 3, 0, 3, 0x11]);
    assert_eq!(parse_bridge(&r, 3, 2, 1).unwrap(), None);
}
#[test]
fn receiver_rejection_requires_the_current_bridge_and_send_function() {
    // Outer rejection from the retained PRO X 2 reference, which uses software ID 1.
    let rejection = [0x51, 5, 0, 0xff, 3, 0x11, 0x0b];
    assert_eq!(parse_bridge(&rejection, 4, 9, 0x21).unwrap(), None);
    assert_eq!(parse_bridge(&rejection, 3, 9, 0x2d).unwrap(), None);
    let mut different_function = rejection;
    different_function[5] = 0x21;
    assert_eq!(parse_bridge(&different_function, 3, 9, 0x21).unwrap(), None);
    assert!(matches!(
        parse_bridge(&rejection, 3, 9, 0x21),
        Err(logilux::error::Error::Protocol(message))
            if message == "Receiver rejected the Centurion bridge request (error 0b)"
    ));
}
#[test]
fn rejected_bridge_request_reports_offline_only_after_confirmed_status() {
    for (status, disconnected) in [
        (vec![0x51, 8, 0, 3, 0x0d, 3, 0x7a, 0, 0, 1], true),
        (vec![0x51, 8, 0, 3, 0x0d, 3, 0x7a, 0, 1, 1], false),
        (vec![0x51, 4, 0, 3, 0x0d, 3], false),
        (vec![], false),
    ] {
        let mut responses = VecDeque::from([
            vec![0x51, 6, 0, 0, 0x0d, 3, 0, 1],
            vec![0x51, 5, 0, 0xff, 3, 0x1d, 0x0b],
        ]);
        if !status.is_empty() {
            responses.push_back(status);
        }
        let writes = Cell::new(0);
        let mut receiver = Centurion::connect(ScriptedReceiver {
            requests: VecDeque::from([
                vec![0x51, 5, 0, 0, 0x0d, 0, 3],
                vec![0x51, 10, 0, 3, 0x1d, 0, 5, 0, 0, 0x0d, 6, 0x36],
                vec![0x51, 3, 0, 3, 0x0d],
            ]),
            responses,
            writes: &writes,
        })
        .unwrap();
        let error = receiver.feature(0x0636).unwrap_err();
        if disconnected {
            assert!(matches!(error, Error::HeadsetOffline));
        } else {
            assert!(matches!(error, Error::Protocol(ref message) if message.contains("error 0b")));
        }
        assert!(
            receiver.feature(0x0636).is_err(),
            "session must require reopening"
        );
        assert_eq!(writes.get(), 3);
    }
}
#[test]
fn headset_state_propagates_confirmed_disconnect_during_optional_reads() {
    let getter =
        |index, params: &[u8]| encode_bridge(3, index, 0, 0x0d, params).unwrap()[0].to_vec();
    let reply = |index, data: &[u8]| {
        let mut frame = vec![
            0x51,
            8 + data.len() as u8,
            0,
            3,
            0x10,
            0,
            3 + data.len() as u8,
            0,
            index,
            0x0d,
        ];
        frame.extend(data);
        frame
    };
    let optional = [
        (0x0604u16, &[1, 0, 40][..]),
        (0x0108, &[15][..]),
        (0x0636, &[][..]),
    ];
    for unavailable in 0..optional.len() {
        let mut requests = VecDeque::from([
            vec![0x51, 5, 0, 0, 0x0d, 0, 3],
            getter(0, &[1, 4]),
            getter(2, &[]),
        ]);
        let mut responses = VecDeque::from([
            vec![0x51, 6, 0, 0, 0x0d, 3, 0, 1],
            reply(0, &[2, 0, 1]),
            reply(2, &[68, 0, 0]),
        ]);
        for (offset, (feature, data)) in optional[..=unavailable].iter().enumerate() {
            let index = 3 + offset as u8;
            requests.push_back(getter(0, &feature.to_be_bytes()));
            responses.push_back(reply(0, &[index, 0, 1]));
            requests.push_back(getter(index, &[]));
            if offset == unavailable {
                responses.push_back(vec![0x51, 5, 0, 0xff, 3, 0x1d, 0x0b]);
                requests.push_back(vec![0x51, 3, 0, 3, 0x0d]);
                responses.push_back(vec![0x51, 8, 0, 3, 0x0d, 3, 0x7a, 0, 0, 1]);
            } else {
                responses.push_back(reply(index, data));
            }
        }
        let expected_writes = requests.len();
        let writes = Cell::new(0);
        let mut receiver = Centurion::connect(ScriptedReceiver {
            requests,
            responses,
            writes: &writes,
        })
        .unwrap();
        assert!(
            matches!(receiver.state(), Err(Error::HeadsetOffline)),
            "optional getter {unavailable}"
        );
        assert_eq!(writes.get(), expected_writes);
    }
}
#[test]
fn bridge_reply_requires_exact_function_and_software_id() {
    let mut r = [0; 64];
    r[..13].copy_from_slice(&[0x51, 11, 0, 3, 0x10, 0, 6, 0, 2, 0x11, 47, 50, 0]);
    assert_eq!(parse_bridge(&r, 3, 2, 1).unwrap(), None);
    r[9] = 1;
    assert_eq!(parse_bridge(&r, 3, 2, 1).unwrap(), Some(vec![47, 50, 0]));
}
#[test]
fn truncated_bridge_reply_is_rejected() {
    assert!(parse_bridge(&[0x51, 20, 0, 3, 0x10], 3, 2, 1).is_err());
}
#[test]
fn correlated_device_error_is_not_acknowledged_as_success() {
    let mut r = [0; 64];
    r[..12].copy_from_slice(&[0x51, 10, 0, 3, 0x10, 0, 5, 0, 0xff, 2, 1, 7]);
    assert!(parse_bridge(&r, 3, 2, 1).is_err());
}
#[test]
fn oversized_bridge_payload_is_rejected() {
    assert!(encode_bridge(3, 2, 0, 1, &vec![0; 4093]).is_err());
}

#[test]
fn timed_out_session_never_sends_a_followup_command() {
    use logilux::{
        devices::transport::Transport,
        error::{Error, Result},
    };
    use std::{
        sync::{Arc, Mutex},
        time::Duration,
    };
    struct Fake {
        writes: Arc<Mutex<usize>>,
        first: bool,
    }
    impl Transport for Fake {
        fn send(&mut self, _: &[u8]) -> Result<()> {
            *self.writes.lock().unwrap() += 1;
            Ok(())
        }
        fn receive(&mut self, _: Duration) -> Result<Vec<u8>> {
            if self.first {
                self.first = false;
                Ok(vec![0x51, 6, 0, 0, 0x0d, 3, 0, 1])
            } else {
                Err(Error::Timeout)
            }
        }
    }
    let writes = Arc::new(Mutex::new(0));
    let mut device = Centurion::connect(Fake {
        writes: writes.clone(),
        first: true,
    })
    .unwrap();
    assert!(device.feature(0x0604).is_err());
    let before = *writes.lock().unwrap();
    assert!(device.feature(0x0108).is_err());
    assert_eq!(
        *writes.lock().unwrap(),
        before,
        "a late reply could match the next request"
    );
}
