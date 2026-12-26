#![cfg_attr(windows, windows_subsystem = "windows")]
#![forbid(unsafe_code)]
//! One process per widget. Only the validated JSON state crosses requests.
mod compiler;
mod runtime;

use lattide_config::{WidgetAction, WidgetNode};
use serde::{Deserialize, Serialize};
use std::io::{self, BufRead, Read, Write};

const MAX_LINE: usize = 320 * 1024;
const MAX_FRAME: usize = 64 * 1024;

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
enum Surface {
    Bar,
    Popup,
    Sidebar,
}

impl Surface {
    const ALL: [Self; 3] = [Self::Bar, Self::Popup, Self::Sidebar];
    fn filename(self) -> &'static str {
        match self {
            Self::Bar => "bar.tsx",
            Self::Popup => "popup.tsx",
            Self::Sidebar => "sidebar.tsx",
        }
    }
    fn error(self, msg: &str) -> Diagnostic {
        Diagnostic {
            file: self,
            line: 1,
            column: 1,
            error: msg.chars().filter(|c| !c.is_control()).take(400).collect(),
        }
    }
}

#[derive(Debug, Serialize)]
struct Diagnostic {
    file: Surface,
    line: usize,
    column: usize,
    error: String,
}

#[derive(Deserialize, Default)]
#[serde(default, deny_unknown_fields)]
struct Sources {
    bar: String,
    popup: String,
    sidebar: String,
    check: bool,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Request {
    data: serde_json::Map<String, serde_json::Value>,
    #[serde(default)]
    settings: lattide_config::WidgetValues,
    event: String,
    surface: Surface,
    button: u16,
}

#[derive(Default, Serialize)]
struct Frame {
    bar: Vec<WidgetNode>,
    popup: Vec<WidgetNode>,
    sidebar: Vec<WidgetNode>,
    #[serde(skip_serializing_if = "Option::is_none")]
    action: Option<WidgetAction>,
}

fn serve(mut input: impl BufRead, mut output: impl Write) -> io::Result<()> {
    let mut engine = None;
    loop {
        let mut line = String::new();
        let read = (&mut input).take(MAX_LINE as u64 + 1).read_line(&mut line);
        if matches!(read, Ok(0)) {
            return Ok(());
        }
        let reply = if read.is_err() || line.len() > MAX_LINE || !line.ends_with('\n') {
            Err(Surface::Bar.error("输入行过长或不完整"))
        } else if let Some(worker) = &mut engine {
            serde_json::from_str(&line)
                .map_err(|_| Surface::Bar.error("无效的事件数据"))
                .and_then(|request| runtime::Engine::render(worker, request))
        } else {
            serde_json::from_str::<Sources>(&line)
                .map_err(|_| Surface::Bar.error("无效的 TSX 文件数据"))
                .and_then(|sources| {
                    let check = sources.check;
                    let worker = runtime::Engine::new(sources)?;
                    if !check {
                        engine = Some(worker)
                    }
                    Ok(r#"{"ready":true}"#.to_string())
                })
        };
        match reply {
            Ok(json) => writeln!(output, "{json}")?,
            Err(error) => {
                serde_json::to_writer(&mut output, &error)?;
                writeln!(output)?;
                return output.flush();
            }
        }
        output.flush()?;
        if engine.is_none() {
            return Ok(());
        }
    }
}

fn main() -> io::Result<()> {
    serve(io::stdin().lock(), io::stdout().lock())
}

#[cfg(test)]
mod tests;
