use logilux::devices::centurion::*;
use logilux::devices::transport::Transport;
use logilux::error::{Error, Result};
use std::{collections::VecDeque, time::Duration};
fn bytes(text: &str) -> Vec<u8> {
    text.split_whitespace()
        .map(|s| u8::from_str_radix(s, 16).unwrap())
        .collect()
}
fn bands(gains: [i8; 5]) -> [EqBand; 5] {
    let frequencies = [80, 240, 750, 2200, 6600];
    std::array::from_fn(|i| EqBand {
        frequency: frequencies[i],
        gain: gains[i],
        q: 2,
    })
}
#[test]
fn flat_eq_matches_two_reference_implementations() {
    let actual = eq_parameters(&bands([0; 5])).unwrap();
    assert_eq!(actual, bytes(include_str!("fixtures/eq-flat-params.hex")));
}
#[test]
fn nonflat_eq_and_all_five_frames_match_reference_vectors() {
    let actual = eq_parameters(&bands([-1, -1, 4, 3, 2])).unwrap();
    assert_eq!(
        actual,
        bytes(include_str!("fixtures/eq-shooter-params.hex"))
    );
    let frames = encode_bridge(3, 9, 2, 0x0d, &actual).unwrap();
    let joined: Vec<u8> = frames.into_iter().flatten().collect();
    assert_eq!(
        joined,
        bytes(include_str!("fixtures/eq-shooter-fragments.hex"))
    );
}
#[test]
fn equalizer_rejects_out_of_range_gain_and_frequency() {
    let mut b = bands([0; 5]);
    b[0].gain = 13;
    assert!(eq_parameters(&b).is_err());
    b[0].gain = 0;
    b[0].frequency = 0;
    assert!(eq_parameters(&b).is_err());
}

#[test]
fn actual_getter_keeps_frequency_q_and_accepts_non_echo_prefix() {
    let reply = bytes("80 05 00 50 07 02 00 f0 04 02 02 ee 00 02 08 98 03 02 19 c8 06 02");
    let parsed = parse_eq_bands(&reply).unwrap();
    assert_eq!(parsed, bands([7, 4, 0, 3, 6]));
    assert!(parse_eq_bands(&reply[..21]).is_err());
    let mut invalid = reply;
    invalid[1] = 6;
    assert!(parse_eq_bands(&invalid).is_err());
}

#[test]
fn live_eq_getter_uses_the_vendor_read_selector() {
    struct Receiver {
        requests: VecDeque<Vec<u8>>,
        replies: VecDeque<Vec<u8>>,
    }
    impl Transport for Receiver {
        fn send(&mut self, actual: &[u8]) -> Result<()> {
            let mut expected = self.requests.pop_front().expect("unexpected EQ command");
            expected.resize(64, 0);
            assert_eq!(actual, expected);
            Ok(())
        }
        fn receive(&mut self, _: Duration) -> Result<Vec<u8>> {
            self.replies.pop_front().ok_or(Error::Timeout)
        }
    }

    let mut device = Centurion::connect(Receiver {
        requests: [
            "51 05 00 00 0d 00 03",
            "51 0a 00 03 1d 00 05 00 00 0d 06 36",
            "51 08 00 03 1d 00 03 00 09 0d",
            "51 09 00 03 1d 00 04 00 09 1d 80",
        ]
        .into_iter()
        .map(bytes)
        .collect(),
        replies: [
            "51 06 00 00 0d 03 00 01",
            "51 0b 00 03 10 00 06 00 00 0d 09 00 01",
            "51 0e 00 03 10 00 09 00 09 0d 80 18 f4 0c 05 00",
            "51 1e 00 03 10 00 19 00 09 1d 00 05 00 50 07 02 00 f0 04 02 02 ee 00 02 08 98 03 02 19 c8 06 02",
        ]
        .into_iter()
        .map(bytes)
        .collect(),
    })
    .unwrap();
    assert_eq!(device.equalizer().unwrap(), bands([7, 4, 0, 3, 6]));
}
