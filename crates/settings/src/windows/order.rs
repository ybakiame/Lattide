use super::*;
use lattide_config::WindowGroup;

#[derive(Clone, Copy, PartialEq, Eq, Default)]
pub(super) enum Order {
    #[default]
    Layout,
    Program,
    Group,
    Title,
}

impl Order {
    pub(super) fn arrange(
        self,
        items: &[Item],
        groups: &[WindowGroup],
        query: &str,
        workspace: Option<usize>,
    ) -> Vec<Item> {
        let mut rows: Vec<_> = items
            .iter()
            .filter_map(|item| {
                let member = groups
                    .iter()
                    .enumerate()
                    .find_map(|(i, g)| g.position(&item.exe).map(|p| (i, p)));
                let name = member
                    .map(|(i, _)| groups[i].name.as_str())
                    .unwrap_or("未编组");
                if !matches(item, query, workspace)
                    && !(workspace.is_none_or(|w| w == item.entry.workspace)
                        && name.to_lowercase().contains(query))
                {
                    return None;
                }
                let mut row = item.clone();
                row.section = match self {
                    Self::Layout => None,
                    Self::Program => Some(if row.exe.is_empty() {
                        "未知程序".into()
                    } else {
                        row.exe.to_lowercase()
                    }),
                    Self::Group => Some(name.into()),
                    Self::Title => Some("按标题排序".into()),
                };
                Some((row, member))
            })
            .collect();
        match self {
            Self::Layout => {}
            Self::Program => rows.sort_by(|a, b| a.0.section.cmp(&b.0.section)),
            Self::Group => rows.sort_by_key(|(r, m)| {
                (
                    m.map_or(usize::MAX, |m| m.0),
                    r.entry.workspace,
                    m.map(|m| m.1),
                )
            }),
            Self::Title => rows.sort_by_cached_key(|(r, _)| r.title.to_lowercase()),
        }
        rows.into_iter().map(|(r, _)| r).collect()
    }
}

pub(super) fn controls(order: Signal<Order>, editing: Signal<bool>) -> impl IntoElement {
    let mut options = option_group(palette);
    for (mode, id, label) in [
        (Order::Layout, "sort-layout", "布局"),
        (Order::Program, "sort-program", "程序"),
        (Order::Group, "sort-group", "编组"),
        (Order::Title, "sort-title", "标题"),
    ] {
        options = options.child(option_button(
            palette,
            id,
            label,
            move || order.get() == mode,
            move || order.set(mode),
        ));
    }
    view()
        .flex_row()
        .items_center()
        .justify_between()
        .gap_1()
        .child(options)
        .child(labelled_button(
            "管理",
            "overview-manage",
            "管理自动编组",
            || false,
            move || editing.set(true),
        ))
}
