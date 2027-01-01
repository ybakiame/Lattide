//! A controlled board of equal-width lanes. The host owns item order and
//! supplies keyboard alternatives to dragging via the selected item's actions.
use crate::{
    Palette,
    button::surface_button,
    scale::{self, ControlSize, space},
};
use nsh_core::prelude::*;
use nsh_core::{TouchEvent, TouchPhase};
use std::hash::Hash;

// The drop calculation and marker must use the same live dimensions as the rows.
#[derive(Clone, Copy)]
struct LaneMetrics {
    row: f32,
    header: f32,
}
fn lane_metrics() -> LaneMetrics {
    LaneMetrics {
        row: ControlSize::Regular.height_points() + space::SM,
        header: scale::metrics().header,
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Position {
    pub lane: usize,
    /// Index after removing the dragged item.
    pub index: usize,
}

// Translate from the dragged chip's center into the measured lane rectangles.
// Unequal rows of lanes, empty lanes and spacing all use the rendered geometry.
fn destination(
    layout: LaneMetrics,
    bounds: &[Bounds<Points>],
    lengths: &[usize],
    from: Position,
    dx: f32,
    dy: f32,
) -> Option<Position> {
    let origin = bounds.get(from.lane)?;
    let x = origin.origin.x.0 + origin.size.width.0 / 2. + dx;
    let y = origin.origin.y.0 + layout.header + (from.index as f32 + 0.5) * layout.row + dy;
    let lane = bounds.iter().position(|b| {
        x >= b.origin.x.0
            && x < b.origin.x.0 + b.size.width.0
            && y >= b.origin.y.0
            && y < b.origin.y.0 + b.size.height.0
    })?;
    let row = ((y - bounds[lane].origin.y.0 - layout.header) / layout.row)
        .round()
        .max(0.) as usize;
    let index = row.min(*lengths.get(lane)?);
    Some(Position {
        lane,
        index: index - usize::from(lane == from.lane && index > from.index),
    })
}

/// Items must be unique across lanes. Each label is paired with a stable
/// automation ID. Clicking an item selects it without changing its position.
pub fn board<K: Copy + Eq + Hash + 'static, const N: usize>(
    palette: impl Palette,
    headers: [&'static str; N],
    lanes: impl Fn() -> [Vec<K>; N] + Copy + 'static,
    describe: impl Fn(K) -> (&'static str, &'static str) + Copy + 'static,
    selected: Signal<K>,
    place: impl Fn(K, Position) + Copy + 'static,
) -> impl IntoElement {
    named_board(
        palette,
        headers,
        lanes,
        move |key| {
            let (label, id) = describe(key);
            (label.into(), id.into())
        },
        selected,
        place,
    )
}

/// Like [`board`], with reactive item labels. An item's automation id must
/// stay stable across renames and moves.
pub fn named_board<K: Copy + Eq + Hash + 'static, const N: usize>(
    palette: impl Palette,
    headers: [&'static str; N],
    lanes: impl Fn() -> [Vec<K>; N] + Copy + 'static,
    describe: impl Fn(K) -> (SharedString, SharedString) + Copy + 'static,
    selected: Signal<K>,
    place: impl Fn(K, Position) + Copy + 'static,
) -> impl IntoElement {
    interactive_board(
        palette,
        headers,
        lanes,
        describe,
        selected,
        place,
        |_, chip| chip.into_element(),
    )
}

/// A named board whose host can wrap the chip in a semantic context menu or
/// replace its press action. Drag tracking remains outside the trigger.
pub fn interactive_board<P: Palette, K: Copy + Eq + Hash + 'static, const N: usize>(
    palette: P,
    headers: [&'static str; N],
    lanes: impl Fn() -> [Vec<K>; N] + Copy + 'static,
    describe: impl Fn(K) -> (SharedString, SharedString) + Copy + 'static,
    selected: Signal<K>,
    place: impl Fn(K, Position) + Copy + 'static,
    decorate: impl Fn(K, crate::button::SurfaceButton<P>) -> AnyElement + Copy + 'static,
) -> impl IntoElement {
    let target = signal(None::<Position>);
    let width = signal(0f32);
    let bounds = stored([Bounds::<Points>::default(); N]);
    let columns = computed(move || {
        let min = scale::lane_min_width();
        if N > 2 && width.get() > 0. && width.get() < min * N as f32 {
            2
        } else {
            N.max(1)
        }
    });
    let mut board = view()
        .flex_row()
        .flex_wrap()
        .items_stretch()
        .py(px(space::SM))
        .on_layout(move |b: &Bounds<Points>| width.set(b.size.width.0));
    for (lane, header) in headers.into_iter().enumerate() {
        let over = move || target.get().is_some_and(|p| p.lane == lane);
        let col = view()
            .w(move || relative(1. / columns.get() as f32))
            .flex_shrink_0()
            .min_w_0()
            .min_h(|| {
                let layout = lane_metrics();
                px(layout.header + layout.row)
            })
            .style_when(move || lane >= columns.get(), |s| s.mt(px(space::SM)))
            .on_layout(move |b: &Bounds<Points>| bounds.with(|lanes| lanes[lane] = *b))
            .rounded(scale::container_radius)
            .bg(move || {
                if over() {
                    palette().tinted(palette().primary)
                } else {
                    palette().inset.opacity(0.4)
                }
            })
            .child(
                view()
                    .h(|| px(lane_metrics().header))
                    .items_center()
                    .justify_center()
                    .child(crate::scale::Type::Label.apply(header).text_color(move || {
                        if over() {
                            palette().primary
                        } else {
                            palette().muted
                        }
                    })),
            )
            .child(each(
                move || lanes()[lane].clone(),
                |key| *key,
                move |item, index| {
                    let key = item.get();
                    let id = untracked(|| describe(key).1);
                    let label = move || describe(key).0;
                    let active = move || selected.get() == key;
                    let start = std::cell::Cell::new(None::<(u32, f32, f32)>);
                    let chip = surface_button(palette)
                        .test_id(id)
                        .spoken(move || format!("{header} · {}", label()).into())
                        .hint(label)
                        .selected(active)
                        .control_size(ControlSize::Regular)
                        .padding(space::SM, 0.)
                        .fill(move || {
                            if active() {
                                palette().primary
                            } else {
                                palette().inset
                            }
                        })
                        .border_color(move || {
                            if active() {
                                palette().primary
                            } else {
                                palette().hairline
                            }
                        })
                        .border_width(|| scale::LINE)
                        .child(view().flex_1().min_w_0().items_center().child(
                            crate::scale::Type::Data.apply(label).truncate().text_color(
                                move || {
                                    if active() {
                                        palette().on_primary
                                    } else {
                                        palette().text
                                    }
                                },
                            ),
                        ))
                        .on_press(move || selected.set(key));
                    view()
                        .h(|| px(lane_metrics().row))
                        .px(px(space::XS))
                        .justify_center()
                        .on_touch(move |event: &TouchEvent| {
                            if event.phase == TouchPhase::Cancel || event.points.len() != 1 {
                                start.set(None);
                                target.set(None);
                                return;
                            }
                            let point = &event.points[0];
                            let (x, y) = (point.page.x.0, point.page.y.0);
                            if event.phase == TouchPhase::Start {
                                start.set(Some((point.id, x, y)));
                                return;
                            }
                            let Some((id, sx, sy)) = start.get() else {
                                return;
                            };
                            if event.phase == TouchPhase::End {
                                start.set(None);
                            }
                            let (dx, dy) = (x - sx, y - sy);
                            if id != point.id || dx * dx + dy * dy < 36. {
                                target.set(None);
                                return;
                            }
                            let from = Position {
                                lane,
                                index: index.get(),
                            };
                            let lengths = lanes().each_ref().map(Vec::len);
                            let position = bounds.with(|rects| {
                                destination(lane_metrics(), rects, &lengths, from, dx, dy)
                            });
                            if event.phase == TouchPhase::End {
                                target.set(None);
                                if let Some(p) = position.filter(|p| *p != from) {
                                    selected.set(key);
                                    place(key, p);
                                }
                            } else {
                                let marker = position.filter(|p| *p != from).map(|mut p| {
                                    if p.lane == lane && p.index > from.index {
                                        p.index += 1;
                                    }
                                    p
                                });
                                if marker != target.get() {
                                    target.set(marker);
                                }
                            }
                        })
                        .child(decorate(key, chip))
                },
            ));
        board = board.child(col.child(when(over, move || {
            view()
                .absolute()
                .left(px(space::XS + scale::LINE))
                .right(px(space::XS + scale::LINE))
                .h(px(scale::RING))
                .top(move || {
                    let layout = lane_metrics();
                    px(layout.header - scale::LINE
                        + layout.row * target.get().map_or(0, |p| p.index) as f32)
                })
                .bg(move || palette().primary)
                .pointer_events(PointerEvents::None)
        })));
    }
    board
}

#[test]
fn drop_across_empty_lane_and_reorder() {
    let from = Position { lane: 0, index: 0 };
    let rect = |x, y, height| Bounds {
        origin: Point::new(px(x), px(y)),
        size: Size::new(px(100.), px(height)),
    };
    let lanes = [
        rect(0., 0., 164.),
        rect(100., 0., 164.),
        rect(0., 172., 76.),
    ];
    let at = |dx, dy| {
        destination(
            LaneMetrics {
                row: 44.,
                header: 32.,
            },
            &lanes,
            &[3, 0, 1],
            from,
            dx,
            dy,
        )
    };
    assert_eq!(at(100., 0.), Some(Position { lane: 1, index: 0 }));
    assert_eq!(at(0., 48.), Some(Position { lane: 0, index: 1 }));
    assert_eq!(at(0., 136.), Some(Position { lane: 2, index: 0 }));
    assert_eq!(at(0., 190.), Some(Position { lane: 2, index: 1 }));
    assert_eq!(at(0., 114.), None);
    assert_eq!(at(100., 170.), None);
    assert_eq!(at(150., 0.), None);
}

/// Call just before a keyed insertion, removal or reorder. Scope the
/// transition to the affected layout and honor the effective motion setting.
pub fn animate_reorder(region: ElementRef) {
    use nsh_core::{LayoutCurve, LayoutTransition};
    if !reduce_motion() {
        region.animate_layout(LayoutTransition::new(
            LayoutCurve::EaseOut,
            crate::motion::FAST_MS,
        ));
    }
}
