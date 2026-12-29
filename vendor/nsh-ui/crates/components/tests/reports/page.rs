//! In-memory excerpts of task review, network diagnostics and source permissions.
//! No session store, network client, script runtime or product configuration.
use nsh_core::prelude::*;
use nsh_ui_components::{
    Palette,
    button::{ButtonVariant, button, button_fn},
    chrome,
    list::{self, detail, result_row},
    scale::{self, ControlSize, Type, space},
    setting::setting_row,
    status::BadgeTone,
    switch::switch,
};
use std::time::Duration;

fn rows(p: impl Palette) -> list::List<impl Palette> {
    list::list(p, || px(scale::style().radii().container).into())
}

fn page(p: impl Palette, body: impl IntoElement) -> AnyElement {
    chrome::page_frame(p)
        .child(
            scroll().size_full().child(
                view()
                    .w_full()
                    .items_center()
                    .child(chrome::page_column().py(scale::page_inset).child(body)),
            ),
        )
        .into_element()
}

fn notice(p: impl Palette, message: impl IntoReactive<SharedString>) -> impl IntoElement {
    Type::Supporting
        .apply(message)
        .text_color(move || p().muted)
        .role(AccessibilityRole::Status)
        .accessibility_live_region(|| nsh_core::LiveRegion::Polite)
}

pub fn delivery(p: impl Palette, missing: bool) -> AnyElement {
    let reports = rows(p)
        .row(
            result_row(
                p,
                || "订阅更新".into(),
                || (BadgeTone::Danger, "失败".into()),
                || "更新超时，未找到关联复检。".into(),
            )
            .details("report.failed", signal(true), move || {
                view()
                    .gap(px(space::SM))
                    .child(detail(
                        p,
                        "检查命令",
                        "cargo test --locked -p lanpath-client subscription::tests::refresh",
                    ))
                    .child(detail(p, "范围", "Linux · 订阅刷新与超时处理"))
                    .child(detail(
                        p,
                        "来源会话",
                        if missing {
                            "记录已移除，无法核对原报告。"
                        } else {
                            "修复订阅更新超时 · 8e31ac04"
                        },
                    ))
                    .into_element()
            }),
        )
        .row(
            result_row(
                p,
                || "规则集缓存".into(),
                || (BadgeTone::Warning, "需复查".into()),
                || "报告通过后代码有改动，请核对当前版本。".into(),
            )
            .details("report.stale", signal(false), move || {
                view()
                    .gap(px(space::SM))
                    .child(detail(
                        p,
                        "检查命令",
                        "cargo test --locked -p lanpath-client rulesets",
                    ))
                    .child(detail(p, "来源会话", "更新本地缓存 · 703bd29f"))
                    .into_element()
            }),
        )
        .row(
            result_row(
                p,
                || "桌面界面".into(),
                || (BadgeTone::Neutral, "未运行".into()),
                || "缺少可用的 Windows 桌面环境。".into(),
            )
            .details("report.pending", signal(false), move || {
                detail(p, "来源会话", "检查更新反馈 · 18ae0062").into_element()
            }),
        )
        .row(
            result_row(
                p,
                || "代码格式".into(),
                || (BadgeTone::Success, "通过".into()),
                || "当前提交，覆盖整个工作区。".into(),
            )
            .details("report.passed", signal(false), move || {
                view()
                    .gap(px(space::SM))
                    .child(detail(p, "检查命令", "cargo fmt --all -- --check"))
                    .child(detail(p, "来源会话", "检查更新反馈 · 18ae0062"))
                    .into_element()
            }),
        );
    page(
        p,
        view()
            .gap(scale::section_gap)
            .child(chrome::page_header(
                p,
                "任务检查",
                "以下为 Agent 报告，未经独立验证。采信复检前请核对范围。",
            ))
            .child(
                list::section(p, "修复订阅更新超时")
                    .trailing(
                        Type::Caption
                            .apply("4 份报告")
                            .text_color(move || p().muted),
                    )
                    .child(reports),
            ),
    )
}

pub fn diagnostics(p: impl Palette, loading: bool) -> AnyElement {
    let busy = signal(false);
    let recovered = signal(false);
    let owner = Owner::current();
    let retry_ref = element_ref();
    let results_ref = element_ref();
    let return_to_retry = signal(false);
    results_ref.on_focus_in(move || return_to_retry.set(false));
    let run = move |user_initiated| {
        if busy.get() {
            return;
        }
        return_to_retry.set(user_initiated);
        busy.set(true);
        owner.run(|| {
            set_timeout(Duration::from_millis(1400), move || {
                recovered.set(true);
                busy.set(false);
                if return_to_retry.get() {
                    retry_ref.focus();
                }
            });
        });
    };
    if loading {
        run(false);
    }
    let retry = button(p, "重新诊断")
        .variant(ButtonVariant::Primary)
        .test_id("diagnostics.run")
        .loading(move || busy.get(), "诊断中…")
        .focus_ref(retry_ref)
        .on_press(move || run(true));
    let steps = rows(p)
        .row(
            result_row(
                p,
                || "系统 DNS 解析（直连）".into(),
                || (BadgeTone::Success, "通过".into()),
                || "解析到 1 个地址。".into(),
            )
            .measure(|| "12 ms".into())
            .details("step.dns", signal(false), move || {
                detail(p, "解析结果", "192.0.2.17").into_element()
            }),
        )
        .row(
            result_row(
                p,
                || "直连 TCP 443".into(),
                move || {
                    if recovered.get() {
                        (BadgeTone::Success, "通过".into())
                    } else {
                        (BadgeTone::Danger, "失败".into())
                    }
                },
                move || {
                    if recovered.get() {
                        "直连可达。".into()
                    } else {
                        "直连超时，请检查目标端口是否可达。".into()
                    }
                },
            )
            .measure(move || {
                if recovered.get() {
                    "86 ms".into()
                } else {
                    "5000 ms".into()
                }
            })
            .details("step.tcp", signal(true), move || {
                view()
                    .gap(px(space::SM))
                    .child(detail(p, "目标地址", "192.0.2.17:443"))
                    .child(detail(p, "连接结果", move || {
                        if recovered.get() {
                            "已建立 TCP 连接"
                        } else {
                            "等待 5 秒后仍未收到响应"
                        }
                    }))
                    .into_element()
            }),
        )
        .row(result_row(
            p,
            || "核心运行状态".into(),
            || (BadgeTone::Info, "提示".into()),
            || "核心未运行。启动代理后可检查完整链路。".into(),
        ))
        .row(result_row(
            p,
            || "核心全链路（mixed 入站）".into(),
            || (BadgeTone::Neutral, "跳过".into()),
            || "需要运行中的核心。".into(),
        ));
    page(
        p,
        view()
            .gap(scale::section_gap)
            .child(chrome::page_toolbar(p, "网络诊断", retry))
            .child(
                list::section(p, "example.org")
                    .child(notice(p, move || {
                        if busy.get() {
                            "正在诊断，以下为上次结果。"
                        } else if recovered.get() {
                            "直连已恢复，仍有 1 项跳过。"
                        } else {
                            "1 项失败，1 项跳过。"
                        }
                    }))
                    .child(view().element_ref(&results_ref).child(steps)),
            ),
    )
}

pub fn permissions(p: impl Palette, paused: bool, draft: bool) -> AnyElement {
    let enabled = signal(!paused);
    let mut sources = rows(p);
    for (id, name, usage, revoked) in [
        (
            "source.main",
            "local.release",
            "发布进度和构建摘要共用此来源。",
            draft,
        ),
        ("source.test", "local.tests", "测试结果使用此来源。", false),
        ("source.docs", "local.docs", "文档构建使用此来源。", false),
    ] {
        let revoked = signal(revoked);
        let command = move || {
            if revoked.get() {
                "恢复授权"
            } else {
                "撤销授权"
            }
        };
        sources = sources.row(
            result_row(
                p,
                move || name.into(),
                move || {
                    if revoked.get() {
                        (BadgeTone::Warning, "待撤销".into())
                    } else if enabled.get() {
                        (BadgeTone::Success, "已授权".into())
                    } else {
                        (BadgeTone::Neutral, "已暂停".into())
                    }
                },
                move || {
                    if revoked.get() {
                        "保存后，所有引用此来源的组件将停止读取。".into()
                    } else {
                        usage.into()
                    }
                },
            )
            .action(
                button_fn(p, move || command().into())
                    .test_id(id)
                    .size(ControlSize::Compact)
                    .spoken_fn(move || format!("{} {}", command(), name).into())
                    .on_press(move || revoked.update(|v| *v = !*v)),
            ),
        );
    }
    page(
        p,
        view()
            .gap(scale::section_gap)
            .child(chrome::page_header(
                p,
                "外部数据与脚本",
                "修改仅写入草稿。授权按来源共享，移除组件不会撤销授权。",
            ))
            .child(
                setting_row(
                    p,
                    "允许外部数据与脚本",
                    switch(
                        p,
                        || "允许外部数据与脚本".into(),
                        move || enabled.get(),
                        || false,
                        move |on| enabled.set(on),
                    )
                    .test_id("sources.enabled"),
                )
                .help(move || {
                    if enabled.get() {
                        "关闭后将暂停脚本和外部数据读取。"
                    } else {
                        "已暂停读取，现有授权仍保留。"
                    }
                })
                .flush()
                .divided(true),
            )
            .child(list::section(p, "数据来源").child(sources)),
    )
}
