//! Settings with a separately focusable control. Give the control its own accessible name.
use crate::{Palette, chrome, motion};
use nsh_core::{element::View, prelude::*};

pub struct SettingRow<P> {
    palette: P,
    labels: View,
    control: AnyElement,
    divided: bool,
    indented: bool,
}

pub fn setting_row<P: Palette>(
    palette: P,
    label: impl IntoReactive<SharedString>,
    control: impl IntoElement,
) -> SettingRow<P> {
    SettingRow {
        palette,
        labels: view().flex_1().min_w_0().gap_1p5().items_start().child(
            text(label)
                .text_size(crate::scaled_text(15.))
                .font_weight(FontWeight::MEDIUM)
                .text_color(move || palette().text),
        ),
        control: control.into_element(),
        divided: false,
        indented: false,
    }
}

impl<P: Palette> SettingRow<P> {
    pub fn help(mut self, caption: impl IntoReactive<SharedString>) -> Self {
        let p = self.palette;
        self.labels = self.labels.child(
            text(caption)
                .text_size(crate::scaled_text(13.5))
                .text_color(move || p().muted),
        );
        self
    }
    pub fn extra(mut self, extra: impl IntoElement) -> Self {
        self.labels = self.labels.child(extra);
        self
    }
    pub fn divided(mut self, value: bool) -> Self {
        self.divided = value;
        self
    }
    pub fn indented(mut self, value: bool) -> Self {
        self.indented = value;
        self
    }
}
impl<P: Palette> IntoElement for SettingRow<P> {
    fn into_element(self) -> AnyElement {
        let p = self.palette;
        let mut row = view().flex_row().gap_4().items_center().px_5().py_3p5();
        if self.divided {
            row = row.border_t_1().border_color(move || p().hairline);
        }
        if self.indented {
            row = row.pl_7().child(chrome::hairline_v(p));
        }
        row.child(self.labels)
            .child(view().flex_shrink_0().child(self.control))
            .into_element()
    }
}

/// Grouped settings card with a distinct section heading and optional subtitle.
pub struct SectionCard<P> {
    palette: P,
    header: View,
    trailing: Option<AnyElement>,
    children: Vec<AnyElement>,
    hidden: Option<Box<dyn Fn() -> bool>>,
}

pub fn section_card<P: Palette>(
    palette: P,
    title: impl IntoReactive<SharedString>,
) -> SectionCard<P> {
    SectionCard {
        palette,
        header: view().flex_1().min_w_0().gap_1().child(
            text(title)
                .role(AccessibilityRole::Header)
                .font_weight(FontWeight::SEMIBOLD)
                .text_size(crate::scaled_text(16.))
                .text_color(move || palette().text),
        ),
        trailing: None,
        children: Vec::new(),
        hidden: None,
    }
}

impl<P: Palette> SectionCard<P> {
    pub fn description(mut self, caption: impl IntoReactive<SharedString>) -> Self {
        let p = self.palette;
        self.header = self.header.child(
            text(caption)
                .text_size(crate::scaled_text(13.5))
                .text_color(move || p().muted),
        );
        self
    }
    pub fn trailing(mut self, end: impl IntoElement) -> Self {
        self.trailing = Some(end.into_element());
        self
    }
    pub fn child(mut self, child: impl IntoElement) -> Self {
        self.children.push(child.into_element());
        self
    }
    pub fn hidden_when(mut self, predicate: impl Fn() -> bool + 'static) -> Self {
        self.hidden = Some(Box::new(predicate));
        self
    }
}

impl<P: Palette> IntoElement for SectionCard<P> {
    fn into_element(self) -> AnyElement {
        let p = self.palette;
        let head = view()
            .flex_row()
            .items_center()
            .gap_3()
            .px_5()
            .py_3p5()
            .child(self.header)
            .children(self.trailing);
        let mut card = view()
            .bg(move || p().panel)
            .border_1()
            .border_color(move || p().hairline)
            .rounded_xl()
            .child(head)
            .children(self.children);
        if let Some(pred) = self.hidden {
            card = card.style_when(pred, |s| s.hidden());
        }
        card.into_element()
    }
}

/// Recessed track for a small group of mutually exclusive option buttons.
pub fn option_group<P: Palette>(palette: P) -> View {
    view()
        .flex_row()
        .items_center()
        .gap_1()
        .p_1()
        .rounded_lg()
        .bg(move || palette().inset)
        .border_1()
        .border_color(move || palette().hairline)
}

/// One option inside an [`option_group`] with unified sizing, hover, and selection treatment.
pub fn option_button<P: Palette>(
    palette: P,
    id: &'static str,
    label: &'static str,
    selected: impl Fn() -> bool + Copy + 'static,
    press: impl Fn() + 'static,
) -> impl IntoElement {
    option_button_named(palette, id, label, label, selected, press)
}

/// Like [`option_button`], with a distinct accessible name when multiple groups share short labels.
pub fn option_button_named<P: Palette>(
    palette: P,
    id: &'static str,
    label: &'static str,
    spoken: impl Into<SharedString>,
    selected: impl Fn() -> bool + Copy + 'static,
    press: impl Fn() + 'static,
) -> impl IntoElement {
    let spoken = spoken.into();
    let fill = move || {
        let p = palette();
        if selected() {
            p.primary
        } else {
            p.inset.opacity(0.)
        }
    };
    nsh_base::button()
        .test_id(id)
        .accessibility_label(move || Some(spoken.clone()))
        .selected(selected)
        .h(px(32.))
        .px_3p5()
        .rounded_md()
        .items_center()
        .justify_center()
        .bg(fill)
        .transition_colors()
        .duration(|| motion::duration(motion::INSTANT_MS, reduce_motion()))
        .hover(move |s| {
            s.bg(move || {
                let p = palette();
                if selected() {
                    p.hover(p.primary)
                } else {
                    p.hover(p.inset)
                }
            })
        })
        .active(move |s| {
            s.bg(move || {
                let p = palette();
                if selected() {
                    p.press(p.primary)
                } else {
                    p.press(p.inset)
                }
            })
        })
        .focus_visible(move |s| s.ring(px(2.)).ring_color(move || palette().primary))
        .child(
            text(label)
                .text_size(crate::scaled_text(14.))
                .font_weight(FontWeight::MEDIUM)
                .text_color(move || {
                    let p = palette();
                    if selected() { p.on_primary } else { p.text }
                }),
        )
        .on_press(press)
}

/// Numeric setting with a controlled slider and an aligned, live readout.
/// The host owns the draft. Commit receives the final value even without a drag.
pub fn numeric_row(
    palette: impl Palette,
    label: &'static str,
    range: (f64, f64, f64),
    unit: &'static str,
    value: impl Fn() -> f64 + Copy + 'static,
    change: impl Fn(f64) + Copy + 'static,
) -> impl IntoElement {
    numeric_row_named(palette, label, label, range, unit, value, change)
}

/// Numeric row with a locale-independent automation identifier.
pub fn numeric_row_named(
    palette: impl Palette,
    id: impl Into<SharedString>,
    label: impl Into<SharedString>,
    range: (f64, f64, f64),
    unit: &'static str,
    value: impl Fn() -> f64 + Copy + 'static,
    change: impl Fn(f64) + Copy + 'static,
) -> impl IntoElement {
    let label = label.into();
    let spoken = label.clone();
    let track = crate::slider(
        range,
        value,
        || false,
        move || spoken.clone(),
        change,
        change,
        crate::SliderStyle {
            colors: move || crate::slider_colors(palette()),
            thickness: 6.,
            duration: || motion::duration(motion::FAST_MS, reduce_motion()),
        },
    );
    // The native Adjustable node belongs to the thumb. Expose a named
    // parent so automation can locate it without matching a translated label.
    let field = view()
        .role(AccessibilityRole::Group)
        .test_id(&id.into())
        .flex_row()
        .items_center()
        .gap_3()
        .w(px(300.))
        .child(view().flex_1().min_w_0().child(track))
        .child(
            view().w(px(68.)).items_end().child(
                text(move || format!("{}{unit}", value()))
                    .tabular_nums()
                    .font_weight(FontWeight::MEDIUM)
                    .text_size(crate::scaled_text(15.))
                    .text_color(move || palette().text),
            ),
        );
    setting_row(palette, label, field).divided(true)
}
