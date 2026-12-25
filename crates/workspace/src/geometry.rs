use super::*;

impl Strip {
    pub(super) fn partition(&self, c: &Column, h: i32, g: i32) -> Vec<i32> {
        let n = c.rows.len() as i32;
        let space = (h - (n + 1) * g).max(n);
        let weight = |id: &Id| {
            i64::from(
                self.adaptive
                    .as_ref()
                    .and_then(|v| v.heights.get(id))
                    .or_else(|| self.heights.get(id))
                    .copied()
                    .unwrap_or(space / n),
            )
        };
        let total: i64 = c.rows.iter().map(weight).sum();
        let mut acc = 0;
        let mut top = 0;
        c.rows
            .iter()
            .map(|id| {
                acc += weight(id);
                let end = (i64::from(space) * acc / total) as i32;
                let size = (end - top).max(1);
                top = end;
                size
            })
            .collect()
    }
}
impl Desktop {
    pub fn expanded(&self, id: Id) -> bool {
        self.strips[self.current].expanded == Some(id)
    }
    /// Commit a native interactive move/resize once Windows releases capture.
    pub fn commit_drag(
        &mut self,
        id: Id,
        start: Rect,
        end: Rect,
        area: Rect,
        gap: i32,
        paged: bool,
    ) {
        let tiles = self.layout_mode(area, gap, paged);
        let s = &mut self.strips[self.current];
        let Some((i, j)) = s.find(id) else { return };
        if start == end {
            return;
        }
        s.expanded = None;
        let [x, _, w, h] = area;
        let g = gap.clamp(0, w.min(h).max(0) / 4);
        let resized = start[2..] != end[2..];
        if !resized {
            if s.adaptive.is_none() && s.cols.len() == 1 {
                s.right = Some(end[0] + end[2] / 2 > x + w / 2);
            } else if let Some(other) = tiles.iter().find(|t| {
                !t.hidden && t.id != id && {
                    let [l, t, w, h] = t.rect;
                    (l..l + w).contains(&(end[0] + end[2] / 2))
                        && (t..t + h).contains(&(end[1] + end[3] / 2))
                }
            }) && let Some((k, row)) = s.find(other.id)
            {
                s.order = Default::default();
                if i == k {
                    s.cols[i].rows.swap(j, row)
                } else {
                    s.cols.swap(i, k)
                }
            }
            return;
        }
        let h = if s.adaptive.is_some() {
            let local = s.resize_adaptive((i, j), start, end, area, g);
            if local == 0 {
                return;
            }
            local
        } else {
            h
        };
        if s.adaptive.is_none() && start[2] != end[2] {
            let usable = (w - 2 * g).max(1);
            let size = end[2].clamp(1, usable);
            s.cols[i].pixels = Some(size);
            s.cols[i].width = ((size + g) * 100 / (usable + g)).clamp(1, 100) as u8;
            if s.cols.len() == 1 && start[0] != end[0] {
                s.right = Some(true);
            }
        }
        let c = &s.cols[i];
        if start[3] != end[3] && !c.tabbed && c.rows.len() > 1 {
            let mut sizes = s.partition(c, h, g);
            let k = if (start[1] != end[1] && j > 0) || j + 1 == sizes.len() {
                j - 1
            } else {
                j + 1
            };
            let sum = sizes[j] + sizes[k];
            let min = 80.min(sum / 2);
            sizes[j] = end[3].clamp(min, sum - min);
            sizes[k] = sum - sizes[j];
            let heights = s
                .adaptive
                .as_mut()
                .map_or(&mut s.heights, |view| &mut view.heights);
            heights.extend(c.rows.iter().copied().zip(sizes));
        }
    }
}

#[test]
fn drag_align_and_expand() {
    let mut d = Desktop::default();
    let a = [10, 40, 1200, 800];
    d.add(1, 50);
    d.command(Action::Right, true);
    let r = d.layout(a, 10)[0].rect;
    assert_eq!(r[0] + r[2], 1200);
    d.commit_drag(1, r, [500, 50, 700, 780], a, 10, false);
    assert_eq!(d.layout(a, 10)[0].rect, [500, 50, 700, 780]);
    d.command(Action::Left, true);
    assert_eq!(d.layout(a, 10)[0].rect[0], 20);
    d.add(2, 33);
    d.focus(1);
    d.command(Action::Consume, false);
    let r = d.layout(a, 10)[0].rect;
    d.commit_drag(1, r, [20, 50, 700, 500], a, 10, false);
    let stack = d.layout(a, 10);
    assert_eq!(stack[0].rect[3], 500);
    assert_eq!(stack[1].rect[3], 270);
    d.command(Action::Maximize, false);
    let tiles = d.layout(a, 10);
    assert_eq!(tiles[0].rect, [20, 50, 1180, 780]);
    assert_eq!(d.layout(a, 0)[0].rect, a);
    assert!(tiles[1].hidden);
    d.command(Action::Maximize, false);
    assert_eq!(d.layout(a, 10), stack);
}
