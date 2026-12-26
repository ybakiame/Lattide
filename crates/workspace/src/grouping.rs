//! Explicit pointer grouping. Plain moves still go through commit_drag.
use super::*;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DropMode {
    Stack,
    Tabs,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DropTarget {
    pub id: Id,
    pub rect: Rect,
}

impl Desktop {
    /// Use the cursor, not the moving window's centre. The source can cover
    /// the destination, so hit-test layout tiles rather than native z-order.
    pub fn drop_target(
        &mut self,
        source: Id,
        [x, y]: [i32; 2],
        area: Rect,
        gap: i32,
        paged: bool,
    ) -> Option<DropTarget> {
        let s = &self.strips[self.current];
        let from = s.find(source)?.0;
        if s.expanded.is_some()
            || !(area[0]..area[0] + area[2]).contains(&x)
            || !(area[1]..area[1] + area[3]).contains(&y)
        {
            return None;
        }
        let tiles = self.layout_mode(area, gap, paged);
        if !tiles.iter().any(|t| t.id == source && !t.hidden) {
            return None;
        }
        let tile = tiles.iter().find(|tile| {
            let [l, t, w, h] = tile.rect;
            !tile.hidden && (l..l + w).contains(&x) && (t..t + h).contains(&y)
        })?;
        let s = &self.strips[self.current];
        // A partially visible neighbour must show its hint inside the viewport.
        let [l, t, w, h] = tile.rect;
        let left = l.max(area[0]);
        let right = (l + w).min(area[0] + area[2]);
        (s.find(tile.id)?.0 != from).then_some(DropTarget {
            id: tile.id,
            rect: [left, t, right - left, h],
        })
    }

    /// Insert just the dragged row after the target. Keep the destination's
    /// width and the order and selection of unrelated columns.
    pub fn group_window(&mut self, source: Id, target: Id, mode: DropMode) -> bool {
        let s = &mut self.strips[self.current];
        let (Some((i, _)), Some((k, row))) = (s.find(source), s.find(target)) else {
            return false;
        };
        if i == k
            || s.expanded.is_some()
            || (s.cols[i].uses_tabs() && s.cols[i].selected != source)
            || (s.cols[k].uses_tabs() && s.cols[k].selected != target)
        {
            return false;
        }
        s.order = Default::default();
        s.remove(source);
        let dest = s.find(target).unwrap().0;
        let col = &mut s.cols[dest];
        col.rows.insert(row + 1, source);
        col.tabbed = mode == DropMode::Tabs;
        s.select(dest, row + 1);
        self.record_focus();
        true
    }
}

impl Desktop {
    /// A former auto-tab group with one surviving tile should look like
    /// an ordinary column, even with the single-tab strip enabled.
    pub fn clear_solo_tab(&mut self, workspace: usize, id: Id) {
        if let Some(s) = self.strips.get_mut(workspace)
            && let Some((i, _)) = s.find(id)
            && s.cols[i].rows.len() == 1
        {
            s.cols[i].tabbed = false;
        }
    }

    /// Reuse the anchor's position and width. Never change the active
    /// workspace or pull unrelated neighbours into the saved column.
    pub fn restore_group(&mut self, workspace: usize, anchor: Id, rows: &[Id], tabbed: bool) {
        let Some(s) = self.strips.get_mut(workspace) else {
            return;
        };
        if rows.len() < 2
            || !rows.contains(&anchor)
            || rows
                .iter()
                .enumerate()
                .any(|(i, &id)| rows[..i].contains(&id) || s.find(id).is_none())
        {
            return;
        }
        let (index, _) = s.find(anchor).unwrap();
        let col = &s.cols[index];
        if col.rows == rows && col.tabbed == tabbed {
            return;
        }
        let selected = s
            .focus
            .filter(|id| rows.contains(id))
            .or_else(|| rows.contains(&col.selected).then_some(col.selected))
            .unwrap_or(anchor);
        let group = Column {
            rows: rows.to_vec(),
            selected,
            tabbed,
            overflow: false,
            width: col.width,
            pixels: col.pixels,
        };
        s.order = Default::default();
        // Retain the old column indices until the insertion is complete.
        for &id in rows {
            let (i, j) = s.find(id).unwrap();
            s.cols[i].remove(j);
            s.heights.remove(&id);
            if let Some(view) = &mut s.adaptive {
                view.heights.remove(&id);
            }
        }
        s.cols.insert(index, group);
        s.cols.retain(|col| !col.rows.is_empty());
    }
}

#[test]
fn restore_only_group_members_without_stealing_focus() {
    let mut d = Desktop::default();
    d.add(1, 45);
    d.add(2, 65);
    d.add_at(3, 30, 0, Placement::Tab, true);
    d.add_at(4, 50, 1, Placement::Right, true);
    let before = d.snapshot();
    for rows in [&[1][..], &[1, 4], &[1, 1], &[1, 99]] {
        d.restore_group(0, 1, rows, true);
        assert_eq!(d.snapshot(), before);
    }
    d.restore_group(0, 2, &[2, 1], true);
    let windows = d.snapshot();
    assert_eq!(
        windows.iter().map(|w| w.id).collect::<Vec<_>>(),
        [2, 1, 3, 4]
    );
    assert!(windows[0].selected && windows[1].tabbed && windows[1].width == 65);
    assert!(windows[2].selected && windows[2].focused);
    assert_eq!(d.focused(), Some(4));
    d.restore_group(0, 2, &[1, 2, 3], false);
    let windows = d.snapshot();
    assert!(windows[2].selected && windows[2].focused && !windows[2].tabbed);
}

#[cfg(test)]
mod tests {
    use super::*;
    const AREA: Rect = [-100, 30, 1200, 820];

    #[test]
    fn drop_moves_one_row_and_preserves_width_and_order() {
        for mode in [DropMode::Stack, DropMode::Tabs] {
            let mut d = Desktop::default();
            d.add(1, 40);
            d.add_at(2, 50, 0, Placement::Tab, true);
            d.add(3, 60);
            d.add_at(4, 50, 0, Placement::Stack, true);
            d.focus(2);
            let t = d.drop_target(2, [500, 70], AREA, 10, false).unwrap();
            assert_eq!(t.id, 3);
            assert!(d.group_window(2, t.id, mode));
            assert_eq!(d.focused(), Some(2));
            let s = d.snapshot();
            assert_eq!(s.iter().map(|r| r.id).collect::<Vec<_>>(), [1, 3, 2, 4]);
            assert!(s[0].selected && s[2].selected);
            assert_eq!(s[2].width, 60);
            assert_eq!(s[2].tabbed, mode == DropMode::Tabs);
            assert_eq!(
                d.layout(AREA, 10).iter().filter(|t| !t.hidden).count(),
                if mode == DropMode::Tabs { 2 } else { 4 }
            );
            d.command(Action::Expel, false);
            assert_eq!(d.snapshot()[3].id, 2);
        }
    }

    #[test]
    fn empty_source_column_removed_in_all_layouts() {
        for (adaptive, paged) in [(false, false), (false, true), (true, false)] {
            for (src, dst) in [(1, 2), (2, 1)] {
                let mut d = Desktop::default();
                d.add(1, 50);
                d.add(2, 50);
                d.set_adaptive(adaptive);
                let tile = d
                    .layout_mode(AREA, 10, paged)
                    .into_iter()
                    .find(|t| t.id == dst)
                    .unwrap();
                let hit = d
                    .drop_target(src, [tile.rect[0] + 10, tile.rect[1] + 10], AREA, 10, paged)
                    .unwrap();
                assert!(d.group_window(src, hit.id, DropMode::Stack));
                assert_eq!(d.counts()[0], 2);
                assert_eq!(d.snapshot()[1].column, 0);
                assert_eq!(d.focused(), Some(src));
            }
        }
    }

    #[test]
    fn hints_stay_in_view_and_hidden_pages_cannot_receive_drops() {
        let mut d = Desktop::default();
        d.add(1, 70);
        d.add(2, 70);
        d.focus(1);
        let hit = d.drop_target(1, [1050, 130], AREA, 10, false).unwrap();
        assert_eq!(hit.id, 2);
        assert_eq!(hit.rect[0] + hit.rect[2], AREA[0] + AREA[2]);
        assert!(d.drop_target(1, [1050, 130], AREA, 10, true).is_none());
        d.remove(2);
        assert!(!d.group_window(1, hit.id, DropMode::Stack));
        assert_eq!(d.focused(), Some(1));
    }

    #[test]
    fn invalid_drops_are_noops() {
        let mut d = Desktop::default();
        d.add(1, 50);
        d.add(2, 50);
        d.add_at(3, 50, 0, Placement::Tab, true);
        d.add_at(4, 50, 1, Placement::Right, false);
        for pos in [[-100, 30], [-60, 70], [1100, 100], [500, 31]] {
            assert!(d.drop_target(1, pos, AREA, 10, false).is_none());
        }
        let before = d.snapshot();
        for (src, dst) in [(1, 1), (1, 2), (2, 1), (3, 2), (1, 4), (4, 1), (1, 99)] {
            assert!(!d.group_window(src, dst, DropMode::Tabs));
        }
        assert_eq!(d.snapshot(), before);
        d.command(Action::Maximize, false);
        assert!(!d.group_window(1, 3, DropMode::Stack));
        assert!(d.drop_target(1, [850, 80], AREA, 10, false).is_none());
    }
}
