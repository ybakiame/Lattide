//! Shared transport for the authoring preview and the desktop. Compiling is
//! also out of process. Only a validated first frame can replace a live view.
mod binding;
/// Asset drafts use a private, validated project directory. The compiler
/// protocol never needs to carry image data.
pub enum Draft {
    Sources(String),
    Folder(tempfile::TempDir),
}
use super::Data;
use lattide_config::services::{Command as ServiceCommand, Receipt, Snapshot};
use lattide_config::widget_data::{MediaCommand, Subscriptions};
use lattide_config::{ExtensionRef, WidgetAction, WidgetNode, WidgetPermission as Permission};
use serde::{Deserialize, Serialize};
use std::{
    io::{BufRead, BufReader, Read, Write},
    process::{Child, Command, Stdio},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc::{self, Receiver, SyncSender},
    },
    thread,
    time::{Duration, Instant},
};

pub type Wake = Arc<dyn Fn() + Send + Sync>;

// Up to 64 KiB of UI plus an optional 4 KiB state object and its envelope.
const MAX_FRAME: usize = 68 * 1024 + 32;
pub type Checkpoint = serde_json::Map<String, serde_json::Value>;

#[derive(Debug, Clone, PartialEq, Eq, Default, Deserialize, Serialize)]
pub struct Frame {
    #[serde(
        default,
        skip_serializing_if = "lattide_config::widget_data::PanelNames::is_empty"
    )]
    pub panels: lattide_config::widget_data::PanelNames,
    pub bar: Vec<WidgetNode>,
    #[serde(default)]
    pub popup: Vec<WidgetNode>,
    #[serde(default)]
    pub sidebar: Vec<WidgetNode>,
    #[serde(default)]
    pub action: Option<WidgetAction>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub media_command: Option<MediaCommand>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub service_command: Option<ServiceCommand>,
    #[serde(skip)]
    service_keys: Vec<u32>,
    #[serde(skip)]
    pub generation: u64,
    #[serde(skip)]
    control_group: u64,
    pub subscriptions: Option<Subscriptions>,
    #[serde(skip_serializing)]
    pub checkpoint: Option<Checkpoint>,
}

impl Frame {
    #[cfg(any(windows, test))]
    fn wheel_output(&self, data: &Data, project: &ExtensionRef) -> Option<u32> {
        let [root] = self.bar.as_slice() else {
            return None;
        };
        let id = root.volume_wheel?;
        let cmd = ServiceCommand::Level(id, 0);
        (!data.preview
            && cmd.allowed(&project.permissions)
            && self.service_keys == service_keys(data)
            && self.service_keys.contains(&id)
            && data.services.iter().any(|s| {
                s.supports(cmd)
                    && s.items.iter().any(|r| {
                        r.id == id && r.primary && r.kind == lattide_config::services::Kind::Output
                    })
            }))
        .then_some(id)
    }
    pub fn panel(&self, pinned: bool) -> &[WidgetNode] {
        if pinned && !self.sidebar.is_empty() {
            &self.sidebar
        } else if !self.popup.is_empty() {
            &self.popup
        } else if !self.sidebar.is_empty() {
            &self.sidebar
        } else {
            &self.bar
        }
    }
    /// Only the visible surface and a permission-filtered snapshot may
    /// keep the media reader alive, including while artwork is pending.
    pub fn cover_generation(&self, pinned: bool, filtered: &Data) -> Option<u64> {
        fn has_cover(nodes: &[WidgetNode]) -> bool {
            nodes.iter().any(|n| {
                if n.visible == Some(false) {
                    return false;
                }
                n.kind == lattide_config::NodeKind::Cover
                    || n.fill == Some(lattide_config::WidgetFill::Cover)
                    || n.tone == Some(lattide_config::WidgetTone::Cover)
                    || has_cover(&n.children)
            })
        }
        let generation = filtered.player.as_ref()?.generation;
        (generation != 0 && self.generation == generation && has_cover(self.panel(pinned)))
            .then_some(generation)
    }
    /// Invalidate delayed ordinal clicks on repin, control changes or player replacement.
    /// Progress-only updates leave the token intact.
    pub fn button_token(&self, pinned: bool) -> usize {
        self.panel_token(pinned, self.generation, false)
    }
    #[cfg(any(windows, test))]
    pub fn mount_token(&self, pinned: bool) -> usize {
        self.panel_token(pinned, self.control_group, true)
    }
    fn panel_token(&self, pinned: bool, identity: u64, mount: bool) -> usize {
        use std::hash::{DefaultHasher, Hash, Hasher};
        let mut hash = DefaultHasher::new();
        let panel = if pinned && !self.sidebar.is_empty() || self.popup.is_empty() {
            self.panels.sidebar
        } else {
            self.panels.popup
        };
        // Actions always use the complete ordered token. Only keyed views
        // can reconcile changing routes inside the existing native mount.
        if mount
            && WidgetNode::of_kind(self.panel(pinned), lattide_config::NodeKind::List)
                .iter()
                .any(|n| n.keyed)
        {
            (identity, pinned, panel.map(|p| p.id), "keyed").hash(&mut hash);
            return hash.finish() as usize & (usize::MAX >> 16);
        }
        (identity, pinned, panel.map(|p| p.id), &self.service_keys).hash(&mut hash);
        if !mount {
            for node in WidgetNode::of_kind(self.panel(pinned), lattide_config::NodeKind::Reveal) {
                node.visible.hash(&mut hash);
            }
        }
        for node in WidgetNode::buttons(self.panel(pinned)) {
            (
                node.id,
                node.action.key(),
                node.disabled,
                node.checked.filter(|_| !mount),
            )
                .hash(&mut hash);
            if node.id.is_none() {
                (&node.text, &node.icon).hash(&mut hash);
            }
        }
        for node in WidgetNode::of_kind(self.panel(pinned), lattide_config::NodeKind::Slider) {
            (
                node.id,
                node.disabled,
                node.target,
                node.bind,
                node.volume_wheel,
            )
                .hash(&mut hash);
        }
        hash.finish() as usize & (usize::MAX >> 16)
    }

    pub fn slider_change(&self, surface: &str, input: u16) -> Option<(&WidgetNode, u8)> {
        let nodes = match surface {
            "popup" => &self.popup,
            "sidebar" => &self.sidebar,
            _ => return None,
        };
        let index = usize::from(input & 255).checked_sub(1)?;
        let value = (input >> 8).checked_sub(1)?;
        let sliders = WidgetNode::of_kind(nodes, lattide_config::NodeKind::Slider);
        let node = *sliders.get(index)?;
        (!node.disabled && value <= 100).then_some((node, value as u8))
    }

    fn validate(&self) -> Result<(), Diagnostic> {
        self.panels
            .validate(!self.popup.is_empty(), !self.sidebar.is_empty())
            .map_err(Diagnostic::new)?;
        if self
            .checkpoint
            .as_ref()
            .is_some_and(|v| serde_json::to_vec(v).map_or(true, |s| s.len() > 4096))
        {
            return Err(Diagnostic::new("状态超限"));
        }
        if WidgetNode::panel_only(&self.bar) {
            return Err(Diagnostic::new("顶栏含面板专用控件"));
        }
        for nodes in [&self.bar, &self.popup, &self.sidebar] {
            lattide_config::validate_widget_nodes(nodes).map_err(Diagnostic::new)?;
        }
        Ok(())
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct Diagnostic {
    pub error: String,
    #[serde(default)]
    pub file: String,
    #[serde(default)]
    pub line: usize,
    #[serde(default)]
    pub column: usize,
}
impl Diagnostic {
    pub(super) fn new(e: impl ToString) -> Self {
        Self {
            error: e.to_string(),
            file: String::new(),
            line: 1,
            column: 1,
        }
    }
}

pub use lattide_config::widget_data::filtered;

type Reply = Result<Option<Frame>, Diagnostic>;
pub(super) struct Process(pub(super) Child);
impl Drop for Process {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}
#[derive(Debug, PartialEq, Eq)]
pub enum Request {
    Desktop(WidgetAction),
    Media(u64, MediaCommand),
    Service(ServiceCommand),
}

// Associate replies with the host's snapshot, never an identifier chosen by JS.
#[derive(Default)]
struct Permit {
    service_keys: Vec<u32>,
    services: Vec<Snapshot>,
    service_permissions: Vec<Permission>,
    actions: bool,
    media: bool,
    volume: bool,
    slider: Option<u8>,
    slider_target: Option<u32>,
    slider_binding: Option<lattide_config::WidgetBinding>,
    generation: u64,
    control_group: u64,
}
fn service_keys(data: &Data) -> Vec<u32> {
    data.services
        .iter()
        .flat_map(|s| {
            s.items
                .iter()
                .take(lattide_config::services::SCRIPT_ROWS)
                .map(|i| i.id)
        })
        .collect()
}
impl Permit {
    fn for_input(p: &ExtensionRef, d: &Data, allow: bool) -> Self {
        let generation = d.player.as_ref().map_or(0, |t| t.generation);
        Self {
            service_keys: service_keys(d),
            services: if allow && !d.preview {
                d.services.clone()
            } else {
                vec![]
            },
            service_permissions: if allow { p.permissions.clone() } else { vec![] },
            actions: allow && p.permissions.contains(&Permission::Actions),
            volume: p.permissions.contains(&Permission::MediaVolume),
            slider: None,
            slider_target: None,
            slider_binding: None,
            media: allow
                && generation != 0
                && p.permissions.contains(&Permission::Media)
                && p.permissions.contains(&Permission::MediaControl),
            generation,
            control_group: d.player.as_ref().map_or(0, |t| t.control_group),
        }
    }
    fn apply(self, f: &mut Frame) {
        f.generation = self.generation;
        f.control_group = self.control_group;
        f.service_keys = self.service_keys;
        let conflict = [
            f.action.is_some(),
            f.media_command.is_some(),
            f.service_command.is_some(),
        ]
        .into_iter()
        .filter(|x| *x)
        .count()
            > 1;
        f.service_command = f.service_command.filter(|cmd| {
            !conflict
                && cmd.percent() == self.slider
                && self.slider_binding.is_none()
                && self.slider_target.is_none_or(|id| cmd.target() == Some(id))
                && cmd.allowed(&self.service_permissions)
                && self.services.iter().any(|s| s.supports(*cmd))
        });
        if !self.actions || conflict || self.slider.is_some() {
            f.action = None;
        }
        if !self.media
            || self.slider_target.is_some()
            || conflict
            || f.media_command.is_some_and(|cmd| {
                cmd.percent() != self.slider
                    || self.slider_binding.is_some_and(|b| {
                        !matches!(
                            (b, cmd),
                            (
                                lattide_config::WidgetBinding::MediaProgress,
                                MediaCommand::Seek(_)
                            ) | (
                                lattide_config::WidgetBinding::MediaVolume,
                                MediaCommand::Volume(_)
                            )
                        )
                    })
                    || matches!(cmd, MediaCommand::Volume(_)) && !self.volume
            })
        {
            f.media_command = None;
        }
    }
}

// Native panel messages reserve 16 bits for the control. Buttons use 1..=128.
// For sliders the upper byte is percent + 1, the lower byte is a 1-based index.
pub fn slider_input(index: u16, value: u8) -> u16 {
    ((u16::from(value.min(100)) + 1) << 8) | index
}

#[derive(Serialize)]
struct SliderChange {
    id: lattide_config::WidgetId,
    value: u8,
}

struct Input<'a> {
    slider_target: Option<u32>,
    slider_binding: Option<lattide_config::WidgetBinding>,
    event: &'a str,
    surface: &'a str,
    button: u16,
    button_id: Option<lattide_config::WidgetId>,
    expected_panel: Option<lattide_config::WidgetId>,
    slider: Option<SliderChange>,
    allow: bool,
    restore: Option<Checkpoint>,
}
impl<'a> Input<'a> {
    fn refresh(event: &'a str) -> Self {
        Self {
            slider_target: None,
            slider_binding: None,
            event,
            surface: "bar",
            button: 0,
            button_id: None,
            expected_panel: None,
            slider: None,
            allow: false,
            restore: None,
        }
    }
}

struct Worker {
    capture: bool,
    draft: bool,
    send: SyncSender<(String, Permit)>,
    replies: Receiver<Reply>,
    stop: Arc<AtomicBool>,
}
impl Drop for Worker {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release)
    }
}

fn response(pipe: &mut impl BufRead, ready: bool) -> Reply {
    let mut raw = String::new();
    pipe.take(MAX_FRAME as u64 + 1)
        .read_line(&mut raw)
        .map_err(Diagnostic::new)?;
    if raw.len() > MAX_FRAME || !raw.ends_with('\n') {
        return Err(Diagnostic::new("组件宿主断开或输出超限"));
    }
    if let Ok(mut d) = serde_json::from_str::<Diagnostic>(&raw) {
        d.error = d.error.chars().take(1400).collect();
        return Err(d);
    }
    if ready {
        if serde_json::from_str::<lattide_config::HostReady>(&raw).ok()
            == Some(lattide_config::HostReady::CURRENT)
        {
            Ok(None)
        } else {
            Err(Diagnostic::new("组件宿主协议不匹配"))
        }
    } else {
        let frame: Frame = serde_json::from_str(&raw).map_err(Diagnostic::new)?;
        frame.validate()?;
        Ok(Some(frame))
    }
}
fn run(
    source: String,
    requests: Receiver<(String, Permit)>,
    replies: &SyncSender<Reply>,
    stop: &AtomicBool,
    wake: &Option<Wake>,
) -> Result<(), Diagnostic> {
    let exe = std::env::current_exe()
        .map_err(Diagnostic::new)?
        .with_file_name(format!("lattide-tsx{}", std::env::consts::EXE_SUFFIX));
    let mut child = Process(
        Command::new(exe)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|e| Diagnostic::new(format!("无法启动 lattide-tsx · {e}")))?,
    );
    let mut input = child.0.stdin.take().unwrap();
    let mut output = BufReader::new(child.0.stdout.take().unwrap());
    let (tx, rx) = mpsc::sync_channel::<(String, bool)>(1);
    let (answer, inbox) = mpsc::sync_channel(1);
    thread::Builder::new()
        .name("tsx-pipe".into())
        .spawn(move || {
            for (line, ready) in rx {
                if writeln!(input, "{line}")
                    .and_then(|_| input.flush())
                    .is_err()
                {
                    break;
                }
                if answer.send(response(&mut output, ready)).is_err() {
                    break;
                }
            }
        })
        .map_err(Diagnostic::new)?;
    let mut ready = true;
    let mut init = Some((source, Permit::default()));
    loop {
        let (line, permit) = if let Some(first) = init.take() {
            first
        } else {
            match requests.recv_timeout(Duration::from_secs(2)) {
                Ok(message) => message,
                Err(mpsc::RecvTimeoutError::Disconnected) => break,
                Err(mpsc::RecvTimeoutError::Timeout) => {
                    if child.0.try_wait().map_err(Diagnostic::new)?.is_some() {
                        return Err(Diagnostic::new("组件宿主已退出"));
                    }
                    continue;
                }
            }
        };
        if stop.load(Ordering::Acquire) {
            break;
        }
        tx.try_send((line, ready))
            .map_err(|_| Diagnostic::new("组件管道已关闭"))?;
        let deadline = Instant::now() + Duration::from_millis(if ready { 4000 } else { 1000 });
        let mut result = loop {
            if stop.load(Ordering::Acquire) {
                return Ok(());
            }
            match inbox.recv_timeout(Duration::from_millis(50)) {
                Ok(r) => break r?,
                Err(mpsc::RecvTimeoutError::Timeout) if Instant::now() < deadline => continue,
                Err(mpsc::RecvTimeoutError::Timeout) => {
                    return Err(Diagnostic::new("组件宿主响应超时"));
                }
                Err(_) => return Err(Diagnostic::new("组件宿主已退出")),
            }
        };
        if let Some(f) = result.as_mut() {
            permit.apply(f);
        }
        if !ready {
            if replies.try_send(Ok(result)).is_err() {
                break;
            }
            if let Some(wake) = wake {
                wake();
            }
        }

        ready = false;
    }
    Ok(())
}

impl Worker {
    fn new(
        p: &ExtensionRef,
        check: bool,
        draft: Option<Draft>,
        wake: Option<Wake>,
    ) -> Result<Self, Diagnostic> {
        let (send, requests) = mpsc::sync_channel(8);
        let (out, replies) = mpsc::sync_channel(8);
        let stop = Arc::new(AtomicBool::new(false));
        let flag = stop.clone();
        let reference = p.clone();
        let is_draft = draft.is_some();
        let capture = wake.is_some() || is_draft;
        thread::Builder::new()
            .name("tsx-supervisor".into())
            .spawn(move || {
                let result = super::compile::compile(&reference, draft, &flag).and_then(|source| {
                    if check {
                        let _ = out.try_send(Ok(None));
                        return Ok(());
                    }
                    run(source, requests, &out, &flag, &wake)
                });
                if let Err(d) = result {
                    let _ = out.try_send(Err(d));
                    if let Some(wake) = wake {
                        wake();
                    }
                }
            })
            .map_err(Diagnostic::new)?;
        Ok(Self {
            capture,
            draft: is_draft,
            send,
            replies,
            stop,
        })
    }
    fn poll(&self) -> Option<Reply> {
        match self.replies.try_recv() {
            Ok(r) => Some(r),
            Err(mpsc::TryRecvError::Empty) => None,
            Err(_) => Some(Err(Diagnostic::new("组件宿主已关闭"))),
        }
    }
    fn submit(&self, p: &ExtensionRef, d: &Data, input: Input<'_>) -> bool {
        let Input {
            slider_target,
            slider_binding,
            event,
            surface,
            button,
            button_id,
            expected_panel,
            slider,
            allow,
            restore,
        } = input;
        let filtered = filtered(p, d);
        let mut permit = Permit::for_input(
            p,
            &filtered,
            allow
                && matches!(
                    event,
                    "slider"
                        | "button"
                        | "click"
                        | "middle"
                        | "right"
                        | "scroll_up"
                        | "scroll_down"
                ),
        );
        permit.slider_target = slider_target;
        permit.slider_binding = slider_binding;
        permit.slider = slider.as_ref().map(|s| s.value);
        let msg = serde_json::json!({"data":filtered,"settings":d.settings,"event":event,"surface":surface,"button":button,"buttonId":button_id,"expectedPanel":expected_panel,"slider":slider,"capture":self.capture,"restore":restore});
        self.send.try_send((msg.to_string(), permit)).is_ok()
    }
}

#[derive(Default)]
pub struct Runtime {
    wake: Option<Wake>,
    project: Option<ExtensionRef>,
    live: Option<Worker>,
    live_project: Option<ExtensionRef>,
    next: Option<Worker>,
    pub frame: Option<Frame>,
    pub error: Option<Diagnostic>,
    tick: Option<Instant>,
    toggled: bool,
    last_restart: Option<Instant>,
    last_generation: u64,
    last_desktop: Option<lattide_config::widget_data::DesktopInfo>,
    last_title: String,
    last_sample: Option<lattide_config::widget_data::SystemSample>,
    last_screen: lattide_config::widget_data::ScreenInfo,
    last_services: Vec<Snapshot>,
    last_receipt: Option<Receipt>,
    last_result: Option<lattide_config::widget_data::MediaResult>,
    last_availability: (bool, bool),
    last_progress: Option<(Option<u64>, Option<u8>)>,
    panel: Option<String>,
    restore: Option<Checkpoint>,
    settings: lattide_config::WidgetValues,
}
fn generation(data: &Data) -> u64 {
    data.player.as_ref().map_or(0, |p| p.generation)
}
fn availability(data: &Data, permissions: &[Permission]) -> (bool, bool) {
    data.player.as_ref().map_or((false, false), |p| {
        (
            p.position_ms.is_some() && p.duration_ms.is_some_and(|d| d > 0),
            permissions.contains(&Permission::MediaVolume) && p.volume.is_some(),
        )
    })
}
fn progress_sample(data: &Data) -> Option<(Option<u64>, Option<u8>)> {
    let t = data.player.as_ref()?;
    Some((t.position_ms.map(|ms| ms / 1000), t.volume))
}
impl Runtime {
    pub fn checkpoint(&self) -> Option<(&ExtensionRef, &Checkpoint)> {
        if self.pending() || self.live.is_none() || self.live_project != self.project {
            return None;
        }
        Some((
            self.live_project.as_ref()?,
            self.frame.as_ref()?.checkpoint.as_ref()?,
        ))
    }
    pub fn take_checkpoint(&mut self) -> Option<(ExtensionRef, Checkpoint)> {
        // Another hide while a restore is starting must not lose its checkpoint.
        if self.pending() {
            return Some((self.project.clone()?, self.restore.take()?));
        }
        self.checkpoint()?;
        Some((
            self.live_project.clone()?,
            self.frame.as_mut()?.checkpoint.take()?,
        ))
    }
    pub fn restore(&mut self, state: Checkpoint) {
        self.restore = Some(state);
    }
    pub fn set_wake(&mut self, wake: Wake) {
        self.wake = Some(wake);
    }
    pub fn pending(&self) -> bool {
        self.next.is_some()
    }
    pub fn matches(&self, p: &ExtensionRef) -> bool {
        self.project.as_ref() == Some(p)
    }
    pub fn load(&mut self, p: &ExtensionRef, data: &Data, check: bool) {
        self.load_draft(p, data, check, None)
    }
    pub fn load_draft(&mut self, p: &ExtensionRef, data: &Data, check: bool, draft: Option<Draft>) {
        // Revoke the old instance before its previous grants can leak.
        if self
            .project
            .as_ref()
            .is_some_and(|old| old.id != p.id || old.permissions != p.permissions)
        {
            *self = Self {
                wake: self.wake.take(),
                ..Default::default()
            };
        }
        let warm = draft.is_some()
            && self.live.as_ref().is_some_and(|w| w.draft)
            && self.live_project.as_ref().is_some_and(|old| {
                old.id == p.id && old.version == p.version && old.permissions == p.permissions
            });
        if self.project.as_ref().is_some_and(|old| old != p) {
            self.restore = None;
        }
        if warm && !check {
            self.restore = self.frame.as_ref().and_then(|f| f.checkpoint.clone());
        }
        self.project = Some(p.clone());
        self.next = None;
        self.error = None;
        if check {
            self.live = None;
            self.frame = None;
        }
        match Worker::new(p, check, draft, self.wake.clone()) {
            Ok(worker) => {
                if !check {
                    self.last_sample = data.samples.last().copied();
                    self.last_screen = data.screen;
                    self.settings.clone_from(&data.settings);
                    self.toggled = data.state;
                    self.last_generation = generation(data);
                    self.last_desktop.clone_from(&data.desktop);
                    self.last_title.clone_from(&data.title);
                    self.last_services.clone_from(&data.services);
                    self.last_receipt = data.service_result;
                    self.last_result = data.media_result;
                    self.last_progress = progress_sample(data);
                    self.last_availability = availability(data, &p.permissions);
                    self.panel.clone_from(&data.panel);
                    let mut first = Input::refresh("init");
                    if let Some(state) = self.restore.clone() {
                        first.event = "resume";
                        first.restore = Some(state);
                    }
                    worker.submit(p, data, first);
                }
                self.next = Some(worker);
            }
            Err(e) => self.error = Some(e),
        }
    }
    /// Only a live, reviewed bar frame may opt into the native output wheel.
    #[cfg(windows)]
    pub(crate) fn wheel_output(&self, data: &Data) -> Option<u32> {
        if self.pending() || self.live.is_none() || self.live_project != self.project {
            return None;
        }
        self.frame
            .as_ref()?
            .wheel_output(data, self.project.as_ref()?)
    }
    pub fn event(&self, data: &Data, event: &str, surface: &str, button: u16, allow: bool) {
        if let (Some(worker), Some(p)) = (&self.live, &self.project) {
            if allow && (self.live_project.as_ref() != Some(p) || self.pending()) {
                return;
            }
            if allow
                && !data.preview
                && self
                    .frame
                    .as_ref()
                    .is_none_or(|f| f.service_keys != service_keys(data))
            {
                return;
            }
            if allow
                && p.permissions.contains(&Permission::MediaControl)
                && self.frame.as_ref().is_none_or(|f| {
                    f.generation != data.player.as_ref().map_or(0, |t| t.generation)
                })
            {
                return;
            }
            let mut input = Input {
                event,
                surface,
                button,
                allow,
                ..Input::refresh(event)
            };
            if event == "button" {
                let Some(frame) = &self.frame else { return };
                if button > 255 {
                    let Some((node, value)) = frame.slider_change(surface, button) else {
                        return;
                    };
                    let Some(id) = node.id else { return };
                    input = Input {
                        surface,
                        allow,
                        slider: Some(SliderChange { id, value }),
                        slider_target: node.target,
                        slider_binding: node.bind,
                        ..Input::refresh("slider")
                    };
                } else {
                    let nodes = match surface {
                        "bar" => &frame.bar,
                        "popup" => &frame.popup,
                        "sidebar" => &frame.sidebar,
                        _ => return,
                    };
                    let Some(index) = usize::from(button).checked_sub(1) else {
                        return;
                    };
                    let buttons = WidgetNode::buttons(nodes);
                    let Some(node) = buttons.get(index) else {
                        return;
                    };
                    if node.disabled {
                        return;
                    }
                    input.button_id = node.id;
                }
                input.expected_panel = match surface {
                    "popup" => frame.panels.popup,
                    "sidebar" => frame.panels.sidebar,
                    _ => None,
                }
                .map(|spec| spec.id);
            }
            worker.submit(p, data, input);
        }
    }
    pub fn poll(&mut self, data: &Data) -> Vec<Request> {
        let mut actions = Vec::new();
        if let Some(reply) = self.next.as_ref().and_then(Worker::poll) {
            let candidate = self.next.take();
            match reply {
                Ok(Some(frame)) => {
                    self.restore = None;
                    self.frame = Some(frame);
                    self.live = candidate;
                    self.live_project.clone_from(&self.project);
                    self.tick = Some(Instant::now());
                }
                Ok(None) => {}
                Err(e) => self.error = Some(e),
            }
        }
        while let Some(reply) = self.live.as_ref().and_then(Worker::poll) {
            match reply {
                Ok(Some(mut f)) => {
                    if self.live_project != self.project || self.pending() {
                        f.action = None;
                        f.media_command = None;
                        f.service_command = None;
                    }
                    if let Some(a) = f.action.take() {
                        actions.push(Request::Desktop(a))
                    }
                    if let Some(command) = f.service_command.take()
                        && f.service_keys == service_keys(data)
                        && data.services.iter().any(|s| s.supports(command))
                    {
                        actions.push(Request::Service(command));
                    }
                    if let Some(command) = f.media_command.take()
                        && data
                            .player
                            .as_ref()
                            .is_some_and(|t| t.generation == f.generation && t.supports(command))
                    {
                        actions.push(Request::Media(f.generation, command));
                    }
                    self.frame = Some(f);
                }
                Err(e) => {
                    // Only restart a previously healthy installed worker after transport
                    // loss. Script diagnostics and failed candidate builds stay visible.
                    let restart = e.file.is_empty()
                        && self.live.as_ref().is_some_and(|w| !w.draft)
                        && self
                            .last_restart
                            .is_none_or(|at| at.elapsed() >= Duration::from_secs(30));
                    let saved = if restart && !self.pending() {
                        self.take_checkpoint()
                    } else {
                        None
                    };
                    self.live = None;
                    if let Some((project, state)) = saved {
                        self.last_restart = Some(Instant::now());
                        self.restore(state);
                        self.load(&project, data, false);
                    } else {
                        self.error = Some(e);
                    }
                    break;
                }
                Ok(None) => break,
            }
        }
        if !self.pending()
            && let (Some(worker), Some(p), Some(frame)) = (&self.live, &self.project, &self.frame)
        {
            let selection = frame.subscriptions;
            let subs = selection.unwrap_or(Subscriptions {
                tick: true,
                ..Default::default()
            });
            let media = p.permissions.contains(&Permission::Media);
            let desktop_changed = subs.desktop
                && p.permissions.contains(&Permission::Desktop)
                && (self.last_desktop != data.desktop || self.last_title != data.title);
            let changed = media
                && (self.last_generation != generation(data)
                    || self.last_result != data.media_result
                    || (subs.media_info
                        && self.last_availability != availability(data, &p.permissions)));
            let updated = progress_sample(data);
            let volume_changed = p.permissions.contains(&Permission::MediaVolume)
                && self.last_progress.and_then(|(_, v)| v) != updated.and_then(|(_, v)| v);
            let progress = media
                && subs.media
                && (volume_changed
                    || (data.panel.is_some()
                        && self.last_progress.and_then(|(sec, _)| sec)
                            != updated.and_then(|(sec, _)| sec)));
            let visibility = self.panel != data.panel;
            let service_changed =
                self.last_services != data.services || self.last_receipt != data.service_result;
            let event = if service_changed && subs.services {
                Some("services")
            } else if changed && (subs.media || subs.media_info) {
                Some("media")
            } else if visibility && subs.visibility {
                Some("visibility")
            } else if desktop_changed {
                Some("desktop")
            } else if subs.system
                && p.permissions.contains(&Permission::System)
                && self.last_sample != data.samples.last().copied()
            {
                Some("system")
            } else if (service_changed && selection.is_none())
                || self.toggled != data.state
                || self.last_screen != data.screen
                || self.settings != data.settings
                || progress
                || (changed
                    && (selection.is_none() || p.permissions.contains(&Permission::MediaControl)))
            {
                Some("render")
            } else if subs.tick
                && self
                    .tick
                    .is_none_or(|v| v.elapsed() >= Duration::from_millis(500))
            {
                Some("tick")
            } else {
                None
            };
            if let Some(event) = event
                && worker.submit(p, data, Input::refresh(event))
            {
                if event == "system" || !subs.system {
                    self.last_sample = data.samples.last().copied();
                }
                if event == "tick" {
                    self.tick = Some(Instant::now());
                }
                if event == "services" || !subs.services {
                    self.last_services.clone_from(&data.services);
                    self.last_receipt = data.service_result;
                }
                if !matches!(event, "media" | "services") || !subs.visibility {
                    self.panel.clone_from(&data.panel);
                }
                if event == "desktop" || !subs.desktop {
                    self.last_desktop.clone_from(&data.desktop);
                    self.last_title.clone_from(&data.title);
                }
                if event != "services" || !(subs.media || subs.media_info) {
                    self.last_result = data.media_result;
                    self.last_generation = generation(data);
                    self.last_progress = progress_sample(data);
                    self.last_availability = availability(data, &p.permissions);
                }
                self.last_screen = data.screen;
                self.settings.clone_from(&data.settings);
                self.toggled = data.state;
            }
        }
        actions
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn requires_a_matching_host_before_sending_events() {
        for message in [
            r#"{"ready":true}"#,
            r#"{"ready":true,"protocol":{"api":1,"wire":1}}"#,
            r#"{"ready":true,"protocol":{"api":2,"wire":2}}"#,
            r#"{"ready":false,"protocol":{"api":2,"wire":1}}"#,
        ] {
            let line = format!("{message}\n");
            assert!(
                response(&mut line.as_bytes(), true)
                    .unwrap_err()
                    .error
                    .contains("协议")
            );
        }
        let line = format!(
            "{}\n",
            serde_json::to_string(&lattide_config::HostReady::CURRENT).unwrap()
        );
        assert!(response(&mut line.as_bytes(), true).unwrap().is_none());
    }

    #[test]
    fn volume_wheel_requires_live_primary_output_and_matching_grant() {
        let mut data = Data::sample("test");
        data.preview = false;
        data.services = lattide_config::services::sample();
        let mut project = ExtensionRef {
            permissions: vec![Permission::Audio],
            ..Default::default()
        };
        let mut f = Frame {
            bar: serde_json::from_str(r#"[{"kind":"row","volumeWheel":1}]"#).unwrap(),
            service_keys: service_keys(&data),
            ..Default::default()
        };
        assert_eq!(f.wheel_output(&data, &project), None);
        project.permissions.push(Permission::AudioControl);
        assert_eq!(f.wheel_output(&data, &project), Some(1));
        for id in [None, Some(2), Some(3), Some(0)] {
            f.bar[0].volume_wheel = id;
            assert_eq!(f.wheel_output(&data, &project), None);
        }
        f.bar[0].volume_wheel = Some(1);
        data.preview = true;
        assert_eq!(f.wheel_output(&data, &project), None);
        data.preview = false;
        data.services[0].items[0].primary = false;
        assert_eq!(f.wheel_output(&data, &project), None);
        data.services[0].items[0].primary = true;
        f.service_keys.clear();
        assert_eq!(f.wheel_output(&data, &project), None);
    }

    #[test]
    fn service_authority_is_scoped_to_user_input_and_live_rows() {
        use ServiceCommand::*;
        let mut data = Data::sample("demo");
        let mut p = ExtensionRef {
            permissions: vec![Permission::Audio],
            ..Default::default()
        };
        assert_eq!(filtered(&p, &data).services.len(), 1);
        assert!(Permission::validate(&[Permission::AudioControl]).is_err());
        let permits = |p: &ExtensionRef, d: &Data, cmd, slider, allow| {
            let mut permit = Permit::for_input(p, &filtered(p, d), allow);
            permit.slider = slider;
            let mut f = Frame {
                service_command: Some(cmd),
                ..Default::default()
            };
            permit.apply(&mut f);
            f.service_command.is_some()
        };
        data.preview = false;
        assert!(!permits(&p, &data, Output(2), None, true));
        p.permissions.push(Permission::AudioControl);
        assert!(permits(&p, &data, Output(2), None, true));
        assert!(!permits(&p, &data, Output(2), None, false));
        assert!(!permits(&p, &data, Output(3), None, true));
        assert!(!permits(&p, &data, Connect(5), None, true));
        assert!(permits(&p, &data, Level(3, 36), Some(36), true));
        assert!(!permits(&p, &data, Level(3, 36), Some(20), true));
        assert!(!permits(&p, &data, Level(3, 101), Some(101), true));
        data.preview = true;
        assert!(!permits(&p, &data, Output(2), None, true));
    }

    #[test]
    fn a_bound_level_cannot_be_substituted_by_another_live_target() {
        use ServiceCommand::Level;
        let mut data = Data::sample("demo");
        data.preview = false;
        let p = ExtensionRef {
            permissions: vec![Permission::Audio, Permission::AudioControl],
            ..Default::default()
        };
        for id in [3, 4] {
            let mut permit = Permit::for_input(&p, &filtered(&p, &data), true);
            permit.slider_target = Some(3);
            permit.slider = Some(55);
            let mut frame = Frame {
                service_command: Some(Level(id, 55)),
                ..Default::default()
            };
            permit.apply(&mut frame);
            assert_eq!(frame.service_command.is_some(), id == 3);
        }
    }

    #[test]
    fn keyed_reorder_preserves_mount_but_expires_pending_ordinals() {
        let mut f = Frame {
            service_keys: vec![3, 4],
            popup: serde_json::from_str(
                r#"[{"kind":"list","keyed":true,"children":[
            {"rowKey":"a","kind":"slider","id":"a","target":3,"value":35,"text":"same"},
            {"rowKey":"b","kind":"slider","id":"b","target":4,"value":35,"text":"same"}
        ]}]"#,
            )
            .unwrap(),
            ..Default::default()
        };
        f.validate().unwrap();
        let mount = f.mount_token(false);
        let press = f.button_token(false);
        f.popup[0].children.reverse();
        f.service_keys.reverse();
        assert_eq!(f.mount_token(false), mount);
        assert_ne!(f.button_token(false), press);
        assert_eq!(
            f.slider_change("popup", slider_input(2, 40))
                .unwrap()
                .0
                .target,
            Some(3)
        );
        f.popup[0].children.pop();
        assert!(f.slider_change("popup", slider_input(2, 40)).is_none());
    }

    #[test]
    fn media_info_never_sends_pure_progress_or_volume_updates_to_js() {
        let (send, incoming) = mpsc::sync_channel(1);
        let (_out, replies) = mpsc::sync_channel(1);
        let mut data = Data::sample("demo");
        data.panel = Some("popup".into());
        let p = ExtensionRef {
            permissions: vec![Permission::Media, Permission::MediaVolume],
            ..Default::default()
        };
        let mut runtime = Runtime {
            project: Some(p.clone()),
            live_project: Some(p.clone()),
            live: Some(Worker {
                capture: false,
                draft: false,
                send,
                replies,
                stop: Default::default(),
            }),
            frame: Some(Frame {
                subscriptions: Some(Subscriptions {
                    media_info: true,
                    ..Default::default()
                }),
                ..Default::default()
            }),
            last_generation: generation(&data),
            last_availability: availability(&data, &p.permissions),
            last_progress: progress_sample(&data),
            ..Default::default()
        };
        for second in 1..61 {
            let player = data.player.as_mut().unwrap();
            player.position_ms = Some(second * 1000);
            player.volume = Some(second as u8);
            runtime.poll(&data);
            assert!(incoming.try_recv().is_err());
        }
        data.player.as_mut().unwrap().volume = None;
        runtime.poll(&data);
        assert_eq!(
            serde_json::from_str::<serde_json::Value>(&incoming.try_recv().unwrap().0).unwrap()["event"],
            "media"
        );
        data.player.as_mut().unwrap().generation += 1;
        runtime.poll(&data);
        assert!(incoming.try_recv().is_ok());
    }

    #[test]
    fn permissions_are_independent() {
        let mut p = ExtensionRef::default();
        let sample = Data::sample("example");
        let d = filtered(&p, &sample);
        assert!(d.player.is_none());
        assert!(d.desktop.is_none());
        assert_eq!(
            (d.title, d.cpu, d.media, d.value, d.percent),
            ("".into(), "".into(), "".into(), "".into(), None)
        );
        p.permissions = vec![Permission::Desktop, Permission::Media];
        let d = filtered(&p, &sample);
        assert_eq!(d.desktop, sample.desktop);
        assert!(d.player.as_ref().unwrap().can_seek);
        assert_eq!(d.player.as_ref().unwrap().volume, None);
        p.permissions
            .extend([Permission::MediaControl, Permission::MediaVolume]);
        assert_eq!(filtered(&p, &sample).player, sample.player);
        assert_eq!((d.title, d.media), (sample.title, sample.media));
        assert_eq!((d.windows, d.workspace, d.percent), (3, 1, None));
    }

    #[test]
    fn artwork_follows_visible_panel_permissions_and_live_generation() {
        let mut data = Data::sample("player");
        data.player.as_mut().unwrap().generation = 7;
        let mut project = ExtensionRef::default();
        let mut frame = Frame {
            generation: 7,
            popup: serde_json::from_str(r#"[{"kind":"row","children":[{"kind":"cover"}]}]"#)
                .unwrap(),
            sidebar: serde_json::from_str(r#"[{"kind":"text","text":"summary"}]"#).unwrap(),
            ..Default::default()
        };
        let read = |frame: &Frame, project: &ExtensionRef, pinned| {
            frame.cover_generation(pinned, &filtered(project, &data))
        };
        assert_eq!(read(&frame, &project, false), None);
        project.permissions.push(Permission::Media);
        assert_eq!(read(&frame, &project, false), Some(7));
        assert_eq!(read(&frame, &project, true), None);
        frame.sidebar.clear();
        assert_eq!(read(&frame, &project, true), Some(7));
        frame.generation = 6;
        assert_eq!(read(&frame, &project, false), None);
        frame.generation = 7;
        project.permissions.clear();
        assert_eq!(read(&frame, &project, false), None);
    }

    #[test]
    fn slider_permits_match_the_input_and_volume_grant() {
        let mut p = ExtensionRef {
            permissions: vec![
                Permission::Media,
                Permission::MediaControl,
                Permission::Actions,
            ],
            ..Default::default()
        };
        let mut d = Data::sample("test");
        d.player.as_mut().unwrap().generation = 8;
        let accepted = |p: &ExtensionRef, slider, cmd| {
            let mut permit = Permit::for_input(p, &d, true);
            permit.slider = slider;
            let mut f = Frame {
                media_command: Some(cmd),
                ..Default::default()
            };
            permit.apply(&mut f);
            f.media_command.is_some()
        };
        assert!(accepted(&p, Some(0), MediaCommand::Seek(0)));
        assert!(!accepted(&p, None, MediaCommand::Seek(10)));
        assert!(!accepted(&p, Some(10), MediaCommand::Toggle));
        assert!(!accepted(&p, Some(10), MediaCommand::Seek(20)));
        assert!(!accepted(&p, Some(10), MediaCommand::Volume(10)));
        p.permissions.push(Permission::MediaVolume);
        assert!(accepted(&p, Some(10), MediaCommand::Volume(10)));
        assert!(!d.player.unwrap().supports(MediaCommand::Volume(101)));
    }

    #[test]
    fn media_authorization_is_bound_to_host_input() {
        let mut p = ExtensionRef {
            permissions: vec![Permission::Media, Permission::Actions],
            ..Default::default()
        };
        let mut data = Data::sample("player");
        let authorize = |p: &ExtensionRef, data: &Data, allow, action| {
            let mut f = Frame {
                action,
                generation: 999,
                media_command: Some(MediaCommand::Toggle),
                ..Default::default()
            };
            Permit::for_input(p, data, allow).apply(&mut f);
            f
        };
        data.player.as_mut().unwrap().generation = 12;
        assert!(authorize(&p, &data, true, None).media_command.is_none());
        p.permissions.push(Permission::MediaControl);
        assert!(authorize(&p, &data, false, None).media_command.is_none());
        assert!(
            authorize(&p, &Data::sample("preview"), true, None)
                .media_command
                .is_none()
        );
        let conflict = authorize(&p, &data, true, Some(WidgetAction::Popup));
        assert!(conflict.media_command.is_none() && conflict.action.is_none());
        let f = authorize(&p, &data, true, None);
        assert_eq!(
            (f.generation, f.media_command),
            (12, Some(MediaCommand::Toggle))
        );
        let wire = serde_json::to_value(filtered(&p, &data)).unwrap();
        assert!(wire["player"].get("generation").is_none());
        assert_eq!(wire["player"]["positionMs"], 72000);
    }

    #[test]
    fn event_driven_instance_coalesces_updates_and_sleeps_when_hidden() {
        let (send, incoming) = mpsc::sync_channel(1);
        let (_out, replies) = mpsc::sync_channel(1);
        let project = ExtensionRef {
            permissions: vec![Permission::Media],
            ..Default::default()
        };
        let mut runtime = Runtime {
            project: Some(project.clone()),
            live_project: Some(project),
            live: Some(Worker {
                capture: false,
                draft: false,
                send,
                replies,
                stop: Default::default(),
            }),
            frame: Some(Frame {
                subscriptions: Some(Subscriptions {
                    media: true,
                    media_info: false,
                    system: false,
                    visibility: true,
                    desktop: true,
                    services: false,
                    tick: false,
                }),
                ..Default::default()
            }),
            ..Default::default()
        };
        let mut data = Data::sample("test");
        let next =
            || serde_json::from_str::<serde_json::Value>(&incoming.try_recv().unwrap().0).unwrap();
        runtime.poll(&data);
        assert!(incoming.try_recv().is_err());
        data.panel = Some("popup".into());
        data.player.as_mut().unwrap().generation = 2;
        runtime.poll(&data);
        runtime.poll(&data); // Full queue must not lose the pending visibility change.
        assert_eq!(next()["event"], "media");
        runtime.poll(&data);
        assert_eq!(next()["event"], "visibility");
        data.player.as_mut().unwrap().position_ms = Some(19000);
        runtime.poll(&data);
        assert_eq!(next()["event"], "render");
        data.panel = None;
        runtime.poll(&data);
        assert_eq!(next()["event"], "visibility");
        data.player.as_mut().unwrap().position_ms = Some(22000);
        runtime.poll(&data);
        assert!(incoming.try_recv().is_err());
        data.title = "private".into();
        runtime.poll(&data);
        assert!(incoming.try_recv().is_err());
        let project = runtime.project.as_mut().unwrap();
        project
            .permissions
            .extend([Permission::Desktop, Permission::MediaControl]);
        runtime.live_project = Some(project.clone());
        data.player = None;
        runtime.poll(&data);
        assert_eq!(next()["event"], "media");
        runtime.poll(&data);
        assert_eq!(next()["event"], "desktop");
        data.media_result = Some(lattide_config::widget_data::MediaResult {
            command: MediaCommand::Next,
            status: lattide_config::widget_data::MediaStatus::Stale,
        });
        runtime.poll(&data);
        let event = next();
        assert_eq!(event["event"], "media");
        assert_eq!(event["data"]["mediaResult"]["status"], "stale");
        let project = runtime.project.as_mut().unwrap();
        project.permissions.push(Permission::Audio);
        runtime.live_project = Some(project.clone());
        runtime
            .frame
            .as_mut()
            .unwrap()
            .subscriptions
            .as_mut()
            .unwrap()
            .services = true;
        data.services
            .retain(|s| s.domain == crate::services::Domain::Audio);
        data.services[0].items[0].level = Some(28);
        data.media_result = None;
        runtime.poll(&data);
        assert_eq!(next()["event"], "services");
        runtime.poll(&data);
        assert_eq!(next()["event"], "media");
        runtime
            .frame
            .as_mut()
            .unwrap()
            .subscriptions
            .as_mut()
            .unwrap()
            .system = true;
        data.samples.last_mut().unwrap().time_ms += 1000;
        runtime.poll(&data);
        assert!(incoming.try_recv().is_err());
        let project = runtime.project.as_mut().unwrap();
        project.permissions.push(Permission::System);
        runtime.live_project = Some(project.clone());
        runtime.poll(&data);
        let update = next();
        assert_eq!(update["event"], "system");
        assert_eq!(update["data"]["samples"].as_array().unwrap().len(), 60);
        runtime.poll(&data);
        assert!(incoming.try_recv().is_err());
    }

    #[test]
    fn old_panel_clicks_cannot_address_a_reordered_button() {
        let mut frame = Frame::default();
        for key in ["previous", "toggle", "next"] {
            frame.popup.push(WidgetNode {
                kind: lattide_config::NodeKind::Button,
                id: Some(lattide_config::WidgetId::parse(key).unwrap()),
                ..Default::default()
            });
        }
        let token = frame.button_token(false);
        assert_ne!(frame.button_token(true), token);
        frame.popup[1].text = "暂停".into();
        assert_eq!(frame.button_token(false), token);
        frame.generation += 1;
        assert_ne!(frame.button_token(false), token);
        assert_eq!(frame.mount_token(false), token);
        frame.control_group += 1;
        assert_ne!(frame.mount_token(false), token);
        frame.generation -= 1;
        frame.panels.popup = Some(lattide_config::widget_data::PanelSpec {
            id: lattide_config::WidgetId::parse("player").unwrap(),
            anchor: lattide_config::widget_data::PanelAnchor::Center,
        });
        assert_ne!(frame.button_token(false), token);
        frame.panels.popup = None;
        frame.popup.remove(0);
        assert_ne!(frame.button_token(false), token);
    }

    #[test]
    fn disconnect_restarts_once_from_a_committed_checkpoint_without_replaying_input() {
        let mut runtime = Runtime::default();
        let project = ExtensionRef::default();
        let install = |r: &mut Runtime, diagnostic: Option<Diagnostic>| {
            let (send, _requests) = mpsc::sync_channel(1);
            let (tx, replies) = mpsc::sync_channel(1);
            if let Some(e) = diagnostic {
                tx.send(Err(e)).unwrap();
            }
            r.live = Some(Worker {
                capture: true,
                draft: false,
                send,
                replies,
                stop: Default::default(),
            });
            r.live_project = Some(project.clone());
            r.project = Some(project.clone());
            r.frame = Some(Frame {
                checkpoint: Some(Checkpoint::from_iter([("n".into(), 42.into())])),
                ..Default::default()
            });
        };
        let data = Data::default();
        install(&mut runtime, None);
        assert!(runtime.poll(&data).is_empty());
        assert!(runtime.pending());
        // A hide while restarting must still retain the last successful state.
        assert_eq!(runtime.take_checkpoint().unwrap().1["n"], 42);
        runtime.next = None;
        install(&mut runtime, None);
        assert!(runtime.poll(&data).is_empty());
        assert!(runtime.error.is_some() && !runtime.pending());

        let mut invalid = Runtime::default();
        install(
            &mut invalid,
            Some(Diagnostic {
                file: "popup".into(),
                ..Diagnostic::new("脚本超时")
            }),
        );
        invalid.poll(&data);
        assert!(invalid.error.is_some() && !invalid.pending());
    }
}
