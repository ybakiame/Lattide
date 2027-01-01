//! Search panels for bounded, paged results. The host filters, selects and opens items.
use crate::{
    Palette,
    button::{SurfaceButton, surface_button},
};
use nsh_core::{element::View, prelude::*};

/// Keep the query and optional filters above the scrollable results.
pub fn body(
    query: impl IntoElement,
    filters: Option<AnyElement>,
    results: impl IntoElement,
) -> View {
    view()
        .px_6()
        .pt_5()
        .pb_3()
        .gap_4()
        .flex_1()
        .min_h_0()
        .child(query)
        .children(filters)
        .child(scroll().flex_1().min_h_0().child(results))
}

/// Fixed hint and page controls. Additional children can show errors below the hint.
pub fn footer(
    palette: impl Palette,
    hint: impl IntoReactive<SharedString>,
    actions: impl IntoElement,
) -> View {
    view()
        .flex_shrink_0()
        .border_t_1()
        .border_color(move || palette().hairline)
        .px_6()
        .py_3p5()
        .gap_2()
        .child(
            view()
                .flex_row()
                .items_center()
                .gap_2()
                .child(
                    crate::scale::Type::Supporting
                        .apply(hint)
                        .flex_1()
                        .min_w_0()
                        .text_color(move || palette().muted),
                )
                .child(actions),
        )
}

/// A marked result (for example the current document) is independent of the
/// keyboard cursor. Cursor colors always take precedence. Attach a spoken
/// label, a stable ID and an action to the returned button.
///
/// ```no_run
/// use nsh_core::prelude::*;
/// use nsh_ui_components::{Palette, search};
///
/// fn example(p: impl Palette) -> impl IntoElement {
///     let cursor = signal(false);
///     let selected = move || cursor.get();
///     let marked = || true;
///     search::result_row(p, "Notes", selected, marked, None)
///         .test_id("result-notes")
///         .spoken(|| "Notes, current".into())
///         .child(search::detail(p, "Current", selected, marked))
///         .on_press(move || cursor.set(true))
/// }
/// ```
pub fn result_row<P: Palette>(
    palette: P,
    title: impl IntoReactive<SharedString>,
    cursor: impl Fn() -> bool + Copy + 'static,
    marked: impl Fn() -> bool + Copy + 'static,
    leading: Option<AnyElement>,
) -> SurfaceButton<P> {
    let mut row = surface_button(palette)
        .selected(cursor)
        .control_size(crate::scale::ControlSize::Regular)
        .fill(move || {
            let p = palette();
            if cursor() {
                p.primary
            } else if marked() {
                p.tinted(p.primary)
            } else {
                p.panel
            }
        })
        .border_color(move || {
            let p = palette();
            if cursor() {
                p.primary
            } else if marked() {
                p.primary.opacity(0.4)
            } else {
                p.hairline
            }
        });
    if let Some(icon) = leading {
        row = row.child(icon);
    }
    row.child(
        crate::scale::Type::Emphasis
            .apply(title)
            .flex_1()
            .min_w_0()
            .truncate()
            .text_color(move || {
                let p = palette();
                if cursor() { p.on_primary } else { p.text }
            }),
    )
}

/// Secondary information at the end of a result row.
pub fn detail(
    palette: impl Palette,
    text_value: impl IntoReactive<SharedString>,
    cursor: impl Fn() -> bool + 'static,
    marked: impl Fn() -> bool + 'static,
) -> impl IntoElement {
    crate::scale::Type::Supporting
        .apply(text_value)
        .text_color(move || {
            let p = palette();
            if cursor() {
                p.on_primary
            } else if marked() {
                p.primary
            } else {
                p.muted
            }
        })
}

/// A submitted search. Editing keeps a local query across external updates.
/// Enter submits the draft once. Escape, blur or disabling discard it.
/// For incremental filtering without a submit step use `input::input`.
pub fn field(
    p: impl Palette,
    (id, label): (&'static str, impl IntoReactive<SharedString>),
    value: impl Fn() -> String + Copy + 'static,
    disabled: impl Fn() -> bool + 'static,
    preview: impl Fn(&str) + 'static,
    commit: impl Fn(&str) + 'static,
    cancel: impl Fn() + Copy + 'static,
) -> impl IntoElement {
    let label = label.into_reactive();
    let draft = signal(None::<String>);
    let editing = computed(move || draft.with(Option::is_some));
    let blocked = computed(disabled);
    let input = element_ref();
    let discard = move || {
        if draft.get_untracked().is_some() {
            draft.set(None);
            cancel();
        }
    };
    input.on_focus_out(discard);
    effect(move || {
        if blocked.get() {
            untracked(discard);
        } else if editing.get() {
            on_key_with(
                "escape",
                KeyOptions {
                    when: nsh_core::keymap::When::Always,
                    for_focus: true,
                    ..Default::default()
                },
                move |_| discard(),
            );
        }
    });
    crate::input::input(p, label.clone())
        .test_id(id)
        .focus_ref(input)
        .auto_correct(false)
        .placeholder(label)
        .disabled(move || blocked.get())
        .value(move || draft.get().unwrap_or_else(value))
        .on_change(move |query| {
            if !blocked.get() {
                draft.set(Some(query.to_owned()));
                preview(query);
            }
        })
        .on_submit(move |query| {
            if draft.get_untracked().is_some() {
                draft.set(None);
                commit(query);
            }
        })
        .build()
        .submit_behavior(nsh_core::SubmitBehavior::Submit)
}
