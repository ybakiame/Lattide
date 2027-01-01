//! Compile the exact revision the user reviewed, off the manager thread.
use super::tsx::{Diagnostic, Process};
use lattide_config::ExtensionRef;
use serde::Deserialize;
use std::{
    io::{Read, Write},
    process::{Command, Stdio},
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    time::{Duration, Instant},
};

#[derive(Deserialize)]
struct Build {
    extension: ExtensionRef,
    module: String,
    assets: Vec<String>,
}

pub(super) fn compile(
    reference: &ExtensionRef,
    draft: Option<super::tsx::Draft>,
    stop: &AtomicBool,
) -> Result<String, Diagnostic> {
    let exe = std::env::current_exe()
        .map_err(Diagnostic::new)?
        .with_file_name(format!("lattide-ext{}", std::env::consts::EXE_SUFFIX));
    use super::tsx::Draft;
    let path = match &draft {
        Some(Draft::Sources(_)) => "-".into(),
        Some(Draft::Folder(folder)) => folder.path().to_owned(),
        None => reference
            .directory(&lattide_config::path())
            .map_err(Diagnostic::new)?,
    };
    let mut command = Command::new(exe);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x08000000);
    }
    let mut child = Process(
        command
            .arg("compile")
            .arg(path)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|e| Diagnostic::new(format!("无法启动 lattide-ext · {e}")))?,
    );
    let mut input = child.0.stdin.take().unwrap();
    let output = child.0.stdout.take().unwrap();
    let (tx, rx) = mpsc::sync_channel(1);
    std::thread::Builder::new()
        .name("extension-build".into())
        .spawn(move || {
            if let Some(Draft::Sources(ref src)) = draft {
                let _ = input.write_all(src.as_bytes());
            }
            drop(input);
            let mut buf = Vec::new();
            let read = output.take(2 * 1024 * 1024 + 1).read_to_end(&mut buf);
            let _ = tx.send(read.map(|_| buf));
        })
        .map_err(Diagnostic::new)?;
    let deadline = Instant::now() + Duration::from_secs(10);
    let buf = loop {
        if stop.load(Ordering::Acquire) {
            return Err(Diagnostic::new("已取消构建"));
        }
        match rx.recv_timeout(Duration::from_millis(40)) {
            Ok(buf) => break buf.map_err(Diagnostic::new)?,
            Err(mpsc::RecvTimeoutError::Timeout) if Instant::now() < deadline => continue,
            _ => return Err(Diagnostic::new("编译器未响应")),
        }
    };
    if let Ok(d) = serde_json::from_slice::<Diagnostic>(&buf) {
        return Err(d);
    }
    let built: Build =
        serde_json::from_slice(&buf).map_err(|_| Diagnostic::new("扩展编译器未返回有效模块"))?;
    if &built.extension != reference || built.module.len() > 256 * 1024 {
        return Err(Diagnostic::new("扩展内容或权限已改变，请重新检查并授权"));
    }
    Ok(serde_json::json!({"module":built.module,"assets":built.assets}).to_string())
}
