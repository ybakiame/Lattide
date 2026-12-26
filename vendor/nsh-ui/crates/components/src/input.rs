//! Token-driven single-line text and search inputs built on `nsh_base::input`.
use crate::Palette;
use nsh_core::prelude::*;
use std::rc::Rc;

type StateFn = Rc<dyn Fn() -> bool>;
type ValueFn = Rc<dyn Fn() -> String>;
type ChangeFn = Rc<dyn Fn(&str)>;

pub struct Input<P> {
    palette: P,
    label: SharedString,
    placeholder: Option<String>,
    test_id: Option<SharedString>,
    value: Option<ValueFn>,
    invalid: StateFn,
    auto_focus: bool,
    auto_correct: bool,
    monospace: bool,
    large: bool,
    width: Option<f32>,
    on_change: Option<ChangeFn>,
    on_submit: Option<ChangeFn>,
}

pub fn input<P: Palette>(palette: P, label: impl Into<SharedString>) -> Input<P> {
    Input {
        palette,
        label: label.into(),
        placeholder: None,
        test_id: None,
        value: None,
        invalid: Rc::new(|| false),
        auto_focus: false,
        auto_correct: true,
        monospace: false,
        large: false,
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
    pub fn placeholder(mut self, text: impl Into<String>) -> Self {
        self.placeholder = Some(text.into());
        self
    }
    pub fn value(mut self, value: impl Fn() -> String + 'static) -> Self {
        self.value = Some(Rc::new(value));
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
        self.large = true;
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
        let label = self.label;
        let invalid = self.invalid;
        let mut el = nsh_base::input()
            .label(move || label.clone())
            .auto_correct(self.auto_correct)
            .bg(move || p().inset)
            .border_1()
            .border_color(move || {
                let pal = p();
                if invalid() { pal.error } else { pal.border }
            })
            .focus(move |s| s.ring(px(2.)).ring_color(move || p().primary))
            .text_color(move || p().text);
        if self.large {
            el = el
                .h(px(48.))
                .px_4()
                .rounded_xl()
                .text_size(crate::scaled_text(16.));
        } else {
            el = el
                .h(px(38.))
                .px_3()
                .rounded_lg()
                .text_size(crate::scaled_text(14.5));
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
        if let Some(placeholder) = self.placeholder {
            el = el.placeholder(placeholder);
        }
        if let Some(value) = self.value {
            el = el.value(move || value());
        }
        if let Some(on_change) = self.on_change {
            el = el.on_change(move |s: &str| on_change(s));
        }
        if let Some(on_submit) = self.on_submit {
            el = el.on_submit(move |s: &str| on_submit(s));
        }
        el
    }
}

impl<P: Palette> IntoElement for Input<P> {
    fn into_element(self) -> AnyElement {
        self.build().into_element()
    }
}
