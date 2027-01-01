//! One document per workbench. The saved source is the optimistic write
//! token. The preview has no connection to the running manager.
mod preview;
use crate::ui::*;
use ::ui::{
    code_editor::{self, CodeDiagnostic, CodeEditor, CodeLabels, CodeLanguage},
    scaled_text,
};
use lattide_config::{Config, ExtensionRef, Widget, WidgetId, WidgetPermission};
use nsh_core::prelude::*;
pub(crate) use preview::Preview;

mod completion;
mod editor;
mod upgrade;
use lattide_ext::project::{ENTRY, Files, Manifest, Project};
pub(crate) use upgrade::update_summary;

pub(crate) fn example() -> Result<Project, String> {
    let files = Files::from([
        (
            "manifest.toml".into(),
            include_str!("../../../docs/widgets/pulse/manifest.toml").into(),
        ),
        (
            ENTRY.into(),
            include_str!("../../../docs/widgets/pulse/index.tsx").into(),
        ),
        (
            "README.md".into(),
            include_str!("../../../docs/widgets/pulse/README.md").into(),
        ),
    ]);
    Project::from_files(files).map_err(|e| format!("{e:#}"))
}

pub(crate) fn insert_example(
    c: &mut Config,
    path: Option<&std::path::Path>,
) -> Result<WidgetId, String> {
    let p = example()?;
    let r = match path {
        Some(path) => p.store(path).map_err(|e| format!("{e:#}"))?,
        None => p.reference(),
    };
    c.add_extension(r, p.manifest.name, p.manifest.settings)
}
pub(crate) fn permission(p: WidgetPermission) -> &'static str {
    use WidgetPermission::*;
    match p {
        Desktop => "窗口标题与工作区",
        System => "系统指标与音量",
        Media => "读取媒体信息和进度",
        MediaControl => "播放、切歌和调整进度（需读取媒体）",
        Audio => "读取输出设备和应用音量",
        AudioControl => "切换输出、调节设备与应用音量",
        Network => "读取网络与已存 Wi-Fi 配置名",
        NetworkControl => "连接或断开已存 Wi-Fi",
        Bluetooth => "读取蓝牙设备与连接状态",
        BluetoothControl => "打开系统蓝牙连接管理",
        Power => "读取电源与电池状态",
        MediaVolume => "读写播放器独立音量（需播放控制）",
        Feed => "已授权来源与构建",
        Actions => "手势触发桌面动作",
        Storage => "在本机保存实例状态（最多 4 KiB）",
    }
}
pub(crate) fn requested(p: &ExtensionRef) -> String {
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
fn heading(value: impl IntoReactive<SharedString>) -> impl IntoElement {
    text(value)
        .text_size(scaled_text(15.))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(move || palette().text)
}
#[derive(Clone, Copy)]
struct Document {
    source: Signal<String>,
    config: Signal<Config>,
    id: WidgetId,
    files: Signal<Files>,
    baseline: Stored<Option<ExtensionRef>>,
    upgrading: Signal<bool>,
    name: Signal<String>,
    enabled: Signal<bool>,
    message: Signal<String>,
    file: Signal<String>,
    block_error: Signal<bool>,
    preview: Preview,
}
fn reference(files: &Files) -> Result<ExtensionRef, String> {
    Manifest::parse(&files["manifest.toml"])
        .map(|m| m.reference(files))
        .map_err(|e| format!("{e:#}"))
}
impl Document {
    fn new(src: String, id: Option<&str>) -> Result<Self, String> {
        let mut c = Config::parse(&src)?;
        let (id, project, baseline) = if let Some(id) = id {
            let id = WidgetId::parse(id)?;
            let r = c
                .custom(id)
                .and_then(|w| w.extension.clone())
                .ok_or("请选择已保存的扩展")?;
            let project = Project::from_dir(&r.directory(&lattide_config::path())?)
                .map_err(|e| format!("{e:#}"))?;
            if project.reference() != r {
                return Err("本机扩展快照已被修改，请重新导入源码包。".into());
            }
            (id, project, Some(r))
        } else {
            (insert_example(&mut c, None)?, example()?, None)
        };
        let w = c.custom(id).unwrap();
        let files = signal(project.files);
        let name = signal(w.name.clone());
        let enabled = signal(w.script_enabled);
        let config = signal(c);
        let preview = Preview::draft(
            move || files.with(|f| reference(f).unwrap_or_default()),
            name.get_untracked(),
            move || {
                let mut values = config.with(|c| c.setting_values(Widget::Custom(id)));
                if let Ok(m) = files.with(|f| Manifest::parse(&f["manifest.toml"])) {
                    let overrides = config.with(|c| c.custom(id).unwrap().values.clone());
                    values = m
                        .settings
                        .into_iter()
                        .map(|s| {
                            (
                                s.key.clone(),
                                overrides
                                    .get(&s.key)
                                    .filter(|v| s.validate_value(v).is_ok())
                                    .cloned()
                                    .unwrap_or(s.default),
                            )
                        })
                        .collect();
                }
                values
            },
            Some(files),
        );
        Ok(Self {
            source: signal(src),
            id,
            files,
            baseline: stored(baseline),
            upgrading: signal(false),
            name,
            enabled,
            message: signal(String::new()),
            file: signal(ENTRY.to_owned()),
            block_error: signal(false),
            preview,
            config,
        })
    }
    fn write(self) -> Result<String, String> {
        self.check_block_edit()?;
        let mut c = self.config.get_untracked();
        let path = lattide_config::path();
        let project =
            Project::from_files(self.files.get_untracked()).map_err(|e| format!("{e:#}"))?;
        let r = project.reference();
        if self.preview.busy.get_untracked()
            || self.preview.error.get_untracked().is_some()
            || self.preview.validated.get_untracked().as_ref() != Some(&r)
        {
            return Err("请先完成编译并修正错误".into());
        }
        if self.upgrading.get_untracked() && !self.preview.ready() {
            return Err("请先运行隔离预览并确认更新内容".into());
        }
        if let Some(previous) = self.baseline.get() {
            if self.upgrading.get_untracked() && r.id != previous.id {
                return Err("更新包的扩展 ID 必须与原版一致".into());
            }
            let disk =
                Project::from_dir(&previous.directory(&path)?).map_err(|e| format!("{e:#}"))?;
            if disk.reference() != previous {
                return Err("扩展目录已被外部修改，已停止保存".into());
            }
        }
        let w = c.custom_mut(self.id).ok_or("未找到实例")?;
        let enabled = self.enabled.get_untracked();
        if enabled
            && (w.extension.as_ref() != Some(&r) || !w.script_enabled)
            && !self.preview.ready()
        {
            return Err("请先预览并确认此版本".into());
        }
        w.extension = Some(r.clone());
        w.settings = project.manifest.settings.clone();
        w.values.retain(|key, value| {
            w.settings
                .iter()
                .any(|s| &s.key == key && s.validate_value(value).is_ok())
        });
        w.name = self.name.get_untracked();
        w.script_enabled = enabled;
        w.validate()?;
        if lattide_config::open(&path)? != self.source.get_untracked() {
            return Err("配置已更改，请重新加载".into());
        }
        project.store(&path).map_err(|e| format!("{e:#}"))?;
        let src = lattide_ext::installed::save(&path, &self.source.get_untracked(), &c)?;
        self.source.set(src);
        self.config.set(c);
        self.baseline.replace(Some(r));
        self.upgrading.set(false);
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
    fn change(self, file: &str, value: String) {
        if self.files.with_untracked(|f| f.get(file) == Some(&value)) {
            return;
        }
        self.enabled.set(false);
        self.preview.busy.set(true);
        self.files.update(|f| {
            f.insert(file.into(), value);
        });
        self.message.set("已修改 · 保存前请核对权限".into());
    }
    fn reference(self) -> ExtensionRef {
        self.files.with(|f| reference(f).unwrap_or_default())
    }
    fn edit_manifest(self, change: impl FnOnce(&mut toml_edit::DocumentMut)) {
        let key = "manifest.toml";
        let Ok(mut doc) = self
            .files
            .with_untracked(|f| f[key].parse::<toml_edit::DocumentMut>())
        else {
            self.message.set("请先修复 manifest.toml".into());
            return;
        };
        change(&mut doc);
        self.change(key, doc.to_string());
    }
    fn set_permission(self, permission: WidgetPermission, enabled: bool) {
        let mut r = self.reference();
        if r.id.is_empty() {
            self.message.set("请在 manifest.toml 修正声明".into());
            return;
        }
        if enabled
            && permission == WidgetPermission::MediaControl
            && !r.permissions.contains(&WidgetPermission::Media)
        {
            self.message.set("请先开启读取媒体信息和进度".into());
            return;
        }
        if enabled
            && permission == WidgetPermission::MediaVolume
            && !r.permissions.contains(&WidgetPermission::MediaControl)
        {
            self.message.set("请先开启播放控制".into());
            return;
        }
        if !enabled
            && matches!(
                permission,
                WidgetPermission::Media | WidgetPermission::MediaControl
            )
        {
            r.permissions
                .retain(|p| *p != WidgetPermission::MediaVolume);
        }
        if !enabled && permission == WidgetPermission::Media {
            r.permissions
                .retain(|p| *p != WidgetPermission::MediaControl);
        }
        if enabled
            && let Some(read) = permission.service_read()
            && !r.permissions.contains(&read)
        {
            self.message.set(format!("请先开启 {}", read.key()));
            return;
        }
        r.permissions.retain(|other| {
            *other != permission && (enabled || other.service_read() != Some(permission))
        });
        if enabled {
            r.permissions.push(permission);
        }
        let permissions: toml_edit::Array = r.permissions.iter().map(|p| p.key()).collect();
        self.edit_manifest(|doc| doc["permissions"] = toml_edit::value(permissions));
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
    fn properties(self) -> impl IntoElement {
        let mut left = view()
            .gap_3()
            .child(self.upgrade_controls())
            .child(heading("组件版本"))
            .child(
                ::ui::input::input(palette, "组件版本")
                    .test_id("studio-version")
                    .auto_correct(false)
                    .value(move || {
                        self.files.with(|files| {
                            files["manifest.toml"]
                                .parse::<toml_edit::DocumentMut>()
                                .ok()
                                .and_then(|doc| doc.get("version")?.as_str().map(str::to_owned))
                                .unwrap_or_default()
                        })
                    })
                    .on_change(move |s| {
                        self.edit_manifest(|doc| doc["version"] = toml_edit::value(s))
                    }),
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
                            move || self.reference().permissions.contains(&p),
                            || false,
                            move |enabled| self.set_permission(p, enabled),
                        )
                        .test_id(match p {
                            WidgetPermission::Audio => "studio-audio",
                            WidgetPermission::AudioControl => "studio-audio-control",
                            WidgetPermission::Network => "studio-network",
                            WidgetPermission::NetworkControl => "studio-network-control",
                            WidgetPermission::Bluetooth => "studio-bluetooth",
                            WidgetPermission::BluetoothControl => "studio-bluetooth-control",
                            WidgetPermission::Power => "studio-power",
                            WidgetPermission::Desktop => "studio-desktop",
                            WidgetPermission::System => "studio-system",
                            WidgetPermission::Feed => "studio-feed",
                            WidgetPermission::Actions => "studio-actions",
                            WidgetPermission::Storage => "studio-storage",
                            WidgetPermission::Media => "studio-media",
                            WidgetPermission::MediaControl => "studio-media-control",
                            WidgetPermission::MediaVolume => "studio-media-volume",
                        }),
                    ),
            );
        }
        left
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
                        .child(preview.canvas(move || self.reference()))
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
                for_focus: true,
                over_focused: nsh_core::keymap::OverFocused::Always,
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
        .child(heading(format!("扩展 API · v{}", lattide_config::ExtensionProtocol::CURRENT.api)))
        .child(hint(
            "data 读取数据，state 保存共享状态。输入 settings. 查看当前实例的只读参数。",
        ))
        .child(heading("编辑快捷键"))
        .child(hint("Ctrl+F 查找，Esc 关闭。Ctrl+Space 或 Alt+/ 补全。README 用 Ctrl+1、2、3 切换源码、块编辑和只读。在段首输入 / 插入块，选中文字设置格式。"))
        .child(heading("视图元素"))
        .child(hint(
            "从 ui 解构所需组件。\n布局  Panel  Row  Column  List  Divider\n内容  Label  Heading  Icon  Progress\n交互  Button  Slider\n封面  Cover（需要 media）",
        ))
        .child(hint("弹窗和侧栏可用 Panel 作为根节点。id 在实例内唯一，anchor 可选 start、end，弹窗还支持 center。togglePanel(id) 需要手势和 actions 权限。"))
        .child(hint("Cover 和 Slider 仅用于弹窗与侧栏。滑块使用唯一 id 和读屏名称 label，松开时 onChange 收到 0–100 的整数。长标题可用 truncate 单行显示。"))
        .child(heading("隔离预览"))
        .child(hint(
            "停止输入 300 毫秒后自动构建。预览时 data.preview 为 true，只使用模拟数据，不执行桌面动作。",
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

    fn workbench() -> Headless {
        let mut cfg = nsh_engine::EngineConfig::new(nsh_engine::Root::of::<StudioHarness>());
        cfg.environment.idiom = nsh_core::platform::Idiom::Desktop;
        cfg.environment.os = nsh_core::platform::Os::Windows;
        cfg.viewport = Size::new(px(1030.), px(820.));
        Headless::start(cfg).unwrap()
    }

    #[test]
    fn readme_uses_contextual_controls_and_protects_unsupported_markdown() -> Result<(), String> {
        let mut app = workbench();
        let src = "id:studio-source";
        let blocks = "id:markdown-editor";
        app.wait_for("id:studio-readme")?;
        app.press("id:studio-readme")?;
        app.press("id:markdown-source")?;
        app.type_text(src, "")?;
        app.press_key("ctrl+a")?;
        app.type_text(src, "intro")?;
        app.press_key("ctrl+2")?;
        app.type_text(blocks, "")?;
        app.press_key("ctrl+a")?;
        app.wait_for("id:markdown-editor-format")?;
        app.press_key("tab")?;
        app.press_key("enter")?;
        app.press_key("ctrl+1")?;
        assert_eq!(app.screen().input_text(src)?, Some("**intro**"));
        app.type_text(src, "")?;
        app.press_key("ctrl+a")?;
        app.type_text(src, "plain")?;
        app.press_key("ctrl+2")?;
        app.type_text(blocks, "")?;
        app.press_key("ctrl+a")?;
        app.type_text(blocks, "/code")?;
        app.wait_for("id:markdown-editor-slash-code")?;
        app.press_key("enter")?;
        app.type_text(blocks, "sample")?;
        app.press_key("ctrl+3")?;
        app.wait_for("id:markdown-preview")?;
        assert!(!app.screen().matches(blocks)?);
        app.press("id:markdown-source")?;
        assert!(app.screen().input_text(src)?.unwrap().contains("sample"));
        app.type_text(src, "")?;
        app.press_key("ctrl+a")?;
        let raw = "---\ntitle: demo\n---\n# 标题";
        app.paste(src, &nsh_core::PasteEvent::new(raw))?;
        app.press("id:markdown-block")?;
        app.wait_for("id:markdown-notice")?;
        assert_eq!(app.screen().input_text(src)?, Some(raw));
        Ok(())
    }

    #[test]
    fn inline_find_is_scoped_to_the_active_file() -> Result<(), String> {
        let mut app = workbench();
        let src = "id:studio-source";
        let find = "id:studio-source-find";
        app.wait_for(src)?;
        for file in ["studio-entry", "studio-manifest", "studio-readme"] {
            app.press(&format!("id:{file}"))?;
            if file == "studio-readme" {
                app.press("id:markdown-source")?;
            }
            assert!(!app.screen().matches(find)?);
            app.type_text(src, "")?;
            app.press_key("ctrl+a")?;
            app.type_text(src, "one two one")?;
            app.press_key("ctrl+home")?;
            for _ in 0..3 {
                app.press_key("shift+right")?;
            }
            app.press_key("ctrl+f")?;
            app.wait_for(find)?;
            assert_eq!(app.screen().input_field_text(find)?, Some("one"));
            app.press_key("enter")?;
            app.wait_for("2/2")?;
            app.press_key("escape")?;
            assert!(!app.screen().matches(find)?);
            app.press_key("ctrl+f")?;
        }
        Ok(())
    }

    #[test]
    fn suggestions_follow_the_manifest_and_replace_quoted_paths_and_tags() -> Result<(), String> {
        let mut app = workbench();
        let src = "id:studio-source";
        app.wait_for(src)?;
        app.press("id:studio-manifest")?;
        let manifest = app
            .screen()
            .input_text(src)?
            .unwrap()
            .replace("target", "quota");
        app.type_text(src, "")?;
        app.press_key("ctrl+a")?;
        app.paste(src, &nsh_core::PasteEvent::new(manifest))?;
        app.type_text("id:studio-module-name", "parts/my-clock.ts")?;
        app.press("id:studio-add-module")?;
        app.type_text(src, "")?;
        app.press_key("ctrl+a")?;
        app.type_text(src, "settings.qu")?;
        app.wait_for("每日目标")?;
        app.press_key("tab")?;
        assert_eq!(app.screen().input_text(src)?, Some("settings.quota"));
        app.press("id:studio-entry")?;
        app.type_text(src, "")?;
        app.press_key("ctrl+a")?;
        app.type_text(src, r#"import "./parts/my-cl""#)?;
        app.press_key("left")?;
        app.press_key("ctrl+space")?;
        app.wait_for("包内模块路径")?;
        app.press_key("tab")?;
        assert_eq!(
            app.screen().input_text(src)?,
            Some(r#"import "./parts/my-clock.ts""#)
        );
        app.press_key("ctrl+a")?;
        app.type_text(src, "<Ro")?;
        app.wait_for("横排容器")?;
        app.press_key("tab")?;
        assert_eq!(app.screen().input_text(src)?, Some("<Row gap={8}></Row>"));
        Ok(())
    }

    #[test]
    fn studio_switches_documents_without_running_or_discarding_edits() {
        let mut app = workbench();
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
        app.wait_for_gone("扩展 API · v2", wait).unwrap();
        app.wait_for_gone("id:studio-version", wait).unwrap();
        app.wait_for_gone("id:tsx-click", wait).unwrap();
        assert!(text(&app).contains("data.clock"));
        app.type_text("id:studio-source", "/* draft */").unwrap();
        let edited = text(&app);
        assert!(edited.contains("draft"));
        app.press("id:studio-properties").unwrap();
        app.wait_for("id:studio-version").unwrap();
        app.type_text("id:studio-version", "").unwrap();
        app.press_key("ctrl+a").unwrap();
        app.type_text("id:studio-version", "2.1.3").unwrap();
        app.press("id:studio-system").unwrap();
        app.press("id:studio-reference").unwrap();
        app.wait_for("扩展 API · v2").unwrap();
        app.wait_for_gone("id:tsx-run", wait).unwrap();
        app.press("id:studio-preview").unwrap();
        app.press("id:studio-reload").unwrap();
        app.press("id:studio-files").unwrap();
        assert_eq!(text(&app), edited);
        for id in [
            "studio-save",
            "studio-source",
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
        app.press("id:studio-readme").unwrap();
        app.wait_for("id:markdown-editor").unwrap();
        app.press("id:markdown-source").unwrap();
        assert!(text(&app).starts_with("# 潮汐计数"), "{}", text(&app));
        app.press("id:studio-manifest").unwrap();
        assert!(text(&app).contains("2.1.3"));
        assert!(text(&app).contains("system"));
        app.press("id:studio-entry").unwrap();
        assert_eq!(text(&app), edited);

        app.type_text("id:studio-source", "").unwrap();
        app.press_key("ctrl+a").unwrap();
        app.type_text("id:studio-source", "settings.tar").unwrap();
        app.wait_for("每日目标").unwrap();
        app.press_key("tab").unwrap();
        assert_eq!(text(&app), "settings.target");
        app.type_text("id:studio-module-name", "parts/Clock.tsx")
            .unwrap();
        app.press("id:studio-add-module").unwrap();
        assert!(text(&app).contains("export default"));
        app.press("id:studio-remove-module").unwrap();
        app.press("id:studio-remove-confirm").unwrap();
        assert_eq!(text(&app), "settings.target");
    }
}
