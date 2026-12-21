//! Logitech-specific UVC control descriptions and Video Pipe extension controls.
use super::{
    BACKLIGHT_COMPENSATION, CameraControl, HDR_BACKLIGHT_NAME, HDR_SENSOR_MODE,
    IMAGE_STABILIZATION, SHOW_MODE, WIDE_DYNAMIC_RANGE, ioctl,
};
use std::{
    fs::{self, File},
    io::{self, Read},
    path::Path,
};

// Logilux profile ID outside the V4L2 control ID mask.
pub(crate) const FIELD_OF_VIEW: u32 = 0x1000_0001;
const TINT: u32 = 0x1000_0002;
const EXPOSURE_COMPENSATION: u32 = 0x1000_0003;
const VIBRANCE: u32 = 0x1000_0004;
const WHITE_BALANCE_WARMTH: u32 = 0x1000_0005;
const VIDEO_PIPE_GUID: [u8; 16] = [
    0x15, 0x02, 0xe4, 0x49, 0x34, 0xf4, 0xfe, 0x47, 0xb1, 0x58, 0x0e, 0x88, 0x50, 0x23, 0xe5, 0x1b,
];
const DEVICE_INFO_GUID: [u8; 16] = [
    0xe4, 0x8e, 0x67, 0x69, 0x0f, 0x41, 0xdb, 0x40, 0xa8, 0x50, 0x74, 0x20, 0xd7, 0xd8, 0x24, 0x0e,
];
const APPLICATION_FIRMWARE_SELECTOR: u8 = 1;
const GET_CUR: u8 = 0x81;
const GET_MIN: u8 = 0x82;
const GET_MAX: u8 = 0x83;
const GET_RES: u8 = 0x84;
const GET_LEN: u8 = 0x85;
const GET_INFO: u8 = 0x86;
const GET_DEF: u8 = 0x87;
const SET_CUR: u8 = 0x01;
const MAX_DESCRIPTOR_BYTES: u64 = 65_536;

// These models declare HDR in the recovered device definitions and are
// identified by the independent camera-control reference. Preserve the
// standard V4L2 ID for saved profiles, live edits and readback.
pub(super) fn uses_backlight_hdr(usb_id: &str) -> bool {
    matches!(
        usb_id,
        "046d:085e"
            | "046d:086b"
            | "046d:0893"
            | "046d:0919"
            | "046d:091d"
            | "046d:0943"
            | "046d:0944"
            | "046d:0946"
            | "046d:0948"
    )
}

pub(super) fn describe_backlight_hdr(controls: &mut [CameraControl]) {
    if controls
        .iter()
        .any(|c| matches!(c.id, WIDE_DYNAMIC_RANGE | HDR_SENSOR_MODE))
    {
        return;
    }
    if let Some(control) = controls.iter_mut().find(|c| {
        c.id == BACKLIGHT_COMPENSATION
            && matches!(c.kind, 1 | 2)
            && (c.minimum, c.maximum, c.step) == (0, 1, 1)
            && matches!(c.default, 0 | 1)
            && c.current.is_none_or(|value| matches!(value, 0 | 1))
    }) {
        control.name = HDR_BACKLIGHT_NAME.into();
        control.kind = 2;
    }
}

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

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum VideoPipeControl {
    FieldOfView,
    Stabilization,
    ShowMode,
    Tint,
    ExposureCompensation,
    Vibrance,
    WhiteBalanceWarmth,
}

const FIELD_OF_VIEW_ANGLES: [i32; 3] = [90, 78, 65];

impl VideoPipeControl {
    pub(super) fn for_usb_id(usb_id: &str) -> &'static [Self] {
        match usb_id {
            "046d:0944" => &[
                Self::FieldOfView,
                Self::ShowMode,
                Self::Tint,
                Self::ExposureCompensation,
                Self::Vibrance,
                Self::WhiteBalanceWarmth,
            ],
            "046d:0943" => &[Self::FieldOfView, Self::ShowMode],
            "046d:085e" | "046d:086b" | "046d:0946" | "046d:0919" | "046d:091d" => {
                &[Self::FieldOfView]
            }
            "046d:0893" => &[Self::Stabilization],
            _ => &[],
        }
    }

    pub(super) fn id(self) -> u32 {
        match self {
            Self::FieldOfView => FIELD_OF_VIEW,
            Self::Stabilization => IMAGE_STABILIZATION,
            Self::ShowMode => SHOW_MODE,
            Self::Tint => TINT,
            Self::ExposureCompensation => EXPOSURE_COMPENSATION,
            Self::Vibrance => VIBRANCE,
            Self::WhiteBalanceWarmth => WHITE_BALANCE_WARMTH,
        }
    }

    pub(super) fn is_extension_only_id(id: u32) -> bool {
        matches!(
            id,
            FIELD_OF_VIEW
                | TINT
                | EXPOSURE_COMPENSATION
                | VIBRANCE
                | WHITE_BALANCE_WARMTH
                | SHOW_MODE
        )
    }

    fn selector(self) -> u8 {
        match self {
            Self::FieldOfView => 5,
            Self::Stabilization => 7,
            Self::ShowMode => 13,
            Self::Tint => 18,
            Self::ExposureCompensation => 19,
            Self::Vibrance => 20,
            Self::WhiteBalanceWarmth => 21,
        }
    }

    fn name(self) -> &'static str {
        match self {
            Self::FieldOfView => "Field of view",
            Self::Stabilization => "Image stabilization",
            Self::ShowMode => "Show mode",
            Self::Tint => "Tint",
            Self::ExposureCompensation => "Exposure compensation",
            Self::Vibrance => "Vibrance",
            Self::WhiteBalanceWarmth => "White balance warmth",
        }
    }

    fn numeric_max(self) -> Option<u8> {
        match self {
            Self::FieldOfView => None,
            Self::Stabilization | Self::ShowMode => Some(1),
            Self::Tint | Self::WhiteBalanceWarmth => Some(100),
            Self::ExposureCompensation | Self::Vibrance => Some(255),
        }
    }

    pub(super) fn find(self, file: &File, path: &Path) -> Option<LogitechControl> {
        let control = LogitechControl {
            unit: find_unit(path, &VIDEO_PIPE_GUID, self.selector())?,
            kind: self,
        };
        if !self
            .compatible_layout(|request, data| control.query(file, request, data))
            .ok()?
        {
            return None;
        }
        Some(control)
    }

    fn compatible_layout(
        self,
        mut query: impl FnMut(u8, &mut [u8]) -> io::Result<()>,
    ) -> io::Result<bool> {
        let mut length = [0; 2];
        query(GET_LEN, &mut length)?;
        if u16::from_le_bytes(length) != 1 {
            return Ok(false);
        }
        if let Some(maximum) = self.numeric_max() {
            for (request, expected) in [(GET_MIN, 0), (GET_MAX, maximum), (GET_RES, 1)] {
                let mut value = [0];
                query(request, &mut value)?;
                if value[0] != expected {
                    return Ok(false);
                }
            }
        }
        Ok(true)
    }
}

#[derive(Clone, Copy)]
pub(super) struct LogitechControl {
    unit: u8,
    pub(super) kind: VideoPipeControl,
}

impl LogitechControl {
    fn query(self, file: &File, request: u8, data: &mut [u8]) -> io::Result<()> {
        query(file, self.unit, self.kind.selector(), request, data)
    }

    fn read(self, file: &File, request: u8) -> io::Result<u8> {
        let mut result = [0];
        self.query(file, request, &mut result)?;
        Ok(result[0])
    }

    pub(super) fn control(self, file: &File) -> io::Result<CameraControl> {
        control_metadata(self.kind, |request| self.read(file, request))
    }

    pub(super) fn current(self, file: &File) -> io::Result<i32> {
        decode(self.kind, self.read(file, GET_CUR)?)
    }

    pub(super) fn set(self, file: &File, value: i32) -> io::Result<()> {
        let mut encoded = [encode(self.kind, value, self.read(file, GET_INFO)?)?];
        self.query(file, SET_CUR, &mut encoded)
    }
}

fn find_unit(path: &Path, guid: &[u8; 16], selector: u8) -> Option<u8> {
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
    extension_unit(&descriptors, config, number, guid, selector)
}

fn query(file: &File, unit: u8, selector: u8, request: u8, data: &mut [u8]) -> io::Result<()> {
    let mut query = Query {
        unit,
        selector,
        request,
        size: data.len() as u16,
        data: data.as_mut_ptr(),
    };
    ioctl(file, QUERY_CONTROL, &mut query)
}

pub(super) fn read_application_firmware(file: &File, path: &Path) -> io::Result<[u8; 4]> {
    let unit =
        find_unit(path, &DEVICE_INFO_GUID, APPLICATION_FIRMWARE_SELECTOR).ok_or_else(|| {
            io::Error::other("Camera does not advertise its firmware version control")
        })?;
    read_firmware_payload(|request, data| {
        query(file, unit, APPLICATION_FIRMWARE_SELECTOR, request, data)
    })
}

fn read_firmware_payload(
    mut get: impl FnMut(u8, &mut [u8]) -> io::Result<()>,
) -> io::Result<[u8; 4]> {
    let mut info = [0];
    get(GET_INFO, &mut info)?;
    if info[0] & 1 == 0 {
        return Err(io::Error::other("Camera firmware version is not readable"));
    }
    let mut length = [0; 2];
    get(GET_LEN, &mut length)?;
    if u16::from_le_bytes(length) != 4 {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "Camera firmware version has an unknown format",
        ));
    }
    let mut version = [0; 4];
    get(GET_CUR, &mut version)?;
    Ok(version)
}

fn decode(kind: VideoPipeControl, value: u8) -> io::Result<i32> {
    let decoded = match kind.numeric_max() {
        Some(maximum) => (value <= maximum).then_some(i32::from(value)),
        None => FIELD_OF_VIEW_ANGLES.get(usize::from(value)).copied(),
    };
    decoded.ok_or_else(|| {
        io::Error::new(
            io::ErrorKind::InvalidData,
            format!("Unknown {} value", kind.name()),
        )
    })
}

fn encode(kind: VideoPipeControl, value: i32, info: u8) -> io::Result<u8> {
    if info & 0x07 != 0x03 {
        return Err(io::Error::other(format!(
            "{} cannot be changed",
            kind.name()
        )));
    }
    let encoded = match kind.numeric_max() {
        Some(maximum) => u8::try_from(value).ok().filter(|&value| value <= maximum),
        None => FIELD_OF_VIEW_ANGLES
            .iter()
            .position(|&choice| choice == value)
            .map(|code| code as u8),
    };
    encoded.ok_or_else(|| {
        io::Error::new(
            io::ErrorKind::InvalidInput,
            format!("Unsupported {} value", kind.name()),
        )
    })
}

fn control_metadata(
    kind: VideoPipeControl,
    mut get: impl FnMut(u8) -> io::Result<u8>,
) -> io::Result<CameraControl> {
    let info = get(GET_INFO)?;
    if info & 1 == 0 {
        return Err(io::Error::other(format!("{} cannot be read", kind.name())));
    }
    let current = decode(kind, get(GET_CUR)?)?;
    // Omit controls with an unavailable default from Use defaults.
    let default = get(GET_DEF)
        .and_then(|value| decode(kind, value))
        .unwrap_or(-1);
    let flags = (if info & 2 == 0 { 0x04 } else { 0 })
        | (if info & 4 != 0 { 0x10 } else { 0 })
        | (if info & 8 != 0 {
            super::control::VOLATILE
        } else {
            0
        });
    let (control_type, minimum, maximum, menu) = match kind {
        VideoPipeControl::FieldOfView => (
            3,
            65,
            90,
            FIELD_OF_VIEW_ANGLES
                .iter()
                .map(|&angle| (angle, format!("{angle}°")))
                .collect(),
        ),
        VideoPipeControl::Stabilization | VideoPipeControl::ShowMode => {
            (2, 0, 1, Default::default())
        }
        VideoPipeControl::Tint | VideoPipeControl::WhiteBalanceWarmth => {
            (1, 0, 100, Default::default())
        }
        VideoPipeControl::ExposureCompensation | VideoPipeControl::Vibrance => {
            (1, 0, 255, Default::default())
        }
    };
    Ok(CameraControl {
        id: kind.id(),
        name: kind.name().into(),
        kind: control_type,
        minimum,
        maximum,
        step: 1,
        default,
        current: Some(current),
        flags,
        menu,
    })
}

fn extension_unit(
    mut bytes: &[u8],
    config: u8,
    interface: u8,
    guid: &[u8; 16],
    selector: u8,
) -> Option<u8> {
    let selector_bit = usize::from(selector.checked_sub(1)?);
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
            [_, 0x24, 6, unit, rest @ ..] if video_control && rest.starts_with(guid) => {
                let pins = usize::from(*rest.get(17)?);
                let selector_map = rest.get(18 + pins..)?;
                let size = usize::from(*selector_map.first()?);
                let bitmap = selector_map.get(1..=size)?;
                if *unit == 0
                    || !bitmap
                        .get(selector_bit / 8)
                        .is_some_and(|byte| byte & (1 << (selector_bit % 8)) != 0)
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

    #[test]
    fn backlight_hdr_uses_exact_model_and_binary_control_metadata() {
        for usb_id in [
            "046d:085e",
            "046d:086b",
            "046d:0893",
            "046d:0919",
            "046d:091d",
            "046d:0943",
            "046d:0944",
            "046d:0946",
            "046d:0948",
        ] {
            assert!(uses_backlight_hdr(usb_id));
        }
        for usb_id in [
            "046d:082d",
            "046d:0894",
            "046d:091c",
            "046d:091b",
            "046d:0825",
            "1234:0893",
        ] {
            assert!(!uses_backlight_hdr(usb_id));
        }
        let original = CameraControl {
            id: BACKLIGHT_COMPENSATION,
            name: "Backlight Compensation".into(),
            kind: 1,
            minimum: 0,
            maximum: 1,
            step: 1,
            default: 0,
            current: Some(1),
            flags: 4096,
            menu: Default::default(),
        };
        let mut controls = [original.clone()];
        describe_backlight_hdr(&mut controls);
        let hdr = &controls[0];
        assert_eq!(
            (hdr.id, hdr.kind, hdr.name.as_str()),
            (original.id, 2, "HDR")
        );
        assert_eq!((hdr.flags, hdr.current, hdr.default), (4096, Some(1), 0));
        assert!(hdr.validate_value(0).is_ok());
        assert!(hdr.validate_value(1).is_ok());
        assert!(hdr.validate_value(2).is_err());

        let mut other_range = original.clone();
        other_range.maximum = 2;
        let mut invalid_current = original.clone();
        invalid_current.current = Some(2);
        let mut menu = original.clone();
        menu.kind = 3;
        for control in [other_range, invalid_current, menu] {
            let mut controls = [control];
            describe_backlight_hdr(&mut controls);
            assert_eq!(controls[0].name, original.name);
        }
        for id in [WIDE_DYNAMIC_RANGE, HDR_SENSOR_MODE] {
            let mut separate_hdr = original.clone();
            separate_hdr.id = id;
            let mut controls = [original.clone(), separate_hdr];
            describe_backlight_hdr(&mut controls);
            assert_eq!(controls[0].name, original.name);
        }
    }

    #[test]
    fn firmware_reads_only_the_advertised_four_byte_reply() {
        for (info, length, expected) in [
            (0, 4, vec![GET_INFO]),
            (1, 1, vec![GET_INFO, GET_LEN]),
            (1, 4, vec![GET_INFO, GET_LEN, GET_CUR]),
        ] {
            let mut observed = Vec::new();
            let version = read_firmware_payload(|request, data| {
                observed.push(request);
                match request {
                    GET_INFO => data.copy_from_slice(&[info]),
                    GET_LEN => data.copy_from_slice(&[length, 0]),
                    GET_CUR => data.copy_from_slice(&[0, 1, 0xd6, 0]),
                    _ => panic!("unexpected firmware control request"),
                }
                Ok(())
            });
            assert_eq!(observed, expected);
            if info == 1 && length == 4 {
                assert_eq!(version.unwrap(), [0, 1, 0xd6, 0]);
            } else {
                assert!(version.is_err());
            }
        }
    }

    fn extension(unit: u8, selectors: u8) -> Vec<u8> {
        extension_with_bitmap(unit, &[selectors])
    }

    fn extension_with_bitmap(unit: u8, bitmap: &[u8]) -> Vec<u8> {
        let mut bytes = vec![25 + bitmap.len() as u8, 0x24, 6, unit];
        bytes.extend(VIDEO_PIPE_GUID);
        bytes.extend([1, 1, 3, bitmap.len() as u8]);
        bytes.extend_from_slice(bitmap);
        bytes.push(0);
        bytes
    }

    #[test]
    fn extension_selectors_above_eight_require_the_correct_bitmap_byte() {
        let config = [9, 2, 0, 0, 1, 1, 0, 0, 0, 9, 4, 0, 0, 0, 0x0e, 1, 0, 0];
        let full = [
            config.as_slice(),
            &extension_with_bitmap(10, &[0x10, 0x10, 0x1e]),
        ]
        .concat();
        for selector in [5, 13, 18, 19, 20, 21] {
            assert_eq!(
                extension_unit(&full, 1, 0, &VIDEO_PIPE_GUID, selector),
                Some(10)
            );
        }
        for selector in [0, 2, 7, 12, 14, 17, 22] {
            assert_eq!(
                extension_unit(&full, 1, 0, &VIDEO_PIPE_GUID, selector),
                None
            );
        }
        let short = [config.as_slice(), &extension_with_bitmap(10, &[0x10, 0x1e])].concat();
        for selector in [18, 19, 20, 21] {
            assert_eq!(
                extension_unit(&short, 1, 0, &VIDEO_PIPE_GUID, selector),
                None
            );
        }
    }

    #[test]
    fn brio_extension_controls_confirm_layout_permissions_and_values() {
        for (kind, selector, maximum, default) in [
            (VideoPipeControl::ShowMode, 13, 1, 0),
            (VideoPipeControl::Tint, 18, 100, 50),
            (VideoPipeControl::ExposureCompensation, 19, 255, 128),
            (VideoPipeControl::Vibrance, 20, 255, 128),
            (VideoPipeControl::WhiteBalanceWarmth, 21, 100, 50),
        ] {
            assert_eq!(kind.selector(), selector);
            let layout = |length: u16, minimum: u8, maximum: u8, step: u8| {
                kind.compatible_layout(|request, data| {
                    match request {
                        GET_LEN => data.copy_from_slice(&length.to_le_bytes()),
                        GET_MIN => data[0] = minimum,
                        GET_MAX => data[0] = maximum,
                        GET_RES => data[0] = step,
                        _ => panic!("Unexpected layout request {request}"),
                    }
                    Ok(())
                })
                .unwrap()
            };
            assert!(layout(1, 0, maximum, 1));
            assert!(!layout(2, 0, maximum, 1));
            assert!(!layout(1, 1, maximum, 1));
            assert!(!layout(1, 0, maximum - 1, 1));
            assert!(!layout(1, 0, maximum, 2));
            let metadata = |info| {
                control_metadata(kind, |request| match request {
                    GET_INFO => Ok(info),
                    GET_CUR => Ok(maximum),
                    GET_DEF => Ok(default),
                    _ => panic!("Unexpected control request {request}"),
                })
            };
            let control = metadata(3).unwrap();
            assert_eq!(
                (control.kind, control.minimum, control.maximum, control.step),
                (if maximum == 1 { 2 } else { 1 }, 0, i32::from(maximum), 1)
            );
            assert_eq!(control.default, i32::from(default));
            assert_eq!(control.current, Some(i32::from(maximum)));
            assert!(control.writable());
            assert!(!metadata(1).unwrap().writable());
            assert!(!metadata(7).unwrap().writable());
            assert!(metadata(2).is_err());
            for value in [0, default, maximum] {
                assert_eq!(decode(kind, value).unwrap(), i32::from(value));
                assert_eq!(encode(kind, i32::from(value), 3).unwrap(), value);
            }
            assert!(encode(kind, -1, 3).is_err());
            assert!(encode(kind, i32::from(maximum) + 1, 3).is_err());
            assert!(encode(kind, i32::from(default), 1).is_err());
            assert!(encode(kind, i32::from(default), 7).is_err());
        }
    }

    #[test]
    fn selector_requires_the_active_video_control_interface_and_exact_guid() {
        let selector = VideoPipeControl::FieldOfView.selector();
        let collection = [
            9, 2, 0, 0, 1, 1, 0, 0, 0, // Configuration 1.
            9, 4, 2, 0, 0, 0x0e, 1, 0, 0, // Interface 2.
        ];
        let with_extension =
            |selectors| [collection.as_slice(), &extension(19, selectors)].concat();
        let bytes = with_extension(1 << (selector - 1));
        assert_eq!(
            extension_unit(&bytes, 1, 2, &VIDEO_PIPE_GUID, selector),
            Some(19)
        );
        assert_eq!(
            extension_unit(&bytes, 2, 2, &VIDEO_PIPE_GUID, selector),
            None
        );
        assert_eq!(
            extension_unit(&bytes, 1, 0, &VIDEO_PIPE_GUID, selector),
            None
        );
        assert_eq!(
            extension_unit(&with_extension(0), 1, 2, &VIDEO_PIPE_GUID, selector),
            None
        );
        assert_eq!(
            extension_unit(&bytes[..bytes.len() - 1], 1, 2, &VIDEO_PIPE_GUID, selector),
            None
        );

        let mut other_guid = bytes.clone();
        other_guid[collection.len() + 4] ^= 0x01;
        assert_eq!(
            extension_unit(&other_guid, 1, 2, &VIDEO_PIPE_GUID, selector),
            None
        );

        let repeated = [bytes.as_slice(), &extension(20, 1 << (selector - 1))].concat();
        assert_eq!(
            extension_unit(&repeated, 1, 2, &VIDEO_PIPE_GUID, selector),
            None
        );
    }

    #[test]
    fn fresh_capabilities_control_the_menu_and_write_values() {
        let kind = VideoPipeControl::FieldOfView;
        let fixture = |info| {
            control_metadata(kind, |request| match request {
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
        assert_eq!(encode(kind, 65, 3).unwrap(), 2);
        assert_eq!(encode(kind, 78, 3).unwrap(), 1);
        assert_eq!(encode(kind, 90, 3).unwrap(), 0);
        assert!(encode(kind, 79, 3).is_err());
        assert!(encode(kind, 78, 1).is_err());
        assert!(encode(kind, 78, 7).is_err());
        assert!(!fixture(1).unwrap().writable());
        assert!(!fixture(7).unwrap().writable());
        assert!(fixture(2).is_err());
        assert!(decode(kind, 3).is_err());
    }

    #[test]
    fn video_pipe_uses_field_of_view_only_for_the_documented_brio_models() {
        for usb_id in [
            "046d:085e",
            "046d:086b",
            "046d:0919",
            "046d:091d",
            "046d:0946",
        ] {
            assert_eq!(
                VideoPipeControl::for_usb_id(usb_id),
                &[VideoPipeControl::FieldOfView]
            );
        }
        assert_eq!(
            VideoPipeControl::for_usb_id("046d:0944"),
            &[
                VideoPipeControl::FieldOfView,
                VideoPipeControl::ShowMode,
                VideoPipeControl::Tint,
                VideoPipeControl::ExposureCompensation,
                VideoPipeControl::Vibrance,
                VideoPipeControl::WhiteBalanceWarmth,
            ]
        );
        assert_eq!(
            VideoPipeControl::for_usb_id("046d:0943"),
            &[VideoPipeControl::FieldOfView, VideoPipeControl::ShowMode]
        );
        assert_eq!(
            VideoPipeControl::for_usb_id("046d:0893"),
            &[VideoPipeControl::Stabilization]
        );
        for usb_id in ["046d:0948", "046d:082d", "1234:091d"] {
            assert!(VideoPipeControl::for_usb_id(usb_id).is_empty());
        }
    }

    #[test]
    fn streamcam_selector_is_a_boolean_and_cannot_use_field_of_view() {
        let kind = VideoPipeControl::Stabilization;
        let config = [9, 2, 0, 0, 1, 1, 0, 0, 0, 9, 4, 0, 0, 0, 0x0e, 1, 0, 0];
        let without_stabilization = [config.as_slice(), &extension(10, 0x10)].concat();
        let with_stabilization = [config.as_slice(), &extension(10, 0x50)].concat();
        assert_eq!(
            extension_unit(
                &without_stabilization,
                1,
                0,
                &VIDEO_PIPE_GUID,
                kind.selector()
            ),
            None
        );
        assert_eq!(
            extension_unit(&with_stabilization, 1, 0, &VIDEO_PIPE_GUID, kind.selector()),
            Some(10)
        );

        let control = control_metadata(kind, |request| match request {
            GET_INFO => Ok(3),
            GET_CUR => Ok(0),
            GET_DEF => Ok(0),
            _ => panic!("Unexpected control request"),
        })
        .unwrap();
        assert_eq!(control.id, IMAGE_STABILIZATION);
        assert_eq!(control.kind, 2);
        assert_eq!(control.current, Some(0));
        assert!(control.menu.is_empty());
        assert!(control.validate_value(1).is_ok());
        assert!(control.validate_value(2).is_err());
        assert_eq!(encode(kind, 1, 3).unwrap(), 1);
        assert!(encode(kind, 1, 7).is_err());
        assert!(decode(kind, 2).is_err());
    }
}
