use super::*;
use crate::studio::{Preview, requested};

pub(super) fn inspector(item: Instance, active: Signal<BarTab>) -> impl IntoElement {
    let project = move || item.read(|w| w.tsx.clone().unwrap_or_default());
    let snapshot = computed(project);
    let preview = Preview::new(move || snapshot.get(), item.read(|w| w.name.clone()));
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
    let tab = signal(0);
    let option = move |id, label, n| {
        option_button(
            palette,
            id,
            label,
            move || tab.get() == n,
            move || tab.set(n),
        )
    };
    view()
        .gap_4()
        .child(
            section("TSX 组件")
                .description(move || {
                    format!(
                        "版本 {}   ·   API {}   ·   {}",
                        project().version,
                        project().api,
                        requested(&project())
                    )
                })
                .trailing(tool("custom-studio", "打开工作台", launch))
                .child(
                    view()
                        .gap_3()
                        .px_5()
                        .pb_4()
                        .child(
                            view()
                                .flex_row()
                                .items_center()
                                .flex_wrap()
                                .gap_2()
                                .child(preview.toggle())
                                .child(tool("custom-place", "编排与样式", move || {
                                    item.editor.select(id);
                                    active.set(BarTab::Layout)
                                })),
                        )
                        .child(preview.views(project))
                        .child(preview.status()),
                )
                .child(
                    setting_row(
                        palette,
                        "授权此版本在桌面运行",
                        switch(
                            palette,
                            || "授权此版本在桌面运行".into(),
                            move || item.read(|w| w.script_enabled),
                            move || !item.read(|w| w.script_enabled) && !preview.ready(),
                            move |enabled| item.edit(|w| w.script_enabled = enabled),
                        )
                        .test_id("tsx-enable"),
                    )
                    .help(move || {
                        if !item.editor.draft.with(|c| c.external_enabled) {
                            "全局已暂停，请在数据页检查总开关。"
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
            view().items_start().child(
                option_group(palette)
                    .child(option("tsx-properties", "属性", 0))
                    .child(option("custom-actions", "动作", 1))
                    .child(option("custom-data", "数据", 2)),
            ),
        )
        .child(dynamic(move || match tab.get() {
            1 => actions(item).into_element(),
            2 => sources::editor(item).into_element(),
            _ => section("显示设置")
                .child(setting_row(
                    palette,
                    "名称",
                    field(
                        "custom-name",
                        "组件名称",
                        move || item.read(|w| w.name.clone()),
                        move |s| item.edit(|w| w.name = s.into()),
                    ),
                ))
                .child(::ui::setting::numeric_row_named(
                    palette,
                    "custom-width",
                    "宽度",
                    (24., 480., 1.),
                    " px",
                    move || item.read(|w| w.width) as f64,
                    move |v| item.edit(|w| w.width = v as u16),
                ))
                .into_element(),
        }))
}
