//! A controlled board of equal-width lanes. The host owns item order and
//! supplies keyboard alternatives to dragging via the selected item's actions.
use crate::{Palette, button::surface_button, scaled_text};
use nsh_core::prelude::*;
use nsh_core::{TouchEvent, TouchPhase};
use std::hash::Hash;

const ROW: f32 = 44.;
const HEADER: f32 = 32.;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Position {
    pub lane: usize,
    /// Index after removing the dragged item.
    pub index: usize,
}

fn destination(lengths: &[usize], from: Position, width: f32, x: f32, y: f32) -> Option<Position> {
    let rows = lengths.iter().copied().max()?.max(1);
    if width <= 0. || x < 0. || y < -HEADER || y >= rows as f32 * ROW {
        return None;
    }
    let lane = (x / width) as usize;
    let count = *lengths.get(lane)?;
    let row = (y / ROW).round().max(0.) as usize;
    let index = row.min(count);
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
    let mut board = view()
        .flex_row()
        .py_2()
        .on_layout(move |b: &Bounds<Points>| width.set(b.size.width.0 / N.max(1) as f32));
    for (lane, header) in headers.into_iter().enumerate() {
        let over = move || target.get().is_some_and(|p| p.lane == lane);
        let col = view()
            .flex_1()
            .min_w_0()
            .rounded_lg()
            .bg(move || {
                if over() {
                    palette().tinted(palette().primary)
                } else {
                    palette().inset.opacity(0.4)
                }
            })
            .child(
                view().h(px(HEADER)).items_center().justify_center().child(
                    text(header)
                        .text_size(scaled_text(13.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(move || {
                            if over() {
                                palette().primary
                            } else {
                                palette().muted
                            }
                        }),
                ),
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
                        .selected(active)
                        .height(36.)
                        .padding(4., 0.)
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
                        .border_width(|| 1.)
                        .child(
                            view().flex_1().min_w_0().items_center().child(
                                text(label)
                                    .truncate()
                                    .text_size(scaled_text(14.))
                                    .text_color(move || {
                                        if active() {
                                            palette().on_primary
                                        } else {
                                            palette().text
                                        }
                                    }),
                            ),
                        )
                        .on_press(move || selected.set(key));
                    view()
                        .h(px(ROW))
                        .px(px(4.))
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
                            let w = width.get();
                            let from = Position {
                                lane,
                                index: index.get(),
                            };
                            let position = destination(
                                &lanes().each_ref().map(Vec::len),
                                from,
                                w,
                                (lane as f32 + 0.5) * w + dx,
                                (from.index as f32 + 0.5) * ROW + dy,
                            );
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
                .left(px(5.))
                .right(px(5.))
                .h(px(2.))
                .top(move || px(HEADER - 1. + ROW * target.get().map_or(0, |p| p.index) as f32))
                .bg(move || palette().primary)
                .pointer_events(PointerEvents::None)
        })));
    }
    board
}

#[test]
fn drop_across_empty_lane_and_reorder() {
    let from = Position { lane: 0, index: 0 };
    let at = |x, y| destination(&[3, 0, 1], from, 100., x, y);
    assert_eq!(at(160., 50.), Some(Position { lane: 1, index: 0 }));
    assert_eq!(at(50., 70.), Some(Position { lane: 0, index: 1 }));
    assert_eq!(at(250., -10.), Some(Position { lane: 2, index: 0 }));
    assert_eq!(at(250., 92.), Some(Position { lane: 2, index: 1 }));
    assert_eq!(at(300., 50.), None);
    assert_eq!(at(50., 132.), None);
}
