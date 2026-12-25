use super::*;
use lattide_control::{Entry, Layout};
pub(super) fn placement(p: lattide_config::Placement) -> lattide_workspace::Placement {
    use lattide_config::Placement as C;
    use lattide_workspace::Placement as W;
    match p {
        C::Left => W::Left,
        C::First => W::First,
        C::Last => W::Last,
        C::Right => W::Right,
        C::Stack => W::Stack,
        C::Tab => W::Tab,
    }
}

impl Manager {
    pub(super) fn layout_snapshot(&self) -> Layout {
        let current = self.desk.current;
        // Opening a selector lends it keyboard focus. Preserve the active
        // floating client in the snapshot while the selector is foreground.
        let foreground = if self
            .bar
            .as_ref()
            .and_then(bar::Bar::panel_pid)
            .is_some_and(|panel| panel == pid(self.last_fg as HWND))
        {
            self.life.last_client.unwrap_or(self.last_fg)
        } else {
            self.last_fg
        };
        let active = self
            .life
            .away
            .get(&foreground)
            .filter(|a| a.slot.workspace == current && !a.suspended)
            .map(|_| foreground)
            .or_else(|| self.desk.focused());
        let mut windows: Vec<_> = self
            .desk
            .snapshot()
            .into_iter()
            .map(|r| Entry {
                id: r.id,
                instance: self.clients[&r.id].original.cookie,
                workspace: r.workspace,
                column: r.column,
                row: r.row,
                rows: r.rows,
                selected: r.selected,
                tabbed: r.tabbed,
                active: active == Some(r.id),
                expanded: r.expanded,
                width: r.width,
                ..Default::default()
            })
            .collect();
        for (&id, a) in &self.life.away {
            let minimized = unsafe { IsIconic(id as HWND) != 0 };
            if !a.suspended || minimized {
                windows.push(Entry {
                    id,
                    instance: self.clients[&id].original.cookie,
                    workspace: a.slot.workspace,
                    active: active == Some(id),
                    floating: a.floating.is_some(),
                    minimized,
                    ..Default::default()
                });
            }
        }
        windows.sort_by_key(|w| (w.workspace, w.minimized, w.floating, w.column, w.row, w.id));
        Layout {
            current,
            paused: self.paused,
            warning: self.warning,
            windows,
        }
    }
    pub(super) fn switch_layer(&mut self) {
        let float = |id: &usize| {
            self.life.away.get(id).is_some_and(|a| {
                a.slot.workspace == self.desk.current && !a.suspended && a.floating.is_some()
            })
        };
        let target = if float(&self.last_fg) {
            self.desk.focused()
        } else {
            self.life
                .last_float
                .filter(float)
                .or_else(|| self.life.away.keys().copied().filter(float).min())
        };
        if let Some(id) = target {
            self.select(id);
        }
    }
    pub(super) fn select(&mut self, id: usize) {
        if !self.life.identity.contains_key(&id)
            || !self.clients.get(&id).is_some_and(|c| c.original.valid())
        {
            return;
        }
        if let Some(a) = self.life.away.get(&id) {
            if a.suspended {
                if unsafe { IsIconic(id as HWND) != 0 } {
                    unsafe {
                        ShowWindowAsync(id as HWND, SW_RESTORE);
                    }
                    self.life.pending_focus = Some((id, Instant::now()));
                }
                return;
            }
            self.life.last_float = Some(id);
            self.desk.command(Workspace(a.slot.workspace), false);
        } else {
            self.desk.focus(id);
        }
        self.render(Instant::now(), true);
        unsafe {
            SetForegroundWindow(id as HWND);
        }
        self.last_fg = unsafe { GetForegroundWindow() } as usize;
    }
}
