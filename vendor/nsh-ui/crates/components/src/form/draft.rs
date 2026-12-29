//! An in-memory, single-flight editor. The host validates, persists and
//! supplies the acknowledged document. Never treat dispatch as success.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SaveState {
    Idle,
    Saving,
    Saved,
    Failed,
}

/// Compare typed values with the last acknowledged snapshot, including
/// explicit overrides that happen to equal the current inherited value.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Draft<T> {
    saved: T,
    values: T,
    state: SaveState,
}

impl<T: Clone + PartialEq> Draft<T> {
    pub fn new(saved: T) -> Self {
        Self {
            values: saved.clone(),
            saved,
            state: SaveState::Idle,
        }
    }
    pub fn values(&self) -> &T {
        &self.values
    }
    pub fn saved(&self) -> &T {
        &self.saved
    }
    pub fn state(&self) -> SaveState {
        self.state
    }
    pub fn dirty(&self) -> bool {
        self.values != self.saved
    }
    pub fn edit(&mut self, change: impl FnOnce(&mut T)) {
        if self.state != SaveState::Saving {
            change(&mut self.values);
            self.state = SaveState::Idle;
        }
    }
    /// Call only after the host has confirmed discard, where necessary.
    pub fn discard(&mut self) {
        if self.state != SaveState::Saving {
            self.values.clone_from(&self.saved);
            self.state = SaveState::Idle;
        }
    }
    /// Call after validation. The returned snapshot stays locked until finish.
    pub fn begin_save(&mut self) -> Option<T> {
        if !self.dirty() || self.state == SaveState::Saving {
            return None;
        }
        self.state = SaveState::Saving;
        Some(self.values.clone())
    }
    /// Pass the acknowledged values (possibly normalized) or None on failure.
    pub fn finish_save(&mut self, acknowledged: Option<T>) {
        if self.state != SaveState::Saving {
            return;
        }
        if let Some(value) = acknowledged {
            self.saved = value;
            self.values.clone_from(&self.saved);
            self.state = SaveState::Saved;
        } else {
            self.state = SaveState::Failed;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_an_acknowledgement_moves_the_baseline() {
        let mut draft = Draft::new(None);
        assert_eq!(draft.begin_save(), None);
        draft.edit(|v| *v = Some(6));
        assert_eq!(draft.begin_save(), Some(Some(6)));
        draft.discard();
        draft.edit(|v| *v = Some(10));
        assert_eq!(draft.begin_save(), None);
        draft.finish_save(None);
        assert_eq!(*draft.saved(), None);
        assert_eq!(draft.begin_save(), Some(Some(6)));
        draft.finish_save(Some(Some(12)));
        draft.finish_save(None);
        assert_eq!(draft.state(), SaveState::Saved);
        draft.edit(|v| *v = None);
        draft.discard();
        assert_eq!(*draft.values(), Some(12));
        assert!(!draft.dirty());
    }
}
