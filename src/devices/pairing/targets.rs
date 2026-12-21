//! Receiver and selected model compatibility from the built-in catalogue.
use super::{PairingChoice, PairingMethod, PairingSlot};

#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct PairingTarget {
    pub choice: PairingChoice,
    wireless_pids: Vec<String>,
    device_type: u8,
}

impl PairingTarget {
    pub(crate) fn matches(&self, slot: &PairingSlot) -> bool {
        self.wireless_pids.contains(&slot.wireless_pid) && slot.device_type == self.device_type
    }
}

pub(crate) fn candidate_targets(usb_id: &str, method: PairingMethod) -> Vec<PairingTarget> {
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
    let kind = match method {
        PairingMethod::Standard => role,
        PairingMethod::Dual if family == "LS2" && role == "KEYBOARD" => "MOUSE",
        PairingMethod::Dual => return Vec::new(),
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
            if method == PairingMethod::Standard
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
            Some(PairingTarget {
                choice: PairingChoice {
                    model_id: model.model_id.clone(),
                    name: model.name.clone(),
                    activation: metadata.activation,
                    method,
                },
                wireless_pids,
                device_type: if kind == "KEYBOARD" { 1 } else { 2 },
            })
        })
        .collect()
}
