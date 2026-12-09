use logilux::camera::frame::{
    Direction, HEADER_BYTES, MAX_ERROR_BYTES, PreviewPacket, RgbFrame, read_packet, write_packet,
};
use std::io::{Cursor, Read};
use uuid::Uuid;
fn id() -> Uuid {
    Uuid::from_u128(42)
}
fn encoded(packet: &PreviewPacket) -> Vec<u8> {
    let mut bytes = Vec::new();
    write_packet(&mut bytes, packet).unwrap();
    bytes
}
fn frame(sequence: u64) -> PreviewPacket {
    PreviewPacket::Frame(RgbFrame::new(id(), sequence, 2, 2, (0..12).collect()).unwrap())
}
#[test]
fn rgb_roundtrip_keeps_session_pixels_and_monotonic_sequence() {
    let mut bytes = encoded(&frame(1));
    bytes.extend(encoded(&frame(3)));
    let mut input = Cursor::new(bytes);
    let mut sequence = 0;
    for expected in [1, 3] {
        let PreviewPacket::Frame(actual) =
            read_packet(&mut input, id(), Direction::ToConsumer, &mut sequence).unwrap()
        else {
            panic!("Expected frame")
        };
        assert_eq!((actual.width, actual.height), (2, 2));
        assert_eq!(actual.rgb, (0..12).collect::<Vec<_>>());
        assert_eq!(actual.session_id, id());
        assert_eq!(actual.sequence, expected);
        assert_eq!(sequence, expected);
    }
}
#[test]
fn control_and_utf8_error_packets_roundtrip_only_in_their_direction() {
    for (packet, direction) in [
        (PreviewPacket::Hello(id()), Direction::ToProducer),
        (PreviewPacket::Stop(id()), Direction::ToProducer),
        (PreviewPacket::Stopped(id()), Direction::ToConsumer),
        (
            PreviewPacket::Error {
                session_id: id(),
                message: "Caméra unavailable".into(),
            },
            Direction::ToConsumer,
        ),
    ] {
        let bytes = encoded(&packet);
        let mut seq = 0;
        assert_eq!(
            read_packet(&mut Cursor::new(bytes.clone()), id(), direction, &mut seq).unwrap(),
            packet
        );
        let wrong = if direction == Direction::ToProducer {
            Direction::ToConsumer
        } else {
            Direction::ToProducer
        };
        assert!(read_packet(&mut Cursor::new(bytes), id(), wrong, &mut seq).is_err());
    }
}
#[test]
fn malformed_headers_are_rejected_before_reading_any_payload() {
    struct HeaderOnly(Cursor<Vec<u8>>);
    impl Read for HeaderOnly {
        fn read(&mut self, out: &mut [u8]) -> std::io::Result<usize> {
            assert!(
                (self.0.position() as usize) < HEADER_BYTES,
                "Invalid header requested payload bytes"
            );
            self.0.read(out)
        }
    }
    let good = encoded(&frame(1));
    let mut bads = Vec::new();
    for (offset, bytes) in [
        (0, b"WRNG".as_slice()),
        (4, &99u16.to_le_bytes()),
        (6, &99u16.to_le_bytes()),
        (8, &[0; 16]),
        (32, &0u32.to_le_bytes()),
        (32, &u32::MAX.to_le_bytes()),
        (36, &u32::MAX.to_le_bytes()),
        (40, &u32::MAX.to_le_bytes()),
        (40, &11u32.to_le_bytes()),
    ] {
        let mut bad = good[..HEADER_BYTES].to_vec();
        bad[offset..offset + bytes.len()].copy_from_slice(bytes);
        bads.push(bad);
    }
    for bad in bads {
        let mut seq = 0;
        assert!(
            read_packet(
                &mut HeaderOnly(Cursor::new(bad)),
                id(),
                Direction::ToConsumer,
                &mut seq
            )
            .is_err()
        );
        assert_eq!(seq, 0);
    }
    let mut seq = 0;
    assert!(
        read_packet(
            &mut HeaderOnly(Cursor::new(good[..HEADER_BYTES].to_vec())),
            Uuid::from_u128(43),
            Direction::ToConsumer,
            &mut seq
        )
        .is_err()
    );
    assert!(
        read_packet(
            &mut HeaderOnly(Cursor::new(good[..HEADER_BYTES].to_vec())),
            id(),
            Direction::ToProducer,
            &mut seq
        )
        .is_err()
    );
}
#[test]
fn duplicate_sequence_and_truncated_packets_never_confirm_a_frame() {
    let data = encoded(&frame(1));
    let mut seq = 1;
    assert!(
        read_packet(
            &mut Cursor::new(data.clone()),
            id(),
            Direction::ToConsumer,
            &mut seq
        )
        .is_err()
    );
    for length in [0, HEADER_BYTES - 1, HEADER_BYTES, data.len() - 1] {
        let mut seq = 0;
        assert!(
            read_packet(
                &mut Cursor::new(&data[..length]),
                id(),
                Direction::ToConsumer,
                &mut seq
            )
            .is_err()
        );
        assert_eq!(seq, 0);
    }
}
#[test]
fn invalid_rgb_and_error_payloads_never_write_a_partial_header() {
    for packet in [
        PreviewPacket::Frame(RgbFrame {
            session_id: id(),
            sequence: 1,
            width: 1921,
            height: 1,
            rgb: vec![],
        }),
        PreviewPacket::Frame(RgbFrame {
            session_id: id(),
            sequence: 0,
            width: 2,
            height: 2,
            rgb: vec![0; 12],
        }),
        PreviewPacket::Frame(RgbFrame {
            session_id: id(),
            sequence: 1,
            width: 2,
            height: 2,
            rgb: vec![0; 11],
        }),
        PreviewPacket::Hello(Uuid::nil()),
        PreviewPacket::Error {
            session_id: id(),
            message: "x".repeat(MAX_ERROR_BYTES + 1),
        },
    ] {
        let mut bytes = Vec::new();
        assert!(write_packet(&mut bytes, &packet).is_err());
        assert!(bytes.is_empty());
    }
    assert!(RgbFrame::new(id(), 1, u32::MAX, u32::MAX, vec![]).is_err());
    let mut invalid_utf8 = encoded(&PreviewPacket::Error {
        session_id: id(),
        message: "ok".into(),
    });
    invalid_utf8[HEADER_BYTES] = 255;
    assert!(
        read_packet(
            &mut Cursor::new(invalid_utf8),
            id(),
            Direction::ToConsumer,
            &mut 0
        )
        .is_err()
    );
    let mut bad_control = encoded(&PreviewPacket::Stop(id()));
    bad_control[32..36].copy_from_slice(&1u32.to_le_bytes());
    assert!(
        read_packet(
            &mut Cursor::new(bad_control),
            id(),
            Direction::ToProducer,
            &mut 0
        )
        .is_err()
    );
}
