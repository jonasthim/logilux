use ghub_linux::devices::centurion::*;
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
