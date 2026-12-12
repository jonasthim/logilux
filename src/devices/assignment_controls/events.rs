//! Translate HID++ 0x1b04 pressed-state notifications into ordered edges.
use super::{Hidpp, REPROGRAMMABLE_CONTROLS, Transport, malformed};
use crate::error::{Error, Result};
use std::time::{Duration, Instant};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ButtonEvent {
    Pressed(u16),
    Released(u16),
}

/// A reader dedicated to unsolicited button reports from one HID++ endpoint.
pub struct ButtonEvents<T: Transport> {
    client: Hidpp<T>,
    feature_index: u8,
    held: [u16; 4],
}

impl<T: Transport> Hidpp<T> {
    /// Resolve the device-specific feature index before handing over the transport.
    ///
    /// The caller must open this reader before acquiring diversion for a control.
    /// This method reads the feature table and does not change reporting settings.
    pub fn into_button_events(mut self) -> Result<ButtonEvents<T>> {
        if !self.reports.long && !self.reports.very_long {
            return Err(Error::Unavailable(
                "This endpoint has no report that can carry button events".into(),
            ));
        }
        let feature = self.feature(REPROGRAMMABLE_CONTROLS)?.ok_or_else(|| {
            Error::Unavailable("The device did not advertise a button table".into())
        })?;
        self.transport.release_command_lock()?;
        Ok(ButtonEvents {
            client: self,
            feature_index: feature.index,
            held: [0; 4],
        })
    }
}

impl<T: Transport> ButtonEvents<T> {
    /// Wait for a complete pressed-state notification. Repeated states emit no edges.
    pub fn receive(&mut self, timeout: Duration) -> Result<Vec<ButtonEvent>> {
        let deadline = Instant::now() + timeout;
        loop {
            let remaining = deadline.saturating_duration_since(Instant::now());
            if remaining.is_zero() {
                return Err(Error::Timeout);
            }
            let report = self.client.transport.receive(remaining)?;
            if let Some(pressed) = self.pressed_state(&report)? {
                let releases = self
                    .held
                    .into_iter()
                    .filter(|id| *id != 0 && !pressed.contains(id))
                    .map(ButtonEvent::Released);
                let presses = pressed
                    .into_iter()
                    .filter(|id| *id != 0 && !self.held.contains(id))
                    .map(ButtonEvent::Pressed);
                let events = releases.chain(presses).collect();
                self.held = pressed;
                return Ok(events);
            }
        }
    }

    /// Clear the last held state so actions can be released once on teardown.
    pub fn release_held(&mut self) -> Vec<ButtonEvent> {
        std::mem::take(&mut self.held)
            .into_iter()
            .filter(|id| *id != 0)
            .map(ButtonEvent::Released)
            .collect()
    }

    fn pressed_state(&self, report: &[u8]) -> Result<Option<[u16; 4]>> {
        let [id, endpoint, feature, 0, ..] = *report else {
            return Ok(None);
        };
        let matching_endpoint = endpoint == self.client.device
            || (self.client.bluetooth && self.client.device == 255 && endpoint == 0);
        if !matching_endpoint || feature != self.feature_index {
            return Ok(None);
        }
        let length = match id {
            0x11 if self.client.reports.long => 20,
            0x12 if self.client.reports.very_long => 64,
            _ => return Ok(None),
        };
        if report.len() != length {
            return Err(malformed("Incomplete HID++ pressed button report"));
        }

        let mut pressed = [0; 4];
        let mut found_padding = false;
        for (index, pair) in report[4..12].as_chunks::<2>().0.iter().enumerate() {
            let id = u16::from_be_bytes(*pair);
            if id != 0 && (found_padding || pressed[..index].contains(&id)) {
                return Err(malformed("Invalid HID++ pressed button list"));
            }
            found_padding |= id == 0;
            pressed[index] = id;
        }
        Ok(Some(pressed))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::devices::hidpp::ReportSupport;
    use std::collections::VecDeque;

    const TIMEOUT: Duration = Duration::from_secs(1);

    #[derive(Default)]
    struct Fixture(VecDeque<Vec<u8>>);

    impl Transport for Fixture {
        fn send(&mut self, report: &[u8]) -> Result<()> {
            let mut reply = report.to_vec();
            match report[3] >> 4 {
                1 => reply[4..6].copy_from_slice(&[2, 0]),
                0 => {
                    assert_eq!(&report[4..6], &REPROGRAMMABLE_CONTROLS.to_be_bytes());
                    reply[4..7].copy_from_slice(&[7, 0, 2]);
                }
                _ => panic!("unexpected write"),
            }
            self.0.push_back(reply);
            Ok(())
        }

        fn receive(&mut self, _: Duration) -> Result<Vec<u8>> {
            self.0.pop_front().ok_or(Error::Timeout)
        }
    }

    fn events(endpoint: u8, bluetooth: bool) -> ButtonEvents<Fixture> {
        Hidpp::connect_bus(
            Fixture::default(),
            endpoint,
            ReportSupport {
                long: true,
                very_long: true,
                short: false,
            },
            bluetooth,
            None,
        )
        .unwrap()
        .into_button_events()
        .unwrap()
    }

    fn frame(endpoint: u8, keys: &[u16]) -> Vec<u8> {
        let mut report = vec![0; 20];
        report[..4].copy_from_slice(&[0x11, endpoint, 7, 0]);
        for (destination, id) in report[4..12].as_chunks_mut::<2>().0.iter_mut().zip(keys) {
            *destination = id.to_be_bytes();
        }
        report
    }

    #[test]
    fn edges_follow_membership_not_slot_position() {
        let mut events = events(2, false);
        for (keys, expected) in [
            (
                &[0x56, 0x53][..],
                vec![ButtonEvent::Pressed(0x56), ButtonEvent::Pressed(0x53)],
            ),
            (&[0x53, 0x56][..], vec![]),
            (&[0x56][..], vec![ButtonEvent::Released(0x53)]),
            (
                &[0x52][..],
                vec![ButtonEvent::Released(0x56), ButtonEvent::Pressed(0x52)],
            ),
            (&[][..], vec![ButtonEvent::Released(0x52)]),
        ] {
            events.client.transport.0.push_back(frame(2, keys));
            assert_eq!(events.receive(TIMEOUT).unwrap(), expected);
        }
    }

    #[test]
    fn ignores_matching_replies_and_other_endpoints_and_features() {
        let mut events = events(2, false);
        let mut command_reply = frame(2, &[0x51]);
        command_reply[3] = 0x2c;
        let mut motion = frame(2, &[]);
        motion[3] = 0x10;
        let mut other_feature = frame(2, &[]);
        other_feature[2] = 8;
        let mut report = frame(2, &[0x1234]);
        report[0] = 0x12;
        report.resize(64, 0);
        events.client.transport.0.extend([
            frame(3, &[0x51]),
            frame(0, &[0x52]),
            command_reply,
            motion,
            other_feature,
            report,
        ]);
        assert_eq!(
            events.receive(TIMEOUT).unwrap(),
            [ButtonEvent::Pressed(0x1234)]
        );
    }

    #[test]
    fn malformed_matching_reports_leave_held_state_unchanged() {
        let mut events = events(255, true);
        let mut short = frame(0, &[]);
        short.truncate(12);
        events.client.transport.0.extend([
            frame(0, &[0x53]),
            short,
            frame(0, &[0x53, 0x53]),
            frame(0, &[0x53, 0, 0x56]),
            frame(0, &[]),
        ]);
        assert_eq!(
            events.receive(TIMEOUT).unwrap(),
            [ButtonEvent::Pressed(0x53)]
        );
        for _ in 0..3 {
            assert!(matches!(events.receive(TIMEOUT), Err(Error::Protocol(_))));
        }
        assert_eq!(
            events.receive(TIMEOUT).unwrap(),
            [ButtonEvent::Released(0x53)]
        );
        assert!(matches!(events.receive(TIMEOUT), Err(Error::Timeout)));
    }
}
