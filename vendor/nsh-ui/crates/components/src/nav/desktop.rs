//! Window-local navigation for a small set of persistent desktop pages.
use super::nav_group_header;
use crate::{
    Palette,
    button::nav_button_named,
    chrome,
    icon::{glyph, icons},
    scale::{self, ControlSize, Type, space},
    title_bar,
};
use nsh_core::prelude::*;
use std::rc::Rc;

/// A custom shell supplies its own links and decides which page to mount.
/// Only the links scroll. Use the fixed slots for scope and status controls.
pub struct Sidebar<P> {
    palette: P,
    links: AnyElement,
    leading: Option<AnyElement>,
    trailing: Option<AnyElement>,
}

pub fn sidebar<P: Palette>(palette: P, links: impl IntoElement) -> Sidebar<P> {
    Sidebar {
        palette,
        links: links.into_element(),
        leading: None,
        trailing: None,
    }
}

impl<P> Sidebar<P> {
    pub fn leading(mut self, content: impl IntoElement) -> Self {
        self.leading = Some(content.into_element());
        self
    }

    pub fn trailing(mut self, content: impl IntoElement) -> Self {
        self.trailing = Some(content.into_element());
        self
    }
}

impl<P: Palette> IntoElement for Sidebar<P> {
    fn into_element(self) -> AnyElement {
        let p = self.palette;
        let fixed = |slot| view().flex_shrink_0().child(slot);
        view()
            .size_full()
            .bg(move || p().sidebar)
            .children(self.leading.map(fixed))
            .child(
                scroll()
                    .test_id("nav.sidebar")
                    .flex_1()
                    .min_h_0()
                    .child(self.links),
            )
            .children(self.trailing.map(fixed))
            .into_element()
    }
}

/// A stable route. Keys and automation ids must each be unique within a window.
/// Adjacent destinations with the same non-empty group share one heading.
#[derive(Clone, Copy)]
pub struct Destination<K> {
    pub key: K,
    pub id: &'static str,
    pub group: &'static str,
    pub label: &'static str,
    pub icon: &'static str,
}

#[derive(Clone, Copy)]
pub struct DesktopLabels {
    pub window: title_bar::Labels,
    pub back: &'static str,
    pub forward: &'static str,
    pub show: &'static str,
    pub hide: &'static str,
    pub menu: &'static str,
    pub resize: &'static str,
}

impl DesktopLabels {
    pub const ZH_CN: Self = Self {
        window: title_bar::Labels::ZH_CN,
        back: "后退",
        forward: "前进",
        show: "显示侧边栏",
        hide: "隐藏侧边栏",
        menu: "页面导航",
        resize: "调整侧边栏宽度",
    };
    pub const EN: Self = Self {
        window: title_bar::Labels::EN,
        back: "Back",
        forward: "Forward",
        show: "Show sidebar",
        hide: "Hide sidebar",
        menu: "Navigation",
        resize: "Resize sidebar",
    };
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct Location<K, D> {
    page: K,
    detail: Option<(D, &'static str)>,
}

/// Store route keys and localized navigation labels, never copies of page data.
#[derive(Clone, PartialEq, Eq)]
pub struct History<K, D = ()> {
    current: Location<K, D>,
    previous: Vec<Location<K, D>>,
    next: Vec<Location<K, D>>,
}

impl<K: Copy + Eq> History<K> {
    pub fn new(initial: K) -> Self {
        Self::with_details(initial)
    }
}

impl<K: Copy + Eq, D: Copy + Eq> History<K, D> {
    /// A destination may show a detail without adding another sidebar item.
    pub fn with_details(initial: K) -> Self {
        Self {
            current: Location {
                page: initial,
                detail: None,
            },
            previous: Vec::new(),
            next: Vec::new(),
        }
    }
    pub fn current(&self) -> K {
        self.current.page
    }
    pub fn detail(&self) -> Option<D> {
        self.current.detail.map(|(key, _)| key)
    }
    pub fn visit(&mut self, key: K) {
        self.navigate(Location {
            page: key,
            detail: None,
        });
    }
    /// A detail stays under its parent. Use a stable key, not the display name.
    pub fn visit_detail(&mut self, key: D, label: &'static str) {
        self.navigate(Location {
            page: self.current.page,
            detail: Some((key, label)),
        });
    }
    fn navigate(&mut self, target: Location<K, D>) {
        if self.current != target {
            self.previous.push(self.current);
            self.next.clear();
            self.current = target;
        }
    }
    /// Drop stale detail keys on deletion or reload. An invalid current detail
    /// returns to its parent without leaving duplicate stops in either direction.
    pub fn retain_details(&mut self, valid: impl Fn(K, D) -> bool) {
        let keep = |loc: &Location<K, D>| loc.detail.is_none_or(|(id, _)| valid(loc.page, id));
        if !keep(&self.current) {
            self.current.detail = None;
        }
        for stack in [&mut self.previous, &mut self.next] {
            stack.retain(keep);
            stack.dedup();
            if stack.last() == Some(&self.current) {
                stack.pop();
            }
        }
    }
    pub fn back(&mut self) {
        if let Some(loc) = self.previous.pop() {
            self.next.push(self.current);
            self.current = loc;
        }
    }
    pub fn forward(&mut self) {
        if let Some(loc) = self.next.pop() {
            self.previous.push(self.current);
            self.current = loc;
        }
    }
}

fn compact() -> bool {
    window().width.0
        < scale::SIDEBAR_MAX + scale::CONTENT_MIN * global::<crate::TextScale>().get().0.max(1.)
}

fn tool(
    p: impl Palette,
    id: &'static str,
    label: impl Fn() -> SharedString + Copy + 'static,
    path: &'static str,
    disabled: impl Fn() -> bool + Copy + 'static,
    press: impl Fn() + 'static,
) -> impl IntoElement {
    crate::feedback(p)
        .test_id(id)
        .accessibility_label(move || Some(label()))
        .disabled(disabled)
        .disabled_style(|s| s.opacity(scale::DISABLED))
        .size(|| ControlSize::Compact.height())
        .rounded(|| ControlSize::Compact.radius())
        .items_center()
        .justify_center()
        .text_color(move || p().text)
        .child(glyph(path, ControlSize::Regular.icon()))
        .tooltip(
            nsh_base::tooltip()
                .offset(px(space::XS))
                .margin(px(space::SM))
                .child(
                    view()
                        .bg(move || p().raised)
                        .rounded(|| ControlSize::Regular.radius())
                        .border(px(scale::LINE))
                        .border_color(move || p().hairline)
                        .px(px(space::SM))
                        .py(px(space::XS))
                        .child(Type::Supporting.apply(label).text_color(move || p().text)),
                ),
        )
        .on_press(press)
}

const SIDEBAR_ICON: &str = "<rect x='3' y='4' width='18' height='16' rx='2'/><path d='M9 4v16'/>";

fn spoken(label: &'static str, status: Option<&'static str>) -> SharedString {
    match status {
        Some(note) => format!("{label} · {note}").into(),
        None => label.into(),
    }
}

fn note(
    p: impl Palette,
    status: impl Fn() -> Option<&'static str> + Copy + 'static,
) -> impl IntoElement {
    when(
        move || status().is_some(),
        move || {
            Type::Caption
                .apply(move || SharedString::from(status().unwrap_or_default()))
                .text_color(move || p().primary)
        },
    )
}

struct Command {
    id: &'static str,
    label: &'static str,
    icon: &'static str,
    run: Rc<dyn Fn()>,
}

pub struct Desktop {
    commands: Vec<Command>,
    render: Box<dyn FnOnce(Vec<Command>) -> AnyElement>,
}

impl Desktop {
    /// Window action, independent of the active route and its history.
    /// Use a unique static ID. The menu counterpart prefixes it with `menu.`.
    pub fn command(
        mut self,
        id: &'static str,
        label: &'static str,
        icon: &'static str,
        run: impl Fn() + 'static,
    ) -> Self {
        self.commands.push(Command {
            id,
            label,
            icon,
            run: Rc::new(run),
        });
        self
    }
}

impl IntoElement for Desktop {
    fn into_element(self) -> AnyElement {
        (self.render)(self.commands)
    }
}

/// Compact counterpart to a custom sidebar. Add native menu items with
/// stable IDs and use the same host-controlled selection as the sidebar.
pub fn sidebar_menu(
    p: impl Palette,
    label: impl IntoReactive<SharedString>,
) -> nsh_base::MenuElement {
    let trigger = view()
        .test_id("nav.menu")
        .label(label)
        .size(|| ControlSize::Compact.height())
        .items_center()
        .justify_center()
        .rounded(|| ControlSize::Compact.radius())
        .text_color(move || p().text)
        .hover(move |s| s.bg(move || p().hover(p().background)))
        .active(move |s| s.bg(move || p().press(p().background)))
        .focus_visible(move |s| chrome::focus_ring(s, p))
        .child(glyph(SIDEBAR_ICON, ControlSize::Regular.icon()));
    nsh_base::menu()
        .trigger(trigger)
        .offset(px(space::XS))
        .margin(px(space::SM))
        .popup_style(move |s| {
            chrome::popup_surface(s.min_w(px(scale::MENU_MIN)).p(px(space::XS)), p, || {
                ControlSize::Regular.radius()
            })
        })
}

fn menu<K: Copy + Eq + 'static, D: Copy + Eq + 'static>(
    p: impl Palette,
    items: &'static [Destination<K>],
    commands: &[Command],
    history: Signal<History<K, D>>,
    labels: DesktopLabels,
    status: impl Fn(K) -> Option<&'static str> + Copy + 'static,
) -> impl IntoElement {
    let mut menu = sidebar_menu(p, labels.menu);
    let entry = move |id: &'static str, label: &'static str, icon: &'static str| {
        nsh_base::menu_item()
            .test_id(&format!("menu.{id}"))
            .accessibility_label(Some(label.into()))
            .min_h(|| ControlSize::Regular.height())
            .px(px(space::MD))
            .gap(px(space::SM))
            .flex_row()
            .items_center()
            .rounded(|| ControlSize::Compact.radius())
            .text_color(move || p().text)
            .focus(move |s| s.bg(move || p().tinted(p().primary)))
            .hover(move |s| s.bg(move || p().tinted(p().primary)))
            .active(move |s| s.bg(move || p().press(p().raised)))
            .child(glyph(icon, ControlSize::Regular.icon()))
            .child(Type::Body.apply(label).min_w_0().flex_1().truncate())
    };
    for &item in items {
        let chosen = move || history.with(|h| h.current() == item.key);
        let message = move || status(item.key);
        menu = menu.child(
            entry(item.id, item.label, item.icon)
                .accessibility_label(move || Some(spoken(item.label, message())))
                .text_color(move || if chosen() { p().primary } else { p().text })
                .on_select(move || history.update(|h| h.visit(item.key)))
                .child(note(p, message))
                .child(when(chosen, || {
                    glyph(icons::CHECK, ControlSize::Regular.icon())
                })),
        );
    }
    if !commands.is_empty() {
        menu = menu.child(
            nsh_base::menu_separator()
                .h(px(scale::LINE))
                .my(px(space::XS))
                .bg(move || p().hairline),
        );
    }
    for command in commands {
        let run = command.run.clone();
        menu = menu.child(entry(command.id, command.label, command.icon).on_select(move || run()));
    }
    menu
}

/// One frame per desktop window. Supply a small, stable set of destinations.
/// Page factories run once on first visit. Hidden pages retain their controls,
/// scroll views and signals until the frame leaves the window. Keep any
/// page-local shortcuts or polling scoped to the active key. Use only keys
/// from `items` for the initial page and for programmatic visits. Give
/// `status` a short localized note for pending work, or pass `|_| None`.
pub fn desktop<K: Copy + Eq + 'static, D: Copy + Eq + 'static>(
    p: impl Palette,
    title: impl Into<SharedString>,
    labels: DesktopLabels,
    items: &'static [Destination<K>],
    history: Signal<History<K, D>>,
    status: impl Fn(K) -> Option<&'static str> + Copy + 'static,
    render: impl Fn(K) -> AnyElement + Copy + 'static,
) -> Desktop {
    let title = title.into();
    Desktop {
        commands: Vec::new(),
        render: Box::new(move |commands| {
            frame(p, title, labels, (items, history), status, render, commands)
        }),
    }
}

fn frame<K: Copy + Eq + 'static, D: Copy + Eq + 'static>(
    p: impl Palette,
    title: SharedString,
    labels: DesktopLabels,
    (items, history): (&'static [Destination<K>], Signal<History<K, D>>),
    status: impl Fn(K) -> Option<&'static str> + Copy + 'static,
    render: impl Fn(K) -> AnyElement + Copy + 'static,
    commands: Vec<Command>,
) -> AnyElement {
    let hidden = signal(false);
    let shown = move || !compact() && !hidden.get();
    let width = signal(0.);
    let back = move || history.update(History::back);
    let forward = move || history.update(History::forward);
    on_key("alt+left", move |_| back());
    on_key("alt+right", move |_| forward());
    // Both the spoken name and the tooltip preview the destination.
    let target = move |command: &'static str, location: Option<Location<K, D>>| -> SharedString {
        let label = location.and_then(|loc| {
            loc.detail.map(|(_, label)| label).or_else(|| {
                items
                    .iter()
                    .find(|item| item.key == loc.page)
                    .map(|item| item.label)
            })
        });
        match label {
            Some(label) => format!("{command} · {label}").into(),
            None => command.into(),
        }
    };
    let menu_commands = Rc::new(commands);
    let commands = menu_commands.clone();
    let tools = view()
        .flex_row()
        .items_center()
        .gap(px(space::XS))
        .pl(px(space::SM))
        .child(when(compact, move || {
            menu(p, items, &menu_commands, history, labels, status).into_element()
        }))
        .child(when(
            || !compact(),
            move || {
                tool(
                    p,
                    "nav.toggle",
                    move || if shown() { labels.hide } else { labels.show }.into(),
                    SIDEBAR_ICON,
                    || false,
                    move || hidden.update(|h| *h = !*h),
                )
            },
        ))
        .child(tool(
            p,
            "nav.back",
            move || history.with(|h| target(labels.back, h.previous.last().copied())),
            icons::ARROW_LEFT,
            move || history.with(|h| h.previous.is_empty()),
            back,
        ))
        .child(tool(
            p,
            "nav.forward",
            move || history.with(|h| target(labels.forward, h.next.last().copied())),
            icons::ARROW_RIGHT,
            move || history.with(|h| h.next.is_empty()),
            forward,
        ));

    let mut links = view().gap(px(space::XS)).p(px(space::SM));
    let mut pages = view()
        .size_full()
        .test_id("nav.content")
        .min_w_0()
        .min_h_0()
        .on_layout(move |r: &Bounds<Points>| width.set(r.size.width.0));
    let mut group = None;
    for &item in items {
        let active = move || history.with(|h| h.current() == item.key);
        if group != Some(item.group) {
            if !item.group.is_empty() {
                links = links.child(
                    view()
                        .pt(px(if group.is_some() {
                            space::MD
                        } else {
                            space::XS
                        }))
                        .child(nav_group_header(p, item.group)),
                );
            }
            group = Some(item.group);
        }
        let message = move || status(item.key);
        links = links.child(
            nav_button_named(p, item.id, item.label, item.icon, active, move || {
                history.update(|h| h.visit(item.key))
            })
            .accessibility_label(move || Some(spoken(item.label, message())))
            .child(note(p, message)),
        );
        let mounted = signal(false);
        effect(move || {
            if active() {
                mounted.set(true)
            }
        });
        pages = pages.child(when(
            move || mounted.get(),
            move || {
                provide_context(scale::PaneWidth(width));
                view()
                    .size_full()
                    .min_h_0()
                    .min_w_0()
                    .style_when(move || !active(), |s| s.hidden())
                    .accessibility_elements_hidden(move || !active())
                    .child(render(item.key))
            },
        ));
    }

    let mut sidebar = sidebar(p, links);
    if !commands.is_empty() {
        let mut footer = view()
            .flex_shrink_0()
            .gap(px(space::XS))
            .p(px(space::SM))
            .border_t(px(scale::LINE))
            .border_color(move || p().hairline);
        for command in commands.iter() {
            let run = command.run.clone();
            footer = footer.child(nav_button_named(
                p,
                command.id,
                command.label,
                command.icon,
                || false,
                move || run(),
            ));
        }
        sidebar = sidebar.trailing(footer);
    }
    let thumb = concat!(
        "opacity-0 group-hover:opacity-100 ",
        "group-active:opacity-100 group-focus-visible:opacity-100"
    );
    let group = nsh_base::h_resizable()
        .test_id("nav.split")
        .flex_1()
        .min_h_0()
        .min_w_0()
        .handle_accessibility_label(Some(labels.resize.into()))
        .handle_style(move |s| s.bg(move || p().hairline))
        .handle_thumb_class(thumb)
        .handle_thumb_style(move |s| {
            s.w(px(space::XS))
                .h(px(space::XXL))
                .rounded_full()
                .bg(move || p().primary)
        })
        .child(
            nsh_base::resizable_panel()
                .size(px(scale::SIDEBAR_DEFAULT))
                .size_range(px(scale::SIDEBAR_MIN)..px(scale::SIDEBAR_MAX))
                .visible(shown)
                .fixed(true)
                .child(sidebar),
        )
        .child(nsh_base::resizable_panel().min_size(px(0.)).child(pages));
    view()
        .size_full()
        .bg(move || p().background)
        .text_color(move || p().text)
        .child(title_bar::with_navigation(
            p,
            labels.window,
            tools,
            Type::Emphasis
                .apply(title)
                .min_w_0()
                .flex_shrink(1.)
                .truncate(),
            view(),
        ))
        .child(group)
        .into_element()
}
