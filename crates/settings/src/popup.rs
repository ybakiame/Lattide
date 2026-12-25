use lattide_desktop_shell::switcher::{Anchor, Panel};
use nsh_core::prelude::*;
use std::time::Duration;

#[derive(Clone, Copy)]
pub struct Dock {
    pub kind: Panel,
    pub owner: usize,
    pub generation: usize,
    pub pinned: bool,
}

impl Dock {
    pub fn anchor(self) -> Option<Anchor> {
        #[cfg(windows)]
        {
            lattide_desktop_shell::bar::panel_anchor(self.kind, self.owner, self.generation)
        }
        #[cfg(not(windows))]
        {
            None
        }
    }
    pub(crate) fn follow(
        self,
        pinned: Signal<bool>,
        can_close: impl Fn() -> bool + 'static,
        max_height: impl Fn() -> f32 + Clone + 'static,
    ) {
        let win = nsh_core::element::desktop::current_window();
        let dismiss = win.clone();
        win.on_focus_change(move |focused| {
            if !focused && !pinned.get_untracked() && can_close() {
                dismiss.close();
            }
        });
        let last = stored(None);
        let align = move || {
            let Some(anchor) = self.anchor() else {
                win.close();
                return;
            };
            let mut bounds = anchor.place(self.kind, pinned.get());
            // Keep the top edge fixed when a workspace gains or loses rows.
            // Filtering inside a workspace should not resize the panel.
            if !pinned.get() {
                bounds[3] = bounds[3].min(max_height());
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

mod calendar;
pub(crate) mod volume;
use crate::ui::{load_theme, palette};
use ::ui::{
    icon::{self, Lucide},
    scaled_text,
};

pub fn utility(dock: Dock) -> impl IntoElement {
    load_theme();
    let win = nsh_core::element::desktop::current_window();
    let dismiss = win.clone();
    on_key_with(
        "escape",
        KeyOptions {
            when: nsh_core::keymap::When::Always,
            ..Default::default()
        },
        move |_| dismiss.close(),
    );
    dock.follow(signal(false), || true, || f32::INFINITY);
    let (glyph, title, body) = match dock.kind {
        Panel::Calendar => (
            Lucide::CalendarDays,
            "日历",
            calendar::month().into_element(),
        ),
        Panel::Volume => (
            Lucide::Volume2,
            "音量",
            volume::controls(true).into_element(),
        ),
        Panel::Switcher => unreachable!(),
    };
    view()
        .size_full()
        .bg(move || palette().background)
        .child(
            view()
                .flex_row()
                .items_center()
                .px_4()
                .py_2()
                .gap_2()
                .border_b_1()
                .border_color(move || palette().hairline)
                .child(
                    view()
                        .text_color(move || palette().primary)
                        .child(icon::symbol(glyph, 18.)),
                )
                .child(
                    text(title)
                        .flex_1()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_size(scaled_text(15.))
                        .text_color(move || palette().text),
                )
                .child(icon::action(
                    palette,
                    "utility-close",
                    "关闭",
                    Lucide::X,
                    move || win.close(),
                )),
        )
        .child(scroll().flex_1().child(body))
}
