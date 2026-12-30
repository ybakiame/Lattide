//! The editor protocol only accepts gestures and simulated parameter changes.
//! Neither host commands nor desktop data cross this boundary.
use anyhow::{Context, Result, ensure};
use lattide_config::{
    WidgetValues, validate_widget_settings,
    widget_data::{Data, filtered},
};
use lattide_ext::project::Project;
use serde::Deserialize;
use serde_json::{Value, json};
use std::{
    env,
    io::{self, BufRead, BufReader, Read, Write},
    process::{Child, Command, Stdio},
};

struct Host(Child);
impl Drop for Host {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Event {
    event: String,
    surface: String,
    #[serde(default)]
    button: u16,
    #[serde(default)]
    settings: WidgetValues,
    panel: Option<String>,
}

fn read_line(stream: &mut impl BufRead) -> Result<Option<String>> {
    let mut line = String::new();
    if stream.take(65537).read_line(&mut line)? == 0 {
        return Ok(None);
    }
    ensure!(line.len() <= 65536, "预览消息超过 64 KiB");
    Ok(Some(line))
}

pub fn render(project: &Project, module: &str, interactive: bool) -> Result<()> {
    let mut data = filtered(&project.reference(), &Data::sample(&project.manifest.name));
    let mut settings: WidgetValues = project
        .manifest
        .settings
        .iter()
        .map(|s| (s.key.clone(), s.default.clone()))
        .collect();
    let exe = env::current_exe()?.with_file_name(format!("lattide-tsx{}", env::consts::EXE_SUFFIX));
    let mut child = Host(
        Command::new(exe)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .context("请将 lattide-tsx 放在开发工具旁")?,
    );
    let mut input = child.0.stdin.take().unwrap();
    let mut output = BufReader::new(child.0.stdout.take().unwrap());
    writeln!(input, "{}", json!({"module":module}))?;
    let ready = read_line(&mut output)?.context("运行宿主未响应")?;
    ensure!(ready.trim_end() == r#"{"ready":true}"#, "{ready}");
    let mut next = Event {
        event: "init".into(),
        surface: "bar".into(),
        button: 0,
        settings: Default::default(),
        panel: None,
    };
    let mut events = io::stdin().lock();
    loop {
        if next.event == "visibility" {
            ensure!(
                matches!(next.panel.as_deref(), None | Some("popup" | "sidebar")),
                "无效面板"
            );
            data.panel = next.panel;
        }
        settings.extend(next.settings);
        validate_widget_settings(&project.manifest.settings, &settings)
            .map_err(anyhow::Error::msg)?;
        writeln!(
            input,
            "{}",
            json!({"data":data,"settings":settings,"event":next.event,"surface":next.surface,"button":next.button})
        )?;
        let line = read_line(&mut output)?.context("未返回预览画面")?;
        let mut frame: Value = serde_json::from_str(&line)?;
        let result = frame.as_object_mut().context("预览响应无效")?;
        result.remove("action");
        result.remove("media_command");
        result.remove("subscriptions");
        println!("{frame}");
        io::stdout().flush()?;
        ensure!(frame.get("error").is_none(), "预览失败");
        if !interactive {
            break;
        }
        let Some(line) = read_line(&mut events)? else {
            break;
        };
        next = serde_json::from_str(&line)?;
    }
    drop(input);
    ensure!(child.0.wait()?.success(), "预览宿主异常退出");
    Ok(())
}
