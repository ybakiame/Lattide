//! One scrollable strip per workspace. Coordinates are physical pixels.
#![forbid(unsafe_code)]
mod geometry;
mod slot;
pub use slot::Slot;
pub type Id = usize;
pub type Rect = [i32; 4];
#[derive(Clone, Debug)]
struct Column {
    rows: Vec<Id>,
    width: u8,
    pixels: Option<i32>,
}
#[derive(Default, Debug)]
struct Strip {
    cols: Vec<Column>,
    order: std::sync::Weak<slot::Order>,
    scroll: i32,
    focus: Option<Id>,
    right: bool,
    expanded: Option<Id>,
    heights: std::collections::HashMap<Id, i32>,
}
#[derive(Default, Debug)]
pub struct Desktop {
    strips: [Strip; 9],
    pub current: usize,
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
    fn add(&mut self, id: Id, width: u8) {
        self.order = Default::default();
        let i = self.position().map_or(self.cols.len(), |(i, _)| i + 1);
        self.cols.insert(
            i,
            Column {
                rows: vec![id],
                width,
                pixels: None,
            },
        );
        self.expanded = None;
        self.focus = Some(id);
    }
    fn remove(&mut self, id: Id) {
        let Some((i, j)) = self.find(id) else { return };
        if self.expanded == Some(id) {
            self.expanded = None;
        }
        self.heights.remove(&id);
        self.cols[i].rows.remove(j);
        if self.cols[i].rows.is_empty() {
            self.cols.remove(i);
        }
        if self.focus == Some(id) {
            self.focus = self
                .cols
                .get(i.min(self.cols.len().saturating_sub(1)))
                .map(|c| c.rows[j.min(c.rows.len() - 1)]);
        }
    }
    fn action(&mut self, a: Action, moving: bool) {
        let Some((i, j)) = self.position() else {
            return;
        };
        if moving || matches!(a, Action::Consume | Action::Expel) {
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
                        self.right = matches!(a, Action::Right)
                    }
                    self.cols.swap(i, n)
                } else {
                    let c = &self.cols[n];
                    self.focus = Some(c.rows[j.min(c.rows.len() - 1)]);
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
                    self.focus = Some(col.rows[n]);
                }
            }
            Action::Width => {
                col.pixels = None;
                col.width = match col.width {
                    0..=32 => 33,
                    33..=49 => 50,
                    50..=66 => 67,
                    67..=99 => 100,
                    _ => 33,
                }
            }
            Action::Consume if i + 1 < count => {
                let next = self.cols[i + 1].rows[0];
                self.remove(next);
                self.cols[i].rows.insert(j + 1, next);
            }
            Action::Expel if col.rows.len() > 1 => {
                let width = col.width;
                col.rows.remove(j);
                self.cols.insert(
                    i + 1,
                    Column {
                        rows: vec![id],
                        width,
                        pixels: None,
                    },
                );
            }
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
        if self.strips.iter().all(|s| s.find(id).is_none()) {
            self.strips[self.current].add(id, width.clamp(20, 100));
        }
    }
    pub fn focus(&mut self, id: Id) {
        for (i, s) in self.strips.iter_mut().enumerate() {
            if s.find(id).is_some() {
                if s.expanded != Some(id) {
                    s.expanded = None;
                }
                s.focus = Some(id);
                self.current = i;
                break;
            }
        }
    }
    pub fn remove(&mut self, id: Id) {
        for s in &mut self.strips {
            s.remove(id)
        }
    }
    pub fn command(&mut self, a: Action, moving: bool) {
        if let Action::Workspace(n) = a {
            if n >= 9 || n == self.current {
                return;
            }
            if moving && let Some(id) = self.focused() {
                let s = &mut self.strips[self.current];
                let w = s.cols[s.position().unwrap().0].width;
                s.remove(id);
                self.strips[n].add(id, w);
            }
            self.current = n;
        } else {
            self.strips[self.current].action(a, moving)
        }
    }
    pub fn set_width(&mut self, width: u8) {
        for s in &mut self.strips {
            for c in &mut s.cols {
                c.pixels = None;
                c.width = width.clamp(20, 100)
            }
        }
    }
    pub fn layout(&mut self, [x, y, w, h]: Rect, gap: i32) -> Vec<Tile> {
        let mut out = vec![];
        let g = gap.clamp(0, w.min(h).max(0) / 4);
        let usable = (w - 2 * g).max(1);
        let width = |c: &Column| {
            c.pixels
                .unwrap_or((usable + g) * i32::from(c.width) / 100 - g)
                .clamp(1, usable)
        };
        for (index, s) in self.strips.iter_mut().enumerate() {
            let mut left = 0;
            for c in &s.cols {
                let right = left + width(c);
                if s.focus.is_some_and(|id| c.rows.contains(&id)) {
                    s.scroll = s.scroll.clamp(right - usable, left);
                }
                left = right + g;
            }
            s.scroll = s.scroll.min((left - g - usable).max(0));
            let mut pos = x + g - s.scroll;
            if s.right && s.cols.len() == 1 {
                pos = x + w - g - width(&s.cols[0]);
            }
            for c in &s.cols {
                let cw = width(c);
                let count = c.rows.len() as i32;
                let gy = g.min((h / (count + 1) - 1).max(0));
                let heights = s.partition(c, h, gy);
                let mut top = y + gy;
                for (&id, height) in c.rows.iter().zip(heights) {
                    let expanded = s.expanded == Some(id);
                    let visible = s.expanded.is_none() || expanded;
                    out.push(Tile {
                        id,
                        rect: if expanded {
                            expanded_rect([x, y, w, h], gap)
                        } else {
                            [pos, top, cw, height]
                        },
                        on_workspace: index == self.current && visible,
                        hidden: index != self.current
                            || !visible
                            || (!expanded && (pos + cw <= x || pos >= x + w)),
                    });
                    top += height + gy;
                }
                pos += cw + g;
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
                _ => d.command(
                    [
                        Left,
                        Right,
                        Up,
                        Down,
                        Consume,
                        Expel,
                        Width,
                        Maximize,
                        Workspace(id % 9),
                    ][(seed >> 8) as usize % 8],
                    seed & 256 != 0,
                ),
            }
            let r = d.layout([-1500, 20, 1400, 850], i % 32);
            let mut ids = std::collections::HashSet::new();
            for t in r {
                assert!(ids.insert(t.id));
                if d.focused() == Some(t.id) {
                    assert!(!t.hidden && t.rect[0] >= -1500 && t.rect[0] + t.rect[2] <= -100)
                }
            }
            assert_eq!(ids.len(), d.counts().iter().sum::<usize>());
        }
    }
}
