use crate::{model::Profile, protocol::Snapshot};
use uuid::Uuid;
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
    pub fn acknowledge_save(&mut self, submitted: &Profile, snapshot: Snapshot) {
        if let Some(saved) = snapshot.profiles.iter().find(|p| p.id == submitted.id)
            && let Some(draft) = &mut self.draft
            && draft.id == submitted.id
            && draft.revision == submitted.revision
        {
            if draft == submitted {
                *draft = saved.clone();
                self.dirty = false;
            } else {
                draft.revision = saved.revision;
            }
        }
        self.reconcile(snapshot);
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
