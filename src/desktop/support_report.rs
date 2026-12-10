use super::*;
impl App {
    pub(super) fn open_support_report(&mut self) {
        self.support_report = Some(crate::support::render_report(
            &self.editor.snapshot,
            self.connected,
        ));
        self.palette_open = false;
    }
    pub(super) fn support_report_dialog(&mut self, ctx: &egui::Context) {
        let Some(report) = self.support_report.clone() else {
            return;
        };
        let mut close = false;
        let mut refresh = false;
        let response=egui::Modal::new(egui::Id::unique("support_report")).show(ctx,|ui| {
            ui.set_width((ctx.content_rect().width()-96.).min(720.));
            ui.heading("Share diagnostics");
            ui.label("Review this JSON before sharing. Profile contents, personal names, local paths and raw diagnostic messages are excluded.");
            ui.label(RichText::new("Snapshot captured when opened or refreshed; disconnected data may be stale.").small().color(MUTED));
            egui::ScrollArea::vertical().max_height((ctx.content_rect().height()-260.).max(120.)).show(ui,|ui| {
                ui.add(egui::TextEdit::multiline(&mut report.as_str()).code_editor().desired_rows(16).desired_width(f32::INFINITY));
            });
            ui.horizontal_wrapped(|ui| {
                if ui.add(widgets::primary("Copy report")).clicked() {ctx.copy_text(report.clone());self.notice=Some(("Diagnostic report copied".into(),false));}
                if ui.button("Refresh report").clicked() {refresh=true;}
                if ui.button("Close").clicked() {close=true;}
            });
        });
        if close || response.should_close() {
            self.support_report = None;
        } else if refresh {
            self.open_support_report();
        }
    }
}
#[cfg(test)]
mod tests {
    use super::super::*;
    fn app() -> (
        App,
        std::sync::mpsc::Receiver<Request>,
        std::sync::mpsc::Sender<worker::Event>,
        tempfile::TempDir,
    ) {
        let t = tempfile::tempdir().unwrap();
        let (tx, rx) = std::sync::mpsc::channel();
        let (events, inbox) = std::sync::mpsc::channel();
        let mut a = App::new(t.path().into(), tx, inbox);
        a.editor.draft = Some(Profile::new("Private draft").unwrap());
        a.editor.dirty = true;
        (a, rx, events, t)
    }
    #[test]
    fn report_preview_is_local_and_never_mutates_editor() {
        let (mut a, rx, _, _t) = app();
        let before = a.editor.draft.clone();
        a.open_support_report();
        assert!(a.support_report.is_some());
        assert!(!a.support_report.as_ref().unwrap().contains("Private draft"));
        assert_eq!(a.editor.draft, before);
        assert!(a.editor.dirty);
        assert!(rx.try_recv().is_err());
    }
    #[test]
    fn background_updates_do_not_change_the_report_being_reviewed() {
        let (mut a, _, events, _t) = app();
        a.open_support_report();
        let before = a.support_report.clone();
        let mut s = a.editor.snapshot.clone();
        s.profiles.push(Profile::new("New profile").unwrap());
        events
            .send(worker::Event::Reply {
                request: None,
                result: Ok(Response::Snapshot(Box::new(s))),
            })
            .unwrap();
        a.receive();
        assert_eq!(a.support_report, before);
        a.open_support_report();
        assert_ne!(a.support_report, before);
    }
    #[test]
    fn preview_and_export_dialogs_block_background_save_shortcuts() {
        let (mut a, rx, _, _t) = app();
        a.open_support_report();
        a.save(&eframe::egui::Context::default());
        assert!(rx.try_recv().is_err());
        a.support_report = None;
        a.json_open = true;
        a.save(&eframe::egui::Context::default());
        assert!(rx.try_recv().is_err());
    }
}
