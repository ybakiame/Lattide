//! Shared desktop surfaces and compact semantic tabs.
use crate::{
    Selection, SurfacePalette, motion,
    scale::{self, ControlSize, Type, VisualStyle, space},
    segment,
};
use nsh_base::{TabElement, TabsElement, tab, tabs};
use nsh_core::{element::StyleRefinement, prelude::*};

/// Share field surfaces across free text, select triggers and color controls.
pub(crate) fn field_fill(p: SurfacePalette) -> AdaptiveColor {
    match scale::style() {
        VisualStyle::Standard => p.inset,
        VisualStyle::Soft => p.inset.opacity(0.72),
        VisualStyle::Minimal => p.raised,
    }
}

/// Separate the keyboard outline from filled buttons and small controls.
pub(crate) fn focus_ring(style: StyleRefinement, p: impl crate::Palette) -> StyleRefinement {
    style
        .ring(px(scale::RING))
        .ring_offset(px(scale::RING))
        .ring_offset_color(move || p().background)
        .ring_color(move || p().primary)
}

/// The field's existing border supplies the inner half of its focus outline.
pub(crate) fn field_focus(
    style: StyleRefinement,
    color: impl Fn() -> AdaptiveColor + Copy + 'static,
) -> StyleRefinement {
    style
        .border_color(color)
        .ring(px(scale::RING - scale::LINE))
        .ring_color(color)
}

pub(crate) fn disabled_field(style: StyleRefinement, p: impl crate::Palette) -> StyleRefinement {
    style
        .bg(move || p().background)
        .border_color(move || p().hairline)
        .text_color(move || p().muted)
        .ring(px(0.))
}

pub(crate) fn secondary_fill(p: SurfacePalette) -> AdaptiveColor {
    match scale::style() {
        VisualStyle::Standard => p.inset,
        VisualStyle::Soft => p.tinted(p.primary),
        VisualStyle::Minimal => p.panel,
    }
}

fn raised(
    style: StyleRefinement,
    palette: impl Fn() -> SurfacePalette + Copy + 'static,
    radius: impl Fn() -> Length + 'static,
) -> StyleRefinement {
    style
        .bg(move || palette().raised)
        .border(px(scale::LINE))
        .border_color(move || {
            let p = palette();
            match scale::style() {
                VisualStyle::Standard => p.hairline,
                VisualStyle::Soft => p.hairline.opacity(0.55),
                VisualStyle::Minimal => p.border,
            }
        })
        .rounded(radius)
}

pub fn popup_surface(
    style: StyleRefinement,
    palette: impl Fn() -> SurfacePalette + Copy + 'static,
    radius: impl Fn() -> Length + 'static,
) -> StyleRefinement {
    raised(style, palette, radius).style_with(|s| match scale::style() {
        VisualStyle::Standard => s.shadow_lg(),
        VisualStyle::Soft => s.shadow_md(),
        VisualStyle::Minimal => s.shadow_sm(),
    })
}

pub fn dialog_surface(
    style: StyleRefinement,
    palette: impl Fn() -> SurfacePalette + Copy + 'static,
    radius: impl Fn() -> Length + 'static,
) -> StyleRefinement {
    raised(style, palette, radius).style_with(|s| match scale::style() {
        VisualStyle::Standard => s.shadow_xl(),
        VisualStyle::Soft => s.shadow_lg(),
        VisualStyle::Minimal => s.shadow_none(),
    })
}

pub(crate) fn text_hint(
    p: impl crate::Palette,
    hint: impl IntoReactive<SharedString>,
) -> nsh_base::TooltipElement {
    nsh_base::tooltip()
        .margin(px(space::SM))
        .offset(px(space::XS))
        .max_w(|| px((window().width.0 - space::XL).clamp(0., scale::DIALOG)))
        .child(
            view()
                .px(px(space::MD))
                .py(px(space::SM))
                .rounded(|| ControlSize::Regular.radius())
                .border(px(scale::LINE))
                .border_color(move || p().border)
                .bg(move || p().raised)
                .child(Type::Body.apply(hint).text_color(move || p().text)),
        )
}

pub(crate) fn disclosure_trigger(
    p: impl crate::Palette,
    id: &'static str,
    expanded: Signal<bool>,
) -> nsh_base::ButtonElement {
    crate::feedback(p)
        .test_id(id)
        .expanded(move || Some(expanded.get()))
        .on_press(move || expanded.update(|v| *v = !*v))
}

pub(crate) fn disclosure_arrow(expanded: Signal<bool>) -> impl IntoElement {
    use crate::icon::{glyph, icons};
    view()
        .flex_shrink_0()
        .accessibility_elements_hidden(true)
        .transition_transform()
        .duration(|| motion::duration(motion::FAST_MS, reduce_motion()))
        .rotate(move || deg(if expanded.get() { 90. } else { 0. }))
        .child(glyph(icons::CHEVRON_RIGHT, space::LG))
}

pub fn hairline_h(palette: impl Fn() -> SurfacePalette + 'static) -> AnyElement {
    view()
        .flex_shrink_0()
        .w_full()
        .h(px(scale::LINE))
        .bg(move || palette().hairline)
        .into_element()
}

pub fn hairline_v(palette: impl Fn() -> SurfacePalette + 'static) -> AnyElement {
    view()
        .flex_shrink_0()
        .self_stretch()
        .w(px(scale::LINE))
        .bg(move || palette().hairline)
        .into_element()
}

pub fn section_header(
    title: impl Into<SharedString>,
    count: Option<usize>,
    palette: impl Fn() -> SurfacePalette + Copy + 'static,
) -> AnyElement {
    let muted = move || palette().muted;
    view()
        .flex_row()
        .items_center()
        .justify_between()
        .gap_2()
        .child(
            Type::Section
                .apply(title.into())
                .role(AccessibilityRole::Header)
                .text_color(move || palette().text),
        )
        .children(count.map(|n| Type::Caption.apply(n.to_string()).text_color(muted)))
        .into_element()
}

const INSET: f32 = scale::SEGMENT_INSET;

fn inner_radius(outer: f32) -> Length {
    px((outer - INSET).max(0.)).into()
}

/// Pass the same outer radius in points to the bar and its tabs.
/// The native builder accepts host test IDs and disabled bindings.
pub fn segmented_tab(
    label: impl Fn() -> SharedString + Clone + 'static,
    selected: impl Fn() -> bool + Copy + 'static,
    on_press: impl Fn() + 'static,
    palette: impl Fn() -> SurfacePalette + Copy + 'static,
    radius: impl Fn() -> f32 + 'static,
) -> TabElement {
    counted_tab(label, || None, selected, on_press, palette, radius)
}

fn tab_ink(p: SurfacePalette, selected: bool) -> AdaptiveColor {
    match (selected, scale::style()) {
        (false, _) => p.muted,
        (true, VisualStyle::Soft) => p.on_primary,
        (true, _) => p.primary,
    }
}

/// A filter with a live result count. Keep the count in the tab's accessible
/// name without giving it a separate focus target.
pub fn counted_tab<C: Into<Option<usize>>>(
    label: impl Fn() -> SharedString + Clone + 'static,
    count: impl Fn() -> C + 'static,
    selected: impl Fn() -> bool + Copy + 'static,
    on_press: impl Fn() + 'static,
    palette: impl crate::Palette,
    radius: impl Fn() -> f32 + 'static,
) -> TabElement {
    counted_tab_sized(
        label,
        count,
        selected,
        on_press,
        palette,
        radius,
        ControlSize::Regular,
    )
}

/// Use Compact for an inline tab strip. None omits both the visible count
/// and its spoken suffix. Some(0) is an observed empty result.
pub fn counted_tab_sized<C: Into<Option<usize>>>(
    label: impl Fn() -> SharedString + Clone + 'static,
    count: impl Fn() -> C + 'static,
    selected: impl Fn() -> bool + Copy + 'static,
    on_press: impl Fn() + 'static,
    palette: impl crate::Palette,
    radius: impl Fn() -> f32 + 'static,
    size: ControlSize,
) -> TabElement {
    let spoken = label.clone();
    let count = computed(move || count().into());
    segment(tab(), Selection::Indicator, selected, move || {
        palette().segment_colors()
    })
    .selected(selected)
    .accessibility_label(move || {
        Some(match count.get() {
            Some(n) => format!("{} {n}", spoken()).into(),
            None => spoken(),
        })
    })
    .on_press(on_press)
    .px(move || px(size.padding()))
    .min_h(move || px(size.height_points() - 2. * (INSET + scale::LINE)))
    .ease_out()
    .disabled_style(|s| s.opacity(scale::DISABLED))
    .rounded(move || inner_radius(radius()))
    .duration(|| motion::duration(motion::INSTANT_MS, reduce_motion()))
    .focus_visible(move |s| {
        s.ring(px(scale::RING))
            .ring_color(move || palette().primary)
    })
    // Keep inverted ink and its fill on the same tab, even during a rapid
    // keyboard change while the native sliding indicator would be in flight.
    .child(when(
        move || selected() && scale::style() == VisualStyle::Soft,
        move || {
            view()
                .absolute()
                .inset_0()
                .rounded(|| ControlSize::Compact.radius())
                .bg(move || palette().primary)
                .pointer_events(PointerEvents::None)
                .accessibility_elements_hidden(true)
        },
    ))
    .child(
        (if size == ControlSize::Regular {
            Type::Emphasis
        } else {
            size.typography()
        })
        .apply(label)
        .text_color(move || tab_ink(palette(), selected())),
    )
    .flex_row()
    .items_center()
    .gap(px(space::SM))
    .child(when(
        move || count.get().is_some(),
        move || {
            Type::Caption
                .apply(move || count.get().map(|n| n.to_string()).unwrap_or_default())
                .text_color(move || tab_ink(palette(), selected()))
        },
    ))
}

/// Append segmented tabs with `.child(...)`. NSH owns focus and indicator motion.
///
/// ```no_run
/// use nsh_core::prelude::*;
/// use nsh_ui_components::{SurfacePalette, chrome::{segmented_bar, segmented_tab}};
///
/// fn layout_picker(palette: impl Fn() -> SurfacePalette + Copy + 'static) -> AnyElement {
///     let split = signal(true);
///     let radius = || 6.0;
///     segmented_bar(|| "Diff layout".into(), palette, radius)
///         .child(segmented_tab(|| "Split".into(), move || split.get(),
///             move || split.set(true), palette, radius).test_id("diff-split"))
///         .child(segmented_tab(|| "Unified".into(), move || !split.get(),
///             move || split.set(false), palette, radius).test_id("diff-unified"))
///         .into_element()
/// }
/// ```
pub fn segmented_bar(
    label: impl Fn() -> SharedString + 'static,
    palette: impl Fn() -> SurfacePalette + Copy + 'static,
    radius: impl Fn() -> f32 + Copy + 'static,
) -> TabsElement {
    tabs()
        .accessibility_label(move || Some(label()))
        .flex_row()
        .self_start()
        .gap(px(INSET))
        .p(px(INSET))
        .rounded(move || px(radius()))
        .border(px(scale::LINE))
        .border_color(move || {
            let p = palette();
            if scale::style() == VisualStyle::Standard {
                p.hairline
            } else {
                p.hairline.opacity(0.)
            }
        })
        .bg(move || {
            let p = palette();
            if scale::style() == VisualStyle::Minimal {
                p.inset.opacity(0.)
            } else {
                p.inset
            }
        })
        .indicator_style(move |s| {
            s.style_with(move |s| {
                let p = palette();
                match scale::style() {
                    VisualStyle::Standard => s
                        .top(px(INSET))
                        .bottom(px(INSET))
                        .rounded(inner_radius(radius()))
                        .bg(p.panel),
                    VisualStyle::Soft => s.hidden(),
                    VisualStyle::Minimal => s.bottom(px(0.)).h(px(scale::RING)).bg(p.primary),
                }
            })
        })
}

/// Shared desktop canvas. Keep the outer column centered even when the
/// readable width of a particular section is narrower than the data area.
pub fn page_frame(p: impl crate::Palette) -> nsh_core::element::View {
    view()
        .size_full()
        .items_center()
        .bg(move || p().background)
        .text_color(move || p().text)
}

/// Align titles, scroll contents and pinned footers to the same leading edge.
/// Apply FORM or PROSE to an inner child, never center those children separately.
pub fn page_column() -> nsh_core::element::View {
    view().w_full().max_w(px(scale::DATA)).px(scale::page_inset)
}

/// A heading with the same vertical center as the standard toolbar controls.
/// It can grow beyond their height when text is enlarged.
pub fn page_title(
    p: impl crate::Palette,
    title: impl IntoReactive<SharedString>,
) -> impl IntoElement {
    view()
        .test_id("page.title")
        .min_h(|| ControlSize::Regular.height())
        .justify_center()
        .flex_shrink_0()
        .child(
            Type::Title
                .apply(title)
                .role(AccessibilityRole::Header)
                .text_color(move || p().text),
        )
}

/// Title and supporting text for a settings page.
pub fn page_header(
    palette: impl crate::Palette,
    title: impl IntoReactive<SharedString>,
    subtitle: impl IntoReactive<SharedString>,
) -> impl IntoElement {
    view()
        .gap(px(space::XS))
        .child(page_title(palette, title))
        .child(
            Type::Supporting
                .apply(subtitle)
                .text_color(move || palette().muted),
        )
}

/// Keep filters beside the title at desktop widths and below it when space
/// is short. Switching width only changes layout, preserving keyboard focus.
pub fn page_toolbar(
    palette: impl crate::Palette,
    title: impl IntoReactive<SharedString>,
    actions: impl IntoElement,
) -> impl IntoElement {
    view()
        .flex_row()
        .items_center()
        .justify_between()
        .flex_shrink_0()
        .gap(scale::gap)
        .style_when(scale::narrow, |s| s.flex_col().items_start())
        .child(page_title(palette, title))
        .child(actions)
}

/// Standard is for a short form. Wide is for a multi-section editor.
#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub enum EditorSize {
    #[default]
    Standard,
    Wide,
}

pub struct EditorDialog<P> {
    palette: P,
    id: &'static str,
    title: SharedString,
    fields: AnyElement,
    actions: AnyElement,
    cancel: Box<dyn Fn()>,
    header: Option<AnyElement>,
    size: EditorSize,
    body: ElementRef,
}

/// Mount while editing. The caller owns the draft and restores focus to the
/// invoking control on both cancellation and commit. Outside presses do not
/// discard edits. Supply unscrolled fields and a cancel/commit action row.
pub fn editor_dialog<P: crate::Palette>(
    p: P,
    id: &'static str,
    title: impl Into<SharedString>,
    fields: impl IntoElement,
    actions: impl IntoElement,
    cancel: impl Fn() + 'static,
) -> EditorDialog<P> {
    EditorDialog {
        palette: p,
        id,
        title: title.into(),
        fields: fields.into_element(),
        actions: actions.into_element(),
        cancel: Box::new(cancel),
        size: EditorSize::Standard,
        header: None,
        body: element_ref(),
    }
}

impl<P> EditorDialog<P> {
    pub fn size(mut self, size: EditorSize) -> Self {
        self.size = size;
        self
    }

    /// A fixed row under the title, e.g. segmented tabs.
    pub fn header(mut self, header: impl IntoElement) -> Self {
        self.header = Some(header.into_element());
        self
    }

    /// Bind only the subpage key. Ordinary edits should not move the viewport.
    pub fn reset_scroll_on<K: PartialEq + 'static>(self, key: impl Fn() -> K + 'static) -> Self {
        let page = computed(key);
        let body = self.body;
        let initial = std::cell::Cell::new(true);
        effect(move || {
            page.with(|_| ());
            // On open, let focus reveal the initial control.
            if initial.replace(false) {
                return;
            }
            nsh_core::element::after_render(move || {
                body.scroll_to(Point::new(px(0.), px(0.)), false)
            });
        });
        self
    }
}

impl<P: crate::Palette> IntoElement for EditorDialog<P> {
    fn into_element(self) -> AnyElement {
        task_dialog(self, AccessibilityRole::Dialog).into_element()
    }
}

/// Copy for one destructive decision. Name the object and give the scope,
/// effect and recovery boundary in the body. Both action labels are localized.
pub struct Confirmation {
    pub id: &'static str,
    pub title: SharedString,
    pub consequence: SharedString,
    pub cancel: SharedString,
    pub confirm: SharedString,
}

/// Mount instead of an editor, never above it. The first focusable action is
/// cancel. Only explicit activation of the danger button calls `confirm`.
pub fn danger_dialog(
    p: impl crate::Palette,
    copy: Confirmation,
    cancel: impl Fn() + Copy + 'static,
    confirm: impl Fn() + 'static,
) -> impl IntoElement {
    use crate::button::{ButtonVariant, button};
    let actions = view()
        .flex_row()
        .gap(px(space::SM))
        .child(button(p, copy.cancel).test_id("cancel").on_press(cancel))
        .child(
            button(p, copy.confirm)
                .test_id("confirm")
                .variant(ButtonVariant::Danger)
                .on_press(confirm),
        );
    task_dialog(
        editor_dialog(
            p,
            copy.id,
            copy.title,
            Type::Body
                .apply(copy.consequence)
                .text_color(move || p().text),
            actions,
            cancel,
        ),
        AccessibilityRole::AlertDialog,
    )
}

fn task_dialog(
    dialog: EditorDialog<impl crate::Palette>,
    role: AccessibilityRole,
) -> impl IntoElement {
    let EditorDialog {
        palette: p,
        id,
        title,
        fields,
        actions,
        cancel,
        size,
        header,
        body,
    } = dialog;
    let wide = size == EditorSize::Wide;
    let max_width = if wide { scale::PROSE } else { scale::DIALOG };
    let has_header = header.is_some();
    let height = move || {
        if role == AccessibilityRole::AlertDialog {
            scale::confirmation_height()
        } else if wide {
            scale::WIDE_EDITOR_HEIGHT
        } else {
            scale::editor_height()
                + if has_header {
                    ControlSize::Regular.height_points() + scale::metrics().gap
                } else {
                    0.
                }
        }
    };
    let inset = move || {
        let room = window().height.0 - space::XXL;
        let trim = ((height().min(scale::editor_height()) - room) / 4.).max(0.);
        px((scale::metrics().field_gap - trim).max(space::SM))
    };
    let mut panel = view();
    *panel.style() = dialog_surface(Default::default(), p, scale::overlay_radius);
    nsh_base::dialog()
        .role(role)
        .test_id(id)
        .label(title.clone())
        .auto_focus(true)
        .animation(|| {
            if reduce_motion() {
                nsh_core::ModalAnimation::None
            } else {
                nsh_core::ModalAnimation::Fade
            }
        })
        .on_cancel(cancel)
        .child(
            view()
                .size_full()
                .justify_center()
                .items_center()
                .bg(nsh_ui_theme::scrim())
                .child(
                    panel
                        .w(move || px((window().width.0 - space::XXL).clamp(0., max_width)))
                        .h(move || px((window().height.0 - space::XXL).clamp(0., height())))
                        .child(
                            Type::Heading
                                .apply(title)
                                .flex_shrink_0()
                                .role(AccessibilityRole::Header)
                                .text_color(move || p().text)
                                .mx(scale::page_inset)
                                .my(inset),
                        )
                        .children(header.map(|h| {
                            view()
                                .flex_shrink_0()
                                .items_start()
                                .px(scale::page_inset)
                                .pb(scale::gap)
                                .child(h)
                        }))
                        .child(
                            scroll()
                                .element_ref(&body)
                                .test_id("dialog-body")
                                .flex_1()
                                .min_h_0()
                                .child(
                                    view().px(scale::page_inset).py(px(space::XS)).child(fields),
                                ),
                        )
                        .child(
                            view()
                                .flex_row()
                                .flex_shrink_0()
                                .justify_end()
                                .gap(px(space::SM))
                                .px(scale::page_inset)
                                .py(inset)
                                .child(actions),
                        ),
                ),
        )
}

/// A native, interruptible layout reveal. Closing disables hit testing and
/// hides the subtree from accessibility immediately. Reduced motion skips
/// the spring. Keep persistent data outside the transient content.
pub fn reveal(visible: impl Fn() -> bool + 'static, content: impl IntoElement) -> impl IntoElement {
    nsh_base::collapsible()
        .open(visible)
        .reveal(true)
        .content(content)
}
