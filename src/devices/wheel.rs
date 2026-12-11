//! Read the operating range exported by the bound Linux wheel driver.
use super::{Connections, Device, observation::Hid};
use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, fs, io::Read, os::unix::fs::OpenOptionsExt, path::Path};

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct Settings {
    pub range_degrees: u16,
    pub pedal_mode: Option<PedalMode>,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum PedalMode {
    Separate,
    AcceleratorBrake,
    AcceleratorClutch,
}

struct Driver {
    binding: &'static str,
    range_attribute: &'static str,
    bounds: std::ops::RangeInclusive<u16>,
    pedal_modes: bool,
}

impl Driver {
    const LG4FF: Self = Self {
        binding: "logitech",
        range_attribute: "range",
        bounds: 40..=900,
        pedal_modes: true,
    };
    const HIDPP: Self = Self {
        binding: "logitech-hidpp-device",
        range_attribute: "range",
        bounds: 180..=900,
        pedal_modes: false,
    };
    const DIRECT_DRIVE: Self = Self {
        binding: "logitech-dd",
        range_attribute: "wheel_range",
        bounds: 90..=2700,
        pedal_modes: false,
    };
    const TRUEFORCE_PLAYSTATION: Self = Self {
        binding: "logitech-dd",
        ..Self::LG4FF
    };
    const TRUEFORCE_XBOX: Self = Self {
        binding: "logitech-dd",
        ..Self::HIDPP
    };
    const TRUEFORCE_XBOX_DD_ENGINE: Self = Self {
        bounds: 180..=900,
        ..Self::DIRECT_DRIVE
    };

    fn for_device(device: &Device) -> &'static [Self] {
        match device.usb_id.as_str() {
            "046d:c24f" => &[Self::LG4FF],
            "046d:c262" => &[Self::HIDPP],
            "046d:c266" => &[Self::LG4FF, Self::TRUEFORCE_PLAYSTATION],
            "046d:c26e" => &[
                Self::HIDPP,
                Self::TRUEFORCE_XBOX,
                Self::TRUEFORCE_XBOX_DD_ENGINE,
            ],
            "046d:c268" | "046d:c272" | "046d:c276"
                if matches!(
                    device.model_id.as_str(),
                    "pro_racing_wheel" | "rs50_base_drive"
                ) =>
            {
                &[Self::DIRECT_DRIVE]
            }
            _ => &[],
        }
    }

    fn read(&self, path: &Path) -> Option<Settings> {
        let range_degrees = decimal_attribute(&path.join(self.range_attribute))?;
        if !self.bounds.contains(&range_degrees) {
            return None;
        }
        let pedal_mode = if self.pedal_modes {
            match decimal_attribute(&path.join("combine_pedals")) {
                Some(0) => Some(PedalMode::Separate),
                Some(1) => Some(PedalMode::AcceleratorBrake),
                Some(2) => Some(PedalMode::AcceleratorClutch),
                _ => None,
            }
        } else {
            None
        };
        Some(Settings {
            range_degrees,
            pedal_mode,
        })
    }
}

#[cfg(feature = "desktop")]
pub(crate) fn supported(device: &Device) -> bool {
    !Driver::for_device(device).is_empty()
}

pub(crate) fn readbacks(
    sysfs: &Path,
    devices: &[Device],
    connections: &Connections,
) -> BTreeMap<String, Settings> {
    devices
        .iter()
        .filter_map(|device| {
            let drivers = Driver::for_device(device);
            let mut readings =
                connections
                    .physical_interfaces(&device.id)
                    .flat_map(|(node, observed)| {
                        drivers
                            .iter()
                            .filter_map(move |driver| read_interface(sysfs, node, observed, driver))
                    });
            let settings = readings.next()?;
            readings
                .all(|other| other == settings)
                .then(|| (device.id.clone(), settings))
        })
        .collect()
}

fn read_interface(sysfs: &Path, node: &Path, observed: &Hid, driver: &Driver) -> Option<Settings> {
    observed.usb_path()?;
    if !observed
        .text
        .lines()
        .any(|line| line.starts_with("HID_ID=0003:") || line.starts_with("HID_ID=00000003:"))
    {
        return None;
    }
    let endpoint = sysfs
        .join("class/hidraw")
        .join(node.file_name()?)
        .join("device");
    let binding = sysfs
        .canonicalize()
        .ok()?
        .join("bus/hid/drivers")
        .join(driver.binding);
    let driver_link = observed.path().join("driver");
    let current = || {
        fs::canonicalize(&driver_link).as_deref().ok() == Some(binding.as_path())
            && Hid::read(sysfs, &endpoint).as_ref() == Some(observed)
    };
    if !current() {
        return None;
    }
    let settings = driver.read(observed.path())?;
    current().then_some(settings)
}

fn decimal_attribute(path: &Path) -> Option<u16> {
    let file = fs::OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
        .open(path)
        .ok()?;
    if !file.metadata().ok()?.is_file() {
        return None;
    }
    let mut value = String::new();
    file.take(17).read_to_string(&mut value).ok()?;
    let number = value.trim();
    if value.len() > 16 || !number.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    number.parse().ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{os::unix::fs::symlink, path::PathBuf};

    fn interface(sysfs: &Path, node: &str, port: &str, product: &str, driver: &str) -> PathBuf {
        let usb = sysfs.join("devices").join(port);
        let hid = usb.join(node);
        let endpoint = sysfs.join("class/hidraw").join(node);
        let driver = sysfs.join("bus/hid/drivers").join(driver);
        for path in [&hid, &endpoint, &driver] {
            fs::create_dir_all(path).unwrap();
        }
        fs::write(usb.join("idVendor"), "046d\n").unwrap();
        fs::write(usb.join("idProduct"), product).unwrap();
        fs::write(
            hid.join("uevent"),
            format!("HID_ID=0003:0000046D:0000{product}\nHID_UNIQ=same-serial\n"),
        )
        .unwrap();
        symlink(driver, hid.join("driver")).unwrap();
        symlink(&hid, endpoint.join("device")).unwrap();
        hid
    }

    fn discover(sysfs: &Path) -> (Vec<Device>, BTreeMap<String, Settings>) {
        let (devices, connections) = super::super::discover_with_connections(sysfs);
        let settings = readbacks(sysfs, &devices, &connections);
        (devices, settings)
    }

    #[test]
    fn reads_only_matching_wheels_and_their_own_interfaces() {
        let root = tempfile::tempdir().unwrap();
        let sysfs = root.path();
        interface(sysfs, "hidraw1", "1-1", "C24F", "hid-generic");
        let g29 = interface(sysfs, "hidraw2", "1-1", "C24F", "logitech");
        let other_g29 = interface(sysfs, "hidraw3", "1-2", "C24F", "logitech");
        let g920 = interface(sysfs, "hidraw4", "1-3", "C262", "logitech-hidpp-device");
        let xbox_g923 = interface(sysfs, "hidraw5", "1-4", "C26E", "logitech-hidpp-device");
        let playstation_g923 = interface(sysfs, "hidraw6", "1-5", "C266", "logitech");
        for (path, range) in [
            (&g29, "540\n"),
            (&other_g29, "720\n"),
            (&g920, "900\n"),
            (&xbox_g923, "360\n"),
            (&playstation_g923, "450\n"),
        ] {
            fs::write(path.join("range"), range).unwrap();
            fs::write(path.join("combine_pedals"), "1\n").unwrap();
        }
        fs::write(other_g29.join("combine_pedals"), "0\n").unwrap();
        fs::write(playstation_g923.join("combine_pedals"), "2\n").unwrap();
        let (devices, settings) = discover(sysfs);
        let at_port = |port: &str| {
            let id = &devices.iter().find(|d| d.id.ends_with(port)).unwrap().id;
            settings.get(id).map(|s| (s.range_degrees, s.pedal_mode))
        };
        assert_eq!(settings.len(), 5);
        assert_eq!(
            at_port("/1-1"),
            Some((540, Some(PedalMode::AcceleratorBrake)))
        );
        assert_eq!(at_port("/1-2"), Some((720, Some(PedalMode::Separate))));
        assert_eq!(at_port("/1-3"), Some((900, None)));
        assert_eq!(at_port("/1-4"), Some((360, None)));
        assert_eq!(
            at_port("/1-5"),
            Some((450, Some(PedalMode::AcceleratorClutch)))
        );
    }

    #[test]
    fn reads_direct_drive_only_after_identification_and_with_the_right_range_attribute() {
        let root = tempfile::tempdir().unwrap();
        let sysfs = root.path();
        let pro = interface(sysfs, "hidraw1", "1-1", "C272", "logitech-dd");
        let compat = interface(sysfs, "hidraw2", "1-2", "C272", "logitech-dd");
        let rs50 = interface(sysfs, "hidraw3", "1-3", "C276", "logitech-dd");
        let unknown = interface(sysfs, "hidraw4", "1-4", "C272", "logitech-dd");
        let wrong_driver = interface(sysfs, "hidraw5", "1-5", "C268", "logitech-hidpp-device");
        let xbox_rs50 = interface(sysfs, "hidraw6", "1-6", "C276", "logitech-dd");
        for (path, name, range) in [
            (&pro, "Logitech PRO Racing Wheel", "1080"),
            (&compat, "Logitech RS50 Base for PlayStation/PC", "90"),
            (&rs50, "RS50 Base for PlayStation/PC", "2700"),
            (&unknown, "USB Racing Device", "540"),
            (&wrong_driver, "Logitech PRO Racing Wheel", "900"),
            (&xbox_rs50, "RS50 Base for PC", "1440"),
        ] {
            fs::write(path.parent().unwrap().join("product"), name).unwrap();
            fs::write(path.join("wheel_range"), range).unwrap();
            fs::write(path.join("range"), "360").unwrap();
            fs::write(path.join("combine_pedals"), "2").unwrap();
        }
        let (devices, settings) = discover(sysfs);
        let at_port = |port: &str| {
            let device = devices.iter().find(|d| d.id.ends_with(port)).unwrap();
            settings
                .get(&device.id)
                .map(|s| (s.range_degrees, s.pedal_mode))
        };
        assert_eq!(settings.len(), 4);
        assert_eq!(at_port("/1-1"), Some((1080, None)));
        assert_eq!(at_port("/1-2"), Some((90, None)));
        assert_eq!(at_port("/1-3"), Some((2700, None)));
        assert_eq!(at_port("/1-4"), None);
        assert_eq!(at_port("/1-5"), None);
        assert_eq!(at_port("/1-6"), Some((1440, None)));
        fs::write(rs50.join("wheel_range"), "2701").unwrap();
        assert_eq!(discover(sysfs).1.len(), 3);
    }

    #[test]
    fn accepts_the_appropriate_trueforce_g923_engine_and_recognises_boot_modes() {
        let root = tempfile::tempdir().unwrap();
        let sysfs = root.path();
        let playstation = interface(sysfs, "hidraw1", "1-1", "C266", "logitech-dd");
        let xbox = interface(sysfs, "hidraw2", "1-2", "C26E", "logitech-dd");
        let xbox_dd = interface(sysfs, "hidraw3", "1-3", "C26E", "logitech-dd");
        interface(sysfs, "hidraw4", "1-4", "C267", "logitech-dd");
        interface(sysfs, "hidraw5", "1-5", "C26D", "logitech-hidpp-device");
        fs::write(playstation.join("range"), "40").unwrap();
        fs::write(playstation.join("combine_pedals"), "2").unwrap();
        fs::write(xbox.join("range"), "440").unwrap();
        fs::write(xbox_dd.join("wheel_range"), "900").unwrap();
        let (devices, settings) = discover(sysfs);
        assert_eq!(devices.len(), 5);
        assert_eq!(settings.len(), 3);
        assert_eq!(
            devices.iter().filter(|d| d.model_id == "g923_ps4").count(),
            2
        );
        assert_eq!(devices.iter().filter(|d| d.model_id == "g923").count(), 3);
        let at_port = |port: &str| {
            let id = &devices.iter().find(|d| d.id.ends_with(port)).unwrap().id;
            settings.get(id).map(|s| (s.range_degrees, s.pedal_mode))
        };
        assert_eq!(
            at_port("/1-1"),
            Some((40, Some(PedalMode::AcceleratorClutch)))
        );
        assert_eq!(at_port("/1-2"), Some((440, None)));
        assert_eq!(at_port("/1-3"), Some((900, None)));
        fs::write(xbox.join("wheel_range"), "700").unwrap();
        fs::write(xbox_dd.join("wheel_range"), "901").unwrap();
        assert_eq!(discover(sysfs).1.len(), 1);
    }

    #[test]
    fn ignores_invalid_attributes_wrong_binding_and_conflicting_interfaces() {
        let root = tempfile::tempdir().unwrap();
        let sysfs = root.path();
        let wheel = interface(sysfs, "hidraw1", "1-1", "C24F", "logitech");
        for value in [
            "",
            "+540\n",
            "39\n",
            "901\n",
            "540 900\n",
            "00000000000000540\n",
        ] {
            fs::write(wheel.join("range"), value).unwrap();
            assert!(discover(sysfs).1.is_empty(), "{value:?}");
        }
        fs::remove_file(wheel.join("range")).unwrap();
        let foreign_range = sysfs.join("foreign-range");
        fs::write(&foreign_range, "720\n").unwrap();
        symlink(foreign_range, wheel.join("range")).unwrap();
        assert!(discover(sysfs).1.is_empty());
        fs::remove_file(wheel.join("range")).unwrap();
        fs::write(wheel.join("range"), "540\n").unwrap();
        fs::write(wheel.join("combine_pedals"), "3\n").unwrap();
        assert_eq!(discover(sysfs).1.values().next().unwrap().pedal_mode, None);
        let second = interface(sysfs, "hidraw2", "1-1", "C24F", "logitech");
        fs::write(second.join("range"), "360\n").unwrap();
        assert!(discover(sysfs).1.is_empty());
        fs::remove_file(second.join("driver")).unwrap();
        let driver = sysfs.join("devices/other/logitech");
        fs::create_dir_all(&driver).unwrap();
        symlink(driver, second.join("driver")).unwrap();
        assert_eq!(
            discover(sysfs).1.values().next().unwrap().range_degrees,
            540
        );
    }

    #[test]
    fn rejects_a_replacement_at_the_same_port_and_node_between_discovery_and_read() {
        let root = tempfile::tempdir().unwrap();
        let sysfs = root.path();
        let old = interface(sysfs, "hidraw1", "1-1", "C24F", "logitech");
        fs::write(old.join("range"), "540\n").unwrap();
        let (devices, connections) = super::super::discover_with_connections(sysfs);
        assert_eq!(readbacks(sysfs, &devices, &connections).len(), 1);
        fs::rename(sysfs.join("devices/1-1"), sysfs.join("devices/retired")).unwrap();
        fs::remove_file(sysfs.join("class/hidraw/hidraw1/device")).unwrap();
        let replacement = interface(sysfs, "hidraw1", "1-1", "C24F", "logitech");
        fs::write(replacement.join("range"), "900\n").unwrap();
        assert!(readbacks(sysfs, &devices, &connections).is_empty());
        let (current, readings) = discover(sysfs);
        assert_eq!(current[0].id, devices[0].id);
        assert_eq!(readings[&current[0].id].range_degrees, 900);
    }

    #[test]
    fn service_snapshot_refreshes_and_retires_the_wheel_reading() {
        use crate::{
            client::Client,
            protocol::{Request, Response},
            service::Service,
        };
        use std::{
            sync::{
                Arc,
                atomic::{AtomicBool, Ordering},
            },
            thread,
        };

        let root = tempfile::tempdir().unwrap();
        let sysfs = root.path().join("sys");
        let state = root.path().join("state");
        let wheel = interface(&sysfs, "hidraw1", "3-1", "C24F", "logitech");
        let range = wheel.join("range");
        fs::write(&range, "540\n").unwrap();
        let exe = std::env::current_exe().unwrap();
        let service = Service::bind_with_platform(&state, exe.clone(), &exe, &sysfs).unwrap();
        let stop = Arc::new(AtomicBool::new(false));
        let running = stop.clone();
        let handle = thread::spawn(move || service.run_until(running));
        let client = Client::new(&state);
        let first = client.request(Request::Snapshot);
        fs::write(&range, "360\n").unwrap();
        let changed = client.request(Request::Snapshot);
        fs::remove_file(sysfs.join("class/hidraw/hidraw1/device")).unwrap();
        let disconnected = client.request(Request::Snapshot);
        stop.store(true, Ordering::Relaxed);
        handle.join().unwrap().unwrap();

        let (
            Response::Snapshot(first),
            Response::Snapshot(changed),
            Response::Snapshot(disconnected),
        ) = (first.unwrap(), changed.unwrap(), disconnected.unwrap())
        else {
            panic!("expected three snapshot replies");
        };
        let id = &first.devices[0].id;
        assert_eq!(first.wheels[id].range_degrees, 540);
        assert_eq!(changed.wheels[id].range_degrees, 360);
        assert!(disconnected.devices.is_empty());
        assert!(disconnected.wheels.is_empty());
    }
}
