use lattide_config::PanelSettings;
pub use lattide_desktop_shell::switcher::DockPosition;
use lattide_desktop_shell::switcher::{Anchor, Panel};
use nsh_core::prelude::*;
use std::time::Duration;

#[derive(Clone, Copy)]
pub struct Dock {
    pub kind: Panel,
    pub preview: bool,
    pub owner: usize,
    pub generation: usize,
    pub position: DockPosition,
}

impl Dock {
    pub fn anchor(self, displays: &[nsh_core::desktop::Display]) -> Option<Anchor> {
        #[cfg(windows)]
        {
            lattide_desktop_shell::bar::panel_anchor(
                self.kind,
                self.owner,
                self.generation,
                |key| {
                    let id = nsh_core::desktop::DisplayId::from_name(key.as_bytes());
                    let origin = displays.iter().find(|d| d.id == id)?.bounds.origin;
                    Some([origin.x.0, origin.y.0])
                },
            )
        }
        #[cfg(not(windows))]
        {
            let _ = displays;
            None
        }
    }
    pub(crate) fn follow(
        self,
        position: Signal<DockPosition>,
        can_close: impl Fn() -> bool + 'static,
        max_height: impl Fn() -> f32 + Clone + 'static,
    ) {
        let win = nsh_core::element::desktop::current_window();
        dismiss_on_blur(position, can_close);
        let last = stored(None);
        let align = move || {
            let Some(anchor) = self.anchor(&nsh_core::element::desktop::displays()) else {
                win.close();
                return;
            };
            let mut bounds =
                anchor.place(self.kind, position.get(), global::<PanelSettings>().get());
            // Keep the top edge fixed when a workspace gains or loses rows.
            // Filtering inside a workspace should not resize the panel.
            if position.get() == DockPosition::Anchor {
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

fn dismiss_on_blur(position: Signal<DockPosition>, can_close: impl Fn() -> bool + 'static) {
    let win = nsh_core::element::desktop::current_window();
    win.clone().on_focus_change(move |focused| {
        if !focused && !position.get_untracked().pinned() && can_close() {
            win.close();
        }
    });
}

mod calendar;
pub(crate) mod custom;
pub(crate) mod volume;
use crate::ui::{load_theme, palette};
use ::ui::{
    icon::{self, Lucide},
    scaled_text,
};

// An overlay keeps the calendar grid and the volume slider at their normal height.
pub(crate) fn accent_line(enabled: impl Fn() -> bool + 'static) -> impl IntoElement {
    view()
        .absolute()
        .top(px(0.))
        .left(px(0.))
        .w_full()
        .h(move || px(if enabled() { 2. } else { 0. }))
        .bg(move || palette().primary)
        .pointer_events(PointerEvents::None)
        .accessibility_elements_hidden(true)
}

pub(crate) fn show_header(position: DockPosition) -> bool {
    position != DockPosition::Anchor || global::<PanelSettings>().get().show_header
}

pub(crate) fn show_line() -> bool {
    global::<PanelSettings>().get().accent_line
}

pub fn utility(dock: Dock) -> AnyElement {
    if let Panel::Custom(id, _) = dock.kind {
        return custom::panel(dock, id).into_element();
    }
    load_theme();
    let dismiss = nsh_core::element::desktop::current_window();
    on_key_with(
        "escape",
        KeyOptions {
            when: nsh_core::keymap::When::Always,
            ..Default::default()
        },
        move |_| dismiss.close(),
    );
    dock.follow(signal(DockPosition::Anchor), || true, || f32::INFINITY);
    let body = match dock.kind {
        Panel::Calendar => calendar::month().into_element(),
        Panel::Volume => volume::controls().into_element(),
        Panel::Switcher | Panel::Custom(..) => unreachable!(),
    };
    view()
        .relative()
        .size_full()
        .bg(move || palette().background)
        .child(scroll().flex_1().child(body))
        .child(accent_line(show_line))
        .into_element()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[component]
    fn PopupFocus() -> impl IntoElement {
        let position = signal(DockPosition::Anchor);
        view()
            .child(text("outside").test_id("outside").on_press(|_: &()| {}))
            .child(
                nsh_core::element::desktop::window()
                    .id("panel")
                    .default_size(size(px(300.), px(100.)))
                    .content(move || {
                        dismiss_on_blur(position, || true);
                        view()
                            .child(when(move || show_header(position.get()), || text("header")))
                            .child(
                                text("dock")
                                    .test_id("dock")
                                    .on_press(move |_: &()| position.set(DockPosition::Right)),
                            )
                            .child(
                                text("undock")
                                    .test_id("undock")
                                    .on_press(move |_: &()| position.set(DockPosition::Anchor)),
                            )
                    }),
            )
    }

    #[test]
    fn only_docked_panels_keep_their_header_and_stay_open_on_blur_by_default() {
        let mut cfg = nsh_engine::EngineConfig::new(nsh_testing::windowed_root::<PopupFocus>());
        cfg.environment.os = nsh_core::platform::Os::Windows;
        cfg.environment.idiom = nsh_core::platform::Idiom::Desktop;
        let mut app = nsh_testing::Headless::start(cfg).unwrap();
        app.wait_for("id:dock").unwrap();
        assert!(!app.shows("header"));
        app.press("id:dock").unwrap();
        app.wait_for("header").unwrap();
        app.press("id:outside").unwrap();
        app.wait_for("id:undock").unwrap();
        app.press("id:undock").unwrap();
        assert!(!app.shows("header"));
        app.press("id:outside").unwrap();
        assert!(!app.shows("id:dock"));
    }
}
