//! A read-only model lives in the panel process. Only visible rows are built,
//! and neither device keys nor search drafts become synthetic input events.
use super::*;
use ::ui::{list as rows, scale::Type};
use lattide_config::{
    WidgetPermission,
    services::{Device, Domain, Kind, Snapshot, Status},
};
use std::collections::HashMap;

#[derive(Clone)]
pub(crate) enum Source {
    Live(Vec<WidgetPermission>),
    Sample(Vec<Snapshot>),
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum Key {
    Group(Kind),
    Record(u32),
}

fn title(kind: Kind) -> &'static str {
    match kind {
        Kind::Output => "输出设备",
        Kind::Session => "应用",
        Kind::Bluetooth => "蓝牙设备",
        Kind::Profile => "网络",
        Kind::Wifi => "无线网络",
        Kind::Radio => "适配器",
        Kind::Battery => "电池",
        Kind::Mains => "电源",
    }
}

#[derive(Default, PartialEq)]
struct Page {
    keys: Vec<Key>,
    positions: HashMap<Key, usize>,
    values: HashMap<u32, Device>,
}
impl Page {
    fn build(items: &[Device], filter: &str) -> Self {
        let mut model = Self::default();
        let mut groups: Vec<(Kind, Vec<Key>)> = Vec::new();
        let term = filter.trim().to_lowercase();
        for d in items {
            if model.values.contains_key(&d.id) || !d.name.to_lowercase().contains(&term) {
                continue;
            }
            let key = Key::Record(d.id);
            if let Some(group) = groups.iter_mut().find(|g| g.0 == d.kind) {
                group.1.push(key)
            } else {
                groups.push((d.kind, vec![key]))
            }
            model.values.insert(d.id, d.clone());
        }
        for (kind, keys) in groups {
            model.keys.push(Key::Group(kind));
            model.keys.extend(keys);
        }
        model.positions = model
            .keys
            .iter()
            .copied()
            .enumerate()
            .map(|(i, k)| (k, i))
            .collect();
        model
    }
}

fn detail(d: &Device) -> String {
    if d.muted == Some(true) {
        return "已静音".into();
    }
    if let Some(v) = d.level {
        return format!("{v}%");
    }
    match d.active {
        Some(true) => "已连接",
        Some(false) => "未连接",
        None => "—",
    }
    .into()
}

pub(super) fn list(domain: Domain, label: String, filterable: bool) -> AnyElement {
    let data = match use_context::<Source>() {
        Some(Source::Live(permissions)) if permissions.contains(&domain.permission()) => {
            crate::services::Model::live(&[domain]).data
        }
        Some(Source::Sample(values)) if values.iter().any(|s| s.domain == domain) => signal(values),
        _ => {
            return text("未授权读取此服务")
                .text_color(move || palette().muted)
                .into_element();
        }
    };
    records(data, domain, label, filterable)
}

fn records(
    data: Signal<Vec<Snapshot>>,
    domain: Domain,
    label: String,
    filterable: bool,
) -> AnyElement {
    let query = signal(String::new());
    let draft = signal(String::new());
    let page = signal(Rc::new(Page::default()));
    let selected = signal(None::<u32>);
    let list = rows::VirtualRows::new(
        move |i| page.with(|p| p.keys.get(i).copied()),
        move |key| page.with(|p| p.positions.get(key).copied()),
    );
    let saved = signal(None);
    let revision = signal(0u64);
    let handle = list.clone();
    effect(move || {
        let term = draft.get();
        let next = data.with(|values| {
            values
                .iter()
                .find(|s| s.domain == domain)
                .map(|s| Page::build(&s.items, &term))
                .unwrap_or_default()
        });
        untracked(|| {
            if page.with_untracked(|p| **p == next) {
                return;
            }
            let previous = handle.anchor();
            let stamp = revision.get_untracked().wrapping_add(1);
            revision.set(stamp);
            let reordered = page.with_untracked(|p| p.keys != next.keys);
            if selected
                .get_untracked()
                .is_some_and(|key| !next.values.contains_key(&key))
            {
                selected.set(None)
            }
            let mut restore = previous;
            if !term.is_empty() && saved.get_untracked().is_none() {
                saved.set(previous)
            }
            if term.is_empty()
                && let Some(key) = saved.get_untracked()
            {
                restore = Some(key);
                saved.set(None)
            }
            page.set(Rc::new(next));
            if reordered && let Some(key) = restore {
                let handle = handle.clone();
                after_answer(move || {
                    if revision.get_untracked() == stamp
                        && !handle.scroll_to(&key)
                        && let Some(first) = page.with_untracked(|p| p.keys.first().copied())
                    {
                        handle.scroll_to(&first);
                    }
                });
            }
        })
    });
    let mut body = view().flex_1().min_h_0().gap_1();
    if filterable {
        body = body.child(::ui::search::field(
            palette,
            ("widget-virtual-search", label),
            move || query.get(),
            || false,
            move |s| draft.set(s.chars().take(128).collect()),
            move |s| {
                let s: String = s.chars().take(128).collect();
                query.set(s.clone());
                draft.set(s)
            },
            move || draft.set(query.get_untracked()),
        ));
    } else {
        body = body.child(Type::Section.apply(label));
    }
    let content = list
        .render(
            move || page.with(|p| p.keys.len()),
            |_| {},
            move |key| {
                let Key::Record(id) = key else {
                    let Key::Group(kind) = key else {
                        unreachable!()
                    };
                    return rows::list_group_header(palette, title(kind), None);
                };
                let name = move || {
                    page.with(|p| {
                        p.values
                            .get(&id)
                            .map(|d| d.name.clone())
                            .unwrap_or_default()
                    })
                };
                let description =
                    move || page.with(|p| p.values.get(&id).map(detail).unwrap_or_default());
                rows::list_row(palette)
                    .compact()
                    .test_id("widget-record")
                    .selected(move || selected.get() == Some(id))
                    .spoken(move || format!("{} · {}", name(), description()).into())
                    .on_press(move || {
                        if page.with_untracked(|p| p.values.contains_key(&id)) {
                            selected.set(Some(id))
                        }
                    })
                    .child(
                        text(name)
                            .flex_1()
                            .truncate()
                            .text_color(move || palette().text),
                    )
                    .trailing(text(description).text_color(move || palette().muted))
                    .into_element()
            },
        )
        .test_id("widget-records")
        .flex_1()
        .empty(
            text(move || {
                data.with(
                    |s| match s.iter().find(|s| s.domain == domain).map(|s| s.status) {
                        Some(Status::Loading) => "正在加载",
                        Some(Status::Unavailable | Status::Stale) | None => "服务暂不可用",
                        _ => "没有匹配项",
                    },
                )
            })
            .text_color(move || palette().muted),
        );
    body.child(content)
        .child(when(
            move || selected.get().is_some(),
            move || {
                text(move || {
                    page.with(|p| {
                        selected
                            .get()
                            .and_then(|id| p.values.get(&id))
                            .map(|d| format!("已选择 · {}", d.name))
                            .unwrap_or_default()
                    })
                })
                .truncate()
                .test_id("widget-selection")
            },
        ))
        .into_element()
}

#[cfg(test)]
mod tests {
    use super::*;
    fn thousand() -> Snapshot {
        let mut model = Snapshot::empty(Domain::Audio, Status::Ready);
        model.items = (1..=1000)
            .map(|n| {
                let mut item = Device::new(Kind::Session, format!("Record {n:04}"));
                item.id = n;
                item.level = Some(35);
                item
            })
            .collect();
        model
    }

    #[component]
    fn Windowed() -> impl IntoElement {
        nsh_core::element::desktop::window()
            .id("main")
            .content(|| {
                let data = signal(vec![thousand()]);
                on_key_with(
                    "f4",
                    KeyOptions {
                        when: nsh_core::keymap::When::Always,
                        ..Default::default()
                    },
                    move |_| data.update(|s| s[0].items.retain(|d| d.id != 800)),
                );
                records(data, Domain::Audio, "Filter".into(), true)
            })
            .into_element()
    }
    #[test]
    fn bounded_transport_and_recycling_on_filter_and_disappearance() -> Result<(), String> {
        let model = thousand();
        let mut first = model.clone();
        first.items.truncate(64);
        first.status = Status::Partial;
        let mut baseline = model.clone();
        baseline.items.truncate(20);
        let bytes = serde_json::to_vec(&baseline.for_script()).unwrap().len();
        let small = serde_json::to_vec(&first.for_script()).unwrap();
        assert!(bytes < small.len());
        eprintln!("20 records: {bytes} script bytes");
        let large = serde_json::to_vec(&model.for_script()).unwrap();
        assert_eq!(small, large);
        let mut cfg = nsh_engine::EngineConfig::new(nsh_engine::Root::of::<Windowed>());
        cfg.environment.idiom = nsh_core::platform::Idiom::Desktop;
        cfg.environment.os = nsh_core::platform::Os::Linux;
        cfg.viewport = Size::new(px(340.), px(320.));
        let mut app = nsh_testing::Headless::start(cfg).unwrap();
        app.wait_for("id:widget-record")?;
        let mounts = app.screen().count("id:widget-record")?;
        eprintln!(
            "1000 records, {mounts} mounted, {} script bytes",
            large.len()
        );
        assert!((1..100).contains(&mounts));
        app.scroll("id:widget-records", px(480.))?;
        app.wait(std::time::Duration::from_millis(120))?;
        let visible = app
            .screen()
            .texts()
            .into_iter()
            .filter(|s| s.starts_with("Record "))
            .map(str::to_owned)
            .collect::<Vec<_>>();
        app.type_text("id:widget-virtual-search", "0800")?;
        app.press_key("enter")?;
        app.wait_for("Record 0800")?;
        app.press("id:widget-record")?;
        app.wait_for("id:widget-selection")?;
        app.press_key("f4")?;
        app.wait_for("没有匹配项")?;
        assert!(!app.screen().matches("id:widget-selection")?);
        app.type_text("id:widget-virtual-search", "x")?;
        app.press_keys(&["ctrl+a", "backspace", "enter"])?;
        app.wait_for("id:widget-record")?;
        app.wait(std::time::Duration::from_millis(120))?;
        assert!(visible.iter().any(|name| app.screen().shows(name)));
        Ok(())
    }
}
