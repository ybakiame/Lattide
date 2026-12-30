//! In-memory extension documentation. File access and saving belong to the host.
use nsh_core::prelude::*;
use nsh_ui_components::{
    Palette, chrome,
    code_editor::{self, CodeCompletion, CodeDiagnostic, CodeEditor, CodeLabels, CodeLanguage},
    icon::{glyph, icons},
    markdown::{MarkdownEditor, MarkdownLabels, check_markdown, markdown_preview},
    scale::{self, ControlSize, Type, space},
};

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    Source,
    Blocks,
    Preview,
}

const GUIDE: &str = "# 工作区时钟\n\n在顶栏显示当前工作区和时间。\n\n## 使用方法\n\n- 选择要显示的工作区\n- 在参数中设置 **时间格式**\n\n> 留空时跟随系统设置。\n\n```toml\n[clock]\nformat = \"HH:mm\"\n```\n";
const SCRIPT: &str = "import { clock } from \"./my-lib/clock\"\n\nexport function display(time: Date) {\n  const title = clock.format(time)\n  return title\n}\n";

pub fn editor(
    p: impl Palette,
    initial: Mode,
    script: bool,
    risky: bool,
    locked: bool,
) -> impl IntoElement {
    code_editor::sync_syntax_palette(p);
    let original = if script {
        SCRIPT.to_owned()
    } else if risky {
        format!("---\ntitle: 时钟\n---\n{GUIDE}")
    } else {
        GUIDE.to_owned()
    };
    let file = if script { "clock.ts" } else { "README.md" };
    let draft = signal(original.clone());
    let risk = signal(false);
    let failed = signal(false);
    let mode = signal(Mode::Source);
    let switch = move |next| {
        if failed.get_untracked() {
            return;
        }
        let blocked = next == Mode::Blocks && draft.with_untracked(|s| check_markdown(s).is_err());
        risk.set(blocked);
        mode.set(if blocked { Mode::Source } else { next });
    };
    switch(initial);
    let mut modes = chrome::segmented_bar(|| "编辑模式".into(), p, scale::radius);
    for (id, key, label, next) in [
        ("mode.source", "mod+1", "源码", Mode::Source),
        ("mode.blocks", "mod+2", "块编辑", Mode::Blocks),
        ("mode.preview", "mod+3", "预览", Mode::Preview),
    ] {
        let disabled = (script && next != Mode::Source) || (locked && next == Mode::Blocks);
        if !disabled {
            on_key_with(
                key,
                KeyOptions {
                    when: nsh_core::keymap::When::Always,
                    for_focus: true,
                    over_focused: nsh_core::keymap::OverFocused::Always,
                    ..Default::default()
                },
                move |_| switch(next),
            );
        }
        modes = modes.child(
            chrome::segmented_tab(
                move || label.into(),
                move || mode.get() == next,
                move || switch(next),
                p,
                scale::radius,
            )
            .test_id(id)
            .disabled(move || disabled || failed.get()),
        );
    }
    let head = if script {
        chrome::page_title(p, "扩展脚本").into_element()
    } else {
        chrome::page_toolbar(p, "扩展说明", modes).into_element()
    };
    let file_info = view()
        .flex_row()
        .items_center()
        .gap(px(space::SM))
        .text_color(move || p().muted)
        .child(glyph(icons::FILE_TEXT, ControlSize::Regular.icon()))
        .child(Type::Emphasis.apply(file).text_color(move || p().text))
        .child(Type::Supporting.apply(move || {
            if locked || mode.get() == Mode::Preview {
                "只读"
            } else if draft.with(|v| v != &original) {
                "未保存"
            } else {
                "草稿"
            }
        }));
    let content = dynamic(move || {
        let current = mode.get();
        let height = 370.;
        untracked(move || match current {
            Mode::Source => {
                let mut code = CodeEditor::new(
                    "extension.source",
                    file,
                    if script {
                        CodeLanguage::TypeScript
                    } else {
                        CodeLanguage::Markdown
                    },
                    p,
                )
                .document_key(file)
                .height(height)
                .labels(CodeLabels::ZH_CN)
                .read_only(locked);
                if script {
                    code = code
                        .completion_provider(|ctx| {
                            let line = ctx.line_prefix().unwrap_or_default();
                            if line.matches('"').count() % 2 == 1
                                && let Some((_, prefix)) = line.rsplit_once('"')
                            {
                                return vec![
                                    CodeCompletion::new("./my-lib/clock", "时钟模块").replace(
                                        ctx.line,
                                        ctx.column - prefix.encode_utf16().count(),
                                        ctx.column,
                                    ),
                                ];
                            }
                            vec![
                                CodeCompletion::snippet(
                                    "format",
                                    "format(${1:time})$0",
                                    "格式化时间",
                                ),
                                CodeCompletion::new("zone", "当前时区"),
                            ]
                        })
                        .diagnostics(move || {
                            if draft.with(|s| s.contains("clock.format")) {
                                vec![
                                    CodeDiagnostic::warning(
                                        4,
                                        23,
                                        "请检查当前版本是否支持 format。",
                                    )
                                    .length(6),
                                ]
                            } else {
                                vec![]
                            }
                        });
                }
                code.render(
                    move || draft.get(),
                    move |s| {
                        draft.set(s.into());
                        risk.set(false)
                    },
                )
                .into_element()
            }
            Mode::Blocks => MarkdownEditor::new("extension.blocks", "扩展说明", file, p)
                .height(height)
                .labels(MarkdownLabels::ZH_CN)
                .render(
                    move || draft.get(),
                    move |result| match result {
                        Ok(s) => {
                            draft.set(s);
                            failed.set(false)
                        }
                        Err(_) => failed.set(true),
                    },
                )
                .into_element(),
            Mode::Preview => view()
                .p(scale::field_gap)
                .bg(move || p().panel)
                .rounded(scale::container_radius)
                .child(
                    markdown_preview(move || draft.get().into(), p)
                        .test_id("extension.preview")
                        .accessibility_label("扩展说明预览"),
                )
                .into_element(),
        })
    });
    chrome::page_frame(p).child(
        chrome::page_column()
            .flex_1()
            .min_h_0()
            .py(scale::page_inset)
            .gap(scale::field_gap)
            .child(head)
            .child(file_info)
            .child(when(
                move || risk.get() || failed.get(),
                move || {
                    Type::Supporting
                        .apply(move || {
                            if failed.get() {
                                "无法保留本次编辑，请撤销后重试。"
                            } else {
                                "块编辑无法保留全部内容，请用源码编辑。"
                            }
                        })
                        .test_id("extension.notice")
                        .text_color(move || p().warning)
                },
            ))
            .child(scroll().min_h_0().flex_1().child(content)),
    )
}
