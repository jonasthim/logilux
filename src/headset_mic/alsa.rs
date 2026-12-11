//! ALSA kernel control interface for the PRO X 2 USB receiver.
use crate::error::{Error, Result};
use std::{fs::File, os::fd::AsRawFd};

const MIXER: i32 = 2;
const BOOLEAN: i32 = 1;
const INTEGER: i32 = 2;
const READ_WRITE: u32 = 3;
const INACTIVE_OR_USER: u32 = (1 << 8) | (1 << 29);

#[repr(C)]
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) struct ElementId {
    numid: u32,
    interface: i32,
    device: u32,
    subdevice: u32,
    name: [u8; 44],
    index: u32,
}

impl ElementId {
    fn new(name: &[u8]) -> Self {
        let mut id = Self {
            numid: 0,
            interface: MIXER,
            device: 0,
            subdevice: 0,
            name: [0; 44],
            index: 0,
        };
        id.name[..name.len()].copy_from_slice(name);
        id
    }

    fn matches(mut self, query: Self) -> bool {
        let valid_number = self.numid != 0;
        self.numid = 0;
        valid_number && self == query
    }
}

#[repr(C)]
pub(super) struct ElementInfo {
    id: ElementId,
    kind: i32,
    access: u32,
    count: u32,
    owner: i32,
    range: [libc::c_long; 128 / size_of::<libc::c_long>()],
    reserved: [u8; 64],
}

#[repr(C)]
pub(super) struct ElementValue {
    id: ElementId,
    indirect: u32,
    values: [libc::c_long; 128],
    reserved: [u8; 128],
}

const fn ioctl<T>(number: u8) -> libc::c_ulong {
    (3 << 30)
        | ((size_of::<T>() as libc::c_ulong) << 16)
        | ((b'U' as libc::c_ulong) << 8)
        | number as libc::c_ulong
}
pub(super) const INFO: libc::c_ulong = ioctl::<ElementInfo>(0x11);
pub(super) const READ: libc::c_ulong = ioctl::<ElementValue>(0x12);
pub(super) const WRITE: libc::c_ulong = ioctl::<ElementValue>(0x13);

pub(super) trait Control {
    fn info(&self, data: &mut ElementInfo) -> Result<()>;
    fn value(&self, operation: libc::c_ulong, data: &mut ElementValue) -> Result<()>;
}

impl Control for File {
    fn info(&self, data: &mut ElementInfo) -> Result<()> {
        // SAFETY: INFO expects a pointer to a writable snd_ctl_elem_info.
        let result = unsafe { libc::ioctl(self.as_raw_fd(), INFO, data) };
        if result < 0 {
            return Err(std::io::Error::last_os_error().into());
        }
        Ok(())
    }

    fn value(&self, operation: libc::c_ulong, data: &mut ElementValue) -> Result<()> {
        if !matches!(operation, READ | WRITE) {
            return Err(Error::Protocol("Invalid ALSA mixer operation".into()));
        }
        // SAFETY: both operations expect a writable snd_ctl_elem_value.
        let result = unsafe { libc::ioctl(self.as_raw_fd(), operation, data) };
        if result < 0 {
            return Err(std::io::Error::last_os_error().into());
        }
        Ok(())
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Kind {
    Gain,
    Switch,
}

#[derive(Clone, Copy)]
pub(super) struct Element {
    id: ElementId,
    pub min: i32,
    pub max: i32,
    pub step: i32,
}

impl Element {
    pub fn query(control: &impl Control, kind: Kind) -> Result<Self> {
        let (name, expected_type) = match kind {
            Kind::Gain => (b"Mic Capture Volume".as_slice(), INTEGER),
            Kind::Switch => (b"Mic Capture Switch".as_slice(), BOOLEAN),
        };
        let request = ElementId::new(name);
        // SAFETY: the C structure contains only zero-valid integers and byte arrays.
        let mut info: ElementInfo = unsafe { std::mem::zeroed() };
        info.id = request;
        control.info(&mut info)?;
        let invalid = || {
            Error::Unavailable("Receiver microphone control has an unsupported ALSA layout".into())
        };
        if !info.id.matches(request)
            || info.count != 1
            || info.kind != expected_type
            || info.access & READ_WRITE != READ_WRITE
            || info.access & INACTIVE_OR_USER != 0
        {
            return Err(invalid());
        }
        let (min, max, step) = match kind {
            Kind::Gain => {
                let min = i32::try_from(info.range[0]).map_err(|_| invalid())?;
                let max = i32::try_from(info.range[1]).map_err(|_| invalid())?;
                let step = i32::try_from(info.range[2]).map_err(|_| invalid())?.max(1);
                // The receiver exposes a small range of steps. Keep arithmetic bounded
                // and refuse layouts that do not land on the endpoint.
                let span = max.checked_sub(min).filter(|n| (1..=65535).contains(n));
                if span.is_none_or(|span| span % step != 0) || info.range[2] < 0 {
                    return Err(invalid());
                }
                (min, max, step)
            }
            Kind::Switch => (0, 1, 1),
        };
        Ok(Self {
            id: info.id,
            min,
            max,
            step,
        })
    }

    pub fn read(self, control: &impl Control) -> Result<i32> {
        let mut data = self.data(0);
        control.value(READ, &mut data)?;
        let value = i32::try_from(data.values[0]).ok();
        value
            .filter(|v| {
                data.id == self.id
                    && (self.min..=self.max).contains(v)
                    && (v - self.min) % self.step == 0
            })
            .ok_or_else(|| {
                Error::Protocol("Receiver microphone returned an invalid ALSA value".into())
            })
    }

    pub fn write(self, control: &impl Control, value: i32) -> Result<()> {
        control.value(WRITE, &mut self.data(value))?;
        if self.read(control)? != value {
            return Err(Error::Unavailable(
                "Receiver microphone readback did not match".into(),
            ));
        }
        Ok(())
    }

    fn data(self, value: i32) -> ElementValue {
        let mut data = ElementValue {
            id: self.id,
            indirect: 0,
            values: [0; 128],
            reserved: [0; 128],
        };
        data.values[0] = value.into();
        data
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        cell::{Cell, RefCell},
        mem::offset_of,
        process::Command,
    };

    #[derive(Default)]
    struct Mixer {
        gain: Cell<libc::c_long>,
        capture_on: Cell<libc::c_long>,
        writes: RefCell<Vec<(u32, libc::c_long)>>,
        ignore_write: Cell<bool>,
        unsupported_gain: Cell<bool>,
    }

    impl Control for Mixer {
        fn info(&self, data: &mut ElementInfo) -> Result<()> {
            let gain = data.id == ElementId::new(b"Mic Capture Volume");
            assert!(gain || data.id == ElementId::new(b"Mic Capture Switch"));
            data.id.numid = if gain { 6 } else { 5 };
            data.count = if gain && self.unsupported_gain.get() {
                2
            } else {
                1
            };
            data.access = READ_WRITE;
            data.kind = if gain { INTEGER } else { BOOLEAN };
            data.range[..3].copy_from_slice(&[0, 74, 0]);
            Ok(())
        }

        fn value(&self, operation: libc::c_ulong, data: &mut ElementValue) -> Result<()> {
            let current = match data.id.numid {
                5 => &self.capture_on,
                6 => &self.gain,
                _ => panic!("unexpected mixer control"),
            };
            match operation {
                READ => data.values[0] = current.get(),
                WRITE => {
                    self.writes
                        .borrow_mut()
                        .push((data.id.numid, data.values[0]));
                    if !self.ignore_write.get() {
                        current.set(data.values[0]);
                    }
                }
                _ => panic!("unexpected ioctl"),
            }
            Ok(())
        }
    }

    #[test]
    fn linux_control_abi_matches_the_installed_headers() {
        let directory = tempfile::tempdir().unwrap();
        let executable = directory.path().join("alsa-control-abi");
        let fixture = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/tests/fixtures/alsa_control_abi.c"
        );
        let status = Command::new("cc")
            .args(["-Wall", "-Werror", fixture, "-o"])
            .arg(&executable)
            .status()
            .unwrap();
        assert!(status.success());
        let output = Command::new(executable).output().unwrap();
        assert!(output.status.success());
        let observed: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
        assert_eq!(
            observed,
            serde_json::json!({
                "id": size_of::<ElementId>(),
                "info": size_of::<ElementInfo>(),
                "value": size_of::<ElementValue>(),
                "range_offset": offset_of!(ElementInfo, range),
                "values_offset": offset_of!(ElementValue, values),
                "info_ioctl": INFO,
                "read_ioctl": READ,
                "write_ioctl": WRITE,
            })
        );
    }

    #[test]
    fn explicit_gain_and_mute_target_distinct_receiver_elements() {
        use crate::headset_mic::{Change, transaction};
        let mixer = Mixer::default();
        mixer.gain.set(74);
        mixer.capture_on.set(1);
        let identity = [2, 4, 6];
        let before = transaction(&mixer, identity, None, || true).unwrap();
        assert_eq!((before.gain, before.muted), (100, false));
        assert!(mixer.writes.borrow().is_empty());
        let gain =
            transaction(&mixer, identity, Some((before, Change::Gain(51))), || true).unwrap();
        assert_eq!((gain.gain, gain.muted), (51, false));
        let muted =
            transaction(&mixer, identity, Some((gain, Change::Mute(true))), || true).unwrap();
        assert_eq!((muted.gain, muted.muted), (51, true));
        assert_eq!(*mixer.writes.borrow(), [(6, 38), (5, 0)]);
    }

    #[test]
    fn stale_values_wrong_connection_and_unsupported_layout_never_write() {
        use crate::headset_mic::{Change, transaction};
        let mixer = Mixer::default();
        mixer.gain.set(74);
        let identity = [2, 4, 6];
        let before = transaction(&mixer, identity, None, || true).unwrap();
        let change = Some((before, Change::Gain(80)));
        assert!(transaction(&mixer, [2, 7, 6], change, || true).is_err());
        assert!(transaction(&mixer, identity, change, || false).is_err());
        let checks = Cell::new(0);
        assert!(
            transaction(&mixer, identity, change, || {
                checks.set(checks.get() + 1);
                checks.get() == 1
            })
            .is_err()
        );
        mixer.gain.set(73);
        assert!(transaction(&mixer, identity, change, || true).is_err());
        mixer.gain.set(74);
        mixer.unsupported_gain.set(true);
        assert!(transaction(&mixer, identity, change, || true).is_err());
        assert!(mixer.writes.borrow().is_empty());
    }

    #[test]
    fn a_rejected_readback_reports_failure_and_does_not_repeat_the_write() {
        use crate::headset_mic::{Change, transaction};
        let mixer = Mixer::default();
        mixer.gain.set(74);
        let identity = [2, 4, 6];
        let before = transaction(&mixer, identity, None, || true).unwrap();
        mixer.ignore_write.set(true);
        let result = transaction(&mixer, identity, Some((before, Change::Gain(50))), || true);
        assert!(
            result
                .unwrap_err()
                .to_string()
                .contains("readback did not match")
        );
        assert_eq!(*mixer.writes.borrow(), [(6, 37)]);
    }
}
