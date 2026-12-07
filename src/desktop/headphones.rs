use super::*;
use widgets::{primary, section};
impl App {
    pub(super) fn headphone_controls(
        &mut self,
        ui: &mut egui::Ui,
        device: &crate::devices::Device,
        settings: &mut DeviceSettings,
        changed: &mut bool,
    ) {
        let live = self
            .live_headset
            .as_ref()
            .filter(|(id, _)| id == &device.id)
            .map(|(_, s)| s.clone());
        let width = ui.available_width();
        let left = if width > 900. { 280. } else { 240. };
        ui.horizontal_top(|ui| {
            egui::Frame::new().fill(PANEL).inner_margin(22).corner_radius(10).show(ui,|ui| {
 ui.vertical(|ui| {
                ui.set_width(left-44.); ui.set_min_height(460.);
                ui.label(title("Headphones",24.));
                ui.add_space(12.); ui.label(RichText::new("Acoustics").color(ACCENT)); ui.separator();
                section(ui,"Sidetone");
                ui.add_enabled_ui(device.usb_id=="046d:0af7", |ui| {
                    *changed|=ui.add(egui::Slider::new(&mut settings.headset.sidetone,0..=100).suffix("%" )).changed();
                });
                ui.label(RichText::new("Hear your microphone in the headset.").small().color(MUTED));
                section(ui,"Auto-sleep");
                ui.add_enabled_ui(device.usb_id=="046d:0af7", |ui| {
                    *changed|=ui.add(egui::Slider::new(&mut settings.headset.sleep_minutes,0..=60).suffix(" min")).changed();
                });
                ui.add_space(12.);
                if ui.add_enabled(self.pending==0&&device.usb_id=="046d:0af7",egui::Button::new("Read headset settings")).clicked() { self.send(Request::ProbeDevice{device_id:device.id.clone()}); }
                if let Some(state)=&live {
                    ui.add_space(10.); ui.colored_label(ACCENT,format!("Battery {}%{}",state.battery,if state.charging{" · Charging"}else{""}));
                    if let Some(v)=state.sidetone {ui.label(RichText::new(format!("Last reading: sidetone {v}%")).small().color(MUTED));}
                    if let Some(v)=state.sleep_minutes {ui.label(RichText::new(format!("Sleep after {v} minutes")).small().color(MUTED));}
                    if ui.small_button("Use live values in draft").clicked() { if let Some(v)=state.sidetone {settings.headset.sidetone=v;}
 if let Some(v)=state.sleep_minutes {settings.headset.sleep_minutes=v.min(60);} *changed=true; }
                    if state.onboard_eq.is_some() {
                        section(ui,"Equalizer");
                        let mut included=settings.onboard_eq.is_some();
                        if ui.checkbox(&mut included,"Include EQ when applying").changed() { settings.onboard_eq=included.then(||state.onboard_eq.as_ref().unwrap().each_ref().map(|b|b.gain)); *changed=true; }
                    }
                } else { ui.add_space(10.); ui.label(RichText::new("Read the headset to load its current values.").small().color(MUTED)); }
                ui.add_space(20.);
                ui.label(RichText::new("Save changes, then Apply to device.").small().color(MUTED));

 });
});
            ui.add_space(18.);
            ui.vertical(|ui| {
                ui.set_width((width-left-38.).max(320.));
                ui.add_space(18.); ui.label(title("Onboard equalizer",26.));
                ui.label(RichText::new("Five bands. Stored in your profile.").color(MUTED));
                ui.add_space(22.);
                if let Some(bands)=live.as_ref().and_then(|s|s.onboard_eq.as_ref()) {
                    let mut shown=settings.onboard_eq.unwrap_or_else(||bands.each_ref().map(|b|b.gain));
                    ui.horizontal(|ui| {
                        for (i,band) in bands.iter().enumerate() {
                            let column=(ui.available_width()/(5-i) as f32-12.).max(40.);
                            ui.allocate_ui_with_layout(egui::vec2(column,295.),egui::Layout::top_down(egui::Align::Center),|ui| {
                                ui.label(RichText::new(format!("{}",band.frequency)).color(MUTED));
                                ui.add_space(12.);
                                ui.add_enabled_ui(settings.onboard_eq.is_some(),|ui| {
                                    if ui.add_sized([32.,220.],egui::Slider::new(&mut shown[i],-12..=12).vertical().show_value(false)).changed() { settings.onboard_eq=Some(shown); *changed=true; }
                                });
                                ui.label(format!("{:+} dB",shown[i]));
                            });
                        }
                    });
                    ui.add_space(10.);
                    ui.horizontal(|ui| {
                        if ui.button("Flat").clicked() {settings.onboard_eq=Some([0;5]);*changed=true;}
                        if ui.button("Use current gains").clicked() {settings.onboard_eq=Some(bands.each_ref().map(|b|b.gain));*changed=true;}
                    });
                    ui.add_space(16.); ui.label(RichText::new("Apply updates the active EQ. Headset flash persistence is not available yet.").small().color(MUTED));
                } else {
                    ui.add_space(32.);
                    super::artwork::draw(ui,"HEADSET",egui::vec2(ui.available_width(),245.));
                    ui.label("Load the headset’s current curve to adjust its EQ.");
                    if ui.add_enabled(self.pending==0&&device.usb_id=="046d:0af7",primary("Read headset")).clicked() {self.send(Request::ProbeDevice{device_id:device.id.clone()});}
                }
                ui.add_space(20.);
                ui.collapsing("Software equalizer preferences",|ui| {
                    ui.label(RichText::new("Saved preferences; playback processing is not connected yet.").small().color(MUTED));
                    for (i,frequency) in crate::dsp::FREQUENCIES.iter().enumerate() { *changed|=ui.add(egui::Slider::new(&mut settings.eq[i],-12.0..=12.0).text(format!("{frequency} Hz")).suffix(" dB")).changed(); }
                    if ui.button("Reset software curve").clicked(){settings.eq=[0.;10];*changed=true;}
                });
                ui.collapsing("Surround sound",|ui| {ui.label("Spatial playback is still in development.");});
            });
        });
    }
}
