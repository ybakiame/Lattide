//! Voluntary manager restarts only. Native recovery owns a separate journal
//! and always runs before we consider a saved workspace.
mod verify;
use super::*;
use lattide_workspace::SavedLayout;
use lifecycle::{Away, Identity, Lifecycle};
use serde::{Deserialize, Serialize};
use std::{
    fs,
    hash::{DefaultHasher, Hash, Hasher},
    io::{Read, Write},
    path::PathBuf,
};
pub(in crate::win) use verify::verify_restart;
use windows_sys::Win32::System::RemoteDesktop::ProcessIdToSessionId;

const MARK: *const u16 = w!("Lattide.Workspace.1");
const VERSION: u32 = 1;
const MAX_BYTES: u64 = 4 * 1024 * 1024;

#[derive(Serialize, Deserialize)]
struct Window {
    pid: u32,
    started: u64,
    cookie: usize,
    floating: Option<Rect>,
    bounds: Option<Rect>,
    expanded: bool,
    rule_workspace: Option<usize>,
}

impl Window {
    fn matches(&self, id: usize) -> bool {
        self.cookie != 0
            && pid(id as HWND) == self.pid
            && unsafe { GetPropW(id as HWND, MARK) as usize == self.cookie }
            && recovery::started(self.pid) == Some(self.started)
    }

    fn unmark(&self, id: usize) {
        if self.matches(id) {
            unsafe {
                RemovePropW(id as HWND, MARK);
            }
        }
    }
}

#[derive(Serialize, Deserialize)]
struct Saved {
    layout: SavedLayout,
    windows: HashMap<usize, Window>,
    groups: u64,
}

#[derive(Serialize, Deserialize)]
struct File {
    version: u32,
    desktops: HashMap<String, Saved>,
}

pub(super) struct Store {
    path: PathBuf,
    file: File,
}

fn fingerprint(value: impl Hash) -> u64 {
    let mut hash = DefaultHasher::new();
    value.hash(&mut hash);
    hash.finish()
}

fn groups(config: &Config) -> u64 {
    fingerprint(serde_json::to_vec(&config.window_groups).unwrap_or_default())
}

impl Store {
    pub(super) fn open(path: &std::path::Path) -> Option<Self> {
        let mut session = 0;
        if unsafe { ProcessIdToSessionId(std::process::id(), &mut session) } == 0 {
            return None;
        }
        let root = PathBuf::from(std::env::var_os("LOCALAPPDATA")?).join("Lattide/layouts");
        let key = fingerprint(path.canonicalize().unwrap_or_else(|_| path.to_owned()));
        Some(Self::read(root.join(format!("{session}-{key:016x}.json"))))
    }

    pub(super) fn read(path: PathBuf) -> Self {
        let load = || -> Option<File> {
            let mut bytes = Vec::new();
            fs::File::open(&path)
                .ok()?
                .take(MAX_BYTES + 1)
                .read_to_end(&mut bytes)
                .ok()?;
            if bytes.len() as u64 > MAX_BYTES {
                return None;
            }
            serde_json::from_slice(&bytes).ok()
        };
        let file = load()
            .filter(|f| f.version == VERSION)
            .unwrap_or_else(|| File {
                version: VERSION,
                desktops: HashMap::new(),
            });
        Self { path, file }
    }

    pub(super) fn marked(&self, key: &str) -> impl Iterator<Item = usize> {
        self.file
            .desktops
            .get(key)
            .into_iter()
            .flat_map(|s| &s.windows)
            .filter_map(|(&id, w)| w.matches(id).then_some(id))
    }

    fn write(&self) -> Result<(), String> {
        if self.file.desktops.is_empty() {
            return match fs::remove_file(&self.path) {
                Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(err(e)),
                _ => Ok(()),
            };
        }
        let parent = self.path.parent().ok_or("layout directory")?;
        fs::create_dir_all(parent).map_err(err)?;
        let data = serde_json::to_vec(&self.file).map_err(|e| e.to_string())?;
        if data.len() as u64 > MAX_BYTES {
            return Err("workspace snapshot too large".into());
        }
        let mut tmp = tempfile::NamedTempFile::new_in(parent).map_err(err)?;
        tmp.write_all(&data).map_err(err)?;
        tmp.as_file().sync_all().map_err(err)?;
        tmp.persist(&self.path).map_err(|e| e.to_string())?;
        Ok(())
    }
}

pub(super) fn fit_float([x, y, w, h]: Rect, [left, top, width, height]: Rect) -> Rect {
    let w = w.clamp(1, width.max(1));
    let h = h.clamp(1, height.max(1));
    [
        x.clamp(left, left + width.max(w) - w),
        y.clamp(top, top + height.max(h) - h),
        w,
        h,
    ]
}

impl Manager {
    fn capture(&self, desk: &Desktop, life: &Lifecycle) -> Saved {
        let layout = desk.save_layout(life.away.iter().map(|(&id, a)| (id, a.slot.clone())));
        let windows = life
            .identity
            .iter()
            .filter_map(|(&id, identity)| {
                let client = self.clients.get(&id)?;
                let o = client.original;
                let started = recovery::started(o.pid)?;
                if !o.valid() || unsafe { SetPropW(id as HWND, MARK, o.cookie as HANDLE) } == 0 {
                    return None;
                }
                let away = life.away.get(&id);
                Some((
                    id,
                    Window {
                        pid: o.pid,
                        started,
                        cookie: o.cookie,
                        floating: away.and_then(|a| a.floating),
                        bounds: life.bounds.get(&id).copied(),
                        expanded: away.is_some_and(|a| a.expanded),
                        rule_workspace: identity.resolve(&self.config, &client.name).workspace,
                    },
                ))
            })
            .collect();
        Saved {
            layout,
            windows,
            groups: groups(&self.config),
        }
    }

    pub(super) fn save_session(&mut self) {
        let Some(mut store) = self.session.take() else {
            return;
        };
        // Preserve desktops that Explorer has not switched to since startup.
        let desktops = &mut store.file.desktops;
        desktops.retain(|_, d| d.windows.iter().any(|(&id, w)| w.matches(id)));
        for (key, desk, life) in self.desktops.inactive().chain(std::iter::once((
            self.desktops.current_id(),
            &self.desk,
            &self.life,
        ))) {
            if !life.identity.is_empty() {
                desktops.insert(key.to_string(), self.capture(desk, life));
            }
        }
        if let Err(e) = store.write() {
            eprintln!("workspace save: {e}");
            for saved in store.file.desktops.values() {
                for (&id, w) in &saved.windows {
                    w.unmark(id);
                }
            }
        }
    }

    fn resume_client(&mut self, id: usize, saved: &Window) -> Option<Identity> {
        let h = id as HWND;
        if !saved.matches(id)
            || !manageable(h, true)
            || fullscreen(h)
            || !self.desktops.belongs_here(id)
            || self.clients.contains_key(&id)
        {
            return None;
        }
        let identity = Identity::read(h);
        let name = exe(h)?;
        let rule = identity.resolve(&self.config, &name);
        if rule.floating
            || rule.workspace != saved.rule_workspace
            || name.eq_ignore_ascii_case("lattide-settings.exe")
        {
            return None;
        }
        let original = self.guard.borrow_mut().attach(id).ok()?;
        if !saved.matches(id) || !original.valid() {
            self.guard.borrow_mut().release(original);
            return None;
        }
        self.clients.insert(id, Client::new(original, name));
        Some(identity)
    }

    // Explorer can publish the incoming desktop ID before it uncloaks its
    // windows. Keep the one-shot checkpoint intact during the switch grace
    // period, including when only a subset is visible on the first pass.
    pub(super) fn waiting_for_desktop(&self, ids: &[usize]) -> bool {
        let Some(store) = &self.session else {
            return false;
        };
        let Some(saved) = store
            .file
            .desktops
            .get(&self.desktops.current_id().to_string())
        else {
            return false;
        };
        saved.windows.iter().any(|(&id, w)| {
            w.matches(id)
                && (!ids.contains(&id)
                    || attr(id as HWND, DWMWA_CLOAKED).is_some_and(|v| v & DWM_CLOAKED_SHELL != 0)
                    || self.desktops.on_current(id) == Some(false))
        })
    }

    pub(super) fn restore_session(&mut self, ids: &[usize], fg: usize) -> bool {
        let key = self.desktops.current_id().to_string();
        let Some(saved) = self
            .session
            .as_mut()
            .and_then(|s| s.file.desktops.remove(&key))
        else {
            return false;
        };
        let Some(mut desk) = saved.layout.restore() else {
            return false;
        };
        let live: HashSet<_> = ids.iter().copied().collect();
        let mut life = Lifecycle::default();
        for row in desk.snapshot() {
            let id = row.id;
            if live.contains(&id)
                && let Some(w) = saved.windows.get(&id)
                && let Some(identity) = self.resume_client(id, w)
            {
                life.identity.insert(id, identity);
                if let Some(bounds) = w.bounds {
                    life.bounds.insert(id, fit_float(bounds, self.area()));
                }
            } else {
                desk.remove(id);
            }
        }
        // A token is consumed once, including rejected rows. The normal
        // discovery pass can now place new clients and apply changed rules.
        for (&id, w) in &saved.windows {
            w.unmark(id);
        }
        if let Some(store) = &self.session
            && let Err(e) = store.write()
        {
            eprintln!("workspace snapshot cleanup: {e}");
        }
        if life.identity.is_empty() {
            return false;
        }
        for row in desk.snapshot() {
            let id = row.id;
            let w = &saved.windows[&id];
            let suspended = unsafe { IsIconic(id as HWND) != 0 };
            if (suspended || w.floating.is_some())
                && let Some(slot) = desk.take(id)
            {
                life.away.insert(
                    id,
                    Away {
                        slot,
                        floating: w.floating.map(|r| fit_float(r, self.area())),
                        expanded: w.expanded,
                        parked: true,
                        suspended,
                    },
                );
            }
        }
        if groups(&self.config) == saved.groups {
            life.groups
                .remember(&mut desk, &self.config.window_groups, |id| {
                    let c = self.clients.get(&id)?;
                    Some((&c.name, c.original.cookie))
                });
        }
        if life
            .away
            .get(&fg)
            .is_some_and(|a| a.floating.is_some() && !a.suspended)
        {
            life.last_float = Some(fg);
        }
        self.desk = desk;
        self.life = life;
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn malformed_or_incompatible_file_falls_back_without_overwriting() {
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join("layout.json");
        let mut store = Store::read(path.clone());
        store.file.desktops.insert(
            "123".into(),
            Saved {
                layout: Desktop::default().save_layout([]),
                windows: HashMap::new(),
                groups: 1,
            },
        );
        store.write().unwrap();
        assert!(Store::read(path.clone()).file.desktops.contains_key("123"));
        store.file.version += 1;
        store.write().unwrap();
        assert!(Store::read(path.clone()).file.desktops.is_empty());
        fs::write(&path, b"{").unwrap();
        assert!(Store::read(path.clone()).file.desktops.is_empty());
        assert_eq!(fs::read(path).unwrap(), b"{");
    }

    #[test]
    fn consuming_one_desktop_leaves_the_other_for_later() {
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join("layout.json");
        let mut store = Store::read(path.clone());
        for id in ["1", "2"] {
            store.file.desktops.insert(
                id.into(),
                Saved {
                    layout: Desktop::default().save_layout([]),
                    windows: HashMap::new(),
                    groups: 1,
                },
            );
        }
        store.write().unwrap();
        store.file.desktops.remove("2");
        store.write().unwrap();
        let mut next = Store::read(path.clone());
        assert_eq!(next.file.desktops.len(), 1);
        assert!(next.file.desktops.remove("1").is_some());
        next.write().unwrap();
        assert!(!path.exists());
    }

    #[test]
    fn floats_stay_reachable_after_display_changes() {
        assert_eq!(
            fit_float([2000, -60, 400, 300], [0, 48, 1280, 900]),
            [880, 48, 400, 300]
        );
        assert_eq!(
            fit_float([-9999, 30, 3440, 1440], [0, 48, 1280, 900]),
            [0, 48, 1280, 900]
        );
    }
}
