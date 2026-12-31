//! A restart checkpoint stores user choices, not native minimums or live slot handles.
use super::*;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;

#[derive(Serialize, Deserialize)]
pub struct SavedLayout {
    strips: [Strip; 9],
    current: usize,
    previous_workspace: Option<usize>,
    history: Vec<Id>,
    center: Center,
    center_single: bool,
}

impl Desktop {
    /// Reinsert temporarily absent rows in a copy so their slots can be rebuilt
    /// against the surviving neighbours in the next process.
    pub fn save_layout(&self, absent: impl IntoIterator<Item = (Id, Slot)>) -> SavedLayout {
        let mut full = Desktop {
            strips: self.strips.clone(),
            current: self.current,
            ..Default::default()
        };
        for (id, slot) in absent {
            full.put(id, slot);
        }
        for (s, original) in full.strips.iter_mut().zip(&self.strips) {
            if original.focus.is_some() {
                s.focus = original.focus;
                s.previous_col = original.previous_col;
                for c in &original.cols {
                    if let Some((i, _)) = s.find(c.selected) {
                        s.cols[i].selected = c.selected;
                    }
                }
            }
        }
        SavedLayout {
            strips: full.strips,
            current: self.current,
            previous_workspace: self.previous_workspace,
            history: self.history.clone(),
            center: self.policy.center,
            center_single: self.policy.center_single,
        }
    }
}

impl Desktop {
    /// Merge the columns from a disconnected display into matching strips.
    /// Only accept in-memory layouts from a disjoint set of clients. Keep
    /// this display's focus, page selection and navigation history intact.
    pub fn append_display(&mut self, other: &SavedLayout) -> bool {
        let mut ids: HashSet<_> = self.snapshot().iter().map(|w| w.id).collect();
        if other
            .strips
            .iter()
            .flat_map(|s| &s.cols)
            .flat_map(|c| &c.rows)
            .any(|&id| id == 0 || !ids.insert(id))
        {
            return false;
        }
        for (s, incoming) in self.strips.iter_mut().zip(&other.strips) {
            if incoming.cols.is_empty() {
                continue;
            }
            s.order = Default::default();
            s.focus = s.focus.or(incoming.focus);
            for mut col in incoming.cols.iter().cloned() {
                // A pixel width from another output may exceed the new page.
                col.pixels = None;
                col.overflow = false;
                s.cols.push(col);
            }
            s.heights.extend(&incoming.heights);
        }
        self.record_focus();
        true
    }
}

impl SavedLayout {
    /// Validate before exposing the layout to navigation and pixel arithmetic.
    /// The caller must separately check native identities before using any ID.
    pub fn restore(mut self) -> Option<Desktop> {
        if self.current >= self.strips.len()
            || self
                .previous_workspace
                .is_some_and(|n| n >= self.strips.len())
        {
            return None;
        }
        let mut ids = HashSet::new();
        for s in &mut self.strips {
            for c in &s.cols {
                if !(1..=100).contains(&c.width)
                    || !c.rows.contains(&c.selected)
                    || c.rows.iter().any(|&id| id == 0 || !ids.insert(id))
                    || ids.len() > 4096
                {
                    return None;
                }
            }
            if s.focus
                .is_some_and(|id| !s.cols.iter().any(|c| c.selected == id))
                || s.focus.is_none() != s.cols.is_empty()
                || s.expanded.is_some() && s.expanded != s.focus
            {
                return None;
            }
            s.scroll = s.scroll.clamp(-100_000_000, 100_000_000);
            let valid_weight = |_: &Id, size: &mut i32| (1..=100_000).contains(size);
            s.heights.retain(valid_weight);
            if let Some(a) = &mut s.adaptive {
                a.heights.retain(valid_weight);
            }
        }
        self.history.retain(|id| ids.contains(id));
        let mut desk = Desktop {
            strips: self.strips,
            current: self.current,
            previous_workspace: self.previous_workspace,
            history: self.history,
            ..Default::default()
        };
        // Reapplying the same centering policy should preserve a manual edge.
        desk.policy.center = self.center;
        desk.policy.center_single = self.center_single;
        Some(desk)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn append_display_keeps_local_focus_and_incoming_tabs_and_slots() {
        let mut local = Desktop::default();
        local.add(1, 50);
        local.command(Action::Workspace(2), false);
        local.add(2, 33);
        let mut other = Desktop::default();
        other.add(3, 67);
        other.add_at(4, 67, 0, Placement::Tab, true);
        other.add_at(5, 33, 2, Placement::Last, true);
        let slot = other.take(5).unwrap();
        let saved = other.save_layout([(5, slot)]);
        assert!(local.append_display(&saved));
        assert_eq!(local.current, 2);
        assert_eq!(local.focused(), Some(2));
        assert_eq!(local.counts()[..3], [3, 0, 2]);
        let before = local.snapshot();
        assert!(
            before
                .iter()
                .any(|r| r.id == 4 && r.tabbed && r.selected && r.width == 67)
        );
        assert!(!local.append_display(&saved));
        assert_eq!(local.snapshot(), before);
        let slot = local.take(5).unwrap();
        assert_eq!(slot.workspace, 2);
        local.put(5, slot);
        assert_eq!(local.snapshot(), before);
    }

    fn roundtrip(d: &Desktop, slots: Vec<(Id, Slot)>) -> Desktop {
        let bytes = serde_json::to_vec(&d.save_layout(slots)).unwrap();
        serde_json::from_slice::<SavedLayout>(&bytes)
            .unwrap()
            .restore()
            .unwrap()
    }

    #[test]
    fn restores_scrolled_columns_tabs_stack_weights_and_navigation() {
        let mut d = Desktop::default();
        let area = [0, 40, 1280, 960];
        for id in 1..=5 {
            d.add(id, 50);
        }
        d.add_at(6, 50, 0, Placement::Tab, true);
        d.add_at(7, 33, 1, Placement::Right, true);
        d.add_at(8, 33, 1, Placement::Stack, true);
        d.strips[1].heights.extend([(7, 300), (8, 600)]);
        d.strips[1].cols[0].pixels = Some(563);
        d.focus(5);
        d.layout(area, 8);
        d.focus(4);
        d.command(Action::Workspace(1), false);
        let before = d.layout(area, 8);
        let mut restored = roundtrip(&d, vec![]);
        assert_eq!(restored.snapshot(), d.snapshot());
        assert_eq!(restored.current, 1);
        assert_eq!(restored.layout(area, 8), before);
        for cmd in [
            Action::PreviousWorkspace,
            Action::PreviousFocus,
            Action::Right,
        ] {
            d.command(cmd, false);
            restored.command(cmd, false);
            assert_eq!(restored.focused(), d.focused());
            assert_eq!(restored.layout(area, 8), d.layout(area, 8));
        }
    }

    #[test]
    fn absent_rows_keep_anchors_when_siblings_disappear() {
        let mut d = Desktop::default();
        d.add(1, 50);
        d.add_at(2, 50, 0, Placement::Tab, true);
        d.add_at(3, 50, 0, Placement::Tab, true);
        d.add(4, 67);
        let a = d.take(1).unwrap();
        let b = d.take(2).unwrap();
        let mut r = roundtrip(&d, vec![(2, b), (1, a)]);
        r.remove(3);
        assert_eq!(
            r.snapshot().iter().map(|w| w.id).collect::<Vec<_>>(),
            [1, 2, 4]
        );
        assert_eq!(r.focused(), Some(4));
        assert!(r.snapshot()[0].tabbed);
    }

    #[test]
    fn retains_expansion_adaptive_split_and_empty_current_workspace() {
        let mut d = Desktop::default();
        for id in 1..=4 {
            d.add(id, 50);
        }
        d.set_adaptive(true);
        d.focus(1);
        d.set_focused_width(67);
        d.command(Action::Maximize, false);
        d.command(Action::Workspace(8), false);
        let mut r = roundtrip(&d, vec![]);
        assert_eq!(r.current, 8);
        r.command(Action::PreviousWorkspace, false);
        assert!(r.expanded(1));
        r.command(Action::Maximize, false);
        assert_eq!(r.snapshot()[0].width, 67);
    }

    #[test]
    fn same_policy_preserves_manual_edge_and_narrow_drag_width() {
        let mut d = Desktop::default();
        d.configure(Center::OnOverflow, true, &[]);
        d.add(1, 50);
        d.strips[0].cols[0].width = 12;
        d.strips[0].cols[0].pixels = Some(135);
        d.command(Action::Right, true);
        let mut r = roundtrip(&d, vec![]);
        r.configure(Center::OnOverflow, true, &[]);
        let area = [0, 0, 1200, 840];
        assert_eq!(d.layout(area, 8), r.layout(area, 8));
    }

    #[test]
    fn invalid_layout_never_enters_navigation() {
        let mut d = Desktop::default();
        d.add(1, 50);
        let mut s = d.save_layout([]);
        s.current = 9;
        assert!(s.restore().is_none());
        let mut s = d.save_layout([]);
        s.strips[0].cols[0].rows.push(1);
        assert!(s.restore().is_none());
        let mut s = d.save_layout([]);
        s.strips[0].cols[0].selected = 2;
        assert!(s.restore().is_none());
    }
}
