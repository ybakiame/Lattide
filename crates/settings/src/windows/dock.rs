//! The same list can follow the title or stay at the right edge.
use super::*;
use ::ui::icon::{self, Lucide};
use lattide_desktop_shell::switcher::Anchor;

#[derive(Clone, Copy)]
pub struct Dock {
    pub owner: usize,
    pub generation: usize,
    pub pinned: bool,
}

impl Dock {
    pub fn anchor(self) -> Option<Anchor> {
        #[cfg(windows)]
        {
            lattide_desktop_shell::bar::panel_anchor(self.owner, self.generation)
        }
        #[cfg(not(windows))]
        {
            None
        }
    }
    pub(super) fn follow(
        self,
        pinned: Signal<bool>,
        pending: Stored<Option<Activation>>,
        items: Signal<Vec<Item>>,
    ) {
        let win = nsh_core::element::desktop::current_window();
        let dismiss = win.clone();
        win.on_focus_change(move |focused| {
            if !focused && !pinned.get_untracked() && pending.with(|p| p.is_none()) {
                dismiss.close();
            }
        });
        let last = stored(None);
        let align = move || {
            let Some(anchor) = self.anchor() else {
                win.close();
                return;
            };
            let mut bounds = anchor.bounds(pinned.get());
            // Keep the top edge fixed when a workspace gains or loses rows.
            // Filtering inside a workspace should not resize the panel.
            if !pinned.get() {
                let rows = items.with(|v| v.len().clamp(1, 3));
                bounds[3] = bounds[3].min(206. + rows as f32 * 92.);
            }
            if last.get() != Some(bounds) {
                last.replace(Some(bounds));
                let [x, y, w, h] = bounds;
                win.set_bounds(nsh_core::desktop::WindowFrame {
                    x: Some(px(x)),
                    y: Some(px(y)),
                    width: Some(px(w)),
                    height: Some(px(h)),
                    animated: Some(false),
                });
            }
        };
        effect(align.clone());
        set_interval(Duration::from_millis(180), align);
    }
}

pub(super) fn toolbar(pinned: Signal<bool>, workspace: Signal<Option<usize>>) -> impl IntoElement {
    let win = nsh_core::element::desktop::current_window();
    view()
        .flex_row()
        .items_center()
        .px_4()
        .py_2()
        .gap_1()
        .border_b_1()
        .border_color(move || palette().hairline)
        .child(
            view()
                .text_color(move || palette().primary)
                .child(icon::symbol(Lucide::PanelsTopLeft, 18.)),
        )
        .child(
            text(move || format!("工作区 {}", workspace.get().unwrap_or(0) + 1))
                .test_id("switcher-workspace")
                .ml_1()
                .flex_1()
                .truncate()
                .text_size(scaled_text(15.))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(move || palette().text),
        )
        .child(dynamic(move || {
            if pinned.get() {
                icon::action(
                    palette,
                    "switcher-unpin",
                    "取消固定",
                    Lucide::PinOff,
                    move || pinned.set(false),
                )
                .into_element()
            } else {
                icon::action(
                    palette,
                    "switcher-pin",
                    "固定到右侧",
                    Lucide::Pin,
                    move || pinned.set(true),
                )
                .into_element()
            }
        }))
        .child(icon::action(
            palette,
            "switcher-close",
            "关闭",
            Lucide::X,
            move || win.close(),
        ))
}

pub(super) fn leading(
    row: impl Fn() -> LucideKind + Copy + 'static,
    cursor: impl Fn() -> bool + 'static,
) -> AnyElement {
    view()
        .text_color(move || {
            if cursor() {
                palette().on_primary
            } else {
                palette().muted
            }
        })
        .child(dynamic(move || {
            icon::symbol(
                match row() {
                    LucideKind::Minimized => Lucide::ArrowDownToLine,
                    LucideKind::Floating => Lucide::PictureInPicture2,
                    LucideKind::Tabs => Lucide::Layers,
                    LucideKind::Stack => Lucide::Rows2,
                    LucideKind::Window => Lucide::AppWindow,
                },
                17.,
            )
        }))
        .into_element()
}

pub(super) enum LucideKind {
    Minimized,
    Floating,
    Tabs,
    Stack,
    Window,
}
impl From<&Entry> for LucideKind {
    fn from(r: &Entry) -> Self {
        if r.minimized {
            Self::Minimized
        } else if r.floating {
            Self::Floating
        } else if r.tabbed {
            Self::Tabs
        } else if r.rows > 1 {
            Self::Stack
        } else {
            Self::Window
        }
    }
}
