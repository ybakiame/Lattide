use super::*;
use ::ui::{chrome, form::Choice, popup, scale};
use nsh_base::SelectItem;

fn trigger(title: String) -> nsh_core::element::View {
    view()
        .test_id("widget-trigger")
        .label(title.clone())
        .px(scale::gap)
        .h(px(32.))
        .rounded_md()
        .items_center()
        .justify_center()
        .text_color(move || palette().text)
        .bg(move || palette().inset)
        .hover(|s| s.bg(move || palette().hover(palette().inset)))
        .child(text(title).truncate())
}

fn actions(
    nodes: Vec<WidgetNode>,
    ordinal: &mut Ordinal,
    press: Option<Press>,
    bindings: Option<Bindings>,
) -> Vec<AnyElement> {
    nodes
        .into_iter()
        .map(|node| {
            if node.kind == NodeKind::Menu {
                return popup::submenu(palette, "widget-submenu", node.text)
                    .children(actions(node.children, ordinal, press.clone(), bindings))
                    .into_element();
            }
            ordinal.button += 1;
            let n = ordinal.button;
            let press = press.clone();
            popup::command(palette, node.text, move || {
                if let Some(f) = &press {
                    keyed::dispatch(f, bindings, n)
                }
            })
            .disabled(node.disabled)
            .test_id("widget-menu-command")
            .into_element()
        })
        .collect()
}

pub(super) fn choice(
    node: WidgetNode,
    ordinal: &mut Ordinal,
    press: Option<Press>,
    bindings: Option<Bindings>,
) -> AnyElement {
    if node.kind == NodeKind::Menu {
        return popup::Anchor::default()
            .menu(palette)
            .trigger(trigger(node.text))
            .children(actions(node.children, ordinal, press, bindings))
            .into_element();
    }
    let start = ordinal.button + 1;
    ordinal.button += node.children.len() as u16;
    let slot = ordinal.choice;
    ordinal.choice += 1;
    let selected = computed(move || {
        bindings
            .and_then(|frame| frame.with(|(_, v)| v.choices.get(slot).copied().flatten()))
            .or(node.selected)
    });
    let fire = move |index: u16| {
        if let Some(send) = &press {
            keyed::dispatch(send, bindings, start + index)
        }
    };
    if node.kind == NodeKind::Segmented {
        let mut tabs =
            chrome::segmented_bar(move || node.text.clone().into(), palette, scale::radius);
        for (i, entry) in node.children.into_iter().enumerate() {
            let fire = fire.clone();
            tabs = tabs.child(
                chrome::segmented_tab(
                    move || entry.text.clone().into(),
                    move || selected.get() == entry.id,
                    move || fire(i as u16),
                    palette,
                    scale::radius,
                )
                .disabled(entry.disabled)
                .test_id("widget-tab"),
            );
        }
        return tabs.into_element();
    }
    let options: Vec<_> = node
        .children
        .into_iter()
        .map(|c| {
            let mut item = SelectItem::new(c.id.unwrap().as_str().to_owned(), c.text);
            item.disabled = c.disabled;
            item
        })
        .collect();
    let keys = options
        .iter()
        .map(|o| o.value.to_string())
        .collect::<Vec<_>>();
    let mut field = Choice::new("widget-select", node.text)
        .stable_keys()
        .full_width()
        .placeholder("请选择");
    if node.filterable {
        field = field.filterable("没有匹配项");
    }
    field
        .render(
            palette,
            move || options.clone(),
            move || {
                selected
                    .get()
                    .map_or_else(String::new, |id| id.as_str().to_owned())
            },
            move |value| {
                if let Some(index) = keys.iter().position(|id| id == value) {
                    fire(index as u16)
                }
            },
        )
        .into_element()
}

pub(super) fn surface(kind: NodeKind, title: String, contents: AnyElement) -> AnyElement {
    match kind {
        NodeKind::Tooltip => view()
            .tooltip(popup::Anchor::default().tooltip(palette, title))
            .child(contents)
            .into_element(),
        NodeKind::Popover => popup::Anchor::default()
            .popover(palette)
            .trigger(trigger(title))
            .child(contents)
            .into_element(),
        _ => {
            let expanded = signal(false);
            view()
                .gap_1()
                .child(
                    ::ui::chip::chip(palette, title.clone(), || px(scale::radius()).into())
                        .spoken(move || title.clone().into())
                        .trailing_icon(::ui::icon::icons::CHEVRON_DOWN)
                        .selected(move || expanded.get())
                        .expanded(move || Some(expanded.get()))
                        .test_id("widget-disclosure")
                        .on_press(move || expanded.update(|v| *v = !*v)),
                )
                .child(chrome::reveal(move || expanded.get(), contents))
                .into_element()
        }
    }
}
