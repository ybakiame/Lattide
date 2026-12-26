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
        // Freeze rows whose weighted share would violate a native minimum,
        // then repartition the remaining pixels among the other rows. Keep
        // the user's resize weights separate from these temporary limits.
        let mut sizes = vec![0; c.rows.len()];
        let mut available = i64::from(space);
        let mut total: i64 = c.rows.iter().map(weight).sum();
        loop {
            let mut changed = false;
            for (id, size) in c.rows.iter().zip(&mut sizes) {
                if *size != 0 {
                    continue;
                }
                let min = self.minimums.get(id).copied().unwrap_or(1);
                let w = weight(id);
                if available * w < i64::from(min) * total {
                    *size = min;
                    available -= i64::from(min);
                    total -= w;
                    changed = true;
                }
            }
            if !changed {
                break;
            }
        }
        let mut acc = 0;
        let mut top = 0;
        for (id, size) in c.rows.iter().zip(&mut sizes) {
            if *size == 0 {
                acc += weight(id);
                let end = available * acc / total;
                *size = (end - top) as i32;
                top = end;
            }
        }
        sizes
    }
}
impl Desktop {
    /// Refresh only native limits for stacks on this workspace. If a cell
    /// cannot fit even at the minimum sizes, present it as tabs until it can.
    /// Neither this fallback nor the size limits are part of a saved layout.
    pub fn fit_stacks(&mut self, area: Rect, gap: i32, mut minimum: impl FnMut(Id) -> i32) {
        let s = &mut self.strips[self.current];
        s.minimums.clear();
        let metrics = pages::Metrics::new(area, gap);
        for i in 0..s.cols.len() {
            let c = &s.cols[i];
            if c.tabbed || c.rows.len() < 2 {
                s.cols[i].overflow = false;
                continue;
            }
            let h = s
                .adaptive
                .as_ref()
                .map_or(area[3], |v| v.cell(s, i, area, &metrics)[3]);
            let mut need = i64::from(metrics.gap);
            for &id in &c.rows {
                let min = minimum(id).max(1);
                s.minimums.insert(id, min);
                need += i64::from(min) + i64::from(metrics.gap);
            }
            s.cols[i].overflow = need > i64::from(h);
        }
    }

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
        if start[3] != end[3] && !c.uses_tabs() && c.rows.len() > 1 {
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

#[test]
fn saved_keyboard_and_drag_stacks_respect_native_limits_and_gaps() {
    let area = [0, 36, 2560, 1356];
    for source in 0..3 {
        let mut d = Desktop::default();
        for id in 1..=3 {
            d.add(id, 50);
        }
        match source {
            0 => d.restore_group(0, 1, &[1, 2, 3], false),
            1 => {
                d.focus(1);
                d.command(Action::Consume, false);
                d.command(Action::Down, false);
                d.command(Action::Consume, false);
            }
            _ => {
                assert!(d.group_window(2, 1, DropMode::Stack));
                assert!(d.group_window(3, 2, DropMode::Stack));
            }
        }
        d.fit_stacks(area, 15, |id| [600, 249, 115][id - 1]);
        for paged in [false, true] {
            let tiles = d.layout_mode(area, 15, paged);
            let bounds: Vec<_> = tiles.iter().map(|t| (t.id, t.rect[1], t.rect[3])).collect();
            assert_eq!(bounds, [(1, 51, 600), (2, 666, 348), (3, 1029, 348)]);
            assert!(tiles.iter().all(|t| !t.hidden));
        }
        d.fit_stacks(area, 15, |id| [600, 430, 115][id - 1]);
        assert_eq!(
            d.layout(area, 15)
                .iter()
                .map(|t| t.rect[3])
                .collect::<Vec<_>>(),
            [600, 430, 266]
        );
        d.fit_stacks(area, 15, |_| 1);
        assert!(d.layout(area, 15).iter().all(|t| t.rect[3] == 432));
    }
}

#[test]
fn temporary_tabs_resume_tiling_without_losing_order_or_selection() {
    let area = [0, 0, 1200, 1000];
    let mut d = Desktop::default();
    for id in 1..=3 {
        d.add(id, 50);
    }
    d.restore_group(0, 1, &[1, 2, 3], false);
    d.fit_stacks(area, 10, |_| 321);
    assert!(d.snapshot().iter().all(|w| w.tabbed));
    assert!(d.reorder_tab(1, 2));
    d.focus(2);
    let visible: Vec<_> = d
        .layout(area, 10)
        .into_iter()
        .filter(|t| !t.hidden)
        .map(|t| t.id)
        .collect();
    assert_eq!(visible, [2]);
    d.fit_stacks(area, 10, |_| 320);
    assert!(d.snapshot().iter().all(|w| !w.tabbed));
    assert_eq!(d.focused(), Some(2));
    let tiles = d.layout(area, 10);
    assert_eq!(tiles[0].id, 2);
    assert!(tiles.iter().all(|t| !t.hidden && t.rect[3] == 320));
    d.command(Action::ToggleTabs, false);
    d.fit_stacks(area, 10, |_| panic!("explicit tabs need no height queries"));
    assert!(d.snapshot().iter().all(|w| w.tabbed));
}
