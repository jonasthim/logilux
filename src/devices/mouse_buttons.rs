//! HID++ 0x8110 physical mouse-button notifications without changing button maps.
use super::{
    hidpp::{Feature, Hidpp, malformed},
    transport::Transport,
};
use crate::error::{Error, Result};
use serde::{Deserialize, Serialize};
use std::time::{Duration, Instant};

const MOUSE_BUTTON_SPY: u16 = 0x8110;

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct MouseButtonEvent {
    /// One-based physical slot from the feature's bitmap.
    pub button: u8,
    pub pressed: bool,
}

/// One independent reader with the reported physical button count.
pub struct MouseButtonEvents<T: Transport> {
    client: Hidpp<T>,
    feature_index: u8,
    supported: u16,
    held: u16,
}

impl<T: Transport> Hidpp<T> {
    fn mouse_button_feature(&mut self) -> Result<Feature> {
        let feature = self.feature(MOUSE_BUTTON_SPY)?.ok_or_else(|| {
            Error::Unavailable("The mouse does not advertise physical button notifications".into())
        })?;
        if feature.version != 0 {
            return Err(Error::Unavailable(
                "Unsupported mouse-button feature version".into(),
            ));
        }
        if !self.reports.long && !self.reports.very_long {
            return Err(Error::Unavailable(
                "The mouse endpoint cannot carry button notifications".into(),
            ));
        }
        Ok(feature)
    }

    /// Start or stop the version-zero spy. These operations do not write the
    /// button mapping or change onboard/host mode. The caller owns cleanup.
    pub fn set_mouse_button_spy(
        &mut self,
        enabled: bool,
        mut verify: impl FnMut(&mut Self) -> Result<()>,
        before_set: impl FnOnce() -> Result<()>,
    ) -> Result<()> {
        let feature = self.mouse_button_feature()?;
        verify(self)?;
        before_set()?;
        verify(self)?;
        self.request(feature.index, if enabled { 1 } else { 2 }, &[])?;
        verify(self)
    }

    /// Read the feature index and button count before activating the spy. The
    /// passive reader yields the command lock and performs no setting writes.
    pub fn into_mouse_button_events(mut self) -> Result<MouseButtonEvents<T>> {
        let feature_index = self.mouse_button_feature()?.index;
        let count = self.request(feature_index, 0, &[])?[0];
        if !(1..=16).contains(&count) {
            return Err(malformed("Invalid physical mouse button count"));
        }
        let supported = u16::MAX >> (16 - count);
        self.transport.release_command_lock()?;
        Ok(MouseButtonEvents {
            client: self,
            feature_index,
            supported,
            held: 0,
        })
    }
}

impl<T: Transport> MouseButtonEvents<T> {
    pub fn receive(&mut self, timeout: Duration) -> Result<Vec<MouseButtonEvent>> {
        let deadline = Instant::now() + timeout;
        loop {
            let remaining = deadline.saturating_duration_since(Instant::now());
            if remaining.is_zero() {
                return Err(Error::Timeout);
            }
            let report = self.client.transport.receive(remaining)?;
            if let Some(events) = self.events(&report)? {
                return Ok(events);
            }
        }
    }

    fn events(&mut self, report: &[u8]) -> Result<Option<Vec<MouseButtonEvent>>> {
        let [id, endpoint, feature, 0, ..] = *report else {
            return Ok(None);
        };
        let matches_endpoint = endpoint == self.client.device
            || (self.client.bluetooth && self.client.device == 255 && endpoint == 0);
        if !matches_endpoint || feature != self.feature_index {
            return Ok(None);
        }
        let expected = match id {
            0x11 if self.client.reports.long => 20,
            0x12 if self.client.reports.very_long => 64,
            _ => return Ok(None),
        };
        if report.len() != expected {
            return Err(malformed("Incomplete mouse-button notification"));
        }
        let current = u16::from_be_bytes([report[4], report[5]]);
        if current & !self.supported != 0 {
            return Err(malformed(
                "Mouse-button notification exceeds the advertised count",
            ));
        }
        let released = self.held & !current;
        let pressed = current & !self.held;
        self.held = current;
        Ok(Some(
            [(released, false), (pressed, true)]
                .into_iter()
                .flat_map(|(mask, pressed)| {
                    (0..16)
                        .filter(move |bit| (mask >> bit) & 1 != 0)
                        .map(move |bit| MouseButtonEvent {
                            button: bit + 1,
                            pressed,
                        })
                })
                .collect(),
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::devices::hidpp::ReportSupport;
    use std::{cell::RefCell, collections::VecDeque, rc::Rc};

    struct State {
        count: u8,
        reports: VecDeque<Vec<u8>>,
        requests: Vec<(u8, u8)>,
        unlocked: bool,
    }
    struct Fixture(Rc<RefCell<State>>);
    impl Transport for Fixture {
        fn send(&mut self, frame: &[u8]) -> Result<()> {
            let function = frame[3] >> 4;
            let mut state = self.0.borrow_mut();
            let payload = match (frame[2], function) {
                (0, 1) => vec![2, 0, frame[6]],
                (0, 0) => {
                    assert_eq!(&frame[4..6], &MOUSE_BUTTON_SPY.to_be_bytes());
                    vec![13, 0, 0]
                }
                (13, 0) => vec![state.count],
                (13, 1 | 2) => vec![],
                _ => panic!("Unexpected request, including button-map changes"),
            };
            state.requests.push((frame[2], function));
            let mut reply = frame[..4].to_vec();
            reply.extend(payload);
            reply.resize(frame.len(), 0);
            state.reports.push_back(reply);
            Ok(())
        }
        fn receive(&mut self, _: Duration) -> Result<Vec<u8>> {
            self.0
                .borrow_mut()
                .reports
                .pop_front()
                .ok_or(Error::Timeout)
        }
        fn release_command_lock(&mut self) -> Result<()> {
            self.0.borrow_mut().unlocked = true;
            Ok(())
        }
    }
    fn connect(count: u8) -> (Rc<RefCell<State>>, Hidpp<Fixture>) {
        let state = Rc::new(RefCell::new(State {
            count,
            reports: VecDeque::new(),
            requests: Vec::new(),
            unlocked: false,
        }));
        let client = Hidpp::connect(
            Fixture(state.clone()),
            2,
            ReportSupport {
                short: true,
                long: true,
                very_long: true,
            },
        )
        .unwrap();
        (state, client)
    }
    fn frame(endpoint: u8, mask: u16) -> Vec<u8> {
        let mut frame = vec![0; 20];
        frame[..4].copy_from_slice(&[0x11, endpoint, 13, 0]);
        frame[4..6].copy_from_slice(&mask.to_be_bytes());
        frame
    }
    fn event(button: u8, pressed: bool) -> MouseButtonEvent {
        MouseButtonEvent { button, pressed }
    }

    #[test]
    fn mouse_spy_reads_count_and_ordered_big_endian_edges() {
        let (state, client) = connect(11);
        let mut reader = client.into_mouse_button_events().unwrap();
        assert!(state.borrow().unlocked);
        assert_eq!(state.borrow().requests, [(0, 1), (0, 0), (13, 0)]);
        for (frame, expected) in [
            (frame(2, 0x0401), vec![event(1, true), event(11, true)]),
            (frame(2, 0x0401), vec![]),
            (
                frame(2, 0x0006),
                vec![
                    event(1, false),
                    event(11, false),
                    event(2, true),
                    event(3, true),
                ],
            ),
            (frame(2, 0), vec![event(2, false), event(3, false)]),
        ] {
            state.borrow_mut().reports.push_back(frame);
            assert_eq!(reader.receive(Duration::from_secs(1)).unwrap(), expected);
        }
        state
            .borrow_mut()
            .reports
            .extend([frame(1, 1), frame(2, 0x0800)]);
        assert!(matches!(
            reader.receive(Duration::from_secs(1)),
            Err(Error::Protocol(_))
        ));
        let mut truncated = frame(2, 1);
        truncated.truncate(6);
        state.borrow_mut().reports.push_back(truncated);
        assert!(matches!(
            reader.receive(Duration::from_secs(1)),
            Err(Error::Protocol(_))
        ));
        for count in [0, 17] {
            let (_, client) = connect(count);
            assert!(matches!(
                client.into_mouse_button_events(),
                Err(Error::Protocol(_))
            ));
        }
    }

    #[test]
    fn spy_start_and_stop_never_change_button_mapping() {
        let (state, mut client) = connect(16);
        client
            .set_mouse_button_spy(true, |_| Ok(()), || Ok(()))
            .unwrap();
        client
            .set_mouse_button_spy(false, |_| Ok(()), || Ok(()))
            .unwrap();
        assert_eq!(
            state.borrow().requests,
            [(0, 1), (0, 0), (13, 1), (0, 0), (13, 2)]
        );
    }
}
