//! Anchored surfaces. Capture the owner key in the native open-change
//! callback. NSH owns placement, focus return and nested dismissal.
use crate::{
    Palette, chrome,
    scale::{self, ControlSize, Type, space},
};
pub use nsh_base::{MenuEvent, OpenChangeReason, PopoverEvent, SubmenuEvent, TooltipEvent};
use nsh_core::{element::StyleRefinement, prelude::*};

/// Window-local constraints in logical points, after host insets. The
/// native popup still flips and clamps against the root view.
#[derive(Clone, Copy, Default)]
pub struct Anchor {
    available: Option<Size<Points>>,
}

impl Anchor {
    pub fn available(mut self, area: Size<Points>) -> Self {
        self.available = Some(area);
        self
    }

    fn surface(self, s: StyleRefinement, p: impl Palette, pad: f32) -> StyleRefinement {
        let mut s = chrome::popup_surface(s.p(px(pad)), p, || ControlSize::Regular.radius());
        if let Some(area) = self.available {
            s = s.max_w(area.width).max_h(area.height);
        }
        s
    }

    /// Use a focusable trigger and `command` children, optionally nested.
    pub fn menu(self, p: impl Palette) -> nsh_base::MenuElement {
        let min = self
            .available
            .map_or(scale::MENU_MIN, |a| a.width.0.min(scale::MENU_MIN));
        nsh_base::menu()
            .offset(px(space::XS))
            .margin(px(space::SM))
            .popup_style(move |s| self.surface(s.min_w(px(min)), p, space::XS))
    }

    /// Interactive content. Use on_open to focus the first field if needed.
    pub fn popover(self, p: impl Palette) -> nsh_base::PopoverElement {
        nsh_base::popover()
            .offset(px(space::XS))
            .margin(px(space::SM))
            .popup_style(move |s| self.surface(s, p, space::MD))
    }

    /// Attach to the trigger with `.tooltip(...)`. No focusable children.
    pub fn tooltip(
        self,
        p: impl Palette,
        label: impl IntoReactive<SharedString>,
    ) -> nsh_base::TooltipElement {
        let width = self
            .available
            .map_or(scale::FIELD, |a| a.width.0.min(scale::FIELD));
        nsh_base::tooltip()
            .offset(px(space::XS))
            .margin(px(space::SM))
            .max_w(px(width))
            .px(px(space::SM))
            .py(px(space::XS))
            .rounded(|| ControlSize::Compact.radius())
            .bg(move || p().text)
            .text_color(move || p().background)
            .child(Type::Supporting.apply(label))
    }
}

/// The parent supplies styling and owns the submenu's focus stack.
pub fn submenu(
    p: impl Palette,
    id: &'static str,
    label: impl IntoReactive<SharedString>,
) -> nsh_base::SubmenuElement {
    nsh_base::submenu().offset(px(space::XS)).trigger(
        command(p, label, || {})
            .test_id(id)
            .flex_row()
            .items_center()
            .justify_between()
            .gap_2()
            .child(crate::icon::glyph(
                crate::icon::icons::CHEVRON_RIGHT,
                ControlSize::Compact.icon(),
            )),
    )
}
/// A localized command in a menu. The caller owns eligibility and scope.
pub fn command(
    p: impl Palette,
    label: impl IntoReactive<SharedString>,
    action: impl Fn() + 'static,
) -> nsh_base::MenuItemElement {
    nsh_base::menu_item()
        .min_h(|| ControlSize::Regular.height())
        .px(|| px(ControlSize::Regular.padding()))
        .justify_center()
        .rounded(|| ControlSize::Compact.radius())
        .text_color(move || p().text)
        .focus(move |s| s.bg(move || p().tinted(p().primary)))
        .hover(move |s| s.bg(move || p().tinted(p().primary)))
        .active(move |s| s.bg(move || p().press(p().raised)))
        .disabled_style(|s| s.opacity(scale::DISABLED))
        .on_select(action)
        .child(Type::Body.apply(label).min_w_0().flex_shrink(1.))
}

/// A text trigger supplied to a native menu or popover. The surface
/// supplies the button role, keyboard activation and expanded state.
pub fn trigger(p: impl Palette, id: &'static str, title: &'static str) -> nsh_core::element::View {
    view()
        .test_id(id)
        .label(title)
        .px(scale::gap)
        .h(|| ControlSize::Regular.height())
        .items_center()
        .justify_center()
        .rounded(|| ControlSize::Regular.radius())
        .bg(move || p().panel)
        .border_1()
        .border_color(move || p().border)
        .hover(move |s| s.bg(move || p().hover(p().panel)))
        .active(move |s| s.bg(move || p().press(p().panel)))
        .focus_visible(move |s| chrome::focus_ring(s, p))
        .child(Type::Emphasis.apply(title))
}
