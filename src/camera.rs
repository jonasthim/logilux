pub mod capture;
pub mod control;
pub mod control_helper;
pub mod decode;
pub mod frame;
pub mod helper;
mod logitech;
pub mod native;
pub mod preview;
pub mod preview_client;
pub(crate) mod profile;
pub(crate) mod transport;

use crate::{
    devices::Device,
    error::{Error, Result},
};
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeMap,
    fs::{self, File, OpenOptions},
    os::{fd::AsRawFd, unix::fs::OpenOptionsExt},
    path::{Path, PathBuf},
};
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct CameraControl {
    pub id: u32,
    pub name: String,
    pub kind: u32,
    pub minimum: i32,
    pub maximum: i32,
    pub step: i32,
    pub default: i32,
    pub current: Option<i32>,
    pub flags: u32,
    #[serde(deserialize_with = "control_menu")]
    pub menu: BTreeMap<i32, String>,
}
// Internally tagged control replies buffer their content before decoding. Read
// JSON object keys as strings explicitly so numeric menus work in that path too.
fn control_menu<'de, D: serde::Deserializer<'de>>(
    deserializer: D,
) -> std::result::Result<BTreeMap<i32, String>, D::Error> {
    let input = BTreeMap::<String, String>::deserialize(deserializer)?;
    let mut menu = BTreeMap::new();
    for (key, label) in input {
        let id = key.parse::<i32>().map_err(serde::de::Error::custom)?;
        if menu.insert(id, label).is_some() {
            return Err(serde::de::Error::custom("duplicate camera menu value"));
        }
    }
    Ok(menu)
}
impl CameraControl {
    pub fn writable(&self) -> bool {
        self.flags & 0x17 == 0 && matches!(self.kind, 1 | 2 | 3 | 9)
    }
    pub fn validate_value(&self, value: i32) -> Result<()> {
        if !self.writable() {
            return Err(Error::Unavailable(format!(
                "{} is read-only, automatic, disabled or in use",
                self.name
            )));
        }
        if value < self.minimum || value > self.maximum {
            return Err(Error::Protocol(format!(
                "{} must be between {} and {}",
                self.name, self.minimum, self.maximum
            )));
        }
        if matches!(self.kind, 3 | 9) {
            if !self.menu.contains_key(&value) {
                return Err(Error::Protocol(format!(
                    "Unsupported {} menu value",
                    self.name
                )));
            }
        } else if self.kind == 2 && !matches!(value, 0 | 1) {
            return Err(Error::Protocol("Boolean control must be 0 or 1".into()));
        } else if self.step > 0
            && (i64::from(value) - i64::from(self.minimum)) % i64::from(self.step) != 0
        {
            return Err(Error::Protocol(format!(
                "{} requires steps of {}",
                self.name, self.step
            )));
        }
        Ok(())
    }
}
#[repr(C)]
struct QueryControl {
    id: u32,
    kind: u32,
    name: [u8; 32],
    minimum: i32,
    maximum: i32,
    step: i32,
    default: i32,
    flags: u32,
    reserved: [u32; 2],
}
#[repr(C, packed)]
struct QueryMenu {
    id: u32,
    index: u32,
    name: [u8; 32],
    reserved: u32,
}
#[repr(C)]
struct Control {
    id: u32,
    value: i32,
}
#[repr(C)]
struct Capability {
    driver: [u8; 16],
    card: [u8; 32],
    bus: [u8; 32],
    version: u32,
    capabilities: u32,
    device_caps: u32,
    reserved: [u32; 3],
}
const _: () = assert!(
    std::mem::size_of::<QueryControl>() == 68
        && std::mem::size_of::<QueryMenu>() == 44
        && std::mem::size_of::<Control>() == 8
        && std::mem::size_of::<Capability>() == 104
);
const QUERY_CONTROL: libc::c_ulong = 0xc0445624;
const QUERY_MENU: libc::c_ulong = 0xc02c5625;
const GET_CONTROL: libc::c_ulong = 0xc008561b;
const SET_CONTROL: libc::c_ulong = 0xc008561c;
const QUERY_CAP: libc::c_ulong = 0x80685600;
pub(crate) const BACKLIGHT_COMPENSATION: u32 = 0x0098091c;
pub(crate) const WIDE_DYNAMIC_RANGE: u32 = 0x009a0915;
pub(crate) const IMAGE_STABILIZATION: u32 = 0x009a0916;
pub(crate) const HDR_SENSOR_MODE: u32 = 0x009a0924;
pub(crate) const HDR_BACKLIGHT_NAME: &str = "HDR";
// Logilux profile ID outside the V4L2 control ID mask.
pub(crate) const SHOW_MODE: u32 = 0x1000_0006;
fn open(path: &Path, write: bool) -> Result<File> {
    Ok(OpenOptions::new()
        .read(true)
        .write(write)
        .custom_flags(libc::O_NONBLOCK | libc::O_CLOEXEC)
        .open(path)?)
}
fn ioctl<T>(file: &File, request: libc::c_ulong, data: &mut T) -> std::io::Result<()> {
    // SAFETY: callers pair each repr(C) Linux V4L2 ABI structure with its exact ioctl request.
    if unsafe { libc::ioctl(file.as_raw_fd(), request, data as *mut T) } < 0 {
        Err(std::io::Error::last_os_error())
    } else {
        Ok(())
    }
}
fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(&bytes[..bytes.iter().position(|b| *b == 0).unwrap_or(bytes.len())])
        .into_owned()
}
fn current(file: &File, id: u32) -> Result<i32> {
    let mut c = Control { id, value: 0 };
    ioctl(file, GET_CONTROL, &mut c)?;
    Ok(c.value)
}
fn control_registered(file: &File, id: u32) -> Result<bool> {
    // SAFETY: QueryControl consists of integer and byte-array fields.
    let mut query: QueryControl = unsafe { std::mem::zeroed() };
    query.id = id;
    match ioctl(file, QUERY_CONTROL, &mut query) {
        Ok(()) if query.id == id => Ok(true),
        Ok(()) => Err(Error::Protocol(
            "Camera returned a different control ID".into(),
        )),
        Err(error) if error.raw_os_error() == Some(libc::EINVAL) => Ok(false),
        Err(error) => Err(error.into()),
    }
}
pub fn controls(path: &Path) -> Result<Vec<CameraControl>> {
    let file = open(path, false)?;
    controls_on_file(&file)
}
fn controls_on_file(file: &File) -> Result<Vec<CameraControl>> {
    let mut result = Vec::new();
    let mut previous = 0;
    for _ in 0..512 {
        // SAFETY: zero is a valid initial representation for this integer/byte-array ABI.
        let mut q: QueryControl = unsafe { std::mem::zeroed() };
        q.id = previous | 0x80000000;
        if let Err(e) = ioctl(file, QUERY_CONTROL, &mut q) {
            if e.raw_os_error() == Some(libc::EINVAL) {
                return Ok(result);
            }
            return Err(e.into());
        }
        if q.id <= previous {
            return Err(Error::Protocol(
                "Camera returned a non-increasing control list".into(),
            ));
        }
        previous = q.id;
        if !matches!(q.kind, 1 | 2 | 3 | 9) || q.flags & 1 != 0 {
            continue;
        }
        let mut menu = BTreeMap::new();
        if matches!(q.kind, 3 | 9) {
            if q.maximum as i64 - q.minimum as i64 > 4096 {
                return Err(Error::Protocol("Camera menu exceeds size limits".into()));
            }
            for index in q.minimum..=q.maximum {
                let mut m = QueryMenu {
                    id: q.id,
                    index: index as u32,
                    name: [0; 32],
                    reserved: 0,
                };
                match ioctl(file, QUERY_MENU, &mut m) {
                    Ok(()) => {
                        let label = if q.kind == 9 {
                            i64::from_ne_bytes(m.name[..8].try_into().expect("eight bytes"))
                                .to_string()
                        } else {
                            text(&m.name)
                        };
                        menu.insert(index, label);
                    }
                    Err(e) if e.raw_os_error() == Some(libc::EINVAL) => {}
                    Err(e) => return Err(e.into()),
                }
            }
        }
        result.push(CameraControl {
            id: q.id,
            name: text(&q.name),
            kind: q.kind,
            minimum: q.minimum,
            maximum: q.maximum,
            step: q.step,
            default: q.default,
            current: current(file, q.id).ok(),
            flags: q.flags,
            menu,
        });
    }
    Err(Error::Protocol(
        "Camera control enumeration exceeded its limit".into(),
    ))
}
pub fn find_node(device: &Device) -> Result<PathBuf> {
    find_node_in(device, Path::new("/sys"), Path::new("/dev"), capture_bus)
}
fn capture_bus(path: &Path) -> Result<Option<String>> {
    let file = open(path, false)?;
    // SAFETY: Capability contains only integers and byte arrays.
    let mut cap: Capability = unsafe { std::mem::zeroed() };
    ioctl(&file, QUERY_CAP, &mut cap)?;
    let caps = if cap.capabilities & 0x80000000 != 0 {
        cap.device_caps
    } else {
        cap.capabilities
    };
    Ok((caps & 1 != 0).then(|| text(&cap.bus)))
}
fn find_node_in(
    device: &Device,
    sysfs: &Path,
    dev: &Path,
    probe: impl Fn(&Path) -> Result<Option<String>>,
) -> Result<PathBuf> {
    select_capture_in(device, sysfs, dev, None, probe).map(|(path, _)| path)
}
fn select_capture_in<T>(
    device: &Device,
    sysfs: &Path,
    dev: &Path,
    preview_connection: Option<&str>,
    probe: impl Fn(&Path) -> Result<Option<T>>,
) -> Result<(PathBuf, T)> {
    // Bind identity to a physical USB unit before considering node access. A
    // denied/disconnected selected unit must never fall back to another one.
    let (fresh, locations) = crate::devices::discover_with_video_locations(sysfs);
    let selected_usb = locations
        .get(&device.id)
        .filter(|_| {
            fresh
                .iter()
                .any(|d| d.id == device.id && d.usb_id == device.usb_id && d.kind == "CAMERA")
        })
        .ok_or_else(|| {
            Error::Unavailable(
                "No video interface matches this camera's current identity; refresh devices".into(),
            )
        })?;
    verify_preview_connection(selected_usb, preview_connection)?;
    let entries = fs::read_dir(sysfs.join("class/video4linux"))
        .map_err(|e| Error::Unavailable(format!("Video devices: {e}")))?;
    let mut matches = Vec::new();
    let mut busy = None;
    for entry in entries.flatten() {
        let Some(usb) = crate::devices::video::usb_parent(&entry.path().join("device")) else {
            continue;
        };
        if &usb != selected_usb {
            continue;
        }
        let path = dev.join(entry.file_name());
        match probe(&path) {
            Ok(Some(opened)) => {
                if crate::devices::video::usb_parent(&entry.path().join("device")).as_ref()
                    != Some(selected_usb)
                {
                    return Err(Error::Unavailable(
                        "Video node changed USB identity while opening capture".into(),
                    ));
                }
                matches.push((path, opened));
            }
            Err(Error::Io(error))
                if preview_connection.is_some() && error.raw_os_error() == Some(libc::EBUSY) =>
            {
                busy = Some(Error::Io(error));
            }
            _ => {}
        }
    }
    let (fresh_after, locations_after) = crate::devices::discover_with_video_locations(sysfs);
    if locations_after.get(&device.id) != Some(selected_usb)
        || !fresh_after
            .iter()
            .any(|d| d.id == device.id && d.usb_id == device.usb_id && d.kind == "CAMERA")
    {
        return Err(Error::Unavailable(
            "Camera identity changed while opening capture".into(),
        ));
    }
    verify_preview_connection(selected_usb, preview_connection)?;
    match matches.len() {
        1 => Ok(matches.remove(0)),
        0 => Err(busy.unwrap_or_else(|| {
            Error::Unavailable("No accessible capture node matches this camera's identity".into())
        })),
        _ => Err(Error::Unavailable(
            "Multiple capture nodes match this camera; select a unique interface".into(),
        )),
    }
}
fn verify_preview_connection(usb: &Path, expected: Option<&str>) -> Result<()> {
    if let Some(expected) = expected
        && !crate::devices::video::UsbInstance::read(usb)
            .is_ok_and(|instance| instance.to_string() == expected)
    {
        return Err(Error::Unavailable(
            "Camera connection changed since preview was reserved. Refresh devices and retry preview."
                .into(),
        ));
    }
    Ok(())
}
/// Compare the open file object with the current node without following a new link.
fn opened_node_is_current(file: &File, path: &Path) -> Result<bool> {
    use std::os::unix::fs::MetadataExt;
    let opened = file.metadata()?;
    let current = fs::symlink_metadata(path)?;
    Ok((opened.dev(), opened.ino(), opened.rdev())
        == (current.dev(), current.ino(), current.rdev()))
}
/// Return the validated open file description, never reopen a resolved path.
fn open_capture_node(
    device: &Device,
    write: bool,
    preview_connection: Option<&str>,
) -> Result<(PathBuf, File)> {
    use std::os::unix::fs::{FileTypeExt, MetadataExt};
    let (path, file) = select_capture_in(
        device,
        Path::new("/sys"),
        Path::new("/dev"),
        preview_connection,
        |path| {
            let file = OpenOptions::new()
                .read(true)
                .write(write)
                .custom_flags(libc::O_NONBLOCK | libc::O_CLOEXEC | libc::O_NOFOLLOW)
                .open(path)?;
            // SAFETY: this V4L2 ABI contains only integers and byte arrays.
            let mut cap: Capability = unsafe { std::mem::zeroed() };
            ioctl(&file, QUERY_CAP, &mut cap)?;
            let bits = if cap.capabilities & 0x80000000 != 0 {
                cap.device_caps
            } else {
                cap.capabilities
            };
            Ok((bits & 1 != 0 && bits & 0x04000000 != 0).then_some(file))
        },
    )?;
    let meta = file.metadata()?;
    if !meta.file_type().is_char_device() {
        return Err(Error::Unavailable(
            "Camera capture node is not a character device".into(),
        ));
    }
    if !opened_node_is_current(&file, &path)? {
        return Err(Error::Unavailable(
            "Camera node was replaced after opening".into(),
        ));
    }
    let name = path
        .file_name()
        .ok_or_else(|| Error::Unavailable("Camera node name is missing".into()))?;
    let dev = fs::read_to_string(Path::new("/sys/class/video4linux").join(name).join("dev"))?;
    let (major, minor) = dev
        .trim()
        .split_once(':')
        .ok_or_else(|| Error::Unavailable("Camera device number is malformed".into()))?;
    let major: u32 = major
        .parse()
        .map_err(|_| Error::Unavailable("Camera device number is malformed".into()))?;
    let minor: u32 = minor
        .parse()
        .map_err(|_| Error::Unavailable("Camera device number is malformed".into()))?;
    if meta.rdev() != libc::makedev(major, minor) {
        return Err(Error::Unavailable(
            "Camera node identity changed while opening".into(),
        ));
    }
    Ok((path, file))
}
fn open_capture(device: &Device, connection: &str) -> Result<File> {
    open_capture_node(device, true, Some(connection)).map(|(_, file)| file)
}
fn connection_in(file: &File, path: &Path, sysfs: &Path) -> Result<String> {
    use std::os::unix::fs::MetadataExt;
    if !opened_node_is_current(file, path)? {
        return Err(Error::Unavailable("Camera node was replaced".into()));
    }
    let name = path
        .file_name()
        .ok_or_else(|| Error::Unavailable("Camera node name is missing".into()))?;
    let interface = sysfs.join("class/video4linux").join(name).join("device");
    let usb = crate::devices::video::usb_parent(&interface)
        .ok_or_else(|| Error::Unavailable("Camera USB connection is missing".into()))?;
    let generation = crate::devices::video::UsbInstance::read(&usb)?;
    if crate::devices::video::usb_parent(&interface).as_ref() != Some(&usb)
        || !opened_node_is_current(file, path)?
    {
        return Err(Error::Unavailable(
            "Camera connection changed while checking identity".into(),
        ));
    }
    let node = file.metadata()?;
    Ok(format!(
        "{}:{}:{}:{generation}",
        node.dev(),
        node.ino(),
        node.rdev()
    ))
}
pub(crate) fn firmware_supported(device: &Device) -> bool {
    device.kind == "CAMERA" && matches!(device.usb_id.as_str(), "046d:0893" | "046d:0944")
}

/// Run only in the owned camera helper.
fn read_firmware(device: &Device, expected_usb: &str) -> Result<[u8; 4]> {
    if !firmware_supported(device) {
        return Err(Error::Unavailable(
            "Camera firmware reporting is unavailable for this model".into(),
        ));
    }
    let (path, file) = open_capture_node(device, false, Some(expected_usb))?;
    let sysfs = Path::new("/sys");
    let connection = connection_in(&file, &path, sysfs)?;
    let version = logitech::read_application_firmware(&file, &path)?;
    if connection_in(&file, &path, sysfs)? != connection {
        return Err(Error::Unavailable(
            "Camera connection changed while reading firmware".into(),
        ));
    }
    Ok(version)
}

/// Run only in an owned deadline-bounded child; never on the service thread.
pub fn read_device(device: &Device) -> Result<(String, Vec<CameraControl>)> {
    use control::ControlIo;

    let mut camera = control::NativeControlIo::open(device, false)?;
    let connection = camera.connection()?;
    let controls = camera.controls()?;
    if camera.connection()? != connection {
        return Err(Error::Unavailable(
            "Camera connection changed while reading controls".into(),
        ));
    }
    Ok((connection, controls))
}
#[cfg(test)]
mod node_identity_tests {
    use super::*;
    #[test]
    fn firmware_inventory_requires_a_documented_camera_model() {
        let t = tempfile::tempdir().unwrap();
        usb_video(t.path(), "5-2", "", &["video4"]);
        let usb = t.path().join("devices/usb5/5-2");
        for (product, expected) in [
            ("0893", true),
            ("0944", true),
            ("086b", false),
            ("091d", false),
        ] {
            fs::write(usb.join("idProduct"), product).unwrap();
            let mut device = crate::devices::discover(t.path()).remove(0);
            assert_eq!(firmware_supported(&device), expected, "{product}");
            device.kind = "HEADSET".into();
            assert!(!firmware_supported(&device));
        }
    }

    #[test]
    fn connection_proof_changes_when_same_port_usb_device_is_reenumerated() {
        let t = tempfile::tempdir().unwrap();
        usb_video(t.path(), "5-2", "SAME-SERIAL", &["video4"]);
        let usb = t.path().join("devices/usb5/5-2");
        fs::write(usb.join("busnum"), "5").unwrap();
        fs::write(usb.join("devnum"), "10").unwrap();
        let dev = t.path().join("dev");
        fs::create_dir(&dev).unwrap();
        let path = dev.join("video4");
        fs::write(&path, "fixture").unwrap();
        let file = File::open(&path).unwrap();
        let id = crate::devices::discover(t.path()).remove(0).id;
        let first = connection_in(&file, &path, t.path()).unwrap();
        let first_usb = crate::devices::video::instances(t.path())[&id];
        fs::write(usb.join("devnum"), "11").unwrap();
        let second = connection_in(&file, &path, t.path()).unwrap();
        assert_ne!(first_usb, crate::devices::video::instances(t.path())[&id]);
        assert_eq!(crate::devices::discover(t.path()).remove(0).id, id);
        assert_ne!(
            first, second,
            "stable catalogue identity must not authorize an old connection's write"
        );
    }
    #[test]
    fn replacing_a_node_with_the_same_device_number_does_not_replace_the_open_file() {
        let t = tempfile::tempdir().unwrap();
        let path = t.path().join("node");
        fs::write(&path, "first").unwrap();
        let file = File::open(&path).unwrap();
        assert!(opened_node_is_current(&file, &path).unwrap());
        fs::remove_file(&path).unwrap();
        fs::write(&path, "replacement").unwrap();
        assert!(!opened_node_is_current(&file, &path).unwrap());
    }
    #[test]
    fn reassigned_video_node_cannot_escape_through_the_selected_units_metadata_node() {
        let t = tempfile::tempdir().unwrap();
        usb_video(t.path(), "5-2", "BRIO-A", &["video4", "video5"]);
        usb_video(t.path(), "5-3", "BRIO-B", &["video6"]);
        let cameras = crate::devices::discover(t.path());
        let selected = cameras.iter().find(|d| d.id.ends_with("5-2")).unwrap();
        let result = select_capture_in(selected, t.path(), Path::new("/fake-dev"), None, |path| {
            if !path.ends_with("video4") {
                return Ok(None);
            }
            let link = t.path().join("class/video4linux/video4/device");
            fs::remove_file(&link)?;
            std::os::unix::fs::symlink(t.path().join("devices/usb5/5-3/5-3:1.0"), link)?;
            Ok(Some(()))
        });
        assert!(
            result.is_err(),
            "A reassigned video node must not become the selected camera"
        );
    }
    #[test]
    fn capture_selection_keeps_the_opened_payload_instead_of_reopening_a_path() {
        use std::io::Read;
        let t = tempfile::tempdir().unwrap();
        usb_video(t.path(), "5-2", "BRIO-A", &["video4"]);
        let dev = t.path().join("dev");
        fs::create_dir(&dev).unwrap();
        fs::write(dev.join("video4"), "opened-selected-node").unwrap();
        let camera = crate::devices::discover(t.path()).remove(0);
        let (_, mut file) = select_capture_in(&camera, t.path(), &dev, None, |path| {
            let file = File::open(path)?;
            fs::remove_file(path)?;
            Ok(Some(file))
        })
        .unwrap();
        let mut contents = String::new();
        file.read_to_string(&mut contents).unwrap();
        assert_eq!(contents, "opened-selected-node");
        assert!(!dev.join("video4").exists());
    }
    #[test]
    fn preview_reservation_rejects_same_id_reenumeration_before_and_during_probe() {
        let t = tempfile::tempdir().unwrap();
        usb_video(t.path(), "5-2", "", &["video4"]);
        let usb = t.path().join("devices/usb5/5-2");
        fs::write(usb.join("busnum"), "5").unwrap();
        fs::write(usb.join("devnum"), "10").unwrap();
        let camera = crate::devices::discover(t.path()).remove(0);
        let old = crate::devices::video::instances(t.path())[&camera.id].to_string();
        let dev = Path::new("/fake-dev");

        let interrupted = select_capture_in(&camera, t.path(), dev, Some(&old), |_| {
            fs::write(usb.join("devnum"), "11")?;
            Ok(Some(()))
        });
        assert!(
            interrupted
                .unwrap_err()
                .to_string()
                .contains("connection changed")
        );
        assert_eq!(crate::devices::discover(t.path()).remove(0).id, camera.id);
        let stale = select_capture_in::<()>(&camera, t.path(), dev, Some(&old), |_| {
            panic!("a stale reservation must be rejected before probing nodes")
        });
        assert!(
            stale
                .unwrap_err()
                .to_string()
                .contains("connection changed")
        );
        let fresh = crate::devices::video::instances(t.path())[&camera.id].to_string();
        assert_eq!(
            select_capture_in(&camera, t.path(), dev, Some(&fresh), |_| Ok(Some(())))
                .unwrap()
                .0,
            dev.join("video4")
        );
    }

    #[test]
    fn preview_open_preserves_busy_from_the_selected_camera_only() {
        let t = tempfile::tempdir().unwrap();
        usb_video(t.path(), "5-2", "BRIO-A", &["video4", "video5"]);
        usb_video(t.path(), "5-3", "BRIO-B", &["video6"]);
        let usb = t.path().join("devices/usb5/5-2");
        fs::write(usb.join("busnum"), "5").unwrap();
        fs::write(usb.join("devnum"), "10").unwrap();
        let cameras = crate::devices::discover(t.path());
        let camera = cameras.iter().find(|d| d.id.ends_with("5-2")).unwrap();
        let instance = crate::devices::video::instances(t.path())[&camera.id].to_string();
        let dev = Path::new("/fake-dev");
        let probe = |path: &Path| {
            assert!(!path.ends_with("video6"), "do not probe another camera");
            if path.ends_with("video4") {
                return Err(std::io::Error::from_raw_os_error(libc::EBUSY).into());
            }
            Ok(None::<()>)
        };
        let error = select_capture_in(camera, t.path(), dev, Some(&instance), probe).unwrap_err();
        assert!(matches!(error, Error::Io(e) if e.raw_os_error() == Some(libc::EBUSY)));

        let available = select_capture_in(camera, t.path(), dev, Some(&instance), |path| {
            if path.ends_with("video5") {
                Ok(Some(()))
            } else {
                probe(path)
            }
        })
        .unwrap();
        assert_eq!(available.0, dev.join("video5"));
    }

    #[test]
    fn identity_change_during_capture_probe_rejects_the_opened_candidate() {
        let t = tempfile::tempdir().unwrap();
        usb_video(t.path(), "5-2", "BRIO-A", &["video4"]);
        let camera = crate::devices::discover(t.path()).remove(0);
        assert!(
            select_capture_in(&camera, t.path(), Path::new("/fake-dev"), None, |_| {
                fs::write(t.path().join("devices/usb5/5-2/serial"), "BRIO-B")?;
                Ok(Some(()))
            })
            .is_err()
        );
    }

    pub(super) fn usb_video(root: &Path, port: &str, serial: &str, names: &[&str]) {
        let usb = root.join("devices/usb5").join(port);
        let interface = usb.join(format!("{port}:1.0"));
        fs::create_dir_all(&interface).unwrap();
        for (name, value) in [
            ("idVendor", "046d"),
            ("idProduct", "086b"),
            ("serial", serial),
        ] {
            fs::write(usb.join(name), value).unwrap();
        }
        for name in names {
            let entry = root.join("class/video4linux").join(name);
            fs::create_dir_all(&entry).unwrap();
            std::os::unix::fs::symlink(&interface, entry.join("device")).unwrap();
        }
    }

    #[test]
    fn video_only_camera_resolves_its_own_capture_node_without_a_serial() {
        let t = tempfile::tempdir().unwrap();
        usb_video(t.path(), "5-2", "", &["video4", "video5"]);
        usb_video(t.path(), "5-3", "", &["video6", "video7"]);
        let devices = crate::devices::discover(t.path());
        let camera = devices.iter().find(|d| d.id.ends_with("5-2")).unwrap();
        let result = find_node_in(camera, t.path(), Path::new("/fake-dev"), |path| {
            Ok((path.ends_with("video4") || path.ends_with("video6"))
                .then(|| "usb-controller".into()))
        })
        .unwrap();
        assert_eq!(result, Path::new("/fake-dev/video4"));
    }

    #[test]
    fn ambiguous_capture_nodes_are_rejected_and_metadata_or_access_failure_are_not_targets() {
        let t = tempfile::tempdir().unwrap();
        usb_video(t.path(), "5-2", "BRIO-A", &["video4", "video5"]);
        let devices = crate::devices::discover(t.path());
        assert!(
            find_node_in(&devices[0], t.path(), Path::new("/fake-dev"), |_| Ok(Some(
                "usb-controller".into()
            )))
            .unwrap_err()
            .to_string()
            .contains("Multiple capture")
        );
        assert!(find_node_in(&devices[0], t.path(), Path::new("/fake-dev"), |_| Ok(None)).is_err());
        assert!(
            find_node_in(&devices[0], t.path(), Path::new("/fake-dev"), |_| Err(
                Error::Unavailable("permission denied".into())
            ))
            .is_err()
        );
    }

    #[test]
    fn inaccessible_selected_composite_camera_never_falls_back_to_another_units_duplicate_serial() {
        let t = tempfile::tempdir().unwrap();
        usb_video(t.path(), "5-2", "duplicate", &["video4"]);
        usb_video(t.path(), "5-3", "duplicate", &["video6"]);
        let hid = t.path().join("devices/usb5/5-2/5-2:1.2/hid");
        fs::create_dir_all(&hid).unwrap();
        fs::write(
            hid.join("uevent"),
            "HID_ID=0003:0000046D:0000086B\nHID_UNIQ=duplicate\n",
        )
        .unwrap();
        let entry = t.path().join("class/hidraw/hidraw4");
        fs::create_dir_all(&entry).unwrap();
        std::os::unix::fs::symlink(&hid, entry.join("device")).unwrap();
        let devices = crate::devices::discover(t.path());
        let camera = devices.iter().find(|d| d.hid_path.is_some()).unwrap();
        let selected = find_node_in(camera, t.path(), Path::new("/fake-dev"), |path| {
            if path.ends_with("video4") {
                Err(Error::Unavailable("permission denied".into()))
            } else {
                Ok(Some("usb-controller".into()))
            }
        });
        assert!(
            selected.is_err(),
            "must never select the accessible other camera: {selected:?}"
        );
        assert_eq!(
            find_node_in(camera, t.path(), Path::new("/fake-dev"), |_| Ok(Some(
                "usb-controller".into()
            )))
            .unwrap(),
            Path::new("/fake-dev/video4")
        );
    }

    #[test]
    fn serial_identity_must_match_exactly_and_never_just_a_suffix() {
        let t = tempfile::tempdir().unwrap();
        usb_video(t.path(), "5-2", "BRIO-A", &["video4"]);
        let mut device = crate::devices::discover(t.path()).remove(0);
        device.id = "046d:086b:other-prefix:BRIO-A".into();
        assert!(
            find_node_in(&device, t.path(), Path::new("/fake-dev"), |_| Ok(Some(
                "usb-controller".into()
            )))
            .is_err()
        );
    }
}
