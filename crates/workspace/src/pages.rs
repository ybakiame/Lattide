//! Pages are views into a single strip, not separate workspaces.
use super::{Center, Column, Desktop, Rect, Strip, policy::Policy};
use std::ops::Range;

pub(super) struct Metrics {
    pub gap: i32,
    pub usable: i32,
}
impl Metrics {
    pub fn new([_, _, w, h]: Rect, gap: i32) -> Self {
        let gap = gap.clamp(0, w.min(h).max(0) / 4);
        Self {
            gap,
            usable: (w - 2 * gap).max(1),
        }
    }
    pub fn percent(&self, width: u8) -> i32 {
        (self.usable + self.gap) * i32::from(width) / 100 - self.gap
    }
    pub fn width(&self, c: &Column) -> i32 {
        c.pixels
            .unwrap_or_else(|| self.percent(c.width))
            .clamp(1, self.usable)
    }
    pub fn scroll(&self, s: &Strip, policy: &Policy) -> i32 {
        let mut x = 0;
        let mut focused = None;
        let mut previous = None;
        for c in &s.cols {
            let right = x + self.width(c);
            if s.focus.is_some_and(|id| c.rows.contains(&id)) {
                focused = Some((x, right));
            }
            if s.previous_col.is_some_and(|id| c.rows.contains(&id)) {
                previous = Some((x, right));
            }
            x = right + self.gap;
        }
        let Some((left, right)) = focused else {
            return 0;
        };
        let center = policy.center == Center::Always
            || (policy.center == Center::OnOverflow
                && previous.is_some_and(|(l, r)| right.max(r) - left.min(l) > self.usable));
        if center {
            return left - (self.usable - (right - left)) / 2;
        }
        s.scroll
            .clamp(right - self.usable, left)
            .clamp(0, (x - self.gap - self.usable).max(0))
    }
    pub fn page(&self, s: &Strip, delta: isize) -> Option<(Range<usize>, i32)> {
        let (focus, _) = s.position()?;
        if s.adaptive.is_some() {
            use super::adaptive::PAGE;
            let first = (focus / PAGE).checked_add_signed(delta)? * PAGE;
            return (first < s.cols.len())
                .then_some((first..(first + PAGE).min(s.cols.len()), s.scroll));
        }
        let mut starts = vec![(0, 0)];
        let mut x = 0;
        let mut start = 0;
        for (i, col) in s.cols.iter().enumerate() {
            let width = self.width(col);
            if x - start + width > self.usable {
                starts.push((i, x));
                start = x;
            }
            x += width + self.gap;
        }
        let current = starts.partition_point(|&(i, _)| i <= focus) - 1;
        let target = current.checked_add_signed(delta)?;
        let &(first, offset) = starts.get(target)?;
        let end = starts.get(target + 1).map_or(s.cols.len(), |p| p.0);
        Some((first..end, offset))
    }
}
impl Desktop {
    pub fn turn_page(&mut self, area: Rect, gap: i32, right: bool) {
        let s = &mut self.strips[self.current];
        let metrics = Metrics::new(area, gap);
        if let Some((range, start)) = metrics.page(s, if right { 1 } else { -1 }) {
            s.expanded = None;
            s.select(range.start, s.cols[range.start].target_row(0));
            s.scroll = start;
            self.record_focus();
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::Action;
    const AREA: Rect = [0, 48, 1920, 1032];
    fn visible(d: &mut Desktop, paged: bool) -> Vec<usize> {
        d.layout_mode(AREA, 6, paged)
            .into_iter()
            .filter(|t| !t.hidden)
            .map(|t| t.id)
            .collect()
    }
    #[test]
    fn auto_page_and_continuous_scroll() {
        let mut d = Desktop::default();
        for i in 1..=3 {
            d.add(i, 50);
        }
        assert_eq!(visible(&mut d, false), [2, 3]);
        assert_eq!(visible(&mut d, true), [3]);
        d.add(4, 50);
        for mode in [false, true] {
            d.turn_page(AREA, 6, false);
            assert_eq!(visible(&mut d, mode), [1, 2]);
            d.turn_page(AREA, 6, true);
            assert_eq!(visible(&mut d, mode), [3, 4]);
        }
        d.focus(1);
        assert_eq!(visible(&mut d, true), [1, 2]);
        assert_eq!(d.counts()[0], 4);
    }
    #[test]
    fn page_counts_stacks_once_and_uses_actual_width() {
        let mut d = Desktop::default();
        for (id, w) in [(1, 67), (2, 50), (3, 33), (4, 100)] {
            d.add(id, w);
        }
        d.focus(1);
        d.command(Action::Consume, false);
        assert_eq!(visible(&mut d, true), [1, 2, 3]);
        d.turn_page(AREA, 6, true);
        assert_eq!(visible(&mut d, true), [4]);
        d.turn_page(AREA, 6, true);
        assert_eq!(d.focused(), Some(4));
    }
}
