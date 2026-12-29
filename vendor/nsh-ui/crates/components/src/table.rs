//! Small, non-virtualized tables. Use the same columns for header and body.
//! Rows are passive so embedded controls keep their keyboard semantics.
use crate::{
    Palette, chrome,
    icon::{glyph, icons},
    scale::{self, ControlSize, Type, space},
};
use nsh_core::prelude::*;
use std::collections::BTreeSet;

pub fn table(label: impl Into<SharedString>) -> nsh_base::TableElement {
    nsh_base::table()
        .accessibility_label(Some(label.into()))
        .w_full()
}

fn line(p: impl Palette) -> nsh_base::TableRowElement {
    nsh_base::table_row()
        .items_center()
        .gap(scale::gap)
        .px(px(space::SM))
        .py(|| px(scale::metrics().row_padding))
        .border_b(px(scale::LINE))
        .border_color(move || p().hairline)
        .text_color(move || p().text)
}

/// A compact header. Keep it outside the scrolling body.
pub fn header(p: impl Palette) -> nsh_base::TableRowElement {
    line(p)
        .min_h(|| px(scale::metrics().header))
        .style_when(
            || scale::style() == scale::VisualStyle::Soft,
            move |s| {
                s.rounded(|| scale::ControlSize::Compact.radius())
                    .bg(move || p().inset)
                    .border_color(move || p().hairline.opacity(0.))
            },
        )
        .flex_shrink_0()
}

/// A row grows for wrapped text. Only focus in an actual control highlights it.
pub fn row(p: impl Palette) -> nsh_base::TableRowElement {
    line(p)
        .min_h(|| px(scale::metrics().row))
        .style_when(
            || scale::style() == scale::VisualStyle::Minimal,
            move |s| s.border_color(move || p().hairline.opacity(0.)),
        )
        .flex_shrink_0()
        .focus_within(move |s| s.bg(move || p().tinted(p().primary)))
}

/// Reserve a fixed width for short metadata or commands. Let names wrap.
#[derive(Clone, Copy)]
pub enum Column {
    Fill,
    Fixed(f32),
    /// Reserve a text measure in points at 100%, growing with TextScale.
    Measure(f32),
    /// Short row numbers with a two-character heading.
    Index,
    Actions,
}

impl Column {
    fn layout<T: Styled>(self, cell: T) -> T {
        match self {
            Self::Fill => cell.flex_1().min_w_0(),
            Self::Index => cell
                .w(|| px(space::XXL * global::<crate::TextScale>().get().0.max(1.)))
                .flex_shrink_0()
                .items_center(),
            Self::Actions => cell.w(px(space::XXL * 2.)).flex_shrink_0().items_center(),
            Self::Measure(width) => cell
                .w(move || px(width * global::<crate::TextScale>().get().0.max(1.)))
                .flex_shrink_0(),
            Self::Fixed(width) => cell.w(px(width)).flex_shrink_0(),
        }
    }

    pub fn head(self, p: impl Palette, label: impl Into<SharedString>) -> impl IntoElement {
        self.layout(
            nsh_base::table_head().child(
                Type::Label
                    .apply(label.into())
                    .text_color(move || p().muted),
            ),
        )
    }

    /// Keep interactive headers in the same track as their body cells.
    pub fn heading(self, content: impl IntoElement) -> impl IntoElement {
        self.layout(nsh_base::table_head().child(content))
    }

    pub fn cell(self, content: impl IntoElement) -> impl IntoElement {
        self.layout(nsh_base::table_cell().child(content))
    }
}

/// Selection is scoped to eligible records, including those scrolled out
/// of view. Use persistent record keys, never display indices. Reconcile
/// after filtering, loading or changes to permissions. Sorting needs no reset.
#[derive(Clone, PartialEq, Eq)]
pub struct RowSelection<K> {
    eligible: BTreeSet<K>,
    selected: BTreeSet<K>,
}

impl<K: Ord + Clone> RowSelection<K> {
    pub fn new(eligible: impl IntoIterator<Item = K>) -> Self {
        Self {
            eligible: eligible.into_iter().collect(),
            selected: BTreeSet::new(),
        }
    }

    pub fn reconcile(&mut self, eligible: impl IntoIterator<Item = K>) {
        self.eligible = eligible.into_iter().collect();
        self.selected.retain(|k| self.eligible.contains(k));
    }

    pub fn set(&mut self, key: K, checked: bool) {
        if checked && self.eligible.contains(&key) {
            self.selected.insert(key);
        } else {
            self.selected.remove(&key);
        }
    }

    pub fn set_all(&mut self, checked: bool) {
        if checked {
            self.selected.clone_from(&self.eligible);
        } else {
            self.selected.clear();
        }
    }

    pub fn eligible(&self) -> &BTreeSet<K> {
        &self.eligible
    }

    /// Clone this set on submission so later view changes cannot retarget a batch.
    pub fn selected(&self) -> &BTreeSet<K> {
        &self.selected
    }

    pub fn header_state(&self) -> nsh_core::Checked {
        use nsh_core::Checked;
        if self.selected.is_empty() {
            Checked::False
        } else if self.selected.len() == self.eligible.len() {
            Checked::True
        } else {
            Checked::Mixed
        }
    }
}

/// A controlled column order. Sort the underlying values, never their
/// localized display strings. Use the stable record key to break ties.
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Sort<K> {
    pub key: K,
    pub descending: bool,
}

impl<K: Copy + Eq> Sort<K> {
    pub fn toggle(&mut self, key: K) {
        self.descending = self.key == key && !self.descending;
        self.key = key;
    }

    pub fn order(&self, ordering: std::cmp::Ordering) -> std::cmp::Ordering {
        if self.descending {
            ordering.reverse()
        } else {
            ordering
        }
    }
}

/// A sortable label. Supply a localized accessible name including direction.
/// A double chevron indicates an available, inactive sort key.
pub fn sort_button(
    p: impl Palette,
    label: impl Into<SharedString>,
    spoken: impl Fn() -> SharedString + 'static,
    descending: impl Fn() -> Option<bool> + Copy + 'static,
    press: impl Fn() + 'static,
) -> nsh_base::ButtonElement {
    let ink = move || {
        if descending().is_some() {
            p().primary
        } else {
            p().muted
        }
    };
    nsh_base::button()
        .accessibility_label(move || Some(spoken()))
        .flex_row()
        .items_center()
        .gap(px(space::XS))
        .min_h(|| {
            let m = scale::metrics();
            px(m.header - 2. * m.row_padding - scale::LINE)
        })
        .rounded(|| ControlSize::Compact.radius())
        .text_color(ink)
        .hover(move |s| s.bg(move || p().hover(p().background)))
        .active(move |s| {
            s.bg(move || p().press(p().background))
                .text_color(move || p().text)
        })
        .focus_visible(move |s| chrome::focus_ring(s, p))
        .child(Type::Label.apply(label.into()))
        .child(view().size(px(space::LG)).child(dynamic(move || {
            glyph(
                match descending() {
                    Some(true) => icons::CHEVRON_DOWN,
                    Some(false) => icons::CHEVRON_UP,
                    None => "m7 9 5-5 5 5m-10 6 5 5 5-5",
                },
                ControlSize::Regular.icon(),
            )
        })))
        .on_press(press)
}

/// Use in dense rows only. The host also provides keyboard access to the
/// full value, e.g. through row details. Include the full value in the
/// hint along with useful context such as the searchable identifier.
pub fn clipped_text(
    p: impl Palette,
    value: impl Into<SharedString>,
    hint: impl Into<SharedString>,
) -> impl IntoElement {
    let value = value.into();
    view()
        .min_w_0()
        .child(Type::Emphasis.apply(value).truncate())
        .tooltip(chrome::text_hint(p, hint.into()))
}

/// Native three-state checkbox for a row or a filtered set. A mixed check
/// selects the remaining eligible items. Keep the label specific to its scope.
pub fn check(
    p: impl Palette,
    label: impl Into<SharedString>,
    state: impl Fn() -> nsh_core::Checked + Copy + 'static,
    change: impl Fn(bool) + 'static,
) -> nsh_base::CheckboxElement {
    use nsh_core::Checked;
    let marked = move || state() != Checked::False;
    nsh_base::checkbox()
        .accessibility_label(Some(label.into()))
        .checked(move || state() == Checked::True)
        .indeterminate(move || state() == Checked::Mixed)
        .size(px(space::XL))
        .items_center()
        .justify_center()
        .rounded(|| ControlSize::Compact.radius())
        .hover(move |s| s.bg(move || p().hover(p().background)))
        .active(move |s| {
            s.bg(move || p().press(p().background))
                .text_color(move || p().text)
        })
        .focus_visible(move |s| chrome::focus_ring(s, p))
        .disabled_style(|s| s.opacity(scale::DISABLED))
        .indicator(
            view()
                .size(px(space::LG))
                .items_center()
                .justify_center()
                .rounded(px(space::XS))
                .border(px(scale::LINE))
                .border_color(move || if marked() { p().primary } else { p().border })
                .bg(move || if marked() { p().primary } else { p().raised })
                .text_color(move || p().on_primary)
                .child(dynamic(move || match state() {
                    Checked::Mixed => Some(glyph(icons::MINUS, ControlSize::Compact.icon())),
                    Checked::True => Some(glyph(icons::CHECK, ControlSize::Compact.icon())),
                    Checked::False => None,
                })),
        )
        .on_change(move |value: &bool| change(*value))
}

/// Wrap a row. Secondary click and Shift+F10 share the same native menu.
/// Keep equivalent commands available from a visible row action. On Escape,
/// restore focus to the invoking control inside this otherwise passive row.
pub fn row_menu(
    p: impl Palette,
    row: nsh_base::TableRowElement,
    restore: impl Fn() + 'static,
) -> nsh_base::ContextMenuElement {
    use nsh_base::{ContextMenuEvents, OpenChangeReason};
    let open = signal(false);
    nsh_base::context_menu()
        .trigger(row.style_when(
            move || open.get(),
            move |s| s.bg(move || p().tinted(p().primary)),
        ))
        .on_open_change(move |event: &ContextMenuEvents| {
            if let ContextMenuEvents::OpenChange(shown, reason) = event {
                open.set(*shown);
                // A passive row is not itself a valid keyboard return target.
                if !shown && *reason == OpenChangeReason::Cancel {
                    restore();
                }
            }
        })
        .margin(px(space::SM))
        .popup_style(move |s| {
            chrome::popup_surface(s.p(px(space::XS)).min_w(px(scale::MENU_MIN)), p, || {
                ControlSize::Regular.radius()
            })
        })
}

/// A localized command in a row menu. The caller owns eligibility and scope.
pub fn command(
    p: impl Palette,
    label: impl IntoReactive<SharedString>,
    action: impl Fn() + 'static,
) -> nsh_base::MenuItemElement {
    nsh_base::menu_item()
        .min_h(|| ControlSize::Regular.height())
        .px(|| px(ControlSize::Regular.padding()))
        .justify_center()
        .rounded(|| ControlSize::Compact.radius())
        .text_color(move || p().text)
        .focus(move |s| s.bg(move || p().tinted(p().primary)))
        .hover(move |s| s.bg(move || p().tinted(p().primary)))
        .active(move |s| s.bg(move || p().press(p().raised)))
        .disabled_style(|s| s.opacity(scale::DISABLED))
        .on_select(action)
        .child(Type::Body.apply(label))
}
