//! One event loop, control endpoint and recovery guard. Each output owns
//! its own workspace history, clients, virtual desktops and shell surfaces.
use super::*;
mod transfer;
mod verify;
pub(in crate::win) use verify::verify_displays;

pub(super) struct Outputs {
    pub screens: Vec<Manager>,
    pub active: usize,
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
            desktop,
            scan_at: Instant::now() + Duration::from_secs(1),
        })
    }

    pub fn save(&mut self) {
        for m in &mut self.screens {
            m.save_session();
        }
    }

    fn rescan(&mut self, displays: Vec<Display>) {
        let active = self.screens[self.active].display.id.clone();
        let mut old = std::mem::take(&mut self.screens);
        let config = old[0].config.clone();
        let guard = old[0].guard.clone();
        for display in displays {
            let m = if let Some(i) = old.iter().position(|m| m.display.id == display.id) {
                let mut m = old.swap_remove(i);
                if m.display != display {
                    if m.display.primary != display.primary {
                        let path = display.config_path();
                        m.session = session::Store::open(&path);
                        m.store = Some(bar::Store::open(&path, &config));
                    }
                    m.display = display;
                    m.reset_desktop(Instant::now());
                }
                m
            } else {
                Manager::on_display(config.clone(), self.desktop, display, guard.clone())
            };
            self.screens.push(m);
        }
        self.active = self
            .screens
            .iter()
            .position(|m| m.display.id == active)
            .unwrap_or(0);
        // Do not release the original guard token and move parked windows
        // back to a disconnected monitor. Reconcile on a surviving output.
        for mut retired in old {
            for (id, client) in retired.clients.drain() {
                let i = self.locate(id).unwrap_or(0);
                self.screens[i].clients.insert(id, client);
            }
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
            self.target();
            return self.navigate_display(action, unsafe { GetForegroundWindow() } as usize);
        }
        if let Operation::Activate(instance) = op {
            if let Some(i) = self
                .screens
                .iter()
                .position(|m| m.clients.values().any(|c| c.original.cookie == instance))
            {
                self.active = i;
                return self.screens[i].execute(op);
            }
            return Outcome::Rejected;
        }
        self.target().execute(op)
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
        if self.desktop && now >= self.scan_at {
            self.scan_at = now + Duration::from_secs(1);
            if let Ok(displays) = Display::all()
                && !self.screens.iter().map(|m| &m.display).eq(&displays)
            {
                self.rescan(displays);
            }
        }
        if let Err(e) = self.reload(src, server) {
            if !self.screens[0].warning {
                eprintln!("{e}");
            }
            for m in &mut self.screens {
                m.warning = true;
            }
        }
        self.discover(ids)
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
        Ok(())
    }
}
