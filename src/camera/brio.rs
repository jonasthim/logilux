//! The documented one-byte Logitech BRIO field-of-view extension control.
use super::{CameraControl, ioctl};
use crate::devices::Device;
use std::{
    fs::{self, File},
    io::{self, Read},
    path::Path,
};

// Logilux profile ID outside the V4L2 control ID mask.
pub(crate) const FIELD_OF_VIEW: u32 = 0x1000_0001;
const GUID: [u8; 16] = [
    0x15, 0x02, 0xe4, 0x49, 0x34, 0xf4, 0xfe, 0x47, 0xb1, 0x58, 0x0e, 0x88, 0x50, 0x23, 0xe5, 0x1b,
];
const SELECTOR: u8 = 5;
const GET_CUR: u8 = 0x81;
const GET_LEN: u8 = 0x85;
const GET_INFO: u8 = 0x86;
const GET_DEF: u8 = 0x87;
const SET_CUR: u8 = 0x01;
const ANGLES: [i32; 3] = [90, 78, 65];
const MAX_DESCRIPTOR_BYTES: u64 = 65_536;

#[repr(C)]
struct Query {
    unit: u8,
    selector: u8,
    request: u8,
    size: u16,
    data: *mut u8,
}

const QUERY_CONTROL: libc::c_ulong = (3 << 30)
    | ((std::mem::size_of::<Query>() as libc::c_ulong) << 16)
    | (b'u' as libc::c_ulong) << 8
    | 0x21;

#[derive(Clone, Copy)]
pub(super) struct FieldOfView(u8);

impl FieldOfView {
    pub(super) fn supported(device: &Device) -> bool {
        matches!(
            device.usb_id.as_str(),
            "046d:085e" | "046d:086b" | "046d:0943" | "046d:0946" | "046d:0919" | "046d:0944"
        )
    }

    pub(super) fn find(file: &File, path: &Path) -> Option<Self> {
        let interface = Path::new("/sys/class/video4linux")
            .join(path.file_name()?)
            .join("device");
        let usb = crate::devices::video::usb_parent(&interface)?;
        let config = fs::read_to_string(usb.join("bConfigurationValue")).ok()?;
        let config = config.trim().parse().ok()?;
        let number = fs::read_to_string(interface.join("bInterfaceNumber")).ok()?;
        let number = u8::from_str_radix(number.trim(), 16).ok()?;
        let mut descriptors = Vec::new();
        File::open(usb.join("descriptors"))
            .ok()?
            .take(MAX_DESCRIPTOR_BYTES + 1)
            .read_to_end(&mut descriptors)
            .ok()?;
        if descriptors.len() as u64 > MAX_DESCRIPTOR_BYTES {
            return None;
        }
        let control = Self(extension_unit(&descriptors, config, number)?);
        let mut bytes = [0; 2];
        control.query(file, GET_LEN, &mut bytes).ok()?;
        (u16::from_le_bytes(bytes) == 1).then_some(control)
    }

    fn query(self, file: &File, request: u8, data: &mut [u8]) -> io::Result<()> {
        let mut query = Query {
            unit: self.0,
            selector: SELECTOR,
            request,
            size: data.len() as u16,
            data: data.as_mut_ptr(),
        };
        ioctl(file, QUERY_CONTROL, &mut query)
    }

    fn read(self, file: &File, request: u8) -> io::Result<u8> {
        let mut result = [0];
        self.query(file, request, &mut result)?;
        Ok(result[0])
    }

    pub(super) fn control(self, file: &File) -> io::Result<CameraControl> {
        control_metadata(|request| self.read(file, request))
    }

    pub(super) fn current(self, file: &File) -> io::Result<i32> {
        angle(self.read(file, GET_CUR)?)
    }

    pub(super) fn set(self, file: &File, value: i32) -> io::Result<()> {
        let mut encoded = [encode(value, self.read(file, GET_INFO)?)?];
        self.query(file, SET_CUR, &mut encoded)
    }
}

fn angle(value: u8) -> io::Result<i32> {
    ANGLES
        .get(value as usize)
        .copied()
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData, "Unknown BRIO field of view"))
}

fn encode(value: i32, info: u8) -> io::Result<u8> {
    if info & 0x07 != 0x03 {
        return Err(io::Error::other("BRIO field of view cannot be changed"));
    }
    ANGLES
        .iter()
        .position(|&angle| angle == value)
        .map(|code| code as u8)
        .ok_or_else(|| {
            io::Error::new(
                io::ErrorKind::InvalidInput,
                "Unsupported BRIO field of view",
            )
        })
}

fn control_metadata(mut get: impl FnMut(u8) -> io::Result<u8>) -> io::Result<CameraControl> {
    let info = get(GET_INFO)?;
    if info & 1 == 0 {
        return Err(io::Error::other("BRIO field of view cannot be read"));
    }
    let current = angle(get(GET_CUR)?)?;
    // Some firmware does not return a default. An invalid menu value keeps
    // that control out of the existing Use defaults action.
    let default = get(GET_DEF).and_then(angle).unwrap_or(-1);
    let flags = (if info & 2 == 0 { 0x04 } else { 0 })
        | (if info & 4 != 0 { 0x10 } else { 0 })
        | (if info & 8 != 0 {
            super::control::VOLATILE
        } else {
            0
        });
    Ok(CameraControl {
        id: FIELD_OF_VIEW,
        name: "Field of view".into(),
        kind: 3,
        minimum: 65,
        maximum: 90,
        step: 1,
        default,
        current: Some(current),
        flags,
        menu: ANGLES
            .into_iter()
            .map(|value| (value, format!("{value}°")))
            .collect(),
    })
}

fn extension_unit(mut bytes: &[u8], config: u8, interface: u8) -> Option<u8> {
    let mut active_config = false;
    let mut video_control = false;
    let mut result = None;
    while let Some(&size) = bytes.first() {
        let size = usize::from(size);
        if size < 2 {
            return None;
        }
        let (descriptor, remaining) = bytes.split_at_checked(size)?;
        bytes = remaining;
        match descriptor {
            [_, 2, _, _, _, configuration, ..] => {
                active_config = *configuration == config;
                video_control = false;
            }
            [_, 2 | 7, ..] => {
                active_config = false;
                video_control = false;
            }
            [_, 4, number, alternate, _, 0x0e, 1, ..] => {
                video_control = active_config && *number == interface && *alternate == 0;
            }
            [_, 4, ..] => video_control = false,
            [_, 0x24, 6, unit, rest @ ..] if video_control && rest.starts_with(&GUID) => {
                let pins = usize::from(*rest.get(17)?);
                let selector_map = rest.get(18 + pins..)?;
                let size = usize::from(*selector_map.first()?);
                let bitmap = selector_map.get(1..=size)?;
                if *unit == 0
                    || !bitmap
                        .first()
                        .is_some_and(|byte| byte & (1 << (SELECTOR - 1)) != 0)
                {
                    return None;
                }
                if result.replace(*unit).is_some() {
                    return None;
                }
            }
            _ => {}
        }
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    fn extension(unit: u8, selectors: u8) -> Vec<u8> {
        let mut bytes = vec![26, 0x24, 6, unit];
        bytes.extend(GUID);
        bytes.extend([1, 1, 3, 1, selectors, 0]);
        bytes
    }

    #[test]
    fn selector_requires_the_active_video_control_interface_and_exact_guid() {
        let collection = [
            9, 2, 0, 0, 1, 1, 0, 0, 0, // Configuration 1.
            9, 4, 2, 0, 0, 0x0e, 1, 0, 0, // Interface 2.
        ];
        let with_extension =
            |selectors| [collection.as_slice(), &extension(19, selectors)].concat();
        let bytes = with_extension(1 << (SELECTOR - 1));
        assert_eq!(extension_unit(&bytes, 1, 2), Some(19));
        assert_eq!(extension_unit(&bytes, 2, 2), None);
        assert_eq!(extension_unit(&bytes, 1, 0), None);
        assert_eq!(extension_unit(&with_extension(0), 1, 2), None);
        assert_eq!(extension_unit(&bytes[..bytes.len() - 1], 1, 2), None);

        let mut other_guid = bytes.clone();
        other_guid[collection.len() + 4] ^= 0x01;
        assert_eq!(extension_unit(&other_guid, 1, 2), None);

        let repeated = [bytes.as_slice(), &extension(20, 1 << (SELECTOR - 1))].concat();
        assert_eq!(extension_unit(&repeated, 1, 2), None);
    }

    #[test]
    fn fresh_capabilities_control_the_menu_and_write_values() {
        let fixture = |info| {
            control_metadata(|request| match request {
                GET_INFO => Ok(info),
                GET_CUR => Ok(1),
                GET_DEF => Err(io::Error::other("No factory default")),
                _ => panic!("Unexpected control request"),
            })
        };
        let control = fixture(3).unwrap();
        assert_eq!(control.current, Some(78));
        assert_eq!(
            control.menu.keys().copied().collect::<Vec<_>>(),
            [65, 78, 90]
        );
        assert!(control.validate_value(control.default).is_err());
        assert!(control.validate_value(79).is_err());
        assert_eq!(encode(65, 3).unwrap(), 2);
        assert_eq!(encode(78, 3).unwrap(), 1);
        assert_eq!(encode(90, 3).unwrap(), 0);
        assert!(encode(79, 3).is_err());
        assert!(encode(78, 1).is_err());
        assert!(encode(78, 7).is_err());
        assert!(!fixture(1).unwrap().writable());
        assert!(!fixture(7).unwrap().writable());
        assert!(fixture(2).is_err());
        assert!(angle(3).is_err());
    }
}
