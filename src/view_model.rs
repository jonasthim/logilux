use crate::{model::Profile, protocol::Snapshot};
use uuid::Uuid;
pub(crate) fn confirmed_profile_save(submitted: &Profile, snapshot: &Snapshot) -> bool {
    let Some(revision) = submitted.revision.checked_add(1) else {
        return false;
    };
    let mut expected = submitted.clone();
    expected.revision = revision;
    expected.schema_version = crate::model::PROFILE_SCHEMA;
    let mut records = snapshot
        .profiles
        .iter()
        .filter(|saved| saved.id == submitted.id);
    records.next() == Some(&expected) && records.next().is_none()
}
#[derive(Default)]
pub struct EditorState {
    pub snapshot: Snapshot,
    pub draft: Option<Profile>,
    pub dirty: bool,
    pub selected_device: Option<String>,
}
impl EditorState {
    pub fn reconcile(&mut self, snapshot: Snapshot) {
        if !self.dirty {
            self.draft = self
                .draft
                .as_ref()
                .and_then(|draft| snapshot.profiles.iter().find(|p| p.id == draft.id))
                .cloned()
                .or_else(|| {
                    snapshot
                        .selected
                        .and_then(|id| snapshot.profiles.iter().find(|p| p.id == id).cloned())
                })
                .or_else(|| snapshot.profiles.first().cloned());
        }
        self.snapshot = snapshot;
    }
    pub fn acknowledge_save(&mut self, submitted: &Profile, snapshot: Snapshot) -> bool {
        let confirmed = confirmed_profile_save(submitted, &snapshot);
        if confirmed
            && let Some(saved) = snapshot.profiles.iter().find(|p| p.id == submitted.id)
            && let Some(draft) = &mut self.draft
            && draft.id == submitted.id
            && draft.revision == submitted.revision
        {
            if draft == submitted || !self.dirty {
                *draft = saved.clone();
                self.dirty = false;
            } else {
                draft.revision = saved.revision;
            }
        }
        // A save reply must not replace a different or already newer editor.
        self.snapshot = snapshot;
        confirmed
    }
    pub fn acknowledge_created(&mut self, source: Uuid, created: Profile) {
        if !self.dirty && self.draft.as_ref().is_some_and(|p| p.id == source) {
            self.draft = Some(created.clone());
        }
        self.snapshot.profiles.retain(|p| p.id != created.id);
        self.snapshot.profiles.push(created);
    }
    pub fn acknowledge_delete(&mut self, id: Uuid, snapshot: Snapshot) {
        if self.draft.as_ref().is_some_and(|p| p.id == id) {
            self.draft = None;
            self.dirty = false;
        }
        self.reconcile(snapshot);
    }
    pub fn select_profile(&mut self, id: Uuid) {
        self.draft = self.snapshot.profiles.iter().find(|p| p.id == id).cloned();
        self.dirty = false;
    }
    pub fn discard(&mut self) {
        if let Some(id) = self.draft.as_ref().map(|p| p.id) {
            self.select_profile(id);
        }
    }
}
