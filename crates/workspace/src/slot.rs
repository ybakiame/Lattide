//! Temporary absence from tiling must not turn a restored window into a new one.
use super::*;

use std::sync::Arc;
pub(super) type Order = std::sync::Mutex<Vec<Column>>;
#[derive(Debug, Clone)]
pub struct Slot {
    pub workspace: usize,
    column: usize,
    row: usize,
    width: u8,
    pixels: Option<i32>,
    height: Option<i32>,
    order: Arc<Order>,
    focused: bool,
}

impl Desktop {
    pub fn take(&mut self, id: Id) -> Option<Slot> {
        for (workspace, s) in self.strips.iter_mut().enumerate() {
            let Some((i, _)) = s.find(id) else { continue };
            // Keep the order from before the first minimization. A strip owns
            // only a weak reference, so the last returned/expired slot frees it.
            let order = s
                .order
                .upgrade()
                .unwrap_or_else(|| Arc::new(Order::new(s.cols.clone())));
            let position = order
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .iter()
                .enumerate()
                .find_map(|(col, c)| c.rows.iter().position(|&w| w == id).map(|row| (col, row)));
            let (order, column, row) = if let Some((col, row)) = position {
                (order, col, row)
            } else {
                // A client returned under a new HWND, or came from another workspace.
                let (col, row) = s.find(id)?;
                (Arc::new(Order::new(s.cols.clone())), col, row)
            };
            s.order = Arc::downgrade(&order);
            let slot = Slot {
                workspace,
                column,
                row,
                width: s.cols[i].width,
                pixels: s.cols[i].pixels,
                height: s.heights.get(&id).copied(),
                order,
                focused: s.focus == Some(id),
            };
            s.remove(id);
            return Some(slot);
        }
        None
    }

    pub fn put(&mut self, id: Id, slot: Slot) {
        if self.strips.iter().any(|s| s.find(id).is_some()) {
            return;
        }
        let Some(s) = self.strips.get_mut(slot.workspace) else {
            return;
        };
        // Other absent windows must be able to use a rebuilt HWND as an anchor.
        let mut order = slot.order.lock().unwrap_or_else(|e| e.into_inner());
        order[slot.column].rows[slot.row] = id;
        let peers = &order[slot.column].rows;
        let locate = |other: &Id| s.find(*other);
        let below = peers[slot.row + 1..].iter().find_map(locate);
        let above = peers[..slot.row].iter().rev().find_map(locate);
        if let Some((i, j)) = below.or_else(|| above.map(|(i, j)| (i, j + 1))) {
            s.cols[i].rows.insert(j, id);
        } else {
            let anchor = |c: &Column| c.rows.iter().find_map(locate).map(|(i, _)| i);
            let right = order[slot.column + 1..].iter().find_map(anchor);
            let left = order[..slot.column].iter().rev().find_map(anchor);
            let i = right
                .or_else(|| left.map(|i| i + 1))
                .unwrap_or(slot.column.min(s.cols.len()));
            s.cols.insert(
                i,
                Column {
                    rows: vec![id],
                    width: slot.width,
                    pixels: slot.pixels,
                },
            );
        }
        if let Some(h) = slot.height {
            s.heights.insert(id, h);
        }
        if s.focus.is_none() || (slot.focused && self.current != slot.workspace) {
            s.focus = Some(id)
        }
    }
}

#[test]
fn restore_stack_and_width_without_stealing_workspace() {
    let mut d = Desktop::default();
    d.add(1, 33);
    d.add(2, 67);
    d.add(3, 50);
    d.focus(1);
    d.command(Action::Consume, false);
    let before = d.layout([0, 0, 1000, 800], 10);
    let slot = d.take(2).unwrap();
    let first = d.take(1).unwrap();
    d.command(Action::Workspace(3), false);
    d.add(5, 100);
    d.put(1, first);
    d.put(2, slot);
    assert_eq!(d.focused(), Some(5));
    d.command(Action::Workspace(0), false);
    assert_eq!(&d.layout([0, 0, 1000, 800], 10)[..3], &before);
}

#[test]
fn restore_multiple_temporary_absences_in_any_order() {
    let orders = [
        [1, 2, 3],
        [2, 1, 3],
        [3, 1, 2],
        [1, 3, 2],
        [2, 3, 1],
        [3, 2, 1],
    ];
    for take in orders {
        for put in orders {
            for stack in [false, true] {
                let mut d = Desktop::default();
                for i in 1..=3 {
                    d.add(i, 30)
                }
                d.focus(1);
                if stack {
                    d.command(Action::Consume, false);
                    d.focus(2);
                    d.command(Action::Consume, false);
                }
                let area = [0, 0, 1000, 800];
                let before = d.layout(area, 8);
                let mut slots = std::collections::HashMap::new();
                for id in take {
                    slots.insert(id, d.take(id).unwrap());
                }
                for id in put {
                    d.put(id, slots.remove(&id).unwrap());
                }
                assert_eq!(
                    d.layout(area, 8),
                    before,
                    "take {take:?} put {put:?} stack {stack}"
                );
            }
        }
    }
}

#[test]
fn rebuilt_stack_uses_replacement_handles() {
    let mut d = Desktop::default();
    d.add(1, 50);
    d.add(2, 50);
    d.focus(1);
    d.command(Action::Consume, false);
    let a = d.take(1).unwrap();
    let b = d.take(2).unwrap();
    d.put(21, b);
    d.put(20, a);
    assert_eq!(d.strips[0].cols.len(), 1);
    assert_eq!(d.strips[0].cols[0].rows, vec![20, 21]);
}
