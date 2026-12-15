//! Character selection edits only the existing microphone profile draft.
use super::*;
use crate::dsp::{VoiceConfig, character::CharacterVoice};

fn choice(
    ui: &mut egui::Ui,
    current: &mut CharacterVoice,
    value: CharacterVoice,
    description: &str,
) {
    let selected = *current == value;
    egui::Frame::new()
        .fill(if selected { RAISED } else { PANEL })
        .stroke(egui::Stroke::new(1., if selected { ACCENT } else { LINE }))
        .corner_radius(12)
        .inner_margin(4)
        .show(ui, |ui| {
            if widgets::row(ui, format!("{}\n{description}", name(value)), selected, 46.).clicked()
            {
                *current = value;
            }
        });
}
fn name(voice: CharacterVoice) -> &'static str {
    match voice {
        CharacterVoice::Off => "Off",
        CharacterVoice::Giant => "Giant",
        CharacterVoice::Chipmunk => "Chipmunk",
        CharacterVoice::Robot => "Robot",
        CharacterVoice::Radio => "Radio",
    }
}

pub(super) fn heading(ui: &mut egui::Ui, applied: Option<CharacterVoice>) {
    ui.label(title("Character voice", 18.));
    if let Some(voice) = applied {
        let label = if voice.is_off() {
            "Character voice is off".to_owned()
        } else {
            format!("{} is applied", name(voice))
        };
        ui.label(RichText::new(label).color(MUTED));
    }
}

pub(super) fn controls(ui: &mut egui::Ui, config: &mut VoiceConfig) -> bool {
    let before = config.character;
    ui.label(
        RichText::new("Choose how you sound. Your microphone cleanup stays in place.").color(MUTED),
    );
    ui.label(
        RichText::new("Pitch changes add about 22 ms of delay.")
            .small()
            .color(MUTED),
    );
    ui.add_space(8.);
    choice(
        ui,
        &mut config.character,
        CharacterVoice::Off,
        "Natural voice, with your existing microphone cleanup",
    );
    ui.add_space(8.);
    ui.columns(2, |columns| {
        choice(
            &mut columns[0],
            &mut config.character,
            CharacterVoice::Giant,
            "Deep voice, seven semitones lower",
        );
        choice(
            &mut columns[1],
            &mut config.character,
            CharacterVoice::Chipmunk,
            "Bright voice, seven semitones higher",
        );
    });
    ui.add_space(8.);
    ui.columns(2, |columns| {
        choice(
            &mut columns[0],
            &mut config.character,
            CharacterVoice::Robot,
            "Metallic voice with a steady robotic tone",
        );
        choice(
            &mut columns[1],
            &mut config.character,
            CharacterVoice::Radio,
            "Narrow voice band with a gritty edge",
        );
    });
    before != config.character
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn saving_a_character_preserves_cleanup_and_only_requests_explicit_restart() {
        let state = tempfile::tempdir().unwrap();
        let (tx, requests) = std::sync::mpsc::channel();
        let (events, rx) = std::sync::mpsc::channel();
        let mut a = App::new(state.path().into(), tx, rx);
        let mut profile = Profile::new("Voice").unwrap();
        profile.revision = 1;
        let mut settings = DeviceSettings::default();
        settings.voice.blue_voice = Some(crate::dsp::bluevoice::presets()[0].settings.clone());
        settings.voice.bypass = true;
        profile.devices.insert("headset".into(), settings);
        a.editor.snapshot.profiles = vec![profile.clone()];
        a.editor.snapshot.voice.phase = "Processing".into();
        a.editor.draft = Some(profile.clone());
        a.editor.selected_device = Some("headset".into());
        a.editor
            .draft
            .as_mut()
            .unwrap()
            .devices
            .get_mut("headset")
            .unwrap()
            .voice
            .character = CharacterVoice::Giant;
        a.editor.dirty = true;
        assert!(requests.try_recv().is_err());
        a.save(&eframe::egui::Context::default());
        let request = requests.try_recv().unwrap();
        let Request::SaveProfile {
            profile: submitted, ..
        } = &request
        else {
            panic!("save")
        };
        let mut expected = profile.devices["headset"].voice.clone();
        expected.character = CharacterVoice::Giant;
        assert_eq!(submitted.devices["headset"].voice, expected);
        let mut saved = submitted.clone();
        saved.revision = 2;
        let mut snapshot = a.editor.snapshot.clone();
        snapshot.profiles = vec![saved];
        snapshot.voice.settings = Some(crate::voice::VoiceSettingsStatus {
            profile_id: submitted.id,
            device_id: "headset".into(),
            revision: profile.revision,
            update_pending: true,
            automatic_source_serial: None,
            selected_source_serial: None,
        });
        events
            .send(worker::Event::Reply {
                request: Some(request),
                result: Ok(Response::Snapshot(Box::new(snapshot))),
            })
            .unwrap();
        a.receive();
        assert!(a.microphone_changes_pending());
        assert!(a.pending_apply.is_empty());
        assert!(!a.editor.dirty);
        assert!(requests.try_recv().is_err());
    }
}
