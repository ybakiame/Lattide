//! Shared transport for the authoring preview and the desktop. Compiling is
//! also out of process. Only a validated first frame can replace a live view.
use super::Data;
use lattide_config::{WidgetAction, WidgetNode, WidgetPermission as Permission, WidgetProject};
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

const MAX_FRAME: usize = 64 * 1024 + 1;

#[derive(Debug, Clone, PartialEq, Eq, Default, Deserialize, Serialize)]
pub struct Frame {
    pub bar: Vec<WidgetNode>,
    #[serde(default)]
    pub popup: Vec<WidgetNode>,
    #[serde(default)]
    pub sidebar: Vec<WidgetNode>,
    #[serde(default)]
    pub action: Option<WidgetAction>,
}

impl Frame {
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
    fn validate(&self) -> Result<(), Diagnostic> {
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
    fn new(e: impl ToString) -> Self {
        Self {
            error: e.to_string(),
            file: String::new(),
            line: 1,
            column: 1,
        }
    }
}

pub fn filtered(project: &WidgetProject, input: &Data) -> Data {
    use Permission::*;
    let mut d = Data {
        name: input.name.clone(),
        clock: input.clock.clone(),
        date: input.date.clone(),
        time: input.time.clone(),
        state: input.state,
        ..Default::default()
    };
    if project.permissions.contains(&Desktop) {
        d.title.clone_from(&input.title);
        d.workspace = input.workspace;
        d.windows = input.windows;
    }
    if project.permissions.contains(&System) {
        d.cpu.clone_from(&input.cpu);
        d.memory.clone_from(&input.memory);
        d.volume.clone_from(&input.volume);
    }
    if project.permissions.contains(&Media) {
        d.media.clone_from(&input.media);
    }
    if project.permissions.contains(&Feed) {
        d.value.clone_from(&input.value);
        d.detail.clone_from(&input.detail);
        d.percent = input.percent;
        d.status.clone_from(&input.status);
        d.build.clone_from(&input.build);
    }
    d
}

type Reply = Result<Option<Frame>, Diagnostic>;
struct Process(Child);
impl Drop for Process {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}
struct Worker {
    send: SyncSender<(String, bool)>,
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
        if serde_json::from_str::<serde_json::Value>(&raw)
            .ok()
            .is_some_and(|v| v["ready"] == true)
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
    check: bool,
    requests: Receiver<(String, bool)>,
    replies: &SyncSender<Reply>,
    stop: &AtomicBool,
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
    for (line, allow) in std::iter::once((source, false)).chain(requests) {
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
        if !allow && let Some(f) = result.as_mut() {
            f.action = None;
        }
        if (!ready || check) && replies.try_send(Ok(result)).is_err() {
            break;
        }
        if check {
            break;
        }
        ready = false;
    }
    Ok(())
}

impl Worker {
    fn new(p: &WidgetProject, check: bool) -> Result<Self, Diagnostic> {
        let (send, requests) = mpsc::sync_channel(8);
        let (out, replies) = mpsc::sync_channel(8);
        let stop = Arc::new(AtomicBool::new(false));
        let flag = stop.clone();
        let source =
            serde_json::json!({"bar":p.bar,"popup":p.popup,"sidebar":p.sidebar,"check":check})
                .to_string();
        thread::Builder::new()
            .name("tsx-supervisor".into())
            .spawn(move || {
                if let Err(d) = run(source, check, requests, &out, &flag) {
                    let _ = out.try_send(Err(d));
                }
            })
            .map_err(Diagnostic::new)?;
        Ok(Self {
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
    fn submit(
        &self,
        p: &WidgetProject,
        d: &Data,
        event: &str,
        surface: &str,
        button: u16,
        allow: bool,
    ) {
        let msg = serde_json::json!({"data":filtered(p,d),"settings":d.settings,"event":event,"surface":surface,"button":button});
        let _ = self.send.try_send((
            msg.to_string(),
            allow && p.permissions.contains(&Permission::Actions),
        ));
    }
}

#[derive(Default)]
pub struct Runtime {
    project: Option<WidgetProject>,
    live: Option<Worker>,
    next: Option<Worker>,
    pub frame: Option<Frame>,
    pub error: Option<Diagnostic>,
    tick: Option<Instant>,
    settings: lattide_config::WidgetValues,
}
impl Runtime {
    pub fn pending(&self) -> bool {
        self.next.is_some()
    }
    pub fn matches(&self, p: &WidgetProject) -> bool {
        self.project.as_ref() == Some(p)
    }
    pub fn load(&mut self, p: &WidgetProject, data: &Data, check: bool) {
        // Revoke the old instance before its previous grants can leak.
        if self
            .project
            .as_ref()
            .is_some_and(|old| old.permissions != p.permissions)
        {
            *self = Self::default();
        }
        self.project = Some(p.clone());
        self.next = None;
        self.error = None;
        if check {
            self.live = None;
            self.frame = None;
        }
        match Worker::new(p, check) {
            Ok(worker) => {
                if !check {
                    self.settings.clone_from(&data.settings);
                    worker.submit(p, data, "init", "bar", 0, false);
                }
                self.next = Some(worker);
            }
            Err(e) => self.error = Some(e),
        }
    }
    pub fn event(&self, data: &Data, event: &str, surface: &str, button: u16, allow: bool) {
        if let (Some(worker), Some(p)) = (&self.live, &self.project) {
            worker.submit(p, data, event, surface, button, allow && !self.pending());
        }
    }
    pub fn poll(&mut self, data: &Data) -> Vec<WidgetAction> {
        let mut actions = Vec::new();
        if let Some(reply) = self.next.as_ref().and_then(Worker::poll) {
            let candidate = self.next.take();
            match reply {
                Ok(Some(frame)) => {
                    self.frame = Some(frame);
                    self.live = candidate;
                    self.tick = Some(Instant::now());
                }
                Ok(None) => {}
                Err(e) => self.error = Some(e),
            }
        }
        while let Some(reply) = self.live.as_ref().and_then(Worker::poll) {
            match reply {
                Ok(Some(mut f)) => {
                    if let Some(a) = f.action.take() {
                        actions.push(a)
                    }
                    self.frame = Some(f);
                }
                Err(e) => {
                    self.error = Some(e);
                    self.live = None;
                    break;
                }
                Ok(None) => break,
            }
        }
        if self.live.is_some() && !self.pending() && self.settings != data.settings {
            // Render with new parameters without advancing user timers or replacing the VM.
            self.event(data, "render", "bar", 0, false);
            self.settings.clone_from(&data.settings);
        } else if self.live.is_some()
            && self
                .tick
                .is_none_or(|v| v.elapsed() >= Duration::from_millis(500))
        {
            self.event(data, "tick", "bar", 0, false);
            self.tick = Some(Instant::now());
        }
        actions
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn permissions_are_independent() {
        let mut p = WidgetProject::default();
        let sample = Data::sample("example");
        let d = filtered(&p, &sample);
        assert_eq!(
            (d.title, d.cpu, d.media, d.value, d.percent),
            ("".into(), "".into(), "".into(), "".into(), None)
        );
        p.permissions = vec![Permission::Desktop, Permission::Media];
        let d = filtered(&p, &sample);
        assert_eq!((d.title, d.media), (sample.title, sample.media));
        assert_eq!((d.windows, d.workspace, d.percent), (3, 1, None));
    }
}
