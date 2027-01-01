use crate::{
    Palette, chrome, icon, motion,
    scale::{self, ControlSize},
    scaled_text,
};
use nsh_base::{SelectEntry, SelectItem};
use nsh_core::prelude::*;

type Description = Box<dyn Fn(&str) -> SharedString>;

/// A controlled dropdown with native keyboard focus, typeahead and dismissal.
/// Option IDs use their positions, keeping user-authored values out of test IDs.
pub struct Choice {
    id: SharedString,
    label: SharedString,
    placeholder: SharedString,
    icon: Option<fn(&str) -> AnyElement>,
    description: Option<Description>,
    filter: Option<SharedString>,
    loading: Option<(Box<dyn Fn() -> bool>, SharedString)>,
    on_open: Box<dyn Fn(bool, nsh_base::OpenChangeReason)>,
    by_value: bool,
    size: ControlSize,
    full_width: bool,
    disabled: Box<dyn Fn() -> bool>,
}

impl Choice {
    /// A stable trigger ID and localized accessible name.
    pub fn new(id: impl Into<SharedString>, label: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            placeholder: SharedString::default(),
            icon: None,
            description: None,
            filter: None,
            loading: None,
            on_open: Box::new(|_, _| {}),
            by_value: false,
            size: ControlSize::default(),
            full_width: false,
            disabled: Box::new(|| false),
        }
    }

    pub fn size(mut self, size: ControlSize) -> Self {
        self.size = size;
        self
    }
    pub fn full_width(mut self) -> Self {
        self.full_width = true;
        self
    }
    pub fn disabled(mut self, disabled: impl Fn() -> bool + 'static) -> Self {
        self.disabled = Box::new(disabled);
        self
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

    /// A second line for disambiguation or the reason an item is disabled.
    pub fn description(mut self, describe: impl Fn(&str) -> SharedString + 'static) -> Self {
        self.description = Some(Box::new(describe));
        self
    }

    /// Use a native editable combobox. The query filters titles and keywords.
    pub fn filterable(mut self, empty: impl Into<SharedString>) -> Self {
        self.filter = Some(empty.into());
        self
    }

    /// Mark a filterable list as busy and show a localized message.
    pub fn loading(
        mut self,
        busy: impl Fn() -> bool + 'static,
        message: impl Into<SharedString>,
    ) -> Self {
        self.loading = Some((Box::new(busy), message.into()));
        self
    }

    /// Observe native opening and dismissal, including Escape. Only the
    /// value callback in render represents a requested selection change.
    pub fn on_open_change(
        mut self,
        action: impl Fn(bool, nsh_base::OpenChangeReason) + 'static,
    ) -> Self {
        self.on_open = Box::new(action);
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
            description,
            filter,
            loading,
            on_open,
            by_value,
            size,
            full_width,
            disabled,
        } = self;
        let open = signal(false);
        let trigger_ref = element_ref();
        let disabled = computed(disabled);
        // NSH closes a disabled select without emitting OpenChange.
        effect(move || {
            if disabled.get() {
                open.set(false);
            }
        });
        // The native option speaks and filters its title. Give it the full
        // name, but keep the two visual lines separate in the custom row.
        let originals = computed(items);
        let details = computed(move || {
            originals.with(|list| {
                description.as_ref().map(|describe| {
                    list.iter()
                        .map(|item| describe(&item.value))
                        .collect::<Vec<_>>()
                })
            })
        });
        let items = computed(move || {
            let mut entries = originals.get();
            details.with(|all| {
                if let Some(all) = all {
                    for (entry, line) in entries.iter_mut().zip(all) {
                        if !line.is_empty() {
                            entry.title = format!("{} · {line}", entry.title).into();
                        }
                    }
                }
            });
            entries
        });
        let field_id = id.clone();
        let row = move |entry: &SelectEntry| {
            let index = entry.index as usize;
            let title = originals
                .with(|list| {
                    list.get(index)
                        .filter(|item| item.value == entry.value)
                        .map(|item| item.title.clone())
                })
                .unwrap_or_else(|| entry.title.clone());
            let detail = details
                .with(|all| all.as_ref()?.get(index).cloned())
                .filter(|s| !s.is_empty());
            let item_id = if by_value {
                format!("{id}-{}", entry.value)
            } else {
                format!("{id}-option-{}", entry.index)
            };
            view()
                .px(move || px(size.padding()))
                .min_h(move || size.height())
                .py(px(scale::space::XS))
                .gap_2()
                .flex_row()
                .items_center()
                .text_color(move || p().text)
                .test_id(&item_id)
                // Keyboard/pointer highlight follows the native option. The check
                // stays on the saved choice until the user confirms.
                .child(
                    view()
                        .absolute()
                        .inset_0()
                        .rounded(|| ControlSize::Compact.radius())
                        .bg(move || p().tinted(p().primary))
                        .app_class("opacity-0 group-focus:opacity-100")
                        .pointer_events(PointerEvents::None)
                        .accessibility_elements_hidden(true),
                )
                .children(icon.map(|render| render(&entry.value)))
                .child(
                    view()
                        .min_w_0()
                        .flex_1()
                        .child(
                            text(title)
                                .truncate()
                                .text_size(scaled_text(size.font()))
                                .line_height(size.typography().line_height()),
                        )
                        .children(detail.map(|detail| {
                            scale::Type::Supporting
                                .apply(detail)
                                .truncate()
                                .text_color(move || p().muted)
                        })),
                )
                .child(
                    view()
                        .text_color(move || p().primary)
                        .app_class("opacity-0 group-selected:opacity-100")
                        .child(icon::glyph(icon::icons::CHECK, size.icon())),
                )
        };
        let selected = move || {
            let key = current();
            items.with(|entries| {
                entries
                    .iter()
                    .find(|item| item.value.as_ref() == key)
                    .map(|item| item.value.clone())
            })
        };
        if let Some(empty) = filter {
            let (busy, message) =
                loading.unwrap_or_else(|| (Box::new(|| false), SharedString::default()));
            let busy = computed(busy);
            let note = move |s: SharedString| {
                scale::Type::Supporting
                    .apply(s)
                    .p_2()
                    .text_color(move || p().muted)
            };
            let mut combo = nsh_base::combobox()
                .input_test_id(field_id)
                .accessibility_label(label)
                .placeholder(placeholder)
                .disabled(move || disabled.get())
                .loading(move || busy.get())
                .items(move || if busy.get() { Vec::new() } else { items.get() })
                .value(move || Some(selected().into_iter().collect::<Vec<_>>()))
                .on_change(move |values: &Vec<SharedString>| {
                    if !busy.get()
                        && let Some(key) = values.first()
                    {
                        change(key);
                    }
                })
                .on_open_change(move |event: &nsh_base::ComboboxEvent| {
                    if let nsh_base::ComboboxEvent::OpenChange(shown, reason) = event {
                        open.set(*shown);
                        on_open(*shown, *reason);
                    }
                })
                .offset(px(scale::space::XS))
                .margin(px(scale::space::SM))
                .popup_style(move |s| chrome::popup_surface(s.p_1(), p, move || size.radius()))
                .item_style(move |s| s.rounded(|| ControlSize::Compact.radius()))
                .item_class("group disabled:opacity-50")
                .render_item(row)
                .empty(note(empty))
                .footer(when(move || busy.get(), move || note(message.clone())))
                .input_style(move |s| {
                    s.flex_1()
                        .min_w_0()
                        .h_full()
                        .text_size(scaled_text(size.font()))
                        .text_color(move || p().text)
                })
                .trigger_button(
                    view()
                        .h_full()
                        .justify_center()
                        .rotate(move || deg(if open.get() { 180. } else { 0. }))
                        .transition_transform()
                        .ease_out()
                        .duration(|| motion::duration(motion::INSTANT_MS, reduce_motion()))
                        .text_color(move || p().muted)
                        .child(icon::glyph(icon::icons::CHEVRON_DOWN, size.icon())),
                )
                .h(move || size.height())
                .rounded(move || size.radius())
                .border(px(scale::LINE))
                .border_color(move || if open.get() { p().primary } else { p().border })
                .px(move || px(size.padding()))
                .bg(move || chrome::field_fill(p()))
                .hover(move |s| s.border_color(move || p().primary))
                .active(move |s| s.bg(move || p().press(chrome::field_fill(p()))))
                .focus_within(move |s| {
                    chrome::field_focus(s, move || p().primary).bg(move || p().raised)
                })
                .disabled_style(move |s| chrome::disabled_field(s, p));
            if let Some(icon) = icon {
                combo = combo.prefix(dynamic(move || selected().map(|key| icon(&key))));
            }
            combo = if full_width {
                combo.w_full()
            } else {
                combo.w(px(scale::FIELD))
            };
            return combo.into_element();
        }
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
            .element_ref(&trigger_ref)
            .test_id(&field_id)
            .h(move || size.height())
            .px(move || px(size.padding()))
            .gap_2()
            .flex_row()
            .items_center()
            .rounded(move || size.radius())
            .border(px(scale::LINE))
            .border_color(move || if open.get() { p().primary } else { p().border })
            .text_color(move || if disabled.get() { p().muted } else { p().text })
            .bg(move || {
                if open.get() {
                    p().raised
                } else {
                    chrome::field_fill(p())
                }
            })
            .transition_colors()
            .ease_out()
            .duration(|| motion::duration(motion::INSTANT_MS, reduce_motion()))
            .hover(move |s| {
                s.border_color(move || p().primary)
                    .bg(move || p().hover(chrome::field_fill(p())))
            })
            .active(move |s| s.bg(move || p().press(chrome::field_fill(p()))))
            .focus_visible(move |s| chrome::field_focus(s, move || p().primary))
            .disabled_style(move |s| chrome::disabled_field(s, p));
        trigger = if full_width {
            trigger.w_full()
        } else {
            trigger.w(px(scale::FIELD))
        };
        if let Some(icon) = icon {
            trigger = trigger.child(dynamic(move || selected().map(|key| icon(&key))));
        }
        nsh_base::select()
            .accessibility_label(label)
            .on_open_change(move |event: &nsh_base::SelectEvent| {
                if let nsh_base::SelectEvent::OpenChange(shown, reason) = event {
                    open.set(*shown);
                    on_open(*shown, *reason);
                    // Keep active-descendant navigation on the combobox even
                    // after opening by mouse from a keyboard-focused button.
                    if *shown {
                        trigger_ref.focus();
                    }
                }
            })
            .disabled(move || disabled.get())
            .items(move || items.get())
            .value(selected)
            .on_change(move |v: &Option<SharedString>| {
                if let Some(v) = v {
                    change(v);
                }
            })
            .offset(px(scale::space::XS))
            .margin(px(scale::space::SM))
            .popup_style(move |s| chrome::popup_surface(s.p_1(), p, move || size.radius()))
            .item_style(move |s| s.rounded(|| ControlSize::Compact.radius()))
            .item_class("group disabled:opacity-50")
            .render_item(row)
            .trigger(
                trigger
                    .child(
                        view().flex_1().min_w_0().child(
                            text(title)
                                .truncate()
                                .text_size(scaled_text(size.font()))
                                .line_height(size.typography().line_height()),
                        ),
                    )
                    .child(
                        view()
                            .text_color(move || if open.get() { p().primary } else { p().muted })
                            .rotate(move || deg(if open.get() { 180. } else { 0. }))
                            .transition_transform()
                            .ease_out()
                            .duration(|| motion::duration(motion::INSTANT_MS, reduce_motion()))
                            .child(icon::glyph(icon::icons::CHEVRON_DOWN, size.icon())),
                    ),
            )
            .into_element()
    }
}
