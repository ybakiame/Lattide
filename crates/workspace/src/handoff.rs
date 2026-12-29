//! Parking a window leaves it eligible for native foreground restoration.
//! A closing command palette can therefore reactivate an outgoing client.
use super::{Desktop, Id};
use std::time::{Duration, Instant};

#[derive(Default)]
pub struct FocusHandoff {
    pending: Option<(usize, Option<u32>, Instant)>,
}

impl FocusHandoff {
    pub fn begin(&mut self, destination: usize, input: Option<u32>, now: Instant) {
        self.pending = Some((destination, input, now));
    }

    pub fn cancel(&mut self) {
        self.pending = None;
    }

    /// Ignore only a parked client during the same user input. The first
    /// successful activation need not be the last one during panel teardown.
    pub fn restoring_parked(
        &mut self,
        desk: &Desktop,
        foreground: Id,
        away: Option<usize>,
        input: Option<u32>,
        now: Instant,
    ) -> bool {
        let Some((destination, start, at)) = self.pending else {
            return false;
        };
        if desk.current != destination
            || start != input
            || now.duration_since(at) >= Duration::from_secs(1)
        {
            self.cancel();
            return false;
        }
        away.map_or_else(
            || {
                desk.strips
                    .iter()
                    .enumerate()
                    .any(|(i, s)| i != destination && s.find(foreground).is_some())
            },
            |ws| ws != destination,
        )
    }
}

#[test]
fn closing_unmanaged_center_does_not_reactivate_outgoing_workspace() {
    use super::Action;
    for occupied in [false, true] {
        let mut desk = Desktop::default();
        desk.add(11, 50);
        if occupied {
            desk.add_at(22, 50, 1, super::Placement::Right, false);
        }
        let mut guard = FocusHandoff::default();
        let now = Instant::now();
        desk.command(Action::Workspace(1), false);
        guard.begin(desk.current, Some(30), now);
        let tiles = desk.layout([0, 0, 1000, 800], 8);
        assert!(
            tiles
                .iter()
                .any(|t| t.id == 11 && t.hidden && !t.on_workspace)
        );
        for fg in [99, 0, if occupied { 22 } else { 99 }, 11, 11] {
            let ignore = guard.restoring_parked(&desk, fg, None, Some(30), now);
            assert_eq!(ignore, fg == 11);
            if !ignore {
                desk.focus(fg);
            }
            assert_eq!(desk.current, 1);
            assert_eq!(desk.focused(), occupied.then_some(22));
        }
        assert!(guard.restoring_parked(&desk, 44, Some(0), Some(30), now));
        assert!(!guard.restoring_parked(&desk, 11, None, Some(31), now));
        desk.focus(11);
        assert_eq!(desk.current, 0);
        guard.begin(0, None, now);
        assert!(!guard.restoring_parked(&desk, 44, Some(1), None, now + Duration::from_secs(2)));
    }
}
