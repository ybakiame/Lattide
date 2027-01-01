use super::*;
use lattide_config::{WidgetAlign, WidgetJustify, WidgetLayout};
use nsh_core::element::View;

pub(super) fn container(mut root: View, layout: WidgetLayout, kind: NodeKind, gap: f32) -> View {
    if let Some(w) = layout.width {
        root = root.w(px(f32::from(w))).flex_shrink_0();
    }
    if let Some(h) = layout.height {
        root = root.h(px(f32::from(h))).flex_shrink_0();
    }
    if let Some(min) = layout.min_width {
        root = root.min_w(px(f32::from(min)));
    }
    if let Some(max) = layout.max_width {
        root = root.max_w(px(f32::from(max)));
    }
    let mx = layout.margin_x.unwrap_or(layout.margin);
    let my = layout.margin_y.unwrap_or(layout.margin);
    let horizontal = layout.padding_x.unwrap_or(layout.padding);
    let vertical = layout.padding_y.unwrap_or(layout.padding);
    if mx > 0 || my > 0 {
        root = root.mx(px(f32::from(mx))).my(px(f32::from(my)));
    }
    if horizontal > 0 || vertical > 0 {
        root = root
            .px(px(f32::from(horizontal)))
            .py(px(f32::from(vertical)));
    }
    if layout.hover_fill.is_some() || layout.focus_within_fill.is_some() {
        let cover = use_context::<visual::Accent>();
        root = root
            .test_id("widget-interactive-group")
            .transition_colors()
            .ease_out()
            .duration(|| motion::duration(motion::INSTANT_MS, reduce_motion()));
        if let Some(fill) = layout.hover_fill {
            root = root.hover(move |s| s.bg(move || visual::fill(fill, cover)));
        }
        if let Some(fill) = layout.focus_within_fill {
            root = root.focus_within(move |s| s.bg(move || visual::fill(fill, cover)));
        }
    }
    if layout.clip {
        root = root.overflow_hidden();
    }
    root = match kind {
        NodeKind::Grid => {
            let limit = u16::from(layout.columns.unwrap_or(1));
            let count = signal(limit);
            if let Some(cell) = layout.min_cell {
                root = root.on_layout(move |b: &Bounds<Points>| {
                    let width = b.size.width.0 - 2. * f32::from(horizontal);
                    let next = columns(width, gap, cell, limit);
                    if next != count.get_untracked() {
                        count.set(next)
                    }
                });
            }
            if layout.min_width.is_none() {
                root = root.min_w_0();
            }
            root.grid().grid_cols(move || count.get()).gap(px(gap))
        }
        NodeKind::Wrap => root.flex_row().flex_wrap().gap(px(gap)),
        NodeKind::Stack => root.relative(),
        NodeKind::Scroll => root.overflow_hidden(),
        NodeKind::Row => root.flex_row().items_center().gap(px(gap)),
        NodeKind::List | NodeKind::Column => root.gap(px(gap)),
        _ => root,
    };
    root = match layout.align {
        Some(WidgetAlign::Start) => root.items_start(),
        Some(WidgetAlign::Center) => root.items_center(),
        Some(WidgetAlign::End) => root.items_end(),
        Some(WidgetAlign::Stretch) => root.items_stretch(),
        None => root,
    };
    match layout.justify {
        Some(WidgetJustify::Start) => root.justify_start(),
        Some(WidgetJustify::Center) => root.justify_center(),
        Some(WidgetJustify::End) => root.justify_end(),
        Some(WidgetJustify::Between) => root.justify_between(),
        None => root,
    }
}

fn columns(width: f32, gap: f32, min: u16, limit: u16) -> u16 {
    (((width + gap) / (f32::from(min) + gap)).floor() as u16).clamp(1, limit)
}

#[test]
fn grid_respects_measured_logical_width_and_gaps() {
    for (width, count) in [
        (0., 1),
        (247., 1),
        (248., 2),
        (375., 2),
        (376., 3),
        (900., 3),
    ] {
        assert_eq!(columns(width, 8., 120, 3), count);
    }
}
