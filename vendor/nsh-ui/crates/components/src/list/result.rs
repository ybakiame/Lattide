//! Short reports with optional evidence. Keep state and commands in the host.
use crate::{
    Palette, chrome,
    scale::{self, ControlSize, Type, space},
    status::{BadgeTone, live_badge},
};
use nsh_core::{element::View, prelude::*};

pub struct ResultRow<P> {
    palette: P,
    title: Memo<SharedString>,
    status: Memo<(BadgeTone, SharedString)>,
    summary: Memo<SharedString>,
    measure: Option<Memo<SharedString>>,
}

/// Use one short status and an explanatory sentence. Bind tone and status
/// together so a new report updates its color and spoken text in the same pass.
pub fn result_row<P: Palette>(
    palette: P,
    title: impl Fn() -> SharedString + 'static,
    status: impl Fn() -> (BadgeTone, SharedString) + 'static,
    summary: impl Fn() -> SharedString + 'static,
) -> ResultRow<P> {
    ResultRow {
        palette,
        title: computed(title),
        status: computed(status),
        summary: computed(summary),
        measure: None,
    }
}

impl<P: Palette> ResultRow<P> {
    /// A short readout including units, e.g. elapsed time.
    pub fn measure(mut self, value: impl Fn() -> SharedString + 'static) -> Self {
        self.measure = Some(computed(value));
        self
    }

    fn content(self, action: Option<AnyElement>) -> View {
        let Self {
            palette: p,
            title,
            status,
            summary,
            measure,
        } = self;
        let small = || px(scale::style().radii().small).into();
        // Keep the translucent badge on its tested surface even during a press.
        let badge = view()
            .flex_shrink_0()
            .min_w(scale::result_badge_min)
            .rounded(small)
            .bg(move || p().panel)
            .child(
                live_badge(move || status.get().1, move || status.get().0, p, small).items_center(),
            );
        let text = view()
            .min_w_0()
            .style_when(|| !scale::narrow(), |s| s.flex_1())
            .gap(px(space::XS))
            .child(
                view()
                    .flex_row()
                    .items_center()
                    .gap(px(space::SM))
                    .child(badge)
                    .child(
                        Type::Emphasis
                            .apply(move || title.get())
                            .min_w_0()
                            .flex_1()
                            .text_color(move || p().text),
                    ),
            )
            .child(
                Type::Supporting
                    .apply(move || summary.get())
                    .text_color(move || p().muted),
            );
        let mut content = view()
            .min_w_0()
            .flex_row()
            .items_center()
            .gap(scale::gap)
            .style_when(scale::narrow, |s| {
                s.flex_col().items_stretch().gap(px(space::XS))
            })
            .child(text);
        if measure.is_some() || action.is_some() {
            content = content.child(
                view()
                    .flex_shrink_0()
                    .flex_row()
                    .items_center()
                    .justify_end()
                    .gap(px(space::SM))
                    .children(measure.map(|value| {
                        Type::Data
                            .apply(move || value.get())
                            .text_color(move || p().muted)
                    }))
                    .children(action),
            );
        }
        content
    }

    /// A separate command. Only the command is interactive.
    pub fn action(self, action: impl IntoElement) -> impl IntoElement {
        self.content(Some(action.into_element()))
            .px(scale::field_gap)
            .py(scale::gap)
    }

    /// The summary toggles a sibling detail area. Keep any interactive or
    /// selectable content inside the body, outside the trigger. The host owns
    /// expansion per record and supplies a stable, language-independent ID.
    pub fn details(
        self,
        id: &'static str,
        expanded: Signal<bool>,
        body: impl Fn() -> AnyElement + 'static,
    ) -> impl IntoElement {
        let Self {
            palette: p,
            title,
            status,
            summary,
            measure,
        } = self;
        // Reserve space inside the list clip for the external focus ring.
        let inset = scale::RING * 2.;
        let trigger = chrome::disclosure_trigger(p, id, expanded)
            .accessibility_label(move || {
                let mut label = format!("{} · {} · {}", title.get(), status.get().1, summary.get());
                if let Some(value) = measure {
                    label.push_str(&format!(" · {}", value.get()));
                }
                Some(label.into())
            })
            .rounded(|| ControlSize::Regular.radius())
            .min_h(|| ControlSize::Regular.height())
            .px(move || px(scale::metrics().field_gap - inset))
            .py(move || px(scale::metrics().gap - inset))
            .flex_row()
            .items_center()
            .gap(px(space::SM))
            .text_color(move || p().muted)
            .child(self.content(None).flex_1())
            .child(chrome::disclosure_arrow(expanded));
        view()
            .flex_shrink_0()
            .child(view().p(px(inset)).child(trigger))
            .child(when(
                move || expanded.get(),
                move || view().px(scale::field_gap).pb(scale::gap).child(body()),
            ))
    }
}

impl<P: Palette> IntoElement for ResultRow<P> {
    fn into_element(self) -> AnyElement {
        self.content(None)
            .px(scale::field_gap)
            .py(scale::gap)
            .into_element()
    }
}

/// Full, selectable evidence. Keep the label short and the value unabridged.
pub fn detail(
    p: impl Palette,
    label: impl IntoReactive<SharedString>,
    value: impl IntoReactive<SharedString>,
) -> impl IntoElement {
    view()
        .flex_row()
        .items_start()
        .gap(scale::gap)
        .style_when(scale::narrow, |s| {
            s.flex_col().items_stretch().gap(px(space::XS))
        })
        .child(
            Type::Label
                .apply(label)
                .text_color(move || p().muted)
                .style_when(
                    || !scale::narrow(),
                    |s| s.w(px(scale::FORM_LABEL)).flex_shrink_0(),
                ),
        )
        .child(
            Type::Body
                .apply(value)
                .selectable(true)
                .min_w_0()
                .style_when(|| !scale::narrow(), |s| s.flex_1())
                .text_color(move || p().text),
        )
}
