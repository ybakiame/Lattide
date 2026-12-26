use super::*;
use lattide_config::BuildSource;

pub(super) fn permissions(editor: Editor) -> impl IntoElement {
    let draft = editor.draft;
    section("外部数据与脚本")
        .description("授权按来源生效，所有引用同一来源的组件共享。移除组件不会撤销授权。")
        .child(
            setting_row(
                palette,
                "允许外部数据与脚本",
                switch(
                    palette,
                    || "允许外部数据与脚本".into(),
                    move || draft.with(|c| c.external_enabled),
                    || false,
                    move |v| draft.update(|c| c.external_enabled = v),
                )
                .test_id("custom-external"),
            )
            .help("关闭后暂停所有组件脚本、外部来源和构建状态读取")
            .divided(true),
        )
        .child(each(
            move || draft.with(|c| c.widget_sources.clone()),
            |s| *s,
            move |s, _| {
                let src = s.get();
                setting_row(
                    palette,
                    src.name(),
                    command(palette, "撤销授权")
                        .test_id(format!("custom-revoke-{}", src.name()))
                        .spoken(format!("撤销 {} 的授权", src.name()))
                        .on_press(move || {
                            draft.update(|c| {
                                if let Err(e) = c.set_widget_source(src, false) {
                                    editor.message.set(e);
                                }
                            })
                        }),
                )
                .divided(true)
            },
        ))
}

pub(super) fn editor(item: Instance) -> impl IntoElement {
    let editor = item.editor;
    let draft = editor.draft;
    let src = computed(move || item.read(|w| w.source));
    let input = signal(String::new());
    effect(move || input.set(src.get().map(BuildSource::name).unwrap_or_default()));
    let parse = move || {
        input.with(|s| {
            if s.is_empty() {
                Ok(None)
            } else {
                BuildSource::parse(s).map(Some)
            }
        })
    };
    let active = move || {
        src.get()
            .is_some_and(|s| draft.with(|c| c.widget_sources.contains(&s)))
    };
    let error = signal(String::new());
    view()
        .gap_4()
        .child(
            section("数据来源")
                .description(
                    "输入 local. 加 1–8 个小写字母或数字，以字母开头。留空后应用可解除关联。",
                )
                .child(
                    setting_row(
                        palette,
                        "本地来源",
                        ::ui::input::input(palette, "本地来源")
                            .auto_correct(false)
                            .width(228.)
                            .monospace()
                            .test_id("custom-source")
                            .placeholder("local.ci")
                            .value(move || input.get())
                            .invalid(move || parse().is_err())
                            .on_change(move |s| {
                                input.set(s.into());
                                error.set(String::new())
                            }),
                    )
                    .divided(true),
                )
                .child(when(
                    move || parse() != Ok(src.get()),
                    move || {
                        setting_row(
                            palette,
                            "更改来源",
                            tool("custom-source-apply", "应用来源", move || {
                                match parse() {
                                    Ok(s) => item.edit(|w| w.source = s),
                                    Err(e) => error.set(e.into()),
                                }
                            }),
                        )
                        .help("应用后才会写入草稿")
                        .divided(true)
                    },
                ))
                .child(when(
                    move || !error.with(String::is_empty),
                    move || {
                        text(move || error.get())
                            .text_size(scaled_text(13.5))
                            .text_color(move || palette().error)
                            .px_5()
                            .pb_3()
                    },
                ))
                .child(when(
                    move || src.get().is_some(),
                    move || {
                        setting_row(
                            palette,
                            move || src.get().map(BuildSource::name).unwrap_or_default(),
                            when(
                                move || !active(),
                                move || {
                                    tool("custom-grant", "授权此来源", move || {
                                        if let Some(s) = src.get() {
                                            draft.update(|c| {
                                                if let Err(e) = c.set_widget_source(s, true) {
                                                    error.set(e);
                                                }
                                            });
                                        }
                                    })
                                },
                            ),
                        )
                        .help(move || {
                            if !active() {
                                "尚未授权".to_string()
                            } else if !draft.with(|c| c.external_enabled) {
                                "已授权，外部数据已暂停".into()
                            } else {
                                "已授权".into()
                            }
                        })
                        .divided(true)
                    },
                )),
        )
        .child(note(
            "用 {value}、{detail}、{percent}、{status} 显示来源上报的内容。",
        ))
        .child(permissions(editor))
}
