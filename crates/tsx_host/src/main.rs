#![cfg_attr(windows, windows_subsystem = "windows")]
#![forbid(unsafe_code)]
//! One process per widget. Only the validated JSON state crosses requests.

mod runtime;

use lattide_config::{ExtensionProtocol, HostReady, WidgetAction, WidgetNode};
use serde::{Deserialize, Serialize};
use std::io::{self, BufRead, Read, Write};

const MAX_LINE: usize = 2 * 1024 * 1024;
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
    fn key(self) -> &'static str {
        match self {
            Self::Bar => "bar",
            Self::Popup => "popup",
            Self::Sidebar => "sidebar",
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

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Bundle {
    protocol: Option<ExtensionProtocol>,
    module: String,
    #[serde(default)]
    assets: Vec<String>,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct SliderChange {
    id: lattide_config::WidgetId,
    value: u8,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Request {
    slider: Option<SliderChange>,
    data: serde_json::Map<String, serde_json::Value>,
    #[serde(default)]
    settings: lattide_config::WidgetValues,
    event: String,
    surface: Surface,
    button: u16,
    #[serde(default, rename = "buttonId")]
    button_id: Option<lattide_config::WidgetId>,
    #[serde(rename = "expectedPanel")]
    expected_panel: Option<lattide_config::WidgetId>,
    #[serde(default)]
    capture: bool,
    #[serde(default, skip_serializing)]
    restore: Option<serde_json::Map<String, serde_json::Value>>,
}

#[derive(Default, Serialize)]
struct Frame {
    #[serde(skip_serializing_if = "lattide_config::widget_data::PanelNames::is_empty")]
    panels: lattide_config::widget_data::PanelNames,
    bar: Vec<WidgetNode>,
    popup: Vec<WidgetNode>,
    sidebar: Vec<WidgetNode>,
    #[serde(skip_serializing_if = "Option::is_none")]
    subscriptions: Option<lattide_config::widget_data::Subscriptions>,
    #[serde(skip_serializing_if = "Option::is_none")]
    checkpoint: Option<serde_json::Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    action: Option<WidgetAction>,
    #[serde(skip_serializing_if = "Option::is_none")]
    media_command: Option<lattide_config::widget_data::MediaCommand>,
    #[serde(skip_serializing_if = "Option::is_none")]
    service_command: Option<lattide_config::services::Command>,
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
            serde_json::from_str::<Bundle>(&line)
                .map_err(|_| Surface::Bar.error("无效的扩展模块"))
                .and_then(|bundle| {
                    if bundle.protocol != Some(ExtensionProtocol::CURRENT) {
                        return Err(Surface::Bar.error("扩展协议不匹配，请同步更新编译器和宿主"));
                    }
                    if bundle.module.is_empty() || bundle.module.len() > 256 * 1024 {
                        return Err(Surface::Bar.error("模块为空或过大"));
                    }
                    let mut instance = runtime::Engine::extension(bundle.module);
                    instance.assets = bundle.assets;
                    engine = Some(instance);
                    Ok(serde_json::to_string(&HostReady::CURRENT).unwrap())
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
