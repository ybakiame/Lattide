//! The editor protocol only accepts gestures and simulated parameter changes.
//! Neither host commands nor desktop data cross this boundary.
use anyhow::{Context, Result, ensure};
use lattide_config::{
    ExtensionProtocol, ExtensionRef, HostReady, WidgetId, WidgetSetting, WidgetValues,
    validate_widget_settings,
    widget_data::{Data, PanelNames, filtered},
};
use lattide_ext::project::Project;
use serde::Deserialize;
use serde_json::{Value, json};
use std::{
    env,
    io::{self, BufRead, BufReader, Read, Write},
    process::{Child, ChildStdin, ChildStdout, Command, Stdio},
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
pub(super) struct Event {
    event: String,
    surface: String,
    #[serde(default)]
    button: u16,
    #[serde(rename = "buttonId")]
    button_id: Option<WidgetId>,
    slider: Option<Value>,
    #[serde(default)]
    settings: WidgetValues,
    panel: Option<String>,
}

pub(super) fn read_line(stream: &mut impl BufRead, limit: u64) -> Result<Option<String>> {
    let mut line = String::new();
    if stream.take(limit + 1).read_line(&mut line)? == 0 {
        return Ok(None);
    }
    ensure!(line.len() as u64 <= limit, "预览消息超限");
    Ok(Some(line))
}

pub(super) struct Preview {
    _host: Host,
    input: ChildStdin,
    output: BufReader<ChildStdout>,
    reference: ExtensionRef,
    schema: Vec<WidgetSetting>,
    panels: PanelNames,
    settings: WidgetValues,
    data: Data,
    checkpoint: Option<Value>,
    watch: bool,
}

impl Preview {
    pub fn start(
        project: &Project,
        module: &str,
        watch: bool,
        previous: Option<&Preview>,
    ) -> Result<(Self, Value)> {
        let reference = project.reference();
        let previous = previous.filter(|old| {
            old.reference.id == reference.id
                && old.reference.permissions == reference.permissions
                && old.reference.version == reference.version
        });
        let mut data = filtered(&reference, &Data::sample(&project.manifest.name));
        data.panel = previous.and_then(|p| p.data.panel.clone());
        let settings = project
            .manifest
            .settings
            .iter()
            .map(|spec| {
                let value = previous
                    .and_then(|old| old.settings.get(&spec.key))
                    .filter(|v| spec.validate_value(v).is_ok())
                    .unwrap_or(&spec.default);
                (spec.key.clone(), value.clone())
            })
            .collect();
        let exe =
            env::current_exe()?.with_file_name(format!("lattide-tsx{}", env::consts::EXE_SUFFIX));
        let mut child = Host(
            Command::new(exe)
                .stdin(Stdio::piped())
                .stdout(Stdio::piped())
                .spawn()
                .context("请将 lattide-tsx 放在开发工具旁")?,
        );
        let mut input = child.0.stdin.take().unwrap();
        let mut output = BufReader::new(child.0.stdout.take().unwrap());
        writeln!(
            input,
            "{}",
            json!({"protocol":ExtensionProtocol::CURRENT,"module":module,"assets":project.manifest.assets})
        )?;
        let ready = read_line(&mut output, 65536)?.context("运行宿主未响应")?;
        ensure!(
            serde_json::from_str::<HostReady>(&ready).ok() == Some(HostReady::CURRENT),
            "组件宿主协议不匹配，请使用配套的 lattide-tsx · {ready}"
        );

        let checkpoint = previous.and_then(|p| p.checkpoint.clone());
        let event = if checkpoint.is_some() {
            "resume"
        } else {
            "init"
        };
        let mut preview = Self {
            _host: child,
            input,
            output,
            reference,
            schema: project.manifest.settings.clone(),
            panels: PanelNames::default(),
            settings,
            data,
            checkpoint,
            watch,
        };
        let frame = preview.dispatch(Event {
            event: event.into(),
            surface: "bar".into(),
            button: 0,
            button_id: None,
            slider: None,
            settings: Default::default(),
            panel: None,
        })?;
        Ok((preview, frame))
    }

    pub fn event(&mut self, event: Event) -> Result<Value> {
        ensure!(event.event != "resume", "恢复由预览宿主管理");
        self.dispatch(event)
    }

    fn resolve(&self, surface: String) -> Result<(String, Option<WidgetId>)> {
        let Some(name) = surface.strip_prefix("panel:") else {
            return Ok((surface, None));
        };
        let id = WidgetId::parse(name).map_err(anyhow::Error::msg)?;
        let action = self.panels.action(id).context("当前画面没有该命名面板")?;
        Ok((action.key(), Some(id)))
    }

    fn dispatch(&mut self, next: Event) -> Result<Value> {
        let (surface, expected) = self.resolve(next.surface)?;
        let mut settings = self.settings.clone();
        settings.extend(next.settings);
        validate_widget_settings(&self.schema, &settings).map_err(anyhow::Error::msg)?;
        if next.event == "visibility" {
            let panel = next
                .panel
                .map(|name| self.resolve(name).map(|p| p.0))
                .transpose()?;
            ensure!(
                matches!(panel.as_deref(), None | Some("popup" | "sidebar")),
                "无效面板"
            );
            self.data.panel = panel;
        }
        let restore = (next.event == "resume").then_some(&self.checkpoint);
        writeln!(
            self.input,
            "{}",
            json!({"data":self.data,"settings":settings,"event":next.event,
            "surface":surface,"expectedPanel":expected,"button":next.button,"buttonId":next.button_id,"slider":next.slider,
            "capture":self.watch,"restore":restore})
        )?;
        let line = read_line(&mut self.output, 68 * 1024 + 32)?.context("未返回预览画面")?;
        let mut frame: Value = serde_json::from_str(&line)?;
        let result = frame.as_object_mut().context("预览响应无效")?;
        if !result.contains_key("error") {
            self.panels = result
                .get("panels")
                .cloned()
                .map(serde_json::from_value)
                .transpose()?
                .unwrap_or_default();
            self.settings = settings;
            self.checkpoint = result.remove("checkpoint");
        }
        result.remove("action");
        result.remove("media_command");
        result.remove("service_command");
        result.remove("subscriptions");
        if self.watch {
            result.insert("revision".into(), self.reference.revision.clone().into());
        }
        Ok(frame)
    }
}

pub(super) fn emit(frame: &Value) -> Result<()> {
    let mut out = io::stdout().lock();
    writeln!(out, "{frame}")?;
    out.flush()?;
    Ok(())
}

pub fn render(project: &Project, module: &str, interactive: bool) -> Result<()> {
    let (mut preview, mut frame) = Preview::start(project, module, false, None)?;
    let mut events = io::stdin().lock();
    loop {
        emit(&frame)?;
        ensure!(frame.get("error").is_none(), "预览失败");
        if !interactive {
            break;
        }
        let Some(line) = read_line(&mut events, 65536)? else {
            break;
        };
        frame = preview.event(serde_json::from_str(&line)?)?;
    }
    Ok(())
}
