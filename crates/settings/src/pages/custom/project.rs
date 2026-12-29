use super::*;
use crate::studio::{Preview, requested};

pub(super) fn preview(item: Instance) -> Preview {
    let project = move || item.read(|w| w.tsx.clone().unwrap_or_default());
    Preview::new(project, item.read(|w| w.name.clone()), move || {
        item.read(CustomWidget::resolved_settings)
    })
}

pub(super) fn properties(item: Instance, preview: Preview) -> impl IntoElement {
    let project = move || item.read(|w| w.tsx.clone().unwrap_or_default());
    let message = item.editor.message;
    let id = item.id;
    let launch = move || {
        let result = (|| -> Result<(), String> {
            let src = lattide_config::open(&lattide_config::path())?;
            let c = Config::parse(&src)?;
            if c.custom(id) != item.editor.draft.with(|c| c.custom(id).cloned()).as_ref() {
                return Err("请先保存当前组件，再进入工作台。".into());
            }
            std::env::current_exe()
                .and_then(|p| {
                    std::process::Command::new(p)
                        .arg("--studio")
                        .arg(id.as_str())
                        .spawn()
                })
                .map_err(|e| e.to_string())?;
            Ok(())
        })();
        message.set(result.err().unwrap_or_default());
    };
    view()
        .gap_4()
        .child(
            section("项目与授权")
                .description(move || {
                    let project = project();
                    format!(
                        "版本 {} · API {} · {}",
                        project.version,
                        project.api,
                        requested(&project)
                    )
                })
                .trailing(tool("custom-studio", "打开工作台", launch))
                .child(
                    setting_row(
                        palette,
                        "授权此版本在桌面运行",
                        switch(
                            palette,
                            || "授权此版本在桌面运行".into(),
                            move || item.read(|w| w.script_enabled),
                            move || !item.read(|w| w.script_enabled) && !preview.ready(),
                            move |enabled| {
                                item.edit(|w| w.script_enabled = enabled);
                                message.set(String::new());
                            },
                        )
                        .test_id("tsx-enable"),
                    )
                    .help(move || {
                        if !item.editor.draft.with(|c| c.external_enabled) {
                            "全局已暂停，请在「状态栏 → 权限」检查总开关。"
                        } else if item.read(|w| w.script_enabled) {
                            "此版本已获授权，修改代码或权限后需重新授权。"
                        } else if preview.ready() {
                            "请确认信任来源，保存后生效。"
                        } else {
                            "请先运行隔离预览，确认权限后再启用。"
                        }
                    })
                    .divided(true),
                ),
        )
        .child(
            section("视图预览").trailing(preview.toggle()).child(
                view()
                    .px_5()
                    .pb_4()
                    .gap_3()
                    .child(preview.views(project))
                    .child(preview.status()),
            ),
        )
        .child(
            section("显示设置")
                .description("在编排中点击组件可调整位置、间距和参数。")
                .child(
                    setting_row(
                        palette,
                        "名称",
                        field(
                            "custom-name",
                            "组件名称",
                            move || item.read(|w| w.name.clone()),
                            move |s| item.edit(|w| w.name = s.into()),
                        ),
                    )
                    .divided(true),
                )
                .child(::ui::setting::numeric_row_named(
                    palette,
                    "custom-width",
                    "宽度",
                    (24., 480., 1.),
                    " px",
                    move || item.read(|w| w.width) as f64,
                    move |v| item.edit(|w| w.width = v as u16),
                )),
        )
}
