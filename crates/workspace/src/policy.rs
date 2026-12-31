//! Window placement and user-configurable navigation policy.
use super::{Desktop, Id, Strip};

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum Center {
    #[default]
    Never,
    OnOverflow,
    Always,
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub enum Placement {
    #[default]
    Right,
    Left,
    First,
    Last,
    Stack,
    Tab,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WindowInfo {
    pub id: Id,
    pub workspace: usize,
    pub column: usize,
    pub row: usize,
    pub rows: usize,
    pub tabbed: bool,
    /// Selected row of the column, including inactive columns.
    pub selected: bool,
    /// The workspace's own focused row, even for a background workspace.
    pub focused: bool,
    pub expanded: bool,
    pub width: u8,
}

#[derive(Default, Debug)]
pub(super) struct Policy {
    pub center: Center,
    pub center_single: bool,
    presets: Vec<u8>,
}
impl Policy {
    pub fn next_width(&self, width: u8) -> u8 {
        let presets = if self.presets.is_empty() {
            &[33, 50, 67, 100][..]
        } else {
            self.presets.as_slice()
        };
        if let Some(index) = presets.iter().position(|&w| w == width) {
            return presets[(index + 1) % presets.len()];
        }
        presets
            .iter()
            .copied()
            .find(|&w| w > width)
            .unwrap_or(presets[0])
    }
}

impl Desktop {
    /// Re-applying an unchanged configuration does not reset the scroll position.
    pub fn configure(&mut self, center: Center, center_single: bool, presets: &[u8]) {
        if self.policy.center != center || self.policy.center_single != center_single {
            self.policy.center = center;
            self.policy.center_single = center_single;
            for s in &mut self.strips {
                s.right = None;
            }
        }
        if self.policy.presets != presets {
            self.policy.presets.clear();
            self.policy
                .presets
                .extend(presets.iter().copied().filter(|w| (20..=100).contains(w)));
        }
    }

    /// Inserting a background window never switches workspaces or collapses an expanded tile.
    pub fn add_at(
        &mut self,
        id: Id,
        width: u8,
        workspace: usize,
        placement: Placement,
        focus: bool,
    ) {
        if workspace >= self.strips.len() || self.strips.iter().any(|s| s.find(id).is_some()) {
            return;
        }
        self.strips[workspace].add(id, width.clamp(20, 100), placement, focus);
        if focus {
            self.switch_to(workspace);
        }
        self.record_focus();
    }

    pub fn workspace_of(&self, id: Id) -> Option<usize> {
        self.strips
            .iter()
            .position(|strip| strip.find(id).is_some())
    }

    pub fn snapshot(&self) -> Vec<WindowInfo> {
        let mut out = Vec::new();
        for (workspace, s) in self.strips.iter().enumerate() {
            for (column, c) in s.cols.iter().enumerate() {
                for (row, &id) in c.rows.iter().enumerate() {
                    out.push(WindowInfo {
                        id,
                        workspace,
                        column,
                        row,
                        rows: c.rows.len(),
                        tabbed: c.uses_tabs(),
                        selected: id == c.selected,
                        focused: s.focus == Some(id),
                        expanded: s.expanded == Some(id),
                        width: s.column_width(column),
                    });
                }
            }
        }
        out
    }

    pub(super) fn switch_to(&mut self, workspace: usize) {
        if self.current != workspace {
            self.previous_workspace = Some(self.current);
            self.current = workspace;
        }
    }

    pub(super) fn record_focus(&mut self) {
        if let Some(id) = self.focused()
            && self.history.last() != Some(&id)
        {
            self.history.retain(|&i| i != id);
            self.history.push(id);
        }
    }
    pub(super) fn forget_focus(&mut self, id: Id) {
        self.history.retain(|&i| i != id);
        self.record_focus();
    }
}

impl Strip {
    pub(super) fn select(&mut self, column: usize, row: usize) {
        let c = &mut self.cols[column];
        let id = c.rows[row];
        if self.focus.is_some_and(|old| !c.rows.contains(&old)) {
            self.previous_col = self.focus;
        }
        if self.expanded != Some(id) {
            self.expanded = None;
        }
        c.selected = id;
        self.focus = Some(id);
    }
}
