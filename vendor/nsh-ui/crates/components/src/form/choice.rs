use crate::{Palette, icon, motion, scaled_text};
use nsh_base::{SelectEntry, SelectItem};
use nsh_core::prelude::*;

/// A controlled dropdown with native keyboard focus, typeahead and dismissal.
/// Option IDs use their positions, keeping user-authored values out of test IDs.
pub struct Choice {
    id: SharedString,
    label: SharedString,
    placeholder: SharedString,
    icon: Option<fn(&str) -> AnyElement>,
    by_value: bool,
}

impl Choice {
    /// A stable trigger ID and localized accessible name.
    pub fn new(id: impl Into<SharedString>, label: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            placeholder: SharedString::default(),
            icon: None,
            by_value: false,
        }
    }

    /// The text to show when no item is selected.
    pub fn placeholder(mut self, placeholder: impl Into<SharedString>) -> Self {
        self.placeholder = placeholder.into();
        self
    }

    /// Use a stable machine-readable option key as the ID suffix. Reserve
    /// this for app-defined keys, never translated or user-authored values.
    pub fn stable_keys(mut self) -> Self {
        self.by_value = true;
        self
    }

    /// Draw a preview from the option's value in both menu and trigger.
    pub fn icons(mut self, render: fn(&str) -> AnyElement) -> Self {
        self.icon = Some(render);
        self
    }

    /// Bind options and current value to the host's model.
    pub fn render(
        self,
        p: impl Palette,
        items: impl Fn() -> Vec<SelectItem> + 'static,
        current: impl Fn() -> String + Copy + 'static,
        change: impl Fn(&str) + 'static,
    ) -> impl IntoElement {
        let Self {
            id,
            label,
            placeholder,
            icon,
            by_value,
        } = self;
        let items = computed(items);
        let title = move || {
            let key = current();
            items.with(|list| {
                list.iter()
                    .find(|item| item.value.as_ref() == key)
                    .map(|item| item.title.clone())
                    .unwrap_or_else(|| placeholder.clone())
            })
        };
        let mut trigger = view()
            .test_id(&id)
            .h(px(38.))
            .w(px(228.))
            .px_3()
            .gap_2()
            .flex_row()
            .items_center()
            .rounded_lg()
            .border_1()
            .border_color(move || p().border)
            .text_color(move || p().text)
            .bg(move || p().inset)
            .transition_colors()
            .duration(|| motion::duration(motion::INSTANT_MS, reduce_motion()))
            .hover(move |s| s.bg(move || p().hover(p().inset)))
            .active(move |s| s.bg(move || p().press(p().inset)))
            .focus_visible(move |s| s.ring(px(2.)).ring_color(move || p().primary));
        if let Some(icon) = icon {
            trigger = trigger.child(dynamic(move || icon(&current())));
        }
        nsh_base::select()
            .accessibility_label(label)
            .items(move || items.get())
            .value(move || Some(SharedString::from(current())))
            .on_change(move |v: &Option<SharedString>| {
                if let Some(v) = v {
                    change(v);
                }
            })
            .offset(px(4.))
            .popup_style(move |s| {
                s.p_1()
                    .rounded_lg()
                    .border_1()
                    .border_color(move || p().border)
                    .bg(move || p().panel)
                    .shadow_md()
            })
            .item_class("rounded-md focus:bg-accent selected:font-semibold disabled:opacity-50")
            .render_item(move |entry: &SelectEntry| {
                let item_id = if by_value {
                    format!("{id}-{}", entry.value)
                } else {
                    format!("{id}-option-{}", entry.index)
                };
                view()
                    .px_3()
                    .py_2()
                    .gap_2()
                    .flex_row()
                    .items_center()
                    .text_color(move || p().text)
                    .test_id(&item_id)
                    .children(icon.map(|render| render(&entry.value)))
                    .child(
                        text(entry.title.clone())
                            .min_w_0()
                            .flex_shrink(1.)
                            .truncate()
                            .text_size(scaled_text(14.)),
                    )
            })
            .trigger(
                trigger
                    .child(
                        view()
                            .flex_1()
                            .min_w_0()
                            .child(text(title).truncate().text_size(scaled_text(14.))),
                    )
                    .child(
                        view()
                            .text_color(move || p().muted)
                            .child(icon::glyph(icon::icons::CHEVRON_DOWN, 16.)),
                    ),
            )
    }
}
