//! Settings with a separately focusable control. Give the control its own accessible name.
use crate::{
    Palette, chrome, motion,
    scale::{self, ControlSize, Type, space},
};
use nsh_core::{element::View, prelude::*};

pub struct SettingRow<P> {
    palette: P,
    labels: View,
    control: AnyElement,
    divided: bool,
    indented: bool,
    stack: bool,
    control_width: Option<f32>,
    flush: bool,
}

pub fn setting_row<P: Palette>(
    palette: P,
    label: impl IntoReactive<SharedString>,
    control: impl IntoElement,
) -> SettingRow<P> {
    SettingRow {
        palette,
        labels: view().min_w_0().gap(px(space::XS)).items_start().child(
            Type::Emphasis
                .apply(label)
                .text_color(move || palette().text),
        ),
        control: control.into_element(),
        divided: false,
        indented: false,
        stack: false,
        control_width: None,
        flush: false,
    }
}

impl<P: Palette> SettingRow<P> {
    pub fn help(mut self, caption: impl IntoReactive<SharedString>) -> Self {
        let p = self.palette;
        self.labels = self.labels.child(
            Type::Supporting
                .apply(caption)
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
    /// Let a wide control use the full line below its label on narrow windows.
    /// Leave this off for switches and other short trailing controls.
    pub fn stack_when_narrow(mut self) -> Self {
        self.stack = true;
        self
    }
    pub(crate) fn field_width(mut self, width: f32) -> Self {
        self.control_width = Some(width);
        self.stack_when_narrow()
    }
    /// Align unboxed rows with the surrounding section heading.
    pub fn flush(mut self) -> Self {
        self.flush = true;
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
        let width = self.stack.then(|| signal(0.));
        let stacked = move || width.is_some_and(|w| scale::stack_field(w.get()));
        let mut row = view()
            .flex_row()
            .gap(scale::field_gap)
            .items_center()
            .py(scale::gap);
        if let Some(w) = width {
            row = row.on_layout(move |b: &Bounds<Points>| w.set(b.size.width.0));
        }
        if !self.flush {
            row = row.px(scale::field_gap);
        }
        if self.divided {
            row = row.border_t_1().border_color(move || p().hairline);
        }
        if self.indented {
            row = row.pl_7().child(chrome::hairline_v(p));
        }
        let mut control = view().flex_shrink_0().child(self.control);
        if let Some(width) = self.control_width {
            control = control.style_when(move || !stacked(), |s| s.w(px(width)));
        }
        row.style_when(stacked, |s| s.flex_col().items_stretch().gap(px(space::SM)))
            .child(self.labels.style_when(move || !stacked(), |s| s.flex_1()))
            .child(control)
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
            Type::Section
                .apply(title)
                .role(AccessibilityRole::Header)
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
            Type::Supporting
                .apply(caption)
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
            .px(scale::field_gap)
            .py(scale::gap)
            .child(self.header)
            .children(self.trailing);
        let mut card = view()
            .bg(move || p().panel)
            .border_1()
            .border_color(move || p().hairline)
            .rounded(scale::container_radius)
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
        .gap(px(scale::SEGMENT_INSET))
        .p(px(scale::SEGMENT_INSET))
        .rounded(|| ControlSize::Regular.radius())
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
        .h(|| px(ControlSize::Regular.height_points() - 2. * (scale::SEGMENT_INSET + scale::LINE)))
        .px(|| px(ControlSize::Regular.padding()))
        .rounded(|| ControlSize::Compact.radius())
        .items_center()
        .justify_center()
        .bg(fill)
        .transition_colors()
        .duration(|| motion::duration(motion::INSTANT_MS, reduce_motion()))
        .hover(move |s| {
            s.bg(move || {
                let p = palette();
                if selected() {
                    p.primary_hover()
                } else {
                    p.hover(p.inset)
                }
            })
        })
        .active(move |s| {
            s.bg(move || {
                let p = palette();
                if selected() {
                    p.primary_press()
                } else {
                    p.press(p.inset)
                }
            })
        })
        .focus_visible(move |s| {
            s.ring(px(scale::RING))
                .ring_color(move || palette().primary)
        })
        .child(Type::Emphasis.apply(label).text_color(move || {
            let p = palette();
            if selected() { p.on_primary } else { p.text }
        }))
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
    let field = NumericField::new(id, label.clone(), range, unit).render(palette, value, change);
    setting_row(palette, label, field)
        .field_width(scale::SLIDER_FIELD)
        .divided(true)
}

/// A full-width slider with a right-aligned readout. Use under an existing
/// setting name, e.g. when a switch enables an override. Supply a spoken
/// label and keep the leading space for separated units such as " ms".
pub struct NumericField {
    id: SharedString,
    label: SharedString,
    range: (f64, f64, f64),
    unit: &'static str,
    disabled: Box<dyn Fn() -> bool>,
    revision: Box<dyn Fn() -> u64>,
    cancel: Box<dyn Fn()>,
}

impl NumericField {
    pub fn new(
        id: impl Into<SharedString>,
        label: impl Into<SharedString>,
        range: (f64, f64, f64),
        unit: &'static str,
    ) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            range,
            unit,
            disabled: Box::new(|| false),
            revision: Box::new(|| 0),
            cancel: Box::new(|| {}),
        }
    }

    /// Suspend input without hiding the current value or its unit.
    pub fn disabled(mut self, disabled: impl Fn() -> bool + 'static) -> Self {
        self.disabled = Box::new(disabled);
        self
    }

    /// Change this token when the owner is revoked or replaced. Ordinary
    /// value updates must leave it alone.
    pub fn reset_on(mut self, revision: impl Fn() -> u64 + 'static) -> Self {
        self.revision = Box::new(revision);
        self
    }

    /// Discard local preview effects on Escape, disable or owner reset.
    pub fn on_cancel(mut self, cancel: impl Fn() + 'static) -> Self {
        self.cancel = Box::new(cancel);
        self
    }

    /// Continuous editing, e.g. a local settings draft.
    pub fn render(
        self,
        palette: impl Palette,
        value: impl Fn() -> f64 + Copy + 'static,
        change: impl Fn(f64) + Copy + 'static,
    ) -> View {
        self.render_committed(palette, value, change, |_| {})
    }

    /// The readout follows the gesture. Only the end of a changed gesture
    /// requests a write. The host owns the accepted value, including rejection.
    pub fn render_committed(
        self,
        palette: impl Palette,
        value: impl Fn() -> f64 + Copy + 'static,
        preview: impl Fn(f64) + 'static,
        commit: impl Fn(f64) + 'static,
    ) -> View {
        let Self {
            id,
            label: spoken,
            range,
            unit,
            disabled,
            revision,
            cancel,
        } = self;
        let disabled = computed(disabled);
        let revision = computed(revision);
        let owner = signal(revision.get_untracked());
        let draft = signal(None::<f64>);
        let shown = move || draft.get().unwrap_or_else(value);
        // Suspend the native responder as well so a later move/release
        // cannot revive a cancelled gesture.
        let resetting = signal(false);
        let blocked = move || disabled.get() || resetting.get() || owner.get() != revision.get();
        let cancel = std::rc::Rc::new(move || {
            resetting.set(true);
            after_answer(move || resetting.set(false));
            if draft.get_untracked().is_some() {
                draft.set(None);
                cancel();
            }
        });
        let invalidate = cancel.clone();
        effect(move || {
            let token = revision.get();
            if disabled.get() || token != owner.get_untracked() {
                untracked(|| invalidate());
                owner.set(token);
            }
        });
        let editing = computed(move || draft.with(Option::is_some));
        effect(move || {
            if editing.get() {
                let cancel = cancel.clone();
                on_key_with(
                    "escape",
                    KeyOptions {
                        when: nsh_core::keymap::When::Always,
                        for_focus: true,
                        ..Default::default()
                    },
                    move |_| cancel(),
                );
            }
        });
        let track = crate::slider(
            range,
            shown,
            blocked,
            move || spoken.clone(),
            move |v| {
                if !blocked() {
                    draft.set(Some(v));
                    preview(v);
                }
            },
            move |v| {
                if !blocked() && draft.get_untracked().is_some() {
                    draft.set(None);
                    commit(v);
                }
            },
            crate::SliderStyle {
                colors: move || crate::slider_colors(palette()),
                thickness: 6.,
                duration: || motion::INSTANT_MS,
            },
        );
        let mut readout = view()
            .flex_row()
            .items_center()
            .justify_end()
            .flex_shrink_0()
            .min_w(crate::scaled_text(scale::READOUT))
            .child(
                Type::Data
                    .apply(move || shown().to_string())
                    .text_color(move || {
                        if disabled.get() {
                            palette().muted
                        } else {
                            palette().text
                        }
                    }),
            );
        if !unit.trim().is_empty() {
            if unit.starts_with(char::is_whitespace) {
                readout = readout.gap(px(space::XS));
            }
            readout = readout.child(
                Type::Supporting
                    .apply(unit.trim())
                    .text_color(move || palette().muted),
            );
        }
        // The native Adjustable node belongs to the thumb. Give its group a stable ID.
        view()
            .role(AccessibilityRole::Group)
            .test_id(&id)
            .accessibility_description(move || format!("{}{unit}", shown()))
            .flex_row()
            .items_center()
            .gap(scale::gap)
            .child(view().flex_1().min_w_0().child(track))
            .child(readout)
    }
}
