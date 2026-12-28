//! One document per workbench. The saved source is the optimistic write
//! token. The preview has no connection to the running manager.
mod preview;
use crate::ui::*;
use ::ui::{
    code_editor::{self, CodeCompletion, CodeDiagnostic, CodeEditor, CodeLabels, CodeLanguage},
    scaled_text,
};
use lattide_config::{Config, Widget, WidgetId, WidgetPermission, WidgetProject, WidgetSetting};
use nsh_core::prelude::*;
pub(crate) use preview::Preview;

const FILES: [(&str, &str); 3] = [
    ("bar", "index.tsx"),
    ("popup", "popup.tsx"),
    ("sidebar", "sidebar.tsx"),
];
pub(crate) const EXAMPLE: &str = include_str!("../../../docs/widgets/pulse.toml");
pub(crate) fn permission(p: WidgetPermission) -> &'static str {
    use WidgetPermission::*;
    match p {
        Desktop => "窗口标题与工作区",
        System => "系统指标与音量",
        Media => "正在播放的媒体",
        Feed => "已授权来源与构建",
        Actions => "手势触发桌面动作",
    }
}
pub(crate) fn requested(p: &WidgetProject) -> String {
    if p.permissions.is_empty() {
        return "无额外权限".into();
    }
    p.permissions
        .iter()
        .map(|p| permission(*p))
        .collect::<Vec<_>>()
        .join("、")
}

fn tool(id: &'static str, label: &'static str, f: impl Fn() + 'static) -> impl IntoElement {
    labelled_button(label, id, label, || false, f)
}
fn hint(value: impl IntoReactive<SharedString>) -> impl IntoElement {
    text(value)
        .text_size(scaled_text(13.5))
        .text_color(move || palette().muted)
}
fn heading(value: &'static str) -> impl IntoElement {
    text(value)
        .text_size(scaled_text(15.))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(move || palette().text)
}
fn completions(settings: &[WidgetSetting]) -> Vec<CodeCompletion> {
    use CodeCompletion as C;
    let mut items = vec![
        C::snippet(
            "Widget",
            "export default function Widget({ data, state, settings }: WidgetContext) {\n  return <Label>{${1:data.clock}}</Label>\n}",
            "组件入口",
        ),
        C::snippet("Row", "<Row gap={8}>${1:}</Row>$0", "横排容器"),
        C::snippet("Column", "<Column gap={8}>${1:}</Column>$0", "竖排容器"),
        C::snippet("List", "<List gap={6}>${1:}</List>$0", "带分隔线列表"),
        C::snippet("Label", "<Label>{${1:data.clock}}</Label>$0", "文字"),
        C::snippet("Heading", "<Heading>${1:标题}</Heading>$0", "标题"),
        C::snippet("Progress", "<Progress value={${1:65}} />$0", "进度 0–100"),
        C::snippet("Icon", "<Icon name=\"${1:clock}\" />$0", "图标"),
        C::snippet("Divider", "<Divider />$0", "分隔线"),
        C::snippet(
            "Button",
            "<Button onPress={() => ${1:state.n = 1}}>${2:按钮}</Button>$0",
            "响应面板点击",
        ),
    ];
    for (label, desc) in [
        ("data.clock", "本地时分"),
        ("data.time", "时间（含秒）"),
        ("data.date", "日期"),
        ("data.name", "当前实例名"),
        ("data.title", "当前窗口 · desktop"),
        ("data.windows", "窗口数 · desktop"),
        ("data.workspace", "工作区 · desktop"),
        ("data.cpu", "CPU · system"),
        ("data.memory", "内存 · system"),
        ("data.volume", "音量 · system"),
        ("data.media", "媒体标题 · media"),
        ("data.status", "来源状态 · feed"),
        ("data.percent", "百分比 · feed"),
        ("data.build", "构建 · feed"),
        ("data.value", "来源值 · feed"),
        ("data.detail", "来源详情 · feed"),
        ("data.state", "内置开关值"),
        ("surface", "当前视图 · bar / popup / sidebar"),
        ("button", "手势对应的按钮序号"),
        ("WidgetContext", "组件上下文类型"),
        ("onPress", "同步按钮回调"),
        ("action", "预定义桌面动作 · actions"),
        ("state", "实例共享 JSON 对象"),
        ("settings", "当前实例的只读参数"),
        ("event", "当前手势或更新事件"),
        ("request", "动作请求 · actions"),
        ("background", "背景色 #RRGGBB"),
        ("foreground", "前景色 #RRGGBB"),
        ("radius", "圆角 0–18"),
        ("gap", "间距 0–16"),
    ] {
        items.push(C::new(label, desc));
    }
    for setting in settings {
        items.push(C::new(
            format!("settings.{}", setting.key),
            setting.label.clone(),
        ));
    }
    for name in lattide_config::WIDGET_ICONS {
        items.push(C::new(name, "图标名称"))
    }
    items
}

#[derive(Clone, Copy)]
struct Document {
    source: Signal<String>,
    config: Signal<Config>,
    id: WidgetId,
    project: Signal<WidgetProject>,
    name: Signal<String>,
    enabled: Signal<bool>,
    message: Signal<String>,
    file: Signal<usize>,
    preview: Preview,
}
impl Document {
    fn new(src: String, id: Option<&str>) -> Result<Self, String> {
        let mut c = Config::parse(&src)?;
        let id_is_new = id.is_none();
        let id = match id {
            Some(id) => WidgetId::parse(id)?,
            None => c.import_custom(EXAMPLE)?,
        };
        let w = c.custom(id).ok_or("未找到组件，请重新加载设置")?;
        let project = signal(w.tsx.clone().ok_or("请选择 TSX 组件")?);
        let name = signal(w.name.clone());
        let enabled = signal(w.script_enabled);
        let config = signal(c);
        let preview = Preview::new(
            move || project.get(),
            name.get_untracked(),
            move || config.with(|c| c.setting_values(Widget::Custom(id))),
        );
        Ok(Self {
            source: signal(src),
            id,
            project,
            name,
            enabled,
            message: signal(
                if id_is_new {
                    "新建组件 · 尚未保存"
                } else {
                    "已载入组件"
                }
                .into(),
            ),
            file: preview.surface,
            preview,
            config,
        })
    }
    fn write(self) -> Result<String, String> {
        let mut c = self.config.get_untracked();
        let project = self.project.get_untracked();
        project.validate()?;
        let enabled = self.enabled.get_untracked();
        let w = c.custom_mut(self.id).ok_or("未找到实例")?;
        if self.preview.busy.get_untracked() || self.preview.error.get_untracked().is_some() {
            return Err("请先完成语法检查并修正错误".into());
        }
        if enabled
            && (w.tsx.as_ref() != Some(&project) || !w.script_enabled)
            && !self.preview.ready()
        {
            return Err("启用前请先通过隔离预览".into());
        }
        w.tsx = Some(project);
        w.name = self.name.get_untracked();
        w.script_enabled = enabled;
        w.validate()?;
        let path = lattide_config::path();
        let src = lattide_config::save(&path, &self.source.get_untracked(), &c)?;
        self.source.set(src);
        self.config.set(c);
        Ok(if enabled {
            "已保存 · 已请求热更新"
        } else {
            "已保存 · 尚未启用"
        }
        .into())
    }
    fn save(self) {
        self.message.set(self.write().unwrap_or_else(|e| e))
    }
    fn edit(self, change: impl FnOnce(&mut WidgetProject)) {
        self.project.update(change);
        self.enabled.set(false);
        self.message.set("已修改 · 请重新授权".into());
    }
    fn sidebar(self) -> impl IntoElement {
        let properties = signal(false);
        view()
            .gap_4()
            .p_4()
            .child(
                view().items_start().child(
                    option_group(palette)
                        .child(option_button(
                            palette,
                            "studio-files",
                            "文件",
                            move || !properties.get(),
                            move || properties.set(false),
                        ))
                        .child(option_button(
                            palette,
                            "studio-properties",
                            "属性",
                            move || properties.get(),
                            move || properties.set(true),
                        )),
                ),
            )
            .child(dynamic(move || {
                if properties.get() {
                    self.properties().into_element()
                } else {
                    self.files().into_element()
                }
            }))
    }
    fn files(self) -> impl IntoElement {
        let mut left = view().gap_2();
        for (i, id) in ["studio-bar", "studio-popup", "studio-sidebar"]
            .into_iter()
            .enumerate()
        {
            let name = FILES[i].1;
            left = left.child(::ui::button::nav_button_named(
                palette,
                id,
                name,
                ::ui::icon::icons::FILE_CODE,
                move || self.file.get() == i,
                move || self.file.set(i),
            ));
        }
        left
    }
    fn properties(self) -> impl IntoElement {
        let mut left = view()
            .gap_3()
            .child(heading("组件版本"))
            .child(
                ::ui::input::input(palette, "组件版本")
                    .test_id("studio-version")
                    .auto_correct(false)
                    .value(move || self.project.with(|p| p.version.clone()))
                    .on_change(move |s| self.edit(|p| p.version = s.into())),
            )
            .child(
                view()
                    .border_t_1()
                    .border_color(move || palette().hairline)
                    .pt_4()
                    .gap_1()
                    .child(heading("声明权限"))
                    .child(hint("只开启源码需要的权限。")),
            );

        for p in WidgetPermission::ALL {
            let label = permission(p);
            left = left.child(
                view()
                    .flex_row()
                    .items_center()
                    .gap_1()
                    .child(view().flex_1().child(hint(label)))
                    .child(
                        switch(
                            palette,
                            move || label.into(),
                            move || self.project.with(|v| v.permissions.contains(&p)),
                            || false,
                            move |enabled| {
                                self.edit(|v| {
                                    v.permissions.retain(|other| *other != p);
                                    if enabled {
                                        v.permissions.push(p);
                                    }
                                })
                            },
                        )
                        .test_id(match p {
                            WidgetPermission::Desktop => "studio-desktop",
                            WidgetPermission::System => "studio-system",
                            WidgetPermission::Feed => "studio-feed",
                            WidgetPermission::Actions => "studio-actions",
                            WidgetPermission::Media => "studio-media",
                        }),
                    ),
            );
        }
        left
    }
    fn editor(self) -> impl IntoElement {
        let preview = self.preview;
        let project = self.project;
        view()
            .gap_3()
            .p_4()
            .child(
                view()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .child(
                        text(move || FILES[self.file.get()].1)
                            .test_id("studio-current-file")
                            .text_size(scaled_text(15.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(move || palette().text),
                    )
                    .child(hint(move || ["顶栏", "弹窗", "侧栏"][self.file.get()])),
            )
            .child(dynamic(move || {
                let i = self.file.get();
                untracked(|| {
                    CodeEditor::new("studio-source", FILES[i].1, CodeLanguage::Tsx, palette)
                        .height((window().height.0 - 288.).max(240.))
                        .labels(CodeLabels::ZH_CN)
                        .completions(self.config.with_untracked(|c| {
                            completions(&c.widget_settings(Widget::Custom(self.id)))
                        }))
                        .diagnostics(move || {
                            preview.error.with(|e| {
                                e.as_ref()
                                    .filter(|e| e.file == FILES[i].0)
                                    .map(|d| {
                                        vec![CodeDiagnostic::error(
                                            d.line,
                                            d.column,
                                            d.error.clone(),
                                        )]
                                    })
                                    .unwrap_or_default()
                            })
                        })
                        .render(
                            move || project.with(|p| [&p.bar, &p.popup, &p.sidebar][i].clone()),
                            move |v| {
                                if project
                                    .with_untracked(|p| [&p.bar, &p.popup, &p.sidebar][i] != v)
                                {
                                    self.edit(|p| {
                                        *[&mut p.bar, &mut p.popup, &mut p.sidebar][i] = v.into()
                                    });
                                }
                            },
                        )
                        .into_element()
                })
            }))
            .child(
                view()
                    .gap_1()
                    .border_t_1()
                    .border_color(move || palette().hairline)
                    .pt_2()
                    // CodeEditor already shows a clickable diagnostic for the open file.
                    .child(when(
                        move || {
                            preview.error.with(|e| {
                                e.as_ref()
                                    .is_none_or(|d| d.file != FILES[self.file.get()].0)
                            })
                        },
                        move || preview.status(),
                    ))
                    .child(when(
                        move || {
                            preview.error.get().is_some() && preview.frame.with(Option::is_some)
                        },
                        || hint("预览保留上次可用画面。"),
                    )),
            )
    }
    fn right(self) -> impl IntoElement {
        let preview = self.preview;
        let reference = signal(false);
        let tabs = option_group(palette)
            .child(option_button(
                palette,
                "studio-preview",
                "实时预览",
                move || !reference.get(),
                move || reference.set(false),
            ))
            .child(option_button(
                palette,
                "studio-reference",
                "参考",
                move || reference.get(),
                move || reference.set(true),
            ));
        view()
            .p_4()
            .gap_4()
            .child(
                view()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .child(tabs)
                    .child(when(move || !reference.get(), move || preview.toggle())),
            )
            .child(when(
                move || !reference.get(),
                move || {
                    view()
                        .gap_3()
                        .child(
                            view()
                                .flex_row()
                                .items_center()
                                .justify_between()
                                .child(preview.surfaces())
                                .child(labelled_button(
                                    "重建",
                                    "studio-reload",
                                    "重新构建",
                                    || false,
                                    move || preview.restart.update(|n| *n += 1),
                                )),
                        )
                        .child(preview.canvas(move || self.project.get()))
                },
            ))
            .child(when(move || reference.get(), api_reference))
    }
    fn view(self) -> impl IntoElement {
        code_editor::sync_syntax_palette(palette);
        on_key_with(
            "ctrl+s",
            KeyOptions {
                when: nsh_core::keymap::When::Always,
                ..Default::default()
            },
            move |_| self.save(),
        );
        let preview = self.preview;
        let toolbar = view()
            .flex_row()
            .items_center()
            .gap_3()
            .px_4()
            .py_3()
            .border_b_1()
            .border_color(move || palette().hairline)
            .child(heading("组件名称"))
            .child(field(
                "studio-name",
                "组件名称",
                move || self.name.get(),
                move |s| {
                    self.name.set(s.to_owned());
                    self.message.set("名称已修改 · 尚未保存".into());
                },
            ))
            .child(
                view()
                    .flex_1()
                    .min_w_0()
                    .child(hint(move || self.message.get())),
            )
            .child(hint("允许在桌面运行"))
            .child(
                switch(
                    palette,
                    || "授权此版本并在桌面运行".into(),
                    move || self.enabled.get(),
                    move || !self.enabled.get() && !preview.ready(),
                    move |v| {
                        self.enabled.set(v);
                        self.message.set("授权已修改 · 保存后生效".into());
                    },
                )
                .test_id("studio-enable"),
            )
            .child(hint("Ctrl+S"))
            .child(labelled_button(
                "保存",
                "studio-save",
                "保存组件",
                || true,
                move || self.save(),
            ));
        view()
            .size_full()
            .bg(move || palette().background)
            .child(title_bar("组件工作台"))
            .child(toolbar)
            .child(
                view()
                    .flex_1()
                    .flex_row()
                    .child(
                        scroll()
                            .w(px(212.))
                            .bg(move || palette().sidebar)
                            .child(self.sidebar()),
                    )
                    .child(scroll().flex_1().min_w_0().child(self.editor()))
                    .child(
                        scroll()
                            .w(px(336.))
                            .bg(move || palette().sidebar)
                            .child(self.right()),
                    ),
            )
    }
}
fn api_reference() -> impl IntoElement {
    view()
        .gap_3()
        .child(heading("组件 API · v1"))
        .child(hint(
            "data 读取数据，state 保存共享状态。输入 settings. 查看当前实例的只读参数。",
        ))
        .child(heading("视图元素"))
        .child(hint(
            "布局  Row  Column  List\n内容  Label  Heading  Icon\n交互  Button  Progress  Divider",
        ))
        .child(heading("隔离预览"))
        .child(hint(
            "停止输入 300 毫秒后自动构建。预览只使用模拟数据，不执行桌面动作。",
        ))
}

pub fn studio(id: Option<&str>) -> AnyElement {
    load_theme();
    match lattide_config::open(&lattide_config::path()).and_then(|src| Document::new(src, id)) {
        Ok(doc) => doc.view().into_element(),
        Err(e) => view()
            .size_full()
            .bg(move || palette().background)
            .child(title_bar("组件工作台"))
            .child(view().p_5().child(hint(e)))
            .into_element(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use nsh_testing::Headless;
    use std::time::Duration;

    #[component]
    fn StudioHarness() -> impl IntoElement {
        nsh_core::element::desktop::window()
            .id("studio")
            .content(|| {
                Document::new(lattide_config::DEFAULT.into(), None)
                    .unwrap()
                    .view()
            })
            .into_element()
    }

    #[test]
    fn studio_switches_documents_without_running_or_discarding_edits() {
        let mut cfg = nsh_engine::EngineConfig::new(nsh_engine::Root::of::<StudioHarness>());
        cfg.environment.idiom = nsh_core::platform::Idiom::Desktop;
        cfg.environment.os = nsh_core::platform::Os::Windows;
        cfg.viewport = Size::new(px(1030.), px(820.));
        let mut app = Headless::start(cfg).unwrap();
        let text = |app: &Headless| {
            app.screen()
                .input_text("id:studio-source")
                .unwrap()
                .unwrap()
                .to_owned()
        };
        app.wait_for_within("id:tsx-run", Duration::from_secs(2))
            .unwrap();
        let wait = Duration::from_secs(2);
        app.wait_for_gone("组件 API · v1", wait).unwrap();
        app.wait_for_gone("id:studio-version", wait).unwrap();
        app.wait_for_gone("id:tsx-click", wait).unwrap();
        assert!(text(&app).contains("data.clock"));
        app.type_text("id:studio-source", "/* draft */").unwrap();
        let edited = text(&app);
        assert!(edited.contains("draft"));
        app.press("id:studio-properties").unwrap();
        app.wait_for("id:studio-version").unwrap();
        app.press("id:studio-system").unwrap();
        app.press("id:studio-reference").unwrap();
        app.wait_for("组件 API · v1").unwrap();
        app.wait_for_gone("id:tsx-run", wait).unwrap();
        app.press("id:studio-preview").unwrap();
        app.press("id:studio-reload").unwrap();
        app.press("id:studio-files").unwrap();
        assert_eq!(text(&app), edited);
        for id in [
            "studio-save",
            "studio-source-complete",
            "studio-enable",
            "tsx-run",
            "studio-reload",
            "tsx-show-sidebar",
        ] {
            let bounds = app
                .screen()
                .layout(&format!("id:{id}"))
                .unwrap()
                .unwrap()
                .bounds;
            assert!(
                bounds.origin.x.0 >= 0. && bounds.origin.x.0 + bounds.size.width.0 <= 1030.,
                "{id} {bounds:?}"
            );
        }
        app.press("id:studio-popup").unwrap();
        assert!(text(&app).contains("今日进度"));
        app.press("id:studio-sidebar").unwrap();
        assert!(text(&app).contains("重置"));
        app.press("id:studio-bar").unwrap();
        assert_eq!(text(&app), edited);

        app.type_text("id:studio-source", "").unwrap();
        app.press_key("ctrl+a").unwrap();
        app.type_text("id:studio-source", "settings.tar").unwrap();
        app.wait_for("每日目标").unwrap();
        app.press_key("tab").unwrap();
        assert_eq!(text(&app), "settings.target");
    }
}
