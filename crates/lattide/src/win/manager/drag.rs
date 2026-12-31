use super::*;
use lattide_workspace::{DropMode, DropTarget};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, VK_CONTROL, VK_ESCAPE, VK_LBUTTON, VK_SHIFT,
};

#[derive(Clone, Copy)]
struct Pointer {
    pos: [i32; 2],
    mode: Option<DropMode>,
    cancel: bool,
    down: bool,
}
impl Pointer {
    fn read() -> Self {
        let held = |key| unsafe { GetAsyncKeyState(i32::from(key)) < 0 };
        let mut p = POINT::default();
        let valid = unsafe { GetCursorPos(&mut p) != 0 };
        Self {
            pos: [p.x, p.y],
            mode: held(VK_CONTROL).then(|| {
                if held(VK_SHIFT) {
                    DropMode::Tabs
                } else {
                    DropMode::Stack
                }
            }),
            cancel: !valid || held(VK_ESCAPE),
            down: held(VK_LBUTTON),
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct Candidate {
    tile: DropTarget,
    cookie: usize,
    mode: DropMode,
}
pub(super) struct Drag {
    pub id: usize,
    pub since: Instant,
    start: Rect,
    workspace: usize,
    grouping: bool,
    cancelled: bool,
    preview: Option<(Candidate, layers::DropHint)>,
}

// A resize keeps at least one edge fixed on each axis. A move across a
// DPI boundary may change both dimensions, so comparing sizes is insufficient.
fn moved(start: Rect, end: Rect) -> bool {
    (0..2).any(|i| {
        let delta = end[i] - start[i];
        let far = delta + end[i + 2] - start[i + 2];
        delta.abs() >= 5 && far.abs() >= 5 && delta.signum() == far.signum()
    })
}

#[test]
fn distinguish_move_from_resize() {
    let start = [100, 100, 600, 500];
    assert!(!moved(start, [-1900, -100, 2600, 700]));
    assert!(!moved(start, [100, 100, 3000, 2000]));
    assert!(moved(start, [-2400, 100, 1800, 1500]));
}

impl Manager {
    fn candidate(&mut self, drag: &Drag, end: Rect, p: Pointer) -> Option<Candidate> {
        let mode = p.mode?;
        if drag.cancelled
            || p.cancel
            || drag.workspace != self.desk.current
            || self.life.away.contains_key(&drag.id)
            || drag.start[2..] != end[2..]
            || (drag.start[0] - end[0])
                .abs()
                .max((drag.start[1] - end[1]).abs())
                < 5
        {
            return None;
        }
        let area = self.area();
        let paged = self.sync_layout();
        let tile = self
            .desk
            .drop_target(drag.id, p.pos, area, self.config.gap, paged)?;
        let client = self.clients.get(&tile.id)?;
        if !client.original.valid() || !eligible(tile.id as HWND) || fullscreen(tile.id as HWND) {
            return None;
        }
        Some(Candidate {
            tile,
            cookie: client.original.cookie,
            mode,
        })
    }

    pub(super) fn preview_drag(&mut self) {
        let Some(current) = self.drag.as_ref() else {
            return;
        };
        let p = Pointer::read();
        if !p.down || (!current.grouping && p.mode.is_none() && !p.cancel) {
            return;
        }
        let mut drag = self.drag.take().unwrap();
        if let Some(end) = rect(drag.id as HWND) {
            self.update_hint(&mut drag, end, p);
        }
        self.drag = Some(drag);
    }

    fn update_hint(&mut self, drag: &mut Drag, end: Rect, p: Pointer) {
        drag.cancelled |= p.cancel || drag.workspace != self.desk.current;
        drag.grouping |= p.mode.is_some();
        let next = self.candidate(drag, end, p);
        if next != drag.preview.as_ref().map(|(c, _)| *c) {
            drag.preview = next.and_then(|c| {
                layers::DropHint::show(
                    c.tile.rect,
                    c.mode,
                    self.config.appearance(),
                    self.display.dpi,
                )
                .map(|hint| (c, hint))
            });
        }
    }

    pub(super) fn handle_drag(&mut self, id: usize, begin: bool) {
        let Some(c) = self.clients.get_mut(&id) else {
            return;
        };
        if !self.life.identity.contains_key(&id) || !c.original.valid() {
            return;
        }
        if begin {
            if self.drag.is_none() {
                self.pending_focus = None;
                self.drag = Some(Drag {
                    id,
                    start: c.bounds(),
                    since: Instant::now(),
                    workspace: self.desk.current,
                    grouping: Pointer::read().mode.is_some(),
                    cancelled: false,
                    preview: None,
                });
                c.suspend();
            }
        } else if self.moving(id) {
            let drag = self.drag.take().unwrap();
            if let Some(end) = rect(id as HWND)
                && eligible(id as HWND)
            {
                self.finish_move(drag, end, Pointer::read());
            }
        }
    }

    pub(super) fn can_transfer_drag(&self, id: usize, end: Rect) -> bool {
        let Some(drag) = self.drag.as_ref().filter(|d| d.id == id) else {
            return false;
        };
        // Only the native window rect is used for output selection. Keyboard
        // moves need not provide a cursor position on the destination.
        let held = |key| unsafe { GetAsyncKeyState(i32::from(key)) < 0 };
        !drag.cancelled
            && !held(VK_ESCAPE)
            && !drag.grouping
            && !held(VK_CONTROL)
            && drag.workspace == self.desk.current
            && moved(drag.start, end)
    }

    fn finish_move(&mut self, drag: Drag, end: Rect, p: Pointer) {
        let Drag { id, start, .. } = drag;
        let client = self.clients.get_mut(&id).unwrap();
        if self.config.lock_tiled_size
            && !self.life.away.contains_key(&id)
            && start[2..] != end[2..]
        {
            // Keep the model and animation anchored at the original tile. The
            // forced refresh on release corrects the HWND, including tab insets.
            client.finish_drag(start);
            return;
        }
        client.finish_drag(end);
        if let Some(a) = self.life.away.get_mut(&id) {
            if start != end {
                a.finish_drag(end);
            }
            return;
        }
        if drag.cancelled || p.cancel || drag.workspace != self.desk.current {
            return;
        }
        if start[2..] == end[2..] && (drag.grouping || p.mode.is_some()) {
            // Never turn a cancelled or stale grouping into an ordinary swap.
            if let Some(candidate) = self.candidate(&drag, end, p)
                && drag
                    .preview
                    .as_ref()
                    .is_some_and(|(shown, _)| *shown == candidate)
            {
                self.desk
                    .group_window(id, candidate.tile.id, candidate.mode);
            }
            return;
        }
        let paged = self.sync_layout();
        self.desk
            .commit_drag(id, start, end, self.area(), self.config.gap, paged);
    }
}

impl Manager {
    /// Use real fixture windows and overlay surfaces without moving the user's pointer.
    pub(super) fn exercise_drop(&mut self, source: usize, target: usize) -> Result<(), String> {
        let original = self.desk.snapshot();
        let [x, y, w, h] = self.clients[&target].bounds();
        let pointer = Pointer {
            pos: [x + w / 2, y + h / 2],
            mode: Some(DropMode::Stack),
            cancel: false,
            down: true,
        };
        for (cancel, stale) in [(true, false), (false, true), (false, false)] {
            self.handle_drag(source, true);
            let mut drag = self.drag.take().ok_or("drag start")?;
            let mut end = drag.start;
            end[0] = x;
            self.update_hint(
                &mut drag,
                end,
                Pointer {
                    mode: Some(DropMode::Tabs),
                    ..pointer
                },
            );
            if !drag
                .preview
                .as_ref()
                .is_some_and(|(c, _)| c.tile.id == target && c.mode == DropMode::Tabs)
            {
                return Err("tab drop hint".into());
            }
            self.update_hint(&mut drag, end, pointer);
            if stale {
                // Simulate an old preview whose HWND was reused by the same app.
                drag.preview.as_mut().ok_or("missing preview")?.0.cookie = 0;
            }
            let release = Pointer {
                mode: (!cancel).then_some(DropMode::Stack),
                down: false,
                ..pointer
            };
            self.finish_move(drag, end, release);
            self.render(Instant::now(), true);
            if (cancel || stale) && original != self.desk.snapshot() {
                return Err("cancelled drag changed layout".into());
            }
        }
        let rows = self.desk.snapshot();
        if !rows
            .iter()
            .any(|r| r.id == source && r.row == 1 && r.rows == 2 && !r.tabbed && r.focused)
        {
            return Err("stack drop failed".into());
        }
        println!("PASS drag preview, tab modifier, cancellation, stale target and stack commit");
        Ok(())
    }
}
