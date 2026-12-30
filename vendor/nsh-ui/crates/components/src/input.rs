//! Token-driven text inputs built on `nsh_base::input`.
use crate::{
    Palette, chrome, motion,
    scale::{self, ControlSize},
};
use nsh_core::prelude::*;
use std::rc::Rc;

type StateFn = Rc<dyn Fn() -> bool>;
type ValueFn = Rc<dyn Fn() -> String>;
type ChangeFn = Rc<dyn Fn(&str)>;

pub struct Input<P> {
    palette: P,
    label: Reactive<SharedString>,
    placeholder: Option<Reactive<SharedString>>,
    masked: Option<Reactive<bool>>,
    max_length: Option<u32>,
    lines: u8,
    test_id: Option<SharedString>,
    value: Option<ValueFn>,
    focus_ref: Option<ElementRef>,
    invalid: StateFn,
    description: Option<Box<dyn Fn() -> SharedString>>,
    auto_focus: bool,
    select_on_focus: bool,
    auto_correct: bool,
    monospace: bool,
    size: ControlSize,
    disabled: StateFn,
    width: Option<f32>,
    on_change: Option<ChangeFn>,
    on_submit: Option<ChangeFn>,
}

pub fn input<P: Palette>(palette: P, label: impl IntoReactive<SharedString>) -> Input<P> {
    Input {
        palette,
        label: label.into_reactive(),
        masked: None,
        max_length: None,
        lines: 1,
        placeholder: None,
        test_id: None,
        value: None,
        focus_ref: None,
        invalid: Rc::new(|| false),
        description: None,
        auto_focus: false,
        select_on_focus: false,
        auto_correct: true,
        monospace: false,
        size: ControlSize::default(),
        disabled: Rc::new(|| false),
        width: None,
        on_change: None,
        on_submit: None,
    }
}

impl<P> Input<P> {
    pub fn test_id(mut self, id: impl Into<SharedString>) -> Self {
        self.test_id = Some(id.into());
        self
    }
    pub fn focus_ref(mut self, reference: ElementRef) -> Self {
        self.focus_ref = Some(reference);
        self
    }
    pub fn placeholder(mut self, text: impl IntoReactive<SharedString>) -> Self {
        self.placeholder = Some(text.into_reactive());
        self
    }
    /// Native secure entry. Use masked for a host-controlled reveal button.
    pub fn password(self) -> Self {
        self.masked(true)
    }
    pub fn masked(mut self, masked: impl IntoReactive<bool>) -> Self {
        self.masked = Some(masked.into_reactive());
        self
    }
    pub fn max_length(mut self, limit: u32) -> Self {
        self.max_length = Some(limit);
        self
    }
    /// Reserve at least two rows. Return inserts a newline.
    pub fn multiline(mut self, lines: u8) -> Self {
        self.lines = lines.max(2);
        self
    }
    pub fn value(mut self, value: impl Fn() -> String + 'static) -> Self {
        self.value = Some(Rc::new(value));
        self
    }
    /// Mirror the visible help or validation message for assistive technology.
    pub fn description(mut self, description: impl Fn() -> SharedString + 'static) -> Self {
        self.description = Some(Box::new(description));
        self
    }
    pub fn invalid(mut self, invalid: impl Fn() -> bool + 'static) -> Self {
        self.invalid = Rc::new(invalid);
        self
    }
    pub fn auto_focus(mut self, enabled: bool) -> Self {
        self.auto_focus = enabled;
        self
    }
    /// Opt in for short fields where replacing the full value is the usual edit.
    pub fn select_on_focus(mut self, enabled: bool) -> Self {
        self.select_on_focus = enabled;
        self
    }
    /// Disable spelling corrections for literal values such as process names.
    pub fn auto_correct(mut self, enabled: bool) -> Self {
        self.auto_correct = enabled;
        self
    }
    pub fn monospace(mut self) -> Self {
        self.monospace = true;
        self
    }
    pub fn large(mut self) -> Self {
        self.size = ControlSize::Large;
        self
    }
    pub fn size(mut self, size: ControlSize) -> Self {
        self.size = size;
        self
    }
    pub fn disabled(mut self, disabled: impl Fn() -> bool + 'static) -> Self {
        self.disabled = Rc::new(disabled);
        self
    }
    pub fn width(mut self, width: f32) -> Self {
        self.width = Some(width);
        self
    }
    pub fn on_change(mut self, f: impl Fn(&str) + 'static) -> Self {
        self.on_change = Some(Rc::new(f));
        self
    }
    pub fn on_submit(mut self, f: impl Fn(&str) + 'static) -> Self {
        self.on_submit = Some(Rc::new(f));
        self
    }
}

impl<P: Palette> Input<P> {
    pub(crate) fn build(self) -> nsh_base::Input {
        let p = self.palette;
        let lines = self.lines;
        let invalid = self.invalid;
        let size = self.size;
        let disabled = self.disabled;
        let invalid = computed(move || invalid());
        let blocked = computed(move || disabled());
        let edge = move || {
            if invalid.get() {
                p().error
            } else {
                p().primary
            }
        };
        let mut el = nsh_base::input()
            .disabled(move || blocked.get())
            .accessibility_state(move || nsh_core::AccessibilityState {
                invalid: invalid.get(),
                ..Default::default()
            })
            .label(self.label)
            .multiline(lines > 1)
            .auto_correct(self.masked.is_none() && self.auto_correct)
            .placeholder_color(move || nsh_core::element::color(p().muted))
            .caret_color(move || nsh_core::element::color(edge()))
            .select_text_on_focus(self.select_on_focus)
            .bg(move || chrome::field_fill(p()))
            .border(px(scale::LINE))
            .border_color(move || {
                let pal = p();
                if invalid.get() { pal.error } else { pal.border }
            })
            .transition_colors()
            .ease_out()
            .duration(|| motion::duration(motion::INSTANT_MS, reduce_motion()))
            .text_color(move || p().text)
            .hover(move |s| s.border_color(edge))
            .active(move |s| s.bg(move || p().press(chrome::field_fill(p()))))
            .focus(move |s| chrome::field_focus(s, edge).bg(move || p().raised))
            .disabled_style(move |s| chrome::disabled_field(s, p))
            .h(move || size.input_height(lines))
            .px(move || px(size.padding()))
            .rounded(move || size.radius())
            .text_size(crate::scaled_text(size.font()));
        if lines > 1 {
            el = el.py(px(scale::space::SM));
        }
        if let Some(masked) = self.masked {
            el = el.masked(masked);
        }
        if let Some(limit) = self.max_length {
            el = el.max_length(limit);
        }
        if let Some(description) = self.description {
            el = el.accessibility_description(description);
        }
        if self.monospace {
            el = el.font_family("monospace");
        }
        if self.auto_focus {
            el = el.auto_focus(true);
        }
        if let Some(width) = self.width {
            el = el.w(px(width));
        }
        if let Some(id) = self.test_id {
            el = el.test_id(&id);
        }
        if let Some(reference) = self.focus_ref {
            el = el.element_ref(&reference);
        }
        if let Some(placeholder) = self.placeholder {
            el = el.placeholder(placeholder.map(|v| v.to_string()));
        }
        if let Some(value) = self.value {
            el = el.value(move || value());
        }
        if let Some(on_change) = self.on_change {
            el = el.on_change(move |s: &str| on_change(s));
        }
        if let Some(on_submit) = self.on_submit {
            el = el.on_submit(move |s: &str| {
                if !blocked.get() && !invalid.get() {
                    on_submit(s);
                }
            });
        }
        el
    }
}

impl<P: Palette> IntoElement for Input<P> {
    fn into_element(self) -> AnyElement {
        self.build().into_element()
    }
}
