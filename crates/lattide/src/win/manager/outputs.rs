//! One event loop, control endpoint and recovery guard. Each output owns
//! its own workspace history, clients, virtual desktops and shell surfaces.
use super::*;
mod topology;
mod transfer;
mod verify;
pub(in crate::win) use verify::verify_displays;

pub(super) struct Outputs {
    pub screens: Vec<Manager>,
    pub active: usize,
    removed: HashMap<lattide_control::DisplayId, topology::Removed>,
    desktop: bool,
    scan_at: Instant,
}

impl Outputs {
    pub fn new(config: Config, desktop: bool) -> Result<Self, String> {
        let mut displays = Display::all()?;
        if !desktop {
            displays.truncate(1);
        }
        Self::create(config, desktop, displays)
    }

    fn create(config: Config, desktop: bool, displays: Vec<Display>) -> Result<Self, String> {
        let guard = Rc::new(RefCell::new(Guard::start()?));
        let screens = displays
            .into_iter()
            .map(|display| Manager::on_display(config.clone(), desktop, display, guard.clone()))
            .collect();
        Ok(Self {
            screens,
            active: 0,
            removed: HashMap::new(),
            desktop,
            scan_at: Instant::now() + Duration::from_secs(1),
        })
    }

    pub fn save(&mut self) {
        for m in &mut self.screens {
            m.save_session();
        }
    }

    fn locate(&self, id: usize) -> Option<usize> {
        // An inactive tab can be parked outside the entire virtual screen.
        // Its owning strip takes precedence over temporary HWND coordinates.
        self.screens
            .iter()
            .position(|m| m.clients.contains_key(&id))
            .or_else(|| self.physical(id))
    }

    fn physical(&self, id: usize) -> Option<usize> {
        let monitor = unsafe { MonitorFromWindow(id as HWND, MONITOR_DEFAULTTONULL) };
        self.screens
            .iter()
            .position(|m| m.display.handle == monitor)
    }

    pub fn owner(&mut self, id: usize) -> Option<&mut Manager> {
        let i = self
            .screens
            .iter()
            .position(|m| m.clients.contains_key(&id))?;
        self.screens.get_mut(i)
    }

    pub fn target(&mut self) -> &mut Manager {
        let fg = unsafe { GetForegroundWindow() };
        if !fg.is_null()
            && fg != unsafe { GetShellWindow() }
            && fg != unsafe { GetDesktopWindow() }
            && let Some(i) = self.locate(fg as usize)
        {
            self.active = i;
        }
        &mut self.screens[self.active]
    }

    pub fn execute(&mut self, op: Operation) -> Outcome {
        if let Operation::Command(Request::Display(action)) = op {
            // A dock can disappear between periodic scans. Never execute a
            // targeted command against a stale monitor handle or work area.
            if Request::Display(action).target().is_some()
                && self.desktop
                && !Display::all()
                    .is_ok_and(|live| self.screens.iter().map(|m| &m.display).eq(&live))
            {
                self.scan_at = Instant::now();
                return Outcome::Rejected;
            }
            self.target();
            return self.navigate_display(action, unsafe { GetForegroundWindow() } as usize);
        }
        if let Operation::Activate(instance) = op {
            if let Some(i) = self
                .screens
                .iter()
                .position(|m| m.clients.values().any(|c| c.original.cookie == instance))
            {
                let outcome = self.screens[i].execute(op);
                if outcome != Outcome::Rejected {
                    self.focus_output(i);
                }
                return outcome;
            }
            return Outcome::Rejected;
        }
        self.target().execute(op)
    }

    // A delayed restore or handoff on another output must not supersede
    // this selection. Keep the destination's own pending restore intact.
    fn focus_output(&mut self, to: usize) {
        self.active = to;
        for (i, screen) in self.screens.iter_mut().enumerate() {
            if i != to {
                screen.cancel_focus();
            }
        }
    }

    fn reload(&mut self, src: &mut String, server: &mut Server) -> Result<(), String> {
        let s = std::fs::read_to_string(lattide_config::path()).map_err(|e| {
            src.clear();
            e.to_string()
        })?;
        if s == *src {
            return Ok(());
        }
        *src = s;
        let config = Config::parse(src)?;
        if config.shortcuts != self.screens[0].config.shortcuts {
            server.apply(&config.shortcuts)?;
        }
        for m in &mut self.screens {
            m.configure(&config);
            m.warning = false;
        }
        Ok(())
    }

    fn scan_displays(&mut self, now: Instant) -> bool {
        // Windows can restore a minimized window to a returning monitor
        // before the periodic scan. Reclaim it before laying out the fallback.
        let count = unsafe { GetSystemMetrics(SM_CMONITORS) };
        if now < self.scan_at && (count <= 0 || count as usize == self.screens.len()) {
            return false;
        }
        self.scan_at = now + Duration::from_secs(1);
        if let Ok(displays) = Display::all()
            && !self.screens.iter().map(|m| &m.display).eq(&displays)
        {
            self.rescan(displays);
            return true;
        }
        false
    }

    pub fn refresh(
        &mut self,
        src: &mut String,
        ids: Vec<usize>,
        server: &mut Server,
        now: Instant,
    ) -> Result<(), String> {
        if !self.screens[0].guard.borrow_mut().alive() {
            return Err("恢复进程已退出".into());
        }
        let changed = self.desktop && self.scan_displays(now);
        if let Err(e) = self.reload(src, server) {
            if !self.screens[0].warning {
                eprintln!("{e}");
            }
            for m in &mut self.screens {
                m.warning = true;
            }
        }
        self.discover(ids)?;
        if changed {
            for m in &mut self.screens {
                m.animate = false;
            }
        }
        Ok(())
    }

    fn discover(&mut self, ids: Vec<usize>) -> Result<(), String> {
        let fg = unsafe { GetForegroundWindow() } as usize;
        let desktop = self.screens[0].desktops.detect(fg, &ids);
        // On clean exit the guard restores the initial native coordinates.
        // A matching checkpoint can therefore belong to a different output.
        let key = desktop
            .map_or_else(|| self.screens[0].desktops.current_id(), |d| d.to_u128())
            .to_string();
        let mut saved = HashMap::new();
        for (index, m) in self.screens.iter().enumerate() {
            if let Some(store) = &m.session {
                for id in store.marked(&key) {
                    saved.insert(id, index);
                }
            }
        }
        let mut groups = vec![Vec::new(); self.screens.len()];
        for id in ids {
            if let Some(index) = self
                .screens
                .iter()
                .position(|m| m.clients.contains_key(&id))
                .or_else(|| saved.get(&id).copied())
                .or_else(|| self.physical(id))
            {
                groups[index].push(id);
            }
        }
        for (m, ids) in self.screens.iter_mut().zip(groups) {
            m.refresh(ids, desktop)?;
        }
        self.removed.retain(|_, removed| {
            removed.cookies.retain(|id, cookie| {
                self.screens.iter().any(|m| {
                    m.clients
                        .get(id)
                        .is_some_and(|c| c.original.cookie == *cookie)
                })
            });
            !removed.cookies.is_empty()
        });
        Ok(())
    }
}
