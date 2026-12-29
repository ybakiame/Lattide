//! The title opens an anchored list. Explicit placement follows the work area.
use super::*;
use ::ui::icon::{self, Lucide};
pub(super) fn toolbar(
    position: Signal<DockPosition>,
    workspace: Signal<Option<usize>>,
) -> impl IntoElement {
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
        .child({
            let mut choices = option_group(palette);
            for (value, id, label, spoken) in [
                (DockPosition::Left, "switcher-left", "左", "固定到左侧"),
                (DockPosition::Center, "switcher-center", "中", "居中显示"),
                (DockPosition::Right, "switcher-right", "右", "固定到右侧"),
            ] {
                choices = choices.child(option_button_named(
                    palette,
                    id,
                    label,
                    spoken,
                    move || position.get() == value,
                    move || position.set(value),
                ));
            }
            choices
        })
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
