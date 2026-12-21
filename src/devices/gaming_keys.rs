//! HID++ gaming-key reports from explicitly selected keyboards.
use super::{
    hidpp::{Feature, Hidpp, malformed},
    transport::Transport,
};
use crate::error::{Error, Result};
use serde::{Deserialize, Serialize};
use std::time::{Duration, Instant};

const GKEY: u16 = 0x8010;
const MKEYS: u16 = 0x8020;

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub enum GamingKey {
    G(u8),
    M(u8),
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct GamingKeyEvent {
    pub key: GamingKey,
    pub pressed: bool,
}

/// One independent reader for unsolicited reports from a gaming keyboard.
pub struct GamingKeyEvents<T: Transport> {
    client: Hidpp<T>,
    g_index: u8,
    m_index: Option<u8>,
    m_mask: u8,
    g_held: u32,
    m_held: u32,
}

impl<T: Transport> Hidpp<T> {
    fn gaming_key_feature(&mut self) -> Result<Feature> {
        let feature = self.feature(GKEY)?.ok_or_else(|| {
            Error::Unavailable("The keyboard does not advertise G-key events".into())
        })?;
        if feature.version != 0 {
            return Err(Error::Unavailable(
                "Unsupported gaming-key feature version".into(),
            ));
        }
        if !self.reports.long && !self.reports.very_long {
            return Err(Error::Unavailable(
                "This endpoint cannot carry the G-key bitmap".into(),
            ));
        }
        Ok(feature)
    }

    /// Request RAM-only routing of G/M keys to the host. This feature has no
    /// documented query for the preceding routing state, so callers must own
    /// the opt-in and cleanup. An acknowledgement alone does not prove that
    /// actual button notifications will be received.
    pub(super) fn set_gaming_key_diversion(
        &mut self,
        enabled: bool,
        mut verify: impl FnMut(&mut Self) -> Result<()>,
        before_set: impl FnOnce() -> Result<()>,
    ) -> Result<()> {
        let feature = self.gaming_key_feature()?;
        verify(self)?;
        before_set()?;
        verify(self)?;
        self.request(feature.index, 2, &[u8::from(enabled)])?;
        verify(self)
    }

    /// Select the indicator for a host-owned M-key bank. The feature exposes
    /// an acknowledgement but has no verified LED-state getter.
    pub(super) fn set_mkey_bank(
        &mut self,
        bank: u8,
        mut verify: impl FnMut(&mut Self) -> Result<()>,
    ) -> Result<()> {
        let feature = self
            .feature(MKEYS)?
            .filter(|feature| feature.version == 0)
            .ok_or_else(|| {
                Error::Unavailable(
                    "The keyboard does not advertise supported M-key indicators".into(),
                )
            })?;
        let count = self.request(feature.index, 0, &[])?[0];
        if !(1..=3).contains(&count) || !(1..=count).contains(&bank) {
            return Err(malformed("The requested M-key bank is unavailable"));
        }
        verify(self)?;
        self.request(feature.index, 1, &[1 << (bank - 1)])?;
        verify(self)
    }

    /// Discover the exact feature indices, then yield the HID command lock
    /// before listening. The reader does not alter routing or LED state.
    pub fn into_gaming_key_events(mut self) -> Result<GamingKeyEvents<T>> {
        let g_index = self.gaming_key_feature()?.index;
        let (m_index, m_mask) = if let Some(feature) = self.feature(MKEYS)? {
            if feature.version != 0 || feature.index == g_index {
                return Err(malformed("Unsupported M-key feature"));
            }
            let reply = self.request(feature.index, 0, &[])?;
            let count = reply[0];
            if !(1..=3).contains(&count) {
                return Err(malformed("Invalid M-key count"));
            }
            (Some(feature.index), (1u8 << count) - 1)
        } else {
            (None, 0)
        };
        self.transport.release_command_lock()?;
        Ok(GamingKeyEvents {
            client: self,
            g_index,
            m_index,
            m_mask,
            g_held: 0,
            m_held: 0,
        })
    }
}

impl<T: Transport> GamingKeyEvents<T> {
    pub fn receive(&mut self, timeout: Duration) -> Result<Vec<GamingKeyEvent>> {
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

    fn events(&mut self, report: &[u8]) -> Result<Option<Vec<GamingKeyEvent>>> {
        let [id, endpoint, feature, 0, ..] = *report else {
            return Ok(None);
        };
        let matches_endpoint = endpoint == self.client.device
            || (self.client.bluetooth && self.client.device == 255 && endpoint == 0);
        let is_g_key = feature == self.g_index;
        if !matches_endpoint || !(is_g_key || Some(feature) == self.m_index) {
            return Ok(None);
        }
        let expected = match id {
            0x10 if !is_g_key && self.client.reports.short => 7,
            0x11 if self.client.reports.long => 20,
            0x12 if self.client.reports.very_long => 64,
            _ => return Ok(None),
        };
        if report.len() != expected {
            return Err(malformed("Incomplete gaming-key report"));
        }
        let events = if is_g_key {
            let held = u32::from_le_bytes(report[4..8].try_into().unwrap());
            edges(&mut self.g_held, held, GamingKey::G)
        } else {
            if report[4] & !self.m_mask != 0 {
                return Err(malformed("M-key report exceeds the advertised key count"));
            }
            edges(&mut self.m_held, u32::from(report[4]), GamingKey::M)
        };
        Ok(Some(events))
    }
}

fn edges(previous: &mut u32, current: u32, key: fn(u8) -> GamingKey) -> Vec<GamingKeyEvent> {
    let released = *previous & !current;
    let pressed = current & !*previous;
    *previous = current;
    [(released, false), (pressed, true)]
        .into_iter()
        .flat_map(|(mask, pressed)| {
            (0..32)
                .filter(move |bit| (mask >> bit) & 1 != 0)
                .map(move |bit| GamingKeyEvent {
                    key: key(bit + 1),
                    pressed,
                })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::devices::hidpp::ReportSupport;
    use std::{cell::RefCell, collections::VecDeque, rc::Rc};

    #[derive(Default)]
    struct State {
        reports: VecDeque<Vec<u8>>,
        requests: Vec<(u8, u8, u8)>,
        unlocked: bool,
    }
    struct Fixture(Rc<RefCell<State>>);
    impl Transport for Fixture {
        fn send(&mut self, frame: &[u8]) -> Result<()> {
            let function = frame[3] >> 4;
            let mut state = self.0.borrow_mut();
            let payload = match (frame[2], function) {
                (0, 1) => vec![2, 0, frame[6]],
                (0, 0) => match u16::from_be_bytes([frame[4], frame[5]]) {
                    GKEY => vec![12, 0, 0],
                    MKEYS => vec![15, 0, 0],
                    _ => panic!("Unknown feature"),
                },
                (15, 0) => vec![3],
                (12, 2) | (15, 1) => vec![],
                _ => panic!("Unknown request"),
            };
            state.requests.push((frame[2], function, frame[4]));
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
    fn connect(state: Rc<RefCell<State>>, endpoint: u8) -> Hidpp<Fixture> {
        Hidpp::connect(
            Fixture(state),
            endpoint,
            ReportSupport {
                short: true,
                long: true,
                very_long: true,
            },
        )
        .unwrap()
    }
    fn frame(endpoint: u8, feature: u8, mask: u32) -> Vec<u8> {
        let mut frame = vec![0; 20];
        frame[..4].copy_from_slice(&[0x11, endpoint, feature, 0]);
        frame[4..8].copy_from_slice(&mask.to_le_bytes());
        frame
    }
    fn event(key: GamingKey, pressed: bool) -> GamingKeyEvent {
        GamingKeyEvent { key, pressed }
    }

    #[test]
    fn m_key_banks_send_one_indicator_after_verifying_identity() {
        let state = Rc::new(RefCell::new(State::default()));
        let mut client = connect(state.clone(), 2);
        for bank in 1..=3 {
            let mut verified = 0;
            client
                .set_mkey_bank(bank, |_| {
                    verified += 1;
                    Ok(())
                })
                .unwrap();
            assert_eq!(verified, 2);
        }
        assert_eq!(
            state
                .borrow()
                .requests
                .iter()
                .filter(|(index, function, _)| (*index, *function) == (15, 1))
                .map(|(_, _, mask)| *mask)
                .collect::<Vec<_>>(),
            [1, 2, 4]
        );
        for invalid in [0, 4] {
            assert!(client.set_mkey_bank(invalid, |_| Ok(())).is_err());
        }
        assert!(
            client
                .set_mkey_bank(2, |_| Err(Error::Unavailable("replaced".into())))
                .is_err()
        );
        assert_eq!(
            state
                .borrow()
                .requests
                .iter()
                .filter(|(index, function, _)| (*index, *function) == (15, 1))
                .count(),
            3
        );
    }

    #[test]
    fn gaming_key_reader_resolves_indices_and_decodes_edges() {
        let state = Rc::new(RefCell::new(State::default()));
        let mut reader = connect(state.clone(), 2).into_gaming_key_events().unwrap();
        assert!(state.borrow().unlocked);
        assert_eq!(
            state.borrow().requests,
            [(0, 1, 0), (0, 0, 0x80), (0, 0, 0x80), (15, 0, 0)]
        );
        for (frame, expected) in [
            (
                frame(2, 12, 0x80000001),
                vec![event(GamingKey::G(1), true), event(GamingKey::G(32), true)],
            ),
            (frame(2, 12, 0x80000001), vec![]),
            (frame(2, 15, 2), vec![event(GamingKey::M(2), true)]),
            (
                frame(2, 12, 2),
                vec![
                    event(GamingKey::G(1), false),
                    event(GamingKey::G(32), false),
                    event(GamingKey::G(2), true),
                ],
            ),
            (
                frame(2, 15, 4),
                vec![event(GamingKey::M(2), false), event(GamingKey::M(3), true)],
            ),
            (frame(2, 12, 0), vec![event(GamingKey::G(2), false)]),
        ] {
            state.borrow_mut().reports.push_back(frame);
            assert_eq!(reader.receive(Duration::from_secs(1)).unwrap(), expected);
        }
        state
            .borrow_mut()
            .reports
            .extend([frame(1, 12, 1), frame(2, 11, 1), frame(2, 15, 0)]);
        assert_eq!(
            reader.receive(Duration::from_secs(1)).unwrap(),
            vec![event(GamingKey::M(3), false)]
        );
        let mut broken = frame(2, 12, 1);
        broken.truncate(6);
        state.borrow_mut().reports.push_back(broken);
        assert!(matches!(
            reader.receive(Duration::from_secs(1)),
            Err(Error::Protocol(_))
        ));
        state.borrow_mut().reports.push_back(frame(2, 15, 8));
        assert!(matches!(
            reader.receive(Duration::from_secs(1)),
            Err(Error::Protocol(_))
        ));
    }

    #[test]
    fn diversion_setters_use_the_discovered_index_and_explicit_mode() {
        let state = Rc::new(RefCell::new(State::default()));
        let mut client = connect(state.clone(), 255);
        client
            .set_gaming_key_diversion(true, |_| Ok(()), || Ok(()))
            .unwrap();
        client
            .set_gaming_key_diversion(false, |_| Ok(()), || Ok(()))
            .unwrap();
        let requests = &state.borrow().requests;
        assert_eq!(
            requests
                .iter()
                .filter(|(index, _, _)| *index == 12)
                .copied()
                .collect::<Vec<_>>(),
            vec![(12, 2, 1), (12, 2, 0)]
        );
    }
}
