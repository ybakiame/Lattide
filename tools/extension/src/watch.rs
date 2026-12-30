//! Only the selected development directory is monitored. No installed revision
//! or desktop permission is read or changed by this process.
use crate::{
    compiler,
    preview::{self, Preview},
};
use anyhow::{Context, Result};
use lattide_ext::project::Project;
use serde_json::{Value, json};
use std::{
    io,
    path::Path,
    sync::mpsc,
    thread,
    time::{Duration, Instant},
};

const INTERVAL: Duration = Duration::from_millis(350);

#[derive(Default)]
struct Watch {
    snapshot: Option<Project>,
    load_error: Option<String>,
    live: Option<Preview>,
}
impl Watch {
    fn refresh(&mut self, dir: &Path) -> Result<()> {
        if self.snapshot.as_ref().is_some_and(|p| p.unchanged(dir)) {
            return Ok(());
        }
        let project = match Project::from_dir(dir) {
            Ok(p) => p,
            Err(e) => {
                self.snapshot = None;
                let msg = format!("{e:#}").chars().take(1600).collect::<String>();
                if self.load_error.as_ref() == Some(&msg) {
                    return Ok(());
                }
                self.load_error = Some(msg.clone());
                return self.error(json!({"error":msg}));
            }
        };
        self.load_error = None;
        let candidate = compiler::compile(&project)
            .and_then(|module| Preview::start(&project, &module, true, self.live.as_ref()));
        self.snapshot = Some(project);
        match candidate {
            Ok((new, frame)) if frame.get("error").is_none() => {
                self.live = Some(new);
                preview::emit(&frame)
            }
            Ok((_, frame)) => self.error(frame),
            Err(e) => {
                self.error(json!({"error":format!("{e:#}").chars().take(1600).collect::<String>()}))
            }
        }
    }

    fn error(&self, mut frame: Value) -> Result<()> {
        frame["retained"] = self.live.is_some().into();
        preview::emit(&frame)
    }

    fn input(&mut self, line: &str) -> Result<()> {
        let result = (|| {
            let preview = self.live.as_mut().context("尚无可用预览")?;
            preview.event(serde_json::from_str(line)?)
        })();
        match result {
            Ok(frame) if frame.get("error").is_some() => {
                // A script error closes its process. A later edit can recover.
                self.live = None;
                self.error(frame)
            }
            Ok(frame) => preview::emit(&frame),
            Err(e) => self.error(json!({"error":e.to_string()})),
        }
    }
}

pub fn run(dir: &Path, interactive: bool) -> Result<()> {
    let mut watch = Watch::default();
    watch.refresh(dir)?;
    let (tx, rx) = mpsc::sync_channel(8);
    if interactive {
        thread::Builder::new()
            .name("preview-events".into())
            .spawn(move || {
                let mut input = io::stdin().lock();
                loop {
                    match preview::read_line(&mut input, 65536) {
                        Ok(Some(line)) => {
                            if tx.send(Ok(line)).is_err() {
                                break;
                            }
                        }
                        Ok(None) => break,
                        Err(e) => {
                            let _ = tx.send(Err(e));
                            break;
                        }
                    }
                }
            })?;
    }
    let mut deadline = Instant::now() + INTERVAL;
    loop {
        if interactive {
            match rx.recv_timeout(deadline.saturating_duration_since(Instant::now())) {
                Ok(line) => watch.input(&line?)?,
                Err(mpsc::RecvTimeoutError::Disconnected) => return Ok(()),
                Err(mpsc::RecvTimeoutError::Timeout) => {}
            }
        } else {
            thread::sleep(INTERVAL);
        }
        if Instant::now() >= deadline {
            watch.refresh(dir)?;
            deadline = Instant::now() + INTERVAL;
        }
    }
}
