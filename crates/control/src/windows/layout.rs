//! Snapshot + invalidation protocol. Only scalar values cross process boundaries.
use super::*;
use std::time::{Duration, Instant};

const REV: *const u16 = w!("lattide.layout.rev.3");
const LISTENER: *const u16 = w!("Lattide.Listener.1");
const SUBSCRIBE: u32 = WM_APP + 0x149;
const CHANGED: u32 = WM_APP + 0x14a;
const LIMIT: usize = 1024;
const MAX_DISPLAYS: usize = 64;

fn key(index: usize) -> Vec<u16> {
    format!("lattide.layout.3.{index}")
        .encode_utf16()
        .chain([0])
        .collect()
}

impl Entry {
    fn pack(&self) -> usize {
        (self.workspace + 1)
            | (usize::from(self.tabbed) << 4)
            | (usize::from(self.floating) << 5)
            | (usize::from(self.active) << 6)
            | (usize::from(self.expanded) << 7)
            | (usize::from(self.minimized) << 8)
            | (self.column.min(1023) << 9)
            | (self.row.min(1023) << 19)
            | (usize::from(self.width) << 29)
            | (usize::from(self.selected) << 37)
            | (self.rows.min(LIMIT) << 38)
    }
    fn unpack(id: usize, instance: usize, n: usize) -> Option<Self> {
        if id == 0 || instance == 0 || !(1..=9).contains(&(n & 15)) {
            return None;
        }
        Some(Self {
            id,
            instance,
            workspace: (n & 15) - 1,
            tabbed: n & 16 != 0,
            floating: n & 32 != 0,
            active: n & 64 != 0,
            expanded: n & 128 != 0,
            minimized: n & 256 != 0,
            column: (n >> 9) & 1023,
            row: (n >> 19) & 1023,
            width: (n >> 29) as u8,
            selected: n & (1 << 37) != 0,
            rows: (n >> 38) & 2047,
        })
    }
}

#[derive(Default)]
pub(super) struct Publisher {
    last: Vec<usize>,
    revision: usize,
    listeners: Vec<HWND>,
}
fn listener(h: HWND) -> bool {
    let mut name = [0; 48];
    let n = unsafe { GetClassNameW(h, name.as_mut_ptr(), name.len() as i32) };
    n > 0
        && name[..n as usize]
            .iter()
            .copied()
            .eq("Lattide.Listener.1".encode_utf16())
}
impl Server {
    pub fn publish_layout(&mut self, state: DesktopLayout) {
        let bus = &mut self.layout;
        // One revision covers the complete topology, including empty outputs.
        // Limit the number of native properties across all outputs.
        let Some(values) = encode(&state) else {
            unsafe {
                RemovePropW(self.h, REV);
            }
            bus.last.clear();
            return;
        };
        if bus.last == values {
            return;
        }
        unsafe {
            RemovePropW(self.h, REV);
            bus.revision = bus.revision.wrapping_add(1).max(1);
            for (i, &value) in values.iter().enumerate() {
                if bus.last.get(i) != Some(&value)
                    && SetPropW(self.h, key(i).as_ptr(), value as HANDLE) == 0
                {
                    bus.last.clear();
                    return;
                }
            }
            for i in values.len()..bus.last.len() {
                RemovePropW(self.h, key(i).as_ptr());
            }
            if SetPropW(self.h, REV, bus.revision as HANDLE) == 0 {
                bus.last.clear();
                return;
            }
            bus.last = values;
            bus.listeners
                .retain(|&h| listener(h) && PostMessageW(h, CHANGED, bus.revision, 0) != 0);
        }
    }
    pub fn subscribe(&mut self, msg: &MSG) -> bool {
        if msg.hwnd != self.h || msg.message != SUBSCRIBE {
            return false;
        }
        let h = msg.wParam as HWND;
        let subscribers = &mut self.layout.listeners;
        subscribers.retain(|&old| old != h && listener(old));
        if msg.lParam == 1 && subscribers.len() < 64 && listener(h) {
            subscribers.push(h);
            unsafe {
                PostMessageW(h, CHANGED, self.layout.revision, 0);
            }
        }
        true
    }
}
// Layout header, followed by each display's identity, bar, workspace
// metadata and window triples. All required properties are nonzero.
fn encode(state: &DesktopLayout) -> Option<Vec<usize>> {
    let count = state.displays.len();
    if state.active >= count || count > MAX_DISPLAYS {
        return None;
    }
    let mut values = vec![count | (state.active << 8)];
    let mut left = LIMIT;
    for display in &state.displays {
        let layout = &display.layout;
        let n = layout.windows.len().min(left);
        left -= n;
        values.extend([
            display.id.value() as usize,
            display.bar.unwrap_or(usize::MAX),
            (layout.current + 1)
                | (usize::from(layout.paused) << 4)
                | (usize::from(layout.warning) << 5)
                | (n << 8),
        ]);
        for entry in layout.windows.iter().take(n) {
            values.extend([entry.id, entry.pack(), entry.instance]);
        }
    }
    Some(values)
}

fn decode(mut next: impl FnMut() -> usize) -> Option<DesktopLayout> {
    let header = next();
    let count = header & 255;
    let active = header >> 8;
    if count > MAX_DISPLAYS || active >= count {
        return None;
    }
    let mut displays = Vec::with_capacity(count);
    let mut left = LIMIT;
    for _ in 0..count {
        let id = DisplayId::new(next() as u64)?;
        let bar = next();
        let meta = next();
        let n = meta >> 8;
        if bar == 0
            || !(1..=9).contains(&(meta & 15))
            || n > left
            || displays.iter().any(|d: &DisplayLayout| d.id == id)
        {
            return None;
        }
        left -= n;
        let mut windows = Vec::with_capacity(n);
        for _ in 0..n {
            let hwnd = next();
            let packed = next();
            windows.push(Entry::unpack(hwnd, next(), packed)?);
        }
        displays.push(DisplayLayout {
            id,
            bar: (bar != usize::MAX).then_some(bar),
            layout: Layout {
                current: (meta & 15) - 1,
                paused: meta & 16 != 0,
                warning: meta & 32 != 0,
                windows,
            },
        });
    }
    Some(DesktopLayout { active, displays })
}

pub fn layout() -> Option<Layout> {
    let mut state = desktop_layout()?;
    Some(state.displays.swap_remove(state.active).layout)
}

pub fn desktop_layout() -> Option<DesktopLayout> {
    read_layout(manager()).map(|(_, state)| state)
}

fn read_layout(h: HWND) -> Option<(usize, DesktopLayout)> {
    if h.is_null() {
        return None;
    }
    let get = |name| unsafe { GetPropW(h, name) as usize };
    for _ in 0..3 {
        let revision = get(REV);
        if revision == 0 {
            std::thread::yield_now();
            continue;
        }
        let mut index = 0;
        let state = decode(|| {
            let value = get(key(index).as_ptr());
            index += 1;
            value
        });
        if revision == get(REV) {
            return Some((revision, state?));
        }
    }
    None
}

pub fn window_executable(id: usize) -> Option<String> {
    executable(owner(id as HWND))
}

pub fn window_label(id: usize) -> String {
    let mut buf = [0; 256];
    let n = unsafe { GetWindowTextW(id as HWND, buf.as_mut_ptr(), 256) };
    if n > 0 {
        return String::from_utf16_lossy(&buf[..n as usize]);
    }
    window_executable(id).unwrap_or_else(|| "无标题窗口".into())
}

pub(super) fn owner(h: HWND) -> u32 {
    let mut pid = 0;
    unsafe { GetWindowThreadProcessId(h, &mut pid) };
    pid
}

// The host's message pump delivers invalidations. Coalesce bursts into one
// bit and never call application code from the window procedure.
unsafe extern "system" fn invalidate(h: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    if msg == CHANGED {
        unsafe { SetWindowLongPtrW(h, GWLP_USERDATA, 1) };
        return 0;
    }
    unsafe { DefWindowProcW(h, msg, wp, lp) }
}

/// One subscription belongs to one publisher and the calling message thread.
pub struct LayoutSubscription {
    server: HWND,
    pid: u32,
    client: HWND,
    revision: usize,
    check: Instant,
    targets: BTreeMap<usize, (u32, usize)>,
}

impl LayoutSubscription {
    pub fn connect() -> Result<Self, String> {
        Self::attach(manager())
    }

    fn attach(server: HWND) -> Result<Self, String> {
        let pid = owner(server);
        if pid == 0 {
            return Err("管理器未运行".into());
        }
        let client = unsafe {
            let instance = GetModuleHandleW(null());
            let class = WNDCLASSW {
                lpszClassName: LISTENER,
                lpfnWndProc: Some(invalidate),
                hInstance: instance,
                ..Default::default()
            };
            RegisterClassW(&class);
            CreateWindowExW(
                0,
                LISTENER,
                null(),
                0,
                0,
                0,
                0,
                0,
                HWND_MESSAGE,
                null_mut(),
                instance,
                null(),
            )
        };
        if client.is_null() {
            return Err("无法创建监听窗口".into());
        }
        let sub = Self {
            server,
            pid,
            client,
            revision: 0,
            check: Instant::now(),
            targets: BTreeMap::new(),
        };
        sub.subscribe()?;
        Ok(sub)
    }

    fn subscribe(&self) -> Result<(), String> {
        if unsafe { PostMessageW(self.server, SUBSCRIBE, self.client as usize, 1) } == 0 {
            return Err("无法订阅".into());
        }
        Ok(())
    }

    /// Read at most one coherent snapshot per UI tick. A missed notification
    /// (e.g. a full message queue) also warrants renewing the subscription.
    pub fn poll(&mut self) -> Result<Option<DesktopLayout>, String> {
        if owner(self.server) != self.pid {
            return Err("管理器已断开".into());
        }
        drain_client(self.client, CHANGED);
        let notified = unsafe { GetWindowLongPtrW(self.client, GWLP_USERDATA) != 0 };
        if !notified && Instant::now() < self.check {
            return Ok(None);
        }
        if notified {
            unsafe { SetWindowLongPtrW(self.client, GWLP_USERDATA, 0) };
        }
        self.check = Instant::now() + Duration::from_secs(1);
        if self.revision != 0 {
            let revision = unsafe { GetPropW(self.server, REV) as usize };
            if revision == self.revision {
                return Ok(None);
            }
            if !notified && revision != 0 {
                self.subscribe()?;
            }
        }
        let Some((revision, state)) = read_layout(self.server) else {
            self.check = Instant::now() + Duration::from_millis(80);
            return Ok(None);
        };
        self.revision = revision;
        self.targets = state
            .displays
            .iter()
            .flat_map(|d| &d.layout.windows)
            .map(|e| (e.id, (owner(e.id as HWND), e.instance)))
            .collect();
        Ok(Some(state))
    }

    pub fn activate(&self, id: usize, instance: usize) -> Result<Activation, String> {
        if owner(self.server) != self.pid {
            return Err("管理器已断开".into());
        }
        let pid = owner(id as HWND);
        if pid == 0
            || self.targets.get(&id) != Some(&(pid, instance))
            || instance >> 32 != self.pid as usize
        {
            return Err("目标窗口已关闭".into());
        }
        unsafe {
            AllowSetForegroundWindow(self.pid);
        }
        Ok(Activation {
            id,
            pid,
            instance,
            receipt: Receipt::post(self.server, instance, None)?,
            deadline: Instant::now() + Duration::from_millis(1800),
        })
    }
}

impl Drop for LayoutSubscription {
    fn drop(&mut self) {
        unsafe {
            if owner(self.server) == self.pid {
                PostMessageW(self.server, SUBSCRIBE, self.client as usize, 0);
            }
            DestroyWindow(self.client);
        }
    }
}

pub struct Activation {
    instance: usize,
    receipt: Receipt,
    id: usize,
    pid: u32,
    deadline: Instant,
}
impl Activation {
    /// A successful PostMessage is only a request. Verify actual foreground
    /// ownership as well as the manager's selection, including restored tabs.
    pub fn finished(&self, state: &DesktopLayout) -> Result<bool, String> {
        let target = self.id as HWND;
        let entry = state.displays.iter().find_map(|d| {
            d.layout
                .windows
                .iter()
                .find(|e| e.id == self.id)
                .map(|e| (e, d.layout.current))
        });
        if owner(target) != self.pid || entry.is_some_and(|(e, _)| e.instance != self.instance) {
            return Err("目标窗口已关闭".into());
        }
        match self.receipt.poll()? {
            Some(Outcome::Rejected) => return Err("目标窗口已离开布局".into()),
            None => return Ok(false),
            _ => {}
        }
        if entry.is_some_and(|(e, current)| e.active && !e.minimized && e.workspace == current)
            && unsafe { GetForegroundWindow() == target && IsIconic(target) == 0 }
        {
            return Ok(true);
        }
        if Instant::now() >= self.deadline {
            return Err(if entry.is_some() {
                "未能切换到目标窗口，请重试"
            } else {
                "目标窗口已离开布局"
            }
            .into());
        }
        Ok(false)
    }
}

pub fn watch(mut emit: impl FnMut(DesktopLayout) -> bool) -> Result<(), String> {
    let mut sub = LayoutSubscription::connect()?;
    while owner(sub.server) == sub.pid {
        match sub.poll() {
            Ok(Some(state)) => {
                if !emit(state) {
                    break;
                }
            }
            Ok(None) => (),
            Err(_) if owner(sub.server) != sub.pid => break,
            Err(err) => return Err(err),
        }
        unsafe {
            MsgWaitForMultipleObjects(0, null(), 0, 1000, QS_ALLINPUT);
            let mut msg = MSG::default();
            while PeekMessageW(&mut msg, null_mut(), 0, 0, PM_REMOVE) != 0 {
                if msg.message == WM_QUIT {
                    return Ok(());
                }
                DispatchMessageW(&msg);
            }
        }
    }
    Ok(())
}

#[test]
fn invalid_or_partial_topologies_are_not_published_as_complete() {
    let read = |values: &[usize]| {
        let mut slots = values.iter().copied();
        decode(|| slots.next().unwrap_or(0))
    };
    assert!(read(&[0]).is_none());
    assert!(read(&[1 | (1 << 8), 23, 4, 1]).is_none());
    assert!(read(&[2, 23, 4, 1, 23, 5, 2]).is_none());
    assert!(read(&[1, 23, 4, 1 | (1 << 8), 38, 1]).is_none());
    assert!(read(&[1, 23, 4, 1 | ((LIMIT + 1) << 8)]).is_none());
}

#[test]
fn metadata_roundtrip() {
    let entry = Entry {
        id: 123,
        instance: 55,
        workspace: 8,
        column: 777,
        row: 811,
        rows: LIMIT,
        selected: true,
        tabbed: true,
        floating: false,
        active: false,
        expanded: true,
        minimized: false,
        width: 67,
    };
    assert_eq!(
        Entry::unpack(entry.id, entry.instance, entry.pack()),
        Some(entry)
    );
    assert_eq!(Entry::unpack(0, 1, 1), None);
    assert_eq!(Entry::unpack(100, 1, 0), None);
}

#[test]
fn active_float_has_no_selected_tab_or_column_size() {
    let entry = Entry {
        id: 74,
        instance: 99,
        active: true,
        floating: true,
        ..Entry::default()
    };
    assert_eq!(
        Entry::unpack(entry.id, entry.instance, entry.pack()),
        Some(entry)
    );
}

#[test]
fn subscription_coalesces_recovers_and_rejects_stale_targets() {
    let mut server = super::test_server();
    let h = server.h;
    let mut sub = LayoutSubscription::attach(h).unwrap();
    let mut msg = MSG::default();
    assert_ne!(
        unsafe { PeekMessageW(&mut msg, h, SUBSCRIBE, SUBSCRIBE, PM_REMOVE) },
        0
    );
    assert!(server.subscribe(&msg));
    let desktop = |layout| DesktopLayout {
        active: 1,
        displays: vec![
            DisplayLayout {
                id: DisplayId::new(1).unwrap(),
                bar: None,
                layout: Layout::default(),
            },
            DisplayLayout {
                id: DisplayId::new(u64::MAX).unwrap(),
                bar: Some(200),
                layout,
            },
        ],
    };
    let publish = |server: &mut Server, current| {
        server.publish_layout(desktop(Layout {
            current,
            ..Layout::default()
        }))
    };
    publish(&mut server, 0);
    assert_eq!(sub.poll().unwrap().unwrap().displays[1].layout.current, 0);
    // Stall this real message-only consumer past the default Windows queue
    // limit. If posting fails the publisher drops it; the reader resyncs.
    for i in 0..16384 {
        publish(&mut server, (i + 1) % 9);
    }
    publish(&mut server, 2);
    // No external message pump. Even with the fallback far away, consume
    // notifications queued to this client.
    sub.check = Instant::now() + Duration::from_secs(60);
    assert_eq!(sub.poll().unwrap().unwrap().displays[1].layout.current, 2);
    assert!(sub.poll().unwrap().is_none());
    // Also exercise the missed-notification path on hosts with larger queues.
    server.layout.listeners.clear();
    publish(&mut server, 3);
    sub.check = Instant::now();
    assert_eq!(sub.poll().unwrap().unwrap().displays[1].layout.current, 3);
    assert_ne!(
        unsafe { PeekMessageW(&mut msg, h, SUBSCRIBE, SUBSCRIBE, PM_REMOVE) },
        0
    );
    assert!(server.subscribe(&msg));
    assert_eq!(server.layout.listeners, vec![sub.client]);
    publish(&mut server, 4);
    sub.check = Instant::now() + Duration::from_secs(60);
    assert_eq!(sub.poll().unwrap().unwrap().displays[1].layout.current, 4);
    assert!(sub.poll().unwrap().is_none());
    assert!(sub.activate(h as usize, 1).is_err());
    let instance = ((std::process::id() as usize) << 32) | 10;
    let mut state = desktop(Layout {
        windows: vec![Entry {
            id: h as usize,
            instance,
            ..Entry::default()
        }],
        ..Layout::default()
    });
    server.publish_layout(state.clone());
    sub.check = Instant::now();
    assert_eq!(sub.poll().unwrap(), Some(state.clone()));
    assert!(sub.activate(h as usize, instance + 1).is_err());
    // A non-active screen can change without replacing the active one.
    state.active = 0;
    server.publish_layout(state.clone());
    assert_eq!(sub.poll().unwrap(), Some(state.clone()));
    state.displays[1].layout.current = 7;
    server.publish_layout(state.clone());
    assert_eq!(sub.poll().unwrap(), Some(state.clone()));
    let mut request = sub.activate(h as usize, instance).unwrap();
    assert_eq!(request.finished(&state), Ok(false));
    let mut msg = MSG::default();
    assert_ne!(
        unsafe { PeekMessageW(&mut msg, h, receipt::REQUEST, receipt::REQUEST, PM_REMOVE) },
        0
    );
    let action = server.request(&msg).unwrap();
    assert_eq!(action.operation, Operation::Activate(instance));
    assert!(server.request(&msg).is_none());
    action.reply(Outcome::Accepted);
    assert_eq!(request.receipt.wait(), Ok(Outcome::Accepted));
    state.displays[1].layout.windows[0].instance += 1;
    assert!(request.finished(&state).is_err());
    request.deadline = Instant::now();
    assert!(request.finished(&DesktopLayout::default()).is_err());
    state.displays.pop();
    server.publish_layout(state.clone());
    assert_eq!(sub.poll().unwrap(), Some(state));
    assert!(sub.activate(h as usize, instance).is_err());
    assert!(unsafe { GetPropW(h, key(4).as_ptr()).is_null() });
    drop(server);
    assert!(sub.poll().is_err());
    assert!(sub.activate(h as usize, 1).is_err());
}
