use super::*;
use lattide_config::BuildSource;

pub(in crate::pages) fn permissions(draft: Signal<Config>) -> impl IntoElement {
    use ::ui::{button::button_fn, list, scale::ControlSize, status::BadgeTone};
    let saved =
        use_context::<crate::Baseline>().map_or_else(|| signal(draft.get_untracked()), |b| b.0);
    let error = signal(String::new());
    let enabled = move || draft.with(|c| c.external_enabled);
    // Preserve saved order and row identity while revoking/restoring a grant.
    let sources = computed(move || {
        let mut rows = saved.with(|s| s.widget_sources.clone());
        draft.with(|c| {
            for src in &c.widget_sources {
                if !rows.contains(src) {
                    rows.push(*src);
                }
            }
        });
        rows
    });
    let rows = dynamic(move || {
        let mut results = list::list(palette, scale::container_radius);
        for (slot, src) in sources.get().into_iter().enumerate() {
            let granted = move || draft.with(|c| c.widget_sources.contains(&src));
            let previous = move || saved.with(|c| c.widget_sources.contains(&src));
            let title = move || src.name().into();
            let badge = move || {
                if !granted() {
                    (BadgeTone::Warning, "待撤销".into())
                } else if !enabled() {
                    (BadgeTone::Neutral, "已暂停".into())
                } else if !previous() {
                    (BadgeTone::Info, "待授权".into())
                } else {
                    (BadgeTone::Success, "已授权".into())
                }
            };
            let summary = move || {
                draft.with(|c| {
                    let names = c
                        .custom_widgets
                        .iter()
                        .filter(|w| w.source == Some(src))
                        .map(|w| w.name.as_str())
                        .collect::<Vec<_>>();
                    let usage = if names.is_empty() {
                        "暂无组件引用".to_owned()
                    } else {
                        format!("{} 个组件引用 · {}", names.len(), names.join("、"))
                    };
                    let state = if !granted() {
                        "保存后停止读取，可在保存前恢复"
                    } else if !enabled() {
                        if previous() {
                            "保留授权，总开关已关闭"
                        } else {
                            "保存后授权，总开关已关闭"
                        }
                    } else if !previous() {
                        "保存后允许读取"
                    } else {
                        "同一来源的组件共享授权"
                    };
                    format!("{usage}。{state}。").into()
                })
            };
            let command = move || {
                if granted() {
                    "撤销授权"
                } else {
                    "恢复授权"
                }
            };
            let action = button_fn(palette, move || command().into())
                .test_id(format!("custom-revoke-{slot}"))
                .variant(ButtonVariant::Ghost)
                .size(ControlSize::Compact)
                .spoken_fn(move || format!("{} · {}", command(), src.name()).into())
                .on_press(move || {
                    let restore = !granted();
                    draft.update(|c| {
                        match c.set_widget_source(src, restore) {
                            Ok(()) => {
                                if restore {
                                    // A round trip must restore the exact stored order.
                                    saved.with(|s| {
                                        c.widget_sources.sort_by_key(|v| {
                                            s.widget_sources
                                                .iter()
                                                .position(|x| x == v)
                                                .unwrap_or(usize::MAX)
                                        })
                                    });
                                }
                                error.set(String::new())
                            }
                            Err(e) => error.set(format!("{} · {e}", src.name())),
                        }
                    });
                });
            results = results.row(list::result_row(palette, title, badge, summary).action(action));
        }
        (!sources.with(Vec::is_empty)).then_some(results)
    });
    view()
        .gap(scale::field_gap)
        .child(
            setting_row(
                palette,
                "允许外部数据与脚本",
                switch(
                    palette,
                    || "允许外部数据与脚本".into(),
                    enabled,
                    || false,
                    move |v| draft.update(|c| c.external_enabled = v),
                )
                .test_id("custom-external"),
            )
            .flush()
            .help(move || {
                if enabled() {
                    "关闭后暂停组件脚本、外部来源和构建状态读取，保留授权。"
                } else {
                    "已暂停读取和脚本执行。重新开启后仅恢复已授权的来源和脚本。"
                }
            }),
        )
        .child(
            Type::Section
                .apply("来源授权")
                .role(AccessibilityRole::Header),
        )
        .child(note("移除组件不会撤销授权。所有修改在保存后生效。"))
        .child(when(
            move || !error.with(String::is_empty),
            move || {
                Type::Supporting
                    .apply(move || error.get())
                    .text_color(move || palette().error)
                    .accessibility_live_region(|| nsh_core::LiveRegion::Assertive)
            },
        ))
        .child(when(
            move || sources.with(Vec::is_empty),
            || {
                section_note(
                    "permissions-empty",
                    "尚未授权数据来源。可在组件的「数据」中添加。",
                )
            },
        ))
        .child(rows)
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
    let hint = computed(move || match parse() {
        Ok(_) => ::ui::form::FieldNote::Help(
            "在 local. 后填写 1–8 个小写字母或数字，以字母开头。清空并应用可解除关联。".into(),
        ),
        Err(_) => ::ui::form::FieldNote::Error(
            "请输入 local. 加 1–8 个小写字母或数字，以字母开头。".into(),
        ),
    });
    view().gap_4().child(
        section("数据来源")
            .trailing(tool(
                "custom-permissions",
                "管理全局权限",
                move || editor.leave(BarTab::Permissions),
            ))
            .child(
                view()
                    .px(scale::field_gap)
                    .pb(scale::field_gap)
                    .child(::ui::form::aligned_row(
                        palette,
                        "本地来源",
                        || None,
                        ::ui::input::input(palette, "本地来源")
                            .auto_correct(false)
                            .monospace()
                            .test_id("custom-source")
                            .placeholder("local.ci")
                            .value(move || input.get())
                            .invalid(move || hint.get().invalid())
                            .description(move || hint.get().text())
                            .on_change(move |s| {
                                input.set(s.into());
                                error.set(String::new())
                            }),
                        move || Some(hint.get()),
                    )),
            )
            .child(when(
                move || parse() != Ok(src.get()),
                move || {
                    setting_row(
                        palette,
                        "更改来源",
                        command(palette, "应用来源")
                            .test_id("custom-source-apply")
                            .disabled(move || hint.get().invalid())
                            .on_press(move || match parse() {
                                Ok(s) => item.edit(|w| w.source = s),
                                Err(e) => error.set(e.into()),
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
            ))
            .child(section_note(
                "custom-source-fields",
                if item.read(|w| w.extension.is_some()) {
                    "声明来源权限后，可读取 data.value、data.detail、data.percent 和 data.status。"
                } else {
                    "可用 {value}、{detail}、{percent} 和 {status} 显示来源数据。"
                },
            )),
    )
}
