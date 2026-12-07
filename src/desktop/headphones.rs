use super::*;
use presentation::{Feature, Support};
impl App {
    pub(super) fn headphone_controls(
        &mut self,
        ui: &mut egui::Ui,
        d: &crate::devices::Device,
        s: &mut DeviceSettings,
        changed: &mut bool,
    ) {
        ui.spacing_mut().item_spacing.y = 6.;
        let live = self.readings.headsets.get(&d.id).cloned();
        let width = ui.available_width();
        let inspector = if width > 800. { 244. } else { 208. };
        let main = (width - inspector - 24.).max(260.);
        ui.horizontal_top(|ui|{ui.allocate_ui_with_layout(egui::vec2(main,520.),egui::Layout::top_down(egui::Align::LEFT),|ui|{ui.set_width(main);
 ui.horizontal(|ui|{ui.heading("Headphones");if ui.add_enabled(self.pending==0&&d.usb_id=="046d:0af7",egui::Button::new("Read headset")).clicked(){self.read_device(d);}});ui.label(RichText::new("Playback tuning stored in your profile.").color(MUTED));
 ui.add_space(16.);ui.label(label("01 · ONBOARD EQUALIZER"));widgets::badge(ui,presentation::feature_support(d,Feature::OnboardEq,&self.readings,&self.editor.snapshot));
 if let Some(bands)=live.as_ref().and_then(|h|h.onboard_eq.as_ref()){
 let mut included=s.onboard_eq.is_some();if ui.checkbox(&mut included,"Include when applying").changed(){s.onboard_eq=included.then(||bands.each_ref().map(|b|b.gain));*changed=true;}
 let mut gains=s.onboard_eq.unwrap_or_else(||bands.each_ref().map(|b|b.gain));graphs::eq(ui,&bands.iter().zip(gains).map(|(b,g)|(f32::from(b.frequency),f32::from(g))).collect::<Vec<_>>(),240.);
 ui.add_enabled_ui(included,|ui|{ui.horizontal_wrapped(|ui|{for(i,g)in gains.iter_mut().enumerate(){ui.push_id(i,|ui|{ui.vertical(|ui|{ui.label(label(format!("{} HZ",bands[i].frequency)));if ui.add(egui::DragValue::new(g).range(-12..=12).suffix(" dB")).changed(){*changed=true;}});});}});});if included&&*changed{s.onboard_eq=Some(gains);}
 ui.horizontal_wrapped(|ui|{if ui.button("Flat").clicked(){s.onboard_eq=Some([0;5]);*changed=true;}if ui.button("Use current gains").clicked(){s.onboard_eq=Some(bands.each_ref().map(|b|b.gain));*changed=true;}});
 ui.label(RichText::new("Band gain guides · ±12 dB. Apply changes active EQ; headset flash persistence is not available.").small().color(MUTED));
 }else{card().show(ui,|ui|{ui.set_min_height(210.);ui.label(title("Read your headset first",18.));ui.label("The headset supplies its five band frequencies and current gains.");if ui.add_enabled(d.usb_id=="046d:0af7"&&self.pending==0,widgets::primary("Read headset")).clicked(){self.read_device(d);}});}
 ui.add_space(16.);ui.separator();if ui.button("02   Software equalizer  ›").clicked(){self.tab=DeviceTab::SoftwareEq;}widgets::badge(ui,Support::SavedOnly);ui.separator();ui.label("03   Surround sound");widgets::badge(ui,Support::NotBuilt);
 });ui.add_space(14.);card().show(ui,|ui|{ui.vertical(|ui| {ui.set_width(inspector-32.);ui.spacing_mut().slider_width=(inspector-120.).max(80.);
 ui.label(label("SIDETONE"));widgets::badge(ui,presentation::feature_support(d,Feature::Sidetone,&self.readings,&self.editor.snapshot));ui.label(RichText::new("Hear your microphone in the headset.").small().color(MUTED));ui.add_enabled_ui(d.usb_id=="046d:0af7",|ui|{*changed|=ui.add(egui::Slider::new(&mut s.headset.sidetone,0..=100).suffix(" %")).changed();});
 ui.separator();ui.label(label("AUTO-SLEEP"));ui.label(RichText::new("Power down when idle. 0 keeps it on.").small().color(MUTED));ui.add_enabled_ui(d.usb_id=="046d:0af7",|ui|{*changed|=ui.add(egui::Slider::new(&mut s.headset.sleep_minutes,0..=60).suffix(" min")).changed();});
 ui.separator();ui.label(label(format!("LAST READ · {}",self.readings.time_label(&d.id))));if let Some(h)=&live{ui.label(mono(format!("Sidetone  {}",h.sidetone.map(|v|format!("{v}%")).unwrap_or("Unavailable".into())),11.5));ui.label(mono(format!("Sleep     {}",h.sleep_minutes.map(|v|format!("{v} min")).unwrap_or("Unavailable".into())),11.5));ui.label(mono(format!("Battery   {}%",h.battery),11.5));if ui.button("Use live values in draft").clicked(){if let Some(v)=h.sidetone{s.headset.sidetone=v;}if let Some(v)=h.sleep_minutes{s.headset.sleep_minutes=v.min(60);}*changed=true;}}else{ui.label("Not read");}ui.label(RichText::new("A snapshot of the headset, not a continuous sync.").small().color(MUTED));});});});
    }
    pub(super) fn software_eq(
        &mut self,
        ui: &mut egui::Ui,
        s: &mut DeviceSettings,
        changed: &mut bool,
    ) {
        ui.heading("Software equalizer");
        widgets::badge(ui, Support::SavedOnly);
        ui.label(
            RichText::new(
                "Ten bands stored in the profile. Playback processing is not connected yet.",
            )
            .color(MUTED),
        );
        ui.add_space(20.);
        graphs::eq(
            ui,
            &crate::dsp::FREQUENCIES
                .iter()
                .zip(s.eq)
                .map(|(f, g)| (*f as f32, g))
                .collect::<Vec<_>>(),
            260.,
        );
        ui.horizontal_wrapped(|ui| {
            for (i, g) in s.eq.iter_mut().enumerate() {
                ui.push_id(i, |ui| {
                    ui.vertical(|ui| {
                        ui.label(label(format!("{} HZ", crate::dsp::FREQUENCIES[i])));
                        *changed |= ui
                            .add(egui::DragValue::new(g).range(-12.0..=12.0).suffix(" dB"))
                            .changed();
                    });
                });
            }
        });
        if ui.button("Reset curve").clicked() {
            s.eq = [0.; 10];
            *changed = true;
        }
    }
}
