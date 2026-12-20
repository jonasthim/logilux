//! ALSA kernel control interface for USB capture mixers.
use crate::error::{Error, Result};
use serde::{Deserialize, Serialize};
use std::{fs::File, os::fd::AsRawFd, ptr};

const MIXER: i32 = 2;
const BOOLEAN: i32 = 1;
const INTEGER: i32 = 2;
const READ_WRITE: u32 = 3;
const INACTIVE_OR_USER: u32 = (1 << 8) | (1 << 29);

#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct ElementId {
    numid: u32,
    interface: i32,
    device: u32,
    subdevice: u32,
    name: [u8; 44],
    index: u32,
}

impl Default for ElementId {
    fn default() -> Self {
        Self {
            numid: 0,
            interface: 0,
            device: 0,
            subdevice: 0,
            name: [0; 44],
            index: 0,
        }
    }
}

impl ElementId {
    fn name_matches(&self, name: &[u8]) -> bool {
        self.name.split(|byte| *byte == 0).next() == Some(name)
    }
}

#[repr(C)]
struct ElementList {
    offset: u32,
    space: u32,
    used: u32,
    count: u32,
    ids: *mut ElementId,
    reserved: [u8; 50],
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
const LIST: libc::c_ulong = ioctl::<ElementList>(0x10);
pub(super) const INFO: libc::c_ulong = ioctl::<ElementInfo>(0x11);
pub(super) const READ: libc::c_ulong = ioctl::<ElementValue>(0x12);
pub(super) const WRITE: libc::c_ulong = ioctl::<ElementValue>(0x13);

pub(super) trait Control {
    fn elements(&self) -> Result<Vec<ElementId>>;
    fn info(&self, data: &mut ElementInfo) -> Result<()>;
    fn value(&self, operation: libc::c_ulong, data: &mut ElementValue) -> Result<()>;
}

impl Control for File {
    fn elements(&self) -> Result<Vec<ElementId>> {
        let mut list = ElementList {
            offset: 0,
            space: 0,
            used: 0,
            count: 0,
            ids: ptr::null_mut(),
            reserved: [0; 50],
        };
        let call = |list: &mut ElementList| -> Result<()> {
            // SAFETY: the C list is writable and its optional ID array is valid
            // for the number of entries specified by space.
            if unsafe { libc::ioctl(self.as_raw_fd(), LIST, list) } < 0 {
                return Err(std::io::Error::last_os_error().into());
            }
            Ok(())
        };
        call(&mut list)?;
        if list.count > 4096 {
            return Err(Error::Unavailable("USB mixer has too many controls".into()));
        }
        if list.count == 0 {
            return Ok(Vec::new());
        }
        let mut ids = vec![ElementId::default(); list.count as usize];
        list.space = list.count;
        list.ids = ids.as_mut_ptr();
        call(&mut list)?;
        if list.used as usize != ids.len() || list.used != list.count {
            return Err(Error::Unavailable(
                "USB mixer controls changed during discovery".into(),
            ));
        }
        Ok(ids)
    }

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

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub(super) struct Reading {
    numid: u32,
    count: u8,
    min: i32,
    max: i32,
    step: i32,
    raw: [i32; 2],
}

impl Reading {
    pub fn values(&self) -> &[i32] {
        &self.raw[..usize::from(self.count).min(self.raw.len())]
    }

    pub fn raw_for_percent(self, percent: u8) -> i32 {
        let steps = (self.max - self.min) / self.step;
        self.min + self.step * ((steps * i32::from(percent) + 50) / 100)
    }

    pub fn differs_from(self, value: i32) -> bool {
        self.values().iter().any(|observed| *observed != value)
    }

    pub fn percent(self) -> u8 {
        let span = self.max - self.min;
        let count = i32::from(self.count);
        let total: i32 = self.values().iter().map(|value| *value - self.min).sum();
        ((total * 100 + span * count / 2) / (span * count)) as u8
    }
}

#[derive(Clone, Copy)]
pub(super) struct Element {
    id: ElementId,
    count: u8,
    min: i32,
    max: i32,
    step: i32,
}

impl Element {
    pub fn query(control: &impl Control, ids: &[ElementId], kind: Kind) -> Result<Option<Self>> {
        let (mic, generic, expected_type) = match kind {
            Kind::Gain => (
                b"Mic Capture Volume".as_slice(),
                b"Capture Volume".as_slice(),
                INTEGER,
            ),
            Kind::Switch => (
                b"Mic Capture Switch".as_slice(),
                b"Capture Switch".as_slice(),
                BOOLEAN,
            ),
        };
        let mut matching = ids.iter().filter(|id| {
            id.interface == MIXER && (id.name_matches(mic) || id.name_matches(generic))
        });
        let Some(&request) = matching.next() else {
            return Ok(None);
        };
        if matching.next().is_some() {
            return Err(Error::Unavailable(
                "USB microphone has ambiguous capture controls".into(),
            ));
        }
        // SAFETY: the C structure contains only zero-valid integers and byte arrays.
        let mut info: ElementInfo = unsafe { std::mem::zeroed() };
        info.id = request;
        control.info(&mut info)?;
        let invalid =
            || Error::Unavailable("USB microphone control has an unsupported ALSA layout".into());
        if request.numid == 0
            || info.id != request
            || !matches!(info.count, 1 | 2)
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
                let span = max.checked_sub(min).filter(|n| (1..=65535).contains(n));
                if span.is_none_or(|span| span % step != 0) || info.range[2] < 0 {
                    return Err(invalid());
                }
                (min, max, step)
            }
            Kind::Switch => (0, 1, 1),
        };
        Ok(Some(Self {
            id: info.id,
            count: info.count as u8,
            min,
            max,
            step,
        }))
    }

    pub fn read(self, control: &impl Control) -> Result<Reading> {
        let mut data = self.data(0);
        control.value(READ, &mut data)?;
        let invalid = || Error::Protocol("USB microphone returned an invalid ALSA value".into());
        if data.id != self.id {
            return Err(invalid());
        }
        let mut raw = [0; 2];
        for (target, observed) in raw
            .iter_mut()
            .zip(data.values)
            .take(usize::from(self.count))
        {
            *target = i32::try_from(observed)
                .ok()
                .filter(|value| {
                    (self.min..=self.max).contains(value) && (*value - self.min) % self.step == 0
                })
                .ok_or_else(invalid)?;
        }
        Ok(Reading {
            numid: self.id.numid,
            count: self.count,
            min: self.min,
            max: self.max,
            step: self.step,
            raw,
        })
    }

    pub fn write(self, control: &impl Control, value: i32) -> Result<()> {
        control.value(WRITE, &mut self.data(value))?;
        if self
            .read(control)?
            .values()
            .iter()
            .any(|observed| *observed != value)
        {
            return Err(Error::Unavailable(
                "USB microphone readback did not match".into(),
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
        data.values[..usize::from(self.count)].fill(value.into());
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
        gain: Cell<[libc::c_long; 2]>,
        capture_on: Cell<[libc::c_long; 2]>,
        writes: RefCell<Vec<(u32, [libc::c_long; 2])>>,
        ignore_write: Cell<bool>,
        unsupported_gain: Cell<bool>,
        stereo: Cell<bool>,
        no_gain: Cell<bool>,
        no_switch: Cell<bool>,
        ambiguous: Cell<bool>,
        generic: Cell<bool>,
    }

    fn element_id(name: &[u8], numid: u32) -> ElementId {
        let mut id = ElementId {
            numid,
            interface: MIXER,
            ..Default::default()
        };
        id.name[..name.len()].copy_from_slice(name);
        id
    }

    impl Control for Mixer {
        fn elements(&self) -> Result<Vec<ElementId>> {
            let mut ids = Vec::new();
            if !self.no_gain.get() {
                ids.push(element_id(
                    if self.generic.get() {
                        b"Capture Volume"
                    } else {
                        b"Mic Capture Volume"
                    },
                    6,
                ));
            }
            if !self.no_switch.get() {
                ids.push(element_id(
                    if self.generic.get() {
                        b"Capture Switch"
                    } else {
                        b"Mic Capture Switch"
                    },
                    5,
                ));
            }
            if self.ambiguous.get() {
                let mut duplicate = element_id(b"Mic Capture Volume", 7);
                duplicate.index = 1;
                ids.push(duplicate);
            }
            Ok(ids)
        }

        fn info(&self, data: &mut ElementInfo) -> Result<()> {
            let gain = data.id.numid == 6;
            assert!(gain || data.id.numid == 5);
            data.count = if gain && self.unsupported_gain.get() {
                3
            } else if self.stereo.get() {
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
                READ => data.values[..2].copy_from_slice(&current.get()),
                WRITE => {
                    let written = [data.values[0], data.values[1]];
                    self.writes.borrow_mut().push((data.id.numid, written));
                    if !self.ignore_write.get() {
                        current.set(written);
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
                "list": size_of::<ElementList>(),
                "list_pointer_offset": offset_of!(ElementList, ids),
                "list_ioctl": LIST,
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
        mixer.gain.set([74, 0]);
        mixer.capture_on.set([1, 0]);
        let identity = [2, 4, 6];
        let before = transaction(&mixer, identity, None, || true).unwrap();
        assert_eq!((before.gain, before.muted), (Some(100), Some(false)));
        assert!(mixer.writes.borrow().is_empty());
        let gain =
            transaction(&mixer, identity, Some((before, Change::Gain(51))), || true).unwrap();
        assert_eq!((gain.gain, gain.muted), (Some(51), Some(false)));
        let muted =
            transaction(&mixer, identity, Some((gain, Change::Mute(true))), || true).unwrap();
        assert_eq!((muted.gain, muted.muted), (Some(51), Some(true)));
        assert_eq!(*mixer.writes.borrow(), [(6, [38, 0]), (5, [0, 0])]);
    }

    #[test]
    fn stale_values_wrong_connection_and_unsupported_layout_never_write() {
        use crate::headset_mic::{Change, transaction};
        let mixer = Mixer::default();
        mixer.gain.set([74, 0]);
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
        mixer.gain.set([73, 0]);
        assert!(transaction(&mixer, identity, change, || true).is_err());
        mixer.gain.set([74, 0]);
        mixer.unsupported_gain.set(true);
        assert!(transaction(&mixer, identity, change, || true).is_err());
        assert!(mixer.writes.borrow().is_empty());
    }

    #[test]
    fn stereo_gain_and_partial_mute_are_read_and_updated_per_channel() {
        use crate::headset_mic::{Change, transaction};
        let mixer = Mixer::default();
        mixer.stereo.set(true);
        mixer.generic.set(true);
        mixer.gain.set([37, 74]);
        mixer.capture_on.set([0, 1]);
        let identity = [2, 4, 6];
        let initial = transaction(&mixer, identity, None, || true).unwrap();
        assert_eq!(
            (initial.gain, initial.muted, initial.partly_muted),
            (Some(75), Some(false), true)
        );
        mixer.gain.set([74, 37]);
        assert!(transaction(&mixer, identity, Some((initial, Change::Gain(50))), || true).is_err());
        mixer.gain.set([37, 74]);
        let gain =
            transaction(&mixer, identity, Some((initial, Change::Gain(50))), || true).unwrap();
        assert_eq!(gain.gain, Some(50));
        assert!(gain.partly_muted);
        let muted =
            transaction(&mixer, identity, Some((gain, Change::Mute(true))), || true).unwrap();
        assert_eq!((muted.muted, muted.partly_muted), (Some(true), false));
        assert_eq!(*mixer.writes.borrow(), [(6, [37, 37]), (5, [0, 0])]);
    }

    #[test]
    fn equal_average_gain_can_equalize_stereo_channels() {
        use crate::headset_mic::{Change, transaction};
        let mixer = Mixer::default();
        mixer.stereo.set(true);
        mixer.gain.set([0, 74]);
        let identity = [2, 4, 6];
        let before = transaction(&mixer, identity, None, || true).unwrap();
        assert_eq!(before.gain, Some(50));
        assert!(before.gain_needs_apply(50));
        let equalized =
            transaction(&mixer, identity, Some((before, Change::Gain(50))), || true).unwrap();
        assert_eq!(equalized.gain, Some(50));
        assert!(!equalized.gain_needs_apply(50));
        assert_eq!(*mixer.writes.borrow(), [(6, [37, 37])]);
    }

    #[test]
    fn independent_controls_are_exposed_and_ambiguous_layouts_are_refused() {
        use crate::headset_mic::{Change, transaction};
        let mixer = Mixer::default();
        let identity = [2, 4, 6];
        mixer.no_switch.set(true);
        let gain_only = transaction(&mixer, identity, None, || true).unwrap();
        assert_eq!((gain_only.gain, gain_only.muted), (Some(0), None));
        assert!(
            transaction(
                &mixer,
                identity,
                Some((gain_only, Change::Mute(true))),
                || true
            )
            .is_err()
        );
        mixer.no_switch.set(false);
        mixer.no_gain.set(true);
        let mute_only = transaction(&mixer, identity, None, || true).unwrap();
        assert_eq!((mute_only.gain, mute_only.muted), (None, Some(true)));
        assert!(
            transaction(
                &mixer,
                identity,
                Some((mute_only, Change::Gain(50))),
                || true
            )
            .is_err()
        );
        mixer.no_gain.set(false);
        mixer.ambiguous.set(true);
        assert!(transaction(&mixer, identity, None, || true).is_err());
        assert!(mixer.writes.borrow().is_empty());
    }

    #[test]
    fn a_rejected_readback_reports_failure_and_does_not_repeat_the_write() {
        use crate::headset_mic::{Change, transaction};
        let mixer = Mixer::default();
        mixer.gain.set([74, 0]);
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
        assert_eq!(*mixer.writes.borrow(), [(6, [37, 0])]);
    }
}
