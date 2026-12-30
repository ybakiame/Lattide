//! Only the manager owns timers. Entering the popup cancels a pending leave;
//! closing it over its trigger requires a fresh entry before another preview.
use crate::widget::PanelMode;
use lattide_config::WidgetId;
use std::time::{Duration, Instant};

const OPEN: Duration = Duration::from_millis(250);
const CLOSE: Duration = Duration::from_millis(350);

#[derive(Default)]
pub(super) struct Hover {
    trigger: Option<WidgetId>,
    entered: Option<Instant>,
    outside: Option<Instant>,
}

#[derive(Debug, PartialEq)]
pub(super) enum Change {
    Open(WidgetId),
    Close,
    None,
}

impl Hover {
    pub fn sample(
        &mut self,
        now: Instant,
        trigger: Option<WidgetId>,
        popup: Option<(WidgetId, PanelMode)>,
        over_panel: bool,
        dragging: bool,
        escape: bool,
    ) -> Change {
        if self.trigger != trigger {
            self.trigger = trigger;
            self.entered = trigger.map(|_| now);
        }
        if dragging
            || escape
            || popup.is_some_and(|(id, mode)| mode != PanelMode::Preview || trigger == Some(id))
        {
            self.entered = None;
        }
        if let Some((id, PanelMode::Preview)) = popup {
            let inside = over_panel || trigger == Some(id) || dragging;
            if inside {
                self.outside = None;
            }
            if escape || (!inside && now.duration_since(*self.outside.get_or_insert(now)) >= CLOSE)
            {
                self.outside = None;
                return Change::Close;
            }
        } else {
            self.outside = None;
            if let Some(id) = trigger
                && self
                    .entered
                    .is_some_and(|start| now.duration_since(start) >= OPEN)
            {
                self.entered = None;
                return Change::Open(id);
            }
        }
        Change::None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn dwell_resets_when_crossing_triggers_and_never_reopens_under_pointer() {
        let mut hover = Hover::default();
        let a = WidgetId::parse("now-playing").unwrap();
        let b = WidgetId::parse("clock").unwrap();
        let start = Instant::now();
        let mut step = |ms, trigger, popup, drag| {
            hover.sample(
                start + Duration::from_millis(ms),
                trigger,
                popup,
                false,
                drag,
                false,
            )
        };
        assert_eq!(step(0, Some(a), None, false), Change::None);
        assert_eq!(step(249, None, None, false), Change::None);
        assert_eq!(step(300, Some(b), None, false), Change::None);
        assert_eq!(step(510, Some(a), None, false), Change::None);
        assert_eq!(step(759, Some(a), None, false), Change::None);
        assert_eq!(step(760, Some(a), None, false), Change::Open(a));
        assert_eq!(
            step(800, Some(a), Some((a, PanelMode::Fixed)), false),
            Change::None
        );
        assert_eq!(step(1600, Some(a), None, false), Change::None);
        assert_eq!(step(1700, Some(b), None, true), Change::None);
        assert_eq!(step(2200, Some(b), None, false), Change::None);
    }

    #[test]
    fn escape_blocks_reopening_and_other_triggers_have_their_own_dwell() {
        let mut hover = Hover::default();
        let a = WidgetId::parse("now-playing").unwrap();
        let b = WidgetId::parse("second").unwrap();
        let start = Instant::now();
        let preview = Some((a, PanelMode::Preview));
        let mut step = |ms, trigger, popup, escape| {
            hover.sample(
                start + Duration::from_millis(ms),
                Some(trigger),
                popup,
                false,
                false,
                escape,
            )
        };
        assert_eq!(step(0, a, preview, true), Change::Close);
        assert_eq!(step(500, a, None, false), Change::None);
        assert_eq!(step(600, b, preview, false), Change::None);
        assert_eq!(step(900, b, preview, false), Change::None);
        assert_eq!(step(950, b, preview, false), Change::Close);
        assert_eq!(step(1000, b, None, false), Change::Open(b));
    }

    #[test]
    fn crossing_gap_reentry_drag_and_pin_cancel_close() {
        let mut hover = Hover::default();
        let id = WidgetId::parse("now-playing").unwrap();
        let start = Instant::now();
        let mut step = |ms, mode, inside, drag| {
            hover.sample(
                start + Duration::from_millis(ms),
                None,
                Some((id, mode)),
                inside,
                drag,
                false,
            )
        };
        use PanelMode::{Fixed, Preview};
        for (ms, inside, drag) in [
            (0, false, false),
            (349, true, false),
            (800, true, false),
            (900, false, false),
            (1210, false, true),
            (1600, false, false),
        ] {
            assert_eq!(step(ms, Preview, inside, drag), Change::None);
        }
        assert_eq!(step(2200, Fixed, false, false), Change::None);
        assert_eq!(step(2900, Preview, false, false), Change::None);
        assert_eq!(step(3250, Preview, false, false), Change::Close);
    }
}
