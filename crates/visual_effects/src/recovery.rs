// Keep original state until the backend confirms rollback or the window dies.
use std::collections::BTreeMap;
#[derive(Default)]
pub struct Journal<S>(BTreeMap<usize, S>);
impl<S> Journal<S> {
    pub fn record(&mut self, id: usize, state: S) {
        self.0.entry(id).or_insert(state);
    }
    pub fn forget(&mut self, id: usize) {
        self.0.remove(&id);
    }
    pub fn restore(&mut self, mut restore: impl FnMut(usize, &S) -> bool) -> usize {
        self.0.retain(|id, state| !restore(*id, state));
        self.0.len()
    }
}
