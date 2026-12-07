use super::*;
use widgets::{primary, section};
impl App {
    pub(super) fn voice_controls(
        &mut self,
        ui: &mut egui::Ui,
        device_id: &str,
        profile_id: uuid::Uuid,
        config: &mut crate::dsp::VoiceConfig,
        changed: &mut bool,
    ) {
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
                .find(|s| device_id.starts_with("046d:0af7") && s.name.contains("PRO_X_2"))
                .or(sources.first())
                .map(|s| s.name.clone())
                .unwrap_or_default();
        }
        let status = self.editor.snapshot.voice.clone();
        let running = matches!(status.phase.as_str(), "Processing" | "Waiting for audio");
        let width = ui.available_width();
        let left = if width > 900. { 280. } else { 240. };
        ui.horizontal_top(|ui| {
            egui::Frame::new().fill(PANEL).inner_margin(22).corner_radius(10).show(ui,|ui| {
 ui.vertical(|ui| {
                ui.set_width(left-44.);ui.set_min_height(460.);
                ui.label(title("Microphone",24.));ui.add_space(12.);
                ui.label(RichText::new("Voice processing").color(ACCENT));ui.separator();ui.add_space(12.);
                let mut enabled=!config.bypass;
                if ui.checkbox(&mut enabled,"Enable processing").changed(){config.bypass = !enabled;*changed=true;}
                ui.add_space(12.);ui.label(RichText::new("Input device").small().color(MUTED));
                let label=sources.iter().find(|s|s.name==self.microphone_selection).map(|s|s.description.as_str()).unwrap_or("No microphone available");
                egui::ComboBox::from_id_salt("microphone_input").width(left-44.).selected_text(label).show_ui(ui,|ui| {
                    for source in &sources {ui.selectable_value(&mut self.microphone_selection,source.name.clone(),&source.description);}
                });
                ui.add_space(12.);
                ui.label(RichText::new(if status.phase.is_empty(){"Stopped"}else{&status.phase}).color(if running{ACCENT}else{MUTED}));
                if running {ui.label(RichText::new("Save, then Stop and Start to update effects.").small().color(MUTED));ui.add(egui::ProgressBar::new(status.peak.clamp(0.,1.)).show_percentage());ui.label(RichText::new("Choose Logilux Microphone in your calling app.").small().color(MUTED));}
                if let Some(error)=&status.error{ui.label(RichText::new(error).small().color(egui::Color32::LIGHT_RED));}
                ui.add_space(12.);
                ui.horizontal(|ui| {
                if ui.add_enabled(!running&&!self.editor.dirty&&!*changed&&self.pending==0&&!sources.is_empty(),primary("Start")).clicked(){self.send(Request::StartMicrophone{source:self.microphone_selection.clone(),profile_id,device_id:device_id.into()});}
                if ui.add_enabled((running||status.error.is_some())&&self.pending==0,egui::Button::new("Stop")).clicked(){self.send(Request::StopMicrophone);}
                });
                ui.add_space(8.);ui.label(RichText::new("Save changes before starting.").small().color(MUTED)).on_hover_text("Start captures the selected microphone and creates Logilux Microphone. Save changes, then Stop and Start to update the sound.");
                section(ui,"Blue VO!CE presets");
                egui::ScrollArea::vertical().id_salt("voice_presets").max_height(190.).show(ui,|ui| {
                    let mut presets:Vec<_>=crate::dsp::bluevoice::presets().iter().collect();
                    presets.sort_by(|a,b|a.name.cmp(&b.name));
                    for preset in presets {
                        let selected=config.blue_voice.as_ref()==Some(&preset.settings);
                        if ui.selectable_label(selected,&preset.name).clicked(){config.blue_voice=Some(preset.settings.clone());config.bypass=false;*changed=true;}
                    }
                    if ui.selectable_label(config.blue_voice.is_none(),"Legacy custom").clicked(){config.blue_voice=None;*changed=true;}
                });

 });
});
            ui.add_space(18.);
            ui.vertical(|ui| {
                ui.set_width((width-left-38.).max(320.));ui.add_space(18.);
                ui.label(title(config.blue_voice.as_ref().and_then(|c| crate::dsp::bluevoice::presets().iter().find(|p| &p.settings==c)).map(|p|p.name.as_str()).unwrap_or("Custom voice"),26.));
                ui.label(RichText::new(if config.blue_voice.is_some(){"PRO X 2 voice preset"}else{"Legacy custom processing"}).color(MUTED));ui.add_space(22.);
                ui.horizontal(|ui| {
                    if ui.selectable_label(!self.voice_cleanup,"Equalizer").clicked(){self.voice_cleanup=false;}
                    if ui.selectable_label(self.voice_cleanup,"Signal cleanup").clicked(){self.voice_cleanup=true;}
                });ui.separator();ui.add_space(14.);
                if let Some(mut effects)=config.blue_voice.clone() {
                    let edited=ui.add_enabled_ui(!config.bypass,|ui|super::voice_effects::controls(ui,&mut effects,self.voice_cleanup)).inner;
                    if edited {config.blue_voice=Some(effects);*changed=true;}
                } else {
                ui.add_enabled_ui(!config.bypass,|ui| {
                    if !self.voice_cleanup {
                        *changed|=ui.checkbox(&mut config.high_pass.enabled,"High-pass filter").changed();
                        ui.add_enabled_ui(config.high_pass.enabled,|ui| {*changed|=ui.add(egui::Slider::new(&mut config.high_pass.cutoff_hz,20.0..=400.0).text("Cutoff").suffix(" Hz")).changed();});
                        ui.add_space(20.);ui.label(title("Voice equalizer",18.));ui.add_space(16.);
                        let band_width=((ui.available_width()-9.*6.)/10.).max(24.);
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x=6.;
                            for (i,freq) in crate::dsp::FREQUENCIES.iter().enumerate(){
                                ui.allocate_ui_with_layout(egui::vec2(band_width,240.),egui::Layout::top_down(egui::Align::Center),|ui| {
                                    let label=if *freq>=1000.{format!("{}k",freq/1000.)}else{format!("{freq:.0}")};
                                    ui.label(RichText::new(label).small().color(MUTED));
                                    *changed|=ui.add_sized([22.,170.],egui::Slider::new(&mut config.eq[i],-12.0..=12.0).vertical().show_value(false)).changed();
                                    ui.label(RichText::new(format!("{:+.0}",config.eq[i])).small());
                                });
                            }
                        });
                        if ui.button("Reset EQ").clicked(){config.eq=[0.;10];*changed=true;}
                    } else {
                        section(ui,"Noise gate");
                        *changed|=ui.add(egui::Slider::new(&mut config.gate_db,-90.0..=0.0).text("Threshold").suffix(" dB")).changed();
                        ui.label(RichText::new("Reduces the microphone output below this level.").small().color(MUTED));
                        section(ui,"Compressor");
                        *changed|=ui.add(egui::Slider::new(&mut config.threshold_db,-60.0..=0.0).text("Threshold").suffix(" dB")).changed();
                        *changed|=ui.add(egui::Slider::new(&mut config.ratio,1.0..=20.0).text("Ratio")).changed();
                        ui.add_space(30.);ui.label(RichText::new("Choose a Blue VO!CE preset to use the full effects chain.").small().color(MUTED));
                    }
                });
                }

                ui.add_space(14.);
                ui.collapsing("Processing compatibility",|ui|{ui.label("The presets use recovered PRO X2 settings. High-pass and default limiter match captured native tests. Other stages and nondefault limiter settings are still being compared with G HUB. Noise reduction and limiting together add 14 ms of processing delay.");});
            });
        });
    }
}
