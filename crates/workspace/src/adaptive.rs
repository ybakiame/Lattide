//! Three-column pages projected onto the strip without changing column membership.
use super::{Desktop, Id, Rect, Strip, pages::Metrics, policy::Policy};
use std::collections::HashMap;

#[derive(Clone, Default, Debug, serde::Serialize, serde::Deserialize)]
pub(super) struct Adaptive {
    pages: HashMap<usize, Split>,
    pub heights: HashMap<Id, i32>,
}

#[derive(Clone, Default, Debug, serde::Serialize, serde::Deserialize)]
struct Split {
    width: Option<SplitWidth>,
    upper: Option<i32>,
}

// Preserve the requested preset on the side it belongs to. The opposite
// side still needs its minimum space, even with a 100% preset.
#[derive(Clone, Copy, Debug, serde::Serialize, serde::Deserialize)]
enum SplitWidth {
    Left(u8),
    Right(u8),
    Drag { pixels: i32, percent: u8 },
}

impl SplitWidth {
    fn percent(self, left: bool) -> u8 {
        match self {
            Self::Left(w) if left => w,
            Self::Right(w) if !left => w,
            Self::Left(w) | Self::Right(w) => 100 - w.clamp(25, 75),
            Self::Drag { percent, .. } => {
                if left {
                    percent
                } else {
                    100 - percent
                }
            }
        }
    }
}

impl Desktop {
    /// Enable smart fill only on the active workspace. Reapplying the same
    /// value preserves temporary splits while leaving the strip untouched.
    pub fn set_adaptive(&mut self, enabled: bool) {
        let state = &mut self.strips[self.current].adaptive;
        if enabled {
            state.get_or_insert_with(Adaptive::default);
        } else {
            *state = None;
        }
    }
}

pub(super) const PAGE: usize = 3;

fn split(request: i32, available: i32) -> i32 {
    let min = (available / 4).max(1);
    request.clamp(min, (available - min).max(min))
}

impl Adaptive {
    // Both cells on the right share the complement of the left split.
    pub fn set_width(&mut self, index: usize, width: u8) {
        let first = index / PAGE * PAGE;
        let split = self.pages.entry(first).or_default();
        split.width = Some(if index == first {
            SplitWidth::Left(width)
        } else {
            SplitWidth::Right(width)
        });
    }

    pub fn cycle(&mut self, first: usize, width: u8, policy: &Policy) {
        let split = self.pages.entry(first).or_default();
        let current = match split.width {
            None | Some(SplitWidth::Drag { .. }) => width,
            Some(w) => w.percent(true),
        };
        split.width = Some(SplitWidth::Left(policy.next_width(current)));
    }

    /// X and width are the actual cell. Y and height include the two outer
    /// gaps expected by the same row partitioner as a regular strip column.
    pub fn cell(&self, s: &Strip, index: usize, area: Rect, m: &Metrics) -> Rect {
        let first = index / PAGE * PAGE;
        let count = (s.cols.len() - first).min(PAGE);
        let [x, y, _, h] = area;
        let g = m.gap;
        if count == 1 {
            return [x + g, y, m.usable, h];
        }
        let settings = self.pages.get(&first);
        let request = match settings.and_then(|p| p.width) {
            None => m.width(&s.cols[first]),
            Some(SplitWidth::Drag { pixels, .. }) => pixels,
            Some(SplitWidth::Left(w)) => m.percent(w),
            Some(SplitWidth::Right(w)) => m.usable - g - m.percent(w),
        };
        let left = split(request, m.usable - g);
        if index == first {
            return [x + g, y, left, h];
        }
        let right = (m.usable - g - left).max(1);
        let x = x + 2 * g + left;
        if count == 2 {
            return [x, y, right, h];
        }
        let available = h - 3 * g;
        let top = split(
            settings.and_then(|p| p.upper).unwrap_or(available / 2),
            available,
        );
        if index == first + 1 {
            [x, y, right, top + 2 * g]
        } else {
            [x, y + top + g, right, (available - top).max(1) + 2 * g]
        }
    }
}
impl Strip {
    pub(super) fn column_width(&self, index: usize) -> u8 {
        let Some(page) = &self.adaptive else {
            return self.cols[index].width;
        };
        let first = index / PAGE * PAGE;
        page.pages
            .get(&first)
            .and_then(|s| s.width)
            .unwrap_or(SplitWidth::Left(self.cols[first].width))
            .percent(index == first)
    }

    /// Return the local partition height when an internal stack boundary
    /// still needs resizing. All adaptive measurements expire on mode exit.
    pub(super) fn resize_adaptive(
        &mut self,
        index: (usize, usize),
        start: Rect,
        end: Rect,
        area: Rect,
        g: i32,
    ) -> i32 {
        let (i, j) = index;
        let first = i / PAGE * PAGE;
        let count = (self.cols.len() - first).min(PAGE);
        let m = Metrics::new(area, g);
        let local = self.adaptive.as_ref().unwrap().cell(self, i, area, &m)[3];
        if count == 1 {
            return local;
        }
        let p = self
            .adaptive
            .as_mut()
            .unwrap()
            .pages
            .entry(first)
            .or_default();
        if start[2] != end[2] {
            let w = if i == first {
                end[2]
            } else {
                m.usable - g - end[2]
            };
            let left = split(w, m.usable - g);
            let percent = ((left + g) * 100 / (m.usable + g)).clamp(25, 75) as u8;
            p.width = Some(SplitWidth::Drag { pixels: w, percent });
        }
        if count == 3 && start[3] != end[3] {
            let c = &self.cols[i];
            if i == first + 1 && (c.uses_tabs() || j + 1 == c.rows.len()) && start[1] == end[1] {
                p.upper = Some(end[1] + end[3] - area[1] - g);
                return 0;
            }
            if i == first + 2
                && (c.uses_tabs() || j == 0)
                && (start[1] != end[1] || c.rows.len() == 1)
            {
                p.upper = Some(if start[1] == end[1] {
                    area[3] - 3 * g - end[3]
                } else {
                    end[1] - area[1] - 2 * g
                });
                return 0;
            }
        }
        local
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Action::*, Placement};
    const AREA: Rect = [-100, 40, 1010, 810];
    fn shown(d: &mut Desktop) -> Vec<Id> {
        d.layout(AREA, 10)
            .into_iter()
            .filter(|t| !t.hidden)
            .map(|t| t.id)
            .collect()
    }

    #[test]
    fn adaptive_traversal_and_workspace_isolation() {
        let mut d = Desktop::default();
        d.set_adaptive(true);
        d.add(1, 67);
        assert_eq!(d.layout(AREA, 10)[0].rect, [-90, 50, 990, 790]);
        d.add(2, 50);
        let pair = d.layout(AREA, 10);
        assert_eq!(pair[0].rect, [-90, 50, 660, 790]);
        assert_eq!(pair[1].rect, [580, 50, 320, 790]);
        d.add(3, 50);
        let page = d.layout(AREA, 10);
        assert_eq!(page[1].rect, [580, 50, 320, 390]);
        assert_eq!(page[2].rect, [580, 450, 320, 390]);
        for id in 4..=7 {
            d.add(id, 50)
        }
        assert_eq!(shown(&mut d), [7]);
        d.turn_page(AREA, 10, false);
        assert_eq!(shown(&mut d), [4, 5, 6]);
        d.command(Left, false);
        assert_eq!(shown(&mut d), [1, 2, 3]);
        d.command(Right, false);
        assert_eq!(d.focused(), Some(4));
        d.turn_page(AREA, 10, true);
        assert_eq!(d.focused(), Some(7));
        d.command(Workspace(2), false);
        d.add(8, 50);
        assert_eq!(d.layout(AREA, 10)[7].rect, [-90, 50, 490, 790]);
        d.command(PreviousWorkspace, false);
        assert_eq!(shown(&mut d), [7]);
    }

    #[test]
    fn temporary_splits_do_not_modify_columns_or_scroll() {
        let mut d = Desktop::default();
        for i in 1..=3 {
            d.add(i, 50);
        }
        let strip = d.layout(AREA, 10);
        let model = d.snapshot();
        d.set_adaptive(true);
        let top = d.layout(AREA, 10)[1].rect;
        d.commit_drag(2, top, [310, 50, 590, 490], AREA, 10, false);
        d.set_adaptive(true);
        let page = d.layout(AREA, 10);
        assert_eq!(
            d.snapshot().iter().map(|w| w.width).collect::<Vec<_>>(),
            [40, 60, 60]
        );
        assert_eq!(page[0].rect, [-90, 50, 390, 790]);
        assert_eq!(page[1].rect, [310, 50, 590, 490]);
        assert_eq!(page[2].rect, [310, 550, 590, 290]);
        d.command(Maximize, false);
        assert_eq!(d.layout(AREA, 10)[2].rect, [-90, 50, 990, 790]);
        assert_eq!(shown(&mut d), [3]);
        d.command(Maximize, false);
        assert_eq!(d.layout(AREA, 10), page);
        d.command(Width, false);
        assert_ne!(d.layout(AREA, 10)[0].rect, page[0].rect);
        d.set_adaptive(false);
        assert_eq!(d.snapshot(), model);
        assert_eq!(d.layout(AREA, 10), strip);
    }

    #[test]
    fn stacked_and_tabbed_cells_fit_within_their_regions() {
        let mut d = Desktop::default();
        d.add(1, 100);
        d.add(2, 50);
        d.add_at(3, 50, 0, Placement::Stack, true);
        d.add(4, 50);
        d.add_at(5, 50, 0, Placement::Tab, true);
        let old = d.layout(AREA, 10);
        d.set_adaptive(true);
        assert_eq!(shown(&mut d), [1, 2, 3, 5]);
        let r = d.layout(AREA, 10);
        assert_eq!(r[1].rect[1] + r[1].rect[3] + 10, r[2].rect[1]);
        assert_eq!(r[2].rect[1] + r[2].rect[3] + 10, r[4].rect[1]);
        assert_eq!(r[4].rect[3], 390);
        let mut end = r[1].rect;
        end[3] += 30;
        d.commit_drag(2, r[1].rect, end, AREA, 10, false);
        assert_eq!(d.layout(AREA, 10)[1].rect, end);
        d.command(Up, false);
        assert_eq!(shown(&mut d), [1, 2, 3, 4]);
        d.command(Down, false);
        d.set_adaptive(false);
        assert_eq!(d.layout(AREA, 10), old);
    }
}
