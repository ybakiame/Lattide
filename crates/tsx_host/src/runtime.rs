use crate::{Diagnostic, Frame, MAX_FRAME, Request, Sources, Surface, compiler};
use lattide_config::{WidgetAction, WidgetNode, validate_widget_nodes};
use rquickjs::{Context, Ctx, Function, Module, Runtime, Value};
use serde::Deserialize;
use std::time::{Duration, Instant};

const MAX_STATE: usize = 4096;

pub struct Engine {
    modules: [String; 3],
    state: String,
}

#[derive(Deserialize, Default)]
#[serde(deny_unknown_fields)]
struct View {
    nodes: Vec<WidgetNode>,
    action: Option<WidgetAction>,
}

impl Engine {
    pub fn new(source: Sources) -> Result<Self, Diagnostic> {
        use Surface::*;
        Ok(Self {
            modules: [
                compiler::compile(Bar, &source.bar)?,
                compiler::compile(Popup, &source.popup)?,
                compiler::compile(Sidebar, &source.sidebar)?,
            ],
            state: "{}".into(),
        })
    }

    pub fn render(&mut self, req: Request) -> Result<String, Diagnostic> {
        let source = req.surface;
        let interactive = match req.event.as_str() {
            "button" if req.button > 0 => true,
            "click" | "right" | "middle" | "scroll_up" | "scroll_down" if req.button == 0 => true,
            "init" | "tick" | "render" if req.button == 0 => false,
            _ => return Err(source.error("未知事件或无效的按钮编号")),
        };
        let payload = serde_json::to_string(&req).map_err(|_| source.error("无效的事件数据"))?;
        let deadline = Instant::now() + Duration::from_millis(100);
        // Only the originating view handles this event. Secondary renders get
        // a separate realm, so globals and pending jobs cannot cross surfaces.
        let run = |file: Surface, state: &str, dispatch: bool| {
            let module = &self.modules[file as usize];
            if module.is_empty() {
                return Ok((View::default(), state.to_owned()));
            }
            let event = if dispatch { &req.event } else { "render" };
            let button = if dispatch { req.button } else { 0 };
            let runtime = Runtime::new().map_err(|_| file.error("无法创建脚本环境"))?;
            runtime.set_memory_limit(4 * 1024 * 1024);
            runtime.set_max_stack_size(256 * 1024);
            runtime.set_interrupt_handler(Some(Box::new(move || Instant::now() >= deadline)));
            let context = Context::full(&runtime).map_err(|_| file.error("无法创建脚本上下文"))?;
            let result = context.with(|ctx| {
                let execute = || -> rquickjs::Result<_> {
                    let (bridge, pending) =
                        Module::declare(ctx.clone(), "nsh:rt", include_str!("bridge.js"))?
                            .eval()?;
                    pending
                        .result::<()>()
                        .ok_or(rquickjs::Error::WouldBlock)??;
                    let render: Function = bridge.get("render")?;
                    let (widget, pending) =
                        Module::declare(ctx.clone(), file.filename(), module.as_str())?.eval()?;
                    pending
                        .result::<()>()
                        .ok_or(rquickjs::Error::WouldBlock)??;
                    let widget: Function = widget.get("default")?;
                    let input = ctx.json_parse(payload.as_str())?;
                    let state = ctx.json_parse(state)?;
                    let surface = file.filename().trim_end_matches(".tsx");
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
            Ok((view, next))
        };
        let (first, state) = run(source, &self.state, true)?;
        let mut frame = Frame {
            action: if interactive { first.action } else { None },
            ..Default::default()
        };
        let mut original = first.nodes;
        for file in Surface::ALL {
            let nodes = if file == source && req.event != "button" {
                std::mem::take(&mut original)
            } else {
                run(file, &state, false)?.0.nodes
            };
            match file {
                Surface::Bar => frame.bar = nodes,
                Surface::Popup => frame.popup = nodes,
                Surface::Sidebar => frame.sidebar = nodes,
            }
        }
        let json = serde_json::to_string(&frame).map_err(|_| source.error("无效的组件输出"))?;
        if json.len() + 1 > MAX_FRAME {
            return Err(source.error("组件输出超过 64 KiB"));
        }
        // A failed secondary view must not commit a half-rendered change.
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
