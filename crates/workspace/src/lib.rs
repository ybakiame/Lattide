//! One scrollable strip per workspace. Coordinates are physical pixels.
#![forbid(unsafe_code)]
mod adaptive;
mod geometry;
mod grouping;
mod handoff;
pub use grouping::{DropMode, DropTarget};
pub use handoff::FocusHandoff;
#[cfg(test)]
mod navigation_tests;
mod pages;
mod policy;
mod session;
mod slot;
pub use session::SavedLayout;
mod tabs;
pub use policy::{Center, Placement, WindowInfo};
pub use slot::Slot;
pub type Id = usize;
pub type Rect = [i32; 4];
#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
struct Column {
    rows: Vec<Id>,
    selected: Id,
    tabbed: bool,
    // Temporary presentation when native minimum heights cannot fit.
    #[serde(skip)]
    overflow: bool,
    width: u8,
    pixels: Option<i32>,
}
impl Column {
    fn new(id: Id, width: u8, tabbed: bool) -> Self {
        Self {
            rows: vec![id],
            selected: id,
            tabbed,
            overflow: false,
            width,
            pixels: None,
        }
    }
    fn remove(&mut self, row: usize) {
        if self.rows.remove(row) == self.selected && !self.rows.is_empty() {
            self.selected = self.rows[row.min(self.rows.len() - 1)];
        }
    }
    fn uses_tabs(&self) -> bool {
        self.tabbed || (self.overflow && self.rows.len() > 1)
    }
    fn target_row(&self, row: usize) -> usize {
        if self.uses_tabs() {
            self.rows
                .iter()
                .position(|&id| id == self.selected)
                .unwrap_or(0)
        } else {
            row.min(self.rows.len() - 1)
        }
    }
}
#[derive(Clone, Default, Debug, serde::Serialize, serde::Deserialize)]
struct Strip {
    cols: Vec<Column>,
    adaptive: Option<adaptive::Adaptive>,
    #[serde(skip)]
    order: std::sync::Weak<slot::Order>,
    scroll: i32,
    focus: Option<Id>,
    previous_col: Option<Id>,
    right: Option<bool>,
    expanded: Option<Id>,
    heights: std::collections::HashMap<Id, i32>,
    #[serde(skip)]
    minimums: std::collections::HashMap<Id, i32>,
}
#[derive(Default, Debug)]
pub struct Desktop {
    strips: [Strip; 9],
    pub current: usize,
    previous_workspace: Option<usize>,
    history: Vec<Id>,
    policy: policy::Policy,
}
#[derive(Clone, Copy, Debug)]
pub enum Action {
    Left,
    Right,
    Up,
    Down,
    Width,
    Maximize,
    Consume,
    Expel,
    Workspace(usize),
    PreviousWorkspace,
    PreviousFocus,
    ToggleTabs,
}
#[derive(Debug, PartialEq)]
pub struct Tile {
    pub id: Id,
    pub rect: Rect,
    pub hidden: bool,
    pub on_workspace: bool,
}
impl Strip {
    fn find(&self, id: Id) -> Option<(usize, usize)> {
        self.cols
            .iter()
            .enumerate()
            .find_map(|(i, c)| c.rows.iter().position(|&w| w == id).map(|j| (i, j)))
    }
    fn position(&self) -> Option<(usize, usize)> {
        self.find(self.focus?)
    }
    fn add(&mut self, id: Id, width: u8, placement: Placement, focus: bool) {
        self.order = Default::default();
        let pos = self.position();
        let (column, row) = match (placement, pos) {
            (Placement::Stack | Placement::Tab, Some((i, j))) => {
                let c = &mut self.cols[i];
                c.rows.insert(j + 1, id);
                c.tabbed = placement == Placement::Tab;
                (i, j + 1)
            }
            _ => {
                let i = match placement {
                    Placement::First => 0,
                    Placement::Last => self.cols.len(),
                    Placement::Left => pos.map_or(0, |(i, _)| i),
                    _ => pos.map_or(self.cols.len(), |(i, _)| i + 1),
                };
                self.cols
                    .insert(i, Column::new(id, width, placement == Placement::Tab));
                (i, 0)
            }
        };
        if focus || self.focus.is_none() {
            self.select(column, row);
        }
    }
    fn remove(&mut self, id: Id) {
        let Some((i, j)) = self.find(id) else { return };
        if self.expanded == Some(id) {
            self.expanded = None;
        }
        self.heights.remove(&id);
        self.minimums.remove(&id);
        if let Some(state) = &mut self.adaptive {
            state.heights.remove(&id);
        }
        if self.previous_col == Some(id) {
            self.previous_col = None;
        }
        self.cols[i].remove(j);
        if self.cols[i].rows.is_empty() {
            self.cols.remove(i);
        }
        if self.focus == Some(id) {
            self.focus = None;
            if !self.cols.is_empty() {
                let column = i.min(self.cols.len() - 1);
                self.select(column, self.cols[column].target_row(j));
            }
        }
    }
    fn action(&mut self, a: Action, moving: bool, policy: &policy::Policy) {
        let Some((i, j)) = self.position() else {
            return;
        };
        if moving || matches!(a, Action::Consume) {
            self.order = Default::default();
        }
        let count = self.cols.len();
        let col = &mut self.cols[i];
        let id = col.rows[j];
        if matches!(a, Action::Maximize) {
            self.expanded = (self.expanded != Some(id)).then_some(id);
            return;
        }
        self.expanded = None;
        match a {
            Action::Left | Action::Right => {
                let n = if matches!(a, Action::Left) {
                    i.saturating_sub(1)
                } else {
                    (i + 1).min(self.cols.len() - 1)
                };
                if moving {
                    if count == 1 {
                        self.right = Some(matches!(a, Action::Right))
                    }
                    self.cols.swap(i, n)
                } else {
                    self.select(n, self.cols[n].target_row(j));
                }
            }
            Action::Up | Action::Down => {
                let n = if matches!(a, Action::Up) {
                    j.saturating_sub(1)
                } else {
                    (j + 1).min(col.rows.len() - 1)
                };
                if moving {
                    col.rows.swap(j, n)
                } else {
                    self.select(i, n);
                }
            }
            Action::Width => {
                if let Some(view) = &mut self.adaptive {
                    let first = i / adaptive::PAGE * adaptive::PAGE;
                    view.cycle(first, self.cols[first].width, policy);
                } else {
                    col.pixels = None;
                    col.width = policy.next_width(col.width);
                }
            }
            Action::ToggleTabs => col.tabbed = !col.tabbed,
            Action::Consume if i + 1 < count => {
                let next = self.cols[i + 1].rows[0];
                self.remove(next);
                self.cols[i].rows.insert(j + 1, next);
            }
            Action::Expel if col.rows.len() > 1 => self.expel(i, j),
            _ => {}
        }
    }
}
impl Desktop {
    pub fn focused(&self) -> Option<Id> {
        self.strips[self.current].focus
    }
    pub fn counts(&self) -> [usize; 9] {
        std::array::from_fn(|i| self.strips[i].cols.iter().map(|c| c.rows.len()).sum())
    }
    pub fn add(&mut self, id: Id, width: u8) {
        self.add_at(id, width, self.current, Placement::Right, true);
    }
    pub fn focus(&mut self, id: Id) {
        for (i, s) in self.strips.iter_mut().enumerate() {
            if let Some((column, row)) = s.find(id) {
                s.select(column, row);
                self.switch_to(i);
                self.record_focus();
                break;
            }
        }
    }
    pub fn remove(&mut self, id: Id) {
        for s in &mut self.strips {
            s.remove(id)
        }
        self.forget_focus(id);
    }
    pub fn command(&mut self, a: Action, moving: bool) {
        match a {
            Action::Workspace(n) => {
                if n >= self.strips.len() || n == self.current {
                    return;
                }
                if moving && let Some(id) = self.focused() {
                    let s = &mut self.strips[self.current];
                    let w = s.cols[s.position().unwrap().0].width;
                    s.remove(id);
                    self.strips[n].add(id, w, Placement::Right, true);
                }
                self.switch_to(n);
            }
            Action::PreviousWorkspace => {
                if let Some(n) = self.previous_workspace {
                    self.switch_to(n);
                }
            }
            Action::PreviousFocus => {
                if let Some(&id) = self
                    .history
                    .iter()
                    .rev()
                    .find(|&&id| self.focused() != Some(id))
                {
                    self.focus(id);
                }
            }
            _ => self.strips[self.current].action(a, moving, &self.policy),
        }
        self.record_focus();
    }
    /// Change only the focused column. None rejects a missing target or invalid width.
    pub fn set_focused_width(&mut self, width: u8) -> Option<bool> {
        if !(20..=100).contains(&width) {
            return None;
        }
        let strip = &mut self.strips[self.current];
        let (i, _) = strip.position()?;
        if strip.column_width(i) == width {
            return Some(false);
        }
        strip.expanded = None;
        if let Some(page) = &mut strip.adaptive {
            page.set_width(i, width);
        } else {
            let col = &mut strip.cols[i];
            col.pixels = None;
            col.width = width;
        }
        Some(true)
    }
    pub fn set_width(&mut self, width: u8) {
        for s in &mut self.strips {
            for c in &mut s.cols {
                c.pixels = None;
                c.width = width.clamp(20, 100)
            }
        }
    }
    pub fn layout(&mut self, area: Rect, gap: i32) -> Vec<Tile> {
        self.layout_mode(area, gap, false)
    }
    pub fn layout_mode(&mut self, [x, y, w, h]: Rect, gap: i32, paged: bool) -> Vec<Tile> {
        let mut out = vec![];
        let area = [x, y, w, h];
        let metrics = pages::Metrics::new(area, gap);
        let g = metrics.gap;
        for (index, s) in self.strips.iter_mut().enumerate() {
            let page = (paged || s.adaptive.is_some())
                .then(|| metrics.page(s, 0))
                .flatten();
            s.scroll = if let Some((_, start)) = &page {
                *start
            } else {
                metrics.scroll(s, &self.policy)
            };
            if s.adaptive.is_none() && s.cols.len() == 1 {
                let spare = metrics.usable - metrics.width(&s.cols[0]);
                s.scroll = match s.right {
                    Some(true) => -spare,
                    Some(false) => 0,
                    None if self.policy.center_single || self.policy.center == Center::Always => {
                        -spare / 2
                    }
                    None => 0,
                };
            }
            let mut next = x + g - s.scroll;
            for (column, c) in s.cols.iter().enumerate() {
                let [pos, y, cw, h] = if let Some(view) = &s.adaptive {
                    view.cell(s, column, [x, y, w, h], &metrics)
                } else {
                    [next, y, metrics.width(c), h]
                };
                let count = c.rows.len() as i32;
                let gy = g.min((h / (count + 1) - 1).max(0));
                let heights = (!c.uses_tabs()).then(|| s.partition(c, h, gy));
                let mut top = y + gy;
                for (row, &id) in c.rows.iter().enumerate() {
                    let rect = if let Some(heights) = &heights {
                        let rect = [pos, top, cw, heights[row]];
                        top += heights[row] + gy;
                        rect
                    } else {
                        [pos, y + g, cw, (h - 2 * g).max(1)]
                    };
                    let expanded = s.expanded == Some(id);
                    let visible = (!c.uses_tabs() || id == c.selected)
                        && (s.expanded.is_none() || expanded)
                        && page
                            .as_ref()
                            .is_none_or(|(range, _)| range.contains(&column));
                    out.push(Tile {
                        id,
                        rect: if expanded {
                            expanded_rect(area, gap)
                        } else {
                            rect
                        },
                        on_workspace: index == self.current && visible,
                        hidden: index != self.current
                            || !visible
                            || (!expanded && (pos + cw <= x || pos >= x + w)),
                    });
                }
                next += cw + g;
            }
        }
        out
    }
}
pub fn expanded_rect([x, y, w, h]: Rect, gap: i32) -> Rect {
    let g = gap.clamp(0, w.min(h).max(0) / 4);
    [x + g, y + g, (w - 2 * g).max(1), (h - 2 * g).max(1)]
}

#[cfg(test)]
mod tests {
    use super::{Action::*, *};
    #[test]
    fn scroll_and_stack() {
        let mut d = Desktop::default();
        for i in 1..=3 {
            d.add(i, 50)
        }
        let area = [0, 0, 1010, 810];
        let r = d.layout(area, 10);
        assert!(r[0].hidden);
        assert_eq!(r[2].rect, [510, 10, 490, 790]);
        d.command(Left, false);
        d.command(Consume, false);
        let r = d.layout(area, 10);
        assert_eq!(r[2].rect, [510, 410, 490, 390]);
        d.command(Down, false);
        assert_eq!(d.focused(), Some(3));
        d.command(Up, true);
        d.command(Expel, false);
        d.command(Left, true);
        assert_eq!(d.layout(area, 10)[1].id, 3);
    }
    #[test]
    fn invariants() {
        let mut d = Desktop::default();
        let mut seed = 7u32;
        for i in 0..3000 {
            seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
            let id = (seed % 40) as usize;
            match seed >> 29 {
                0 => d.add(id, 50),
                1 => d.remove(id),
                2 => d.focus(id),
                3 => d.turn_page([-1500, 20, 1400, 850], i % 32, seed & 1 != 0),
                _ => {
                    let actions = [
                        Left,
                        Right,
                        Up,
                        Down,
                        Consume,
                        Expel,
                        Width,
                        Maximize,
                        Workspace(id % 9),
                        PreviousWorkspace,
                        PreviousFocus,
                        ToggleTabs,
                    ];
                    d.command(
                        actions[(seed >> 8) as usize % actions.len()],
                        seed & 128 != 0,
                    );
                }
            }
            let r = d.layout_mode([-1500, 20, 1400, 850], i % 32, seed & 16 != 0);
            for s in &d.strips {
                assert_eq!(s.focus.is_some(), !s.cols.is_empty());
                for c in &s.cols {
                    assert!(c.rows.contains(&c.selected));
                }
            }
            let mut ids = std::collections::HashSet::new();
            for t in r {
                assert!(ids.insert(t.id));
                if d.focused() == Some(t.id) {
                    assert!(!t.hidden && t.rect[0] >= -1500 && t.rect[0] + t.rect[2] <= -100)
                }
            }
            assert_eq!(ids.len(), d.counts().iter().sum::<usize>());
            assert!(d.history.iter().all(|id| ids.contains(id)));
        }
    }
}
