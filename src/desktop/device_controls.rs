use super::*;
use crate::devices::onboard::{
    BunnyHopping, ButtonLayer, DPI_STEP, DpiStage, G_SHIFT_ACTIONS, G_SHIFT_TRIGGER, GShiftEdits,
    MAX_DPI, MIN_DPI, ProfileEditTarget, RATES, ScalarLimits, ScalarSensitivity, StoredSensitivity,
    is_g_shift_trigger, validate_profile_name,
};
use presentation::Feature;

type ReadResult<T> = std::result::Result<T, String>;

pub(super) struct WheelLightingSlotDraft {
    device_id: String,
    expected: crate::devices::wheel::LightingSlot,
    name: String,
    pattern: Option<crate::devices::wheel::SlotPattern>,
    hex_colors: [String; 10],
}

impl WheelLightingSlotDraft {
    fn new(device_id: &str, expected: crate::devices::wheel::LightingSlot) -> Self {
        use crate::devices::wheel::{SlotName, SlotPattern};
        Self {
            device_id: device_id.into(),
            name: expected
                .name
                .and_then(|name| SlotName::decode(&name.name).map(str::to_owned))
                .unwrap_or_default(),
            pattern: expected.pattern,
            hex_colors: expected
                .pattern
                .map(|pattern| pattern.colors.map(SlotPattern::color_hex))
                .unwrap_or_default(),
            expected,
        }
    }

    fn refresh(&mut self, device_id: &str, expected: crate::devices::wheel::LightingSlot) {
        if self.device_id != device_id
            || self.expected.effect != expected.effect
            || self.expected.slot_identity != expected.slot_identity
        {
            *self = Self::new(device_id, expected);
            return;
        }
        if self.expected.name != expected.name {
            self.name = Self::new(device_id, expected).name;
        }
        if self.expected.pattern != expected.pattern {
            self.pattern = expected.pattern;
            self.hex_colors = Self::new(device_id, expected).hex_colors;
        }
        self.expected = expected;
    }
}

pub(super) struct FirmwareOffers {
    pub updates: crate::devices::firmware::updates::UpdateCheck,
    pub approval: Option<crate::protocol::FirmwareApproval>,
}

pub(super) struct FirmwareConfirmation {
    device_id: String,
    epoch: u64,
    approval: uuid::Uuid,
    installed: String,
    selected: String,
}

pub(super) struct PairingInventory {
    pub protocol: crate::devices::pairing::PairingProtocol,
    pub slots: Vec<crate::devices::pairing::PairingSlot>,
    pub approval: Option<uuid::Uuid>,
    pub removable_slots: Vec<u8>,
    pub pairing_choices: Vec<crate::devices::pairing::PairingChoice>,
}

#[derive(PartialEq, Eq)]
pub(super) struct PairingConfirmation {
    pub(super) device_id: String,
    epoch: u64,
    approval: uuid::Uuid,
    slot: Option<u8>,
    target: Option<crate::devices::pairing::PairingChoice>,
}

impl PairingConfirmation {
    pub(super) fn from_request(request: &Request) -> Option<Self> {
        let (device_id, epoch, approval, slot, target) = match request {
            Request::PairingStart {
                device_id,
                connection_epoch,
                approval,
                target,
            } => (
                device_id,
                *connection_epoch,
                *approval,
                None,
                target.clone(),
            ),
            Request::PairingRemove {
                device_id,
                connection_epoch,
                approval,
                slot,
            } => (device_id, *connection_epoch, *approval, Some(*slot), None),
            _ => return None,
        };
        Some(Self {
            device_id: device_id.clone(),
            epoch,
            approval,
            slot,
            target,
        })
    }
}

#[derive(Clone)]
pub(super) struct OnboardRead {
    pub backup: crate::devices::onboard::Backup,
    pub approval: Option<uuid::Uuid>,
    pub selection: Option<crate::devices::onboard::SelectionOffer>,
    pub needs_read: bool,
    pub write_pending: bool,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) struct OnboardConfirmation {
    slot: u8,
    approval: uuid::Uuid,
    enabled: Option<bool>,
}

pub(super) struct GShiftDraft {
    device_id: String,
    epoch: u64,
    slot: u8,
    layer: ButtonLayer,
    normal_actions: Vec<[u8; 4]>,
    edits: GShiftEdits,
    sensitivity: Option<StoredSensitivity>,
    original_sensitivity: Option<StoredSensitivity>,
    scalar_limits: Option<ScalarLimits>,
    remembered_scalar_stages: [Option<u16>; 5],
    remembered_stages: [Option<DpiStage>; 5],
    name: Option<String>,
    original_name: Option<String>,
    show_sensitivity: bool,
}

fn set_onboard_stage_enabled(
    stage: &mut Option<DpiStage>,
    remembered: &mut Option<DpiStage>,
    enabled: bool,
) {
    if enabled {
        *stage = Some(remembered.take().unwrap_or(DpiStage {
            x: 800,
            y: 800,
            lift_off: 2,
        }));
    } else {
        *remembered = stage.take();
    }
}

fn snap_onboard_dpi(input: f64) -> u16 {
    let step = (input.clamp(f64::from(MIN_DPI), f64::from(MAX_DPI)) - f64::from(MIN_DPI))
        / f64::from(DPI_STEP);
    MIN_DPI + step.round() as u16 * DPI_STEP
}

fn parse_onboard_dpi(text: &str) -> Option<f64> {
    let dpi = text.trim().parse::<u16>().ok()?;
    if !(MIN_DPI..=MAX_DPI).contains(&dpi) || !dpi.is_multiple_of(DPI_STEP) {
        return None;
    }
    Some(f64::from(dpi))
}

fn edit_scalar_sensitivity(
    ui: &mut egui::Ui,
    value: &mut ScalarSensitivity,
    limits: &ScalarLimits,
    remembered: &mut [Option<u16>; 5],
) {
    ui.label(title("Stored polling rate", 13.));
    ui.horizontal_wrapped(|ui| {
        let label = ui.label("Wired");
        egui::ComboBox::from_id_salt("onboard-scalar-rate")
            .width(100.)
            .selected_text(format!("{} Hz", value.rate_hz))
            .show_ui(ui, |ui| {
                for &rate in &limits.rates {
                    ui.selectable_value(&mut value.rate_hz, rate, format!("{rate} Hz"));
                }
            })
            .response
            .labelled_by(label.id);
    });
    ui.label(title("Stored DPI stages", 13.));
    let min = limits.dpi[0];
    let max = *limits.dpi.last().unwrap();
    let speed = limits
        .dpi
        .windows(2)
        .map(|pair| pair[1] - pair[0])
        .min()
        .unwrap_or(1);
    egui::Grid::new("onboard-scalar-dpi-stages")
        .spacing([12., 6.])
        .show(ui, |ui| {
            ui.label(RichText::new("Stage").small().color(MUTED));
            ui.label(RichText::new("DPI").small().color(MUTED));
            ui.end_row();
            for (index, stage) in value.stages.iter_mut().enumerate() {
                let mut enabled = stage.is_some();
                if ui
                    .checkbox(&mut enabled, format!("{}", index + 1))
                    .accessible_name(format!("Enable stage {}", index + 1))
                    .changed()
                {
                    if enabled {
                        *stage = Some(
                            remembered[index]
                                .take()
                                .unwrap_or_else(|| widgets::nearest_dpi(&limits.dpi, 800)),
                        );
                    } else {
                        remembered[index] = stage.take();
                    }
                }
                if let Some(dpi) = stage {
                    ui.add(
                        egui::DragValue::from_get_set(|input| {
                            if let Some(input) = input {
                                *dpi = widgets::nearest_dpi(&limits.dpi, input.round() as u16);
                            }
                            f64::from(*dpi)
                        })
                        .range(min..=max)
                        .speed(f64::from(speed))
                        .custom_parser(|text| {
                            let dpi = text.trim().parse::<u16>().ok()?;
                            limits.dpi.binary_search(&dpi).ok().map(|_| f64::from(dpi))
                        }),
                    )
                    .accessible_name(format!("Stage {} DPI", index + 1));
                } else {
                    ui.label("–");
                }
                ui.end_row();
            }
        });
    ui.horizontal_wrapped(|ui| {
        for (label, index) in [
            ("Default stage", &mut value.default_stage),
            ("Shift stage", &mut value.shift_stage),
        ] {
            let label_response = ui.label(label);
            egui::ComboBox::from_id_salt(("onboard-scalar-stage", label))
                .width(90.)
                .selected_text(format!("Stage {}", u16::from(*index) + 1))
                .show_ui(ui, |ui| {
                    for (slot, stage) in value.stages.iter().enumerate() {
                        if stage.is_some() {
                            ui.selectable_value(index, slot as u8, format!("Stage {}", slot + 1));
                        }
                    }
                })
                .response
                .labelled_by(label_response.id);
        }
    });
    if let Err(error) = value.validate(limits) {
        ui.colored_label(CAUTION, error.to_string());
    }
}

impl GShiftDraft {
    pub(super) fn is_current(&self, readings: &readings::Readings) -> bool {
        readings.connection_epoch(&self.device_id) == Some(self.epoch)
    }

    fn sensitivity_edit(&self) -> Option<&StoredSensitivity> {
        self.sensitivity
            .as_ref()
            .filter(|value| self.original_sensitivity.as_ref() != Some(value))
    }

    fn name_edit(&self) -> Option<&str> {
        self.name
            .as_deref()
            .filter(|name| self.original_name.as_deref() != Some(*name))
    }

    fn has_settings_edit(&self) -> bool {
        self.sensitivity_edit().is_some() || self.name_edit().is_some()
    }

    fn has_edits(&self) -> bool {
        !self.edits.is_empty() || self.has_settings_edit()
    }

    fn valid(&self) -> bool {
        self.sensitivity_edit()
            .is_none_or(|value| value.validate(self.scalar_limits.as_ref()).is_ok())
            && self
                .name_edit()
                .is_none_or(|name| validate_profile_name(name).is_ok())
    }

    fn edit_name(&mut self, ui: &mut egui::Ui) {
        if let Some(name) = self.name.as_mut() {
            ui.horizontal_wrapped(|ui| {
                let label = ui.label("Stored profile name");
                ui.add(
                    egui::TextEdit::singleline(name)
                        .hint_text("Unnamed profile")
                        .desired_width(220.),
                )
                .labelled_by(label.id);
            });
        }
        if let Some(name) = self.name_edit()
            && let Err(error) = validate_profile_name(name)
        {
            ui.colored_label(CAUTION, error.to_string());
        }
    }

    fn edit_sensitivity(&mut self, ui: &mut egui::Ui) {
        let Some(value) = self.sensitivity.as_mut() else {
            return;
        };
        let value = match value {
            StoredSensitivity::Advanced(value) => value,
            StoredSensitivity::Scalar(value) => {
                if let Some(limits) = self.scalar_limits.as_ref() {
                    edit_scalar_sensitivity(ui, value, limits, &mut self.remembered_scalar_stages);
                }
                return;
            }
        };
        ui.label(title("Stored polling rates", 13.));
        ui.horizontal_wrapped(|ui| {
            for (name, rate, choices) in [
                ("Wireless", &mut value.wireless_hz, &RATES[..]),
                ("Wired", &mut value.wired_hz, &RATES[..4]),
            ] {
                let label = ui.label(name);
                egui::ComboBox::from_id_salt(("onboard-rate", name))
                    .width(100.)
                    .height(320.)
                    .selected_text(format!("{} Hz", rate))
                    .show_ui(ui, |ui| {
                        for &choice in choices {
                            ui.selectable_value(rate, choice, format!("{choice} Hz"));
                        }
                    })
                    .response
                    .labelled_by(label.id);
            }
        });
        ui.label(title("Stored DPI stages", 13.));
        egui::Grid::new("onboard-dpi-stages")
            .spacing([12., 6.])
            .show(ui, |ui| {
                for text in ["Stage", "X DPI", "Y DPI", "Lift-off distance"] {
                    ui.label(RichText::new(text).small().color(MUTED));
                }
                ui.end_row();
                for (index, stage) in value.stages.iter_mut().enumerate() {
                    let mut enabled = stage.is_some();
                    if ui
                        .checkbox(&mut enabled, format!("{}", index + 1))
                        .accessible_name(format!("Enable stage {}", index + 1))
                        .changed()
                    {
                        set_onboard_stage_enabled(
                            stage,
                            &mut self.remembered_stages[index],
                            enabled,
                        );
                    }
                    if let Some(stage) = stage {
                        for (axis, dpi) in [("X", &mut stage.x), ("Y", &mut stage.y)] {
                            ui.add(
                                egui::DragValue::from_get_set(|input| {
                                    if let Some(input) = input {
                                        *dpi = snap_onboard_dpi(input);
                                    }
                                    f64::from(*dpi)
                                })
                                .range(MIN_DPI..=MAX_DPI)
                                .speed(f64::from(DPI_STEP))
                                .custom_parser(parse_onboard_dpi),
                            )
                            .accessible_name(format!("Stage {} {axis} DPI", index + 1));
                        }
                        egui::ComboBox::from_id_salt(("lift-off", index))
                            .width(100.)
                            .selected_text(
                                ["Low", "Medium", "High"][usize::from(stage.lift_off) - 1],
                            )
                            .show_ui(ui, |ui| {
                                for (level, label) in [(1, "Low"), (2, "Medium"), (3, "High")] {
                                    ui.selectable_value(&mut stage.lift_off, level, label);
                                }
                            })
                            .response
                            .accessible_name(format!("Stage {} lift-off distance", index + 1));
                    } else {
                        for _ in 0..3 {
                            ui.label("–");
                        }
                    }
                    ui.end_row();
                }
            });
        ui.horizontal_wrapped(|ui| {
            for (label, index) in [
                ("Default stage", &mut value.default_stage),
                ("Shift stage", &mut value.shift_stage),
            ] {
                let label_response = ui.label(label);
                egui::ComboBox::from_id_salt(("onboard-stage", label))
                    .width(90.)
                    .selected_text(format!("Stage {}", u16::from(*index) + 1))
                    .show_ui(ui, |ui| {
                        for (slot, stage) in value.stages.iter().enumerate() {
                            if stage.is_some() {
                                ui.selectable_value(
                                    index,
                                    slot as u8,
                                    format!("Stage {}", slot + 1),
                                );
                            }
                        }
                    })
                    .response
                    .labelled_by(label_response.id);
            }
        });
        if let Some(setting) = value.bunny_hopping.as_mut() {
            ui.label(title("Bunny hopping", 13.));
            ui.horizontal_wrapped(|ui| {
                let mut enabled = matches!(setting, BunnyHopping::TimeoutMs(_));
                if ui.checkbox(&mut enabled, "Enable bunny hopping").changed() {
                    *setting = if enabled {
                        BunnyHopping::TimeoutMs(100)
                    } else {
                        BunnyHopping::Off
                    };
                }
                match setting {
                    BunnyHopping::Unset => {
                        ui.label("Not configured");
                    }
                    BunnyHopping::Off => {}
                    BunnyHopping::TimeoutMs(timeout) => {
                        ui.label("Timeout");
                        ui.add(
                            egui::Slider::new(timeout, 100..=1000)
                                .step_by(10.)
                                .suffix(" ms"),
                        )
                        .accessible_name("Bunny hopping timeout");
                    }
                }
            });
        }
        if let Err(error) = value.validate() {
            ui.colored_label(CAUTION, error.to_string());
        }
    }

    fn trigger_slots(&self) -> Vec<u8> {
        self.normal_actions
            .iter()
            .zip(1..)
            .filter_map(|(&action, slot)| {
                let trigger = self.edits.get(&(ButtonLayer::Normal, slot)).map_or_else(
                    || is_g_shift_trigger(action),
                    |&action| action == G_SHIFT_TRIGGER,
                );
                trigger.then_some(slot)
            })
            .collect()
    }

    fn edit_row(&mut self, ui: &mut egui::Ui, button: u8, current: [u8; 4]) {
        let key = (self.layer, button);
        let mut selected = self.edits.get(&key).copied();
        let choices = if self.layer == ButtonLayer::Normal && !is_g_shift_trigger(current) {
            &[("Use as G-SHIFT trigger", G_SHIFT_TRIGGER)][..]
        } else {
            G_SHIFT_ACTIONS
        };
        let label = choices
            .iter()
            .find_map(|&(label, action)| (Some(action) == selected).then_some(label))
            .unwrap_or("Keep stored action");
        egui::ComboBox::from_id_salt((self.layer as u8, button))
            .width(150.)
            .selected_text(label)
            .show_ui(ui, |ui| {
                ui.selectable_value(&mut selected, None, "Keep stored action");
                for &(label, action) in choices {
                    if !action.matches_record(current) {
                        ui.selectable_value(&mut selected, Some(action), label);
                    }
                }
            });
        match selected {
            Some(action) => self.edits.insert(key, action),
            None => self.edits.remove(&key),
        };
    }
}

fn onboard_action_label([behavior, kind, high, low]: [u8; 4]) -> Option<String> {
    let value = u16::from_be_bytes([high, low]);
    let label = match (behavior >> 4, kind) {
        (0x8 | 0x9, 0x00) => "No action",
        (0x8, 0x01) => match value {
            0x0001 => "Left click",
            0x0002 => "Right click",
            0x0004 => "Middle click",
            0x0008 => "Back",
            0x0010 => "Forward",
            _ => return None,
        },
        (0x8, 0x02) => return onboard_key_label(high, low),
        (0x8, 0x03) => match value {
            0x00b5 => "Next track",
            0x00b6 => "Previous track",
            0x00cd => "Play/Pause",
            0x00e2 => "Mute",
            0x00e9 => "Volume up",
            0x00ea => "Volume down",
            _ => return None,
        },
        (0x9, 0x03) => "Next DPI stage",
        (0x9, 0x04) => "Previous DPI stage",
        (0x9, 0x05) => "Cycle DPI stages",
        (0x9, 0x06) => "Default DPI stage",
        (0x9, 0x07) => "DPI Shift",
        (0x9, 0x0b) => "G-SHIFT",
        _ => return None,
    };
    Some(label.into())
}

fn onboard_key_label(modifiers: u8, key: u8) -> Option<String> {
    if modifiers & 0xf0 != 0 {
        return None;
    }
    let key = match key {
        0x04..=0x1d => char::from(b'A' + key - 0x04).to_string(),
        0x1e..=0x26 => char::from(b'1' + key - 0x1e).to_string(),
        0x27 => "0".into(),
        0x28 => "Enter".into(),
        0x29 => "Esc".into(),
        0x2a => "Backspace".into(),
        0x2b => "Tab".into(),
        0x2c => "Space".into(),
        0x3a..=0x45 => format!("F{}", key - 0x39),
        _ => return None,
    };
    let mut keys = ["Ctrl", "Shift", "Alt", "Super"]
        .into_iter()
        .enumerate()
        .filter_map(|(bit, name)| (modifiers & (1 << bit) != 0).then_some(name))
        .collect::<Vec<_>>();
    keys.push(&key);
    Some(keys.join(" + "))
}

pub(super) struct ConnectionRead<T>(Option<ConnectionResult<T>>);

struct ConnectionResult<T> {
    device_id: String,
    epoch: u64,
    result: ReadResult<T>,
}

impl<T> Default for ConnectionRead<T> {
    fn default() -> Self {
        Self(None)
    }
}

impl<T> ConnectionRead<T> {
    pub fn complete(&mut self, device_id: &str, epoch: u64, result: ReadResult<T>) {
        self.0 = Some(ConnectionResult {
            device_id: device_id.into(),
            epoch,
            result,
        });
    }

    pub fn clear(&mut self, device_id: &str) {
        if self
            .0
            .as_ref()
            .is_some_and(|read| read.device_id == device_id)
        {
            self.0 = None;
        }
    }

    pub fn result(&self, device_id: &str, epoch: u64) -> Option<&ReadResult<T>> {
        self.0
            .as_ref()
            .filter(|read| read.device_id == device_id && read.epoch == epoch)
            .map(|read| &read.result)
    }
}

#[derive(Default)]
pub(super) struct WheelAccessory {
    scope: Option<([u64; 6], Option<crate::devices::wheel::WheelProfile>)>,
    pub reading: ConnectionRead<crate::devices::wheel::AccessoryState>,
    pub read_at: Option<std::time::Instant>,
    pub retry_at: Option<std::time::Instant>,
    draft: Option<(String, u64, crate::devices::wheel::AccessoryChange)>,
}

impl WheelAccessory {
    pub fn changed_while_editing(
        &self,
        device_id: &str,
        epoch: u64,
        state: &crate::devices::wheel::AccessoryState,
    ) -> bool {
        self.draft.as_ref().is_some_and(|(id, draft_epoch, draft)| {
            id == device_id
                && *draft_epoch == epoch
                && draft.expected != *state
                && draft
                    .expected
                    .control
                    .is_some_and(|control| control.value != draft.value)
        })
    }
}

#[derive(Default)]
pub(super) struct WheelPedalCurves {
    access: [Option<[u64; 6]>; 3],
    pub readings: std::collections::BTreeMap<
        crate::devices::wheel::PedalAxis,
        ConnectionRead<Option<crate::devices::wheel::PedalCurve>>,
    >,
    drafts: std::collections::BTreeMap<crate::devices::wheel::PedalAxis, PedalCurveDraft>,
    retries: std::collections::BTreeMap<
        crate::devices::wheel::PedalAxis,
        (std::time::Instant, std::time::Duration),
    >,
}

struct PedalCurveDraft {
    device_id: String,
    epoch: u64,
    expected: crate::devices::wheel::PedalCurve,
    edit: crate::devices::wheel::PedalCurveEdit,
}

impl WheelPedalCurves {
    fn update_access(&mut self, access: [Option<[u64; 6]>; 3]) {
        for axis in crate::devices::wheel::PedalAxis::ALL {
            if self.access[axis.index()] != access[axis.index()] {
                self.readings.remove(&axis);
                self.drafts.remove(&axis);
                self.retries.remove(&axis);
            }
        }
        self.access = access;
    }

    pub fn defer(&mut self, axis: crate::devices::wheel::PedalAxis) {
        use std::time::{Duration, Instant};
        let delay = self
            .retries
            .get(&axis)
            .map(|(_, delay)| (*delay * 2).min(Duration::from_secs(2)))
            .unwrap_or(Duration::from_millis(250));
        self.retries.insert(axis, (Instant::now() + delay, delay));
    }

    pub fn finish_read(&mut self, axis: crate::devices::wheel::PedalAxis) {
        self.retries.remove(&axis);
    }
}

#[derive(Default)]
pub(super) struct WheelInputs {
    pub pending: bool,
    pub next: Option<std::time::Instant>,
    pub sampled_at: Option<std::time::Instant>,
    pub reading: ConnectionRead<crate::devices::wheel::axes::Sample>,
}

fn pairing_name(slot: &crate::devices::pairing::PairingSlot) -> &str {
    slot.name.as_deref().unwrap_or(match slot.device_type {
        1 => "Keyboard",
        2 => "Mouse",
        3 => "Numpad",
        4 => "Presenter",
        8 => "Trackball",
        9 => "Touchpad",
        _ => "Unnamed device",
    })
}

fn pairing_slot_labels(ui: &mut egui::Ui, slot: &crate::devices::pairing::PairingSlot) {
    ui.label(format!("Slot {}", slot.slot));
    ui.label(pairing_name(slot));
    ui.label(mono(format!("WPID {}", slot.wireless_pid), 12.));
}

fn pairing_slot(ui: &mut egui::Ui, slot: &crate::devices::pairing::PairingSlot) {
    ui.horizontal_wrapped(|ui| pairing_slot_labels(ui, slot));
}

impl App {
    fn feature_badge(&self, ui: &mut egui::Ui, d: &crate::devices::Device, f: Feature) {
        widgets::badge(
            ui,
            presentation::feature_support(d, f, &self.readings, &self.editor.snapshot),
        );
    }
    fn firmware_versions(&mut self, ui: &mut egui::Ui, device: &crate::devices::Device) {
        let driver_versions = self
            .editor
            .snapshot
            .wheels
            .get(&device.id)
            .is_some_and(|wheel| wheel.firmware_access.is_some());
        if !crate::devices::firmware::supported(device) && !driver_versions {
            return;
        }
        let Some(epoch) = self.readings.connection_epoch(&device.id) else {
            return;
        };
        let result = self.firmware.result(&device.id, epoch);
        let ready = self.connected && !self.topology_pending;
        let refresh = ui
            .horizontal_wrapped(|ui| {
                ui.label("Installed firmware");
                ui.add_enabled(
                    ready && self.foreground_idle(),
                    egui::Button::new("Refresh versions"),
                )
                .clicked()
            })
            .inner;
        match result {
            Some(Ok(components)) => {
                use crate::devices::firmware::Component;
                if components.iter().any(|versions| {
                    matches!(
                        versions.component,
                        Component::WheelBase | Component::WheelMotor
                    )
                }) {
                    ui.label(
                        RichText::new("Driver versions are cached when the wheel connects.")
                            .small()
                            .color(MUTED),
                    );
                }
                for versions in components {
                    ui.label(title(versions.component.label(), 13.));
                    for entity in &versions.entities {
                        ui.horizontal_wrapped(|ui| {
                            ui.label(entity.label());
                            if !entity.name.is_empty() {
                                ui.label(&entity.name);
                            }
                            if !entity.version.is_empty() {
                                ui.label(mono(&entity.version, 12.));
                            }
                        });
                    }
                    if let Some(issue) = &versions.issue {
                        ui.colored_label(CAUTION, issue);
                    } else if versions.entities.is_empty() {
                        ui.label("No versions reported");
                    }
                }
            }
            Some(Err(issue)) => {
                ui.colored_label(CAUTION, issue);
            }
            None => {
                ui.label("Waiting for firmware versions…");
            }
        }
        ui.separator();
        if refresh || (ready && self.pending == 0 && result.is_none()) {
            self.send(Request::FirmwareVersions {
                device_id: device.id.clone(),
                connection_epoch: epoch,
            });
        }
    }

    pub(super) fn reviewing_firmware_update(&self) -> bool {
        self.page == Page::Device
            && self.tab == DeviceTab::Identity
            && self
                .firmware_confirmation
                .as_ref()
                .is_some_and(|confirmation| {
                    self.editor.selected_device.as_ref() == Some(&confirmation.device_id)
                        && self.readings.connection_epoch(&confirmation.device_id)
                            == Some(confirmation.epoch)
                })
    }

    fn firmware_updates(&mut self, ui: &mut egui::Ui, device: &crate::devices::Device) {
        use crate::{
            devices::firmware::updates::{self, UpdateCheck},
            protocol::FirmwareInstallPhase,
        };

        if !updates::supported(device) {
            return;
        }
        let Some(epoch) = self.readings.connection_epoch(&device.id) else {
            return;
        };
        let available = self.connected
            && !self.topology_pending
            && self.firmware_check_pending.is_none()
            && !self.firmware_install_active();
        let ready = available && self.pending == 0;
        let can_review = available && self.pending <= usize::from(self.automatic.in_flight());
        let checking = self
            .firmware_check_pending
            .as_ref()
            .is_some_and(|(id, started_epoch)| id == &device.id && *started_epoch == epoch);
        let mut refresh = false;
        ui.horizontal_wrapped(|ui| {
            ui.label("Firmware updates");
            refresh = ui
                .add_enabled(
                    ready,
                    egui::Button::new(if checking {
                        "Checking…"
                    } else {
                        "Check for updates"
                    }),
                )
                .clicked();
        });
        if let Some(install) = self
            .editor
            .snapshot
            .firmware_install
            .as_ref()
            .filter(|progress| progress.device_id == device.id)
        {
            let version = &install.requested_version;
            match &install.phase {
                FirmwareInstallPhase::Running => {
                    ui.colored_label(CAUTION, format!("Installing firmware {version}…"));
                    ui.label("Keep the device connected and follow any system prompts.");
                }
                FirmwareInstallPhase::WaitingForDaemon => {
                    ui.colored_label(CAUTION, "Lost the response from fwupd");
                    ui.label("Keep the device connected while Logilux waits for the firmware service to exit.");
                }
                FirmwareInstallPhase::Verified => {
                    ui.colored_label(OK, format!("Firmware {version} installed and verified"));
                }
                FirmwareInstallPhase::CheckAgain => {
                    ui.colored_label(CAUTION, format!("fwupd accepted firmware {version}. Check the installed version again after any requested restart or reconnect."));
                }
                FirmwareInstallPhase::Failed(message) => {
                    ui.colored_label(CAUTION, message);
                }
            }
        }
        let result = self.firmware_updates.result(&device.id, epoch);
        if self.firmware_confirmation.as_ref().is_some_and(|confirmation| {
            confirmation.device_id != device.id || confirmation.epoch != epoch
                || !matches!(result, Some(Ok(offers)) if offers.approval.as_ref().is_some_and(|approval| approval.token == confirmation.approval))
        }) || refresh {
            self.firmware_confirmation = None;
        }
        let mut select = None;
        match result {
            Some(Ok(offers)) => match &offers.updates {
                UpdateCheck::NotListed => {
                    ui.label("fwupd does not list this USB model");
                }
                UpdateCheck::Ambiguous => {
                    ui.colored_label(
                        CAUTION,
                        "More than one USB device or firmware entry matches this model",
                    );
                }
                UpdateCheck::NoUpgrades { installed } => {
                    if let Some(version) = installed {
                        ui.label(format!("Installed {version}"));
                    }
                    ui.label("No upgrades reported by fwupd");
                }
                UpdateCheck::Available {
                    installed,
                    versions,
                } => {
                    if let Some(version) = installed {
                        ui.label(format!("Installed {version}"));
                    }
                    for version in versions {
                        if let Some(approval) = &offers.approval
                            && approval.versions.contains(version)
                            && let Some(installed) = installed
                        {
                            ui.horizontal_wrapped(|ui| {
                                ui.label(format!("Available {version}"));
                                if ui
                                    .add_enabled(
                                        can_review && self.firmware_confirmation.is_none(),
                                        egui::Button::new(format!("Install {version}")),
                                    )
                                    .clicked()
                                {
                                    select = Some(FirmwareConfirmation {
                                        device_id: device.id.clone(),
                                        epoch,
                                        approval: approval.token,
                                        installed: installed.clone(),
                                        selected: version.clone(),
                                    });
                                }
                            });
                        } else {
                            ui.label(format!("Available {version}"));
                        }
                    }
                }
            },
            Some(Err(issue)) => {
                ui.colored_label(CAUTION, issue);
            }
            None => {}
        }
        if select.is_some() {
            self.firmware_confirmation = select;
        }
        let mut install = None;
        let mut cancel = false;
        if let Some(confirmation) = &self.firmware_confirmation {
            ui.label(format!(
                "Update {} from {} to {}?",
                device.name, confirmation.installed, confirmation.selected
            ));
            ui.label("Keep the device connected until fwupd finishes.");
            ui.horizontal_wrapped(|ui| {
                cancel = ui.button("Back").clicked();
                if ui
                    .add_enabled(ready, egui::Button::new("Confirm firmware update"))
                    .clicked()
                {
                    install = Some(Request::InstallFirmware {
                        device_id: device.id.clone(),
                        approval: confirmation.approval,
                        version: confirmation.selected.clone(),
                    });
                }
            });
        }
        ui.separator();
        if let Some(request) = install {
            self.firmware_confirmation = None;
            self.send(request);
        } else if cancel {
            self.firmware_confirmation = None;
        }
        if refresh {
            self.send(Request::FirmwareUpdates {
                device_id: device.id.clone(),
                connection_epoch: epoch,
            });
        }
    }

    pub(super) fn reviewing_pairing(&self) -> bool {
        self.page == Page::Device
            && self.tab == DeviceTab::Identity
            && self
                .pairing_confirmation
                .as_ref()
                .is_some_and(|confirmation| {
                    self.editor.selected_device.as_ref() == Some(&confirmation.device_id)
                        && self.readings.connection_epoch(&confirmation.device_id)
                            == Some(confirmation.epoch)
                })
    }

    fn modern_receiver_information(&self, ui: &mut egui::Ui, device: &crate::devices::Device) {
        let Some(info) = self
            .readings
            .hidpp
            .get(&device.id)
            .and_then(|state| state.pairing.as_ref())
        else {
            return;
        };
        ui.horizontal_wrapped(|ui| {
            ui.label("Pairing capacity");
            ui.label(match info.pairing_slots {
                Some(1) => "1 slot".into(),
                Some(slots) => format!("{slots} slots"),
                None => "Unspecified".into(),
            });
        });
        ui.separator();
    }

    fn pairing_protocol(
        &self,
        device: &crate::devices::Device,
    ) -> Option<crate::devices::pairing::PairingProtocol> {
        use crate::devices::pairing::PairingProtocol;
        self.readings
            .connection_epoch(&device.id)
            .and_then(|epoch| self.pairing_inventory.result(&device.id, epoch))
            .and_then(|result| result.as_ref().ok())
            .map(|inventory| inventory.protocol)
            .or_else(|| {
                if self
                    .readings
                    .hidpp
                    .get(&device.id)
                    .is_some_and(|state| state.pairing.is_some())
                {
                    Some(PairingProtocol::Modern)
                } else {
                    crate::devices::pairing::legacy_supported(device)
                        .then_some(PairingProtocol::Legacy)
                }
            })
    }

    fn pairing_inventory(&mut self, ui: &mut egui::Ui, device: &crate::devices::Device) {
        use crate::{devices::pairing::PairingProtocol, protocol::PairingPhase};

        let Some(protocol) = self.pairing_protocol(device) else {
            return;
        };
        let legacy = protocol == PairingProtocol::Legacy;
        let Some(epoch) = self.readings.connection_epoch(&device.id) else {
            return;
        };
        if let Some(pending) = &self.pairing_action_pending
            && pending.device_id == device.id
            && pending.epoch == epoch
        {
            ui.label(match pending.slot {
                Some(slot) => format!("Unpairing slot {slot} queued…"),
                None => "Pairing queued…".into(),
            });
            ui.separator();
            return;
        }
        let progress = self.editor.snapshot.pairing.as_ref();
        let matching_job = progress.filter(|job| job.device_id == device.id);
        let active = self.pairing_active();
        let ready = self.connected && !self.topology_pending && self.foreground_idle() && !active;
        if !legacy
            && matching_job.is_none()
            && self.pairing_inventory.result(&device.id, epoch).is_none()
            && let Some(slots) = self
                .readings
                .hidpp
                .get(&device.id)
                .and_then(|state| state.pairing_inventory.as_ref())
        {
            self.pairing_inventory.complete(
                &device.id,
                epoch,
                Ok(PairingInventory {
                    protocol: PairingProtocol::Modern,
                    slots: slots.clone(),
                    approval: None,
                    removable_slots: Vec::new(),
                    pairing_choices: Vec::new(),
                }),
            );
        }
        let current = self.pairing_inventory.result(&device.id, epoch);
        let needs_initial_read = matching_job.is_none_or(|job| !job.phase.active())
            && self
                .pairing_read_visit
                .as_ref()
                .is_none_or(|(id, observed_epoch)| id != &device.id || *observed_epoch != epoch);
        let result = if legacy && needs_initial_read {
            None
        } else {
            current
        };
        let mut refresh = false;
        ui.horizontal_wrapped(|ui| {
            ui.label(if legacy {
                "Paired devices"
            } else {
                "Observed paired devices"
            });
            refresh = ui
                .add_enabled(ready, egui::Button::new("Refresh pairings"))
                .clicked();
        });
        if let Some(job) = matching_job.filter(|job| job.phase.active() || result.is_none()) {
            match &job.phase {
                PairingPhase::Preparing => {
                    ui.label(if job.target.is_some() {
                        "Checking the selected device and receiver…"
                    } else {
                        "Checking that the receiver is empty…"
                    });
                }
                PairingPhase::Open => {
                    if let Some(target) = &job.target {
                        ui.label(format!("Pairing window open for {}", target.name));
                        ui.label(target.activation.instruction());
                    } else {
                        ui.label(
                            "Pairing window open. Put the device into LIGHTSPEED pairing mode now.",
                        );
                    }
                }
                PairingPhase::Cancelling => {
                    ui.label("Closing the pairing window…");
                }
                PairingPhase::Verifying => {
                    ui.label(if job.target.is_some() {
                        "Checking the current receiver inventory…"
                    } else {
                        "Verifying stored pairings…"
                    });
                }
                PairingPhase::Removing => {
                    ui.label("Removing pairing…");
                }
                PairingPhase::Removed { slot, remaining } => {
                    ui.colored_label(OK, format!("Pairing removed from slot {slot}"));
                    for entry in remaining {
                        pairing_slot(ui, entry);
                    }
                }
                PairingPhase::RemovalAcknowledged {
                    slot,
                    observed,
                    status,
                } => {
                    ui.label(format!("Receiver acknowledged removal from slot {slot}"));
                    ui.label(status);
                    if let Some(slots) = observed {
                        ui.label("Observed paired devices after removal");
                        if slots.is_empty() {
                            ui.label("No paired devices observed");
                        }
                        for slot in slots {
                            pairing_slot(ui, slot);
                        }
                    } else {
                        ui.label("Refresh pairings to read the current inventory.");
                    }
                }
                PairingPhase::Paired(slot) => {
                    ui.colored_label(OK, "Pairing verified");
                    pairing_slot(ui, slot);
                }
                PairingPhase::ModernPairingObserved(slot) => {
                    ui.colored_label(OK, "Selected device observed after pairing");
                    pairing_slot(ui, slot);
                }
                PairingPhase::Cancelled => {
                    ui.label("Pairing cancelled. Refresh pairings to try again.");
                }
                PairingPhase::Failed(message) => {
                    ui.colored_label(CAUTION, message);
                }
            }
            if job.phase.active() {
                let job_id = job.job_id;
                if !matches!(job.phase, PairingPhase::Removing | PairingPhase::Verifying)
                    && ui
                        .add_enabled(
                            self.connected
                                && self.pairing_cancel_pending != Some(job_id)
                                && job.phase != PairingPhase::Cancelling,
                            egui::Button::new("Cancel pairing"),
                        )
                        .clicked()
                {
                    self.send(Request::PairingCancel { job_id });
                }
                ui.separator();
                return;
            }
        }
        let mut action = None;
        match result {
            Some(Ok(inventory)) if inventory.slots.is_empty() => {
                ui.label(if legacy {
                    "No paired devices reported"
                } else {
                    "No paired devices observed"
                });
                if legacy
                    && inventory.pairing_choices.is_empty()
                    && let Some(approval) = inventory.approval
                {
                    let confirmation = PairingConfirmation {
                        device_id: device.id.clone(),
                        epoch,
                        approval,
                        slot: None,
                        target: None,
                    };
                    if self.pairing_confirmation.as_ref() == Some(&confirmation) {
                        ui.label("Open a 15-second pairing window on this receiver.");
                        if device.usb_id == "046d:c53a" {
                            ui.label(
                                "Disconnect the mouse's original receiver before starting pairing.",
                            );
                        }
                        ui.horizontal_wrapped(|ui| {
                            if ui
                                .add_enabled(ready, widgets::primary("Start pairing"))
                                .clicked()
                            {
                                action = Some(Request::PairingStart {
                                    device_id: device.id.clone(),
                                    connection_epoch: epoch,
                                    approval,
                                    target: None,
                                });
                            }
                            if ui.button("Back").clicked() {
                                self.pairing_confirmation = None;
                            }
                        });
                    } else if ui
                        .add_enabled(ready, egui::Button::new("Pair a device…"))
                        .clicked()
                    {
                        self.pairing_confirmation = Some(confirmation);
                    }
                }
            }
            Some(Ok(inventory)) => {
                for slot in &inventory.slots {
                    let confirmation = inventory
                        .approval
                        .filter(|_| inventory.removable_slots.contains(&slot.slot))
                        .map(|approval| PairingConfirmation {
                            device_id: device.id.clone(),
                            epoch,
                            approval,
                            slot: Some(slot.slot),
                            target: None,
                        });
                    let confirming =
                        confirmation.is_some() && self.pairing_confirmation == confirmation;
                    ui.horizontal_wrapped(|ui| {
                        pairing_slot_labels(ui, slot);
                        if !confirming
                            && let Some(confirmation) = confirmation
                            && ui
                                .add_enabled(ready, egui::Button::new("Unpair…"))
                                .clicked()
                        {
                            self.pairing_confirmation = Some(confirmation);
                        }
                    });
                    if confirming && let Some(approval) = inventory.approval {
                        ui.label(format!(
                            "{} will disconnect from this receiver.",
                            pairing_name(slot)
                        ));
                        ui.horizontal_wrapped(|ui| {
                            if ui
                                .add_enabled(ready, egui::Button::new("Confirm unpair"))
                                .clicked()
                            {
                                action = Some(Request::PairingRemove {
                                    device_id: device.id.clone(),
                                    connection_epoch: epoch,
                                    approval,
                                    slot: slot.slot,
                                });
                            }
                            if ui.button("Back").clicked() {
                                self.pairing_confirmation = None;
                            }
                        });
                    }
                }
            }
            Some(Err(issue)) => {
                ui.colored_label(CAUTION, issue);
            }
            None => {
                if self.connected && !active && matching_job.is_none() {
                    ui.label("Reading pairings…");
                }
            }
        }
        if let Some(Ok(inventory)) = result
            && !inventory.pairing_choices.is_empty()
            && let Some(approval) = inventory.approval
        {
            use crate::devices::pairing::PairingMethod;
            let selected = self
                .pairing_confirmation
                .as_ref()
                .and_then(|confirmation| {
                    (confirmation.device_id == device.id
                        && confirmation.epoch == epoch
                        && confirmation.approval == approval)
                        .then_some(confirmation.target.as_ref())
                        .flatten()
                })
                .filter(|choice| inventory.pairing_choices.contains(choice))
                .cloned();
            ui.separator();
            if let Some(choice) = selected {
                ui.label(format!("Pair {}", choice.name));
                ui.label(choice.activation.instruction());
                if device.usb_id == "046d:c53a" {
                    ui.label("Disconnect the mouse's original receiver before starting pairing.");
                }
                if legacy {
                    ui.label("Open a 15-second pairing window on this receiver.");
                } else {
                    ui.label("Only use a compatible receiver. An unobserved, sleeping device may already be paired and could be replaced.");
                }
                ui.horizontal_wrapped(|ui| {
                    if ui
                        .add_enabled(ready, widgets::primary("Start pairing"))
                        .clicked()
                    {
                        action = Some(Request::PairingStart {
                            device_id: device.id.clone(),
                            connection_epoch: epoch,
                            approval,
                            target: Some(choice),
                        });
                    }
                    if ui.button("Back").clicked() {
                        self.pairing_confirmation = None;
                    }
                });
            } else {
                let dual = inventory.pairing_choices[0].method == PairingMethod::Dual;
                egui::ComboBox::from_id_salt(("pairing_target", &device.id))
                    .width(ui.available_width().min(250.))
                    .height(320.)
                    .selected_text(if dual {
                        "Pair a second device…"
                    } else {
                        "Pair a device…"
                    })
                    .show_ui(ui, |ui| {
                        for choice in &inventory.pairing_choices {
                            if ui
                                .add_enabled(ready, egui::Button::selectable(false, &choice.name))
                                .clicked()
                            {
                                self.pairing_confirmation = Some(PairingConfirmation {
                                    device_id: device.id.clone(),
                                    epoch,
                                    approval,
                                    slot: None,
                                    target: Some(choice.clone()),
                                });
                                ui.close();
                            }
                        }
                    });
            }
        }
        if let Some(Ok(inventory)) = result
            && !legacy
            && inventory.pairing_choices.is_empty()
        {
            ui.label(
                RichText::new(
                    "No pairing target is available for this receiver and observed inventory.",
                )
                .small()
                .color(MUTED),
            );
        }
        ui.separator();
        if refresh || (ready && needs_initial_read && self.pending == 0) {
            self.pairing_read_visit = Some((device.id.clone(), epoch));
            if legacy {
                self.pairing_inventory = Default::default();
            }
            self.pairing_confirmation = None;
            self.send(Request::PairingInventory {
                device_id: device.id.clone(),
                connection_epoch: epoch,
            });
        }
        if let Some(action) = action {
            self.pairing_confirmation = None;
            self.pairing_inventory = Default::default();
            self.editor.snapshot.pairing = None;
            self.send(action);
        }
    }

    fn wheel_readback(&mut self, ui: &mut egui::Ui, device: &crate::devices::Device) {
        if !crate::devices::wheel::supported(device) {
            return;
        }
        let ready = self.connected && !self.topology_pending;
        ui.horizontal_wrapped(|ui| {
            ui.label(title("Wheel settings", 14.));
            if ui
                .add_enabled(
                    ready
                        && self.pending == 0
                        && !self.wheel_pedal_curve_read_pending
                        && !self.wheel_accessory_read_pending,
                    egui::Button::new("Refresh wheel"),
                )
                .clicked()
            {
                self.wheel_combined_pedals.clear(&device.id);
                self.wheel_combined_pedals_read_at = None;
                self.wheel_pedal_curves = Default::default();
                self.wheel_accessory = Default::default();
                self.send(Request::Snapshot);
            }
        });
        if !ready {
            self.wheel_calibration_confirmation = None;
            ui.label("Waiting for device inventory…");
        } else if let Some(settings) = self.editor.snapshot.wheels.get(&device.id).copied() {
            if let Some(profile) = settings.profile {
                self.wheel_profile_editor(ui, device, profile);
                ui.separator();
            } else {
                self.wheel_profile_draft = None;
            }
            if let Some(slot) = settings
                .range_control
                .and_then(|control| control.profile_slot)
            {
                ui.label(format!(
                    "Steering range · slot {slot}: {}°",
                    settings.range_degrees
                ));
            } else {
                ui.label(format!("Steering range: {}°", settings.range_degrees));
            }
            if let Some(mode) = settings.pedal_mode {
                use crate::devices::wheel::PedalMode;
                ui.label(match mode {
                    PedalMode::Separate => "Pedal axes separate",
                    PedalMode::AcceleratorBrake => "Accelerator and brake combined",
                    PedalMode::AcceleratorClutch => "Accelerator and clutch combined",
                });
            }
            if let Some(control) = settings.range_control {
                self.wheel_range_editor(ui, &device.id, settings.range_degrees, control);
            } else {
                self.wheel_range_draft = None;
                ui.label(
                    RichText::new("Read-only range access in this session.")
                        .small()
                        .color(MUTED),
                );
            }
            self.wheel_profile_range(ui, &device.id);
            self.wheel_calibration_editor(ui, device, settings.calibration);
            if let Some(connection) = settings.combined_pedal_access {
                self.wheel_combined_pedal_editor(ui, device, connection);
            } else {
                self.wheel_combined_pedals.clear(&device.id);
                if let Some((mode, control)) = settings.pedal_mode.zip(settings.pedal_control) {
                    self.wheel_pedal_editor(ui, &device.id, mode, control, None);
                } else {
                    self.wheel_pedal_draft = None;
                }
            }
        } else {
            self.wheel_calibration_confirmation = None;
            self.wheel_combined_pedals.clear(&device.id);
            ui.colored_label(CAUTION, "Steering range unavailable from the Linux driver.");
        }
        ui.label(
            RichText::new("Read from the Linux driver.")
                .small()
                .color(MUTED),
        );
        ui.separator();
        let spring = self
            .editor
            .snapshot
            .wheels
            .get(&device.id)
            .and_then(|wheel| wheel.centering_spring);
        if ready && let Some(spring) = spring {
            self.wheel_centering_editor(ui, &device.id, spring);
            ui.separator();
        } else {
            self.wheel_centering_draft = None;
        }
        let tuning = self
            .editor
            .snapshot
            .wheels
            .get(&device.id)
            .map(|wheel| wheel.tuning);
        if ready && let Some(tuning) = tuning {
            use crate::devices::wheel::TuningKind;
            if TuningKind::ALL.into_iter().any(|kind| {
                !matches!(kind, TuningKind::BrakeForce | TuningKind::LedBrightness)
                    && tuning.get(kind).is_some()
            }) {
                ui.label(title("Force feedback and steering", 16.));
                for kind in TuningKind::ALL.into_iter().filter(|kind| {
                    !matches!(kind, TuningKind::BrakeForce | TuningKind::LedBrightness)
                }) {
                    if tuning.onboard_filter.is_some()
                        && matches!(kind, TuningKind::FilterLevel | TuningKind::FilterAutomatic)
                    {
                        self.wheel_tuning_drafts.remove(&kind);
                    } else if let Some(control) = tuning.get(kind) {
                        self.wheel_tuning_editor(ui, &device.id, kind, control);
                    } else {
                        self.wheel_tuning_drafts.remove(&kind);
                    }
                }
                if let Some(filter) = tuning.onboard_filter {
                    self.wheel_filter_editor(ui, &device.id, filter);
                } else {
                    self.wheel_filter_draft = None;
                }
                ui.separator();
            } else {
                self.wheel_filter_draft = None;
                self.wheel_tuning_drafts.retain(|kind, _| {
                    matches!(kind, TuningKind::BrakeForce | TuningKind::LedBrightness)
                });
            }
            if let Some(control) = tuning.brake_force {
                ui.label(title("Pedal tuning", 16.));
                self.wheel_tuning_editor(ui, &device.id, TuningKind::BrakeForce, control);
                ui.separator();
            } else {
                self.wheel_tuning_drafts.remove(&TuningKind::BrakeForce);
            }
            let effect = self
                .editor
                .snapshot
                .wheels
                .get(&device.id)
                .and_then(|wheel| wheel.lighting_effect);
            if tuning.led_brightness.is_some() || effect.is_some() {
                ui.label(title("Wheel lighting", 16.));
                if let Some(control) = tuning.led_brightness {
                    self.wheel_tuning_editor(ui, &device.id, TuningKind::LedBrightness, control);
                } else {
                    self.wheel_tuning_drafts.remove(&TuningKind::LedBrightness);
                }
                if let Some(effect) = effect {
                    self.wheel_lighting_editor(ui, &device.id, effect);
                } else {
                    self.wheel_lighting_draft = None;
                }
                if let Some(slot) = self
                    .editor
                    .snapshot
                    .wheels
                    .get(&device.id)
                    .and_then(|wheel| wheel.lighting_slot)
                {
                    self.wheel_lighting_slot_editor(ui, &device.id, slot);
                } else {
                    self.wheel_lighting_slot_draft = None;
                }
                ui.separator();
            } else {
                self.wheel_lighting_slot_draft = None;
                self.wheel_tuning_drafts.remove(&TuningKind::LedBrightness);
                self.wheel_lighting_draft = None;
            }
        } else {
            self.wheel_tuning_drafts.clear();
            self.wheel_filter_draft = None;
            self.wheel_lighting_draft = None;
            self.wheel_lighting_slot_draft = None;
        }
        let pedal_curve_access = self
            .editor
            .snapshot
            .wheels
            .get(&device.id)
            .map(|wheel| wheel.pedal_curve_access)
            .unwrap_or_default();
        if ready
            && pedal_curve_access
                .into_iter()
                .any(|access| access.is_some())
        {
            self.wheel_pedal_curve_editor(ui, device, pedal_curve_access);
            ui.separator();
        } else {
            self.wheel_pedal_curves = Default::default();
        }
        let accessory = self
            .editor
            .snapshot
            .wheels
            .get(&device.id)
            .and_then(|wheel| {
                wheel
                    .accessory_access
                    .map(|connection| (connection, wheel.profile))
            });
        if ready && let Some((connection, profile)) = accessory {
            self.wheel_accessory_editor(ui, device, connection, profile);
            ui.separator();
        } else {
            self.wheel_accessory = Default::default();
        }
        egui::CollapsingHeader::new("Wheel inputs")
            .id_salt(&device.id)
            .show(ui, |ui| self.wheel_input_panel(ui, device));
        ui.separator();
    }

    fn wheel_calibration_editor(
        &mut self,
        ui: &mut egui::Ui,
        device: &crate::devices::Device,
        connection: Option<[u64; 6]>,
    ) {
        let Some((connection, epoch)) = connection.zip(self.readings.connection_epoch(&device.id))
        else {
            self.wheel_calibration_confirmation = None;
            return;
        };
        let ready = self.foreground_idle();
        let target = (device.id.clone(), epoch, connection);
        if self
            .wheel_calibration_confirmation
            .as_ref()
            .is_some_and(|confirmed| confirmed != &target)
        {
            self.wheel_calibration_confirmation = None;
        }
        if self.wheel_calibration_confirmation.is_none() {
            if ui
                .add_enabled(ready, egui::Button::new("Calibrate wheel centre"))
                .clicked()
            {
                self.wheel_calibration_confirmation = Some(target);
            }
            return;
        }
        ui.label(format!(
            "Set the current physical position of {} as its new centre?",
            device.name
        ));
        ui.label(RichText::new("Close the game and hold the wheel at the desired centre. This setting persists in the wheel.").small().color(MUTED));
        ui.horizontal_wrapped(|ui| {
            if ui.button("Cancel calibration").clicked() {
                self.wheel_calibration_confirmation = None;
            }
            if ui
                .add_enabled(ready, egui::Button::new("Confirm centre calibration"))
                .clicked()
            {
                self.wheel_calibration_confirmation = None;
                self.send(Request::CalibrateWheel {
                    device_id: device.id.clone(),
                    connection_epoch: epoch,
                    connection,
                });
            }
        });
    }

    fn wheel_profile_editor(
        &mut self,
        ui: &mut egui::Ui,
        device: &crate::devices::Device,
        profile: crate::devices::wheel::WheelProfile,
    ) {
        use crate::devices::wheel::{Adjustment, ProfileChange};
        let Some(epoch) = self.readings.connection_epoch(&device.id) else {
            return;
        };
        let ready = self.foreground_idle();
        let read = self.wheel_profile_names.result(&device.id, epoch);
        let names = read
            .and_then(|result| result.as_ref().ok())
            .map(|result| &result.names);
        let label = |slot: u8| {
            if slot == 0 {
                "Desktop mode".into()
            } else if let Some(name) =
                names.and_then(|names| names.iter().find(|name| name.slot == slot))
            {
                format!("Onboard slot {slot} · {}", name.name)
            } else {
                format!("Onboard slot {slot}")
            }
        };
        ui.label(format!("Wheel profile: {}", label(profile.slot)));
        if profile.slot > 0 && device.usb_id == "046d:c276" && device.model_id == "rs50_base_drive"
        {
            ui.label(
                RichText::new("Onboard Apply selects the shown slot and stores the value immediately. Last reported values may lag.")
                    .small()
                    .color(MUTED),
            );
        }
        let mut submit = None;
        if let Some(connection) = profile.connection {
            if self
                .wheel_profile_draft
                .as_ref()
                .is_none_or(|(id, change)| {
                    id != &device.id
                        || change.connection != connection
                        || change.expected_slot != profile.slot
                })
            {
                self.wheel_profile_draft = Some((
                    device.id.clone(),
                    ProfileChange {
                        connection,
                        expected_slot: profile.slot,
                        slot: profile.slot,
                    },
                ));
            }
            let (_, change) = self
                .wheel_profile_draft
                .as_mut()
                .expect("profile draft was populated");
            ui.horizontal_wrapped(|ui| {
                ui.add_enabled_ui(ready, |ui| {
                    egui::ComboBox::from_id_salt(("wheel-profile", &device.id))
                        .selected_text(label(change.slot))
                        .show_ui(ui, |ui| {
                            for slot in 0..=5 {
                                ui.selectable_value(&mut change.slot, slot, label(slot));
                            }
                        });
                });
                if ui
                    .add_enabled(
                        ready && change.slot != profile.slot,
                        egui::Button::new("Apply wheel profile"),
                    )
                    .clicked()
                {
                    submit = Some(*change);
                }
            });
        } else {
            self.wheel_profile_draft = None;
            ui.label(
                RichText::new("Read-only wheel profile access.")
                    .small()
                    .color(MUTED),
            );
        }
        if let Some(Err(issue)) = read {
            ui.colored_label(CAUTION, issue);
        }
        let refresh = ui
            .add_enabled(ready, egui::Button::new("Refresh profile names"))
            .clicked();
        let rename = read
            .and_then(|result| result.as_ref().ok())
            .and_then(|reading| {
                if reading.control.is_none() || reading.names.is_empty() {
                    self.wheel_profile_name_draft = None;
                    return None;
                }
                egui::CollapsingHeader::new("Rename onboard slot")
                    .id_salt(("wheel-profile-name", &device.id))
                    .show(ui, |ui| {
                        Self::wheel_profile_name_editor(
                            ui,
                            &device.id,
                            epoch,
                            profile.slot,
                            ready,
                            reading,
                            &mut self.wheel_profile_name_draft,
                        )
                    })
                    .body_returned
                    .flatten()
            });
        if let Some(change) = submit {
            self.send(Request::AdjustWheel {
                device_id: device.id.clone(),
                change: Adjustment::Profile(change),
            });
        } else if let Some(change) = rename {
            self.send(Request::WheelProfileNames {
                device_id: device.id.clone(),
                connection_epoch: epoch,
                change: Some(change),
            });
        } else if ready && (read.is_none() || refresh) {
            self.send(Request::WheelProfileNames {
                device_id: device.id.clone(),
                connection_epoch: epoch,
                change: None,
            });
        }
    }

    fn wheel_profile_name_editor(
        ui: &mut egui::Ui,
        device_id: &str,
        epoch: u64,
        active_slot: u8,
        ready: bool,
        reading: &crate::devices::wheel::ProfileNames,
        draft: &mut Option<(String, u64, crate::devices::wheel::ProfileNameChange)>,
    ) -> Option<crate::devices::wheel::ProfileNameChange> {
        use crate::devices::wheel::ProfileNameChange;
        let control = reading.control?;
        let first = reading
            .names
            .iter()
            .find(|name| name.slot == active_slot)
            .or_else(|| reading.names.first())?;
        let selected = draft
            .as_ref()
            .filter(|(id, saved_epoch, prior)| {
                id == device_id && *saved_epoch == epoch && prior.connection == control.connection
            })
            .and_then(|(_, _, prior)| reading.names.iter().find(|name| name.slot == prior.slot))
            .unwrap_or(first);
        let mut slot = selected.slot;
        ui.add_enabled_ui(ready, |ui| {
            egui::ComboBox::from_id_salt(("rename-wheel-slot", device_id))
                .selected_text(format!("Slot {} · {}", selected.slot, selected.name))
                .show_ui(ui, |ui| {
                    for name in &reading.names {
                        ui.selectable_value(
                            &mut slot,
                            name.slot,
                            format!("Slot {} · {}", name.slot, name.name),
                        );
                    }
                });
        });
        let selected = reading.names.iter().find(|name| name.slot == slot)?;
        if draft.as_ref().is_none_or(|(id, saved_epoch, change)| {
            id != device_id
                || *saved_epoch != epoch
                || change.connection != control.connection
                || change.slot != slot
                || change.expected_name != selected.name
        }) {
            *draft = Some((
                device_id.into(),
                epoch,
                ProfileNameChange {
                    connection: control.connection,
                    slot,
                    expected_name: selected.name.clone(),
                    name: selected.name.clone(),
                },
            ));
        }
        let (_, _, change) = draft.as_mut()?;
        ui.horizontal_wrapped(|ui| {
            ui.label("New slot name");
            ui.add_enabled(
                ready,
                egui::TextEdit::singleline(&mut change.name)
                    .desired_width(160.)
                    .char_limit(usize::from(control.max_bytes)),
            );
        });
        let normalized = control.normalized(&change.name);
        ui.label(
            RichText::new(format!(
                "Up to {} ASCII characters. Written to the wheel immediately.",
                control.max_bytes
            ))
            .small()
            .color(MUTED),
        );
        if control.uppercase {
            ui.label(
                RichText::new("The wheel stores names in uppercase.")
                    .small()
                    .color(MUTED),
            );
        }
        let valid_change = normalized
            .as_ref()
            .is_some_and(|name| name != &change.expected_name);
        ui.add_enabled(ready && valid_change, egui::Button::new("Write slot name"))
            .clicked()
            .then(|| change.clone())
    }

    fn wheel_centering_editor(
        &mut self,
        ui: &mut egui::Ui,
        device_id: &str,
        spring: crate::devices::wheel::CenteringSpring,
    ) {
        use crate::devices::wheel::{Adjustment, CenteringSpring, CenteringSpringChange};

        ui.label(format!(
            "Centering spring: {}%",
            CenteringSpring::percent(spring.strength)
        ));
        let Some(connection) = spring.connection else {
            self.wheel_centering_draft = None;
            ui.label(
                RichText::new("Read-only centering spring access.")
                    .small()
                    .color(MUTED),
            );
            return;
        };
        if self
            .wheel_centering_draft
            .as_ref()
            .is_none_or(|(id, change)| {
                id != device_id
                    || change.connection != connection
                    || change.expected_strength != spring.strength
            })
        {
            self.wheel_centering_draft = Some((
                device_id.into(),
                CenteringSpringChange {
                    connection,
                    expected_strength: spring.strength,
                    strength: spring.strength,
                },
            ));
        }
        let ready = self.foreground_idle();
        let (_, change) = self
            .wheel_centering_draft
            .as_mut()
            .expect("centering draft was populated");
        let mut percent = CenteringSpring::percent(change.strength);
        let submit = ui
            .horizontal_wrapped(|ui| {
                ui.label("New spring strength");
                if ui
                    .add_enabled(
                        ready,
                        egui::DragValue::new(&mut percent)
                            .range(0..=100)
                            .suffix("%"),
                    )
                    .changed()
                {
                    change.strength = spring.strength_for_percent(percent);
                }
                ui.add_enabled(
                    ready && change.strength != spring.strength,
                    egui::Button::new("Apply spring strength"),
                )
                .clicked()
            })
            .inner;
        ui.label(
            RichText::new(
                "Pulls the wheel toward center. 0% turns it off. A game can change this setting.",
            )
            .small()
            .color(MUTED),
        );
        if submit {
            let change = *change;
            self.send(Request::AdjustWheel {
                device_id: device_id.into(),
                change: Adjustment::CenteringSpring(change),
            });
        }
    }

    fn wheel_tuning_editor(
        &mut self,
        ui: &mut egui::Ui,
        device_id: &str,
        kind: crate::devices::wheel::TuningKind,
        control: crate::devices::wheel::TuningControl,
    ) {
        use crate::devices::wheel::{Adjustment, TuningChange, TuningKind};
        let current_value = match kind {
            TuningKind::FilterLevel => control.value.to_string(),
            TuningKind::FilterAutomatic => if control.value == 1 { "On" } else { "Off" }.into(),
            _ => format!("{}%", control.percent(control.value)),
        };
        let current = if let Some(slot) = control.profile_slot {
            format!("{} · slot {slot}: {current_value}", kind.label())
        } else if kind == TuningKind::BrakeForce {
            format!("Last brake force: {current_value}")
        } else {
            format!("{}: {current_value}", kind.label())
        };
        let Some(connection) = control.connection else {
            self.wheel_tuning_drafts.remove(&kind);
            ui.horizontal_wrapped(|ui| {
                ui.add_sized(
                    [210.0, 0.0],
                    egui::Label::new(&current).halign(egui::Align::Min),
                );
                ui.label(
                    RichText::new(
                        if kind == TuningKind::BrakeForce && control.profile_slot.is_none() {
                            "Select an onboard slot to edit brake force."
                        } else if control.profile_slot.is_some()
                            && matches!(kind, TuningKind::FilterAutomatic | TuningKind::FilterLevel)
                        {
                            "Onboard filter pair editing is unavailable."
                        } else {
                            "Read-only driver access."
                        },
                    )
                    .small()
                    .color(MUTED),
                );
            });
            return;
        };
        let ready = self.foreground_idle();
        let draft = self.wheel_tuning_drafts.entry(kind).or_insert_with(|| {
            (
                device_id.into(),
                TuningChange {
                    kind,
                    connection,
                    expected_slot: control.profile_slot,
                    expected_value: control.value,
                    value: control.value,
                },
            )
        });
        if draft.0 != device_id
            || draft.1.connection != connection
            || draft.1.expected_slot != control.profile_slot
            || draft.1.expected_value != control.value
        {
            *draft = (
                device_id.into(),
                TuningChange {
                    kind,
                    connection,
                    expected_slot: control.profile_slot,
                    expected_value: control.value,
                    value: control.value,
                },
            );
        }
        let change = &mut draft.1;
        let submit = ui
            .push_id(
                (
                    device_id,
                    kind,
                    connection,
                    control.profile_slot,
                    control.value,
                ),
                |ui| {
                    ui.horizontal_wrapped(|ui| {
                        ui.add_sized(
                            [210.0, 0.0],
                            egui::Label::new(&current).halign(egui::Align::Min),
                        );
                        ui.label("New");
                        match kind {
                            TuningKind::FilterAutomatic => {
                                let mut enabled = change.value == 1;
                                if ui
                                    .add_enabled(
                                        ready,
                                        egui::Checkbox::new(&mut enabled, "Automatic"),
                                    )
                                    .changed()
                                {
                                    change.value = u16::from(enabled);
                                }
                            }
                            TuningKind::FilterLevel => {
                                ui.add_enabled(
                                    ready,
                                    egui::DragValue::new(&mut change.value).range(1..=15),
                                );
                            }
                            _ => {
                                let mut percent = control.percent(change.value);
                                if ui
                                    .add_enabled(
                                        ready,
                                        egui::DragValue::new(&mut percent)
                                            .range(0..=100)
                                            .suffix("%"),
                                    )
                                    .changed()
                                {
                                    change.value = control.value_for_percent(percent);
                                }
                            }
                        }
                        ui.add_enabled(
                            ready && change.value != control.value,
                            egui::Button::new(if let Some(slot) = control.profile_slot {
                                format!("Apply {} to slot {slot}", kind.label().to_lowercase())
                            } else {
                                format!("Apply {}", kind.label().to_lowercase())
                            }),
                        )
                        .clicked()
                    })
                    .inner
                },
            )
            .inner;
        if submit {
            let change = *change;
            self.send(Request::AdjustWheel {
                device_id: device_id.into(),
                change: Adjustment::Tuning(change),
            });
        }
    }

    fn wheel_lighting_editor(
        &mut self,
        ui: &mut egui::Ui,
        device_id: &str,
        effect: crate::devices::wheel::LightingEffect,
    ) {
        use crate::devices::wheel::{Adjustment, LightingEffect, LightingEffectChange};
        let current = if let Some(slot) = effect.profile_slot {
            format!("Lighting effect · slot {slot}: {}", effect.label())
        } else {
            format!("Lighting effect: {}", effect.label())
        };
        ui.label(current);
        if effect.effect_connection.is_none() && effect.slot_connection.is_none() {
            self.wheel_lighting_draft = None;
            ui.label(
                RichText::new("Read-only driver access.")
                    .small()
                    .color(MUTED),
            );
            return;
        }
        let ready = self.foreground_idle();
        if self
            .wheel_lighting_draft
            .as_ref()
            .is_none_or(|(id, change)| id != device_id || change.expected != effect)
        {
            self.wheel_lighting_draft = Some((
                device_id.into(),
                LightingEffectChange {
                    expected: effect,
                    effect: effect.effect,
                },
            ));
        }
        let change = &mut self
            .wheel_lighting_draft
            .as_mut()
            .expect("lighting draft was populated")
            .1;
        if change.effect == 5 && change.effect != effect.effect {
            ui.label(
                RichText::new(
                    "Custom 1 selection reapplies the driver's cached RGB slot configuration.",
                )
                .small()
                .color(MUTED),
            );
        }
        let submit = ui
            .horizontal_wrapped(|ui| {
                ui.label("New effect");
                ui.add_enabled_ui(ready, |ui| {
                    egui::ComboBox::from_id_salt(("wheel-lighting-effect", device_id, effect))
                        .height(400.0)
                        .selected_text(if change.effect == effect.effect {
                            effect.label()
                        } else {
                            LightingEffect::effect_label(change.effect)
                        })
                        .show_ui(ui, |ui| {
                            for value in
                                (1..=9).filter(|value| effect.connection_for(*value).is_some())
                            {
                                ui.selectable_value(
                                    &mut change.effect,
                                    value,
                                    LightingEffect::effect_label(value),
                                );
                            }
                        });
                });
                ui.add_enabled(
                    ready
                        && change.effect != effect.effect
                        && effect.connection_for(change.effect).is_some(),
                    egui::Button::new(if let Some(slot) = effect.profile_slot {
                        format!("Apply lighting effect to slot {slot}")
                    } else {
                        "Apply lighting effect".into()
                    }),
                )
                .clicked()
            })
            .inner;
        if effect.profile_slot.is_some() {
            ui.label(
                RichText::new("Custom RGB slots can be selected in desktop mode.")
                    .small()
                    .color(MUTED),
            );
        }
        if submit {
            let change = *change;
            self.send(Request::AdjustWheel {
                device_id: device_id.into(),
                change: Adjustment::LightingEffect(change),
            });
        }
    }

    fn wheel_lighting_slot_editor(
        &mut self,
        ui: &mut egui::Ui,
        device_id: &str,
        slot: crate::devices::wheel::LightingSlot,
    ) {
        use crate::devices::wheel::{
            Adjustment, LightingSlotChange, SlotEdit, SlotName, SlotPattern,
        };
        let ready = self.foreground_idle();
        let draft = self
            .wheel_lighting_slot_draft
            .get_or_insert_with(|| WheelLightingSlotDraft::new(device_id, slot));
        draft.refresh(device_id, slot);
        ui.label(title(format!("{} RGB slot", slot.effect.label()), 15.));
        ui.label(RichText::new("Driver-cached slot settings. Applying a pattern uploads its direction and all ten colors.").small().color(MUTED));
        let mut submit = None;
        if let Some(name) = slot.name {
            ui.horizontal_wrapped(|ui| {
                let label = ui.label("Slot name");
                ui.add_enabled(
                    ready && name.connection.is_some(),
                    egui::TextEdit::singleline(&mut draft.name)
                        .desired_width(140.)
                        .char_limit(8),
                )
                .labelled_by(label.id);
                let requested = SlotName::encode(&draft.name);
                if ui
                    .add_enabled(
                        ready
                            && name.connection.is_some()
                            && requested.is_some_and(|value| value != name.name),
                        egui::Button::new("Rename RGB slot"),
                    )
                    .clicked()
                {
                    submit = requested.map(SlotEdit::Name);
                }
                if requested.is_none() {
                    ui.label(
                        RichText::new("Use up to eight printable ASCII characters.")
                            .small()
                            .color(MUTED),
                    );
                }
            });
        }
        if let Some(pattern) = draft.pattern.as_mut() {
            let writable = ready && pattern.writable();
            const DIRECTIONS: [&str; 4] = [
                "Left to right",
                "Right to left",
                "Inside to out",
                "Outside to in",
            ];
            ui.add_enabled_ui(writable, |ui| {
                ui.horizontal(|ui| {
                    let label = ui.label("RGB direction");
                    egui::ComboBox::from_id_salt(("wheel-rgb-direction", device_id, slot.effect))
                        .selected_text(DIRECTIONS[usize::from(pattern.direction)])
                        .show_ui(ui, |ui| {
                            for (index, label) in DIRECTIONS.into_iter().enumerate() {
                                ui.selectable_value(&mut pattern.direction, index as u8, label);
                            }
                        })
                        .response
                        .labelled_by(label.id);
                });
                ui.horizontal_wrapped(|ui| {
                    for (index, color) in pattern.colors.iter_mut().enumerate() {
                        ui.push_id(index, |ui| {
                            ui.vertical(|ui| {
                                let label = ui.label(format!("LED {}", index + 1));
                                let hex = &mut draft.hex_colors[index];
                                if ui
                                    .color_edit_button_srgb(color)
                                    .accessible_name(format!("LED {} color", index + 1))
                                    .changed()
                                {
                                    *hex = SlotPattern::color_hex(*color);
                                }
                                if ui
                                    .add(
                                        egui::TextEdit::singleline(hex)
                                            .desired_width(78.)
                                            .char_limit(6),
                                    )
                                    .labelled_by(label.id)
                                    .changed()
                                    && let Some(value) = SlotPattern::parse_color(hex)
                                {
                                    *color = value;
                                }
                            });
                        });
                    }
                });
                let valid = draft
                    .hex_colors
                    .iter()
                    .all(|hex| SlotPattern::parse_color(hex).is_some());
                if !valid {
                    ui.label(
                        RichText::new("Use six hexadecimal digits for each LED.")
                            .small()
                            .color(MUTED),
                    );
                }
                if ui
                    .add_enabled(
                        valid && Some(*pattern) != slot.pattern,
                        egui::Button::new("Apply RGB pattern"),
                    )
                    .clicked()
                {
                    submit = Some(SlotEdit::Pattern {
                        direction: pattern.direction,
                        colors: pattern.colors,
                    });
                }
            });
            if !pattern.writable() {
                ui.label(RichText::new("Read-only RGB pattern.").small().color(MUTED));
            }
        }
        if let Some(edit) = submit {
            self.notice = None;
            self.notice_since = None;
            self.notice_key = None;
            self.send(Request::AdjustWheel {
                device_id: device_id.into(),
                change: Adjustment::LightingSlot(Box::new(LightingSlotChange {
                    expected: slot,
                    edit,
                })),
            });
        }
    }

    fn wheel_filter_editor(
        &mut self,
        ui: &mut egui::Ui,
        device_id: &str,
        filter: crate::devices::wheel::FilterPair,
    ) {
        use crate::devices::wheel::{Adjustment, FilterPairChange};
        let ready = self.foreground_idle();
        if self
            .wheel_filter_draft
            .as_ref()
            .is_none_or(|(id, change)| id != device_id || change.expected != filter)
        {
            self.wheel_filter_draft = Some((
                device_id.into(),
                FilterPairChange {
                    expected: filter,
                    level: filter.level,
                    automatic: filter.automatic,
                },
            ));
        }
        let change = &mut self.wheel_filter_draft.as_mut().unwrap().1;
        let automatic = if filter.automatic { "On" } else { "Off" };
        ui.label(format!(
            "Force feedback filter · slot {}: {} · Automatic {automatic}",
            filter.slot, filter.level
        ));
        let submit = ui
            .push_id((device_id, filter), |ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.label("New level");
                    ui.add_enabled(ready, egui::DragValue::new(&mut change.level).range(1..=15));
                    ui.add_enabled(
                        ready,
                        egui::Checkbox::new(&mut change.automatic, "Automatic"),
                    );
                    ui.add_enabled(
                        ready
                            && (change.level != filter.level
                                || change.automatic != filter.automatic),
                        egui::Button::new(format!("Apply filter pair to slot {}", filter.slot)),
                    )
                    .clicked()
                })
                .inner
            })
            .inner;
        ui.label(RichText::new("Both values are written together in two driver commands. Refresh if an update fails.").small().color(MUTED));
        if submit {
            let change = *change;
            self.send(Request::AdjustWheel {
                device_id: device_id.into(),
                change: Adjustment::FilterPair(change),
            });
        }
    }

    fn wheel_input_panel(&mut self, ui: &mut egui::Ui, device: &crate::devices::Device) {
        use crate::devices::wheel::axes::Pedals;
        use std::time::{Duration, Instant};

        let Some(epoch) = self.readings.connection_epoch(&device.id) else {
            ui.label("Waiting for device inventory…");
            return;
        };
        if !self.connected || self.topology_pending {
            ui.label("Waiting for device inventory…");
            return;
        }
        let now = Instant::now();
        let reading = self.wheel_inputs.reading.result(&device.id, epoch);
        match reading {
            Some(Ok(sample))
                if self
                    .wheel_inputs
                    .sampled_at
                    .is_some_and(|at| now.duration_since(at) < Duration::from_secs(2)) =>
            {
                let available = ui.available_width();
                let columns = if available >= 450. { 2 } else { 1 };
                let width = ((available - ui.spacing().item_spacing.x * (columns - 1) as f32)
                    / columns as f32)
                    .min(360.);
                egui::Grid::new(("wheel-live-meters", &device.id)).show(ui, |ui| {
                    for (index, reading) in sample.axes.iter().enumerate() {
                        let text = format!("{} · {}%", reading.axis.label(), reading.percent);
                        ui.add(
                            egui::ProgressBar::new(f32::from(reading.percent) / 100.)
                                .desired_width(width)
                                .text(text),
                        );
                        if (index + 1).is_multiple_of(columns) {
                            ui.end_row();
                        }
                    }
                });
                match sample.pedals {
                    Pedals::Separate => {}
                    Pedals::Combined => {
                        ui.label("Switch to separate pedals to check each pedal.");
                    }
                    Pedals::UnknownMode => {
                        ui.label("The driver hasn't reported the pedal mode.");
                    }
                }
                if let Some(buttons) = &sample.buttons {
                    ui.horizontal_wrapped(|ui| {
                        ui.label("Wheel buttons");
                        if buttons.is_empty() {
                            ui.label(
                                RichText::new("Hold a button or D-pad direction to check it.")
                                    .color(MUTED),
                            );
                        }
                        for button in buttons {
                            ui.label(RichText::new(button.label()).color(ACCENT));
                        }
                    });
                }
            }
            Some(Err(issue)) => {
                ui.colored_label(CAUTION, issue);
            }
            _ => {
                ui.label("Reading wheel inputs…");
            }
        };

        // This panel is only drawn on the selected device. Hidden or minimized
        // windows stop scheduling samples, and at most one sample can be queued.
        let visible = ui.is_rect_visible(ui.min_rect())
            && ui.ctx().input(|input| {
                input.viewport().minimized != Some(true)
                    && input.viewport().visible() != Some(false)
                    && !input.viewport().close_requested()
            });
        if !visible
            || self.wheel_inputs.pending
            || self.wheel_pedal_curve_read_pending
            || self.wheel_accessory_read_pending
        {
            return;
        }
        if self.pending == 0
            && let Some(connection) = self
                .editor
                .snapshot
                .wheels
                .get(&device.id)
                .and_then(|wheel| wheel.combined_pedal_access)
            && self
                .wheel_combined_pedals
                .result(&device.id, epoch)
                .is_some_and(|reading| {
                    reading
                        .as_ref()
                        .map_or(true, |state| state.connection == connection)
                })
            && self
                .wheel_combined_pedals_read_at
                .is_some_and(|(at, proof)| {
                    proof == connection && now.duration_since(at) >= Duration::from_secs(2)
                })
        {
            self.send(Request::WheelCombinedPedals {
                device_id: device.id.clone(),
                connection_epoch: epoch,
                connection,
                change: None,
            });
            return;
        }
        if reading.is_some()
            && let Some(next) = self.wheel_inputs.next.filter(|next| *next > now)
        {
            ui.ctx().request_repaint_after(next - now);
        } else if self.pending == 0
            && self
                .tx
                .send(Request::WheelAxes {
                    device_id: device.id.clone(),
                    connection_epoch: epoch,
                })
                .is_ok()
        {
            self.wheel_inputs.pending = true;
        }
    }

    fn wheel_profile_range(&mut self, ui: &mut egui::Ui, device_id: &str) {
        let ready = self.foreground_idle();
        let Some(profile) = self.editor.draft.as_mut() else {
            return;
        };
        let saved = profile
            .devices
            .get(device_id)
            .and_then(|settings| settings.wheel_range);
        let proposed = self
            .wheel_range_draft
            .as_ref()
            .filter(|(id, change)| id == device_id && change.expected_slot.is_none())
            .map(|(_, change)| change.degrees);
        ui.horizontal_wrapped(|ui| {
            ui.label(saved.map_or_else(
                || "No profile range".into(),
                |degrees| format!("Profile range: {degrees}°"),
            ));
            if ui
                .add_enabled(
                    ready && proposed.is_some() && proposed != saved,
                    egui::Button::new("Use range in profile"),
                )
                .clicked()
            {
                profile
                    .devices
                    .entry(device_id.into())
                    .or_default()
                    .wheel_range = proposed;
                self.editor.dirty = true;
            }
            if saved.is_some()
                && ui
                    .add_enabled(ready, egui::Button::new("Clear profile range"))
                    .clicked()
                && let Some(settings) = profile.devices.get_mut(device_id)
            {
                settings.wheel_range = None;
                self.editor.dirty = true;
            }
        });
    }

    fn wheel_range_editor(
        &mut self,
        ui: &mut egui::Ui,
        device_id: &str,
        current: u16,
        control: crate::devices::wheel::RangeControl,
    ) {
        use crate::devices::wheel::{Adjustment, RangeChange};
        if self.wheel_range_draft.as_ref().is_none_or(|(id, change)| {
            id != device_id
                || change.connection != control.connection
                || change.expected_slot != control.profile_slot
                || change.expected_degrees != current
        }) {
            self.wheel_range_draft = Some((
                device_id.into(),
                RangeChange {
                    connection: control.connection,
                    expected_slot: control.profile_slot,
                    expected_degrees: current,
                    degrees: current,
                },
            ));
        }
        let ready = self.foreground_idle();
        let (_, change) = self
            .wheel_range_draft
            .as_mut()
            .expect("range draft was populated");
        let submit = ui
            .push_id(
                (device_id, control.connection, control.profile_slot, current),
                |ui| {
                    ui.horizontal_wrapped(|ui| {
                        ui.label("New range");
                        ui.add_enabled(
                            ready,
                            egui::DragValue::new(&mut change.degrees)
                                .range(control.min_degrees..=control.max_degrees)
                                .suffix("°"),
                        );
                        ui.add_enabled(
                            ready && change.degrees != current,
                            egui::Button::new(if let Some(slot) = control.profile_slot {
                                format!("Apply range to slot {slot}")
                            } else {
                                "Apply range".into()
                            }),
                        )
                        .clicked()
                    })
                    .inner
                },
            )
            .inner;
        if submit {
            let change = *change;
            self.send(Request::AdjustWheel {
                device_id: device_id.into(),
                change: Adjustment::Range(change),
            });
        }
    }

    fn wheel_combined_pedal_editor(
        &mut self,
        ui: &mut egui::Ui,
        device: &crate::devices::Device,
        connection: [u64; 6],
    ) {
        use crate::devices::wheel::{PedalControl, PedalMode};
        let Some(epoch) = self.readings.connection_epoch(&device.id) else {
            return;
        };
        if self
            .wheel_combined_pedals_read_at
            .is_some_and(|(_, proof)| proof != connection)
        {
            self.wheel_combined_pedals.clear(&device.id);
            self.wheel_combined_pedals_read_at = None;
        }
        let reading = self.wheel_combined_pedals.result(&device.id, epoch);
        let state = reading
            .and_then(|result| result.as_ref().ok())
            .copied()
            .filter(|state| state.connection == connection);
        let needs_read =
            reading.is_none() || reading.is_some_and(|reading| reading.is_ok() && state.is_none());
        let refresh = ui
            .add_enabled(
                self.foreground_idle(),
                egui::Button::new("Refresh pedal mode"),
            )
            .clicked();
        match (state, reading) {
            (Some(state), _) => {
                ui.label(match state.mode {
                    PedalMode::Separate => "Pedal axes separate",
                    _ => "Accelerator and brake combined",
                });
                if state.writable {
                    self.wheel_pedal_editor(
                        ui,
                        &device.id,
                        state.mode,
                        PedalControl {
                            connection,
                            accelerator_clutch: false,
                        },
                        Some(epoch),
                    );
                } else {
                    self.wheel_pedal_draft = None;
                    ui.label("Read-only pedal mode access.");
                }
            }
            (_, Some(Err(issue))) => {
                self.wheel_pedal_draft = None;
                ui.colored_label(CAUTION, issue);
            }
            _ => {
                self.wheel_pedal_draft = None;
                ui.label("Reading pedal mode…");
            }
        }
        if self.foreground_idle() && (needs_read || refresh) {
            self.send(Request::WheelCombinedPedals {
                device_id: device.id.clone(),
                connection_epoch: epoch,
                connection,
                change: None,
            });
        }
    }

    fn wheel_accessory_editor(
        &mut self,
        ui: &mut egui::Ui,
        device: &crate::devices::Device,
        connection: [u64; 6],
        profile: Option<crate::devices::wheel::WheelProfile>,
    ) {
        use crate::devices::wheel::{AccessoryChange, AccessoryMode};
        use std::time::{Duration, Instant};
        let Some(epoch) = self.readings.connection_epoch(&device.id) else {
            return;
        };
        let ready = self.foreground_idle();
        let read_ready = self.pending == 0
            && !self.wheel_accessory_read_pending
            && !self.wheel_pedal_curve_read_pending
            && !self.topology_pending;
        let scope = (connection, profile);
        if self.wheel_accessory.scope != Some(scope) {
            self.wheel_accessory = WheelAccessory {
                scope: Some(scope),
                ..Default::default()
            };
        }
        let result = self.wheel_accessory.reading.result(&device.id, epoch);
        let mut refresh = false;
        let mut change = None;
        let region = ui.scope(|ui| {
            ui.horizontal_wrapped(|ui| {
                ui.label(title("Racing accessories", 16.));
                refresh = ui.add_enabled(read_ready, egui::Button::new("Refresh accessory settings")).clicked();
            });
            match result {
                Some(Ok(state)) if state.connection == connection => {
                    if let Some(connected) = &state.connected {
                        ui.label(connected);
                    } else {
                        ui.label("No connected racing accessory reported.");
                    }
                    if let Some(mode) = state.mode {
                        ui.label(title(mode.mode.label(), 14.));
                        if let Some(control) = state.control {
                            let label = mode.mode.setting_label();
                            if let Some(curve) = control.curve {
                                ui.label(RichText::new(if curve.loaded_points == 0 { "Built-in handbrake curve".into() } else { format!("{} / {} curve points loaded", curve.loaded_points, curve.maximum_points) }).small().color(MUTED));
                                ui.label(RichText::new("Sensitivity is driver-cached; applying replaces the analog handbrake curve.").small().color(MUTED));
                            }
                            if mode.mode == AccessoryMode::Shifter {
                                ui.label(RichText::new("The driver applies both shift directions and reports one direction for readback.").small().color(MUTED));
                            }
                            if control.connection.is_some() {
                                let draft = self.wheel_accessory.draft.get_or_insert_with(|| (device.id.clone(), epoch, AccessoryChange { expected: state.clone(), value: control.value }));
                                if draft.0 != device.id || draft.1 != epoch || draft.2.expected != *state {
                                    *draft = (device.id.clone(), epoch, AccessoryChange { expected: state.clone(), value: control.value });
                                }
                                ui.horizontal_wrapped(|ui| {
                                    let value_label = ui.label(format!("{label}: {}%", control.value));
                                    ui.label("New value");
                                    ui.add_enabled(ready, egui::DragValue::new(&mut draft.2.value).range(mode.mode.minimum()..=100).suffix("%")).labelled_by(value_label.id);
                                    if ui.add_enabled(ready, egui::Button::new(format!("Apply {}", label.to_lowercase()))).clicked() {
                                        change = Some(Box::new(draft.2.clone()));
                                    }
                                });
                            } else {
                                self.wheel_accessory.draft = None;
                                ui.label(format!("{label}: {}% · Read-only", control.value));
                            }
                        } else {
                            self.wheel_accessory.draft = None;
                            ui.label("No settings for this accessory mode were reported.");
                        }
                    } else {
                        self.wheel_accessory.draft = None;
                        if state.connected.is_some() { ui.label("No accessory mode controls reported."); }
                    }
                }
                Some(Err(issue)) => {
                    self.wheel_accessory.draft = None;
                    ui.colored_label(CAUTION, issue);
                }
                _ => {
                    self.wheel_accessory.draft = None;
                    ui.label("Reading accessory settings…");
                }
            }
        });
        let now = Instant::now();
        let interval = Duration::from_secs(2);
        let visible = ui.is_rect_visible(region.response.rect);
        let editing = self
            .wheel_accessory
            .draft
            .as_ref()
            .is_some_and(|(_, _, draft)| {
                draft
                    .expected
                    .control
                    .is_some_and(|control| control.value != draft.value)
            });
        let age = self
            .wheel_accessory
            .read_at
            .map(|at| now.saturating_duration_since(at));
        let initial = result.is_none();
        let retry_at = self.wheel_accessory.retry_at.filter(|at| *at > now);
        if ready && let Some(change) = change {
            self.notice = None;
            self.notice_since = None;
            self.notice_key = None;
            self.send(Request::WheelAccessory {
                device_id: device.id.clone(),
                connection_epoch: epoch,
                connection,
                change: Some(change),
            });
        } else if read_ready
            && (refresh
                || (retry_at.is_none()
                    && (initial || (visible && !editing && age.is_none_or(|age| age >= interval)))))
            && self
                .tx
                .send(Request::WheelAccessory {
                    device_id: device.id.clone(),
                    connection_epoch: epoch,
                    connection,
                    change: None,
                })
                .is_ok()
        {
            self.wheel_accessory_read_pending = true;
        }
        if let Some(at) = retry_at {
            ui.ctx()
                .request_repaint_after(at.saturating_duration_since(now));
        }
        if visible && !editing {
            ui.ctx().request_repaint_after(
                interval
                    .saturating_sub(age.unwrap_or_default())
                    .max(Duration::from_millis(100)),
            );
        }
    }

    fn wheel_pedal_curve_editor(
        &mut self,
        ui: &mut egui::Ui,
        device: &crate::devices::Device,
        access: [Option<[u64; 6]>; 3],
    ) {
        use crate::devices::wheel::{PedalAxis, PedalCurveChange, PedalCurveEdit};
        let Some(epoch) = self.readings.connection_epoch(&device.id) else {
            return;
        };
        let ready = self.foreground_idle();
        self.wheel_pedal_curves.update_access(access);
        let mut action = None;
        let mut initial = None;
        let mut available = false;
        let mut pending = false;
        let mut failed = false;
        ui.horizontal_wrapped(|ui| {
            ui.label(title("Pedal response", 16.));
            if ui
                .add_enabled(
                    ready && !self.wheel_pedal_curve_read_pending,
                    egui::Button::new("Refresh pedal response"),
                )
                .clicked()
            {
                self.wheel_pedal_curves.readings.clear();
                self.wheel_pedal_curves.drafts.clear();
                self.wheel_pedal_curves.retries.clear();
            }
        });
        let now = std::time::Instant::now();
        for axis in PedalAxis::ALL {
            let Some(connection) = access[axis.index()] else {
                continue;
            };
            let reading = self
                .wheel_pedal_curves
                .readings
                .get(&axis)
                .and_then(|read| read.result(&device.id, epoch));
            match reading {
                Some(Ok(Some(curve))) if curve.connection == connection => {
                    if !available {
                        ui.label(RichText::new("Applying sensitivity or deadzone replaces this pedal's curve. Slider values are driver-cached.").small().color(MUTED));
                    }
                    available = true;
                    let curve = *curve;
                    ui.push_id((&device.id, epoch, axis.index()), |ui| {
                        ui.label(title(axis.label(), 14.));
                        ui.label(
                            RichText::new(if curve.loaded_points == 0 {
                                "Built-in curve".into()
                            } else {
                                format!(
                                    "{} / {} curve points loaded",
                                    curve.loaded_points, curve.maximum_points
                                )
                            })
                            .small()
                            .color(MUTED),
                        );
                        let sensitivity =
                            curve.sensitivity.filter(|value| value.connection.is_some());
                        let deadzone = curve.deadzone.filter(|value| value.connection.is_some());
                        if let Some(value) =
                            curve.sensitivity.filter(|value| value.connection.is_none())
                        {
                            ui.label(format!("Cached sensitivity: {} · Read-only", value.value));
                        }
                        if let Some(value) =
                            curve.deadzone.filter(|value| value.connection.is_none())
                        {
                            ui.label(format!(
                                "Cached deadzone: {}% lower, {}% upper · Read-only",
                                value.lower, value.upper
                            ));
                        }
                        if sensitivity.is_none() && deadzone.is_none() {
                            ui.label("Read-only pedal response.");
                            return;
                        }
                        let default_edit = sensitivity
                            .map(|value| PedalCurveEdit::Sensitivity(value.value))
                            .or_else(|| {
                                deadzone.map(|value| PedalCurveEdit::Deadzone {
                                    lower: value.lower,
                                    upper: value.upper,
                                })
                            })
                            .expect("one writable generator");
                        let draft =
                            self.wheel_pedal_curves
                                .drafts
                                .entry(axis)
                                .or_insert(PedalCurveDraft {
                                    device_id: device.id.clone(),
                                    epoch,
                                    expected: curve,
                                    edit: default_edit,
                                });
                        if draft.device_id != device.id
                            || draft.epoch != epoch
                            || draft.expected != curve
                        {
                            let edit = if draft.device_id == device.id
                                && draft.epoch == epoch
                                && draft.expected.connection == curve.connection
                                && matches!(draft.edit, PedalCurveEdit::Deadzone { .. })
                            {
                                deadzone
                                    .map(|value| PedalCurveEdit::Deadzone {
                                        lower: value.lower,
                                        upper: value.upper,
                                    })
                                    .unwrap_or(default_edit)
                            } else {
                                default_edit
                            };
                            *draft = PedalCurveDraft {
                                device_id: device.id.clone(),
                                epoch,
                                expected: curve,
                                edit,
                            };
                        }
                        ui.add_enabled_ui(ready, |ui| {
                            ui.horizontal(|ui| {
                                if let Some(sensitivity) = sensitivity
                                    && ui
                                        .selectable_label(
                                            matches!(draft.edit, PedalCurveEdit::Sensitivity(_)),
                                            "Sensitivity",
                                        )
                                        .clicked()
                                    && !matches!(draft.edit, PedalCurveEdit::Sensitivity(_))
                                {
                                    draft.edit = PedalCurveEdit::Sensitivity(sensitivity.value);
                                }
                                if let Some(deadzone) = deadzone
                                    && ui
                                        .selectable_label(
                                            matches!(draft.edit, PedalCurveEdit::Deadzone { .. }),
                                            "Deadzone",
                                        )
                                        .clicked()
                                    && !matches!(draft.edit, PedalCurveEdit::Deadzone { .. })
                                {
                                    draft.edit = PedalCurveEdit::Deadzone {
                                        lower: deadzone.lower,
                                        upper: deadzone.upper,
                                    };
                                }
                            });
                            let (valid, label) = match &mut draft.edit {
                                PedalCurveEdit::Sensitivity(value) => {
                                    ui.horizontal(|ui| {
                                        let label = ui.label("Sensitivity");
                                        ui.add(egui::Slider::new(value, 0..=100).show_value(true))
                                            .labelled_by(label.id);
                                    });
                                    (true, "Apply sensitivity curve")
                                }
                                PedalCurveEdit::Deadzone { lower, upper } => {
                                    ui.horizontal_wrapped(|ui| {
                                        let label = ui.label("Lower deadzone");
                                        ui.add(
                                            egui::DragValue::new(lower).range(0..=99).suffix("%"),
                                        )
                                        .labelled_by(label.id);
                                        let label = ui.label("Upper deadzone");
                                        ui.add(
                                            egui::DragValue::new(upper).range(0..=99).suffix("%"),
                                        )
                                        .labelled_by(label.id);
                                    });
                                    let valid = u16::from(*lower) + u16::from(*upper) < 100;
                                    if !valid {
                                        ui.colored_label(
                                            CAUTION,
                                            "Combined deadzones must be below 100%.",
                                        );
                                    }
                                    (valid, "Apply deadzone curve")
                                }
                            };
                            if ui
                                .add_enabled(valid, egui::Button::new(label))
                                .accessible_name(format!("{label} for {}", axis.label()))
                                .clicked()
                            {
                                action = Some((
                                    axis,
                                    connection,
                                    Some(Box::new(PedalCurveChange {
                                        expected: curve,
                                        edit: draft.edit,
                                    })),
                                ));
                            }
                        });
                    });
                }
                Some(Ok(None)) => {}
                Some(Err(issue)) => {
                    failed = true;
                    ui.colored_label(CAUTION, format!("{}: {issue}", axis.label()));
                }
                _ => {
                    pending = true;
                    if let Some((at, _)) = self
                        .wheel_pedal_curves
                        .retries
                        .get(&axis)
                        .filter(|(at, _)| *at > now)
                    {
                        ui.ctx()
                            .request_repaint_after(at.saturating_duration_since(now));
                    } else {
                        initial.get_or_insert((axis, connection));
                    }
                }
            }
        }
        if pending {
            ui.label("Reading pedal response…");
        }
        if !available && !pending && !failed {
            ui.label("Pedal response curves are unavailable from the driver.");
        }
        if ready && let Some((axis, connection, change)) = action {
            self.wheel_pedal_notice = None;
            self.notice = None;
            self.notice_since = None;
            self.notice_key = None;
            self.send(Request::WheelPedalCurve {
                device_id: device.id.clone(),
                connection_epoch: epoch,
                axis,
                connection,
                change,
            });
        } else if self.pending == 0
            && !self.wheel_pedal_curve_read_pending
            && !self.wheel_accessory_read_pending
            && !self.topology_pending
            && let Some((axis, connection)) = initial
            && self
                .tx
                .send(Request::WheelPedalCurve {
                    device_id: device.id.clone(),
                    connection_epoch: epoch,
                    axis,
                    connection,
                    change: None,
                })
                .is_ok()
        {
            self.wheel_pedal_curve_read_pending = true;
        }
    }

    fn wheel_pedal_editor(
        &mut self,
        ui: &mut egui::Ui,
        device_id: &str,
        current: crate::devices::wheel::PedalMode,
        control: crate::devices::wheel::PedalControl,
        combined_epoch: Option<u64>,
    ) {
        use crate::devices::wheel::{Adjustment, PedalChange, PedalMode};
        if self.wheel_pedal_draft.as_ref().is_none_or(|(id, change)| {
            id != device_id
                || change.connection != control.connection
                || change.expected_mode != current
                || (change.mode == PedalMode::AcceleratorClutch && !control.accelerator_clutch)
        }) {
            self.wheel_pedal_draft = Some((
                device_id.into(),
                PedalChange {
                    connection: control.connection,
                    expected_mode: current,
                    mode: current,
                },
            ));
        }
        let ready = self.foreground_idle();
        let (_, change) = self
            .wheel_pedal_draft
            .as_mut()
            .expect("pedal draft was populated");
        let submit = ui
            .horizontal_wrapped(|ui| {
                ui.label("Pedal mode");
                ui.add_enabled_ui(ready, |ui| {
                    egui::ComboBox::from_id_salt((
                        "pedal-mode",
                        device_id,
                        control.connection,
                        current,
                    ))
                    .selected_text(change.mode.label())
                    .show_ui(ui, |ui| {
                        for mode in [
                            PedalMode::Separate,
                            PedalMode::AcceleratorBrake,
                            PedalMode::AcceleratorClutch,
                        ] {
                            if mode != PedalMode::AcceleratorClutch || control.accelerator_clutch {
                                ui.selectable_value(&mut change.mode, mode, mode.label());
                            }
                        }
                    });
                });
                ui.add_enabled(
                    ready && change.mode != current,
                    egui::Button::new("Apply pedal mode"),
                )
                .clicked()
            })
            .inner;
        if submit {
            let change = *change;
            if let Some(epoch) = combined_epoch {
                self.send(Request::WheelCombinedPedals {
                    device_id: device_id.into(),
                    connection_epoch: epoch,
                    connection: change.connection,
                    change: Some(change),
                });
            } else {
                self.send(Request::AdjustWheel {
                    device_id: device_id.into(),
                    change: Adjustment::Pedals(change),
                });
            }
        }
    }

    fn onboard_profiles(&mut self, ui: &mut egui::Ui, device: &crate::devices::Device) {
        let Some(epoch) = self.readings.connection_epoch(&device.id) else {
            return;
        };
        if self
            .readings
            .hidpp
            .get(&device.id)
            .and_then(|state| state.onboard_mode)
            .is_none()
            && self.onboard.result(&device.id, epoch).is_none()
        {
            return;
        }
        let ready = self.connected && !self.topology_pending && self.foreground_idle();
        let mut read = false;
        let mut apply = None;
        let mut select = None;
        let mut directory_change = None;
        ui.horizontal_wrapped(|ui| {
            ui.label(title("Onboard memory", 14.));
            read = ui
                .add_enabled(ready, egui::Button::new("Read onboard profiles"))
                .clicked();
        });
        if read
            || self
                .onboard_shift_draft
                .as_ref()
                .is_some_and(|draft| draft.device_id != device.id)
        {
            self.onboard_shift_draft = None;
            self.onboard_confirmation = None;
        }
        if self.onboard_confirmation.is_some_and(|confirmation| {
            self.onboard
                .result(&device.id, epoch)
                .and_then(|result| result.as_ref().ok())
                .and_then(|readback| readback.approval)
                != Some(confirmation.approval)
        }) {
            self.onboard_confirmation = None;
        }
        match self
            .onboard
            .result(&device.id, epoch)
            .filter(|_| self.connected && !self.topology_pending)
        {
            Some(Ok(readback)) => {
                let backup = &readback.backup;
                let count = backup.profiles.len();
                let noun = if count == 1 { "profile" } else { "profiles" };
                ui.horizontal_wrapped(|ui| {
                    if readback.needs_read {
                        ui.label("Last verified backup. A fresh read is required before writing.");
                    } else {
                        ui.label(format!(
                            "{count} onboard {noun} read and checksums verified"
                        ));
                    }
                    if ui
                        .add_enabled(ready && !read, egui::Button::new("Copy backup JSON"))
                        .clicked()
                    {
                        match serde_json::to_string_pretty(backup) {
                            Ok(json) => {
                                ui.ctx().copy_text(json);
                                self.notice = Some(("Onboard profile backup copied".into(), false));
                            }
                            Err(error) => self.notice = Some((error.to_string(), true)),
                        }
                    }
                    if let Some(slot) = backup.selected_slot {
                        ui.label(format!("Selected onboard profile at read: {slot}"));
                    }
                });
                if let Some(offer) = &readback.selection {
                    ui.horizontal_wrapped(|ui| {
                        for slot in &offer.slots {
                            if ui
                                .add_enabled(
                                    ready
                                        && !read
                                        && !readback.needs_read
                                        && !readback.write_pending
                                        && self.onboard_shift_draft.is_none()
                                        && self.onboard_confirmation.is_none()
                                        && self
                                            .readings
                                            .hidpp
                                            .get(&device.id)
                                            .and_then(|state| state.onboard_mode)
                                            == Some(1),
                                    egui::Button::new(format!("Select onboard profile {slot}")),
                                )
                                .clicked()
                            {
                                let mut previous = readback.clone();
                                previous.selection = None;
                                previous.approval = None;
                                previous.needs_read = true;
                                select = Some((
                                    previous,
                                    Request::SelectOnboardProfile {
                                        device_id: device.id.clone(),
                                        connection_epoch: epoch,
                                        approval: offer.approval,
                                        slot: *slot,
                                    },
                                ));
                            }
                        }
                    });
                }
                if readback.write_pending {
                    ui.colored_label(
                        CAUTION,
                        "Reconnect the mouse before writing another onboard draft.",
                    );
                }
                if let Some(approval) = readback.approval
                    && !readback.needs_read
                    && !readback.write_pending
                    && backup
                        .profiles
                        .iter()
                        .any(|profile| backup.profile_enable_change(profile.slot).is_some())
                {
                    ui.collapsing("Enabled onboard profiles", |ui| {
                        for profile in &backup.profiles {
                            let slot = profile.slot;
                            let state = if Some(slot) == backup.selected_slot {
                                "Selected"
                            } else if profile.flag == 1 {
                                "Enabled"
                            } else {
                                "Disabled"
                            };
                            ui.horizontal_wrapped(|ui| {
                                ui.label(format!("Profile {slot} · {state}"));
                                if let Some(name) =
                                    backup.profile_name(slot).filter(|name| !name.is_empty())
                                {
                                    ui.label(name);
                                }
                                if let Some(enabled) = backup.profile_enable_change(slot) {
                                    let confirmation = OnboardConfirmation {
                                        slot,
                                        approval,
                                        enabled: Some(enabled),
                                    };
                                    let action = if enabled { "Enable" } else { "Disable" };
                                    if self.onboard_confirmation == Some(confirmation) {
                                        ui.label(format!("{action} onboard profile {slot}?"));
                                        if ui
                                            .add_enabled(
                                                ready && !read,
                                                widgets::primary(&format!("Confirm {action}")),
                                            )
                                            .clicked()
                                        {
                                            let mut previous = readback.clone();
                                            previous.approval = None;
                                            previous.selection = None;
                                            previous.needs_read = true;
                                            directory_change = Some((
                                                previous,
                                                Request::SetOnboardProfileEnabled {
                                                    device_id: device.id.clone(),
                                                    connection_epoch: epoch,
                                                    approval,
                                                    slot,
                                                    enabled,
                                                },
                                            ));
                                        }
                                        if ui.button("Cancel change").clicked() {
                                            self.onboard_confirmation = None;
                                        }
                                    } else if ui
                                        .add_enabled(
                                            ready
                                                && !read
                                                && self.onboard_shift_draft.is_none()
                                                && self.onboard_confirmation.is_none(),
                                            egui::Button::new(format!("{action} profile {slot}")),
                                        )
                                        .clicked()
                                    {
                                        self.onboard_confirmation = Some(confirmation);
                                    }
                                }
                            });
                        }
                    });
                }
                if backup.profiles.iter().any(|slot| {
                    slot.g_shift.is_some()
                        || backup.stored_sensitivity(slot.slot).is_some()
                        || backup.profile_name(slot.slot).is_some()
                }) {
                    let section_title = if backup.profiles.iter().any(|slot| {
                        backup.stored_sensitivity(slot.slot).is_some()
                            || backup.profile_name(slot.slot).is_some()
                    }) {
                        "Onboard profile settings"
                    } else {
                        "G-SHIFT bindings"
                    };
                    ui.collapsing(section_title, |ui| {
                        for profile in &backup.profiles {
                            let layer = profile.g_shift.as_ref();
                            let sensitivity = backup.stored_sensitivity(profile.slot);
                            let name = backup.profile_name(profile.slot);
                            let settings_available = sensitivity.is_some() || name.is_some();
                            if layer.is_none() && !settings_available {
                                continue;
                            }
                            let mut opened_draft = false;
                            ui.horizontal_wrapped(|ui| {
                                ui.label(title(format!("Onboard profile {}", profile.slot), 13.));
                                if let Some(name) = name.as_deref().filter(|name| !name.is_empty()) {
                                    ui.label(name);
                                }
                                if self.onboard_shift_draft.is_none()
                                    && ui
                                        .add_enabled(
                                            ready && !read && self.onboard_confirmation.is_none(),
                                            egui::Button::new(if settings_available { "Edit onboard settings" } else { "Edit G-SHIFT" }),
                                        )
                                        .clicked()
                                {
                                    let normal_actions = if layer.is_some() { backup.g_shift_normal_actions(profile.slot) } else { Ok(Vec::new()) };
                                    match normal_actions {
                                        Ok(normal_actions) => {
                                            opened_draft = true;
                                            self.onboard_shift_draft = Some(GShiftDraft {
                                                device_id: device.id.clone(),
                                                epoch,
                                                slot: profile.slot,
                                                layer: ButtonLayer::Alternate,
                                                normal_actions,
                                                edits: GShiftEdits::new(),
                                                sensitivity: sensitivity.clone(),
                                                original_sensitivity: sensitivity.clone(),
                                                scalar_limits: backup.scalar_limits.clone(),
                                                remembered_scalar_stages: [None; 5],
                                                remembered_stages: [None; 5],
                                                name: name.clone(),
                                                original_name: name.clone(),
                                                show_sensitivity: sensitivity.is_some() && layer.is_none(),
                                            });
                                        }
                                        Err(error) => self.notice = Some((error.to_string(), true)),
                                    }
                                }
                            });
                            let mut draft = self
                                .onboard_shift_draft
                                .as_mut()
                                .filter(|draft| draft.slot == profile.slot);
                            if let Some(layer) = layer {
                                let trigger_slots = draft.as_ref().map_or_else(
                                    || layer.trigger_slots.clone(),
                                    |draft| draft.trigger_slots(),
                                );
                                if trigger_slots.is_empty() {
                                    ui.label(if draft.is_some() {
                                        "No G-SHIFT trigger in draft"
                                    } else {
                                        "No G-SHIFT button assigned"
                                    });
                                } else {
                                    let triggers = trigger_slots
                                        .iter()
                                        .map(u8::to_string)
                                        .collect::<Vec<_>>()
                                        .join(", ");
                                    let label = if draft.is_some() {
                                        "Draft G-SHIFT trigger slots"
                                    } else {
                                        "G-SHIFT trigger slots"
                                    };
                                    ui.label(format!("{label}: {triggers}"));
                                }
                            }
                            if layer.is_none() {
                                ui.label(RichText::new("Button table unavailable. Settings export only.").small().color(MUTED));
                            }
                            let mut discard = false;
                            if let Some(draft) = draft.as_deref_mut() {
                                ui.add_enabled_ui(ready && self.onboard_confirmation.is_none(), |ui| draft.edit_name(ui));
                                ui.horizontal_wrapped(|ui| {
                                    if layer.is_some() {
                                        let alternate = ui.selectable_label(!draft.show_sensitivity && draft.layer == ButtonLayer::Alternate, "Alternate actions");
                                        if opened_draft || alternate.clicked() {
                                            draft.show_sensitivity=false;
                                            draft.layer=ButtonLayer::Alternate;
                                            alternate.request_focus();
                                        }
                                        let triggers = ui.selectable_label(!draft.show_sensitivity && draft.layer == ButtonLayer::Normal,"Trigger buttons");
                                        if triggers.clicked() {
                                            draft.show_sensitivity=false;
                                            draft.layer=ButtonLayer::Normal;
                                            triggers.request_focus();
                                        }
                                    }
                                    if draft.sensitivity.is_some() && ui.selectable_label(draft.show_sensitivity, "Stored sensitivity").clicked() { draft.show_sensitivity=true; }
                                    if ui
                                        .add_enabled(
                                            ready && draft.has_edits() && draft.valid(),
                                            egui::Button::new("Copy edited backup"),
                                        )
                                        .clicked()
                                    {
                                        match backup
                                            .edit_profile(draft.slot, &draft.edits, draft.sensitivity_edit(), draft.name_edit())
                                            .and_then(|updated| {
                                                serde_json::to_string_pretty(&updated)
                                                    .map_err(Into::into)
                                            }) {
                                            Ok(json) => {
                                                ui.ctx().copy_text(json);
                                                self.notice = Some((
                                                    "Edited onboard backup copied".into(),
                                                    false,
                                                ));
                                            }
                                            Err(error) => {
                                                self.notice = Some((error.to_string(), true))
                                            }
                                        }
                                    }
                                    discard = ui.button(if draft.sensitivity.is_some() || draft.name.is_some() { "Discard onboard draft" } else { "Discard G-SHIFT draft" }).clicked();
                                });
                                if layer.is_some() && profile.flag == 1 && backup.onboard_mode != Some(1) && draft.has_edits() {
                                    ui.label(RichText::new("Enabled slots require a verified read in onboard mode before writing.").small().color(MUTED));
                                }
                                let approval = readback.approval.filter(|_| layer.is_some() && draft.has_edits() && draft.valid());
                                if let Some((approval, target)) = approval.zip(backup.profile_edit_target(profile.slot)) {
                                    let confirmation = OnboardConfirmation {
                                        slot: profile.slot,
                                        approval,
                                        enabled: None,
                                    };
                                    if self.onboard_confirmation == Some(confirmation) {
                                        let target_label = match target {
                                            ProfileEditTarget::Disabled => "disabled",
                                            ProfileEditTarget::Enabled => "enabled",
                                            ProfileEditTarget::Active => "active",
                                        };
                                        ui.label(format!("Write draft to {target_label} onboard profile {} on {}?", profile.slot, device.name));
                                        if target == ProfileEditTarget::Active {
                                            ui.colored_label(CAUTION, "This writes the currently selected profile. Copy the original backup first if you want to keep it.");
                                        }
                                        if target != ProfileEditTarget::Disabled {
                                            ui.colored_label(CAUTION, "Leave the selected profile unchanged until verification finishes.");
                                        }
                                        ui.colored_label(CAUTION, "Experimental write. Keep the mouse connected until verification finishes.");
                                        ui.horizontal_wrapped(|ui| {
                                            if ui
                                                .add_enabled(
                                                    ready && !read,
                                                    widgets::primary(if draft.has_settings_edit() { "Write onboard settings to mouse" } else { "Write G-SHIFT to mouse" }),
                                                )
                                                .clicked()
                                            {
                                                let edits = draft
                                                    .edits
                                                    .iter()
                                                    .map(|(&(layer, button), &action)| {
                                                        crate::devices::onboard::ShiftEdit {
                                                            layer,
                                                            button,
                                                            action,
                                                        }
                                                    })
                                                    .collect();
                                                let mut previous = readback.clone();
                                                previous.approval = None;
                                                previous.needs_read = true;
                                                apply = Some((
                                                    previous,
                                                    Request::ApplyOnboardProfile {
                                                        device_id: device.id.clone(),
                                                        connection_epoch: epoch,
                                                        approval,
                                                        slot: profile.slot,
                                                        edits,
                                                        sensitivity: draft.sensitivity_edit().cloned(),
                                                        name: draft.name_edit().map(str::to_owned),
                                                    },
                                                ));
                                            }
                                            if ui.button("Cancel write").clicked() {
                                                self.onboard_confirmation = None;
                                            }
                                        });
                                    } else if ui
                                        .add_enabled(
                                            ready && !read,
                                            egui::Button::new(if draft.has_settings_edit() { "Apply onboard draft" } else { "Apply G-SHIFT draft" }),
                                        )
                                        .clicked()
                                    {
                                        self.onboard_confirmation = Some(confirmation);
                                    }
                                } else {
                                    self.onboard_confirmation = None;
                                }
                            }
                            if let Some(draft) = draft.as_deref_mut().filter(|draft| draft.show_sensitivity) {
                                ui.add_enabled_ui(ready && self.onboard_confirmation.is_none(), |ui| draft.edit_sensitivity(ui));
                            } else if let Some(layer) = layer {
                            egui::Grid::new(("onboard_shift_actions", profile.slot))
                                .min_col_width(0.)
                                .min_row_height(0.)
                                .spacing([12., 6.])
                                .show(ui, |ui| {
                                    if draft.is_some() {
                                        for header in ["Button", "Stored action", "Draft action"] {
                                            ui.label(RichText::new(header).small().color(MUTED));
                                        }
                                        ui.end_row();
                                    }
                                    for (index, alternate) in
                                        layer.alternate_actions.iter().enumerate()
                                    {
                                        let action = draft
                                            .as_ref()
                                            .filter(|draft| draft.layer == ButtonLayer::Normal)
                                            .map_or(*alternate, |draft| {
                                                draft.normal_actions[index]
                                            });
                                        let [a, b, c, d] = action;
                                        let raw = format!("{a:02X} {b:02X} {c:02X} {d:02X}");
                                        ui.label(format!("Button slot {}", index + 1));
                                        if let Some(label) = onboard_action_label(action) {
                                            ui.label(label).on_hover_text(&raw);
                                        } else {
                                            ui.monospace(&raw);
                                        }
                                        if let Some(draft) = draft.as_deref_mut() {
                                            ui.add_enabled_ui(
                                                ready && self.onboard_confirmation.is_none(),
                                                |ui| {
                                                    draft.edit_row(ui, index as u8 + 1, action);
                                                },
                                            );
                                        }
                                        ui.end_row();
                                    }
                                });
                            }
                            if discard {
                                self.onboard_shift_draft = None;
                                self.onboard_confirmation = None;
                            }
                        }
                    });
                }
            }
            Some(Err(issue)) => {
                ui.colored_label(CAUTION, issue);
            }
            None => {
                ui.label("Export a read-only copy of the saved onboard profile sectors.");
            }
        }
        ui.separator();
        if let Some((previous, request)) = apply.filter(|_| self.onboard_shift_draft.is_some()) {
            self.onboard_confirmation = None;
            self.onboard.complete(&device.id, epoch, Ok(previous));
            self.send(request);
        }
        if let Some((previous, request)) = directory_change {
            self.onboard_confirmation = None;
            self.onboard.complete(&device.id, epoch, Ok(previous));
            self.send(request);
        }
        if let Some((previous, request)) = select {
            self.onboard.complete(&device.id, epoch, Ok(previous));
            self.send(request);
        }
        if read {
            self.send(Request::OnboardProfiles {
                device_id: device.id.clone(),
                connection_epoch: epoch,
            });
        }
    }

    pub(super) fn identity(&mut self, ui: &mut egui::Ui, d: &crate::devices::Device) {
        ui.heading("Device");
        ui.label(RichText::new("Identity and available support for this interface.").color(MUTED));
        ui.add_space(16.);
        ui.horizontal_top(|ui| {
            artwork::draw(
                ui,
                &d.kind,
                egui::vec2(ui.available_width().min(280.), 250.),
            );
            ui.vertical(|ui| {
                ui.label(title(&d.name, 18.));
                ui.label(mono(format!("USB {}", d.usb_id), 12.));
                if !d.model_id.is_empty() {
                    ui.add(egui::Label::new(mono(&d.model_id, 11.5)).wrap());
                }
                if d.kind == "RECEIVER"
                    && let Some(family) = self
                        .catalogue_models
                        .iter()
                        .find(|model| model.model_id == d.model_id)
                        .and_then(|model| model.receiver_family.as_deref())
                {
                    ui.label(format!("Receiver family: {family}"));
                }
                if let Some(pairing) = self
                    .catalogue_models
                    .iter()
                    .find(|model| model.model_id == d.model_id)
                    .and_then(|model| model.receiver_pairing.as_ref())
                {
                    ui.label(format!("Pairing family: {}", pairing.family));
                    ui.label(format!(
                        "Pairing action: {}",
                        pairing.activation.instruction()
                    ));
                    if let Some(receiver) = &pairing.receiver_usb_id {
                        ui.label(format!("Required receiver: {receiver}"));
                    }
                }
                if let Some(path) = &d.hid_path {
                    ui.add(egui::Label::new(mono(path.display().to_string(), 10.5)).wrap());
                }
                widgets::badge(
                    ui,
                    presentation::device_support(d, &self.readings, &self.editor.snapshot),
                );
            });
        });
        let wheel = crate::devices::wheel::supported(d);
        let saved_wheel = wheel
            && self.editor.draft.as_ref().is_some_and(|draft| {
                self.editor.snapshot.profiles.iter().any(|saved| {
                    saved.id == draft.id
                        && saved
                            .devices
                            .get(&d.id)
                            .is_some_and(|settings| settings.wheel_range.is_some())
                })
            });
        if saved_wheel || d.supports_centurion_read() || d.kind == "CAMERA" || d.hidpp.is_some() {
            let saved = self
                .editor
                .draft
                .as_ref()
                .filter(|p| {
                    p.devices.get(&d.id).is_some_and(|settings| {
                        !wheel
                            || settings.wheel_range.is_some()
                                && self
                                    .editor
                                    .snapshot
                                    .wheels
                                    .get(&d.id)
                                    .is_some_and(|settings| settings.range_control.is_some())
                    })
                })
                .map(|p| (p.id, p.revision));
            if ui.add_enabled(self.hardware_apply_ready(&d.id) && saved.is_some(), egui::Button::new("Apply saved settings"))
                .on_hover_text("Writes the supported saved hardware settings for this device. Physical write verification may still be pending.")
                .clicked()
                && let Some((profile_id, expected_revision)) = saved
            {
                self.apply_hardware(&d.id, profile_id, expected_revision);
            }
        }
        ui.add_space(18.);
        card().show(ui, |ui| {
            ui.set_width(ui.available_width());
            self.wheel_readback(ui, d);
            self.onboard_profiles(ui, d);
            self.firmware_versions(ui, d);
            self.firmware_updates(ui, d);
            self.modern_receiver_information(ui, d);
            self.pairing_inventory(ui, d);
            let pairing_protocol = self.pairing_protocol(d);
            for (name, f) in [
                ("Device identity", Feature::Identity),
                ("Firmware updates", Feature::Firmware),
                ("Pairing changes", Feature::Pairing),
            ] {
                if (f == Feature::Pairing && pairing_protocol.is_some())
                    || (f == Feature::Firmware && crate::devices::firmware::updates::supported(d))
                {
                    continue;
                }
                ui.horizontal_wrapped(|ui| {
                    ui.label(name);
                    self.feature_badge(ui, d, f);
                });
                if f != Feature::Pairing || !d.capabilities.is_empty() {
                    ui.separator();
                }
            }
            if !d.capabilities.is_empty() {
                ui.label(label("CATALOGUE CAPABILITIES"));
                ui.label(
                    RichText::new(
                        "Definitions describe the model; they do not prove working controls.",
                    )
                    .small()
                    .color(MUTED),
                );
                for cap in &d.capabilities {
                    ui.label(cap);
                }
            }
        });
    }
    pub(super) fn sensitivity(
        &mut self,
        ui: &mut egui::Ui,
        d: &crate::devices::Device,
        s: &mut DeviceSettings,
        changed: &mut bool,
    ) {
        let mouse = d.kind == "MOUSE";
        ui.heading(if mouse { "Sensitivity" } else { "Report rate" });
        ui.label(RichText::new("Saved in the selected profile.").color(MUTED));
        self.feature_badge(
            ui,
            d,
            if mouse {
                Feature::Dpi
            } else {
                Feature::ReportRate
            },
        );
        ui.add_space(12.);
        let live = self.readings.hidpp.get(&d.id);
        if mouse {
            let dpi_reading = live.and_then(|state| state.dpi.as_ref());
            let dpi_values = dpi_reading.map(|dpi| {
                let first = dpi.values.partition_point(|value| *value < 50);
                let end = dpi.values.partition_point(|value| *value <= 44000);
                dpi.values[first..end]
                    .iter()
                    .copied()
                    .filter(|value| dpi.supports_y_value(*value))
                    .collect::<Vec<_>>()
            });
            let dpi_values = dpi_values.as_deref();
            card().show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal_wrapped(|ui| {
                    ui.label(title("DPI stages", 14.));
                    ui.label(RichText::new("Up to five").small().color(MUTED));
                    if ui
                        .add_enabled(
                            s.dpi.len() < 5 && dpi_values.is_none_or(|values| !values.is_empty()),
                            egui::Button::new("+ Add stage"),
                        )
                        .clicked()
                    {
                        s.dpi.push(
                            dpi_values.map_or(3200, |values| widgets::nearest_dpi(values, 3200)),
                        );
                        *changed = true;
                    }
                    if ui
                        .add_enabled(s.dpi.len() > 1, egui::Button::new("Remove last"))
                        .clicked()
                    {
                        s.dpi.pop();
                        s.active_dpi = s.active_dpi.min(s.dpi.len() - 1);
                        *changed = true;
                    }
                });
                if let Some(dpi) = dpi_reading {
                    ui.label(mono(
                        format!(
                            "LAST READ · {} DPI · {}",
                            dpi.current,
                            self.readings.time_label(&d.id)
                        ),
                        11.5,
                    ));
                    if ui
                        .add_enabled(
                            dpi_values
                                .is_some_and(|values| values.binary_search(&dpi.current).is_ok()),
                            egui::Button::new("Use current DPI"),
                        )
                        .clicked()
                    {
                        s.dpi[s.active_dpi] = dpi.current;
                        *changed = true;
                    }
                } else {
                    ui.label(
                        RichText::new(
                            "Read live settings to discover the hardware’s advertised DPI values.",
                        )
                        .small()
                        .color(MUTED),
                    );
                }
                for (i, dpi) in s.dpi.iter_mut().enumerate() {
                    ui.push_id(i, |ui| {
                        ui.horizontal_wrapped(|ui| {
                            if ui
                                .radio(s.active_dpi == i, format!("Stage {}", i + 1))
                                .clicked()
                            {
                                s.active_dpi = i;
                                *changed = true;
                            }
                            ui.spacing_mut().slider_width =
                                (ui.available_width() - 100.).clamp(120., 360.);
                            match dpi_values {
                                Some([]) => {
                                    ui.label(format!("{dpi} DPI unavailable"));
                                }
                                Some(values) => *changed |= widgets::dpi_slider(ui, dpi, values),
                                None => {
                                    *changed |=
                                        widgets::value_slider(ui, dpi, 50..=44000, " DPI", true)
                                }
                            }
                            if s.active_dpi == i {
                                ui.colored_label(ACCENT, "Active");
                            }
                        });
                    });
                }
                ui.label(
                    RichText::new(
                        "Apply sets the active DPI. Supported onboard memory settings are edited on Device.",
                    )
                    .small()
                    .color(MUTED),
                );
            });
            ui.add_space(16.);
        }
        card().show(ui,|ui|{
ui.set_width(ui.available_width());
ui.label(title("Report rate",14.));
self.feature_badge(ui,d,Feature::ReportRate);
egui::ComboBox::from_id_salt("report_rate").selected_text(format!("{} Hz",s.report_rate)).show_ui(ui,|ui|{
for rate in [125,142,166,200,250,333,500,1000,2000,4000,8000]{
if live.and_then(|l|l.report_rate.as_ref()).is_some_and(|r|!r.values.contains(&rate)){
continue;
}
*changed|=ui.selectable_value(&mut s.report_rate,rate,format!("{rate} Hz")).changed();
}
}
);
if let Some(rate)=live.and_then(|l|l.report_rate.as_ref()){
ui.label(mono(format!("LAST READ · {} Hz · {}",rate.current,self.readings.time_label(&d.id)),11.5));
}
else{
ui.label(RichText::new("Read live settings to discover supported rates. Until then this is a saved preference.").small().color(MUTED));
}
}
);
    }
    fn white_light(
        &mut self,
        ui: &mut egui::Ui,
        device: &crate::devices::Device,
        settings: &mut DeviceSettings,
        changed: &mut bool,
    ) {
        let live = self
            .readings
            .hidpp
            .get(&device.id)
            .and_then(|state| state.illumination);
        ui.horizontal_wrapped(|ui| {
            ui.heading("Lighting");
            self.feature_badge(ui, device, Feature::Lighting);
        });
        let Some(live) = live else {
            ui.label(
                "Read the light to discover its power, brightness and color temperature controls.",
            );
            return;
        };
        card().show(ui, |ui| {
            ui.label(title("White light", 16.));
            ui.spacing_mut().slider_width = ui.available_width().min(360.);
            ui.label(mono(
                format!(
                    "LAST READ · {} · {} lm · {} K · {}",
                    if live.current.enabled { "On" } else { "Off" },
                    live.current.brightness_lm,
                    live.current.temperature_kelvin,
                    self.readings.time_label(&device.id)
                ),
                11.5,
            ));
            let mut available = live.current;
            available.brightness_lm = live.brightness.nearest(available.brightness_lm);
            available.temperature_kelvin = live.temperature.nearest(available.temperature_kelvin);
            let current_label = if available == live.current {
                "Use current values"
            } else {
                "Use available values"
            };
            let mut draft = settings.illumination.unwrap_or(live.current);
            if !live.brightness.contains(draft.brightness_lm)
                || !live.temperature.contains(draft.temperature_kelvin)
            {
                ui.colored_label(
                    CAUTION,
                    if settings.illumination.is_some() {
                        "Saved light settings are outside this device's current ranges."
                    } else {
                        "Reported light levels are outside this device's current ranges."
                    },
                );
                if ui.button(current_label).clicked() {
                    settings.illumination = Some(available);
                    *changed = true;
                }
                return;
            }
            let before = draft;
            widgets::toggle(ui, &mut draft.enabled, "Power");
            ui.label(label("BRIGHTNESS"));
            light_slider(ui, &mut draft.brightness_lm, live.brightness, " lm");
            ui.label(label("COLOR TEMPERATURE"));
            light_slider(ui, &mut draft.temperature_kelvin, live.temperature, " K");
            if ui.button(current_label).clicked() {
                draft = available;
                *changed = true;
                settings.illumination = Some(draft);
            } else if draft != before {
                settings.illumination = Some(draft);
                *changed = true;
            }
        });
    }

    fn headset_lighting(
        &mut self,
        ui: &mut egui::Ui,
        d: &crate::devices::Device,
        settings: &mut DeviceSettings,
        changed: &mut bool,
    ) {
        ui.horizontal_wrapped(|ui| {
            ui.heading("Lighting");
            ui.add_space(8.);
            if widgets::action(ui, self.can_refresh_device(), "Refresh headset").clicked() {
                self.read_device(d);
            }
            self.feature_badge(ui, d, Feature::Lighting);
        });
        let Some(live) = self
            .readings
            .headsets
            .get(&d.id)
            .and_then(|state| state.lighting.as_ref())
        else {
            ui.label(if self.readings.headsets.contains_key(&d.id) {
                "The headset did not report a supported lighting cluster."
            } else {
                "Read the headset to discover lighting support."
            });
            if !settings.lighting_zones.is_empty() && ui.button("Remove saved lighting").clicked() {
                settings.lighting_zones.clear();
                *changed = true;
            }
            return;
        };
        ui.label(mono(
            format!("All lighting · {}", self.readings.time_label(&d.id)),
            11.5,
        ));
        let current = live.current_lighting();
        if let Some(color) = live.fixed_color() {
            ui.horizontal(|ui| {
                ui.label(if color == [0; 3] {
                    "Device lighting is off"
                } else {
                    "Device fixed color"
                });
                ui.label(mono(
                    format!("#{:02X}{:02X}{:02X}", color[0], color[1], color[2]),
                    11.5,
                ));
            });
        } else if let Some(current) = &current {
            if current.effect == LightingEffect::Signature {
                ui.label(format!(
                    "Device Signature · {}% brightness",
                    current.brightness
                ));
            } else if current.effect == LightingEffect::Custom {
                if let Some(name) = live.custom_name.as_deref().filter(|name| !name.is_empty()) {
                    ui.label(format!("Device stored custom effect · {name}"));
                } else {
                    ui.label("Device stored custom effect");
                }
            } else {
                ui.label(format!(
                    "Device {:?} · {} ms · {}% brightness",
                    current.effect, current.period_ms, current.brightness
                ));
            }
        } else {
            ui.label(format!(
                "Device effect {}",
                u16::from_be_bytes([live.current[1], live.current[2]])
            ));
        }
        if settings
            .lighting_zones
            .iter()
            .any(|(index, saved)| *index != 0 || saved.location != live.location)
        {
            ui.colored_label(
                CAUTION,
                "Saved lighting does not match the detected cluster.",
            );
            if ui.button("Remove unavailable overrides").clicked() {
                settings
                    .lighting_zones
                    .retain(|index, saved| *index == 0 && saved.location == live.location);
                *changed = true;
            }
            return;
        }
        let options = live.available_effects();
        if options.is_empty() {
            ui.label("No adjustable lighting effects were reported.");
            if !settings.lighting_zones.is_empty() && ui.button("Remove saved lighting").clicked() {
                settings.lighting_zones.clear();
                *changed = true;
            }
            return;
        }
        let directions = live.wave_directions();
        let current_supported = current.as_ref().filter(|lighting| {
            live.supports_effect(lighting.effect)
                && lighting
                    .wave_direction
                    .is_none_or(|direction| directions.contains(&direction))
        });
        let mut draft = settings
            .lighting_zones
            .get(&0)
            .map(|zone| zone.lighting.clone())
            .or_else(|| current_supported.cloned())
            .unwrap_or_else(|| Lighting {
                effect: options[0],
                ..Lighting::default()
            });
        if draft.effect == LightingEffect::Wave {
            draft.wave_direction = live.wave_direction_or_default(draft.wave_direction);
        }
        let mut included = settings.lighting_zones.contains_key(&0);
        let mut edited = widgets::toggle(ui, &mut included, "Include when applying").changed();
        if !included && edited {
            settings.lighting_zones.remove(&0);
            *changed = true;
        }
        let width = ui.available_width();
        ui.add_space(16.);
        ui.horizontal_top(|ui| {
            ui.vertical(|ui| {
                ui.label(label("DRAFT PREVIEW"));
                artwork::draw_lighting(
                    ui,
                    &d.kind,
                    egui::vec2((width - 264.).max(230.), 250.),
                    &draft,
                    live.supports_effect(draft.effect),
                );
                if draft.effect == LightingEffect::Custom {
                    ui.label(
                        RichText::new("The stored device pattern cannot be previewed.")
                            .color(MUTED),
                    );
                }
            });
            card().show(ui, |ui| {
                ui.vertical(|ui| {
                    ui.set_width(200.);
                    ui.spacing_mut().slider_width = 120.;
                    ui.add_enabled_ui(included, |ui| {
                        ui.label(label("EFFECT"));
                        let before = draft.effect;
                        egui::ComboBox::from_id_salt("headset_lighting_effect")
                            .selected_text(format!("{:?}", draft.effect))
                            .show_ui(ui, |ui| {
                                for &effect in &options {
                                    ui.selectable_value(
                                        &mut draft.effect,
                                        effect,
                                        format!("{effect:?}"),
                                    );
                                }
                            });
                        edited |= before != draft.effect;
                        if !live.supports_effect(draft.effect) {
                            ui.colored_label(CAUTION, "Saved effect unavailable on this device");
                        } else if draft.effect == LightingEffect::Custom {
                            ui.label(label("STORED CUSTOM EFFECT"));
                            ui.label(
                                live.custom_name
                                    .as_deref()
                                    .filter(|name| !name.is_empty())
                                    .unwrap_or(if live.custom_name.is_some() {
                                        "Unnamed"
                                    } else {
                                        "Name unavailable"
                                    }),
                            );
                            ui.label(
                                RichText::new(
                                    "Apply selects the pattern already stored on the headset.",
                                )
                                .color(MUTED),
                            );
                        } else if draft.effect != LightingEffect::Off {
                            if matches!(
                                draft.effect,
                                LightingEffect::Static | LightingEffect::Breathing
                            ) {
                                ui.label(label("COLOUR"));
                                edited |= ui.color_edit_button_srgb(&mut draft.color).changed();
                            }
                            if draft.effect == LightingEffect::Signature {
                                ui.label(label("COLOUR 1"));
                                edited |= ui.color_edit_button_srgb(&mut draft.color).changed();
                                ui.label(label("COLOUR 2"));
                                edited |= ui
                                    .color_edit_button_srgb(draft.secondary_color.get_or_insert(
                                        crate::devices::centurion::G522_SIGNATURE_SECONDARY,
                                    ))
                                    .changed();
                            }
                            ui.label(label("BRIGHTNESS"));
                            edited |= widgets::value_slider(
                                ui,
                                &mut draft.brightness,
                                0..=100,
                                " %",
                                false,
                            );
                            if matches!(
                                draft.effect,
                                LightingEffect::Breathing
                                    | LightingEffect::Cycle
                                    | LightingEffect::Wave
                            ) {
                                ui.label(label("PERIOD"));
                                edited |= widgets::value_slider(
                                    ui,
                                    &mut draft.period_ms,
                                    100..=60000,
                                    " ms",
                                    false,
                                );
                            }
                            if matches!(draft.effect, LightingEffect::Cycle | LightingEffect::Wave)
                            {
                                ui.label(label("SATURATION"));
                                edited |= widgets::value_slider(
                                    ui,
                                    draft.saturation.get_or_insert(100),
                                    0..=100,
                                    " %",
                                    false,
                                );
                            }
                            if draft.effect == LightingEffect::Wave {
                                ui.label(label("DIRECTION"));
                                let selected = draft.wave_direction.get_or_insert(directions[0]);
                                let before = *selected;
                                egui::ComboBox::from_id_salt("headset_wave_direction")
                                    .selected_text(selected.label())
                                    .show_ui(ui, |ui| {
                                        for &direction in &directions {
                                            ui.selectable_value(
                                                selected,
                                                direction,
                                                direction.label(),
                                            );
                                        }
                                    });
                                edited |= before != *selected;
                                if !directions.contains(selected) {
                                    ui.colored_label(
                                        CAUTION,
                                        "Saved direction unavailable on this device",
                                    );
                                }
                            }
                        }
                        if let Some(current) = current_supported
                            && ui
                                .button(if live.fixed_color().is_some() {
                                    "Use current color"
                                } else {
                                    "Use current settings"
                                })
                                .clicked()
                        {
                            draft = current.clone();
                            edited = true;
                        }
                    });
                });
            });
        });
        if included && edited {
            settings.lighting_zones.insert(
                0,
                ZoneLighting {
                    location: live.location,
                    lighting: draft,
                },
            );
            *changed = true;
        }
    }

    fn headset_signature_lighting(
        &mut self,
        ui: &mut egui::Ui,
        device: &crate::devices::Device,
        settings: &mut DeviceSettings,
        changed: &mut bool,
    ) {
        let Some(reading) = self.readings.headsets.get(&device.id) else {
            return;
        };
        if reading.signature_lighting.is_empty() && settings.signature_lighting.is_empty() {
            return;
        }
        ui.add_space(16.);
        ui.heading("Startup, shutdown and passive effects");
        for (kind, live) in &reading.signature_lighting {
            ui.push_id(kind.label(), |ui| {
                card().show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    let mut included = settings.signature_lighting.contains_key(kind);
                    let mut draft = settings
                        .signature_lighting
                        .get(kind)
                        .copied()
                        .unwrap_or(live.settings);
                    ui.horizontal_wrapped(|ui| {
                        ui.label(title(kind.label(), 17.));
                        ui.add_space(12.);
                        if widgets::toggle(ui, &mut included, "Include when applying").changed() {
                            if included {
                                settings.signature_lighting.insert(*kind, draft);
                            } else {
                                settings.signature_lighting.remove(kind);
                            }
                            *changed = true;
                        }
                    });
                    ui.label(
                        RichText::new(format!(
                            "Device: {} · {}% brightness",
                            if live.settings.enabled { "On" } else { "Off" },
                            live.settings.brightness
                        ))
                        .color(MUTED),
                    );
                    let mut edited = false;
                    ui.add_enabled_ui(included, |ui| {
                        ui.horizontal_wrapped(|ui| {
                            edited |= widgets::toggle(ui, &mut draft.enabled, "Enabled").changed();
                            ui.add_space(8.);
                            ui.add_enabled_ui(live.parameters_adjustable(), |ui| {
                                ui.horizontal_wrapped(|ui| {
                                    ui.label("Colour 1");
                                    edited |= ui.color_edit_button_srgb(&mut draft.color).changed();
                                    ui.label("Colour 2");
                                    edited |= ui
                                        .color_edit_button_srgb(&mut draft.secondary_color)
                                        .changed();
                                    ui.label("Brightness");
                                    edited |= widgets::value_slider(
                                        ui,
                                        &mut draft.brightness,
                                        0..=100,
                                        " %",
                                        false,
                                    );
                                });
                            });
                            if ui.button("Use device values").clicked() {
                                draft = live.settings;
                                edited = true;
                            }
                        });
                        if !live.parameters_adjustable() {
                            ui.label(
                                RichText::new(
                                    "Custom colors and brightness are unavailable for this effect.",
                                )
                                .color(MUTED),
                            );
                        }
                    });
                    if included && edited {
                        settings.signature_lighting.insert(*kind, draft);
                        *changed = true;
                    }
                });
                ui.add_space(10.);
            });
        }
        if settings
            .signature_lighting
            .keys()
            .any(|kind| !reading.signature_lighting.contains_key(kind))
        {
            ui.colored_label(CAUTION, "Some saved lifecycle effects are unavailable.");
            if ui.button("Remove unavailable lifecycle effects").clicked() {
                settings
                    .signature_lighting
                    .retain(|kind, _| reading.signature_lighting.contains_key(kind));
                *changed = true;
            }
        }
    }

    pub(super) fn lighting(
        &mut self,
        ui: &mut egui::Ui,
        d: &crate::devices::Device,
        s: &mut DeviceSettings,
        changed: &mut bool,
    ) {
        if d.is_g522() {
            self.headset_lighting(ui, d, s, changed);
            self.headset_signature_lighting(ui, d, s, changed);
            return;
        }
        if d.kind == "ILLUMINATION_LIGHT" {
            self.white_light(ui, d, s, changed);
            if s.lighting_zones.is_empty()
                && !self.readings.hidpp.get(&d.id).is_some_and(|state| {
                    state
                        .lighting
                        .as_ref()
                        .is_some_and(|rgb| !rgb.zones.is_empty())
                })
            {
                return;
            }
            ui.add_space(16.);
        }
        let reading = self.readings.hidpp.get(&d.id);
        let zones = reading.and_then(|state| state.lighting.as_ref());
        ui.horizontal_wrapped(|ui| {
            ui.heading(if d.kind == "ILLUMINATION_LIGHT" {
                "RGB lighting"
            } else {
                "Lighting"
            });
            self.feature_badge(ui, d, Feature::Lighting);
            if let Some(lighting) = zones {
                ui.label(mono(
                    format!(
                        "{} zones read · {}",
                        lighting.zones.len(),
                        self.readings.time_label(&d.id)
                    ),
                    11.5,
                ));
            }
        });
        if reading.is_none() {
            ui.label("Read live settings to discover zone lighting support.");
        } else if zones.is_none() {
            ui.label("The device returned no lighting zones.");
        }
        let zone_key = egui::Id::unique(("selected_lighting_zone", &d.id));
        let mut selected = ui.data(|data| data.get_temp::<Option<u8>>(zone_key).flatten());
        if let Some(info) = zones {
            if selected.is_some_and(|index| !info.zones.iter().any(|zone| zone.index == index)) {
                selected = None;
            }
            let matches_current = |index: &u8, saved: &crate::model::ZoneLighting| {
                info.zones
                    .iter()
                    .any(|zone| zone.index == *index && zone.location == saved.location)
            };
            if s.lighting_zones
                .iter()
                .any(|(index, saved)| !matches_current(index, saved))
            {
                ui.colored_label(
                    CAUTION,
                    "Saved zone settings do not match the detected lighting layout.",
                );
                if ui.button("Remove unavailable overrides").clicked() {
                    s.lighting_zones
                        .retain(|index, saved| matches_current(index, saved));
                    *changed = true;
                }
            }
            if !info.zones.is_empty() {
                ui.horizontal_wrapped(|ui| {
                    ui.label("Lighting zone");
                    egui::ComboBox::from_id_salt(("lighting_zone", &d.id))
                        .width(210.)
                        .selected_text(
                            selected
                                .and_then(|index| {
                                    info.zones.iter().find(|zone| zone.index == index)
                                })
                                .map(zone_label)
                                .unwrap_or_else(|| "Shared settings".into()),
                        )
                        .show_ui(ui, |ui| {
                            ui.selectable_value(&mut selected, None, "Shared settings");
                            for zone in &info.zones {
                                ui.selectable_value(
                                    &mut selected,
                                    Some(zone.index),
                                    zone_label(zone),
                                );
                            }
                        });
                    if let Some(zone) = selected
                        .and_then(|index| info.zones.iter().find(|zone| zone.index == index))
                    {
                        let override_matches = s
                            .lighting_zones
                            .get(&zone.index)
                            .is_some_and(|saved| saved.location == zone.location);
                        if override_matches {
                            if ui.button("Use shared settings").clicked() {
                                s.lighting_zones.remove(&zone.index);
                                *changed = true;
                            }
                        } else if !s.lighting_zones.contains_key(&zone.index) {
                            if ui.button("Customize zone").clicked() {
                                s.lighting_zones.insert(
                                    zone.index,
                                    crate::model::ZoneLighting {
                                        location: zone.location,
                                        lighting: s.lighting.clone(),
                                    },
                                );
                                *changed = true;
                            }
                            ui.label("This zone uses shared settings.");
                        }
                    } else {
                        let count = info
                            .zones
                            .iter()
                            .filter(|zone| !s.lighting_zones.contains_key(&zone.index))
                            .count();
                        if count == 0 {
                            ui.label("Every zone has its own settings.");
                        } else {
                            ui.label(format!(
                                "Shared settings apply to {count} of {} zones.",
                                info.zones.len()
                            ));
                        }
                    }
                });
            }
        } else {
            selected = None;
            if !s.lighting_zones.is_empty() {
                if reading.is_some() {
                    ui.colored_label(
                        CAUTION,
                        "Saved zone settings have no corresponding reported lighting zones.",
                    );
                    if ui.button("Remove unavailable overrides").clicked() {
                        s.lighting_zones.clear();
                        *changed = true;
                    }
                } else {
                    ui.label("Saved zone overrides will be checked when the device is read.");
                }
            }
        }
        ui.data_mut(|data| data.insert_temp(zone_key, selected));
        let selected_zone = zones.and_then(|info| {
            selected.and_then(|index| info.zones.iter().find(|zone| zone.index == index))
        });
        let targets = zones.map(|info| {
            info.zones
                .iter()
                .filter(|zone| {
                    if let Some(selected) = selected_zone {
                        selected.index == zone.index
                    } else {
                        !s.lighting_zones.contains_key(&zone.index)
                    }
                })
                .collect::<Vec<_>>()
        });
        let supported = |effect: LightingEffect| {
            !effect.hidpp_ids().is_empty()
                && (reading.is_none()
                    || targets.as_ref().is_some_and(|targets| {
                        zones.is_some_and(|info| !info.zones.is_empty())
                            && targets.iter().all(|zone| zone.supports_effect(effect))
                    }))
        };
        let cycle_saturation = reading.is_none()
            || targets.as_ref().is_some_and(|targets| {
                !targets.is_empty() && targets.iter().all(|zone| zone.supports_cycle_saturation())
            });
        let options: Vec<_> = [
            LightingEffect::Off,
            LightingEffect::Static,
            LightingEffect::Breathing,
            LightingEffect::Cycle,
            LightingEffect::Wave,
        ]
        .into_iter()
        .filter(|&effect| supported(effect))
        .collect();
        if zones.is_some() && options.is_empty() {
            ui.label("No supported effects are shared by the selected zones.");
        }
        let override_settings = selected_zone.and_then(|zone| {
            s.lighting_zones
                .get_mut(&zone.index)
                .filter(|saved| saved.location == zone.location)
        });
        let editable = selected_zone.is_none() || override_settings.is_some();
        let lighting = override_settings.map_or(&mut s.lighting, |saved| &mut saved.lighting);

        ui.add_space(16.);
        let width = ui.available_width();
        let preview_height = if width < 720. { 250. } else { 320. };
        ui.horizontal_top(|ui| {
            ui.vertical(|ui| {
                ui.label(label(if selected_zone.is_some() {
                    "SELECTED EFFECT PREVIEW"
                } else {
                    "DRAFT PREVIEW"
                }));
                artwork::draw_lighting(
                    ui,
                    &d.kind,
                    egui::vec2((width - 264.).max(230.), preview_height),
                    lighting,
                    supported(lighting.effect),
                );
            });
            card().show(ui, |ui| {
                ui.vertical(|ui| {
                    ui.set_width(200.);
                    ui.spacing_mut().slider_width = 120.;
                    ui.label(label("EFFECT"));
                    let before = lighting.effect;
                    ui.add_enabled_ui(editable && !options.is_empty(), |ui| {
                        egui::ComboBox::from_id_salt("lighting_effect")
                            .selected_text(format!("{:?}", lighting.effect))
                            .show_ui(ui, |ui| {
                                for &effect in &options {
                                    ui.selectable_value(
                                        &mut lighting.effect,
                                        effect,
                                        format!("{effect:?}"),
                                    );
                                }
                            });
                    });
                    *changed |= before != lighting.effect;
                    let effect = lighting.effect;
                    if !supported(effect) {
                        ui.colored_label(CAUTION, "Saved effect unavailable on this device");
                    } else if effect != LightingEffect::Off {
                        ui.add_enabled_ui(editable, |ui| {
                            if matches!(effect, LightingEffect::Static | LightingEffect::Breathing)
                            {
                                ui.label(label("COLOUR"));
                                *changed |=
                                    ui.color_edit_button_srgb(&mut lighting.color).changed();
                            }
                            ui.label(label("BRIGHTNESS"));
                            *changed |= widgets::value_slider(
                                ui,
                                &mut lighting.brightness,
                                0..=100,
                                " %",
                                false,
                            );
                            if lighting.brightness == 0 && !supported(LightingEffect::Off) {
                                ui.colored_label(
                                    CAUTION,
                                    "Zero brightness requires Off support in every zone",
                                );
                            }
                            if matches!(
                                effect,
                                LightingEffect::Breathing
                                    | LightingEffect::Cycle
                                    | LightingEffect::Wave
                            ) {
                                ui.label(label("PERIOD"));
                                *changed |= widgets::value_slider(
                                    ui,
                                    &mut lighting.period_ms,
                                    100..=60000,
                                    " ms",
                                    false,
                                );
                            }
                            let mut saturation = lighting.saturation.unwrap_or(100);
                            if effect == LightingEffect::Wave
                                || (effect == LightingEffect::Cycle
                                    && (cycle_saturation || saturation < 100))
                            {
                                ui.label(label("SATURATION"));
                                if widgets::value_slider(ui, &mut saturation, 0..=100, " %", false)
                                {
                                    lighting.saturation = (saturation != 100).then_some(saturation);
                                    *changed = true;
                                }
                                if effect == LightingEffect::Cycle
                                    && !cycle_saturation
                                    && saturation < 100
                                {
                                    ui.colored_label(
                                        CAUTION,
                                        "Selected zones require 100% saturation",
                                    );
                                }
                            }
                            if effect == LightingEffect::Wave {
                                ui.label(label("DIRECTION"));
                                let before = lighting.wave_direction;
                                egui::ComboBox::from_id_salt("lighting_wave_direction")
                                    .selected_text(
                                        before.map_or("Device cycle", LightingWaveDirection::label),
                                    )
                                    .show_ui(ui, |ui| {
                                        ui.selectable_value(
                                            &mut lighting.wave_direction,
                                            None,
                                            "Device cycle",
                                        );
                                        for direction in [
                                            LightingWaveDirection::Horizontal,
                                            LightingWaveDirection::Vertical,
                                            LightingWaveDirection::ReverseHorizontal,
                                            LightingWaveDirection::ReverseVertical,
                                        ] {
                                            ui.selectable_value(
                                                &mut lighting.wave_direction,
                                                Some(direction),
                                                direction.label(),
                                            );
                                        }
                                    });
                                *changed |= before != lighting.wave_direction;
                            }
                        });
                    }
                });
            });
        });
    }
}

fn zone_label(zone: &crate::devices::hidpp_controls::LightingZone) -> String {
    let location = match zone.location {
        0 => "Unknown location".into(),
        1 => "Primary".into(),
        2 => "Logo".into(),
        3 => "Left side".into(),
        4 => "Right side".into(),
        5 => "Combined".into(),
        6..=11 => format!("Primary {}", zone.location - 5),
        code => format!("Location {code:#06x}"),
    };
    format!("Zone {} · {location}", u16::from(zone.index) + 1)
}

fn light_slider(
    ui: &mut egui::Ui,
    value: &mut u16,
    range: crate::devices::illumination::LightRange,
    suffix: &str,
) {
    if range.minimum == range.maximum || range.step == 0 {
        ui.label(format!("{}{suffix}", range.minimum));
        return;
    }
    let last = range.minimum + (range.maximum - range.minimum) / range.step * range.step;
    ui.add(
        egui::Slider::new(value, range.minimum..=last)
            .step_by(f64::from(range.step))
            .suffix(suffix),
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn onboard_stage_toggle_retains_edited_axes_and_lift_off() {
        let original = DpiStage {
            x: 1750,
            y: 2400,
            lift_off: 3,
        };
        let mut stage = Some(original);
        let mut remembered = None;
        set_onboard_stage_enabled(&mut stage, &mut remembered, false);
        assert_eq!(stage, None);
        assert_eq!(remembered, Some(original));
        set_onboard_stage_enabled(&mut stage, &mut remembered, true);
        assert_eq!(stage, Some(original));
        assert_eq!(remembered, None);
        stage = None;
        set_onboard_stage_enabled(&mut stage, &mut remembered, true);
        assert_eq!(
            stage,
            Some(DpiStage {
                x: 800,
                y: 800,
                lift_off: 2
            })
        );
    }

    #[test]
    fn onboard_dpi_input_stays_on_the_supported_grid() {
        for (input, expected) in [
            (0., 100),
            (149., 150),
            (1249., 1250),
            (31990., 32000),
            (33000., 32000),
        ] {
            assert_eq!(snap_onboard_dpi(input), expected);
        }
        for input in ["100", "1250", "32000"] {
            assert_eq!(parse_onboard_dpi(input), input.parse::<f64>().ok());
        }
        for input in ["99", "1251", "32001", "1.5", "bad"] {
            assert_eq!(parse_onboard_dpi(input), None);
        }
    }

    #[test]
    fn onboard_scalar_controls_expose_actual_dpi_and_named_selectors() {
        let ctx = egui::Context::default();
        ctx.enable_accesskit();
        let limits = ScalarLimits {
            dpi: vec![100, 150, 800, 1200, 1700, 2400],
            rates: vec![1000, 500, 250, 125],
        };
        let mut value = ScalarSensitivity {
            rate_hz: 1000,
            default_stage: 0,
            shift_stage: 1,
            stages: [Some(800), Some(1700), None, None, None],
        };
        let mut remembered = [None; 5];
        let mut output = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(940., 640.),
                )),
                ..Default::default()
            },
            |ui| edit_scalar_sensitivity(ui, &mut value, &limits, &mut remembered),
        );
        output.textures_delta.clear();
        let nodes = output.platform_output.accesskit_update.unwrap().nodes;
        for (label, dpi) in [("Stage 1 DPI", 800), ("Stage 2 DPI", 1700)] {
            let node = &nodes
                .iter()
                .find(|(_, node)| node.label() == Some(label))
                .unwrap()
                .1;
            assert_eq!(node.numeric_value(), Some(f64::from(dpi)));
            assert_eq!(node.numeric_value_step(), Some(50.));
        }
        for label in ["Wired", "Default stage", "Shift stage"] {
            let (id, _) = nodes
                .iter()
                .find(|(_, node)| node.role() == egui::Role::Label && node.value() == Some(label))
                .unwrap();
            assert!(
                nodes
                    .iter()
                    .any(|(_, node)| node.role() == egui::Role::ComboBox
                        && node.labelled_by().contains(id)),
                "{label}"
            );
        }
    }

    #[test]
    fn onboard_sensitivity_controls_expose_names_and_actual_dpi_values() {
        let ctx = egui::Context::default();
        ctx.enable_accesskit();
        let sensitivity = crate::devices::onboard::Sensitivity {
            wireless_hz: 1000,
            wired_hz: 1000,
            default_stage: 0,
            shift_stage: 0,
            stages: [
                Some(DpiStage {
                    x: 800,
                    y: 1200,
                    lift_off: 1,
                }),
                Some(DpiStage {
                    x: 1600,
                    y: 2400,
                    lift_off: 3,
                }),
                None,
                None,
                None,
            ],
            bunny_hopping: Some(BunnyHopping::TimeoutMs(200)),
        };
        let mut draft = GShiftDraft {
            device_id: "fixture".into(),
            epoch: 1,
            slot: 1,
            layer: ButtonLayer::Alternate,
            normal_actions: Vec::new(),
            edits: GShiftEdits::new(),
            sensitivity: Some(sensitivity.clone().into()),
            original_sensitivity: Some(sensitivity.into()),
            scalar_limits: None,
            remembered_scalar_stages: [None; 5],
            remembered_stages: [None; 5],
            name: None,
            original_name: None,
            show_sensitivity: true,
        };
        let mut output = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(940., 640.),
                )),
                ..Default::default()
            },
            |ui| draft.edit_sensitivity(ui),
        );
        output.textures_delta.clear();
        let nodes = output.platform_output.accesskit_update.unwrap().nodes;
        for (label, dpi) in [
            ("Stage 1 X DPI", 800),
            ("Stage 1 Y DPI", 1200),
            ("Stage 2 X DPI", 1600),
            ("Stage 2 Y DPI", 2400),
        ] {
            let node = &nodes
                .iter()
                .find(|(_, node)| node.label() == Some(label))
                .unwrap()
                .1;
            assert_eq!(node.numeric_value(), Some(f64::from(dpi)));
            assert_eq!(node.numeric_value_step(), Some(50.));
        }
        for label in ["Stage 1 lift-off distance", "Stage 2 lift-off distance"] {
            assert!(nodes.iter().any(
                |(_, node)| node.role() == egui::Role::ComboBox && node.label() == Some(label)
            ));
        }
        let timeout = &nodes
            .iter()
            .find(|(_, node)| node.label() == Some("Bunny hopping timeout"))
            .unwrap()
            .1;
        assert_eq!(timeout.role(), egui::Role::Slider);
        assert_eq!(timeout.numeric_value(), Some(200.));
        for label in ["Wireless", "Wired", "Default stage", "Shift stage"] {
            let (id, _) = nodes
                .iter()
                .find(|(_, node)| node.role() == egui::Role::Label && node.value() == Some(label))
                .unwrap();
            assert!(
                nodes
                    .iter()
                    .any(|(_, node)| node.role() == egui::Role::ComboBox
                        && node.labelled_by().contains(id)),
                "{label}"
            );
        }
    }

    #[test]
    fn stale_accessory_apply_reports_uncertain_write() {
        use crate::devices::wheel::{AccessoryChange, AccessoryState};
        let directory = tempfile::tempdir().unwrap();
        let (commands, _requests) = std::sync::mpsc::channel();
        let (events, incoming) = std::sync::mpsc::channel();
        let mut app = App::new(directory.path().into(), commands, incoming);
        app.topology_pending = true;
        let connection = [1, 2, 3, 4, 5, 6];
        events.send(worker::Event::Reply {
            request: Some(Request::WheelAccessory { device_id: "fixture-wheel".into(), connection_epoch: 1, connection,
                change: Some(Box::new(AccessoryChange { expected: AccessoryState { connection, connected: None, mode: None, desktop: true, control: None }, value: 55 })) }),
            result: Err("Device topology changed before or during this adjustment; refresh controls before continuing.".into()),
        }).unwrap();
        app.receive();
        assert!(app.notice.as_ref().is_some_and(
            |(message, error)| *error && message.contains("accessory setting may have changed")
        ));
        assert!(
            app.wheel_accessory
                .reading
                .result("fixture-wheel", 1)
                .is_none()
        );
    }

    #[test]
    fn pedal_curve_busy_backoff_is_bounded_and_clearable() {
        use crate::devices::wheel::PedalAxis;
        use std::time::Duration;
        let mut curves = WheelPedalCurves::default();
        for expected in [250, 500, 1000, 2000, 2000] {
            curves.defer(PedalAxis::Throttle);
            assert_eq!(
                curves.retries[&PedalAxis::Throttle].1,
                Duration::from_millis(expected)
            );
        }
        curves.finish_read(PedalAxis::Throttle);
        assert!(curves.retries.is_empty());
    }

    #[test]
    fn visible_wheel_inputs_do_not_queue_behind_automatic_adjustment_reads() {
        use crate::devices::wheel::{CombinedPedals, PedalMode};
        use std::time::{Duration, Instant};
        let directory = tempfile::tempdir().unwrap();
        let (commands, requests) = std::sync::mpsc::channel();
        let (_events, incoming) = std::sync::mpsc::channel();
        let mut app = App::new(directory.path().into(), commands, incoming);
        let device = crate::devices::Device {
            id: "fixture-wheel".into(),
            model_id: "rs50_base_drive".into(),
            name: "Fixture wheel".into(),
            kind: "STEERING_WHEEL".into(),
            usb_id: "046d:c276".into(),
            hid_path: None,
            capabilities: Vec::new(),
            status: String::new(),
            battery: None,
            hidpp: None,
        };
        let connection = [1, 2, 3, 4, 5, 6];
        app.editor.snapshot.devices.push(device.clone());
        app.editor.snapshot.wheels.insert(device.id.clone(), serde_json::from_value(serde_json::json!({"range_degrees": 540,"pedal_mode": null,"combined_pedal_access": connection})).unwrap());
        let now = Instant::now();
        app.readings.observe(
            &Response::Snapshot(Box::new(app.editor.snapshot.clone())),
            std::time::SystemTime::now(),
        );
        let epoch = app.readings.connection_epoch(&device.id).unwrap();
        app.connected = true;
        app.wheel_combined_pedals.complete(
            &device.id,
            epoch,
            Ok(CombinedPedals {
                connection,
                mode: PedalMode::Separate,
                writable: true,
            }),
        );
        app.wheel_combined_pedals_read_at = Some((now - Duration::from_secs(3), connection));
        let ctx = egui::Context::default();
        let draw = |app: &mut App| {
            let mut output = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(1280., 800.),
                    )),
                    ..Default::default()
                },
                |ui| app.wheel_input_panel(ui, &device),
            );
            output.textures_delta.clear();
        };
        for (pedal, accessory) in [(true, false), (false, true)] {
            app.wheel_pedal_curve_read_pending = pedal;
            app.wheel_accessory_read_pending = accessory;
            draw(&mut app);
            assert!(requests.try_recv().is_err());
            assert_eq!(app.pending, 0);
        }
        app.wheel_accessory_read_pending = false;
        draw(&mut app);
        assert!(
            matches!(requests.try_recv(), Ok(Request::WheelCombinedPedals { device_id, connection_epoch, connection: proof, change: None }) if device_id == device.id && connection_epoch == epoch && proof == connection)
        );
    }

    #[test]
    fn topology_invalidated_pedal_read_retries_without_caching_a_driver_error() {
        use crate::devices::wheel::PedalAxis;
        let directory = tempfile::tempdir().unwrap();
        let (commands, _requests) = std::sync::mpsc::channel();
        let (events, incoming) = std::sync::mpsc::channel();
        let mut app = App::new(directory.path().into(), commands, incoming);
        let id = "fixture-wheel".to_owned();
        let connection = [1, 2, 3, 4, 5, 6];
        let mut snapshot = crate::protocol::Snapshot::default();
        snapshot.devices.push(crate::devices::Device {
            id: id.clone(),
            model_id: "rs50_base_drive".into(),
            name: "Fixture wheel".into(),
            kind: "STEERING_WHEEL".into(),
            usb_id: "046d:c276".into(),
            hid_path: None,
            capabilities: Vec::new(),
            status: String::new(),
            battery: None,
            hidpp: None,
        });
        snapshot.wheels.insert(id.clone(), serde_json::from_value(serde_json::json!({"range_degrees": 540,"pedal_mode": null,"pedal_curve_access": [connection, null, null]})).unwrap());
        events
            .send(worker::Event::Reply {
                request: None,
                result: Ok(Response::Snapshot(Box::new(snapshot))),
            })
            .unwrap();
        app.receive();
        let epoch = app.readings.connection_epoch(&id).unwrap();
        let request = || Request::WheelPedalCurve {
            device_id: id.clone(),
            connection_epoch: epoch,
            axis: PedalAxis::Throttle,
            connection,
            change: None,
        };
        let mut invalidated = worker::Failure::from("Device topology changed during this read");
        invalidated.topology_invalidated = true;
        app.wheel_pedal_curve_read_pending = true;
        events
            .send(worker::Event::Reply {
                request: Some(request()),
                result: Err(invalidated),
            })
            .unwrap();
        app.receive();
        assert!(!app.wheel_pedal_curve_read_pending);
        assert!(
            !app.wheel_pedal_curves
                .readings
                .contains_key(&PedalAxis::Throttle)
        );
        events
            .send(worker::Event::Reply {
                request: Some(request()),
                result: Err("Driver read failed".into()),
            })
            .unwrap();
        app.receive();
        assert!(
            matches!(app.wheel_pedal_curves.readings[&PedalAxis::Throttle].result(&id, epoch), Some(Err(message)) if message == "Driver read failed")
        );
    }

    #[test]
    fn firmware_snapshot_retires_access_proof_without_replacing_device() {
        use crate::devices::firmware::{Component, Entity, Versions};
        let directory = tempfile::tempdir().unwrap();
        let (commands, _requests) = std::sync::mpsc::channel();
        let (events, incoming) = std::sync::mpsc::channel();
        let mut app = App::new(directory.path().into(), commands, incoming);
        let id = "fixture-wheel".to_owned();
        let connection = [1, 2, 3, 4, 5, 6];
        let mut snapshot = crate::protocol::Snapshot::default();
        snapshot.devices.push(crate::devices::Device {
            id: id.clone(),
            model_id: "rs50_base_drive".into(),
            name: "Fixture wheel".into(),
            kind: "STEERING_WHEEL".into(),
            usb_id: "046d:c276".into(),
            hid_path: None,
            capabilities: Vec::new(),
            status: String::new(),
            battery: None,
            hidpp: None,
        });
        snapshot.wheels.insert(id.clone(), serde_json::from_value(serde_json::json!({"range_degrees": 540,"pedal_mode": null,"firmware_access": connection})).unwrap());
        let receive_snapshot = |app: &mut App, snapshot: &crate::protocol::Snapshot| {
            events
                .send(worker::Event::Reply {
                    request: None,
                    result: Ok(Response::Snapshot(Box::new(snapshot.clone()))),
                })
                .unwrap();
            app.receive();
        };
        receive_snapshot(&mut app, &snapshot);
        let epoch = app.readings.connection_epoch(&id).unwrap();
        let receive_versions = |app: &mut App| {
            events
                .send(worker::Event::Reply {
                    request: Some(Request::FirmwareVersions {
                        device_id: id.clone(),
                        connection_epoch: epoch,
                    }),
                    result: Ok(Response::FirmwareVersions {
                        device_id: id.clone(),
                        versions: vec![Versions {
                            component: Component::WheelBase,
                            entities: vec![Entity {
                                name: String::new(),
                                kind: 0,
                                version: "U1 65.03.B0038".into(),
                            }],
                            issue: None,
                        }],
                    }),
                })
                .unwrap();
            app.receive();
            assert!(matches!(app.firmware.result(&id, epoch), Some(Ok(_))));
        };
        receive_versions(&mut app);
        receive_snapshot(&mut app, &snapshot);
        assert_eq!(app.readings.connection_epoch(&id), Some(epoch));
        assert!(matches!(app.firmware.result(&id, epoch), Some(Ok(_))));
        for access in [Some([1, 2, 3, 4, 5, 7]), None] {
            snapshot.wheels.get_mut(&id).unwrap().firmware_access = access;
            receive_snapshot(&mut app, &snapshot);
            assert_eq!(app.readings.connection_epoch(&id), Some(epoch));
            assert!(app.firmware.result(&id, epoch).is_none());
            if access.is_some() {
                receive_versions(&mut app);
            }
        }
    }

    #[test]
    fn stale_pedal_curve_apply_reports_uncertain_write() {
        use crate::devices::wheel::{PedalAxis, PedalCurve, PedalCurveChange, PedalCurveEdit};
        let directory = tempfile::tempdir().unwrap();
        let (commands, _requests) = std::sync::mpsc::channel();
        let (events, incoming) = std::sync::mpsc::channel();
        let mut app = App::new(directory.path().into(), commands, incoming);
        app.topology_pending = true;
        let connection = [1, 2, 3, 4, 5, 6];
        events.send(worker::Event::Reply {
            request: Some(Request::WheelPedalCurve { device_id: "fixture-wheel".into(), connection_epoch: 1, axis: PedalAxis::Throttle, connection,
                change: Some(Box::new(PedalCurveChange { expected: PedalCurve { connection, loaded_points: 0, maximum_points: 64, sensitivity: None, deadzone: None }, edit: PedalCurveEdit::Sensitivity(65) })) }),
            result: Err("Device topology changed before or during this adjustment; refresh controls before continuing.".into()),
        }).unwrap();
        app.receive();
        assert!(app.notice.as_ref().is_some_and(
            |(message, error)| *error && message.contains("pedal curve may have changed")
        ));
        assert!(app.wheel_pedal_curves.readings.is_empty());
    }

    #[test]
    fn matching_pedal_read_clears_only_its_failed_apply_notice() {
        use crate::devices::wheel::{PedalAxis, PedalCurve, PedalCurveChange, PedalCurveEdit};
        let directory = tempfile::tempdir().unwrap();
        let (commands, _requests) = std::sync::mpsc::channel();
        let (events, incoming) = std::sync::mpsc::channel();
        let mut app = App::new(directory.path().into(), commands, incoming);
        let id = String::from("fixture-wheel");
        let throttle = [1, 2, 3, 4, 5, 6];
        let brake = [7, 8, 9, 10, 11, 12];
        let mut snapshot = crate::protocol::Snapshot::default();
        snapshot.devices.push(crate::devices::Device {
            id: id.clone(),
            model_id: "rs50_base_drive".into(),
            name: "Fixture wheel".into(),
            kind: "STEERING_WHEEL".into(),
            usb_id: "046d:c276".into(),
            hid_path: None,
            capabilities: Vec::new(),
            status: String::new(),
            battery: None,
            hidpp: None,
        });
        snapshot.wheels.insert(id.clone(), serde_json::from_value(serde_json::json!({
            "range_degrees": 540, "pedal_mode": null, "pedal_curve_access": [throttle, brake, null]
        })).unwrap());
        events
            .send(worker::Event::Reply {
                request: None,
                result: Ok(Response::Snapshot(Box::new(snapshot))),
            })
            .unwrap();
        app.receive();
        let epoch = app.readings.connection_epoch(&id).unwrap();
        let curve = |connection| PedalCurve {
            connection,
            loaded_points: 0,
            maximum_points: 64,
            sensitivity: None,
            deadzone: None,
        };
        let request = |axis, connection, change| Request::WheelPedalCurve {
            device_id: id.clone(),
            connection_epoch: epoch,
            axis,
            connection,
            change,
        };
        let apply = request(
            PedalAxis::Throttle,
            throttle,
            Some(Box::new(PedalCurveChange {
                expected: curve(throttle),
                edit: PedalCurveEdit::Sensitivity(65),
            })),
        );
        let failure = || worker::Event::Reply {
            request: Some(apply.clone()),
            result: Err("The pedal curve may have changed. Refresh pedal response.".into()),
        };
        let read = |axis, connection| worker::Event::Reply {
            request: Some(request(axis, connection, None)),
            result: Ok(Response::WheelPedalCurve {
                device_id: id.clone(),
                axis,
                state: Some(Box::new(curve(connection))),
            }),
        };
        events.send(failure()).unwrap();
        app.receive();
        let warning = app.notice.clone().unwrap();
        events.send(read(PedalAxis::Brake, brake)).unwrap();
        app.receive();
        assert_eq!(app.notice, Some(warning));
        events.send(read(PedalAxis::Throttle, throttle)).unwrap();
        app.receive();
        assert!(app.notice.is_none());

        events.send(failure()).unwrap();
        app.receive();
        app.notice = Some(("Unrelated warning".into(), true));
        events.send(read(PedalAxis::Throttle, throttle)).unwrap();
        app.receive();
        assert_eq!(app.notice, Some(("Unrelated warning".into(), true)));
    }

    #[test]
    fn rejected_wheel_slot_change_preserves_other_drafts() {
        use crate::devices::wheel::{
            Adjustment, ProfileChange, RangeChange, Settings, TuningChange, TuningKind,
            WheelProfile,
        };
        let directory = tempfile::tempdir().unwrap();
        let (commands, _requests) = std::sync::mpsc::channel();
        let (events, incoming) = std::sync::mpsc::channel();
        let mut app = App::new(directory.path().into(), commands, incoming);
        let id = String::from("fixture-wheel");
        let connection = [1, 2, 3, 4, 5, 6];
        let initial = Settings {
            range_degrees: 540,
            pedal_mode: None,
            range_control: None,
            pedal_control: None,
            centering_spring: None,
            tuning: Default::default(),
            calibration: None,
            combined_pedal_access: None,
            lighting_effect: None,
            lighting_slot: None,
            pedal_curve_access: [None; 3],
            accessory_access: None,
            firmware_access: None,
            profile: Some(WheelProfile {
                slot: 0,
                connection: Some(connection),
            }),
        };
        app.editor.snapshot.devices.push(crate::devices::Device {
            id: id.clone(),
            model_id: "rs50_base_drive".into(),
            name: "Fixture wheel".into(),
            kind: "STEERING_WHEEL".into(),
            usb_id: "046d:c276".into(),
            hid_path: None,
            capabilities: Vec::new(),
            status: String::new(),
            battery: None,
            hidpp: None,
        });
        app.editor.snapshot.wheels.insert(id.clone(), initial);
        let range = RangeChange {
            connection,
            expected_slot: None,
            expected_degrees: 540,
            degrees: 720,
        };
        let tuning = TuningChange {
            connection,
            expected_slot: None,
            expected_value: 60,
            value: 75,
            kind: TuningKind::ForceFeedback,
        };
        let profile = ProfileChange {
            connection,
            expected_slot: 0,
            slot: 3,
        };
        app.wheel_range_draft = Some((id.clone(), range));
        app.wheel_tuning_drafts
            .insert(tuning.kind, (id.clone(), tuning));
        app.wheel_profile_draft = Some((id.clone(), profile));
        let request = Request::AdjustWheel {
            device_id: id.clone(),
            change: Adjustment::Profile(profile),
        };
        events
            .send(worker::Event::Reply {
                request: Some(request.clone()),
                result: Ok(Response::WheelProfileChangeRejected {
                    device_id: id.clone(),
                    message: "Fixture rejected before writing".into(),
                }),
            })
            .unwrap();
        app.receive();
        assert_eq!(app.wheel_range_draft, Some((id.clone(), range)));
        assert_eq!(
            app.wheel_tuning_drafts.get(&tuning.kind),
            Some(&(id.clone(), tuning))
        );
        assert_eq!(app.wheel_profile_draft, Some((id.clone(), profile)));
        assert_eq!(app.editor.snapshot.wheels.get(&id), Some(&initial));
        let changed = Settings {
            profile: Some(WheelProfile {
                slot: 3,
                connection: Some(connection),
            }),
            ..initial
        };
        events
            .send(worker::Event::Reply {
                request: Some(request),
                result: Ok(Response::WheelSettings {
                    device_id: id.clone(),
                    settings: Box::new(changed),
                }),
            })
            .unwrap();
        app.receive();
        assert!(
            app.wheel_range_draft.is_none()
                && app.wheel_tuning_drafts.is_empty()
                && app.wheel_profile_draft.is_none()
        );
        assert_eq!(app.editor.snapshot.wheels.get(&id), Some(&changed));
    }

    #[test]
    fn firmware_confirmation_keeps_automatic_reads_from_disabling_the_button() {
        let directory = tempfile::tempdir().unwrap();
        let (commands, requests) = std::sync::mpsc::channel();
        let (events, incoming) = std::sync::mpsc::channel();
        let mut app = App::new(directory.path().into(), commands, incoming);
        let camera = crate::devices::Device {
            id: "qa-brio".into(),
            model_id: "4kpro".into(),
            name: "Fixture BRIO 4K Stream".into(),
            kind: "CAMERA".into(),
            usb_id: "046d:086b".into(),
            hid_path: None,
            capabilities: Vec::new(),
            status: String::new(),
            battery: None,
            hidpp: None,
        };
        events
            .send(worker::Event::Reply {
                request: None,
                result: Ok(Response::Snapshot(Box::new(crate::protocol::Snapshot {
                    devices: vec![camera.clone()],
                    ..Default::default()
                }))),
            })
            .unwrap();
        app.receive();
        let epoch = app.readings.connection_epoch(&camera.id).unwrap();
        app.page = Page::Device;
        app.tab = DeviceTab::Identity;
        app.editor.selected_device = Some(camera.id.clone());
        app.firmware_confirmation = Some(FirmwareConfirmation {
            device_id: camera.id.clone(),
            epoch,
            approval: uuid::Uuid::new_v4(),
            installed: "1.0".into(),
            selected: "2.0".into(),
        });

        let ctx = egui::Context::default();
        app.automatic_reads(&ctx);
        assert!(
            requests.try_recv().is_err(),
            "automatic read during confirmation"
        );
        assert_eq!(app.pending, 0);

        app.firmware_confirmation = None;
        app.automatic_reads(&ctx);
        assert!(matches!(
            requests.try_recv().unwrap(),
            Request::AutomaticReadDevice { device_id, connection_epoch }
                if device_id == camera.id && connection_epoch == epoch
        ));
    }

    #[test]
    fn automatic_reads_wait_for_pairing_confirmation_and_active_work() {
        let directory = tempfile::tempdir().unwrap();
        let (commands, requests) = std::sync::mpsc::channel();
        let (events, incoming) = std::sync::mpsc::channel();
        let mut app = App::new(directory.path().into(), commands, incoming);
        let receiver = crate::devices::Device {
            id: "qa-receiver".into(),
            model_id: "fixture".into(),
            name: "Fixture LIGHTSPEED Receiver".into(),
            kind: "RECEIVER".into(),
            usb_id: "046d:c539".into(),
            hid_path: None,
            capabilities: Vec::new(),
            status: String::new(),
            battery: None,
            hidpp: None,
        };
        let camera = crate::devices::Device {
            id: "qa-camera".into(),
            model_id: "4kpro".into(),
            name: "Fixture BRIO 4K Stream".into(),
            kind: "CAMERA".into(),
            usb_id: "046d:086b".into(),
            ..receiver.clone()
        };
        events
            .send(worker::Event::Reply {
                request: None,
                result: Ok(Response::Snapshot(Box::new(crate::protocol::Snapshot {
                    devices: vec![receiver.clone(), camera.clone()],
                    ..Default::default()
                }))),
            })
            .unwrap();
        app.receive();
        let epoch = app.readings.connection_epoch(&receiver.id).unwrap();
        app.page = Page::Device;
        app.tab = DeviceTab::Identity;
        app.editor.selected_device = Some(receiver.id.clone());
        let ctx = egui::Context::default();
        for slot in [None, Some(2)] {
            app.pairing_confirmation = Some(PairingConfirmation {
                device_id: receiver.id.clone(),
                epoch,
                approval: uuid::Uuid::new_v4(),
                slot,
                target: None,
            });
            app.automatic_reads(&ctx);
            assert!(
                requests.try_recv().is_err(),
                "automatic read during confirmation"
            );
        }

        app.pairing_confirmation = None;
        app.page = Page::Devices;
        app.editor.snapshot.pairing = Some(crate::protocol::PairingProgress {
            job_id: uuid::Uuid::new_v4(),
            device_id: receiver.id.clone(),
            phase: crate::protocol::PairingPhase::Open,
            target: None,
        });
        app.automatic_reads(&ctx);
        assert!(
            requests.try_recv().is_err(),
            "automatic read during pending pairing"
        );

        app.editor.snapshot.pairing.as_mut().unwrap().phase =
            crate::protocol::PairingPhase::Cancelled;
        app.automatic_reads(&ctx);
        assert!(matches!(
            requests.try_recv().unwrap(),
            Request::AutomaticReadDevice { device_id, .. } if device_id == camera.id
        ));
        let mut frame = ctx.run_ui(Default::default(), |ui| {
            app.pairing_inventory(ui, &receiver)
        });
        frame.textures_delta.clear();
        assert!(
            requests.try_recv().is_err(),
            "initial inventory must wait for an idle worker"
        );
        assert_eq!(app.pending, 1);

        let request = Request::PairingStart {
            device_id: receiver.id.clone(),
            connection_epoch: epoch,
            approval: uuid::Uuid::new_v4(),
            target: None,
        };
        app.send(request.clone());
        assert_eq!(
            app.pairing_action_pending
                .as_ref()
                .map(|pending| pending.device_id.as_str()),
            Some(receiver.id.as_str())
        );
        events
            .send(worker::Event::Reply {
                request: Some(request),
                result: Err("Fixture receiver disappeared".into()),
            })
            .unwrap();
        app.receive();
        assert!(app.pairing_action_pending.is_none());
    }

    #[test]
    fn alsa_firmware_result_is_retired_on_same_id_reconnect() {
        use crate::devices::firmware::updates::UpdateCheck;

        let speaker = crate::devices::Device {
            id: "046d:0a78:usb-path:abcd:devices/pci/usb1/1-2".into(),
            model_id: "g560".into(),
            name: "Fixture speakers".into(),
            kind: "SPEAKER".into(),
            usb_id: "046d:0a78".into(),
            hid_path: None,
            capabilities: Vec::new(),
            status: String::new(),
            battery: None,
            hidpp: None,
        };
        let snapshot = Response::Snapshot(Box::new(crate::protocol::Snapshot {
            devices: vec![speaker.clone()],
            ..Default::default()
        }));
        let mut readings = readings::Readings::default();
        let mut firmware = ConnectionRead::default();
        let at = std::time::SystemTime::UNIX_EPOCH;
        readings.observe(&snapshot, at);
        let original = readings.connection_epoch(&speaker.id).unwrap();
        firmware.complete(
            &speaker.id,
            original,
            Ok(UpdateCheck::Available {
                installed: Some("1.0".into()),
                versions: vec!["2.0".into()],
            }),
        );

        assert!(!readings.topology_changed(&["/sys/devices/pci/usb1/1-20".into()], &[], false));
        assert_eq!(readings.connection_epoch(&speaker.id), Some(original));
        assert!(firmware.result(&speaker.id, original).is_some());

        assert!(readings.topology_changed(
            &["/sys/devices/pci/usb1/1-2/1-2:1.0".into()],
            &[],
            false
        ));
        // The intermediate unplug snapshot can be coalesced with the reconnect.
        readings.observe(&snapshot, at);
        let replacement = readings.connection_epoch(&speaker.id).unwrap();
        assert_ne!(replacement, original);
        assert!(firmware.result(&speaker.id, replacement).is_none());
    }

    #[test]
    fn g_shift_draft_is_retained_only_for_the_same_device_connection() {
        let directory = tempfile::tempdir().unwrap();
        let (commands, _) = std::sync::mpsc::channel();
        let (events, incoming) = std::sync::mpsc::channel();
        let mut app = App::new(directory.path().into(), commands, incoming);
        let mouse = crate::devices::Device {
            id: "mouse".into(),
            model_id: "g502x".into(),
            name: "G502 X".into(),
            kind: "MOUSE".into(),
            usb_id: "046d:c09d".into(),
            hid_path: Some("/dev/hidraw7".into()),
            capabilities: vec![],
            status: String::new(),
            battery: None,
            hidpp: None,
        };
        let camera_path = "/sys/devices/pci/usb1/1-2";
        let camera = crate::devices::Device {
            id: "046d:086b:usb-path:abcd:devices/pci/usb1/1-2".into(),
            model_id: "4kpro".into(),
            name: "BRIO".into(),
            kind: "CAMERA".into(),
            usb_id: "046d:086b".into(),
            hid_path: None,
            ..mouse.clone()
        };
        let snapshot = Response::Snapshot(Box::new(crate::protocol::Snapshot {
            devices: vec![mouse.clone(), camera],
            ..Default::default()
        }));
        let send_snapshot = || {
            events
                .send(worker::Event::Reply {
                    request: None,
                    result: Ok(snapshot.clone()),
                })
                .unwrap();
        };
        send_snapshot();
        app.receive();
        let epoch = app.readings.connection_epoch(&mouse.id).unwrap();
        let edits = GShiftEdits::from([
            ((ButtonLayer::Alternate, 1), G_SHIFT_ACTIONS[0].1),
            ((ButtonLayer::Normal, 1), G_SHIFT_TRIGGER),
        ]);
        app.onboard_shift_draft = Some(GShiftDraft {
            device_id: mouse.id.clone(),
            epoch,
            slot: 1,
            layer: ButtonLayer::Normal,
            normal_actions: vec![[0x80, 1, 0, 8]],
            edits: edits.clone(),
            sensitivity: None,
            original_sensitivity: None,
            scalar_limits: None,
            remembered_scalar_stages: [None; 5],
            remembered_stages: [None; 5],
            name: None,
            original_name: None,
            show_sensitivity: false,
        });
        events
            .send(worker::Event::DevicesChanged(worker::TopologyChanges {
                paths: vec![camera_path.into()],
                ..Default::default()
            }))
            .unwrap();
        app.receive();
        assert!(app.topology_pending);
        assert_eq!(app.onboard_shift_draft.as_ref().unwrap().edits, edits);

        send_snapshot();
        app.receive();
        assert!(!app.topology_pending);
        assert_eq!(app.onboard_shift_draft.as_ref().unwrap().edits, edits);

        events
            .send(worker::Event::DevicesChanged(worker::TopologyChanges {
                nodes: vec![mouse.hid_path.unwrap()],
                ..Default::default()
            }))
            .unwrap();
        send_snapshot();
        app.receive();
        assert_ne!(app.readings.connection_epoch(&mouse.id).unwrap(), epoch);
        assert!(app.onboard_shift_draft.is_none());
    }

    #[test]
    fn onboard_shortcut_label_preserves_modifiers_and_hid_key() {
        assert_eq!(
            onboard_action_label([0x80, 2, 1, 4]).as_deref(),
            Some("Ctrl + A")
        );
        assert_eq!(
            onboard_action_label([0x81, 2, 6, 0x45]).as_deref(),
            Some("Shift + Alt + F12")
        );
        assert_eq!(onboard_action_label([0x80, 2, 0x10, 4]), None);
    }
}
