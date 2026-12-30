#![cfg(all(feature = "code-editor", feature = "rich-editor"))]
use nsh_core::prelude::*;
use nsh_engine::{EngineConfig, Root};
use nsh_testing::Headless;
use nsh_ui_components::{
    button::button,
    code_editor::{CodeCompletion, CodeEditor, CodeEditorHandle, CodeLanguage},
    default_palette,
    markdown::{MarkdownEditor, MarkdownError, MarkdownLabels, check_markdown},
};
use std::time::Duration;

fn start(root: Root) -> Result<Headless, String> {
    let mut cfg = EngineConfig::new(root);
    cfg.environment.idiom = nsh_core::platform::Idiom::Desktop;
    cfg.environment.os = nsh_core::platform::Os::Linux;
    cfg.viewport = Size::new(px(780.), px(650.));
    let mut app = Headless::start(cfg).unwrap();
    app.first_render()?;
    Ok(app)
}
fn draft(app: &mut Headless, value: &str) -> Result<(), String> {
    let expected = format!("draft {value:?}");
    app.wait_until("current host draft", Duration::from_millis(500), |screen| {
        screen.matches(&expected).unwrap_or(false)
    })
}
#[component]
fn Source() -> impl IntoElement {
    let palette = default_palette();
    nsh_core::element::desktop::window()
        .id("source-window")
        .content(move || {
            let p = move || palette;
            let file = signal(false);
            let first = signal("abc\n🙂时钟".to_string());
            let second = signal("notes".to_string());
            let active = move || if file.get() { second } else { first };
            let epoch = signal(0u64);
            let locked = signal(false);
            let handle = CodeEditorHandle::default();
            let key = move || if file.get() { "second" } else { "first" };
            view()
                .size_full()
                .child(
                    view()
                        .flex_row()
                        .child(
                            button(p, "Switch")
                                .test_id("switch")
                                .on_press(move || file.update(|b| *b = !*b)),
                        )
                        .child(
                            button(p, "Lock")
                                .test_id("lock")
                                .on_press(move || locked.update(|b| *b = !*b)),
                        )
                        .child(
                            button(p, "Jump")
                                .test_id("jump")
                                .on_press(move || assert!(handle.reveal(2, 4))),
                        )
                        .child(
                            button(p, "Focus")
                                .test_id("focus")
                                .on_press(move || assert!(handle.focus())),
                        )
                        .child(button(p, "Reload").test_id("reload").on_press(move || {
                            active().set("loaded".into());
                            epoch.update(|n| *n += 1)
                        })),
                )
                .child(
                    CodeEditor::new("src", "Source", CodeLanguage::TypeScript, p)
                        .document_key(key)
                        .reload_on(epoch)
                        .read_only(locked)
                        .handle(handle)
                        .language_fn(move || {
                            if file.get() {
                                CodeLanguage::PlainText
                            } else {
                                CodeLanguage::TypeScript
                            }
                        })
                        .render(move || active().get(), move |s| active().set(s.into())),
                )
                .child(text(move || format!("draft {:?}", active().get())))
        })
}
#[test]
fn files_reload_read_only_and_utf16_reveal() -> Result<(), String> {
    let mut app = start(Root::of::<Source>())?;
    app.wait_for("id:src")?;
    let first = app.screen().id("id:src")?;
    app.press("id:jump")?;
    app.press_key("delete")?;
    draft(&mut app, "abc\n🙂时")?;
    assert_eq!(first, app.screen().id("id:src")?);
    app.press("id:switch")?;
    app.press("id:focus")?;
    app.press_key("ctrl+z")?;
    draft(&mut app, "notes")?;
    app.press_key("ctrl+a")?;
    app.type_text("id:src", "<Example>")?;
    draft(&mut app, "<Example>")?;
    app.press("id:lock")?;
    app.press("id:focus")?;
    app.press_key("ctrl+a")?;
    app.press_key("ctrl+c")?;
    assert_eq!(app.screen().clipboard(), Some("<Example>"));
    app.press_key("delete")?;
    app.press_key("ctrl+z")?;
    draft(&mut app, "<Example>")?;
    app.press_key("ctrl+f")?;
    app.press_key("e")?;
    assert_eq!(app.screen().input_field_text("id:src-find")?, Some("e"));
    app.press("id:lock")?;
    app.press("id:reload")?;
    app.press("id:focus")?;
    app.press_key("ctrl+z")?;
    app.press_key("ctrl+end")?;
    app.type_text("id:src", "!")?;
    draft(&mut app, "loaded!")?;
    app.press("id:switch")?;
    app.press("id:focus")?;
    app.press_key("ctrl+z")?;
    draft(&mut app, "abc\n🙂时")
}

#[component]
fn Provider() -> impl IntoElement {
    let palette = default_palette();
    nsh_core::element::desktop::window()
        .id("completion-window")
        .content(move || {
            let p = move || palette;
            let value = signal(String::new());
            let changed = signal(false);
            let trigger = signal(String::new());
            view()
                .size_full()
                .child(
                    button(p, "Update")
                        .test_id("update")
                        .on_press(move || changed.set(true)),
                )
                .child(
                    CodeEditor::new("src", "Source", CodeLanguage::TypeScript, p)
                        .document_key("entry")
                        .completion_provider(move |ctx| {
                            assert_eq!(ctx.document, "entry");
                            if let Some(c) = ctx.trigger {
                                trigger.set(c.to_owned());
                            }
                            let before = ctx.line_prefix().unwrap();
                            if let Some((_, path)) = before.rsplit_once('"') {
                                let start = ctx.column - path.encode_utf16().count();
                                return vec![
                                    CodeCompletion::new("./my-lib/view.ts", "组件路径")
                                        .replace(ctx.line, start, ctx.column),
                                ];
                            }
                            if changed.get() {
                                vec![
                                    CodeCompletion::snippet(
                                        "clock",
                                        "clock(${1:time})$0",
                                        "时钟字段",
                                    ),
                                    CodeCompletion::new("zone", "时区字段"),
                                ]
                            } else {
                                vec![]
                            }
                        })
                        .render(move || value.get(), move |s| value.set(s.into())),
                )
                .child(text(move || format!("draft {:?}", value.get())))
                .child(text(move || format!("trigger {}", trigger.get())))
        })
}
#[test]
fn quoted_path_keeps_quotes_and_replaces_its_whole_prefix() -> Result<(), String> {
    let mut app = start(Root::of::<Provider>())?;
    app.type_text("id:src", "import \"./my-lib/vi\"")?;
    app.press_key("left")?;
    app.press_key("ctrl+space")?;
    app.wait_for("组件路径")?;
    app.press_key("tab")?;
    draft(&mut app, "import \"./my-lib/view.ts\"")
}

#[test]
fn provider_sees_new_fields_and_composes_inside_snippet() -> Result<(), String> {
    let mut app = start(Root::of::<Provider>())?;
    app.type_text("id:src", "cl")?;
    assert!(!app.screen().matches("时钟字段")?);
    app.press("id:update")?;
    app.type_text("id:src", "")?;
    app.press_key("ctrl+space")?;
    app.wait_for("时钟字段")?;
    app.press_key("enter")?;
    draft(&mut app, "clock(time)")?;
    app.compose("id:src", "shijian")?;
    draft(&mut app, "clock(time)")?;
    app.compose("id:src", "时间")?;
    app.press_key("enter")?;
    draft(&mut app, "clock(时间)")
}

#[component]
fn Blocks() -> impl IntoElement {
    let palette = default_palette();
    nsh_core::element::desktop::window()
        .id("blocks-window")
        .content(move || {
            let p = move || palette;
            let original = signal("hello\r\n".to_owned());
            let key = signal(0u64);
            let error = signal(false);
            let read = signal(false);
            view()
                .size_full()
                .child(
                    view()
                        .flex_row()
                        .child(button(p, "Unsafe").test_id("unsafe").on_press(move || {
                            original.set("<div>raw</div>".into());
                            key.set(1)
                        }))
                        .child(
                            button(p, "Preview")
                                .test_id("preview")
                                .on_press(move || read.update(|v| *v = !*v)),
                        ),
                )
                .child(
                    MarkdownEditor::new("doc", "文档", "intro", p)
                        .toolbar(MarkdownLabels::ZH_CN)
                        .read_only(read)
                        .reload_on(key)
                        .render(
                            move || original.get(),
                            move |r| match r {
                                Ok(v) => {
                                    error.set(false);
                                    original.set(v)
                                }
                                Err(_) => error.set(true),
                            },
                        ),
                )
                .child(text(move || format!("draft {:?}", original.get())))
                .child(text(move || format!("risk {}", error.get())))
        })
}
#[test]
fn markdown_toolbar_undo_and_fallback() -> Result<(), String> {
    let mut app = start(Root::of::<Blocks>())?;
    app.wait_for("id:doc")?;
    app.type_text("id:doc", "")?;
    app.press_key("ctrl+a")?;
    app.press("id:doc-bold")?;
    draft(&mut app, "**hello**\r\n")?;
    app.press_key("ctrl+z")?;
    draft(&mut app, "hello\r\n")?;
    app.press("id:preview")?;
    assert!(!app.screen().matches("id:doc-bold")?);
    app.press("id:preview")?;
    app.press("id:unsafe")?;
    app.wait_for("risk true")?;
    draft(&mut app, "<div>raw</div>")
}
#[test]
fn markdown_ime_and_mode_switch() -> Result<(), String> {
    let mut app = start(Root::of::<Blocks>())?;
    app.type_text("id:doc", "")?;
    app.press_key("ctrl+a")?;
    app.compose("id:doc", "zhong")?;
    draft(&mut app, "hello\r\n")?;
    app.compose("id:doc", "中文")?;
    app.press_key("enter")?;
    app.press("id:preview")?;
    draft(&mut app, "中文\r\n")?;
    app.press("id:preview")?;
    draft(&mut app, "中文\r\n")
}
#[test]
fn markdown_supported_and_unsafe_inputs() {
    for s in [
        "",
        "# 字\r\n\r\n正文\r\n",
        "- 项目\n- 第二项",
        "[本地](./doc.md)",
        "| A | B |\n|:---|:---:|\n| 1 | 2 |",
        "| A | B |\n|---|---|\n| 1 | 2 |",
        "\x60\x60\x60html\n<div>保留</div>\n\x60\x60\x60",
    ] {
        assert_eq!(check_markdown(s), Ok(()), "{s:?}");
    }
    for s in [
        "---\na: b\n---\n",
        "x <b>HTML</b>",
        "x[^1]\n\n[^1]: 脚注",
        "![图](https://example.invalid/i.png)",
    ] {
        assert_eq!(check_markdown(s), Err(MarkdownError::Lossy), "{s:?}");
    }
}

#[path = "extension/page.rs"]
mod page;

#[component]
fn ModeSwitch() -> impl IntoElement {
    let palette = default_palette();
    nsh_core::element::desktop::window()
        .id("extension-window")
        .content(move || page::editor(move || palette, page::Mode::Source, false, false, false))
}

#[test]
fn keyboard_modes_keep_the_latest_input() -> Result<(), String> {
    let mut app = start(Root::of::<ModeSwitch>())?;
    app.type_text("id:extension.source", "")?;
    app.press_key("ctrl+a")?;
    app.type_text("id:extension.source", "intro")?;
    app.press_key("ctrl+2")?;
    app.wait_for("id:extension.blocks")?;
    app.type_text("id:extension.blocks", "")?;
    app.press_key("ctrl+end")?;
    app.type_text("id:extension.blocks", "文")?;
    app.press_key("ctrl+3")?;
    app.wait_for("id:extension.preview")?;
    app.wait_for("intro文")?;
    app.press_key("ctrl+1")?;
    app.wait_for("id:extension.source")?;
    app.press_key("ctrl+3")?;
    app.wait_for("intro文")
}

#[test]
fn path_trigger_and_indentation() -> Result<(), String> {
    let mut app = start(Root::of::<Provider>())?;
    app.type_text("id:src", "import \"./my-lib")?;
    app.type_text("id:src", "/")?;
    app.wait_for("trigger /")?;
    app.wait_for("组件路径")?;
    app.press_key("escape")?;
    app.press_key("home")?;
    app.press_key("tab")?;
    draft(&mut app, "  import \"./my-lib/\"")
}

#[test]
fn unsupported_format_does_not_overwrite_draft() -> Result<(), String> {
    let mut app = start(Root::of::<Blocks>())?;
    app.type_text("id:doc", "")?;
    app.press_key("ctrl+a")?;
    app.press_key("ctrl+u")?;
    app.wait_for("risk true")?;
    draft(&mut app, "hello\r\n")?;
    app.press_key("ctrl+z")?;
    app.wait_for("risk false")?;
    draft(&mut app, "hello\r\n")
}

#[test]
fn source_grammars_use_plain_text_for_unknown_extensions() {
    for (ext, language) in [
        (".MD", CodeLanguage::Markdown),
        ("toml", CodeLanguage::Toml),
        ("ts", CodeLanguage::TypeScript),
        ("tsx", CodeLanguage::Tsx),
        ("xyz", CodeLanguage::PlainText),
    ] {
        assert_eq!(CodeLanguage::from_extension(ext), language);
    }
}

#[test]
fn inline_find_seeds_selection_navigates_and_restores_focus() -> Result<(), String> {
    let mut app = start(Root::of::<Source>())?;
    app.wait_for("id:src")?;
    let editor = app.screen().id("id:src")?;
    assert!(!app.screen().matches("id:src-find")?);
    app.press("id:focus")?;
    app.press_key("ctrl+a")?;
    app.type_text("id:src", "one two one")?;
    app.press_key("ctrl+home")?;
    for _ in 0..3 {
        app.press_key("shift+right")?;
    }
    app.press_key("ctrl+f")?;
    app.wait_for("id:src-find")?;
    assert_eq!(app.screen().input_field_text("id:src-find")?, Some("one"));
    app.wait_for("1/2")?;
    app.press_key("enter")?;
    app.wait_for("2/2")?;
    app.press_key("shift+enter")?;
    app.wait_for("1/2")?;
    app.press_key("f3")?;
    app.wait_for("2/2")?;
    app.press_key("shift+f3")?;
    app.wait_for("1/2")?;
    app.press_key("escape")?;
    assert!(!app.screen().matches("id:src-find")?);
    assert_eq!(editor, app.screen().id("id:src")?);
    app.press_key("delete")?;
    draft(&mut app, " two one")?;
    app.press_key("ctrl+z")?;
    draft(&mut app, "one two one")?;
    app.press_key("ctrl+f")?;
    app.press_key("x")?;
    app.wait_for("0/0")?;
    app.press("id:src-close")?;
    assert!(!app.screen().matches("id:src-find")?);
    draft(&mut app, "one two one")
}

#[test]
fn completion_tracks_typing_arrows_and_manual_shortcuts_without_buttons() -> Result<(), String> {
    let mut app = start(Root::of::<Provider>())?;
    assert!(!app.screen().matches("id:src-complete")?);
    app.press("id:update")?;
    app.type_text("id:src", "data.")?;
    app.wait_for("时钟字段")?;
    app.wait_for("时区字段")?;
    app.press_key("down")?;
    app.press_key("enter")?;
    draft(&mut app, "data.zone")?;
    app.press_key("ctrl+a")?;
    app.type_text("id:src", "cl")?;
    app.wait_for("时钟字段")?;
    app.press_key("escape")?;
    assert!(!app.screen().matches("时钟字段")?);
    app.press_key("alt+/")?;
    app.wait_for("时钟字段")?;
    app.press_key("ctrl+f")?;
    app.wait_for("id:src-find")?;
    assert!(!app.screen().matches("时钟字段")?);
    app.press_key("escape")?;
    app.press_key("ctrl+space")?;
    app.wait_for("时钟字段")?;
    app.press_key("tab")?;
    draft(&mut app, "clock(time)")
}

#[test]
fn escape_dismisses_only_the_active_layer_and_find_is_local_to_the_file() -> Result<(), String> {
    let mut app = start(Root::of::<Provider>())?;
    app.press("id:update")?;
    app.type_text("id:src", "")?;
    app.press_key("ctrl+f")?;
    app.press_key("z")?;
    app.type_text("id:src", "data.")?;
    app.wait_for("时区字段")?;
    app.press_key("escape")?;
    assert!(!app.screen().matches("时区字段")?);
    assert_eq!(app.screen().input_field_text("id:src-find")?, Some("z"));
    app.press_key("escape")?;
    assert!(!app.screen().matches("id:src-find")?);
    draft(&mut app, "data.")?;

    let mut app = start(Root::of::<Source>())?;
    app.press("id:focus")?;
    app.press_key("ctrl+f")?;
    app.press_key("a")?;
    app.press("id:src-next")?;
    app.wait_for("1/1")?;
    app.press("id:switch")?;
    assert!(!app.screen().matches("id:src-find")?);
    draft(&mut app, "notes")
}

#[test]
fn markdown_source_shares_inline_find() -> Result<(), String> {
    let mut app = start(Root::of::<ModeSwitch>())?;
    app.type_text("id:extension.source", "")?;
    app.press_key("ctrl+f")?;
    app.type_text("id:extension.source-find", "工作区")?;
    app.press_key("enter")?;
    app.wait_for("1/3")?;
    app.press_key("shift+enter")?;
    app.wait_for("3/3")?;
    app.press_key("escape")?;
    assert!(!app.screen().matches("id:extension.source-find")?);
    app.press_key("ctrl+2")?;
    app.wait_for("id:extension.blocks")
}

#[test]
fn slash_inserts_each_block_from_the_keyboard() -> Result<(), String> {
    for (index, expected) in [
        "# Example",
        "- Example",
        "1. Example",
        "- [ ] Example",
        "> Example",
        "```\r\nExample\r\n```",
        "---\r\n\r\nExample",
    ]
    .into_iter()
    .enumerate()
    {
        let mut app = start(Root::of::<Blocks>())?;
        app.type_text("id:doc", "")?;
        app.press_key("ctrl+a")?;
        app.type_text("id:doc", "/")?;
        app.wait_for("id:doc-slash")?;
        for _ in 0..index {
            app.press_key("down")?;
        }
        app.press_key("enter")?;
        app.wait_for_gone("id:doc-slash", Duration::from_millis(500))?;
        app.type_text("id:doc", "Example")?;
        draft(&mut app, &format!("{expected}\r\n"))?;
    }
    Ok(())
}

#[test]
fn slash_filters_preserves_suffix_and_can_be_dismissed() -> Result<(), String> {
    let mut app = start(Root::of::<Blocks>())?;
    app.type_text("id:doc", "")?;
    app.press_key("ctrl+home")?;
    app.type_text("id:doc", "/引用")?;
    app.wait_for("id:doc-slash-quote")?;
    assert!(!app.screen().matches("id:doc-slash-heading")?);
    app.press("id:doc-slash-quote")?;
    app.type_text("id:doc", "Note")?;
    draft(&mut app, "> Note\r\n\r\nhello\r\n")?;
    app.press_key("ctrl+a")?;
    app.type_text("id:doc", "/")?;
    app.wait_for("id:doc-slash")?;
    app.press_key("escape")?;
    app.wait_for_gone("id:doc-slash", Duration::from_millis(500))?;
    draft(&mut app, "/\r\n")
}

#[test]
fn slash_ignores_paths_and_code() -> Result<(), String> {
    let mut app = start(Root::of::<Blocks>())?;
    app.type_text("id:doc", "")?;
    app.press_key("ctrl+end")?;
    app.type_text("id:doc", " /")?;
    assert!(!app.screen().matches("id:doc-slash")?);
    app.press_key("ctrl+a")?;
    app.type_text("id:doc", "/tmp/path")?;
    app.press_key("enter")?;
    app.type_text("id:doc", "/code")?;
    app.wait_for("id:doc-slash-code")?;
    app.press_key("enter")?;
    app.wait_for_gone("id:doc-slash", Duration::from_millis(500))?;
    app.type_text("id:doc", "/")?;
    draft(&mut app, "/tmp/path\r\n\r\n```\r\n/\r\n```\r\n")?;
    assert!(!app.screen().matches("id:doc-slash")?);
    Ok(())
}

#[test]
fn selection_actions_format_and_restore_the_caret() -> Result<(), String> {
    let mut app = start(Root::of::<ModeSwitch>())?;
    app.type_text("id:extension.source", "")?;
    app.press_key("ctrl+a")?;
    app.type_text("id:extension.source", "intro")?;
    app.press_key("ctrl+2")?;
    app.type_text("id:extension.blocks", "")?;
    assert!(!app.screen().matches("id:extension.blocks-format")?);
    app.press_key("ctrl+a")?;
    app.wait_for("id:extension.blocks-format")?;
    app.press_key("tab")?;
    app.press_key("escape")?;
    app.wait_for_gone("id:extension.blocks-format", Duration::from_millis(500))?;
    app.press_key("ctrl+a")?;
    app.wait_for("id:extension.blocks-format")?;
    app.press_key("tab")?;
    app.press_key("enter")?;
    app.press_key("ctrl+1")?;
    app.wait_for("**intro**")
}

#[test]
fn slash_undo_preserves_original_bytes_and_read_only_has_no_commands() -> Result<(), String> {
    let mut app = start(Root::of::<Blocks>())?;
    app.type_text("id:doc", "")?;
    app.press_key("ctrl+home")?;
    app.type_text("id:doc", "/")?;
    app.wait_for("id:doc-slash")?;
    app.press_key("up")?;
    app.press_key("enter")?;
    draft(&mut app, "---\r\n\r\nhello\r\n")?;
    app.press_key("ctrl+z")?;
    draft(&mut app, "/hello\r\n")?;
    app.press_key("ctrl+z")?;
    draft(&mut app, "hello\r\n")?;
    app.press("id:preview")?;
    assert!(!app.screen().matches("id:doc-slash")?);
    assert!(!app.screen().matches("id:doc-bold")?);
    Ok(())
}
