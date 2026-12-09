use super::*;
impl App {
    pub(super) fn export_draft_copy(&mut self) {
        let Some(draft) = self.editor.draft.as_ref() else {
            return;
        };
        match crate::recovery::draft_export(draft) {
            Ok(json) => {
                self.json_buffer = json;
                self.json_export = true;
                self.json_draft_copy = true;
                self.json_open = true;
            }
            Err(error) => self.notice = Some((error.to_string(), true)),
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
        let (tx, requests) = std::sync::mpsc::channel();
        let (events, rx) = std::sync::mpsc::channel();
        let mut a = App::new(t.path().into(), tx, rx);
        a.editor.draft = Some(Profile::new("Edited").unwrap());
        a.editor.dirty = true;
        (a, requests, events, t)
    }
    #[test]
    fn draft_export_works_with_stopped_worker_and_preserves_edits() {
        let (mut a, requests, _, _t) = app();
        drop(requests);
        let before = a.editor.draft.clone();
        a.export_draft_copy();
        assert!(a.json_open && a.json_export && a.json_draft_copy);
        let copy: Profile = serde_json::from_str(&a.json_buffer).unwrap();
        assert_ne!(copy.id, before.as_ref().unwrap().id);
        assert_eq!(a.editor.draft, before);
        assert!(a.editor.dirty);
    }
    #[test]
    fn invalid_export_preserves_previous_buffer_and_draft() {
        let (mut a, requests, _, _t) = app();
        a.editor.draft.as_mut().unwrap().name.clear();
        a.json_buffer = "Previous export".into();
        a.export_draft_copy();
        assert_eq!(a.json_buffer, "Previous export");
        assert!(!a.json_open);
        assert!(a.editor.dirty);
        assert!(requests.try_recv().is_err());
        assert!(a.notice.as_ref().unwrap().1);
    }
    #[test]
    fn delayed_saved_export_does_not_replace_a_local_draft_backup() {
        let (mut a, _, events, _t) = app();
        a.export_draft_copy();
        let backup = a.json_buffer.clone();
        events
            .send(worker::Event::Reply {
                request: Some(Request::ExportProfile {
                    id: a.editor.draft.as_ref().unwrap().id,
                }),
                result: Ok(Response::ProfileExport("old saved data".into())),
            })
            .unwrap();
        a.receive();
        assert_eq!(a.json_buffer, backup);
        assert!(a.json_draft_copy);
    }
}
