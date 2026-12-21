//! Slot-specific removal on a live modern LIGHTSPEED receiver.
use super::{
    ModernPairingChoice, ModernPairingMethod, PairedSlot, PairingSlot, PairingWindow,
    ReceiverPairingInfo, pairing_feature, read_receiver_feature, read_receiver_inventory_until,
    read_slot_with_feature, slot_bytes,
};
use crate::{
    devices::{
        Connections, Device,
        hidpp::{Feature, Hidpp},
        hidpp_controls::LightingSoftwareIds,
        observation::Hid,
        registry,
        transport::Transport,
    },
    error::{Error, Result},
};
use std::{
    path::{Path, PathBuf},
    sync::atomic::{AtomicBool, Ordering},
    time::{Duration, Instant},
};

const PAIRING_WINDOW: Duration = Duration::from_secs(20);

#[derive(Clone, Eq, PartialEq)]
pub(crate) struct ModernPairingTarget {
    pub choice: ModernPairingChoice,
    wireless_pids: Vec<String>,
    device_type: u8,
    before: Vec<ModernRemovalTarget>,
    feature: Feature,
    receiver: ReceiverPairingInfo,
}

fn target_choices(
    usb_id: &str,
    slots: &[PairingSlot],
    capacity: Option<u8>,
) -> Vec<(ModernPairingChoice, Vec<String>, u8)> {
    let catalogue = crate::devices::Catalog::load();
    let Some(receiver) = catalogue
        .by_usb_id(usb_id)
        .find(|model| model.kind == "RECEIVER")
    else {
        return Vec::new();
    };
    let (Some(family @ ("LS1" | "LS2" | "LS_HYBRID" | "LSX")), Some(role)) = (
        receiver.receiver_family.as_deref(),
        receiver.receiver_kind.as_deref(),
    ) else {
        return Vec::new();
    };
    if capacity.is_none() {
        return Vec::new();
    }
    let (method, kind) = if slots.is_empty() {
        (ModernPairingMethod::Standard, role)
    } else if family == "LS2"
        && role == "KEYBOARD"
        && capacity.is_some_and(|n| n >= 2)
        && matches!(slots, [slot] if slot.device_type == 1)
    {
        (ModernPairingMethod::Dual, "MOUSE")
    } else {
        return Vec::new();
    };
    catalogue
        .models
        .iter()
        .filter_map(|model| {
            let metadata = model.receiver_pairing.as_ref()?;
            let same_family = metadata.family == family;
            let hybrid_family =
                family == "LS_HYBRID" && matches!(metadata.family.as_str(), "LS1" | "LS2");
            if !(same_family || hybrid_family) || model.kind != kind {
                return None;
            }
            if receiver.receiver_is_chargepad && !metadata.chargepad_compatible {
                return None;
            }
            // A restricted receiver, or a target declaring a specific receiver
            // PID, requires the same USB product identity in the native query.
            if (receiver.receiver_restricted_pairing || metadata.receiver_usb_id.is_some())
                && metadata.receiver_usb_id.as_deref() != Some(usb_id)
            {
                return None;
            }
            // The native standard compatibility query compares the receiver's
            // 2 kHz requirement with the device's wireless capability. Dual
            // compatibility on an LS2 keyboard receiver selects LS2 mice.
            if method == ModernPairingMethod::Standard
                && receiver.pairing_supports_2khz
                && !model.pairing_supports_2khz
            {
                return None;
            }
            let wireless_pids: Vec<_> = model
                .usb_ids
                .iter()
                .filter_map(|id| {
                    let pid = id.strip_prefix("046d:")?;
                    pid.starts_with("40").then(|| pid.to_owned())
                })
                .collect();
            if wireless_pids.is_empty() {
                return None;
            }
            Some((
                ModernPairingChoice {
                    model_id: model.model_id.clone(),
                    name: model.name.clone(),
                    activation: metadata.activation,
                    method,
                },
                wireless_pids,
                if kind == "KEYBOARD" { 1 } else { 2 },
            ))
        })
        .collect()
}

/// The complete observed slot record is a connection-bound fingerprint.
/// It is kept in the service, never in the desktop confirmation token.
#[derive(Clone, Eq, PartialEq)]
pub(crate) struct ModernRemovalTarget {
    pub slot: u8,
    pub(super) feature: Feature,
    pub(super) record: PairedSlot,
}

pub(crate) struct ModernRemovalResult {
    pub observed: Option<Vec<PairingSlot>>,
    pub status: String,
}

#[derive(Clone, PartialEq)]
pub(crate) struct ModernReceiverConnection {
    sysfs: PathBuf,
    device: Device,
    observed: Hid,
}

impl ModernReceiverConnection {
    pub(crate) fn observe(
        sysfs: &Path,
        connections: &Connections,
        device: &Device,
    ) -> Result<Self> {
        let address = device
            .hidpp
            .as_ref()
            .filter(|address| {
                address.index == 0xff && address.parent_id.is_none() && !address.bluetooth
            })
            .ok_or_else(|| Error::Unavailable("Select the USB receiver itself".into()))?;
        if !device.usb_id.starts_with("046d:") || !address.reports.available() {
            return Err(Error::Unavailable("No receiver control interface".into()));
        }
        let observed = connections
            .observed_hid(device)
            .filter(|hid| {
                hid.text.lines().any(|line| {
                    line.strip_prefix("HID_ID=")
                        .and_then(|id| id.split(':').next())
                        .and_then(|bus| u16::from_str_radix(bus, 16).ok())
                        == Some(3)
                })
            })
            .ok_or_else(|| Error::Unavailable("The selected USB receiver changed".into()))?;
        let connection = Self {
            sysfs: sysfs.to_owned(),
            device: device.clone(),
            observed: observed.clone(),
        };
        connection.check()?;
        Ok(connection)
    }

    fn connections(&self) -> Connections {
        let mut connections = Connections::default();
        if let Some(path) = self.device.hid_path.clone() {
            connections.insert(path, self.device.id.clone(), self.observed.clone());
        }
        connections
    }

    pub(crate) fn check(&self) -> Result<()> {
        self.connections()
            .owns_hid(&self.sysfs, &self.device)
            .then_some(())
            .ok_or_else(|| Error::Unavailable("The selected USB receiver changed".into()))
    }

    pub(crate) fn matches_physical(&self, connections: &Connections) -> bool {
        connections
            .physical_interfaces(&self.device.id)
            .any(|(_, observed)| self.observed.same_physical_connection(observed))
    }

    pub(crate) fn advertises_pairing(&self) -> Result<bool> {
        super::read_current(
            &self.sysfs,
            &self.connections(),
            &self.device,
            Instant::now() + Duration::from_secs(2),
            |client| Ok(client.feature(super::LIGHTSPEED_PAIRING)?.is_some()),
        )
    }

    pub(crate) fn inspect_slots(&self) -> Result<(Vec<PairingSlot>, Vec<ModernRemovalTarget>)> {
        let deadline = Instant::now() + Duration::from_secs(5);
        let connections = self.connections();
        let slots =
            read_receiver_inventory_until(&self.sysfs, &connections, &self.device, deadline)?;
        let mut targets = Vec::new();
        if !slots.is_empty() {
            let inspection = super::read_current(
                &self.sysfs,
                &connections,
                &self.device,
                deadline,
                |client| {
                    let feature = pairing_feature(client)?;
                    for slot in &slots {
                        match read_slot_with_feature(client, feature, slot.slot) {
                            Ok(record) if same_summary(&record, slot) => {
                                targets.push(ModernRemovalTarget {
                                    slot: slot.slot,
                                    feature,
                                    record,
                                });
                            }
                            Ok(_) | Err(Error::HidppRejected { .. }) => {}
                            Err(error) => return Err(error),
                        }
                    }
                    Ok(())
                },
            );
            // Incomplete identity reads cannot authorize removal. Keep the
            // already observed slot list available for a later refresh.
            if inspection.is_err() {
                targets.clear();
            }
        }
        self.check()?;
        Ok((slots, targets))
    }

    pub(crate) fn pairing_targets(
        &self,
        slots: &[PairingSlot],
        before: &[ModernRemovalTarget],
    ) -> Result<Vec<ModernPairingTarget>> {
        // Only complete identities of the currently observed entries may be
        // presented for a pairing operation. Sleeping, unannounced pairings
        // may still exist; the UI explicitly requires replacement consent.
        if slots.len() != before.len()
            || target_choices(&self.device.usb_id, slots, Some(u8::MAX)).is_empty()
        {
            return Ok(Vec::new());
        }
        let connections = self.connections();
        let (feature, receiver) = super::read_current(
            &self.sysfs,
            &connections,
            &self.device,
            Instant::now() + Duration::from_secs(2),
            |client| {
                let feature = pairing_feature(client)?;
                Ok((feature, read_receiver_feature(client, feature)?))
            },
        )?;
        Ok(
            target_choices(&self.device.usb_id, slots, receiver.pairing_slots)
                .into_iter()
                .map(|(choice, wireless_pids, device_type)| ModernPairingTarget {
                    choice,
                    wireless_pids,
                    device_type,
                    before: before.to_vec(),
                    feature,
                    receiver: receiver.clone(),
                })
                .collect(),
        )
    }

    pub(crate) fn pair(
        &self,
        target: &ModernPairingTarget,
        software_id: u8,
        ids: &mut LightingSoftwareIds,
        cancel: &AtomicBool,
        mut window: impl FnMut(PairingWindow),
    ) -> Result<Option<PairingSlot>> {
        if cancel.load(Ordering::Relaxed) {
            return Ok(None);
        }
        let (slots, current) = self.inspect_slots()?;
        if !self.pairing_targets(&slots, &current)?.contains(target) {
            return Err(Error::Unavailable(
                "The receiver or selected pairing changed. Refresh pairings.".into(),
            ));
        }
        let connections = self.connections();
        let deadline = Instant::now() + Duration::from_secs(3);
        let mut client = registry::open_lighting_verified(
            &self.sysfs,
            &connections,
            &self.device,
            deadline,
            software_id,
            ids,
            false,
        )?;
        let preflight = (|| {
            let feature = pairing_feature(&mut client)?;
            if feature != target.feature
                || read_receiver_feature(&mut client, feature)? != target.receiver
            {
                return Err(Error::Unavailable(
                    "Receiver pairing capability changed".into(),
                ));
            }
            for previous in &target.before {
                if read_slot_with_feature(&mut client, feature, previous.slot)? != previous.record {
                    return Err(Error::Unavailable(
                        "Receiver pairing identity changed".into(),
                    ));
                }
            }
            self.check()
        })();
        if !client.is_healthy() {
            ids.retire(software_id);
        }
        preflight?;
        if cancel.load(Ordering::Relaxed) {
            return Ok(None);
        }
        let mut lock = LockEvents::default();
        let params = match target.choice.method {
            ModernPairingMethod::Standard => [1, 0, 0],
            ModernPairingMethod::Dual => [7, 0, 0],
        };
        client.set_operation_deadline(Some(Instant::now() + Duration::from_secs(2)));
        let opened = client.request_echo_observing(target.feature.index, 2, &params, |report| {
            lock.observe(report, target.feature.index)
        });
        if let Err(error) = opened {
            if !client.is_healthy() {
                ids.retire(software_id);
                drop(client);
                window(PairingWindow::Closing);
                let cleanup = self.close_after_uncertain(target.feature, ids).err();
                return Err(Error::Unavailable(format!("Pairing window acknowledgement unavailable ({error}). {}",cleanup.map_or_else(|| "Receiver acknowledged closing; refresh pairings.".into(), |error| format!("Closing could not be confirmed ({error}); reconnect and refresh pairings.")))));
            }
            return Err(error);
        }
        window(PairingWindow::Open);
        let observed = await_lock(&mut client, target.feature.index, &mut lock, cancel, || {
            self.check()
        });
        window(PairingWindow::Closing);
        if let Err(error) = observed.as_ref() {
            // A receive failure after acknowledged open can leave the window active.
            ids.retire(software_id);
            drop(client);
            let cleanup = self.close_after_uncertain(target.feature, ids);
            return Err(Error::Unavailable(format!(
                "Pairing observation failed ({error}). {}",
                cleanup.err().map_or_else(
                    || "Receiver acknowledged closing; refresh pairings.".into(),
                    |error| format!(
                        "Closing could not be confirmed ({error}); reconnect and refresh pairings."
                    )
                )
            )));
        }
        let closed = observed?;
        // A notification has no command ID and could belong to an earlier
        // window. Always obtain a matching close acknowledgement after an
        // acknowledged open, even when a closed notification ended the wait.
        self.check()?;
        client.set_operation_deadline(Some(Instant::now() + Duration::from_secs(2)));
        let result = client.request(target.feature.index, 3, &[]);
        if !client.is_healthy() {
            ids.retire(software_id);
        }
        result.map_err(|error| Error::Unavailable(format!("Pairing window close could not be confirmed ({error}); reconnect and refresh pairings.")))?;
        drop(client);
        self.check()?;
        let (after, records) = self.inspect_slots()?;
        self.check()?;
        if let Some(error) = closed.filter(|error| *error != 0) {
            return Err(Error::Unavailable(format!(
                "Receiver closed the pairing window with error {error:02x}. Refresh pairings."
            )));
        }
        if !target
            .before
            .iter()
            .all(|previous| records.contains(previous))
        {
            return Err(Error::Unavailable("A previously observed pairing changed. Refresh the receiver before another attempt.".into()));
        }
        let new: Vec<_> = after
            .into_iter()
            .filter(|slot| {
                !target
                    .before
                    .iter()
                    .any(|previous| same_summary(&previous.record, slot))
            })
            .collect();
        if let [slot] = new.as_slice()
            && target.wireless_pids.contains(&slot.wireless_pid)
            && slot.device_type == target.device_type
            && records
                .iter()
                .any(|record| same_summary(&record.record, slot))
        {
            return Ok(Some(slot.clone()));
        }
        if new.is_empty() && cancel.load(Ordering::Relaxed) {
            return Ok(None);
        }
        Err(Error::Unavailable("The selected device was not verified in the observed pairing inventory. Refresh before trying again.".into()))
    }

    fn close_after_uncertain(&self, feature: Feature, ids: &mut LightingSoftwareIds) -> Result<()> {
        self.check()?;
        let id = ids
            .available(None)
            .ok_or_else(|| Error::Unavailable("No safe command ID remains".into()))?;
        let connections = self.connections();
        let mut client = registry::open_lighting_verified(
            &self.sysfs,
            &connections,
            &self.device,
            Instant::now() + Duration::from_secs(2),
            id,
            ids,
            false,
        )?;
        let result = (|| {
            if pairing_feature(&mut client)? != feature {
                return Err(Error::Unavailable(
                    "Receiver pairing feature changed".into(),
                ));
            }
            self.check()?;
            client.request(feature.index, 3, &[])?;
            self.check()
        })();
        if !client.is_healthy() {
            ids.retire(id);
        }
        result
    }

    pub(crate) fn journal_endpoint(&self) -> Result<(&Path, &Hid)> {
        self.check()?;
        let endpoint =
            self.device.hid_path.as_deref().ok_or_else(|| {
                Error::Unavailable("The selected receiver has no HID path".into())
            })?;
        Ok((endpoint, &self.observed))
    }

    pub(crate) fn remove(
        &self,
        target: &ModernRemovalTarget,
        software_id: u8,
        software_ids: &mut LightingSoftwareIds,
    ) -> Result<ModernRemovalResult> {
        let deadline = Instant::now() + Duration::from_secs(5);
        let connections = self.connections();
        let mut client = registry::open_lighting_verified(
            &self.sysfs,
            &connections,
            &self.device,
            deadline,
            software_id,
            software_ids,
            false,
        )?;
        let result = remove_once(&mut client, target, || self.check());
        if !client.is_healthy() {
            software_ids.retire(software_id);
        }
        let status = result?;
        drop(client);
        self.check()?;
        let observed =
            read_receiver_inventory_until(&self.sysfs, &connections, &self.device, deadline).ok();
        self.check()?;
        Ok(ModernRemovalResult { observed, status })
    }
}

#[derive(Default)]
struct LockEvents {
    opened: bool,
    closed: Option<u8>,
}

impl LockEvents {
    fn observe(&mut self, report: &[u8], feature: u8) {
        let length = match report.first() {
            Some(0x10) => 7,
            Some(0x11) => 20,
            Some(0x12) => 64,
            _ => return,
        };
        if report.len() != length || report[1..4] != [0xff, feature, 0] {
            return;
        }
        match report[4] {
            1 => {
                self.opened = true;
                self.closed = None;
            }
            0 if self.opened => self.closed = Some(report[5]),
            _ => {}
        }
    }
}

fn await_lock<T: Transport>(
    client: &mut Hidpp<T>,
    feature: u8,
    lock: &mut LockEvents,
    cancel: &AtomicBool,
    check: impl Fn() -> Result<()>,
) -> Result<Option<u8>> {
    // A command acknowledgement has a software ID, but a lock notification
    // does not. Ignore a closed event until this observation has received an
    // open event. Missing open events use the bounded wait or cancellation.
    let deadline = Instant::now() + PAIRING_WINDOW;
    loop {
        check()?;
        if lock.closed.is_some() || cancel.load(Ordering::Relaxed) || Instant::now() >= deadline {
            return Ok(lock.closed);
        }
        match client.transport.receive(Duration::from_millis(100)) {
            Ok(report) => lock.observe(&report, feature),
            Err(Error::Timeout) => {}
            Err(error) => return Err(error),
        }
    }
}

fn same_summary(record: &PairedSlot, slot: &PairingSlot) -> bool {
    record.slot == slot.slot
        && record.wireless_pid == slot.wireless_pid
        && record.name == slot.name
        && record.device_type == slot.device_type
}

pub(super) fn remove_once<T: Transport>(
    client: &mut Hidpp<T>,
    target: &ModernRemovalTarget,
    check_connection: impl Fn() -> Result<()>,
) -> Result<String> {
    let feature = pairing_feature(client)?;
    if feature != target.feature
        || read_slot_with_feature(client, feature, target.slot)? != target.record
    {
        return Err(Error::Unavailable(
            "The selected pairing changed. Refresh pairings before removal.".into(),
        ));
    }
    check_connection()?;
    // The pinned native caller requires the requested slot back in the
    // acknowledgement. Send the removal exactly once.
    match client.request_echo(feature.index, 4, &[target.slot]) {
        Ok(_) => {}
        Err(error @ Error::HidppRejected { .. }) => return Err(error),
        Err(error) => {
            return Err(Error::Unavailable(format!(
                "Removal acknowledgement unavailable ({error}). Refresh pairings before retrying."
            )));
        }
    };
    check_connection()?;
    let status = match client.request(feature.index, 6, &[target.slot]) {
        Ok(reply) => match slot_bytes::<12>(&reply, target.slot) {
            Ok(record) if record == target.record.information => {
                "The previous slot record is still reported. Refresh before another attempt."
            }
            Ok(_) => {
                "The slot now reports a different record. Refresh to check the current device."
            }
            Err(_) => "The follow-up slot reply could not be verified.",
        },
        Err(Error::HidppRejected { .. }) => "The receiver rejected the follow-up slot read.",
        Err(_) => "The follow-up slot read could not be completed.",
    };
    check_connection()?;
    Ok(status.into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pairing_targets_use_receiver_role_family_and_observed_inventory() {
        let standard = target_choices("046d:c54f", &[], Some(1));
        assert_eq!(standard.len(), 1);
        assert_eq!(standard[0].0.model_id, "pro_x_3_superstrike_wireless_mouse");
        assert_eq!(standard[0].0.method, ModernPairingMethod::Standard);
        assert_eq!(standard[0].1, ["40be"]);
        let keyboard = PairingSlot {
            slot: 5,
            wireless_pid: "4028".into(),
            device_type: 1,
            name: None,
        };
        let dual = target_choices("046d:c541", std::slice::from_ref(&keyboard), Some(2));
        assert!(
            dual.iter()
                .any(|(choice, _, kind)| choice.model_id == "g502x_lightspeed"
                    && *kind == 2
                    && choice.method == ModernPairingMethod::Dual)
        );
        assert!(dual.iter().any(|(choice, pids, kind)| {
            choice.model_id == "g305_x"
                && pids == &["40bb"]
                && *kind == 2
                && choice.method == ModernPairingMethod::Dual
        }));
        assert_eq!(dual.len(), 15);
        assert!(
            dual.iter()
                .all(|(choice, _, _)| { choice.model_id != "pro_x_3_superstrike_wireless_mouse" })
        );
        let high_rate = target_choices("046d:c54d", &[], Some(1));
        let expected = [
            "g305_x",
            "pro_2_wireless_mouse",
            "pro_x_2_compact_wireless_mouse",
            "pro_x_2_superstrike_wireless_mouse",
            "pro_x_2_wireless_mouse",
            "pro_x_r_wireless_mouse",
        ];
        assert_eq!(
            high_rate
                .iter()
                .map(|(choice, _, _)| choice.model_id.as_str())
                .collect::<Vec<_>>(),
            expected
        );
        let ordinary = target_choices("046d:c543", &[], Some(1));
        assert_eq!(ordinary.len(), dual.len());
        assert!(
            ordinary
                .iter()
                .any(|(choice, _, _)| choice.model_id == "g502x_lightspeed")
        );
        assert!(target_choices("046d:c541", std::slice::from_ref(&keyboard), Some(1)).is_empty());
        assert!(target_choices("046d:c541", &[keyboard.clone(), keyboard], Some(2)).is_empty());
        assert!(target_choices("046d:eeee", &[], Some(2)).is_empty());
        assert!(target_choices("046d:c541", &[], None).is_empty());
    }

    #[test]
    fn pairing_targets_respect_restricted_receivers_and_powerplay() {
        let model_ids = |id| {
            target_choices(id, &[], Some(1))
                .into_iter()
                .map(|(choice, _, _)| choice.model_id)
                .collect::<Vec<_>>()
        };
        assert_eq!(model_ids("046d:c53f"), ["g305"]);
        assert_eq!(model_ids("046d:c53d"), ["g613"]);
        let generic = model_ids("046d:c539");
        assert_eq!(generic.len(), 10);
        assert!(generic.contains(&"g703".to_owned()));
        assert!(!generic.contains(&"g305".to_owned()));
        let keyboard = model_ids("046d:c541");
        assert_eq!(keyboard.len(), 9);
        assert!(keyboard.contains(&"g915".to_owned()));
        assert!(keyboard.contains(&"g915_tkl".to_owned()));
        let powerplay = model_ids("046d:c53a");
        assert_eq!(powerplay.len(), 17);
        assert!(powerplay.contains(&"g703".to_owned()));
        assert!(powerplay.contains(&"pro_x_wireless_mouse".to_owned()));
        assert!(!powerplay.contains(&"g305_x".to_owned()));
        assert!(!powerplay.contains(&"pro_x_3_superstrike_wireless_mouse".to_owned()));
        assert!(!powerplay.contains(&"g705".to_owned()));
        assert!(target_choices("046d:c53a", &[], None).is_empty());
    }

    #[test]
    fn pairing_lock_events_require_matching_receiver_feature_and_open_state() {
        let mut lock = LockEvents::default();
        lock.observe(&[0x10, 0xff, 9, 0, 0, 0, 0], 9);
        assert!(lock.closed.is_none());
        lock.observe(&[0x10, 0xff, 9, 0, 1, 0, 0], 9);
        assert!(lock.opened);
        for unrelated in [
            [0x10, 2, 9, 0, 0, 0, 0],
            [0x10, 0xff, 10, 0, 0, 0, 0],
            [0x10, 0xff, 9, 1, 0, 0, 0],
        ] {
            lock.observe(&unrelated, 9);
        }
        assert!(lock.closed.is_none());
        lock.observe(&[0x10, 0xff, 9, 0, 0, 3, 0], 9);
        assert_eq!(lock.closed, Some(3));
    }
}
