//! Lanpath-inspired subscription fixture. The schedule, global defaults and
//! asynchronous acknowledgement are examples only. No network or storage.
use nsh_core::prelude::*;
use nsh_ui_components::{
    Palette,
    button::{ButtonVariant, button, button_fn},
    chrome,
    form::{self, Choice, Draft, FieldNote, SaveState, SelectItem},
    input::input,
    list,
    scale::{self, ControlSize, Type, space},
    status::{self, BadgeTone},
    switch::switch,
};
use std::time::Duration;

#[derive(Clone, PartialEq)]
struct Subscription {
    name: String,
    address: String,
    auto: bool,
    interval: &'static str,
    timeout: String,
    agent: String,
}

const INTERVALS: [(&str, &str); 5] = [
    ("global", "沿用全局（每 6 小时）"),
    ("1h", "每小时"),
    ("6h", "每 6 小时"),
    ("12h", "每 12 小时"),
    ("24h", "每天"),
];

#[derive(Clone, Copy, PartialEq, Eq)]
enum TextField {
    Name,
    Address,
    Timeout,
    Agent,
}
use TextField::*;
const FIELDS: [TextField; 4] = [Name, Address, Timeout, Agent];
type Model = Draft<Subscription>;

impl TextField {
    fn value(self, doc: &mut Subscription) -> &mut String {
        match self {
            Name => &mut doc.name,
            Address => &mut doc.address,
            Timeout => &mut doc.timeout,
            Agent => &mut doc.agent,
        }
    }
    fn read(self, doc: &Subscription) -> &str {
        match self {
            Name => &doc.name,
            Address => &doc.address,
            Timeout => &doc.timeout,
            Agent => &doc.agent,
        }
    }
    fn advanced(self) -> bool {
        matches!(self, Timeout | Agent)
    }
    fn changed(self, d: &Model) -> bool {
        self.read(d.values()) != self.read(d.saved())
    }
    fn error(self, s: &Subscription) -> Option<&'static str> {
        let text = self.read(s);
        match self {
            Name if text.trim().is_empty() => Some("请填写订阅名称。"),
            Name if text.chars().count() > 40 => Some("名称最多 40 个字符。"),
            Address if text.is_empty() => Some("请填写订阅地址。"),
            Address
                if text.contains(char::is_whitespace)
                    || !text.starts_with("https://")
                    || !url::Url::parse(text).is_ok_and(|url| {
                        url.has_host() && url.username().is_empty() && url.password().is_none()
                    }) =>
            {
                Some("请填写不含账号和密码的 HTTPS 地址。")
            }
            Timeout
                if !text.is_empty()
                    && !(text.bytes().all(|b| b.is_ascii_digit())
                        && text.parse::<u8>().is_ok_and(|n| (1..=120).contains(&n))) =>
            {
                Some("请输入 1–120 之间的整数，或留空沿用全局。")
            }
            Agent
                if !text.is_empty()
                    && (text.trim().is_empty()
                        || text.chars().count() > 80
                        || text.contains(char::is_control)) =>
            {
                Some("请填写 1–80 个可见字符，或留空沿用全局。")
            }
            _ => None,
        }
    }
    fn note(self, s: &Subscription) -> Option<FieldNote> {
        if let Some(error) = self.error(s) {
            return Some(FieldNote::Error(error.into()));
        }
        let hint = match self {
            Address => "仅支持 HTTPS 地址。",
            Timeout => "范围 1–120 秒，全局值为 15 秒。",
            Agent => "全局标识为 Lanpath。",
            Name => return None,
        };
        Some(FieldNote::Help(hint.into()))
    }
}

fn changes(d: &Model) -> usize {
    FIELDS.iter().filter(|k| k.changed(d)).count()
        + usize::from(d.values().auto != d.saved().auto)
        + usize::from(d.values().interval != d.saved().interval)
}

fn field(
    p: impl Palette,
    d: Signal<Model>,
    key: TextField,
    reference: ElementRef,
) -> impl IntoElement {
    let (id, label, hint) = match key {
        Name => ("sub.name", "订阅名称", ""),
        Address => ("sub.address", "订阅地址", "https://"),
        Timeout => ("sub.timeout", "请求超时", "15"),
        Agent => ("sub.agent", "客户端标识", "Lanpath"),
    };
    let note = computed(move || d.with(|d| key.note(d.values())));
    let control = input(p, label)
        .test_id(id)
        .focus_ref(reference)
        .auto_correct(false)
        .placeholder(hint)
        .disabled(move || d.with(|d| d.state() == SaveState::Saving))
        .invalid(move || note.with(|n| n.as_ref().is_some_and(FieldNote::invalid)))
        .description(move || note.with(|n| n.as_ref().map(FieldNote::text).unwrap_or_default()))
        .value(move || d.with(|d| key.read(d.values()).to_owned()))
        .on_change(move |v| d.update(|d| d.edit(|s| *key.value(s) = v.into())));
    let editor = if key == Timeout {
        let custom = move || d.with(|d| !d.values().timeout.is_empty());
        view()
            .flex_row()
            .items_center()
            .gap(px(space::SM))
            .child(control.width(scale::READOUT + space::XL))
            .child(Type::Body.apply("秒").text_color(move || p().muted))
            .child(when(custom, move || {
                button(p, "恢复继承")
                    .test_id("sub.inherit")
                    .spoken("请求超时恢复继承")
                    .size(ControlSize::Compact)
                    .variant(ButtonVariant::Ghost)
                    .disabled(move || d.with(|d| d.state() == SaveState::Saving))
                    .on_press(move || {
                        d.update(|d| d.edit(|s| s.timeout.clear()));
                        reference.focus();
                    })
            }))
            .into_element()
    } else {
        control.into_element()
    };
    form::aligned_row(
        p,
        label,
        move || d.with(|d| key.changed(d)).then_some("已修改"),
        editor,
        move || note.get(),
    )
}

fn schedule(p: impl Palette, d: Signal<Model>) -> impl IntoElement {
    let auto = move || d.with(|d| d.values().auto);
    let busy = move || d.with(|d| d.state() == SaveState::Saving);
    let interval_changed = move || d.with(|d| d.values().interval != d.saved().interval);
    let toggle = switch(
        p,
        || "自动更新".into(),
        auto,
        busy,
        move |on| d.update(|d| d.edit(|s| s.auto = on)),
    )
    .test_id("sub.auto");
    let trailing = view()
        .flex_row()
        .items_center()
        .gap(px(space::SM))
        .child(when(
            move || d.with(|d| d.values().auto != d.saved().auto),
            move || {
                Type::Caption
                    .apply("已修改")
                    .text_color(move || p().primary)
            },
        ))
        .child(toggle);
    list::section(p, "自动更新")
        .trailing(trailing)
        .child(when(auto, move || {
            let interval = Choice::new("sub.interval", "更新间隔")
                .full_width()
                .stable_keys()
                .disabled(busy)
                .render(
                    p,
                    || {
                        INTERVALS
                            .map(|(key, title)| SelectItem::new(key, title))
                            .to_vec()
                    },
                    move || d.with(|d| d.values().interval.to_owned()),
                    move |v| {
                        if let Some(&(key, _)) = INTERVALS.iter().find(|(k, _)| *k == v) {
                            d.update(|d| d.edit(|s| s.interval = key))
                        }
                    },
                );
            form::aligned_row(
                p,
                "更新间隔",
                move || interval_changed().then_some("已修改"),
                interval,
                || None,
            )
        }))
        .child(when(
            move || !auto(),
            move || {
                Type::Supporting
                    .apply(move || {
                        let current = d.with(|d| d.values().interval);
                        let label = INTERVALS.iter().find(|(k, _)| *k == current).unwrap().1;
                        SharedString::from(format!("仅手动更新。已保留间隔设置「{label}」。"))
                    })
                    .text_color(move || p().muted)
            },
        ))
}

fn advanced_summary(d: &Model, expanded: bool) -> FieldNote {
    // When open, the local field already names the problem.
    if expanded {
        return FieldNote::Help("留空沿用全局设置".into());
    }
    let keys = [Timeout, Agent];
    if keys.iter().any(|k| k.error(d.values()).is_some()) {
        return FieldNote::Error("有错误，请展开修正".into());
    }
    match keys.iter().filter(|k| k.changed(d)).count() {
        0 => FieldNote::Help("请求超时与客户端标识".into()),
        n => FieldNote::Help(format!("{n} 项已修改").into()),
    }
}

pub fn page(
    p: impl Palette,
    retry: bool,
    active: impl Fn() -> bool + 'static,
    report: impl Fn(bool) + 'static,
) -> impl IntoElement {
    let draft = signal(Draft::new(Subscription {
        name: "工作网络".into(),
        address: "https://example.org/subscriptions/work".into(),
        auto: true,
        interval: "global",
        timeout: String::new(),
        agent: String::new(),
    }));
    let opened = signal(false);
    let scroller = element_ref();
    // The final section can extend under the fixed actions when opened.
    // Reveal it once, without moving keyboard focus away from the disclosure.
    effect(move || {
        if opened.get() {
            nsh_core::element::after_render(move || scroller.scroll_to_end(false));
        }
    });
    let refs = FIELDS.map(|_| element_ref());
    let dirty = move || draft.with(Draft::dirty);
    effect(move || report(dirty()));
    let count = computed(move || draft.with(changes));
    let errors = computed(move || draft.with(|d| FIELDS.map(|k| k.error(d.values()).is_some())));
    let invalid = move || errors.get().contains(&true);
    let state = move || draft.with(Draft::state);
    let busy = move || state() == SaveState::Saving;
    let fail_once = signal(retry);
    let save = move || {
        if busy() || invalid() || !dirty() {
            return;
        }
        let mut snapshot = None;
        draft.update(|d| snapshot = d.begin_save());
        let Some(snapshot) = snapshot else {
            return;
        };
        set_timeout(Duration::from_millis(900), move || {
            let ack = (!fail_once.get()).then_some(snapshot);
            fail_once.set(false);
            draft.update(|d| d.finish_save(ack));
        });
    };
    let confirm = signal(false);
    effect(move || {
        if active() && !confirm.get() {
            on_key("mod+s", move |_| save());
        }
    });
    let locate = when(invalid, move || {
        button(p, "定位错误")
            .test_id("sub.locate")
            .variant(ButtonVariant::Ghost)
            .size(ControlSize::Compact)
            .on_press(move || {
                if let Some(i) = errors.get().iter().position(|v| *v) {
                    if FIELDS[i].advanced() {
                        opened.set(true);
                    }
                    nsh_core::element::after_render(move || refs[i].focus());
                }
            })
    });
    let cancel_ref = element_ref();
    let commands = view()
        .flex_row()
        .gap(px(space::SM))
        .child(
            button(p, "取消")
                .test_id("sub.cancel")
                .focus_ref(cancel_ref)
                .disabled(move || busy() || !dirty())
                .on_press(move || confirm.set(true)),
        )
        .child(
            button_fn(p, move || {
                if state() == SaveState::Failed {
                    "重试保存".into()
                } else {
                    "保存设置".into()
                }
            })
            .test_id("sub.save")
            .variant(ButtonVariant::Primary)
            .disabled(move || !dirty() || invalid())
            .loading(busy, "保存中…")
            .on_press(save),
        );
    let status = status::action_bar(
        p,
        move || match state() {
            SaveState::Failed => "保存超时，修改已保留".to_owned(),
            SaveState::Saved => "已保存，下次更新时生效".to_owned(),
            SaveState::Saving => format!("正在保存 {} 项修改", count.get()),
            SaveState::Idle if invalid() => format!(
                "{} 项需要修正",
                errors.get().into_iter().filter(|v| *v).count()
            ),
            SaveState::Idle if dirty() => format!("{} 项未保存", count.get()),
            SaveState::Idle => "未修改".to_owned(),
        },
        move || match state() {
            SaveState::Failed => BadgeTone::Danger,
            SaveState::Saved => BadgeTone::Success,
            _ if invalid() => BadgeTone::Danger,
            _ => BadgeTone::Neutral,
        },
        locate,
        commands,
    );
    let dialog = when(
        move || confirm.get(),
        move || {
            chrome::danger_dialog(
                p,
                chrome::Confirmation {
                    id: "sub.discard",
                    title: format!("放弃 {} 项修改？", count.get()).into(),
                    consequence: "订阅设置会恢复到上次保存的内容。".into(),
                    cancel: "继续编辑".into(),
                    confirm: "放弃修改".into(),
                },
                move || {
                    confirm.set(false);
                    cancel_ref.focus();
                },
                move || {
                    draft.update(Draft::discard);
                    confirm.set(false);
                    nsh_core::element::after_render(move || refs[0].focus());
                },
            )
        },
    );
    let advanced = form::disclosure(
        p,
        "sub.advanced",
        "高级设置",
        move || draft.with(|d| advanced_summary(d, opened.get())),
        opened,
        move || {
            view()
                .gap(scale::field_gap)
                .child(field(p, draft, Timeout, refs[2]))
                .child(field(p, draft, Agent, refs[3]))
                .into_element()
        },
    );
    let body = view()
        .w_full()
        .max_w(px(scale::FORM))
        .py(scale::page_inset)
        .gap(scale::section_gap)
        .child(chrome::page_header(
            p,
            "订阅设置",
            "保存后，下次更新订阅时生效。",
        ))
        .child(
            view()
                .gap(scale::field_gap)
                .child(field(p, draft, Name, refs[0]))
                .child(field(p, draft, Address, refs[1])),
        )
        .child(schedule(p, draft))
        .child(advanced);
    chrome::page_frame(p)
        .child(
            scroll()
                .test_id("sub.body")
                .w_full()
                .element_ref(&scroller)
                .flex_1()
                .min_h_0()
                .child(
                    view()
                        .w_full()
                        .items_center()
                        .child(chrome::page_column().child(body)),
                ),
        )
        .child(chrome::page_column().pb(scale::page_inset).child(status))
        .child(dialog)
}
