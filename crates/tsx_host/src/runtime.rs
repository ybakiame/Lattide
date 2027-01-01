use crate::{Diagnostic, Frame, MAX_FRAME, Request, Surface};
use lattide_config::{NodeKind, WidgetAction, WidgetNode, validate_widget_nodes};
use rquickjs::{Context, Ctx, Function, Module, Runtime, Value};
use serde::Deserialize;
use std::time::{Duration, Instant};

const MAX_STATE: usize = 4096;
// JS component helpers can nest much deeper than the emitted six-level tree.
const MAX_TSX_STACK: usize = 512 * 1024;

pub struct Engine {
    pub(super) assets: Vec<String>,
    module: String,
    state: String,
    buttons: [Vec<Option<lattide_config::WidgetId>>; 3],
    sliders: [Vec<lattide_config::WidgetId>; 3],
}

#[derive(Deserialize, Default)]
#[serde(deny_unknown_fields)]
struct View {
    #[serde(default)]
    skipped: bool,
    nodes: Vec<WidgetNode>,
    panel: Option<lattide_config::widget_data::PanelSpec>,
    target_panel: Option<lattide_config::WidgetId>,
    subscriptions: Option<lattide_config::widget_data::Subscriptions>,
    action: Option<WidgetAction>,
    media_command: Option<lattide_config::widget_data::MediaCommand>,
    service_command: Option<lattide_config::services::Command>,
}

impl Engine {
    pub fn extension(module: String) -> Self {
        Self {
            module,
            assets: Vec::new(),
            state: "{}".into(),
            buttons: Default::default(),
            sliders: Default::default(),
        }
    }

    pub fn render(&mut self, mut req: Request) -> Result<String, Diagnostic> {
        let source = req.surface;
        if let Some(change) = &req.slider {
            if req.event != "slider" || req.button != 0 || change.value > 100 {
                return Err(source.error("无效滑块事件"));
            }
            if !self.sliders[source as usize].contains(&change.id) {
                req.event = "render".into();
                req.slider = None;
            }
        } else if req.event == "slider" {
            return Err(source.error("缺少滑块数据"));
        }
        if req.event == "button" {
            let previous = &self.buttons[source as usize];
            if let Some(id) = req.button_id {
                // A queued gesture for a removed button cannot target its successor.
                if let Some(index) = previous.iter().position(|v| *v == Some(id)) {
                    req.button = index as u16 + 1;
                } else {
                    req.event = "render".into();
                    req.button = 0;
                    req.button_id = None;
                }
            } else if let Some(index) = req.button.checked_sub(1) {
                req.button_id = previous.get(index as usize).copied().flatten();
            }
        } else if req.button_id.is_some() {
            return Err(source.error("只有按钮事件可指定 buttonId"));
        }
        let interactive = match req.event.as_str() {
            "button" if req.button > 0 => true,
            "click" | "right" | "middle" | "scroll_up" | "scroll_down" if req.button == 0 => true,
            "init" | "tick" | "render" | "system" | "services" | "media" | "desktop"
            | "visibility" | "slider" | "resume"
                if req.button == 0 =>
            {
                false
            }
            _ => return Err(source.error("未知事件或无效的按钮编号")),
        };
        let payload = serde_json::to_string(&req).map_err(|_| source.error("无效的事件数据"))?;
        let deadline = Instant::now() + Duration::from_millis(100);
        // Only the originating view handles this event. Secondary renders get
        // a separate realm, so globals and pending jobs cannot cross surfaces.
        let run = |file: Surface, state: &str, dispatch: bool| {
            let event = if dispatch { &req.event } else { "render" };
            let button = if dispatch { req.button } else { 0 };
            let runtime = Runtime::new().map_err(|_| file.error("无法创建脚本环境"))?;
            runtime.set_memory_limit(4 * 1024 * 1024);
            runtime.set_max_stack_size(MAX_TSX_STACK);
            runtime.set_interrupt_handler(Some(Box::new(move || Instant::now() >= deadline)));
            let context = Context::full(&runtime).map_err(|_| file.error("无法创建脚本上下文"))?;
            let result = context.with(|ctx| {
                let execute = || -> rquickjs::Result<_> {
                    let (bridge, pending) = Module::declare(
                        ctx.clone(),
                        "nsh:rt",
                        concat!(
                            include_str!(concat!(env!("OUT_DIR"), "/classes.js")),
                            include_str!("bridge.js")
                        ),
                    )?
                    .eval()?;
                    pending
                        .result::<()>()
                        .ok_or(rquickjs::Error::WouldBlock)??;
                    let render: Function = bridge.get("render")?;
                    let (widget, pending) =
                        Module::declare(ctx.clone(), "index.tsx", self.module.as_str())?.eval()?;
                    pending
                        .result::<()>()
                        .ok_or(rquickjs::Error::WouldBlock)??;
                    let widget: Function = widget.get("default")?;
                    let input = ctx.json_parse(payload.as_str())?;
                    let state = ctx.json_parse(state)?;
                    let surface = file.key();
                    let view = render.call::<_, Value>((
                        widget,
                        input,
                        state.clone(),
                        event,
                        button,
                        surface,
                        dispatch && interactive,
                    ))?;
                    Ok((encode(&ctx, view)?, encode(&ctx, state)?))
                };
                execute().map_err(|_| {
                    let err = ctx.catch();
                    let msg = err.as_exception().and_then(|e| e.message());
                    file.error(
                        msg.as_deref()
                            .unwrap_or("脚本执行失败，请检查默认导出与同步返回值"),
                    )
                })
            });
            if Instant::now() >= deadline {
                return Err(file.error("组件脚本超时"));
            }
            let (json, next) = result?;
            if json.len() > MAX_FRAME {
                return Err(file.error("组件输出超过 64 KiB"));
            }
            if next.len() > MAX_STATE
                || !next.starts_with('{')
                || serde_json::from_str::<serde_json::Value>(&next).is_err()
            {
                return Err(file.error("state 应为不超过 4096 字节的 JSON 对象"));
            }
            let view: View =
                serde_json::from_str(&json).map_err(|_| file.error("节点、样式或动作无效"))?;
            validate_widget_nodes(&view.nodes).map_err(|err| file.error(err))?;
            for node in WidgetNode::of_kind(&view.nodes, NodeKind::Image) {
                if node
                    .src
                    .as_ref()
                    .is_none_or(|name| !self.assets.contains(name))
                {
                    return Err(file.error("Image 只能引用 manifest.toml 的 assets 声明"));
                }
            }
            if file == Surface::Bar && WidgetNode::panel_only(&view.nodes) {
                return Err(file.error("顶栏仅支持紧凑单行组件。请将面板布局、字段绑定、Slider、Cover 和 keyed 列表放在弹窗或侧栏"));
            }
            Ok((view, next))
        };
        let restored = req
            .restore
            .as_ref()
            .map(|value| serde_json::to_string(value).unwrap());
        if restored.is_some() != (req.event == "resume")
            || restored.as_ref().is_some_and(|s| s.len() > MAX_STATE)
        {
            return Err(source.error("无效的恢复状态"));
        }
        let prior = restored.as_ref().unwrap_or(&self.state);
        let (first, mut state) = run(source, prior, true)?;
        if req.event == "render" || first.skipped {
            state.clone_from(&self.state);
        }
        let mut frame = Frame {
            action: if interactive { first.action } else { None },
            service_command: first.service_command.filter(|cmd| match cmd.percent() {
                Some(value) => req.slider.as_ref().is_some_and(|s| s.value == value),
                None => interactive,
            }),
            media_command: first.media_command.filter(|cmd| match cmd.percent() {
                Some(value) => req.slider.as_ref().is_some_and(|s| s.value == value),
                None => interactive,
            }),
            ..Default::default()
        };
        let target_panel = first.target_panel.filter(|_| interactive);
        let mut original = first;
        for file in Surface::ALL {
            let view = if file == source && !matches!(req.event.as_str(), "button" | "slider") {
                std::mem::take(&mut original)
            } else {
                run(file, &state, false)?.0
            };
            match file {
                Surface::Bar => {
                    frame.subscriptions = view.subscriptions;
                    frame.bar = view.nodes;
                }
                Surface::Popup => {
                    frame.panels.popup = view.panel;
                    frame.popup = view.nodes;
                }
                Surface::Sidebar => {
                    frame.panels.sidebar = view.panel;
                    frame.sidebar = view.nodes;
                }
            }
        }
        frame
            .panels
            .validate(!frame.popup.is_empty(), !frame.sidebar.is_empty())
            .map_err(|message| source.error(message))?;
        if let Some(id) = target_panel {
            // Resolve only within this validated frame. The broker still checks
            // the gesture and actions grant before dispatching either action.
            frame.action = Some(
                frame
                    .panels
                    .action(id)
                    .ok_or_else(|| source.error("未声明该面板"))?,
            );
        }
        let json = serde_json::to_string(&frame).map_err(|_| source.error("无效的组件输出"))?;
        if json.len() + 1 > MAX_FRAME {
            return Err(source.error("组件输出超过 64 KiB"));
        }
        let json = if req.capture {
            frame.checkpoint =
                Some(serde_json::from_str(&state).map_err(|_| source.error("状态无效"))?);
            serde_json::to_string(&frame).map_err(|_| source.error("状态无效"))?
        } else {
            json
        };
        // A failed secondary view must not commit a half-rendered change.
        for (i, nodes) in [&frame.bar, &frame.popup, &frame.sidebar]
            .into_iter()
            .enumerate()
        {
            self.sliders[i] = WidgetNode::of_kind(nodes, NodeKind::Slider)
                .into_iter()
                .filter(|n| !n.disabled)
                .filter_map(|n| n.id)
                .collect();
            self.buttons[i] = WidgetNode::buttons(nodes)
                .into_iter()
                .map(|n| n.id)
                .collect();
        }
        if req.event != "render" {
            self.state = state;
        }
        Ok(json)
    }
}

fn encode<'js>(ctx: &Ctx<'js>, value: Value<'js>) -> rquickjs::Result<String> {
    ctx.json_stringify(value)?
        .ok_or(rquickjs::Error::Unknown)?
        .to_string()
}
