//! Resolve drop targets against the live strip. The window that was under
//! the pointer at drag start can close or change workspaces before release.
use super::{Column, Desktop, Id, Strip};

impl Desktop {
    /// Move a tab to the target's row, shifting intervening tabs in order.
    pub fn reorder_tab(&mut self, id: Id, target: Id) -> bool {
        let strip = &mut self.strips[self.current];
        let Some((column, from)) = strip.tab_position(id) else {
            return false;
        };
        let rows = &mut strip.cols[column].rows;
        let Some(to) = rows.iter().position(|&other| other == target) else {
            return false;
        };
        if from == to {
            return false;
        }
        rows.remove(from);
        rows.insert(to, id);
        strip.order = Default::default();
        strip.select(column, to);
        self.record_focus();
        true
    }

    /// Drop a tab into its own column immediately to the right of the group.
    pub fn detach_tab(&mut self, id: Id) -> bool {
        let strip = &mut self.strips[self.current];
        let Some((column, row)) = strip.tab_position(id) else {
            return false;
        };
        strip.expel(column, row);
        self.record_focus();
        true
    }
}

impl Strip {
    fn tab_position(&self, id: Id) -> Option<(usize, usize)> {
        let (i, j) = self.find(id)?;
        let column = &self.cols[i];
        (column.uses_tabs() && column.rows.len() > 1).then_some((i, j))
    }

    /// Both keyboard and pointer detachment preserve the source column's
    /// manual width. A hidden row can leave without changing its siblings' selection.
    pub(super) fn expel(&mut self, column: usize, row: usize) {
        let source = &mut self.cols[column];
        let id = source.rows[row];
        let mut detached = Column::new(id, source.width, false);
        detached.pixels = source.pixels;
        source.remove(row);
        self.cols.insert(column + 1, detached);
        self.order = Default::default();
        self.heights.remove(&id);
        if let Some(view) = &mut self.adaptive {
            view.heights.remove(&id);
        }
        self.expanded = None;
        self.select(column + 1, 0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Action::*, Placement};

    const AREA: [i32; 4] = [-100, 30, 1210, 830];

    fn setup() -> Desktop {
        let mut d = Desktop::default();
        d.add(1, 50);
        for id in 2..=4 {
            d.add_at(id, 50, 0, Placement::Tab, true);
        }
        d.add(5, 50);
        d.add_at(6, 50, 0, Placement::Tab, true);
        d
    }

    fn order(d: &Desktop) -> Vec<Id> {
        d.snapshot().iter().map(|r| r.id).collect()
    }

    #[test]
    fn reorder_shifts_siblings_and_selects_dragged_tab() {
        let mut d = setup();
        assert!(d.reorder_tab(1, 4));
        assert_eq!(order(&d), [2, 3, 4, 1, 5, 6]);
        assert_eq!(d.focused(), Some(1));
        assert_eq!(
            d.layout(AREA, 10)
                .iter()
                .filter(|t| !t.hidden)
                .map(|t| t.id)
                .collect::<Vec<_>>(),
            [1, 6]
        );
        d.command(PreviousFocus, false);
        assert_eq!(d.focused(), Some(6));
        assert!(d.reorder_tab(4, 2));
        assert_eq!(order(&d), [4, 2, 3, 1, 5, 6]);
        assert_eq!(d.focused(), Some(4));
        let slot = d.take(2).unwrap();
        d.put(20, slot);
        assert_eq!(order(&d), [4, 20, 3, 1, 5, 6]);
    }

    #[test]
    fn detach_inactive_tab_keeps_manual_width_and_other_selections() {
        let mut d = setup();
        let start = d.layout(AREA, 10)[3].rect;
        let mut end = start;
        end[2] = 457;
        d.commit_drag(4, start, end, AREA, 10, false);
        assert!(d.detach_tab(2));
        assert_eq!(order(&d), [1, 3, 4, 2, 5, 6]);
        let rows = d.snapshot();
        assert!(rows[2].selected && rows[2].tabbed);
        assert!(rows[3].focused && !rows[3].tabbed);
        assert_eq!((rows[3].column, rows[3].row, rows[3].rows), (1, 0, 1));
        assert!(rows[5].selected && rows[5].tabbed);
        let tiles = d.layout(AREA, 10);
        assert_eq!(tiles[2].rect[2], 457);
        assert_eq!(tiles[3].rect[2], 457);
        d.command(PreviousFocus, false);
        assert_eq!(d.focused(), Some(6));
    }

    #[test]
    fn detach_selected_makes_remaining_sibling_visible_and_keeps_focus() {
        let mut d = setup();
        d.command(Maximize, false);
        assert!(d.detach_tab(6));
        let rows = d.snapshot();
        assert!(rows[4].selected && rows[4].tabbed);
        assert!(rows[5].selected && rows[5].focused && !rows[5].expanded);
        let tiles = d.layout(AREA, 10);
        assert!(!tiles[4].hidden && !tiles[5].hidden);
        assert!(!d.detach_tab(5));
        assert!(!d.detach_tab(6));
    }

    #[test]
    fn rebuilt_tab_stays_with_siblings_after_neighbour_detaches() {
        let mut d = setup();
        let slot = d.take(2).unwrap();
        assert!(d.detach_tab(3));
        d.put(20, slot);
        assert_eq!(order(&d), [1, 20, 4, 3, 5, 6]);
        let rows = d.snapshot();
        assert_eq!((rows[1].column, rows[1].row, rows[1].rows), (0, 1, 3));
        assert!(rows[1].tabbed && !rows[1].selected);
        assert!(rows[3].focused && !rows[3].tabbed);
    }

    #[test]
    fn stale_cross_column_and_stack_targets_are_noops() {
        let mut d = setup();
        d.add_at(7, 50, 1, Placement::Tab, false);
        d.add_at(8, 50, 1, Placement::Tab, false);
        d.command(ToggleTabs, false);
        d.command(Maximize, false);
        let state = d.snapshot();
        for (id, target) in [(6, 5), (7, 8), (1, 5), (1, 1), (42, 3), (3, 42)] {
            assert!(!d.reorder_tab(id, target));
        }
        for id in [5, 6, 7, 8, 42] {
            assert!(!d.detach_tab(id));
        }
        assert_eq!(state, d.snapshot());
        assert_eq!(d.current, 0);
    }
}
