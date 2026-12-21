use super::*;
use crate::audio::{CaptureChoice, unique_device_source};
use crate::dsp::VoiceConfig;
use crate::dsp::bluevoice::BlueVoiceStream;
use std::time::{Duration, Instant};

impl App {
    pub(super) fn poll_microphone(&mut self, ctx: &egui::Context) {
        if self.page != Page::Device
            || self.tab != DeviceTab::Microphone
            || !self.connected
            || !self.voice_running()
            || ctx.input(|input| input.viewport().visible() == Some(false))
        {
            self.microphone_poll_at = None;
            return;
        }
        let interval = Duration::from_millis(250);
        let now = Instant::now();
        if self.pending == 0
            && !self.microphone_poll_pending
            && self.microphone_poll_at.is_none_or(|due| now >= due)
        {
            self.microphone_poll_at = Some(now + interval);
            // Share the serial worker so a meter sample cannot overtake Stop or
            // a snapshot. Keep the read out of busy/disabled control state.
            self.microphone_poll_pending = self.tx.send(Request::MicrophoneStatus).is_ok();
        }
        ctx.request_repaint_after(
            self.microphone_poll_at
                .and_then(|due| due.checked_duration_since(now))
                .unwrap_or(interval),
        );
    }

    pub(super) fn microphone_input_available(&self) -> bool {
        self.editor.selected_device.as_deref().is_some_and(|id| {
            self.microphone_input(id).is_some_and(|input| {
                self.editor
                    .snapshot
                    .audio_sources
                    .iter()
                    .any(|source| input.matches_source(source))
            })
        })
    }

    pub(super) fn microphone_saved_revision(
        &self,
        profile_id: uuid::Uuid,
        device_id: &str,
    ) -> Option<u64> {
        self.editor
            .snapshot
            .profiles
            .iter()
            .find(|profile| profile.id == profile_id && profile.devices.contains_key(device_id))
            .map(|profile| profile.revision)
    }

    pub(super) fn microphone_changes_pending(&self) -> bool {
        let Some(settings) = &self.editor.snapshot.voice.settings else {
            return false;
        };
        settings.update_pending
            && self.voice_running()
            && self.editor.selected_device.as_deref() == Some(settings.device_id.as_str())
            && self
                .editor
                .draft
                .as_ref()
                .is_some_and(|p| p.id == settings.profile_id)
    }
    pub(super) fn microphone_restart_needed(&self) -> bool {
        let voice = &self.editor.snapshot.voice;
        let active_serial = voice
            .settings
            .as_ref()
            .and_then(|settings| settings.automatic_source_serial);
        let selected_serial = voice
            .settings
            .as_ref()
            .and_then(|settings| settings.selected_source_serial);
        self.voice_running()
            && (self.microphone_changes_pending()
                || self
                    .editor
                    .selected_device
                    .as_deref()
                    .is_some_and(|device| {
                        self.microphone_input(device).is_some_and(|input| {
                            input.name() != voice.input
                                || input.automatic_serial() != active_serial
                                || input.selected_serial() != selected_serial
                                || self.microphone_owned_by_another_device(device)
                        })
                    }))
    }

    pub(super) fn microphone_owned_by_another_device(&self, device_id: &str) -> bool {
        self.editor
            .snapshot
            .voice
            .settings
            .as_ref()
            .is_some_and(|settings| settings.device_id != device_id)
    }

    pub(super) fn microphone_input(&self, device_id: &str) -> Option<CaptureChoice> {
        if let Some(selection) = self.microphone_selections.get(device_id) {
            return selection
                .clone()
                .or_else(|| self.automatic_microphone_input(device_id));
        }
        if let Some((device, input)) = &self.microphone_retry_input
            && device == device_id
        {
            return match input {
                CaptureChoice::Device { .. } => self.automatic_microphone_input(device_id),
                _ => Some(input.clone()),
            };
        }
        let voice = &self.editor.snapshot.voice;
        if self.voice_running()
            && !voice.input.is_empty()
            && !self.microphone_owned_by_another_device(device_id)
            && voice
                .settings
                .as_ref()
                .is_none_or(|settings| settings.automatic_source_serial.is_none())
        {
            return Some(
                match voice
                    .settings
                    .as_ref()
                    .and_then(|s| s.selected_source_serial)
                {
                    Some(serial) => CaptureChoice::Selected {
                        selected_source: voice.input.clone(),
                        serial,
                    },
                    None => voice.input.clone().into(),
                },
            );
        }
        self.automatic_microphone_input(device_id)
    }

    fn automatic_microphone_input(&self, device_id: &str) -> Option<CaptureChoice> {
        let (source, serial) =
            unique_device_source(&self.editor.snapshot.audio_sources, device_id)?;
        Some(CaptureChoice::Device {
            device_source: source.name.clone(),
            serial,
        })
    }
    pub(super) fn voice_controls(
        &mut self,
        ui: &mut egui::Ui,
        device: &crate::devices::Device,
        profile_id: uuid::Uuid,
        config: &mut VoiceConfig,
        changed: &mut bool,
    ) {
        ui.spacing_mut().item_spacing.y = 6.;
        ui.horizontal_wrapped(|ui| {
            ui.heading("Microphone");
            widgets::segmented(
                ui,
                &mut self.voice_panel,
                &[
                    (VoicePanel::Equalizer, "Equalizer"),
                    (VoicePanel::Cleanup, "Signal cleanup"),
                    (VoicePanel::Character, "Character"),
                ],
            );
            widgets::badge(ui, presentation::Support::Implemented);
        });
        let status = &self.editor.snapshot.voice;
        let running = self.voice_running();
        let selected = self.microphone_input(&device.id);
        let reconnect_help = if matches!(selected, Some(CaptureChoice::Selected { .. }))
            && !self.microphone_input_available()
        {
            Some("The selected microphone changed. Choose the input again.")
        } else {
            status
            .settings
            .as_ref()
            .filter(|settings| {
                settings.device_id == device.id
                    && selected.as_ref().is_none_or(|input| matches!(input, CaptureChoice::Device { .. }))
            })
            .and_then(|settings| settings.automatic_source_serial)
            .and_then(|active_serial| match selected {
                None => Some(
                    "Automatic input is unavailable. Reconnect the device or choose another input.",
                ),
                Some(CaptureChoice::Device { serial, .. }) if serial != active_serial => {
                    Some("The microphone reconnected. Choose Restart microphone to use it.")
                }
                _ => None,
            })
        };
        let guidance = if let Some(help) = reconnect_help {
            help
        } else if !running {
            if config.bypass {
                "Turn on Processing and save to use your microphone effects."
            } else {
                "Save your settings before starting microphone processing."
            }
        } else if self.microphone_owned_by_another_device(&device.id) {
            "Microphone processing uses another device’s settings."
        } else if selected.as_ref().is_some_and(|input| {
            input.selected_serial().is_some_and(|serial| {
                input.name() != status.input
                    || status
                        .settings
                        .as_ref()
                        .and_then(|s| s.selected_source_serial)
                        != Some(serial)
            })
        }) {
            "Microphone effects are still using the previous input."
        } else if status.in_place {
            if status.effects_bypassed {
                "Microphone effects are bypassed on your selected input."
            } else if status.phase == "Waiting for audio" {
                "Microphone effects are ready. Start recording with your usual microphone."
            } else if status.phase == crate::voice::MICROPHONE_ACTIVITY_UNKNOWN {
                "Checking the microphone effects and recording connection."
            } else {
                "Microphone effects are active on your selected input."
            }
        } else {
            "Select Logilux Microphone in your calling or recording app."
        };
        ui.label(RichText::new(guidance).color(MUTED));
        if running && status.effects_bypassed && !status.in_place {
            ui.label(RichText::new("Microphone effects are bypassed.").color(MUTED));
        }
        if status.started_without_direct_policy {
            let help = if !running && self.portable_audio.available() {
                "At the last start, direct audio was unavailable. Load the component from Settings. Start the microphone again to use your usual input."
            } else if !running {
                "At the last start, direct audio was unavailable. Sign out and back in to load the Logilux audio component, then start the microphone again."
            } else if self.portable_audio.available() {
                "Direct audio was unavailable at startup. Load the component from Settings, then stop and start the microphone."
            } else {
                "Direct audio was unavailable at startup. After installing or updating Logilux, sign out and back in, then start the microphone again."
            };
            ui.label(RichText::new(help).small().color(MUTED));
            self.direct_audio_setup_link(ui);
        }
        ui.add_space(10.);
        self.microphone_transport(ui, &device.id, profile_id, config, changed);
        let status = &self.editor.snapshot.voice;
        let (help, show_buffering) = if running
            && self.microphone_owned_by_another_device(&device.id)
        {
            (
                "Save any changes, then restart the microphone to switch to this device.",
                false,
            )
        } else if status
            .followed_profile
            .as_ref()
            .is_some_and(|profile| profile.id == profile_id)
        {
            ("Save to update the linked microphone processing.", true)
        } else if running
            && status.settings.as_ref().is_some_and(|settings| {
                settings.profile_id != profile_id || settings.device_id != device.id
            })
        {
            (
                "Save these settings to use them the next time you start processing with this profile and device.",
                false,
            )
        } else {
            (
                "Save, then restart the microphone to hear edited settings.",
                true,
            )
        };
        let help = if show_buffering && !config.effects_bypassed() {
            format!(
                "{help} Signal cleanup adds up to {} ms at 48 kHz.",
                BlueVoiceStream::MAX_LATENCY_MS
            )
        } else {
            help.to_owned()
        };
        ui.label(RichText::new(help).small().color(MUTED));
        ui.add_space(12.);
        if self.voice_panel == VoicePanel::Character {
            let applied = status
                .applied_character
                .filter(|_| matches!(status.phase.as_str(), "Processing" | "Waiting for audio"));
            character_voice::heading(ui, applied);
            ui.add_enabled_ui(!config.bypass, |ui| {
                *changed |= character_voice::controls(ui, config);
            });
            if config.bypass {
                ui.label(
                    RichText::new("Turn on Processing above to use character voices.").color(MUTED),
                );
            }
            ui.add_space(12.);
            self.receiver_microphone(ui, device);
            return;
        }
        self.receiver_microphone(ui, device);
        let width = ui.available_width();
        let list = if width > 760. { 200. } else { 156. };
        ui.horizontal_top(|ui| {
            ui.allocate_ui_with_layout(egui::vec2(list, 440.), egui::Layout::top_down(egui::Align::LEFT), |ui| {
                ui.set_width(list);
                self.voice_presets_list(ui, list, config, changed);
            });
            ui.allocate_ui_with_layout(egui::vec2(width - list - 10., 440.), egui::Layout::top_down(egui::Align::LEFT), |ui| {
                ui.set_width(width - list - 10.);
                let preset = config.blue_voice.as_ref().and_then(|c| crate::dsp::bluevoice::presets().iter().find(|p| &p.settings == c));
                ui.label(title(preset.map(|p| p.name.as_str()).unwrap_or("Custom voice"), 16.));
                ui.add_space(10.);
                ui.add_enabled_ui(!config.bypass, |ui| {
                    if let Some(effects) = &mut config.blue_voice {
                        *changed |= voice_effects::controls(ui, effects, self.voice_panel == VoicePanel::Cleanup, &mut self.voice_advanced);
                    } else { *changed |= legacy_voice(ui, config, self.voice_panel == VoicePanel::Cleanup); }
                });
                ui.add_space(12.);
                ui.collapsing("Processing compatibility", |ui| {
                    ui.label("These presets use recovered PRO X 2 parameters. High-pass, factory gate/compressor settings and the default limiter have native synthetic comparisons with documented limits. Other algorithms and full-chain equivalence are still being compared.");
                });
            });
        });
    }

    pub(super) fn receiver_microphone(
        &mut self,
        ui: &mut egui::Ui,
        device: &crate::devices::Device,
    ) {
        use crate::headset_mic::Change;
        if !crate::headset_mic::supported(device) {
            return;
        }
        let Some(epoch) = self.readings.connection_epoch(&device.id) else {
            return;
        };
        let connected = self.connected && !self.topology_pending;
        // A scheduled inventory read does not change USB mixer settings.
        // The worker still validates the connection before a queued adjustment.
        let ready = connected && self.foreground_idle();
        let state = self
            .headset_mic
            .result(&device.id, epoch)
            .filter(|_| connected)
            .cloned();
        let mut refresh = ready && state.is_none();
        let mut change = None;
        card().show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal_wrapped(|ui| {
                ui.label(title(
                    if device.has_pro_x2_hid() {
                        "Receiver microphone"
                    } else {
                        "USB microphone levels"
                    },
                    14.,
                ));
                refresh |= ui
                    .add_enabled(ready, egui::Button::new("Refresh microphone levels"))
                    .clicked();
            });
            if device.is_g522() {
                ui.horizontal_wrapped(|ui| {
                    let muted = self
                        .readings
                        .headsets
                        .get(&device.id)
                        .filter(|_| {
                            connected
                                && self
                                    .readings
                                    .verified(&device.id, presentation::Feature::MicMute)
                        })
                        .and_then(|state| state.hardware_mic_muted);
                    ui.label(match muted {
                        Some(true) => "Headset mute: Muted",
                        Some(false) => "Headset mute: Unmuted",
                        None => "Headset mute: Unavailable",
                    });
                    if muted.is_some() {
                        ui.label(mono(
                            format!("Last read {}", self.readings.time_label(&device.id)),
                            11.5,
                        ));
                    }
                    if ui
                        .add_enabled(ready, egui::Button::new("Refresh headset"))
                        .clicked()
                    {
                        self.read_device(device);
                    }
                });
            }
            match state {
                Some(Ok(levels)) => {
                    ui.add_enabled_ui(ready, |ui| {
                        if let Some(current_gain) = levels.gain {
                            ui.horizontal_wrapped(|ui| {
                                ui.label("Input gain");
                                let mut gain = self
                                    .headset_mic_gain
                                    .as_ref()
                                    .filter(|(id, generation, _)| {
                                        id == &device.id && *generation == epoch
                                    })
                                    .map(|(_, _, gain)| *gain)
                                    .unwrap_or(current_gain);
                                if widgets::value_slider(ui, &mut gain, 0..=100, "%", false) {
                                    self.headset_mic_gain = Some((device.id.clone(), epoch, gain));
                                }
                                if ui
                                    .add_enabled(
                                        levels.gain_needs_apply(gain),
                                        egui::Button::new("Apply input gain"),
                                    )
                                    .clicked()
                                {
                                    change = Some((levels, Change::Gain(gain)));
                                }
                            });
                        } else {
                            ui.label("Hardware input gain unavailable");
                        }
                        if let Some(muted) = levels.muted {
                            ui.horizontal_wrapped(|ui| {
                                let label = if device.is_g522() {
                                    "USB capture"
                                } else {
                                    "Input"
                                };
                                let state = if levels.partly_muted {
                                    "partly muted"
                                } else if muted {
                                    "muted"
                                } else {
                                    "on"
                                };
                                ui.label(format!("{label} {state}"));
                                if ui
                                    .button(if muted { "Unmute input" } else { "Mute input" })
                                    .clicked()
                                {
                                    change = Some((levels, Change::Mute(!muted)));
                                }
                            });
                        } else {
                            ui.label("Hardware capture mute unavailable");
                        }
                    });
                    ui.label(
                        RichText::new("Changes affect apps using this USB microphone.")
                            .small()
                            .color(MUTED),
                    );
                }
                Some(Err(issue)) => {
                    ui.colored_label(CAUTION, issue);
                }
                None => {
                    ui.label("Waiting for USB microphone levels…");
                }
            }
        });
        ui.add_space(12.);
        if refresh || change.is_some() {
            self.send(Request::HeadsetMic {
                device_id: device.id.clone(),
                connection_epoch: epoch,
                change,
            });
        }
    }

    fn microphone_transport(
        &mut self,
        ui: &mut egui::Ui,
        device_id: &str,
        profile_id: uuid::Uuid,
        config: &mut VoiceConfig,
        changed: &mut bool,
    ) {
        let sources = self
            .editor
            .snapshot
            .audio_sources
            .iter()
            .filter(|s| !s.monitor && !s.processed)
            .cloned()
            .collect::<Vec<_>>();
        let status = self.editor.snapshot.voice.clone();
        let running = self.voice_running();
        card().show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal_wrapped(|ui| {
                let mut enabled = !config.bypass;
                if widgets::toggle(ui, &mut enabled, "Processing").changed() {
                    config.bypass = !enabled;
                    *changed = true;
                }
                let selected = self.microphone_input(device_id);
                let name = match &selected {
                    Some(input) => sources
                        .iter()
                        .find(|source| input.matches_source(source))
                        .map_or("Selected input unavailable", |s| s.description.as_str()),
                    None if sources.is_empty() => "No microphone available",
                    None => "Choose a microphone input",
                };
                ui.add_enabled_ui(!self.mic_start_pending, |ui| {
                    egui::ComboBox::from_id_salt("microphone_input")
                        .width(208.)
                        .selected_text(name)
                        .show_ui(ui, |ui| {
                            ui.set_max_width(320.);
                            if ui
                                .selectable_label(
                                    selected.as_ref().is_none_or(|input| {
                                        matches!(input, CaptureChoice::Device { .. })
                                    }),
                                    "Automatic input",
                                )
                                .clicked()
                            {
                                self.microphone_selections.insert(device_id.into(), None);
                                self.microphone_retry_input = None;
                            }
                            for source in &sources {
                                let Some(choice) = source.manual_choice() else {
                                    continue;
                                };
                                if ui
                                    .selectable_label(
                                        selected.as_ref() == Some(&choice),
                                        &source.description,
                                    )
                                    .clicked()
                                {
                                    self.microphone_selections
                                        .insert(device_id.into(), Some(choice));
                                    self.microphone_retry_input = None;
                                }
                            }
                        });
                });
                let phase = match status.phase.as_str() {
                    _ if self.mic_stop_pending => "Stopping",
                    "" => "Stopped",
                    "Processing" if status.effects_bypassed => "Bypassed",
                    phase => phase,
                };
                ui.label(RichText::new(phase).color(if running { ACCENT } else { MUTED }));
                let saved_revision = self.microphone_saved_revision(profile_id, device_id);
                let can_start = !running
                    && !self.microphone_start_blocked()
                    && !*changed
                    && saved_revision.is_some()
                    && self.microphone_input_available();
                let start = if can_start {
                    widgets::primary("Start microphone")
                } else {
                    egui::Button::new("Start microphone")
                };
                if ui.add_enabled(can_start, start).clicked()
                    && let Some(source) = self.microphone_input(device_id)
                    && let Some(expected_revision) = saved_revision
                {
                    self.send(Request::StartMicrophone {
                        source,
                        profile_id,
                        device_id: device_id.into(),
                        expected_revision,
                    });
                }
                if ui
                    .add_enabled(
                        !self.mic_stop_pending
                            && (running || self.mic_start_pending || status.error.is_some()),
                        egui::Button::new("Stop microphone"),
                    )
                    .clicked()
                {
                    self.stop_voice();
                }
            });
            if running && (!status.in_place || status.in_place_meter) {
                ui.horizontal(|ui| {
                    widgets::meter(ui, status.peak);
                    ui.label(mono(
                        format!("{} frames · peak {:.3}", status.frames, status.peak),
                        10.5,
                    ));
                });
            }
            if let Some(profile) = status.followed_profile.as_ref().filter(|_| running) {
                let name = self
                    .editor
                    .snapshot
                    .profiles
                    .iter()
                    .find(|saved| saved.id == profile.id)
                    .map_or("Linked profile", |saved| saved.name.as_str());
                ui.label(
                    RichText::new(format!("Following {name}"))
                        .small()
                        .color(MUTED),
                );
            }
            if let Some(error) = &status.error {
                ui.colored_label(DANGER, error);
            }
        });
    }
    fn voice_presets_list(
        &mut self,
        ui: &mut egui::Ui,
        width: f32,
        config: &mut VoiceConfig,
        changed: &mut bool,
    ) {
        card().show(ui, |ui| {
            ui.set_width(width - 32.);
            ui.label(label("VOICE PRESETS · 12"));
            egui::ScrollArea::vertical()
                .id_salt("voice_presets")
                .max_height(420.)
                .show(ui, |ui| {
                    ui.spacing_mut().item_spacing.y = 0.;
                    let mut presets = crate::dsp::bluevoice::presets().iter().collect::<Vec<_>>();
                    presets.sort_by(|a, b| a.name.cmp(&b.name));
                    for p in presets {
                        let r = widgets::row(
                            ui,
                            &p.name,
                            config.blue_voice.as_ref() == Some(&p.settings),
                            30.,
                        );
                        if self.pending_voice_preset.as_deref() == Some(&p.id) {
                            r.scroll_to_me(Some(egui::Align::Center));
                            r.request_focus();
                            self.pending_voice_preset = None;
                        }
                        if r.clicked() {
                            config.blue_voice = Some(p.settings.clone());
                            config.bypass = false;
                            *changed = true;
                        }
                    }
                    if ui
                        .selectable_label(config.blue_voice.is_none(), "Legacy custom")
                        .clicked()
                    {
                        config.blue_voice = None;
                        *changed = true;
                    }
                });
        });
    }
}
fn legacy_voice(ui: &mut egui::Ui, config: &mut VoiceConfig, cleanup: bool) -> bool {
    let mut changed = false;
    if !cleanup {
        changed |= widgets::toggle(ui, &mut config.high_pass.enabled, "High-pass").changed();
        changed |= widgets::value_slider(
            ui,
            &mut config.high_pass.cutoff_hz,
            20.0..=400.0,
            " Hz",
            false,
        );
        let points = crate::dsp::FREQUENCIES
            .iter()
            .zip(config.eq)
            .map(|(f, g)| (*f as f32, g))
            .collect::<Vec<_>>();
        graphs::eq(ui, &points, 170.);
        ui.horizontal_wrapped(|ui| {
            for (i, gain) in config.eq.iter_mut().enumerate() {
                ui.push_id(i, |ui| {
                    changed |= ui
                        .add(egui::DragValue::new(gain).range(-12.0..=12.0).suffix(" dB"))
                        .changed();
                });
            }
        });
        if ui.button("Reset EQ").clicked() {
            config.eq = [0.; 10];
            changed = true;
        }
    } else {
        ui.label("Noise gate");
        changed |= widgets::value_slider(ui, &mut config.gate_db, -90.0..=0.0, " dB", false);
        ui.label("Compressor");
        changed |= widgets::value_slider(ui, &mut config.threshold_db, -60.0..=0.0, " dB", false);
        changed |= widgets::value_slider(ui, &mut config.ratio, 1.0..=20.0, " :1", false);
    }
    changed
}
