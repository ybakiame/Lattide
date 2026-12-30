//! Token-driven buttons, sidebar destinations, and interactive card/row surfaces.
use crate::{
    Palette, icon, motion,
    scale::{self, ControlSize},
};
use nsh_core::prelude::*;
use std::rc::Rc;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ButtonVariant {
    #[default]
    Default,
    Primary,
    Danger,
    Ghost,
}

type StateFn = Rc<dyn Fn() -> bool>;
type LabelFn = Rc<dyn Fn() -> SharedString>;
type PressFn = Rc<dyn Fn()>;

pub struct Button<P> {
    palette: P,
    label: LabelFn,
    spoken: Option<LabelFn>,
    variant: ButtonVariant,
    size: ControlSize,
    loading: Option<(StateFn, SharedString)>,
    selected: StateFn,
    disabled: StateFn,
    icon: Option<&'static str>,
    full_width: bool,
    test_id: Option<SharedString>,
    focus_ref: Option<ElementRef>,
    on_press: Option<PressFn>,
}

pub fn button<P: Palette>(palette: P, label: impl Into<SharedString>) -> Button<P> {
    let label = label.into();
    button_fn(palette, move || label.clone())
}

/// Change a command in place without replacing its focus target. Also
/// supplies the accessible name unless overridden with `spoken`.
pub fn button_fn<P: Palette>(palette: P, label: impl Fn() -> SharedString + 'static) -> Button<P> {
    Button {
        palette,
        label: Rc::new(label),
        spoken: None,
        variant: ButtonVariant::Default,
        size: ControlSize::default(),
        loading: None,
        selected: Rc::new(|| false),
        disabled: Rc::new(|| false),
        icon: None,
        full_width: false,
        test_id: None,
        focus_ref: None,
        on_press: None,
    }
}

impl<P> Button<P> {
    pub fn size(mut self, size: ControlSize) -> Self {
        self.size = size;
        self
    }
    /// Block repeated activation while the localized progress label is shown.
    pub fn loading(
        mut self,
        busy: impl Fn() -> bool + 'static,
        label: impl Into<SharedString>,
    ) -> Self {
        self.loading = Some((Rc::new(busy), label.into()));
        self
    }
    pub fn variant(mut self, variant: ButtonVariant) -> Self {
        self.variant = variant;
        self
    }
    pub fn disabled(mut self, disabled: impl Fn() -> bool + 'static) -> Self {
        self.disabled = Rc::new(disabled);
        self
    }
    pub fn selected(mut self, selected: impl Fn() -> bool + 'static) -> Self {
        self.selected = Rc::new(selected);
        self
    }
    pub fn leading_icon(mut self, path: &'static str) -> Self {
        self.icon = Some(path);
        self
    }
    pub fn focus_ref(mut self, reference: ElementRef) -> Self {
        self.focus_ref = Some(reference);
        self
    }
    pub fn full_width(mut self) -> Self {
        self.full_width = true;
        self
    }
    pub fn test_id(mut self, id: impl Into<SharedString>) -> Self {
        self.test_id = Some(id.into());
        self
    }
    pub fn spoken(self, spoken: impl Into<SharedString>) -> Self {
        let spoken = spoken.into();
        self.spoken_fn(move || spoken.clone())
    }
    /// Keep an object-specific accessible name in sync with a changing command.
    pub fn spoken_fn(mut self, spoken: impl Fn() -> SharedString + 'static) -> Self {
        self.spoken = Some(Rc::new(spoken));
        self
    }
    pub fn on_press(mut self, press: impl Fn() + 'static) -> Self {
        self.on_press = Some(Rc::new(press));
        self
    }
}

impl<P: Palette> IntoElement for Button<P> {
    fn into_element(self) -> AnyElement {
        let p = self.palette;
        let variant = self.variant;
        let selected = self.selected;
        let label = self.label;
        let spoken = self.spoken.unwrap_or_else(|| label.clone());

        let sel_fill = selected.clone();
        let fill = move || {
            let pal = p();
            match variant {
                ButtonVariant::Primary => pal.primary,
                ButtonVariant::Danger => pal.tinted(pal.danger),
                ButtonVariant::Ghost => {
                    if sel_fill() {
                        pal.tinted(pal.primary)
                    } else {
                        pal.background.opacity(0.)
                    }
                }
                ButtonVariant::Default => {
                    if sel_fill() {
                        pal.primary
                    } else {
                        crate::chrome::secondary_fill(pal)
                    }
                }
            }
        };

        let sel_hover = selected.clone();
        let hover_fill = move || {
            let pal = p();
            match variant {
                ButtonVariant::Primary => pal.primary_hover(),
                ButtonVariant::Danger => pal.tinted_hover(pal.danger),
                ButtonVariant::Ghost => {
                    if sel_hover() {
                        pal.tinted_hover(pal.primary)
                    } else {
                        pal.hover(pal.background)
                    }
                }
                ButtonVariant::Default => {
                    if sel_hover() {
                        pal.primary_hover()
                    } else {
                        pal.hover(crate::chrome::secondary_fill(pal))
                    }
                }
            }
        };

        let sel_press = selected.clone();
        let press_fill = move || {
            let pal = p();
            match variant {
                ButtonVariant::Primary => pal.primary_press(),
                ButtonVariant::Danger => pal.tinted_hover(pal.danger),
                ButtonVariant::Ghost => {
                    if sel_press() {
                        pal.press(pal.tinted(pal.primary))
                    } else {
                        pal.press(pal.background)
                    }
                }
                ButtonVariant::Default => {
                    if sel_press() {
                        pal.primary_press()
                    } else {
                        pal.press(crate::chrome::secondary_fill(pal))
                    }
                }
            }
        };

        let sel_border = selected.clone();
        let border = move || {
            let pal = p();
            match variant {
                ButtonVariant::Primary => pal.primary,
                ButtonVariant::Danger => pal.danger.opacity(crate::tint::REST),
                ButtonVariant::Ghost => pal.background.opacity(0.),
                ButtonVariant::Default => {
                    if sel_border() {
                        pal.primary
                    } else {
                        match scale::style() {
                            scale::VisualStyle::Standard => pal.hairline,
                            scale::VisualStyle::Soft => pal.hairline.opacity(0.),
                            scale::VisualStyle::Minimal => pal.border,
                        }
                    }
                }
            }
        };

        let size = self.size;
        let loading = self
            .loading
            .map(|(active, label)| computed(move || active().then(|| label.clone())));
        let progress = move || loading.and_then(|state| state.get());
        let disabled = self.disabled;
        let blocked = move || disabled() || progress().is_some();
        let muted = blocked.clone();
        let sel_ink = selected.clone();
        let ink = move || {
            let pal = p();
            if muted() {
                return pal.muted;
            }
            match variant {
                ButtonVariant::Primary => pal.on_primary,
                ButtonVariant::Danger => pal.danger,
                ButtonVariant::Ghost => {
                    if sel_ink() {
                        pal.text
                    } else {
                        pal.muted
                    }
                }
                ButtonVariant::Default => {
                    if sel_ink() {
                        pal.on_primary
                    } else {
                        pal.text
                    }
                }
            }
        };

        let sel_aria = selected.clone();
        let mut el = nsh_base::button()
            .disabled(blocked)
            .busy(move || progress().is_some())
            .accessibility_label(move || Some(progress().unwrap_or_else(|| spoken())))
            .selected(move || sel_aria())
            .flex_row()
            .items_center()
            .justify_center()
            .gap(px(scale::space::SM))
            .h(move || size.height())
            .px(move || px(size.padding()))
            .rounded(move || size.radius())
            .border(px(scale::LINE))
            .border_color(border)
            .bg(fill)
            .transition_colors()
            .ease_out()
            .duration(|| motion::duration(motion::INSTANT_MS, reduce_motion()))
            .hover(move |s| s.bg(hover_fill))
            .active(move |s| {
                let pressed = s
                    .bg(press_fill)
                    .duration(|| motion::duration(motion::PRESS_MS, reduce_motion()));
                if variant == ButtonVariant::Danger {
                    pressed.border_color(move || p().danger)
                } else {
                    pressed
                }
            })
            .focus_visible(move |s| {
                let ring = crate::chrome::focus_ring(s, p);
                if variant == ButtonVariant::Danger {
                    ring.ring_color(move || p().danger)
                } else {
                    ring
                }
            })
            .disabled_style(move |s| {
                if variant == ButtonVariant::Ghost {
                    s.bg(move || p().background.opacity(0.))
                        .opacity(scale::DISABLED)
                } else {
                    s.bg(move || p().inset).border_color(move || p().hairline)
                }
            });
        if self.full_width {
            el = el.w_full();
        }
        if let Some(reference) = self.focus_ref {
            el = el.element_ref(&reference);
        }
        if let Some(id) = self.test_id {
            el = el.test_id(&id);
        }
        if let Some(path) = self.icon {
            let icon_ink = ink.clone();
            el = el.child(
                view()
                    .text_color(icon_ink)
                    .child(icon::glyph(path, size.icon())),
            );
        }
        el = el.child(
            text(move || progress().unwrap_or_else(|| label()))
                .text_size(crate::scaled_text(size.font()))
                .line_height(size.typography().line_height())
                .font_weight(if variant == ButtonVariant::Ghost {
                    FontWeight::NORMAL
                } else {
                    FontWeight::MEDIUM
                })
                .text_color(ink),
        );
        if let Some(press) = self.on_press {
            el = el.on_press(move || press());
        }
        el.into_element()
    }
}

/// Sidebar navigation destination with leading outline icon and active tint.
pub fn nav_button<P: Palette>(
    palette: P,
    label: &'static str,
    glyph_path: &'static str,
    selected: impl Fn() -> bool + Copy + 'static,
    press: impl Fn() + 'static,
) -> impl IntoElement {
    nav_button_named(palette, label, label, glyph_path, selected, press)
}

/// Give the navigation item a stable automation id independent of its localized label.
pub fn nav_button_named<P: Palette>(
    palette: P,
    id: &'static str,
    label: impl IntoReactive<SharedString>,
    glyph_path: &'static str,
    selected: impl Fn() -> bool + Copy + 'static,
    press: impl Fn() + 'static,
) -> nsh_base::ButtonElement {
    let label = label.into_reactive();
    let fill = move || {
        let p = palette();
        if selected() {
            p.tinted(p.primary)
        } else {
            p.sidebar.opacity(0.)
        }
    };
    nsh_base::button()
        .test_id(id)
        .accessibility_label(label.clone().map(Some))
        .selected(selected)
        .w_full()
        .h(|| px(ControlSize::Regular.height_points() + scale::space::XS))
        .px(|| px(ControlSize::Regular.padding()))
        .rounded(|| ControlSize::Regular.radius())
        .flex_row()
        .items_center()
        .gap_3()
        .bg(fill)
        .transition_colors()
        .ease_out()
        .duration(|| motion::duration(motion::INSTANT_MS, reduce_motion()))
        .hover(move |s| {
            s.bg(move || {
                let p = palette();
                if selected() {
                    p.tinted(p.primary)
                } else {
                    p.hover(p.sidebar)
                }
            })
        })
        .active(move |s| s.bg(move || palette().press(fill())))
        .focus_visible(move |s| {
            s.ring(px(scale::RING))
                .ring_color(move || palette().primary)
        })
        .child(when(selected, move || {
            dynamic(move || crate::appearance::navigation_mark(scale::style(), palette().primary))
        }))
        .child(
            view()
                .text_color(move || {
                    let p = palette();
                    if selected() { p.primary } else { p.muted }
                })
                .child(icon::glyph(glyph_path, scale::NAV_ICON)),
        )
        .child(
            scale::Type::Emphasis
                .apply(label)
                .min_w_0()
                .flex_1()
                .truncate()
                .text_color(move || {
                    let p = palette();
                    if selected() { p.text } else { p.muted }
                }),
        )
        .on_press(press)
}

type ColorFn = Rc<dyn Fn() -> AdaptiveColor>;
type WidthFn = Rc<dyn Fn() -> f32>;

/// Semantic interactive container for rich cards, quick tiles, and selectable rows.
pub struct SurfaceButton<P> {
    palette: P,
    test_id: Option<SharedString>,
    spoken: Option<LabelFn>,
    hint: Option<LabelFn>,
    selected: StateFn,
    fill: Option<ColorFn>,
    border: Option<ColorFn>,
    border_width: Option<WidthFn>,
    height: Option<f32>,
    radius: Option<f32>,
    px: Option<f32>,
    size: Option<ControlSize>,
    py: f32,
    gap: f32,
    row: bool,
    justify_between: bool,
    flex_1: bool,
    focus_ref: Option<ElementRef>,
    on_press: Option<PressFn>,
    children: Vec<AnyElement>,
}

pub fn surface_button<P: Palette>(palette: P) -> SurfaceButton<P> {
    SurfaceButton {
        palette,
        test_id: None,
        spoken: None,
        hint: None,
        selected: Rc::new(|| false),
        fill: None,
        border: None,
        border_width: None,
        height: None,
        radius: None,
        px: None,
        size: None,
        py: 0.,
        gap: scale::space::MD,
        row: true,
        justify_between: false,
        flex_1: false,
        focus_ref: None,
        on_press: None,
        children: Vec::new(),
    }
}

impl<P> SurfaceButton<P> {
    pub fn test_id(mut self, id: impl Into<SharedString>) -> Self {
        self.test_id = Some(id.into());
        self
    }
    pub fn spoken(mut self, spoken: impl Fn() -> SharedString + 'static) -> Self {
        self.spoken = Some(Rc::new(spoken));
        self
    }
    pub(crate) fn hint(mut self, hint: impl Fn() -> SharedString + 'static) -> Self {
        self.hint = Some(Rc::new(hint));
        self
    }
    pub fn selected(mut self, selected: impl Fn() -> bool + 'static) -> Self {
        self.selected = Rc::new(selected);
        self
    }
    pub fn fill(mut self, fill: impl Fn() -> AdaptiveColor + 'static) -> Self {
        self.fill = Some(Rc::new(fill));
        self
    }
    pub fn border_color(mut self, color: impl Fn() -> AdaptiveColor + 'static) -> Self {
        self.border = Some(Rc::new(color));
        self
    }
    pub fn border_width(mut self, width: impl Fn() -> f32 + 'static) -> Self {
        self.border_width = Some(Rc::new(width));
        self
    }
    /// Use the same live height and padding as the surrounding form controls.
    pub fn control_size(mut self, size: ControlSize) -> Self {
        self.height = None;
        self.px = None;
        self.size = Some(size);
        self
    }
    pub fn height(mut self, height: f32) -> Self {
        self.height = Some(height);
        self
    }
    pub fn radius(mut self, radius: f32) -> Self {
        self.radius = Some(radius);
        self
    }
    pub fn padding(mut self, horizontal: f32, vertical: f32) -> Self {
        self.px = Some(horizontal);
        self.py = vertical;
        self
    }
    pub fn gap(mut self, gap: f32) -> Self {
        self.gap = gap;
        self
    }
    pub fn column(mut self) -> Self {
        self.row = false;
        self
    }
    pub fn justify_between(mut self) -> Self {
        self.justify_between = true;
        self
    }
    pub fn focus_ref(mut self, reference: ElementRef) -> Self {
        self.focus_ref = Some(reference);
        self
    }
    pub fn flex_1(mut self) -> Self {
        self.flex_1 = true;
        self
    }
    pub fn on_press(mut self, press: impl Fn() + 'static) -> Self {
        self.on_press = Some(Rc::new(press));
        self
    }
    pub fn child(mut self, child: impl IntoElement) -> Self {
        self.children.push(child.into_element());
        self
    }
}

impl<P: Palette> IntoElement for SurfaceButton<P> {
    fn into_element(self) -> AnyElement {
        let p = self.palette;
        let selected = self.selected;
        let fill_fn: ColorFn = self.fill.unwrap_or_else(|| Rc::new(move || p().panel));
        let hover_src = fill_fn.clone();
        let press_src = fill_fn.clone();
        let border_fn: ColorFn = self.border.unwrap_or_else(|| Rc::new(move || p().hairline));

        let mut el = nsh_base::button()
            .selected(move || selected())
            .rounded(move || px(self.radius.unwrap_or_else(scale::radius)))
            .px(move || {
                px(self
                    .px
                    .unwrap_or_else(|| self.size.map_or(scale::space::LG, ControlSize::padding)))
            })
            .py(px(self.py))
            .gap(px(self.gap))
            .bg(move || fill_fn())
            .border_color(move || border_fn())
            .transition_colors()
            .ease_out()
            .duration(|| motion::duration(motion::INSTANT_MS, reduce_motion()))
            .hover(move |s| s.bg(move || p().hover(hover_src())))
            .active(move |s| s.bg(move || p().press(press_src())))
            .focus_visible(move |s| crate::chrome::focus_ring(s, p));
        if let Some(width) = self.border_width {
            el = el.border(move || px(width()));
        } else {
            el = el.border_1();
        }
        if self.row {
            el = el.flex_row().items_center();
            if self.justify_between {
                el = el.justify_between();
            }
        }
        if self.flex_1 {
            el = el.flex_1().min_w_0();
        }
        if let Some(h) = self.height {
            el = el.h(px(h));
        } else if let Some(size) = self.size {
            el = el.h(move || size.height());
        }
        if let Some(reference) = self.focus_ref {
            el = el.element_ref(&reference);
        }
        if let Some(id) = self.test_id {
            el = el.test_id(&id);
        }
        if let Some(spoken) = self.spoken {
            el = el.accessibility_label(move || Some(spoken()));
        }
        if let Some(hint) = self.hint {
            el = el.tooltip(crate::chrome::text_hint(p, move || hint()));
        }
        if let Some(press) = self.on_press {
            el = el.on_press(move || press());
        }
        el.children(self.children).into_element()
    }
}
