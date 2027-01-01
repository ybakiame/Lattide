//! Discover built-ins and local instances without duplicating native services.
use super::*;
use ::ui::icon::Lucide;
use lattide_config::Zone;
use templates::Template;

#[derive(Clone, Copy, PartialEq)]
pub(super) enum Filter {
    All,
    Builtin,
    Mine,
    Templates,
}

fn kind(config: &Config, w: Widget) -> &'static str {
    match w {
        Widget::Custom(id) => match config.custom(id) {
            Some(item) if item.extension.is_some() => "TSX",
            Some(item) if !item.script.is_empty() => "脚本",
            _ => "自定义",
        },
        _ => "内置",
    }
}

pub(in crate::pages) fn summary(config: &Config, w: Widget) -> String {
    use Widget::*;
    match w {
        Launcher => "打开应用启动器",
        Workspaces => "显示工作区，点击编号切换",
        Title => "显示当前窗口标题，点击查看窗口列表",
        Media => "播放、暂停和切歌。没有媒体时自动隐藏",
        Center => "打开控制中心",
        Clock => "显示时间，点击打开日历",
        Cpu => "显示处理器使用率",
        Memory => "显示内存使用率",
        Volume => {
            return format!(
                "点击调节音量，滚轮每次调整 {}%",
                lattide_desktop_shell::widget::volume_step(config)
            );
        }
        Build => match config.build_source {
            None => "已关闭构建来源",
            Some(_) if !config.external_enabled => "已暂停外部数据与脚本",
            Some(lattide_config::BuildSource::DEFAULT) => {
                "用 lattidectl build running 报告本地构建进度"
            }
            Some(source) => return format!("构建来源 · {}", source.name()),
        },
        Custom(id) => {
            let Some(item) = config.custom(id) else {
                return String::new();
            };
            let mut info = format!("{} · {}", kind(config, w), id.as_str());
            if item.extension.is_some() || !item.script.is_empty() {
                info.push_str(if !item.script_enabled {
                    " · 未授权"
                } else if !config.external_enabled {
                    " · 已暂停"
                } else {
                    " · 已授权"
                });
            }
            return info;
        }
    }
    .into()
}

fn glyph(w: Widget) -> icon::Icon {
    use Widget::*;
    match w {
        Launcher => Lucide::Search,
        Workspaces => Lucide::Layers,
        Title => Lucide::AppWindow,
        Media => Lucide::Music,
        Center => Lucide::SlidersHorizontal,
        Clock => Lucide::Clock,
        Cpu => Lucide::Cpu,
        Memory => Lucide::MemoryStick,
        Volume => Lucide::Volume2,
        Build => Lucide::Terminal,
        Custom(_) => Lucide::Blocks,
    }
}

fn entries(c: &Config, filter: Filter, query: &str) -> Vec<Widget> {
    let query = query.trim().to_lowercase();
    let mut widgets = vec![];
    if matches!(filter, Filter::All | Filter::Mine) {
        widgets.extend(c.custom_widgets.iter().map(|w| Widget::Custom(w.id)));
    }
    if matches!(filter, Filter::All | Filter::Builtin) {
        widgets.extend(Widget::ALL);
    }
    if !query.is_empty() {
        widgets.retain(|&w| {
            let name = bar_editor::name(c, w);
            format!("{name} {} {} {}", w.key(), kind(c, w), summary(c, w))
                .to_lowercase()
                .contains(&query)
        });
    }
    widgets
}

fn position(c: &Config, w: Widget) -> Option<&'static str> {
    c.bar_zones()
        .iter()
        .position(|v| v.contains(&w))
        .map(|i| ["左区", "中区", "右区"][i])
}

impl Editor {
    fn locate(self, w: Widget) {
        // Opening a placed component must never move it to the end of its lane.
        if self.draft.with_untracked(|c| position(c, w).is_none()) {
            self.draft
                .update(|c| c.place_widget(w, Some(Zone::Right), usize::MAX));
        }
        self.selected.set(w);
        self.message.set(String::new());
        self.active.set(BarTab::Layout);
    }
    fn row(self, w: Widget, controls: bar_editor::Controls) -> impl IntoElement {
        let draft = self.draft;
        let name = move || draft.with(|c| bar_editor::name(c, w));
        let at = move || draft.with(|c| position(c, w));
        let mut actions = view()
            .flex_row()
            .gap(scale::gap)
            .items_center()
            .justify_end()
            .child(
                Type::Caption
                    .apply(move || at().unwrap_or("未添加"))
                    .text_color(move || {
                        if at().is_some() {
                            palette().primary
                        } else {
                            palette().muted
                        }
                    }),
            );
        if let (Widget::Custom(id), Some(edit)) = (w, controls.edit) {
            actions = actions.child(
                command(palette, "编辑")
                    .size(scale::ControlSize::Compact)
                    .variant(ButtonVariant::Ghost)
                    .test_id(edit)
                    .spoken_fn(move || format!("编辑{}", name()).into())
                    .on_press(move || {
                        self.select(id);
                    }),
            );
        }
        actions = actions.child(
            ::ui::button::button_fn(palette, move || {
                if at().is_some() { "定位" } else { "添加" }.into()
            })
            .size(scale::ControlSize::Compact)
            .test_id(controls.library)
            .spoken_fn(move || {
                if at().is_some() {
                    format!("在编排中定位{}", name())
                } else {
                    format!("添加{}到右区", name())
                }
                .into()
            })
            .on_press(move || self.locate(w)),
        );
        view()
            .px(scale::field_gap)
            .py(scale::gap)
            .gap(scale::gap)
            .border_t_1()
            .border_color(move || palette().hairline)
            .style_when(|| !scale::narrow(), |s| s.flex_row().items_center())
            .child(
                view()
                    .flex_row()
                    .items_center()
                    .gap(scale::gap)
                    .style_when(|| !scale::narrow(), |s| s.flex_1().min_w_0())
                    .child(
                        view()
                            .text_color(move || palette().muted)
                            .child(icon::symbol(glyph(w), scale::NAV_ICON)),
                    )
                    .child(
                        view()
                            .flex_1()
                            .min_w_0()
                            .gap_1()
                            .child(
                                Type::Emphasis
                                    .apply(name)
                                    .text_color(move || palette().text),
                            )
                            .child(note(move || draft.with(|c| summary(c, w)))),
                    ),
            )
            .child(actions)
    }

    fn templates(self) -> impl IntoElement {
        let make = move |id, label, desc, template| {
            setting_row(
                palette,
                label,
                labelled_button(
                    "创建",
                    id,
                    format!("创建{label}"),
                    || false,
                    move || {
                        self.insert(|c| {
                            if let Some(t) = template {
                                templates::create(c, t)
                            } else {
                                crate::studio::insert_example(c, Some(&self.config_path.get()))
                            }
                        })
                    },
                ),
            )
            .help(desc)
            .divided(true)
        };
        view()
            .child(make(
                "custom-add",
                "空白组件",
                "从文字、数据绑定和面板开始",
                Some(Template::Basic),
            ))
            .child(make(
                "custom-monitor",
                "系统监控",
                "CPU、内存和当前工作区概况",
                Some(Template::Monitor),
            ))
            .child(make(
                "custom-counter",
                "计数器",
                "用 JavaScript 响应点击和滚轮",
                Some(Template::Counter),
            ))
            .child(make(
                "custom-tsx",
                "潮汐计数 · 扩展工程",
                "在工作台编辑顶栏、弹窗和侧栏",
                None,
            ))
    }

    pub(in crate::pages) fn catalog(self) -> impl IntoElement {
        let filter = self.filter;
        let query = self.query;
        let list = computed(move || {
            self.draft.with(|c| {
                entries(c, filter.get(), &query.get())
                    .into_iter()
                    .map(|w| (w, bar_editor::controls(c, w)))
                    .collect::<Vec<_>>()
            })
        });
        let tab = move |id, label, f| {
            option_button(
                palette,
                id,
                label,
                move || filter.get() == f,
                move || {
                    filter.set(f);
                    self.message.set(String::new());
                },
            )
        };
        view().gap_4().child(
            section("组件库")
                .description(move || {
                    if filter.get() == Filter::Templates {
                        "从模板创建独立副本，脚本默认关闭。"
                    } else {
                        "添加到右区后可调整位置。定位不会改变顺序。"
                    }
                })
                .trailing(
                    view()
                        .flex_row()
                        .gap_2()
                        .child(crate::packages::browser(
                            self.message,
                            None,
                            async move |p| sharing::import_package(self, p).await,
                        ))
                        .child(tool("custom-import", "导入组件", move || {
                            sharing::import(self)
                        })),
                )
                .child(
                    view()
                        .px(scale::field_gap)
                        .pb_3()
                        .gap_3()
                        .child(
                            view().items_start().child(
                                option_group(palette)
                                    .child(tab("library-all", "全部", Filter::All))
                                    .child(tab("library-builtins", "内置", Filter::Builtin))
                                    .child(tab("library-mine", "我的", Filter::Mine))
                                    .child(tab("library-templates", "新建", Filter::Templates)),
                            ),
                        )
                        .child(when(
                            move || filter.get() != Filter::Templates,
                            move || {
                                view()
                                    .flex_row()
                                    .items_center()
                                    .gap_2()
                                    .child(
                                        view().flex_1().min_w_0().child(
                                            ::ui::input::input(palette, "搜索组件")
                                                .test_id("library-search")
                                                .placeholder("搜索名称或功能")
                                                .auto_correct(false)
                                                .value(move || query.get())
                                                .on_change(move |s| query.set(s.to_owned())),
                                        ),
                                    )
                                    .child(when(
                                        move || !query.with(String::is_empty),
                                        move || {
                                            icon::action(
                                                palette,
                                                "library-clear",
                                                "清除",
                                                Lucide::X,
                                                move || query.set(String::new()),
                                            )
                                        },
                                    ))
                            },
                        ))
                        .child(self.feedback()),
                )
                .child(when(
                    move || filter.get() == Filter::Templates,
                    move || self.templates(),
                ))
                .child(when(
                    move || filter.get() != Filter::Templates && list.with(Vec::is_empty),
                    move || {
                        view().p(scale::field_gap).child(::ui::list::empty(
                            palette,
                            move || {
                                if query.with(|s| s.trim().is_empty()) {
                                    "还没有自己的组件。"
                                } else {
                                    "没有匹配的组件。"
                                }
                            },
                            ::ui::button::button_fn(palette, move || {
                                if query.with(|s| s.trim().is_empty()) {
                                    "从模板新建"
                                } else {
                                    "显示全部组件"
                                }
                                .into()
                            })
                            .test_id("library-recover")
                            .on_press(move || {
                                filter.set(if query.with(|s| s.trim().is_empty()) {
                                    Filter::Templates
                                } else {
                                    Filter::All
                                });
                                query.set(String::new());
                            }),
                        ))
                    },
                ))
                .child(each(
                    move || list.get(),
                    |w| *w,
                    move |entry, _| {
                        let (w, controls) = entry.get();
                        self.row(w, controls)
                    },
                )),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use nsh_testing::Headless;
    use std::time::Duration;
    const WAIT: Duration = Duration::from_secs(2);

    #[component]
    fn LibraryHarness() -> impl IntoElement {
        nsh_core::element::desktop::window()
            .id("library")
            .content(|| {
                let mut c = Config::parse(lattide_config::DEFAULT).unwrap();
                let pulse = crate::studio::insert_example(&mut c, None).unwrap();
                c.place_widget(Widget::Custom(pulse), None, 0);
                let draft = signal(c);
                view()
                    .size_full()
                    .child(text(move || draft.with(|c| format!("{:?}", c.bar_zones()))))
                    .child(
                        view()
                            .flex_1()
                            .min_h_0()
                            .child(crate::pages::test_bar(draft)),
                    )
            })
            .into_element()
    }
    fn start() -> Headless {
        let mut cfg = nsh_engine::EngineConfig::new(nsh_engine::Root::of::<LibraryHarness>());
        cfg.environment.idiom = nsh_core::platform::Idiom::Desktop;
        cfg.environment.os = nsh_core::platform::Os::Windows;
        cfg.viewport = Size::new(px(488.), px(1220.));
        let mut app = Headless::start(cfg).unwrap();
        app.wait_for_within("id:widget-library", WAIT).unwrap();
        app.press("id:widget-library").unwrap();
        app
    }
    #[test]
    fn library_filters_and_places_native_widgets_without_duplicates() {
        let mut app = start();
        app.press("id:library-builtins").unwrap();
        app.wait_for_gone("id:library-edit-0", WAIT).unwrap();
        app.type_text("id:library-search", "CPU").unwrap();
        app.wait_for_gone("id:library-launcher", WAIT).unwrap();
        app.press("id:library-clear").unwrap();
        app.wait_for_within("id:library-launcher", WAIT).unwrap();
        app.press("id:library-cpu").unwrap();
        app.wait_for_within(
            "[[Launcher, Workspaces], [Title], [Media, Center, Clock, Cpu]]",
            WAIT,
        )
        .unwrap();
        app.press("id:bar-cpu").unwrap();
        app.press("id:widget-left").unwrap();
        app.press("id:widget-earlier").unwrap();
        app.press("id:widget-done").unwrap();
        app.press("id:bar-library").unwrap();
        app.press("id:library-cpu").unwrap();
        app.wait_for_within(
            "[[Launcher, Cpu, Workspaces], [Title], [Media, Center, Clock]]",
            WAIT,
        )
        .unwrap();
        app.press("id:bar-cpu").unwrap();
        app.press("id:widget-hide").unwrap();
        app.wait_for_within(
            "[[Launcher, Workspaces], [Title], [Media, Center, Clock]]",
            WAIT,
        )
        .unwrap();
    }
    #[test]
    fn editor_history_keeps_the_query_and_forgets_deleted_instances() {
        let mut app = start();
        app.type_text("id:library-search", "pulse").unwrap();
        app.press("id:library-edit-0").unwrap();
        app.press("id:nav.back").unwrap();
        app.wait_for_within("id:library-edit-0", WAIT).unwrap();
        assert_eq!(
            app.screen().input_text("id:library-search").unwrap(),
            Some("pulse")
        );
        app.press_key("alt+right").unwrap();
        app.wait_for_within("id:custom-manage", WAIT).unwrap();
        app.press("id:custom-manage").unwrap();
        app.press("id:custom-remove").unwrap();
        app.press("id:custom-delete-dialog >> id:confirm").unwrap();
        app.wait_for_within("id:library-recover", WAIT).unwrap();
        assert!(!app.screen().enabled("id:nav.back").unwrap());
        assert!(!app.screen().enabled("id:nav.forward").unwrap());
    }

    #[test]
    fn library_opens_existing_tsx_without_grant_or_auto_placement() {
        let mut app = start();
        app.press("id:library-mine").unwrap();
        app.wait_for_gone("id:library-clock", WAIT).unwrap();
        app.press("id:library-edit-0").unwrap();
        app.wait_for_within("id:tsx-run", WAIT).unwrap();
        app.press("id:nav.back").unwrap();
        app.wait_for_within("id:library-edit-0", WAIT).unwrap();
        app.wait_for_gone("id:library-clock", WAIT).unwrap();
        app.press("id:nav.forward").unwrap();
        app.wait_for_within("id:tsx-run", WAIT).unwrap();
        app.press_key("alt+left").unwrap();
        app.press("id:bar-layout").unwrap();
        app.wait_for_within(
            "[[Launcher, Workspaces], [Title], [Media, Center, Clock]]",
            WAIT,
        )
        .unwrap();
        app.press("id:bar-custom-0").unwrap();
        app.press("id:widget-edit").unwrap();
        app.wait_for_within("id:custom-studio", WAIT).unwrap();
        app.press("id:nav.back").unwrap();
        app.wait_for_within("id:bar-custom-0", WAIT).unwrap();
    }
}
