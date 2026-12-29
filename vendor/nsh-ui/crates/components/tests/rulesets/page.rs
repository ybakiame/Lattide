//! A bounded, in-memory Lanpath managed rule set list. Never downloads files.
use nsh_core::{Checked, prelude::*};
use nsh_ui_components::{
    Palette,
    button::{ButtonVariant, button},
    chrome,
    form::{Choice, SelectItem},
    icon::icons,
    input::input,
    list,
    scale::{self, ControlSize, Type, space},
    status::{self, BadgeTone},
    table::{self, Column, Sort},
};
use std::collections::BTreeSet;
use std::time::Duration;

#[derive(Clone, Copy, PartialEq)]
pub enum Scene {
    List,
    Loading,
    Empty,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Field {
    Name,
    Size,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum State {
    Ready,
    Cached,
    Local,
}

impl State {
    fn label(self) -> &'static str {
        match self {
            Self::Ready => "可更新",
            Self::Cached => "已缓存",
            Self::Local => "本地",
        }
    }
}

struct Entry {
    name: &'static str,
    tag: &'static str,
    group: &'static str,
    kb: u32,
    state: State,
}

fn entries() -> Vec<Entry> {
    use State::*;
    [
        ("国内常用网站", "geosite-cn", "综合", 1680, Ready),
        ("开发工具与代码托管平台", "dev-code", "开发", 436, Ready),
        ("视频与流媒体服务", "media-video", "影音", 952, Cached),
        ("软件更新与应用商店", "store", "系统", 768, Ready),
        (
            "开发文档、软件包镜像与持续集成服务（含容器镜像加速站点）",
            "dev-mirrors",
            "开发",
            1290,
            Ready,
        ),
        ("局域网地址", "lan", "网络", 36, Local),
        ("广告与跟踪域名", "ads", "隐私", 4760, Cached),
        ("云存储与文件同步", "cloud-drive", "办公", 284, Ready),
        ("工作网络直连", "work", "网络", 18, Local),
        ("即时通信", "chat", "办公", 134, Cached),
        ("游戏与内容分发网络", "game-cdn", "游戏", 892, Ready),
        ("音乐服务", "media-audio", "影音", 125, Cached),
        ("系统时间与网络检测", "connectivity", "系统", 53, Cached),
        ("开发环境与容器镜像", "dev-images", "开发", 181, Cached),
        ("地图与定位服务", "maps", "综合", 315, Ready),
        ("在线会议", "meeting", "办公", 107, Ready),
    ]
    .into_iter()
    .map(|(name, tag, group, kb, state)| Entry {
        name,
        tag,
        group,
        kb,
        state,
    })
    .collect()
}

fn size(kb: u32) -> String {
    if kb >= 1024 {
        format!("{:.2} MB", kb as f64 / 1024.)
    } else {
        format!("{kb} KB")
    }
}

const FILTERS: [(&str, &str, Option<State>); 4] = [
    ("all", "全部状态", None),
    ("ready", "可更新", Some(State::Ready)),
    ("cached", "已缓存", Some(State::Cached)),
    ("local", "本地", Some(State::Local)),
];

#[derive(Clone, PartialEq)]
struct Model {
    query: String,
    filter: usize,
    sort: Sort<Field>,
    // Fixed fixture keys, independent of screen position or translated names.
    selection: table::RowSelection<usize>,
    updated: BTreeSet<usize>,
    pending: BTreeSet<usize>,
    batch: bool,
    result: Option<usize>,
    scene: Scene,
    refreshing: bool,
}

impl Model {
    fn state(&self, key: usize) -> State {
        if self.updated.contains(&key) {
            State::Cached
        } else {
            ROWS[key].state
        }
    }
    fn visible(&self) -> Vec<usize> {
        if self.scene != Scene::List {
            return Vec::new();
        }
        let q = self.query.trim().to_lowercase();
        let mut keys: Vec<_> = (0..ROWS.len())
            .filter(|&i| {
                let e = &ROWS[i];
                FILTERS[self.filter]
                    .2
                    .is_none_or(|state| self.state(i) == state)
                    && (q.is_empty() || e.name.contains(&q) || e.tag.contains(&q))
            })
            .collect();
        keys.sort_by(|&a, &b| {
            let order = match self.sort.key {
                Field::Name => ROWS[a].name.cmp(ROWS[b].name),
                Field::Size => ROWS[a].kb.cmp(&ROWS[b].kb),
            };
            self.sort.order(order).then(a.cmp(&b))
        });
        keys
    }
    fn reconcile(&mut self) {
        let eligible = self
            .visible()
            .into_iter()
            .filter(|&i| self.state(i) == State::Ready)
            .collect::<Vec<_>>();
        self.selection.reconcile(eligible);
    }
    fn busy(&self) -> bool {
        self.refreshing || !self.pending.is_empty() || self.scene == Scene::Loading
    }
    fn select(&mut self, i: usize, add: bool) {
        self.result = None;
        self.selection.set(i, add);
    }
}

static ROWS: std::sync::LazyLock<Vec<Entry>> = std::sync::LazyLock::new(entries);

#[derive(Clone, Copy)]
struct Browser {
    owner: Owner,
    data: Signal<Model>,
    scroll: ElementRef,
    search: ElementRef,
    details: Signal<Option<usize>>,
}

impl Browser {
    fn filter(self, change: impl FnOnce(&mut Model)) {
        self.data.update(|m| {
            change(m);
            m.reconcile();
            m.result = None;
        });
        self.scroll.scroll_to(Point::default(), false);
    }

    fn clear(self) {
        self.filter(|m| {
            m.query.clear();
            m.filter = 0;
        });
        self.search.focus();
    }

    fn sort(self, key: Field) {
        self.data.update(|m| m.sort.toggle(key));
        self.scroll.scroll_to(Point::default(), false);
    }

    fn load(self) {
        self.data.update(|m| {
            m.result = None;
            if m.scene == Scene::List {
                m.refreshing = true;
            } else {
                m.scene = Scene::Loading;
            }
        });
        self.owner.run(|| {
            set_timeout(Duration::from_millis(1200), move || {
                self.data.update(|m| {
                    m.scene = Scene::List;
                    m.refreshing = false;
                    m.reconcile();
                })
            })
        });
    }

    fn update(self, one: Option<usize>) {
        if self.data.with(Model::busy) {
            return;
        }
        self.data.update(|m| {
            let targets = one
                .map(|i| BTreeSet::from([i]))
                .unwrap_or_else(|| m.selection.selected().clone());
            m.pending = &targets & m.selection.eligible();
            m.batch = one.is_none() && !m.pending.is_empty();
            m.result = None;
        });
        if self.data.with(|m| m.pending.is_empty()) {
            return;
        }
        // A menu or dialog can disappear while its update is in flight.
        self.owner.run(|| {
            set_timeout(Duration::from_millis(1100), move || {
                self.data.update(|m| {
                    m.result = Some(m.pending.len());
                    m.batch = false;
                    for i in std::mem::take(&mut m.pending) {
                        m.updated.insert(i);
                    }
                    m.reconcile();
                });
            })
        });
    }
}

const CHECK: Column = Column::Fixed(space::XL);
const NAME: Column = Column::Fill;
const GROUP: Column = Column::Measure(space::XXL * 2.);
const SIZE: Column = Column::Measure(space::XXL * 2. + space::LG);
const STATUS: Column = Column::Measure(space::XXL * 2.);
const ACTION: Column = Column::Actions;

fn header(p: impl Palette, b: Browser) -> impl IntoElement {
    let data = b.data;
    let all = table::check(
        p,
        "选择当前结果中所有可更新的规则集",
        move || data.with(|m| m.selection.header_state()),
        move |add| {
            data.update(|m| {
                m.selection.set_all(add);
                m.result = None;
            })
        },
    )
    .test_id("select-visible")
    .disabled(move || data.with(|m| m.busy() || m.selection.eligible().is_empty()));
    let sort = |id: &'static str, label: &'static str, field| {
        let order = move || data.with(|m| (m.sort.key == field).then_some(m.sort.descending));
        table::sort_button(
            p,
            label,
            move || {
                let dir = match order() {
                    None => "未排序",
                    Some(true) => "降序",
                    Some(false) => "升序",
                };
                format!("{label}，{dir}").into()
            },
            order,
            move || b.sort(field),
        )
        .test_id(id)
        .disabled(move || data.with(|m| m.scene != Scene::List))
    };
    table::header(p)
        .test_id("rule-columns")
        .style_when(scale::narrow, |s| s.gap(px(space::XS)))
        .child(CHECK.heading(all))
        .child(
            NAME.heading(
                view()
                    .items_start()
                    .child(sort("sort-name", "名称", Field::Name)),
            ),
        )
        .child(when(|| !scale::narrow(), move || GROUP.head(p, "分类")))
        .child(
            SIZE.heading(
                view()
                    .items_end()
                    .child(sort("sort-size", "大小", Field::Size)),
            ),
        )
        .child(when(
            || !scale::narrow(),
            move || {
                STATUS.heading(
                    view()
                        .pl(px(space::MD))
                        .child(Type::Label.apply("状态").text_color(move || p().muted)),
                )
            },
        ))
        .child(ACTION.head(p, "操作"))
}

fn record(p: impl Palette, b: Browser, i: usize, target: ElementRef) -> impl IntoElement {
    let e = &ROWS[i];
    let data = b.data;
    let checked = move || data.with(|m| m.selection.selected().contains(&i));
    let can_update = move || data.with(|m| !m.busy() && m.selection.eligible().contains(&i));
    let status = move || {
        data.with(|m| {
            if m.pending.contains(&i) {
                "更新中"
            } else {
                m.state(i).label()
            }
        })
    };
    let ink = move || {
        if data.with(|m| m.state(i) == State::Ready) {
            p().primary
        } else {
            p().muted
        }
    };
    let inspect = move || b.details.set(Some(i));
    let checkbox = element_ref();
    let last = signal(target);
    for control in [checkbox, target] {
        control.on_focus_in(move || last.set(control));
    }
    let row = table::row(p)
        .test_id(&format!("rule-{i}"))
        .style_when(scale::narrow, |s| s.gap(px(space::XS)))
        .style_when(checked, move |s| s.bg(move || p().tinted(p().primary)))
        .child(
            CHECK.cell(
                table::check(
                    p,
                    format!("选择{}", e.name),
                    move || {
                        if checked() {
                            Checked::True
                        } else {
                            Checked::False
                        }
                    },
                    move |add| data.update(|m| m.select(i, add)),
                )
                .test_id(&format!("select-{i}"))
                .element_ref(&checkbox)
                .disabled(move || !can_update()),
            ),
        )
        .child(
            NAME.cell(
                view()
                    .min_w_0()
                    .child(table::clipped_text(
                        p,
                        e.name,
                        format!("{}\n{}", e.name, e.tag),
                    ))
                    .child(when(scale::narrow, move || {
                        Type::Caption
                            .apply(move || format!("{} · {}", e.group, status()))
                            .text_color(ink)
                    })),
            ),
        )
        .child(when(
            || !scale::narrow(),
            move || GROUP.cell(Type::Data.apply(e.group).text_color(move || p().muted)),
        ))
        .child(SIZE.cell(view().items_end().child(Type::Data.apply(size(e.kb)))))
        .child(when(
            || !scale::narrow(),
            move || {
                STATUS.cell(
                    view()
                        .pl(px(space::MD))
                        .child(Type::Data.apply(status).text_color(ink)),
                )
            },
        ))
        .child(
            ACTION.cell(
                button(p, "详情")
                    .test_id(format!("inspect-{i}"))
                    .spoken(format!("查看{}详情", e.name))
                    .size(ControlSize::Compact)
                    .variant(ButtonVariant::Ghost)
                    .focus_ref(target)
                    .on_press(inspect),
            ),
        );
    table::row_menu(p, row, move || last.get().focus())
        .child(table::command(p, "查看详情", inspect).test_id("menu-inspect"))
        .child(
            table::command(
                p,
                move || {
                    if checked() {
                        "取消选择"
                    } else {
                        "选择此项"
                    }
                },
                move || {
                    let add = !checked();
                    data.update(|m| m.select(i, add));
                },
            )
            .test_id("menu-select")
            .disabled(move || !can_update()),
        )
        .child(
            table::command(p, "更新此项", move || b.update(Some(i)))
                .test_id("menu-update")
                .disabled(move || !can_update()),
        )
}

fn detail(p: impl Palette, b: Browser, i: usize, target: ElementRef) -> impl IntoElement {
    let e = &ROWS[i];
    let close = move || {
        b.details.set(None);
        if b.data.with(|m| m.visible().contains(&i)) {
            target.focus();
        } else {
            b.search.focus();
        }
    };
    let field = |label: &'static str, value: String| {
        view()
            .gap(px(space::XS))
            .child(Type::Label.apply(label).text_color(move || p().muted))
            .child(
                Type::Body
                    .apply(value)
                    .text_color(move || p().text)
                    .selectable(true),
            )
    };
    let body = view()
        .gap(scale::gap)
        .child(field("名称", e.name.into()))
        .child(field("标识", e.tag.into()))
        .child(field(
            "文件",
            format!(
                "{} · {} · {}",
                e.group,
                size(e.kb),
                if e.state == State::Local {
                    "本地 JSON"
                } else {
                    "远程 SRS"
                }
            ),
        ));
    let actions = view()
        .flex_row()
        .gap(px(space::SM))
        .child(button(p, "关闭").test_id("close-detail").on_press(close))
        .child(when(
            move || b.data.with(|m| m.state(i) == State::Ready),
            move || {
                button(p, "更新此项")
                    .test_id("update-one")
                    .variant(ButtonVariant::Primary)
                    .disabled(move || b.data.with(Model::busy))
                    .on_press(move || {
                        close();
                        b.update(Some(i));
                    })
            },
        ));
    chrome::editor_dialog(p, "rule-details", "规则集详情", body, actions, close)
}

fn toolbar(p: impl Palette, b: Browser) -> impl IntoElement {
    let data = b.data;
    let filtered =
        move || data.with(|m| (!m.query.is_empty() || m.filter != 0) && !m.visible().is_empty());
    let loading = move || data.with(|m| m.scene != Scene::List);
    view()
        .gap(scale::gap)
        .child(
            view()
                .flex_row()
                .items_center()
                .justify_between()
                .child(chrome::page_title(p, "规则集"))
                .child(
                    view()
                        .flex_row()
                        .items_center()
                        .gap(px(space::SM))
                        .child(when(filtered, move || {
                            button(p, "重置筛选")
                                .test_id("reset-filters")
                                .variant(ButtonVariant::Ghost)
                                .size(ControlSize::Compact)
                                .on_press(move || b.clear())
                        }))
                        .child(
                            button(p, "刷新")
                                .test_id("refresh")
                                .leading_icon(icons::REFRESH)
                                .disabled(move || data.with(Model::busy) || loading())
                                .loading(move || data.with(|m| m.refreshing), "刷新中")
                                .on_press(move || b.load()),
                        ),
                ),
        )
        .child(
            view()
                .flex_row()
                .gap(scale::gap)
                .child(
                    view().flex_1().min_w_0().child(
                        input(p, "搜索名称或标识")
                            .placeholder("搜索名称或标识")
                            .focus_ref(b.search)
                            .test_id("query")
                            .auto_correct(false)
                            .disabled(loading)
                            .value(move || data.with(|m| m.query.clone()))
                            .on_change(move |q| b.filter(|m| m.query = q.into())),
                    ),
                )
                .child(
                    view()
                        .w(|| {
                            px((space::XXL * 4.)
                                * global::<nsh_ui_components::TextScale>().get().0.max(1.))
                        })
                        .child(
                            Choice::new("filter", "更新状态")
                                .stable_keys()
                                .full_width()
                                .disabled(loading)
                                .render(
                                    p,
                                    || {
                                        FILTERS
                                            .map(|(k, title, _)| SelectItem::new(k, title))
                                            .to_vec()
                                    },
                                    move || data.with(|m| FILTERS[m.filter].0.into()),
                                    move |key| {
                                        if let Some(index) = FILTERS.iter().position(|f| f.0 == key)
                                        {
                                            b.filter(|m| m.filter = index)
                                        }
                                    },
                                ),
                        ),
                ),
        )
}

fn actions(p: impl Palette, b: Browser) -> impl IntoElement {
    let data = b.data;
    let selected = move || data.with(|m| !m.selection.selected().is_empty());
    status::action_bar(
        p,
        move || {
            data.with(|m| {
                let n = m.visible().len();
                if !m.pending.is_empty() {
                    format!("正在更新 {} 项…", m.pending.len())
                } else if let Some(count) = m.result {
                    if m.selection.selected().is_empty() {
                        format!("已更新 {count} 项，当前显示 {n} 项")
                    } else {
                        format!(
                            "已更新 {count} 项，仍选中 {} 项",
                            m.selection.selected().len()
                        )
                    }
                } else if !m.selection.selected().is_empty() {
                    format!("已选 {} 项，共 {n} 项", m.selection.selected().len())
                } else {
                    format!("共 {n} 项，{} 项可更新", m.selection.eligible().len())
                }
            })
        },
        move || {
            if data.with(|m| m.result.is_some()) {
                BadgeTone::Success
            } else {
                BadgeTone::Neutral
            }
        },
        when(selected, move || {
            button(p, "取消选择")
                .test_id("deselect")
                .size(ControlSize::Compact)
                .variant(ButtonVariant::Ghost)
                .disabled(move || data.with(Model::busy))
                .on_press(move || data.update(|m| m.selection.set_all(false)))
        }),
        button(p, "更新所选")
            .variant(ButtonVariant::Primary)
            .test_id("batch")
            .disabled(move || !selected() || data.with(Model::busy))
            .loading(move || data.with(|m| m.batch), "更新中…")
            .on_press(move || b.update(None)),
    )
}

pub fn page(p: impl Palette, scene: Scene) -> impl IntoElement {
    let mut initial = Model {
        query: String::new(),
        filter: 0,
        sort: Sort {
            key: Field::Size,
            descending: true,
        },
        selection: table::RowSelection::new([]),
        updated: BTreeSet::new(),
        pending: BTreeSet::new(),
        batch: false,
        result: None,
        scene,
        refreshing: false,
    };
    initial.reconcile();
    let data = signal(initial);
    let b = Browser {
        owner: Owner::current(),
        data,
        scroll: element_ref(),
        search: element_ref(),
        details: signal(None),
    };
    if scene == Scene::Loading {
        b.load();
    }
    let refs = stored((0..ROWS.len()).map(|_| element_ref()).collect::<Vec<_>>());
    let visible = computed(move || data.with(Model::visible));
    let rows = each(
        move || visible.get(),
        |&i| i,
        move |key, _| {
            let i = key.get();
            record(p, b, i, refs.with(|r| r[i]))
        },
    );
    let empty = move || visible.with(Vec::is_empty);
    let loading = move || data.with(|m| m.scene == Scene::Loading);
    let unconfigured = move || data.with(|m| m.scene == Scene::Empty);
    let body = scroll()
        .test_id("rule-body")
        .element_ref(&b.scroll)
        .flex_1()
        .min_h_0()
        .child(rows)
        .child(when(empty, move || {
            view()
                .items_center()
                .py(px(space::XL))
                .style_when(unconfigured, |s| s.py(px(space::XXL * 2.)))
                .child(when(loading, move || list::loading(p, "正在读取规则集…")))
                .child(when(unconfigured, move || {
                    list::empty(
                        p,
                        "还没有规则集",
                        button(p, "载入示例")
                            .variant(ButtonVariant::Primary)
                            .test_id("load")
                            .on_press(move || b.load()),
                    )
                }))
                .child(when(
                    move || !loading() && !unconfigured(),
                    move || {
                        list::empty(
                            p,
                            move || {
                                data.with(|m| match m.result {
                                    Some(n) if FILTERS[m.filter].2 == Some(State::Ready) => {
                                        format!("已更新 {n} 项，当前范围内没有待更新的规则集")
                                    }
                                    _ => "没有匹配的规则集".to_string(),
                                })
                            },
                            button(p, "清除筛选")
                                .test_id("clear")
                                .on_press(move || b.clear()),
                        )
                    },
                ))
        }));
    chrome::page_frame(p)
        .child(
            chrome::page_column()
                .h_full()
                .py(scale::page_inset)
                .gap(scale::gap)
                .child(when(unconfigured, move || chrome::page_title(p, "规则集")))
                .child(when(move || !unconfigured(), move || toolbar(p, b)))
                .child(
                    table::table("已管理规则集")
                        .test_id("rulesets")
                        .flex_1()
                        .min_h_0()
                        .child(when(move || !unconfigured(), move || header(p, b)))
                        .child(body),
                )
                .child(when(
                    move || !empty() || data.with(|m| !m.pending.is_empty()),
                    move || actions(p, b),
                )),
        )
        .child(dynamic(move || {
            b.details
                .get()
                .map(|i| detail(p, b, i, refs.with(|r| r[i])))
        }))
}
