//! Explicit hardware observations; snapshots can invalidate but never renew proof.
use super::presentation::Feature;
use crate::{
    devices::Device,
    protocol::{Request, Response},
};
use std::{
    collections::{BTreeMap, BTreeSet},
    path::PathBuf,
    time::{SystemTime, UNIX_EPOCH},
};
const HEADSET_OFFLINE: &str = "Headset offline · will retry automatically";

#[derive(Clone, PartialEq, Eq)]
struct Connection {
    usb_id: String,
    hid_path: Option<PathBuf>,
    usb_path: Option<PathBuf>,
    address: Option<crate::devices::registry::HidppAddress>,
}
impl Connection {
    fn compatible(&self, other: &Self) -> bool {
        self.usb_id == other.usb_id
            && self.hid_path == other.hid_path
            && self.usb_path == other.usb_path
            && match (&self.address, &other.address) {
                (None, None) => true,
                (Some(a), Some(b)) => {
                    a.index == b.index
                        && a.bluetooth == b.bluetooth
                        && a.reports == b.reports
                        && a.parent_id == b.parent_id
                        && a.identity
                            .as_ref()
                            .zip(b.identity.as_ref())
                            .is_none_or(|(a, b)| a == b)
                }
                _ => false,
            }
    }
    fn retain_known_identity(&mut self, previous: &Self) {
        if self.compatible(previous)
            && let (Some(current), Some(old)) = (&mut self.address, &previous.address)
            && current.identity.is_none()
        {
            current.identity = old.identity.clone();
        }
    }
}

impl From<&Device> for Connection {
    fn from(device: &Device) -> Self {
        Self {
            usb_id: device.usb_id.clone(),
            hid_path: device.hid_path.clone(),
            usb_path: (device.kind == "CAMERA" || device.hid_path.is_none())
                .then(|| {
                    device
                        .id
                        .split_once(":usb-path:")?
                        .1
                        .split_once(':')
                        .map(|(_, path)| path)
                })
                .flatten()
                .filter(|path| {
                    path.starts_with("devices/")
                        && !std::path::Path::new(path)
                            .components()
                            .any(|c| matches!(c, std::path::Component::ParentDir))
                })
                .map(|path| std::path::Path::new("/sys").join(path)),
            address: device.hidpp.clone(),
        }
    }
}

#[derive(Default)]
pub(super) struct Readings {
    times: BTreeMap<String, SystemTime>,
    connections: BTreeMap<String, Connection>,
    epochs: BTreeMap<String, u64>,
    next_epoch: u64,
    parents: BTreeMap<String, String>,
    issues: BTreeMap<String, &'static str>,
    errors: BTreeMap<String, String>,
    pub(super) proof: BTreeMap<String, BTreeSet<Feature>>,
    pub stale_hidpp: BTreeMap<String, crate::devices::hidpp_controls::HidppState>,
    pub hidpp: BTreeMap<String, crate::devices::hidpp_controls::HidppState>,
    pub headsets: BTreeMap<String, crate::devices::centurion::HeadsetState>,
    pub cameras: BTreeMap<String, Vec<crate::camera::CameraControl>>,
    // Last observed generation is retained through read failures, not treated as proof.
    pub camera_connections: BTreeMap<String, String>,
}

impl Readings {
    pub fn topology_changed(&mut self, paths: &[PathBuf], nodes: &[PathBuf], all: bool) -> bool {
        let targets: Vec<_> = self
            .connections
            .iter()
            .filter(|(_, connection)| {
                all || connection
                    .hid_path
                    .as_ref()
                    .is_some_and(|node| nodes.contains(node))
                    || connection.usb_path.as_ref().is_some_and(|usb| {
                        paths
                            .iter()
                            .any(|path| path.starts_with(usb) || usb.starts_with(path))
                    })
            })
            .map(|(id, _)| id.clone())
            .collect();
        for id in &targets {
            if self.times.contains_key(id) || self.errors.contains_key(id) {
                self.retire(id, "Device connection changed · reading again");
            }
            self.next_epoch = self.next_epoch.wrapping_add(1);
            self.epochs.insert(id.clone(), self.next_epoch);
        }
        !targets.is_empty()
    }
    pub fn connection_epoch(&self, id: &str) -> Option<u64> {
        self.epochs.get(id).copied()
    }
    fn register_epoch(&mut self, id: &str, connection: &Connection) {
        if !self.epochs.contains_key(id)
            || self
                .connections
                .get(id)
                .is_none_or(|old| !old.compatible(connection))
        {
            self.next_epoch = self.next_epoch.wrapping_add(1);
            self.epochs.insert(id.into(), self.next_epoch);
        }
    }
    pub fn current_stamp(&self, id: &str) -> Option<SystemTime> {
        (!self.issues.contains_key(id))
            .then(|| self.times.get(id).copied())
            .flatten()
    }
    pub fn camera_apply_connection(&self, id: &str) -> Option<&str> {
        // A refresh leaves the previous controls in place. Failure and
        // topology invalidation retire them even if the generation is cached.
        self.cameras.get(id)?;
        self.camera_connections.get(id).map(String::as_str)
    }
    pub fn loading(&mut self, id: &str) {
        if !self.cameras.contains_key(id)
            && !self.stale_hidpp.contains_key(id)
            && self.status(id) != Some(HEADSET_OFFLINE)
        {
            self.issues.insert(id.into(), "Reading device…");
        }
    }
    pub fn clear_loading(&mut self, id: &str) {
        if self.issues.get(id) == Some(&"Reading device…") {
            self.issues.remove(id);
        }
    }
    fn scope(&self, id: &str) -> Vec<String> {
        std::iter::once(id.to_owned())
            .chain(
                self.parents
                    .iter()
                    .filter(|(_, parent)| parent.as_str() == id)
                    .map(|(child, _)| child.clone()),
            )
            .collect()
    }
    fn retire(&mut self, id: &str, reason: &'static str) {
        self.errors.remove(id);
        self.proof.remove(id);
        self.cameras.remove(id);
        self.headsets.remove(id);
        self.hidpp.remove(id);
        self.stale_hidpp.remove(id);
        self.issues.insert(id.into(), reason);
    }
    pub fn headset_settings_changed(&mut self, id: &str) {
        self.retire(id, "Headset settings changed · reading again");
    }
    pub fn onboard_settings_changed(&mut self, id: &str) {
        self.retire(id, "Onboard settings changed · reading again");
    }
    pub fn invalidate_read(&mut self, id: &str) {
        for target in self.scope(id) {
            self.retire(&target, "Read failed · read again");
        }
    }
    pub fn error_detail(&self, id: &str) -> Option<&str> {
        self.errors.get(id).map(String::as_str)
    }
    pub fn failed(&mut self, id: &str, error: &str) {
        self.invalidate_read(id);
        self.errors
            .insert(id.into(), error.chars().take(512).collect());
    }
    pub fn headset_offline(&mut self, id: &str) {
        self.retire(id, HEADSET_OFFLINE);
    }
    pub fn failed_paired_read(&mut self, id: &str, error: &str) {
        if let Some(state) = self.hidpp.remove(id) {
            self.stale_hidpp.insert(id.into(), state);
        }
        self.proof.remove(id);
        let reason = if self.stale_hidpp.contains_key(id) {
            "Last reading · settings may have changed"
        } else {
            "Read failed · read again"
        };
        self.issues.insert(id.into(), reason);
        self.errors
            .insert(id.into(), error.chars().take(512).collect());
    }
    pub fn status(&self, id: &str) -> Option<&'static str> {
        self.issues.get(id).copied()
    }
    pub fn observe_for(&mut self, request: Option<&Request>, response: &Response, at: SystemTime) {
        if let (
            Some(
                Request::ProbeDevice { device_id } | Request::AutomaticReadDevice { device_id, .. },
            ),
            Response::HidppStates(entries),
        ) = (request, response)
        {
            for previous in self.scope(device_id) {
                if !entries.iter().any(|e| e.device.id == previous) {
                    self.retire(
                        &previous,
                        "Receiver no longer reports this device · read again",
                    );
                }
            }
            self.times.insert(device_id.clone(), at);
            self.issues.remove(device_id);
            self.errors.remove(device_id);
        }
        self.observe(response, at);
    }
    pub fn observe(&mut self, response: &Response, at: SystemTime) {
        match response {
            Response::HeadsetState { device_id, state } => {
                self.issues.remove(device_id);
                self.errors.remove(device_id);
                self.headsets.insert(device_id.clone(), state.clone());
                let mut f = BTreeSet::new();
                if state.battery.is_some() {
                    f.insert(Feature::Battery);
                }
                if state.sidetone.is_some() {
                    f.insert(Feature::Sidetone);
                }
                if state.sleep_minutes.is_some() {
                    f.insert(Feature::Sleep);
                }
                if state.mic_led.is_some() {
                    f.insert(Feature::MicLed);
                }
                if state.hardware_mic_muted.is_some() {
                    f.insert(Feature::MicMute);
                }
                if state.battery_saver.is_some() {
                    f.insert(Feature::BatterySaver);
                }
                if state.prompt_frequency.is_some() || state.prompt_sound.is_some() {
                    f.insert(Feature::AudioPrompts);
                }
                if state.onboard_eq.is_some()
                    || state.onboard_parametric_eq.is_some()
                    || state.onboard_parametric_slots.is_some()
                {
                    f.insert(Feature::OnboardEq);
                }
                if state.lighting.is_some() || !state.signature_lighting.is_empty() {
                    f.insert(Feature::Lighting);
                }
                self.times.insert(device_id.clone(), at);
                self.proof.insert(device_id.clone(), f);
            }
            Response::CameraControls {
                device_id,
                controls,
                connection,
            } => {
                if self
                    .camera_connections
                    .get(device_id)
                    .is_some_and(|old| old != connection)
                {
                    self.next_epoch = self.next_epoch.wrapping_add(1);
                    self.epochs.insert(device_id.clone(), self.next_epoch);
                }
                self.camera_connections
                    .insert(device_id.clone(), connection.clone());
                self.cameras.insert(device_id.clone(), controls.clone());
                self.times.insert(device_id.clone(), at);
                self.issues.remove(device_id);
                self.errors.remove(device_id);
                self.proof.insert(
                    device_id.clone(),
                    if controls.iter().any(|control| control.current.is_some()) {
                        BTreeSet::from([Feature::Image])
                    } else {
                        BTreeSet::new()
                    },
                );
            }
            Response::HidppStates(entries) | Response::LightingControlAcknowledged(entries) => {
                for entry in entries {
                    let id = &entry.device.id;
                    self.issues.remove(id);
                    self.errors.remove(id);
                    self.stale_hidpp.remove(id);
                    let mut connection = Connection::from(&entry.device);
                    if let Some(previous) = self.connections.get(id) {
                        connection.retain_known_identity(previous);
                    }
                    self.register_epoch(id, &connection);
                    self.connections.insert(id.clone(), connection);
                    if let Some(parent) = entry
                        .device
                        .hidpp
                        .as_ref()
                        .and_then(|a| a.parent_id.as_ref())
                    {
                        self.parents.insert(id.clone(), parent.clone());
                    } else {
                        self.parents.remove(id);
                    }
                    let s = &entry.state;
                    let mut f = BTreeSet::new();
                    if s.identity.is_some() || s.name.is_some() {
                        f.insert(Feature::Identity);
                    }
                    if s.battery.is_some() {
                        f.insert(Feature::Battery);
                    }
                    if s.dpi.is_some() {
                        f.insert(Feature::Dpi);
                    }
                    if s.report_rate.is_some() {
                        f.insert(Feature::ReportRate);
                    }
                    if s.illumination.is_some()
                        || s.lighting.as_ref().is_some_and(|l| !l.zones.is_empty())
                    {
                        f.insert(Feature::Lighting);
                    }
                    self.times.insert(id.clone(), at);
                    self.proof.insert(id.clone(), f);
                    self.hidpp.insert(id.clone(), s.clone());
                }
            }
            Response::Snapshot(snapshot) => {
                self.camera_connections.retain(|id, _| {
                    snapshot
                        .devices
                        .iter()
                        .any(|d| d.id == *id && d.kind == "CAMERA")
                });
                let mut connections: BTreeMap<_, _> = snapshot
                    .devices
                    .iter()
                    .map(|d| (d.id.clone(), Connection::from(d)))
                    .collect();
                let read_ids: BTreeSet<_> = self
                    .times
                    .keys()
                    .chain(self.errors.keys())
                    .cloned()
                    .collect();
                for id in read_ids {
                    match connections.get(&id) {
                        None => self.retire(&id, "Connection interrupted · read again"),
                        Some(current)
                            if self
                                .connections
                                .get(&id)
                                .is_some_and(|old| !old.compatible(current)) =>
                        {
                            self.retire(&id, "Device connection changed · read again");
                        }
                        _ => {}
                    }
                }
                for (id, current) in &mut connections {
                    self.register_epoch(id, current);
                    if let Some(previous) = self.connections.get(id) {
                        current.retain_known_identity(previous);
                    }
                }
                self.epochs.retain(|id, _| connections.contains_key(id));
                self.connections = connections;
            }
            _ => {}
        }
    }
    pub fn last_read(&self, id: &str) -> Option<SystemTime> {
        self.times.get(id).copied()
    }
    pub fn time_label(&self, id: &str) -> String {
        let Some(time) = self.last_read(id) else {
            return "Not read".into();
        };
        let seconds = time
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs() as libc::time_t;
        let mut tm = std::mem::MaybeUninit::<libc::tm>::uninit();
        // SAFETY: localtime_r receives valid independent input/output allocations.
        let value = unsafe {
            if libc::localtime_r(&seconds, tm.as_mut_ptr()).is_null() {
                return "Read this session".into();
            }
            tm.assume_init()
        };
        format!(
            "{:02}:{:02}:{:02}",
            value.tm_hour, value.tm_min, value.tm_sec
        )
    }
    pub fn verified(&self, id: &str, feature: Feature) -> bool {
        self.proof.get(id).is_some_and(|p| p.contains(&feature))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        devices::{
            hidpp::ReportSupport,
            hidpp_controls::{Battery, HidppState},
            registry::{HidppAddress, ProbedDevice},
        },
        protocol::Snapshot,
    };
    use std::{path::PathBuf, time::Duration};
    fn device(id: &str, parent: Option<&str>) -> Device {
        Device {
            id: id.into(),
            model_id: "synthetic".into(),
            name: id.into(),
            kind: "MOUSE".into(),
            usb_id: "046d:ffff".into(),
            hid_path: Some(PathBuf::from("/synthetic/hidraw1")),
            capabilities: vec![],
            status: "Detected".into(),
            battery: None,
            hidpp: Some(HidppAddress {
                index: if parent.is_some() { 1 } else { 255 },
                bluetooth: false,
                reports: ReportSupport {
                    short: true,
                    long: true,
                    very_long: false,
                },
                parent_id: parent.map(str::to_owned),
                identity: Some(id.into()),
            }),
        }
    }
    fn response(devices: &[Device]) -> Response {
        Response::HidppStates(
            devices
                .iter()
                .cloned()
                .map(|device| ProbedDevice {
                    device,
                    state: HidppState {
                        battery: Some(Battery {
                            percent: Some(74),
                            charging: false,
                            level: None,
                        }),
                        ..Default::default()
                    },
                })
                .collect(),
        )
    }
    fn snapshot(devices: Vec<Device>) -> Response {
        Response::Snapshot(Box::new(Snapshot {
            devices,
            ..Default::default()
        }))
    }
    fn at(seconds: u64) -> SystemTime {
        UNIX_EPOCH + Duration::from_secs(seconds)
    }
    #[test]
    fn disappearance_and_reconnect_do_not_restore_old_observations() {
        let d = device("mouse", None);
        let mut r = Readings::default();
        r.observe(&snapshot(vec![d.clone()]), at(50));
        r.observe(&response(std::slice::from_ref(&d)), at(100));
        r.observe(&snapshot(vec![]), at(200));
        assert!(!r.verified("mouse", Feature::Battery));
        assert!(!r.hidpp.contains_key("mouse"));
        assert!(r.status("mouse").is_some());
        assert_eq!(r.last_read("mouse"), Some(at(100)));
        r.observe(&snapshot(vec![d.clone()]), at(300));
        assert!(!r.verified("mouse", Feature::Battery));
        assert!(!r.hidpp.contains_key("mouse"));
        r.observe(&response(&[d]), at(400));
        assert!(r.verified("mouse", Feature::Battery));
        assert!(r.status("mouse").is_none());
        assert_eq!(r.last_read("mouse"), Some(at(400)));
    }
    #[test]
    fn changed_endpoint_retires_proof_but_battery_and_status_changes_do_not() {
        let mut d = device("mouse", None);
        let mut r = Readings::default();
        r.observe(&snapshot(vec![d.clone()]), at(50));
        r.observe(&response(std::slice::from_ref(&d)), at(100));
        d.battery = Some(42);
        d.status = "New descriptive status".into();
        r.observe(&snapshot(vec![d.clone()]), at(200));
        assert!(r.verified("mouse", Feature::Battery));
        d.hid_path = Some(PathBuf::from("/synthetic/hidraw2"));
        r.observe(&snapshot(vec![d]), at(300));
        assert!(!r.verified("mouse", Feature::Battery));
        assert!(!r.hidpp.contains_key("mouse"));
        assert_eq!(r.last_read("mouse"), Some(at(100)));
    }
    #[test]
    fn child_failure_isolated_but_receiver_failure_retires_all_its_children() {
        let a = device("a", Some("receiver"));
        let b = device("b", Some("receiver"));
        let other = device("other", None);
        let mut r = Readings::default();
        r.observe(&response(&[a.clone(), b.clone(), other.clone()]), at(100));
        r.invalidate_read("a");
        assert!(!r.verified("a", Feature::Battery));
        assert!(r.verified("b", Feature::Battery));
        assert!(r.verified("other", Feature::Battery));
        assert_eq!(r.last_read("a"), Some(at(100)));
        r.observe(&response(&[a]), at(200));
        r.invalidate_read("receiver");
        assert!(!r.verified("a", Feature::Battery));
        assert!(!r.verified("b", Feature::Battery));
        assert!(r.verified("other", Feature::Battery));
        assert!(!r.hidpp.contains_key("a"));
        assert!(!r.hidpp.contains_key("b"));
        r.observe(&response(&[b]), at(300));
        assert!(r.verified("b", Feature::Battery));
        assert!(r.status("b").is_none());
        assert!(!r.verified("a", Feature::Battery));
    }
    #[test]
    fn receiver_lighting_reply_keeps_unlisted_paired_devices() {
        let receiver = device("receiver", None);
        let child = device("mouse", Some("receiver"));
        let request = Request::SetHostControl {
            device_id: receiver.id.clone(),
            enabled: true,
        };
        let mut r = Readings::default();
        r.observe(&response(&[receiver.clone(), child]), at(100));
        let reply = response(std::slice::from_ref(&receiver));
        r.observe_for(Some(&request), &reply, at(200));
        assert!(r.verified("mouse", Feature::Battery));
        assert_eq!(r.last_read("receiver"), Some(at(200)));
    }

    #[test]
    fn empty_receiver_scan_replaces_old_children_without_touching_another_receiver() {
        let a = device("a", Some("receiver"));
        let other = device("other", Some("elsewhere"));
        let mut r = Readings::default();
        r.observe(&response(&[a, other]), at(100));
        r.observe_for(
            Some(&Request::ProbeDevice {
                device_id: "receiver".into(),
            }),
            &Response::HidppStates(vec![]),
            at(200),
        );
        assert!(!r.verified("a", Feature::Battery));
        assert!(!r.hidpp.contains_key("a"));
        assert!(r.status("a").is_some());
        assert!(r.verified("other", Feature::Battery));
        assert_eq!(r.last_read("a"), Some(at(100)));
        assert_eq!(r.last_read("receiver"), Some(at(200)));
    }
    #[test]
    fn review_receiver_enrichment_loss_after_successful_rescan_is_not_a_replacement() {
        use crate::devices::registry::{DeviceRegistry, endpoint_device};
        let mut physical = device("receiver", None);
        physical.kind = "RECEIVER".into();
        physical.hidpp.as_mut().unwrap().identity = None;
        let mut registry = DeviceRegistry::default();
        let mut r = Readings::default();
        r.observe(
            &snapshot(registry.devices(std::slice::from_ref(&physical))),
            at(50),
        );
        let request = Request::ProbeDevice {
            device_id: physical.id.clone(),
        };
        for (index, kind, identity, time) in [
            (255, "RECEIVER", "receiver-unit", 100),
            (1, "MOUSE", "child-unit", 200),
        ] {
            let state = HidppState {
                identity: Some(identity.into()),
                kind: Some(kind.into()),
                ..Default::default()
            };
            let entry = ProbedDevice {
                device: endpoint_device(&physical, index, &state),
                state,
            };
            registry.replace(&physical, vec![entry.clone()]);
            r.observe_for(
                Some(&request),
                &Response::HidppStates(vec![entry]),
                at(time),
            );
            assert!(r.status("receiver").is_none());
            r.observe(
                &snapshot(registry.devices(std::slice::from_ref(&physical))),
                at(time + 1),
            );
            assert!(
                r.status("receiver").is_none(),
                "Losing optional receiver enrichment is not a changed connection"
            );
        }
        // Missing optional metadata must not erase known identity for later conflict detection.
        let mut changed = physical;
        changed.hidpp.as_mut().unwrap().identity = Some("different-unit".into());
        r.observe(&snapshot(vec![changed]), at(300));
        assert!(r.status("receiver").is_some());
    }
    #[test]
    fn partial_read_keeps_prior_identity_until_a_conflicting_snapshot_retires_its_values() {
        use crate::devices::registry::endpoint_device;
        let mut physical = device("root", None);
        physical.hidpp.as_mut().unwrap().identity = None;
        let mut r = Readings::default();
        let request = Request::ProbeDevice {
            device_id: "root".into(),
        };
        for (identity, battery, time) in [(Some("first-unit"), 74, 100), (None, 42, 200)] {
            let state = HidppState {
                identity: identity.map(str::to_owned),
                battery: Some(Battery {
                    percent: Some(battery),
                    charging: false,
                    level: None,
                }),
                ..Default::default()
            };
            let entry = ProbedDevice {
                device: endpoint_device(&physical, 255, &state),
                state,
            };
            r.observe_for(
                Some(&request),
                &Response::HidppStates(vec![entry]),
                at(time),
            );
        }
        assert_eq!(r.hidpp["root"].battery.as_ref().unwrap().percent, Some(42));
        assert!(r.verified("root", Feature::Battery));
        physical.hidpp.as_mut().unwrap().identity = Some("different-unit".into());
        r.observe(&snapshot(vec![physical]), at(300));
        assert!(!r.verified("root", Feature::Battery));
        assert!(!r.hidpp.contains_key("root"));
        assert!(r.status("root").is_some());
        assert_eq!(r.last_read("root"), Some(at(200)));
    }
    #[test]
    fn automatic_read_epoch_changes_only_for_a_new_or_changed_connection() {
        let d = device("receiver", None);
        let mut readings = Readings::default();
        readings.observe(&snapshot(vec![d.clone()]), at(1));
        let first = readings
            .connection_epoch(&d.id)
            .expect("initial connection epoch");
        let mut partial = d.clone();
        partial.hidpp.as_mut().unwrap().identity = None;
        readings.observe(&snapshot(vec![partial]), at(2));
        assert_eq!(readings.connection_epoch(&d.id), Some(first));
        readings.observe(&snapshot(vec![]), at(3));
        assert_eq!(readings.connection_epoch(&d.id), None);
        readings.observe(&snapshot(vec![d.clone()]), at(4));
        assert_ne!(readings.connection_epoch(&d.id), Some(first));
    }
    #[test]
    fn coalesced_camera_reconnect_retires_old_values_even_when_snapshot_identity_is_unchanged() {
        let mut d = device("046d:086b:usb-path:abcd:devices/pci/usb1/1-2", None);
        d.kind = "CAMERA".into();
        d.hid_path = None;
        d.hidpp = None;
        let mut readings = Readings::default();
        readings.observe(&snapshot(vec![d.clone()]), at(1));
        readings.observe(
            &Response::CameraControls {
                connection: "fixture-connection-1".into(),
                device_id: d.id.clone(),
                controls: vec![],
            },
            at(2),
        );
        let epoch = readings.connection_epoch(&d.id);
        let changed = readings.topology_changed(
            &[std::path::PathBuf::from(
                "/sys/devices/pci/usb1/1-2/1-2:1.0/video4linux/video0",
            )],
            &[],
            false,
        );
        assert!(
            changed,
            "observed hotplug must trigger a new epoch even when IDs/nodes are reused"
        );
        assert_ne!(readings.connection_epoch(&d.id), epoch);
        assert!(!readings.cameras.contains_key(&d.id));
        assert!(readings.current_stamp(&d.id).is_none());
        assert_eq!(readings.last_read(&d.id), Some(at(2)));
    }
    #[test]
    fn saved_camera_apply_keeps_verified_connection_only_during_a_valid_refresh() {
        let mut camera = device("046d:086b:usb-path:abcd:devices/pci/usb1/1-2", None);
        camera.kind = "CAMERA".into();
        camera.hid_path = None;
        camera.hidpp = None;
        let mut readings = Readings::default();
        readings.observe(&snapshot(vec![camera.clone()]), at(1));
        let controls = Response::CameraControls {
            connection: "fixture-connection".into(),
            device_id: camera.id.clone(),
            controls: vec![],
        };

        readings.loading(&camera.id);
        assert!(readings.camera_apply_connection(&camera.id).is_none());
        readings.observe(&controls, at(2));
        readings.loading(&camera.id);
        assert_eq!(readings.current_stamp(&camera.id), Some(at(2)));
        assert!(readings.status(&camera.id).is_none());
        assert_eq!(
            readings.camera_apply_connection(&camera.id),
            Some("fixture-connection")
        );

        readings.failed(&camera.id, "Camera controls are unavailable");
        readings.loading(&camera.id);
        assert!(readings.camera_apply_connection(&camera.id).is_none());
        readings.observe(&controls, at(3));
        assert!(readings.topology_changed(&["/sys/devices/pci/usb1/1-2".into()], &[], false));
        readings.loading(&camera.id);
        assert!(readings.camera_apply_connection(&camera.id).is_none());
    }
    #[test]
    fn camera_reconnection_retires_errors_from_before_its_first_successful_read() {
        let mut camera = device("046d:086b:usb-path:abcd:devices/pci/usb1/1-2", None);
        camera.kind = "CAMERA".into();
        camera.hid_path = None;
        camera.hidpp = None;
        for observed_hotplug in [false, true] {
            let mut readings = Readings::default();
            readings.observe(&snapshot(vec![camera.clone()]), at(1));
            readings.failed(&camera.id, "Permission denied");
            assert_eq!(readings.error_detail(&camera.id), Some("Permission denied"));
            assert!(readings.last_read(&camera.id).is_none());
            let old_epoch = readings.connection_epoch(&camera.id);
            if observed_hotplug {
                assert!(readings.topology_changed(
                    &["/sys/devices/pci/usb1/1-2".into()],
                    &[],
                    false
                ));
            } else {
                readings.observe(&snapshot(vec![]), at(2));
            }
            readings.observe(&snapshot(vec![camera.clone()]), at(3));
            assert_ne!(readings.connection_epoch(&camera.id), old_epoch);
            assert!(readings.error_detail(&camera.id).is_none());
        }
    }

    #[test]
    fn topology_matching_uses_path_components_and_preserves_a_neighbor_camera() {
        let mut a = device("046d:086b:usb-path:abcd:devices/pci/usb1/1-2", None);
        a.kind = "CAMERA".into();
        a.hid_path = None;
        a.hidpp = None;
        let mut b = a.clone();
        b.id = "046d:086b:usb-path:abcd:devices/pci/usb1/1-20".into();
        let mut readings = Readings::default();
        readings.observe(&snapshot(vec![a.clone(), b.clone()]), at(1));
        for d in [&a, &b] {
            readings.observe(
                &Response::CameraControls {
                    connection: "fixture-connection-1".into(),
                    device_id: d.id.clone(),
                    controls: vec![],
                },
                at(2),
            );
        }
        let other_epoch = readings.connection_epoch(&b.id);
        assert!(readings.topology_changed(&["/sys/devices/pci/usb1/1-2".into()], &[], false));
        assert!(!readings.cameras.contains_key(&a.id));
        assert!(readings.cameras.contains_key(&b.id));
        assert_eq!(readings.connection_epoch(&b.id), other_epoch);
    }
    #[test]
    fn a_hidraw_event_retires_receiver_and_child_observations_on_that_endpoint() {
        let parent = device("receiver", None);
        let child = device("child", Some("receiver"));
        let mut readings = Readings::default();
        readings.observe(&snapshot(vec![parent.clone(), child.clone()]), at(1));
        readings.observe(&response(&[parent.clone(), child.clone()]), at(2));
        assert!(readings.topology_changed(&[], &[parent.hid_path.clone().unwrap()], false));
        assert!(readings.hidpp.is_empty());
        assert!(!readings.verified(&parent.id, Feature::Battery));
        assert!(!readings.verified(&child.id, Feature::Battery));
    }
}
