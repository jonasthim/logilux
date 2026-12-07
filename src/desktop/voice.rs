use super::*;
impl App {
    pub(super) fn voice_controls(
        &mut self,
        ui: &mut egui::Ui,
        device_id: &str,
        profile_id: uuid::Uuid,
        config: &mut crate::dsp::VoiceConfig,
        changed: &mut bool,
    ) {
        ui.spacing_mut().item_spacing.y = 6.;
        let sources: Vec<_> = self
            .editor
            .snapshot
            .audio_sources
            .iter()
            .filter(|s| !s.monitor && !s.processed)
            .cloned()
            .collect();
        if !sources.iter().any(|s| s.name == self.microphone_selection) {
            self.microphone_selection = sources
                .iter()
                .find(|s| s.name.contains("PRO_X_2"))
                .or(sources.first())
                .map(|s| s.name.clone())
                .unwrap_or_default();
        }
        let status = self.editor.snapshot.voice.clone();
        let running = self.voice_running();
        ui.horizontal_wrapped(|ui| {
            ui.heading("Microphone");
            widgets::segmented(
                ui,
                &mut self.voice_cleanup,
                &[(false, "Equalizer"), (true, "Signal cleanup")],
            );
            widgets::badge(ui, presentation::Support::Implemented);
        });
        ui.label(
            RichText::new("Other apps hear the processed voice on the Logilux Microphone input.")
                .color(MUTED),
        );
        ui.add_space(10.);
        card().show(ui,|ui|{ui.set_width(ui.available_width());ui.horizontal_wrapped(|ui|{let mut enabled=!config.bypass;if ui.checkbox(&mut enabled,"Processing").changed(){config.bypass=!enabled;*changed=true;}
 egui::ComboBox::from_id_salt("microphone_input").width(208.).selected_text(sources.iter().find(|s|s.name==self.microphone_selection).map(|s|s.description.as_str()).unwrap_or("No microphone available")).show_ui(ui,|ui|{ui.set_max_width(320.);for source in &sources{ui.selectable_value(&mut self.microphone_selection,source.name.clone(),&source.description);}});
 if running{ui.add_sized([100.,12.],egui::ProgressBar::new(status.peak.clamp(0.,1.)));}ui.label(RichText::new(if status.phase.is_empty(){"Stopped"}else{&status.phase}).color(if running{ACCENT}else{MUTED}));
 let saved=self.editor.snapshot.profiles.iter().any(|p|p.id==profile_id&&p.devices.contains_key(device_id));
 if ui.add_enabled(!running&&!self.mic_start_pending&&!self.editor.dirty&&!*changed&&self.pending==0&&saved&&!sources.is_empty(),widgets::primary("Start microphone")).on_hover_text("Captures the selected input and creates Logilux Microphone. Save changes first.").clicked(){self.send(Request::StartMicrophone{source:self.microphone_selection.clone(),profile_id,device_id:device_id.into()});}
 if ui.add_enabled(running||self.mic_start_pending||status.error.is_some(),egui::Button::new("Stop")).clicked(){self.stop_voice();}
 });if running{ui.label(mono(format!("{} frames · peak {:.3}",status.frames,status.peak),10.5));}if let Some(error)=&status.error{ui.colored_label(DANGER,error);}});
        ui.label(RichText::new("Save, then restart the microphone to hear edited settings. Noise reduction and limiting add 14 ms of delay.").small().color(MUTED));
        ui.add_space(12.);
        let width = ui.available_width();
        let list_width = if width > 760. { 200. } else { 156. };
        ui.horizontal_top(|ui|{
 ui.allocate_ui_with_layout(egui::vec2(list_width,440.),egui::Layout::top_down(egui::Align::LEFT),|ui|{ui.set_width(list_width);card().show(ui,|ui|{ui.set_width(list_width-32.);ui.label(label("VOICE PRESETS · 12"));egui::ScrollArea::vertical().id_salt("voice_presets").max_height(420.).show(ui,|ui|{
 let mut presets:Vec<_>=crate::dsp::bluevoice::presets().iter().collect();presets.sort_by(|a,b|a.name.cmp(&b.name));for p in presets{let selected=config.blue_voice.as_ref()==Some(&p.settings);let r=ui.add_sized([ui.available_width(),30.],egui::Button::new(&p.name).selected(selected).stroke(egui::Stroke::NONE));if self.pending_voice_preset.as_deref()==Some(&p.id){r.scroll_to_me(Some(egui::Align::Center));r.request_focus();self.pending_voice_preset=None;}if r.clicked(){config.blue_voice=Some(p.settings.clone());config.bypass=false;*changed=true;}}
 if ui.selectable_label(config.blue_voice.is_none(),"Legacy custom").clicked(){config.blue_voice=None;*changed=true;}
 });});});
 ui.allocate_ui_with_layout(egui::vec2((width-list_width-10.).max(260.),440.),egui::Layout::top_down(egui::Align::LEFT),|ui|{ui.set_width((width-list_width-10.).max(260.));ui.label(title(config.blue_voice.as_ref().and_then(|c|crate::dsp::bluevoice::presets().iter().find(|p|&p.settings==c)).map(|p|p.name.as_str()).unwrap_or("Custom voice"),16.));ui.add_space(10.);
 ui.add_enabled_ui(!config.bypass,|ui|{if let Some(effects)=&mut config.blue_voice{*changed|=voice_effects::controls(ui,effects,self.voice_cleanup,&mut self.voice_advanced);}else if !self.voice_cleanup{*changed|=ui.checkbox(&mut config.high_pass.enabled,"High-pass").changed();*changed|=ui.add(egui::Slider::new(&mut config.high_pass.cutoff_hz,20.0..=400.0).suffix(" Hz")).changed();graphs::eq(ui,&crate::dsp::FREQUENCIES.iter().zip(config.eq).map(|(f,g)|(*f as f32,g)).collect::<Vec<_>>(),170.);ui.horizontal_wrapped(|ui|{for(i,g)in config.eq.iter_mut().enumerate(){ui.push_id(i,|ui|{*changed|=ui.add(egui::DragValue::new(g).range(-12.0..=12.0).suffix(" dB")).changed();});}});if ui.button("Reset EQ").clicked(){config.eq=[0.;10];*changed=true;}}else{ui.label("Noise gate");*changed|=ui.add(egui::Slider::new(&mut config.gate_db,-90.0..=0.0).suffix(" dB")).changed();ui.label("Compressor");*changed|=ui.add(egui::Slider::new(&mut config.threshold_db,-60.0..=0.0).suffix(" dB")).changed();*changed|=ui.add(egui::Slider::new(&mut config.ratio,1.0..=20.0).suffix(" :1")).changed();}});
 ui.add_space(12.);ui.collapsing("Processing compatibility",|ui|{ui.label("These presets use recovered PRO X 2 parameters. High-pass and the default limiter match captured native tests. Other stages and nondefault limiter settings use independent Rust algorithms and are still being compared with the reference.");});});
 });
    }
}
