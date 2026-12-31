use super::*;
mod drag;
mod navigation;
mod outputs;
use display::Display;
use std::{cell::RefCell, rc::Rc};
mod session;
use Action::*;
use guard::Guard;
use layers::Client;
pub(super) use outputs::verify_displays;
pub(super) use session::verify_restart;
use std::collections::{HashMap, HashSet};

use lattide_control::{Command as Request, Operation, Outcome, Server};
// Adding a newly discovered window normally cancels Maximize. On desktop
// return the original tile should remain expanded even if it was joined last.
fn restore_selection(desk: &mut Desktop, focus: usize, expanded: bool) {
    desk.focus(focus);
    if expanded && desk.focused() == Some(focus) && !desk.expanded(focus) {
        desk.command(Action::Maximize, false);
    }
}
fn set_width(desk: &mut Desktop, active: Option<usize>, width: u8) -> Outcome {
    if active != desk.focused() {
        return Outcome::Rejected;
    }
    match desk.set_focused_width(width) {
        Some(true) => Outcome::Applied,
        Some(false) => Outcome::Unchanged,
        None => Outcome::Rejected,
    }
}

#[test]
fn direct_width_requires_the_active_tile() {
    let mut desk = Desktop::default();
    assert_eq!(set_width(&mut desk, None, 50), Outcome::Rejected);
    desk.add(1, 50);
    assert_eq!(set_width(&mut desk, Some(2), 67), Outcome::Rejected);
    assert_eq!(set_width(&mut desk, None, 67), Outcome::Rejected);
    assert_eq!(set_width(&mut desk, Some(1), 67), Outcome::Applied);
    assert_eq!(desk.snapshot()[0].width, 67);
    assert_eq!(set_width(&mut desk, Some(1), 67), Outcome::Unchanged);
}

fn last_input() -> Option<u32> {
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{GetLastInputInfo, LASTINPUTINFO};
    let mut info = LASTINPUTINFO {
        cbSize: std::mem::size_of::<LASTINPUTINFO>() as u32,
        dwTime: 0,
    };
    (unsafe { GetLastInputInfo(&mut info) } != 0).then_some(info.dwTime)
}

struct PendingFocus {
    id: usize,
    cookie: usize,
    since: Instant,
    foreground: usize,
    input: Option<u32>,
}

impl PendingFocus {
    fn current(&self, now: Instant, cookie: Option<usize>, fg: usize, input: Option<u32>) -> bool {
        cookie == Some(self.cookie)
            && now.saturating_duration_since(self.since) < Duration::from_secs(2)
            // Panel dismissal alone may change foreground. Only yield to a
            // different foreground accompanied by fresh user input.
            && (fg == 0 || fg == self.id || fg == self.foreground || input == self.input)
    }
}

struct Manager {
    display: Display,
    store: Option<bar::Store>,
    pending_focus: Option<PendingFocus>,
    handoff: lattide_workspace::FocusHandoff,
    config: Config,
    desk: Desktop,
    desktops: virtual_desktops::Desktops,
    session: Option<session::Store>,
    restoring: Option<Instant>,
    clients: HashMap<usize, Client>,
    life: lifecycle::Lifecycle,
    bar: Option<bar::Bar>,
    suspended: bar::Suspended,
    tabs: tabs::Host,
    guard: Rc<RefCell<Guard>>,
    last_fg: usize,
    warning: bool,
    paused: bool,
    animate: bool,
    drag: Option<drag::Drag>,
}
impl Manager {
    fn fixture(config: Config) -> Result<Self, String> {
        Ok(Self::on_display(
            config,
            false,
            Display::all()?.remove(0),
            Rc::new(RefCell::new(Guard::start()?)),
        ))
    }
    fn on_display(
        config: Config,
        desktop: bool,
        display: Display,
        guard: Rc<RefCell<Guard>>,
    ) -> Self {
        let path = display.config_path();
        let store = desktop.then(|| bar::Store::open(&path, &config));
        Self {
            suspended: store.as_ref().map(bar::Store::initial).unwrap_or_default(),
            store,
            display,
            config,
            desk: Desktop::default(),
            session: desktop.then(|| session::Store::open(&path)).flatten(),
            desktops: if desktop {
                virtual_desktops::Desktops::connect()
            } else {
                Default::default()
            },
            restoring: None,
            clients: HashMap::new(),
            life: Default::default(),
            bar: None,
            tabs: Default::default(),
            guard,
            handoff: Default::default(),
            pending_focus: None,
            last_fg: 0,
            warning: false,
            paused: false,
            drag: None,
            animate: true,
        }
    }

    fn suspend_bar(&mut self) {
        if let Some(mut bar) = self.bar.take() {
            self.suspended = bar.suspend();
        }
    }

    fn reset_desktop(&mut self, now: Instant) {
        self.pending_focus = None;
        self.handoff.cancel();
        self.drag = None;
        self.suspend_bar();
        self.tabs = Default::default();
        for client in self.clients.values_mut() {
            if client.original.valid() {
                client.desktop_resumed(now);
            }
        }
    }

    fn detach(&mut self, id: usize) {
        if self.pending_focus.as_ref().is_some_and(|p| p.id == id) {
            self.pending_focus = None;
        }
        if self.drag.as_ref().is_some_and(|d| d.id == id) {
            self.drag = None;
        }
        if let Some(c) = self.clients.remove(&id) {
            self.desktops.forget(id);
            self.life.forget(id, &mut self.desk, !c.original.valid());
            self.guard.borrow_mut().release(c.original);
        }
    }
    fn reconcile(&mut self, ids: Vec<usize>, fg: usize) {
        let restoring = self
            .restoring
            .is_some_and(|at| at.elapsed() < Duration::from_millis(500));
        if restoring && self.life.identity.is_empty() && self.waiting_for_desktop(&ids) {
            return;
        }
        if self.life.identity.is_empty() && self.restore_session(&ids, fg) {
            self.animate = false;
        }
        let center = match self.config.center {
            lattide_config::Center::Always => lattide_workspace::Center::Always,
            lattide_config::Center::OnOverflow => lattide_workspace::Center::OnOverflow,
            lattide_config::Center::Never => lattide_workspace::Center::Never,
        };
        self.desk.configure(
            center,
            self.config.center_single,
            &self.config.width_presets,
        );
        // Windows can foreground the taskbar target before it stops being
        // iconic. Re-evaluate that activation once the saved slot is usable.
        let mut resumed_focus = false;
        let mut membership_changed = false;
        let live: HashSet<_> = ids.iter().copied().collect();
        self.life
            .recent
            .retain(|(t, _, _)| t.elapsed() < Duration::from_secs(2));
        for id in self.clients.keys().copied().collect::<Vec<_>>() {
            let c = self.clients.get_mut(&id).unwrap();
            if !live.contains(&id)
                || !c.original.valid()
                || self
                    .life
                    .identity
                    .get(&id)
                    .is_some_and(|key| key.resolve(&self.config, &c.name).floating)
            {
                membership_changed = true;
                self.detach(id);
            } else if self.life.identity.contains_key(&id) {
                // Explorer can cloak the outgoing windows before the desktop ID changes.
                // Keep their slots in place throughout this interval.
                let h = id as HWND;
                if (restoring && !eligible(h))
                    || (attr(h, DWMWA_CLOAKED).is_some_and(|flags| flags & DWM_CLOAKED_SHELL != 0)
                        && self.desktops.switching_away(id))
                {
                    c.suspend();
                    continue;
                }
                if self.life.update(id, &mut self.desk, c) {
                    membership_changed = true;
                    resumed_focus |= id == fg;
                }
            }
        }
        let mut added = false;
        let previous = self.desk.focused();
        let mut suppress = false;
        let mut follow = None;
        let startup = self.life.identity.is_empty();
        let original_workspace = self.desk.current;
        let expanded = previous.is_some_and(|id| self.desk.expanded(id));
        for id in ids {
            let h = id as HWND;
            if self.life.identity.contains_key(&id) || !eligible(h) || fullscreen(h) {
                continue;
            }
            // A window may have been moved in Task View or its desktop closed.
            // Keep its original recovery cookie and never attach a second time.
            if !self.desktops.belongs_here(id) {
                continue;
            }
            let key = lifecycle::Identity::read(h);
            let rule = if let Some(c) = self.clients.get(&id) {
                self.desktops.forget(id);
                key.resolve(&self.config, &c.name)
            } else {
                if !self.display.contains(h) {
                    continue;
                }
                let Some(name) = exe(h) else { continue };
                if name.eq_ignore_ascii_case("lattide-settings.exe") {
                    continue;
                }
                let rule = key.resolve(&self.config, &name);
                if rule.floating {
                    continue;
                }
                let Ok(o) = self.guard.borrow_mut().attach(id) else {
                    continue;
                };
                self.clients.insert(id, Client::new(o, name));
                rule
            };
            let explicit = rule.focus_on_open;
            let newly_focused = fg == id;
            let focus = !restoring
                && match explicit {
                    Some(false) => false,
                    Some(true) if !startup => true,
                    _ => {
                        newly_focused || (startup && rule.workspace.is_none() && previous.is_none())
                    }
                };
            let workspace = rule.workspace.unwrap_or(original_workspace);
            let focus = focus && (!startup || newly_focused || workspace == self.desk.current);
            self.life.attach(id, &mut self.desk, key, |d| {
                d.add_at(
                    id,
                    rule.column_width,
                    workspace,
                    navigation::placement(rule.placement),
                    focus,
                );
                if !restoring && newly_focused && explicit == Some(false) {
                    suppress = true;
                }
                if !restoring && focus && explicit == Some(true) {
                    follow = Some(id);
                }
            });
            added = true;
        }
        self.life.groups.reconcile(
            &mut self.desk,
            &self.config.window_groups,
            membership_changed || added,
            |id| {
                let c = self.clients.get(&id)?;
                Some((c.name.as_str(), c.original.cookie))
            },
        );
        // Explorer may briefly foreground a different column while uncloaking.
        // Never let that transient choice collapse an expanded tile or scroll the strip.
        if restoring
            && !resumed_focus
            && let Some(focus) = previous
        {
            if added {
                restore_selection(&mut self.desk, focus, expanded);
            }
            self.last_fg = fg;
            return;
        }
        if let Some(pending) = self.pending_focus.take()
            && !suppress
            && follow.is_none()
            && self.life.identity.contains_key(&pending.id)
            && pending.current(
                Instant::now(),
                self.clients.get(&pending.id).map(|c| c.original.cookie),
                fg,
                last_input(),
            )
        {
            if self.life.away.get(&pending.id).is_some_and(|a| a.suspended) {
                self.pending_focus = Some(pending);
            } else {
                follow = Some(pending.id);
            }
        }
        if suppress || follow.is_some() {
            self.last_fg = fg;
            if let Some(id) = follow.or(previous) {
                self.select(id);
            } else if suppress {
                unsafe {
                    SetForegroundWindow(GetShellWindow());
                }
            }
            return;
        }
        if self.handoff.restoring_parked(
            &self.desk,
            fg,
            self.life.away.get(&fg).map(|a| a.slot.workspace),
            last_input(),
            Instant::now(),
        ) {
            // Retry after the panel closes, even if the first activation was
            // refused. Never feed a restored off-screen HWND to Desktop::focus.
            if self.last_fg != fg {
                self.activate_workspace(true);
            }
            self.last_fg = unsafe { GetForegroundWindow() } as usize;
            return;
        }
        if added && self.life.identity.contains_key(&fg) {
            self.desk.focus(fg)
        }
        let activated = resumed_focus || fg != self.last_fg;
        if let Some(a) = self.life.away.get(&fg) {
            if !a.suspended && activated {
                self.life.last_float = Some(fg);
                self.desk.command(Workspace(a.slot.workspace), false);
            }
        } else if self.life.identity.contains_key(&fg) && activated {
            self.desk.focus(fg);
        }
        self.last_fg = fg;
    }
    fn configure(&mut self, config: &Config) {
        if config.column_width != self.config.column_width {
            self.desktops.set_width(config.column_width);
            self.desk.set_width(config.column_width);
        }
        if config.title_action != self.config.title_action
            && let Some(bar) = &mut self.bar
        {
            bar.dismiss_panel();
        }
        self.config = config.clone();
    }

    fn fullscreen_here(&self, h: HWND) -> bool {
        self.display.contains(h) && fullscreen(h)
    }

    fn refresh(
        &mut self,
        ids: Vec<usize>,
        desktop: Option<windows::core::GUID>,
    ) -> Result<(), String> {
        let switched =
            desktop.is_some_and(|next| self.desktops.switch(next, &mut self.desk, &mut self.life));
        if switched {
            let now = Instant::now();
            self.reset_desktop(now);
            self.last_fg = 0;
            self.restoring = Some(now);
            for away in self.life.away.values_mut() {
                if away.floating.is_some() {
                    away.parked = true;
                }
            }
        }
        let foreground = unsafe { GetForegroundWindow() };
        self.sync_bar(foreground)?;
        self.animate = !switched && motion();
        self.reconcile(ids, foreground as usize);
        if self.life.identity.contains_key(&self.last_fg) {
            self.life.last_client = Some(self.last_fg);
        }
        Ok(())
    }
    fn sync_bar(&mut self, foreground: HWND) -> Result<(), String> {
        let show = self.config.bar && !self.fullscreen_here(foreground);
        if !show
            || self
                .bar
                .as_ref()
                .is_some_and(|b| b.floating() != self.config.bar_floating)
        {
            self.suspend_bar();
        }
        self.suspended.retain(&self.config);
        if show && self.bar.is_none() {
            let mut bar = bar::Bar::new(self.config.bar_floating)?;
            bar.resume(std::mem::take(&mut self.suspended));
            self.bar = Some(bar);
        }
        Ok(())
    }
    fn area(&self) -> Rect {
        self.work_area(self.bar.is_some())
    }
    fn work_area(&self, reserve_bar: bool) -> Rect {
        let mut area = self.display.work;
        if reserve_bar {
            let reserve = bar::reserved(&self.config, self.display.dpi);
            area[1] += reserve;
            area[3] -= reserve;
        }
        area
    }
    fn moving(&self, id: usize) -> bool {
        self.drag.as_ref().is_some_and(|d| d.id == id)
    }
    fn sync_layout(&mut self) -> bool {
        use lattide_config::WorkspaceLayout;
        let mode = self.config.workspace_layout(self.desk.current);
        self.desk.set_adaptive(mode == WorkspaceLayout::Adaptive);
        mode == WorkspaceLayout::Paged
    }
    fn render(&mut self, now: Instant, refresh: bool) -> bool {
        let paged = self.sync_layout();
        let area = self.area();
        let mut busy = false;
        if refresh {
            self.desk.fit_stacks(area, self.config.gap, |id| {
                self.clients
                    .get_mut(&id)
                    .map_or(1, |c| c.stack_minimum(now))
            });
            for (&id, a) in &mut self.life.away {
                if self.drag.as_ref().is_some_and(|d| d.id == id)
                    || !eligible(id as HWND)
                    || fullscreen(id as HWND)
                {
                    continue;
                }
                let c = self.clients.get_mut(&id).unwrap();
                busy |= a.render(
                    (self.desk.current, area),
                    c,
                    (
                        &self.config,
                        self.life.identity[&id]
                            .resolve(&self.config, &c.name)
                            .effects,
                    ),
                    self.last_fg,
                    self.paused,
                    now,
                );
            }
        }
        let single = unsafe { GetSystemMetrics(SM_CMONITORS) == 1 };
        let settings = self.config.tabs;
        let dpi = self.display.dpi;
        let show = !self.fullscreen_here(unsafe { GetForegroundWindow() });
        let snapshot = self.desk.snapshot();
        let columns: HashMap<_, _> = snapshot
            .chunk_by(|a, b| (a.workspace, a.column) == (b.workspace, b.column))
            .filter(|rows| rows[0].workspace == self.desk.current && rows[0].tabbed)
            .filter_map(|rows| rows.iter().find(|r| r.selected).map(|r| (r.id, rows)))
            .collect();
        self.tabs.begin();
        for mut t in self.desk.layout_mode(area, self.config.gap, paged) {
            if self.moving(t.id) {
                continue;
            }
            let c = self.clients.get_mut(&t.id).unwrap();
            if !eligible(t.id as HWND) || fullscreen(t.id as HWND) {
                continue;
            }
            let header = columns.get(&t.id).and_then(|rows| {
                tabs::Strip::reserve(rows, settings, dpi, &mut t.rect)
                    .map(|strip| (strip, rows[0].column))
            });
            let mut e = self.life.identity[&t.id]
                .resolve(&self.config, &c.name)
                .effects;
            e.enabled &= !self.paused;
            let mut cap = c.caps;
            cap.motion = self.animate && self.config.window_motion;
            let mut plan = e.plan(t.rect, self.last_fg == t.id, cap);
            // Let outgoing columns slide just beyond the edge they leave through.
            // Only park instantly when changing workspace or crossing a display boundary.
            let slide = t.hidden && t.on_workspace && single;
            if slide {
                plan.frame.rect[0] = if t.rect[0] < area[0] {
                    -t.rect[2] - 32
                } else {
                    unsafe { GetSystemMetrics(SM_CXSCREEN) + 32 }
                };
            }
            if cap.motion && e.enabled {
                plan.ms = c.transition_ms(plan.frame, &self.config, plan.ms);
            }
            busy |= c.render(now, plan, t.hidden && !slide, refresh, slide);
            if !t.hidden
                && show
                && let Some((strip, column)) = header
            {
                self.tabs.update(
                    strip,
                    (self.desk.current, column),
                    c,
                    &self.life.identity,
                    &self.config,
                    dpi,
                );
            }
        }
        self.tabs.end();
        busy
    }
    fn tab_action(&mut self, action: tabs::Action) {
        use tabs::Action::*;
        let (Select(id) | Close(id) | Reorder(id, _) | Detach(id)) = action;
        if !self.clients.get(&id).is_some_and(|c| c.original.valid())
            || !self
                .desk
                .snapshot()
                .iter()
                .any(|r| r.workspace == self.desk.current && r.tabbed && r.id == id)
        {
            return;
        }
        self.pending_focus = None;
        match action {
            Close(_) => unsafe {
                PostMessageW(id as HWND, WM_CLOSE, 0, 0);
            },
            Reorder(_, other) if !self.desk.reorder_tab(id, other) => {}
            Detach(_) if !self.desk.detach_tab(id) => {}
            _ => self.select(id),
        }
    }
    fn execute(&mut self, op: Operation) -> Outcome {
        match op {
            Operation::Command(cmd) => self.dispatch(cmd),
            Operation::Activate(instance) => {
                let Some(id) = self
                    .clients
                    .values()
                    .find(|c| c.original.cookie == instance && c.original.valid())
                    .map(|c| c.original.id)
                else {
                    return Outcome::Rejected;
                };
                if !self.life.identity.contains_key(&id)
                    || self
                        .life
                        .away
                        .get(&id)
                        .is_some_and(|a| a.suspended && unsafe { IsIconic(id as HWND) == 0 })
                {
                    return Outcome::Rejected;
                }
                self.select(id);
                if unsafe { GetForegroundWindow() == id as HWND } {
                    Outcome::Applied
                } else {
                    Outcome::Accepted
                }
            }
        }
    }
    fn bar_action(&mut self, action: bar::Action) -> Result<(), String> {
        use lattide_desktop_shell::switcher::Panel;
        let Some(action) = self
            .bar
            .as_mut()
            .and_then(|b| b.resolve_action(action, &self.config, self.desk.current))
        else {
            return Ok(());
        };
        match action {
            bar::Action::Custom(..) | bar::Action::PanelButton(..) | bar::Action::Requested(..) => {
                return Ok(());
            }
            bar::Action::ClosePanel(generation) => {
                // Resolve the current workspace target before dropping panel
                // ownership. A passive preview must never change foreground.
                let target = self.active_client();
                let foreground = unsafe { GetForegroundWindow() };
                if let Some(owner) = self
                    .bar
                    .as_mut()
                    .and_then(|bar| bar.close_custom(generation))
                    && let Some(id) = target
                    && !foreground.is_null()
                    && pid(foreground) == owner
                    && self.life.identity.contains_key(&id)
                    && unsafe {
                        IsWindowVisible(id as HWND) != 0
                            && IsIconic(id as HWND) == 0
                            && GetForegroundWindow() == foreground
                    }
                {
                    unsafe {
                        SetForegroundWindow(id as HWND);
                    }
                }
            }
            bar::Action::Dispatch(cmd) => {
                self.dispatch(cmd);
            }
            bar::Action::Open(Panel::Switcher)
                if self.config.title_action == lattide_config::TitleAction::Overview =>
            {
                self.dispatch(Request::Overview);
            }
            bar::Action::Open(panel) => self.open_panel(panel, false)?,
        }
        Ok(())
    }
    fn open_panel(
        &mut self,
        panel: lattide_desktop_shell::switcher::Panel,
        preview: bool,
    ) -> Result<(), String> {
        if let Some(bar) = &mut self.bar {
            let mut command = panel_command(panel.mode())?;
            bar.toggle_panel(panel, preview, &mut command, &self.config)
                .map_err(err)?;
        }
        Ok(())
    }
    fn shell_layout(&mut self) -> lattide_control::Layout {
        let snapshot = self.layout_snapshot();
        if let Some(bar) = &mut self.bar {
            bar.update(self.display.work, self.display.dpi, &self.config, &snapshot);
        }
        snapshot
    }
    fn dispatch(&mut self, cmd: Request) -> Outcome {
        let mode = match cmd {
            Request::Display(_) => return Outcome::Rejected,
            Request::Launcher => "launcher",
            Request::Center => "center",
            Request::Overview => "overview",
            Request::Settings => "settings",
            Request::Shortcuts => "shortcuts",
            Request::ToggleEffects => {
                self.paused = !self.paused;
                return Outcome::Applied;
            }
            Request::Workspace(n) => {
                if self.desk.current == usize::from(n) {
                    return Outcome::Unchanged;
                }
                self.apply_layout(Workspace(usize::from(n)), false);
                return Outcome::Applied;
            }
            Request::SetWidth(width) => {
                let active = self
                    .active_client()
                    .filter(|&id| unsafe { IsIconic(id as HWND) == 0 });
                // The request loop schedules a render and snapshot. Navigating
                // here would activate the client and steal the panel's focus.
                return set_width(&mut self.desk, active, width);
            }
            Request::Width => {
                if self.desk.focused().is_none() {
                    return Outcome::Rejected;
                }
                self.apply_layout(Width, false);
                return Outcome::Applied;
            }
        };
        if let Err(e) = settings(mode) {
            eprintln!("{e}");
            Outcome::Rejected
        } else {
            Outcome::Accepted
        }
    }
    fn key(&mut self, id: usize) -> bool {
        let key = id as u8;
        let action = match key {
            b'Q' => return false,
            b'P' | b'/' | 13 | b'C' | b'O' => {
                self.dispatch(match key {
                    13 => Request::Launcher,
                    b'C' => Request::Center,
                    b'O' => Request::Overview,
                    b'/' => Request::Shortcuts,
                    _ => Request::Settings,
                });
                return true;
            }
            b' ' => {
                let id = unsafe { GetForegroundWindow() } as usize;
                if self.life.identity.contains_key(&id)
                    && let Some(c) = self.clients.get_mut(&id)
                {
                    self.pending_focus = None;
                    self.life.toggle(id, &mut self.desk, c);
                }
                return true;
            }
            b'B' => PreviousWorkspace,
            b'U' => PreviousFocus,
            b'T' => ToggleTabs,
            b'F' => {
                self.switch_layer();
                return true;
            }
            33 | 34 => {
                self.pending_focus = None;
                self.sync_layout();
                self.desk.turn_page(self.area(), self.config.gap, key == 34);
                self.finish_navigation(false);
                return true;
            }
            b'H' => Left,
            b'L' => Right,
            b'K' => Up,
            b'J' => Down,
            b'R' => Width,
            b'M' => {
                let id = unsafe { GetForegroundWindow() } as usize;
                if let Some(a) = self.life.away.get_mut(&id)
                    && !a.suspended
                {
                    a.toggle_expand(id);
                    return true;
                }
                Maximize
            }
            b',' => Consume,
            b'.' => Expel,
            b'1'..=b'9' => Workspace((key - b'1') as usize),
            _ => return true,
        };
        self.apply_layout(action, id >= 256);
        true
    }

    fn apply_layout(&mut self, action: Action, move_window: bool) {
        self.pending_focus = None;
        if let Workspace(n) = action
            && move_window
            && let Some(a) = self.life.away.get_mut(&self.last_fg)
            && !a.suspended
        {
            a.slot.workspace = n;
            self.desk.command(Workspace(n), false);
            return;
        }
        let previous = self.desk.current;
        self.desk.command(action, move_window);
        if self.desk.current != previous {
            self.handoff
                .begin(self.desk.current, last_input(), Instant::now());
        }
        self.finish_navigation(self.desk.current != previous);
    }

    fn finish_navigation(&mut self, switched: bool) {
        self.render(Instant::now(), true);
        self.activate_workspace(switched);
        self.last_fg = unsafe { GetForegroundWindow() } as usize;
    }

    fn activate_workspace(&self, switched: bool) {
        if let Some(i) = self.desk.focused().or_else(|| {
            self.life.away.iter().find_map(|(&id, a)| {
                (!a.suspended && a.slot.workspace == self.desk.current).then_some(id)
            })
        }) {
            unsafe {
                SetForegroundWindow(i as HWND);
            }
        } else if switched
            || self
                .clients
                .contains_key(&(unsafe { GetForegroundWindow() } as usize))
        {
            unsafe {
                SetForegroundWindow(GetShellWindow());
            }
        }
    }
}
impl Drop for Manager {
    fn drop(&mut self) {
        self.tabs = Default::default();
        for id in self.clients.keys().copied().collect::<Vec<_>>() {
            self.detach(id);
        }
    }
}
pub fn run(scope: scope::Scope<'_>) -> Result<(), String> {
    let mut src = lattide_config::open(&lattide_config::path())?;
    let config = Config::parse(&src)?;
    let mut server = Server::new(&config.shortcuts)?;
    if matches!(scope, scope::Scope::Desktop)
        && let Err(e) = recovery::recover()
    {
        eprintln!("{e}");
    }
    let mut outputs = outputs::Outputs::new(config, matches!(scope, scope::Scope::Desktop))?;
    let mut events = events::Events::new();
    let mut health = if matches!(scope, scope::Scope::Desktop) {
        health::Health::new()
    } else {
        None
    };
    let mut busy = false;
    let mut due = Instant::now();

    loop {
        unsafe {
            let mut msg = MSG::default();
            while PeekMessageW(&mut msg, null_mut(), 0, 0, PM_REMOVE) != 0 {
                if msg.message == WM_QUIT {
                    outputs.save();
                    return Ok(());
                }
                if server.subscribe(&msg) {
                    continue;
                } else if let Some(request) = server.request(&msg) {
                    let outcome = outputs.execute(request.operation);
                    request.reply(outcome);
                    due = Instant::now();
                } else if msg.message == WM_HOTKEY {
                    if let Some((action, label)) = server.action(msg.wParam) {
                        let m = outputs.target();
                        if m.config.key_echo
                            && let Some(bar) = &mut m.bar
                        {
                            bar.notify(label.to_owned());
                        }
                        if !outputs.key(action) {
                            outputs.save();
                            return Ok(());
                        }
                    }
                    due = Instant::now();
                } else {
                    TranslateMessage(&msg);
                    DispatchMessageW(&msg);
                }
            }
        }
        for (id, start) in events::moves() {
            if outputs.handle_drag(id, start) {
                due = Instant::now();
            }
        }
        let moving = events::moving();
        for i in 0..outputs.screens.len() {
            let m = &mut outputs.screens[i];
            if let Some(id) = moving {
                if m.clients.contains_key(&id) && !m.moving(id) {
                    m.handle_drag(id, true);
                }
            } else if let Some(drag) = &m.drag
                && drag.since.elapsed() > Duration::from_secs(2)
                && unsafe { windows_sys::Win32::UI::Input::KeyboardAndMouse::GetAsyncKeyState(1) }
                    >= 0
            {
                let id = drag.id;
                outputs.handle_drag(id, false);
                due = Instant::now();
            }
            outputs.screens[i].preview_drag();
        }
        while let Some(action) = tabs::take() {
            let (tabs::Action::Select(id)
            | tabs::Action::Close(id)
            | tabs::Action::Reorder(id, _)
            | tabs::Action::Detach(id)) = action;
            if let Some(m) = outputs.owner(id) {
                m.tab_action(action);
                due = Instant::now();
            }
        }
        for (i, m) in outputs.screens.iter_mut().enumerate() {
            while let Some(action) = m.bar.as_ref().and_then(bar::Bar::click) {
                outputs.active = i;
                if let Err(e) = m.bar_action(action) {
                    eprintln!("{e}");
                }
                due = Instant::now();
            }
            if let Some(panel) = m.bar.as_mut().and_then(|b| b.poll_hover(&m.config)) {
                if let Err(e) = m.open_panel(panel, true) {
                    eprintln!("{e}");
                }
                due = Instant::now();
            }
        }
        let now = Instant::now();
        let refresh = now >= due
            || events.changed()
            || outputs.screens[outputs.active].last_fg != unsafe { GetForegroundWindow() } as usize;
        if refresh {
            let resumed = events.resume();
            if events.sleeping {
                for m in &mut outputs.screens {
                    m.suspend_bar();
                    m.drag = None;
                }
                std::thread::sleep(Duration::from_millis(250));
                due = now;
                continue;
            }
            if resumed {
                outputs.resume(now);
            }
            let Some(ids) = scope.collect() else {
                return Ok(());
            };
            outputs.refresh(&mut src, ids, &mut server, now)?;
            if resumed {
                for m in &mut outputs.screens {
                    m.animate = false;
                }
            }
            if let Some(h) = &mut health {
                h.sample(
                    outputs.screens.iter().map(|m| m.clients.len()).sum(),
                    if resumed { "resume" } else { "sample" },
                );
            }
            let m = outputs.target();
            let focus = m.active_client();
            let effects = focus.map(|id| {
                m.life.identity[&id]
                    .resolve(&m.config, &m.clients[&id].name)
                    .effects
            });
            server.publish(
                m.desk.current,
                m.paused,
                m.warning,
                focus.map_or(0, |i| pid(i as HWND)),
                effects.as_ref(),
            );
            due = now + Duration::from_millis(250);
        }
        let render = busy || refresh;
        busy = false;
        let mut displays = Vec::new();
        for (i, m) in outputs.screens.iter_mut().enumerate() {
            if render {
                busy |= m.render(now, refresh);
            }
            let dirty = m.bar.as_ref().is_some_and(bar::Bar::take_update);
            if !refresh && !dirty {
                continue;
            }
            let layout = m.shell_layout();
            if refresh {
                displays.push(lattide_control::DisplayLayout {
                    id: m.display.id,
                    bar: m.bar.as_ref().map(bar::Bar::owner_id),
                    layout,
                });
            }
            if refresh && i == outputs.active {
                server.publish_feeds(
                    m.bar
                        .as_ref()
                        .map(bar::Bar::feed_status)
                        .unwrap_or_default(),
                );
                server.publish_build(
                    m.bar
                        .as_ref()
                        .map(bar::Bar::build_status)
                        .unwrap_or_default(),
                );
            }
            if let Some(store) = m.store.as_mut() {
                store.sync(&m.config, m.bar.as_ref());
            }
        }
        if refresh {
            server.publish_layout(lattide_control::DesktopLayout {
                active: outputs.active,
                displays,
            });
        }
        unsafe {
            MsgWaitForMultipleObjects(
                0,
                null(),
                0,
                if busy || outputs.screens.iter().any(|m| m.drag.is_some()) {
                    12
                } else {
                    50
                },
                QS_ALLINPUT,
            );
        }
    }
}

/// Exercise the runtime without registering global keys or enumerating the user's windows.
pub(super) fn exercise(ids: &[usize]) -> Result<(), String> {
    let config = Config::parse(lattide_config::DEFAULT)?;
    let mut m = Manager::fixture(config)?;
    m.bar = Some(bar::Bar::new(false)?);
    m.animate = false;
    m.config.bar_media = false;
    m.reconcile(ids.to_vec(), ids[2]);
    if m.clients.len() != 3 {
        return Err("discovery".into());
    }
    m.render(Instant::now(), true);
    pump();
    let left = unsafe { GetSystemMetrics(SM_XVIRTUALSCREEN) };
    let right = left + unsafe { GetSystemMetrics(SM_CXVIRTUALSCREEN) };
    let parked = |id: usize| rect(id as HWND).is_some_and(|r| r[0] + r[2] <= left || r[0] >= right);
    probe::until("scroll past first", || parked(ids[0]) && !parked(ids[2]))?;
    // Simulate Explorer announcing the foreground HWND before SW_RESTORE completes.
    let h = ids[0] as HWND;
    unsafe {
        ShowWindowAsync(h, SW_SHOWMINNOACTIVE);
    }
    probe::until("taskbar minimize", || unsafe { IsIconic(h) != 0 })?;
    m.reconcile(ids.to_vec(), ids[0]);
    if m.desk.counts()[0] != 2 {
        return Err("minimized window still tiled".into());
    }
    unsafe {
        ShowWindowAsync(h, SW_SHOWNOACTIVATE);
    }
    probe::until("taskbar restore", || eligible(h))?;
    m.reconcile(ids.to_vec(), ids[0]);
    m.render(Instant::now(), true);
    if m.desk.focused() != Some(ids[0]) || m.desk.counts()[0] != 3 {
        return Err("missed taskbar activation".into());
    }
    probe::until("restored viewport", || !parked(ids[0]) && parked(ids[2]))?;
    println!("PASS taskbar restore after early foreground event");
    m.config.page_columns = true;
    m.key(34);
    probe::until("next page", || {
        parked(ids[0]) && parked(ids[1]) && !parked(ids[2])
    })?;
    m.key(33);
    probe::until("previous page", || {
        !parked(ids[0]) && !parked(ids[1]) && parked(ids[2])
    })?;
    println!("PASS next and previous page");
    m.config.page_columns = false;
    m.key(b'L' as usize);
    m.key(b',' as usize);
    probe::until("stack", || {
        let Some(a) = rect(ids[1] as HWND) else {
            return false;
        };
        let Some(b) = rect(ids[2] as HWND) else {
            return false;
        };
        a[0] == b[0]
            && a[1] + a[3] + m.config.gap == b[1]
            && a[1] == work()[1] + bar::height(m.display.dpi) + m.config.gap
    })?;
    m.key(b'J' as usize);
    m.key(b'.' as usize);
    m.key(256 + b'2' as usize);
    probe::until("workspace", || {
        parked(ids[0]) && parked(ids[1]) && !parked(ids[2])
    })?;
    if m.desk.counts()[..2] != [2, 1] {
        return Err("workspace counts".into());
    }
    m.shell_layout();
    m.bar.as_ref().unwrap().probe_click();
    let Some(bar::Action::Dispatch(hit)) = m.bar.as_ref().and_then(bar::Bar::click) else {
        return Err("bar hit test".into());
    };
    if hit != Request::Workspace(0)
        || m.bar.as_ref().and_then(bar::Bar::click).is_some()
        || m.dispatch(hit) != Outcome::Applied
    {
        return Err("bar action count".into());
    }
    let via_bar = m.layout_snapshot();
    m.key(b'2' as usize);
    m.key(b'1' as usize);
    if via_bar != m.layout_snapshot() {
        return Err("hotkey vs bar".into());
    }
    m.key(b'2' as usize);
    if m.execute(Operation::Command(Request::Workspace(0))) != Outcome::Applied
        || m.execute(Operation::Command(Request::Workspace(0))) != Outcome::Unchanged
        || via_bar != m.layout_snapshot()
    {
        return Err("IPC vs bar".into());
    }
    println!("PASS bar, keyboard and command agree on workspace and columns");
    // Emulate an unmanaged foreground panel disappearing and Windows
    // reactivating the previous client after receipt delivery.
    for destination in [2, 1] {
        let outgoing = m.desk.focused().unwrap();
        m.reconcile(ids.to_vec(), 0);
        if m.execute(Operation::Command(Request::Workspace(destination))) != Outcome::Applied {
            return Err("panel workspace dispatch".into());
        }
        m.reconcile(ids.to_vec(), outgoing);
        if m.desk.current != usize::from(destination)
            || m.desk.focused().is_some() != (destination == 1)
        {
            return Err("panel close restored the outgoing workspace".into());
        }
        m.dispatch(Request::Workspace(0));
    }
    println!("PASS panel focus handoff to empty and occupied workspaces");
    probe::until("return", || {
        !parked(ids[0]) && !parked(ids[1]) && parked(ids[2])
    })?;
    m.desk.focus(ids[0]);
    m.exercise_drop(ids[1], ids[0])?;
    m.desk.focus(ids[0]);
    m.desk.command(ToggleTabs, false);
    m.config.tabs.backdrop = Backdrop::Acrylic;
    m.render(Instant::now(), true);
    if m.tabs.is_empty() {
        return Err("tab surface missing".into());
    }
    let resources = || unsafe {
        let p = GetCurrentProcess();
        let mut n = 0;
        GetProcessHandleCount(p, &mut n);
        [
            n,
            GetGuiResources(p, GR_GDIOBJECTS),
            GetGuiResources(p, GR_USEROBJECTS),
        ]
    };
    let mut baseline = [0; 3];
    for i in 0..=100 {
        m.paused = true;
        m.render(Instant::now(), true);
        m.desk.command(Workspace(1), false);
        m.render(Instant::now(), true);
        m.paused = false;
        m.desk.command(Workspace(0), false);
        m.render(Instant::now(), true);
        pump();
        if i == 0 {
            baseline = resources();
        }
    }
    let after = resources();
    println!("100 workspace, tab and effect cycles [handles,GDI,USER] {baseline:?} -> {after:?}");
    if after.iter().zip(baseline).any(|(n, b)| *n > b + 5) {
        return Err("resource growth".into());
    }
    m.config.rules[0].exe = m.clients[&ids[0]].name.clone();
    m.reconcile(ids.to_vec(), 0);
    if !m.clients.is_empty() {
        return Err("floating rule".into());
    }
    Ok(())
}

#[test]
fn desktop_return_with_late_window_keeps_expanded_tile_until_next_toggle() {
    let mut desk = Desktop::default();
    let mut pool = virtual_desktops::Desktops::default();
    let mut life = lifecycle::Lifecycle::default();
    let area = [0, 48, 2560, 1392];
    let a = windows::core::GUID::from_u128(1);
    let b = windows::core::GUID::from_u128(2);
    pool.switch(a, &mut desk, &mut life);
    life.join(21, &mut desk, 50);
    life.join(22, &mut desk, 50);
    desk.command(Maximize, false);
    assert!(desk.expanded(22));
    pool.switch(b, &mut desk, &mut life);
    life.join(23, &mut desk, 50);
    pool.switch(a, &mut desk, &mut life);
    let focus = desk.focused().unwrap();
    let expanded = desk.expanded(focus);
    life.join(24, &mut desk, 50);
    restore_selection(&mut desk, focus, expanded);
    let layout = desk.layout(area, 6);
    let visible = layout
        .iter()
        .filter(|tile| !tile.hidden)
        .collect::<Vec<_>>();
    assert_eq!(visible.len(), 1);
    assert_eq!(visible[0].id, 22);
    assert_eq!(visible[0].rect, lattide_workspace::expanded_rect(area, 6));
    desk.command(Maximize, false);
    assert!(!desk.expanded(22));
    assert_eq!(desk.counts()[0], 3);
}

#[test]
fn pending_focus_expires_on_reuse_timeout_or_user_switch() {
    let now = Instant::now();
    let p = PendingFocus {
        id: 7,
        cookie: 55,
        since: now,
        foreground: 2,
        input: Some(10),
    };
    assert!(p.current(now, Some(55), 2, Some(11)));
    assert!(p.current(now, Some(55), 4, Some(10)));
    assert!(p.current(now, Some(55), 7, Some(11)));
    assert!(!p.current(now, Some(55), 4, Some(11)));
    assert!(!p.current(now, None, 7, Some(10)));
    assert!(!p.current(now, Some(56), 7, Some(10)));
    assert!(!p.current(now + Duration::from_secs(2), Some(55), 7, Some(10)));
}
