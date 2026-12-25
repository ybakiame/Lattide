//! Search panels for bounded, paged results. The host filters, selects and opens items.
use crate::{
    Palette,
    button::{SurfaceButton, surface_button},
    scaled_text,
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
                    text(hint)
                        .flex_1()
                        .min_w_0()
                        .text_color(move || palette().muted)
                        .text_size(scaled_text(13.5)),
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
        .height(46.)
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
        text(title)
            .flex_1()
            .min_w_0()
            .truncate()
            .font_weight(FontWeight::MEDIUM)
            .text_size(scaled_text(15.5))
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
    text(text_value)
        .text_size(scaled_text(13.5))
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
