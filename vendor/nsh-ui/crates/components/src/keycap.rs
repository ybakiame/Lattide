//! Display NSH shortcuts in the host keyboard convention.
use nsh_core::{keymap::Keystroke, platform::Os, prelude::*};

#[derive(Clone, Copy, PartialEq)]
pub struct KeycapColors {
    pub bg: AdaptiveColor,
    pub border: AdaptiveColor,
    pub text: AdaptiveColor,
}

/// Keep unrecognized shortcuts intact. Outside an engine use the build target.
pub fn key_parts(keystroke: &str) -> Vec<String> {
    let keyboard = try_apple_keys();
    let apple = keyboard.unwrap_or(cfg!(target_vendor = "apple"));
    let Ok(key) = Keystroke::parse_with(keystroke, apple) else {
        return vec![keystroke.to_owned()];
    };
    let label = if keyboard.is_some() {
        keystroke_label(key)
    } else {
        let os = if apple {
            Os::MacOs
        } else if cfg!(windows) {
            Os::Windows
        } else {
            Os::Linux
        };
        key.label(os, apple)
    };
    if apple {
        vec![label]
    } else {
        // NSH 0.9 labels the "plus" key as "=", leaving "+" as the separator.
        label.split('+').map(String::from).collect()
    }
}

pub fn keycaps(
    keystroke: &str,
    colors: impl Fn() -> KeycapColors + Copy + 'static,
    radius: impl Fn() -> Length + Copy + 'static,
) -> AnyElement {
    keycap_parts(key_parts(keystroke), colors, radius)
}

/// Render pre-parsed key labels for system shortcuts outside NSH's keymap.
pub fn keycap_parts(
    parts: Vec<String>,
    colors: impl Fn() -> KeycapColors + Copy + 'static,
    radius: impl Fn() -> Length + Copy + 'static,
) -> AnyElement {
    view()
        .flex_row()
        .items_center()
        .gap_1()
        .children(parts.into_iter().map(move |part| {
            view()
                .min_w(px(26.))
                .px_2()
                .py_0p5()
                .items_center()
                .rounded(radius)
                .border_1()
                .border_color(move || colors().border)
                .bg(move || colors().bg)
                .child(
                    text(part)
                        .font_family("monospace")
                        .text_size(crate::scaled_text(13.))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(move || colors().text),
                )
        }))
        .into_element()
}

/// A selectable shortcut with a live binding and a localized unassigned label.
/// The host owns the action, automation ID and keyboard convention.
pub fn shortcut_row<P: crate::Palette>(
    palette: P,
    title: impl Into<SharedString>,
    selected: impl Fn() -> bool + Copy + 'static,
    keys: impl Fn() -> Option<Vec<String>> + Copy + 'static,
    unassigned: impl Into<SharedString>,
) -> crate::button::SurfaceButton<P> {
    let title = title.into();
    let unassigned = unassigned.into();
    let missing = unassigned.clone();
    let spoken = title.clone();
    crate::button::surface_button(palette)
        .spoken(move || {
            format!(
                "{} {}",
                spoken,
                keys().map_or_else(|| missing.to_string(), |v| v.join("+"))
            )
            .into()
        })
        .selected(selected)
        .height(38.)
        .padding(14., 0.)
        .justify_between()
        .fill(move || {
            let p = palette();
            if selected() {
                p.tinted(p.primary)
            } else {
                p.panel
            }
        })
        .border_color(move || {
            let p = palette();
            if selected() {
                p.primary.opacity(0.35)
            } else {
                p.panel.opacity(0.)
            }
        })
        .child(
            text(title)
                .min_w_0()
                .flex_1()
                .truncate()
                .text_size(crate::scaled_text(14.5))
                .text_color(move || palette().text),
        )
        .child(dynamic(move || match keys() {
            Some(parts) => keycap_parts(
                parts,
                move || {
                    let p = palette();
                    KeycapColors {
                        bg: p.raised,
                        border: p.border,
                        text: p.text,
                    }
                },
                || px(5.).into(),
            ),
            None => text(unassigned.clone())
                .text_size(crate::scaled_text(13.5))
                .text_color(move || palette().error)
                .into_element(),
        }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shortcuts_keep_invalid_input_and_literal_plus() {
        assert_eq!(key_parts("bad+shortcut"), ["bad+shortcut"]);
        assert_eq!(key_parts("Ctrl++"), ["Ctrl++"]);
        assert_eq!(key_parts("plus"), ["="]);
        if cfg!(target_vendor = "apple") {
            assert_eq!(key_parts("mod+shift+p"), ["⇧⌘P"]);
            assert_eq!(key_parts("mod+plus"), ["⌘="]);
        } else {
            assert_eq!(key_parts("mod+shift+p"), ["Ctrl", "Shift", "P"]);
            assert_eq!(key_parts("mod+plus"), ["Ctrl", "="]);
        }
    }
}
