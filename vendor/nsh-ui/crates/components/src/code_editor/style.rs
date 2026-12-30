use crate::{Palette, SurfacePalette, mix};
use nsh_base::{EditorStyles, text_view::PartStyle};
use nsh_core::element::{StyleRefinement, set_tokens, tokens};
use nsh_core::prelude::*;

// The editor and the code blocks in TextView share the surface's syntax tokens.
// Pick the contrast direction from the actual panel, even for pinned themes.
fn readable(p: SurfacePalette, color: AdaptiveColor) -> AdaptiveColor {
    let adjust = |ink: Hsla, panel: Hsla, inset: Hsla, text: Hsla| {
        let rgb = |v| nsh_core::Color::from(v).0 >> 8;
        let surfaces = [rgb(panel), rgb(inset)];
        let lighter = nsh_ui_color::luminance(rgb(text)) > nsh_ui_color::luminance(surfaces[0]);
        nsh_ui_color::legible(rgb(ink), &surfaces, 4.5, lighter)
    };
    AdaptiveColor::rgb(
        adjust(color.light, p.panel.light, p.inset.light, p.text.light),
        adjust(color.dark, p.panel.dark, p.inset.dark, p.text.dark),
    )
}

fn syntax(p: SurfacePalette) -> [(&'static str, AdaptiveColor); 8] {
    [
        ("syntax-comment", p.muted),
        ("syntax-keyword", p.primary),
        ("syntax-operator", p.primary),
        ("syntax-string", p.success),
        ("syntax-number", p.warning),
        ("syntax-title", mix(p.primary, p.text, 0.22)),
        ("syntax-attribute", mix(p.text, p.primary, 0.35)),
        ("syntax-type", mix(p.primary, p.success, 0.5)),
    ]
    .map(|(name, color)| (name, readable(p, color)))
}

/// Follow the app's palette even if it overrides the OS appearance. Call once
/// per NSH surface. This also affects syntax in other editors and code blocks.
/// Omit this when the host already supplies its own NSH syntax tokens.
pub fn sync_syntax_palette(palette: impl Palette) {
    effect(move || {
        let colors = syntax(palette());
        let current = untracked(tokens);
        if colors
            .iter()
            .all(|(key, color)| current.color(key) == Some(*color))
        {
            return;
        }
        let mut updated = (*current).clone();
        for (key, color) in colors {
            updated.set_color(key, color);
        }
        set_tokens(updated);
    });
}

pub(super) fn parts(p: SurfacePalette) -> EditorStyles {
    let ink = |c| Some(PartStyle(StyleRefinement::default().text_color(c).into()));
    let fill = |c| Some(PartStyle(StyleRefinement::default().bg(c).into()));
    let mut parts = EditorStyles::default();
    parts.line = ink(p.text);
    parts.line_number = ink(p.muted);
    parts.active_line_number = ink(p.primary);
    parts.fold_marker = ink(p.muted);
    parts.fold_placeholder = ink(p.muted);
    parts.active_line = fill(p.inset);
    parts.caret = fill(p.text);
    parts.composition = ink(p.text);
    parts.indent_guide = fill(p.hairline);
    parts.selection = fill(p.tinted_hover(p.primary));
    parts.selection_handle = fill(p.primary);
    parts.search_match = fill(p.tinted_hover(p.warning));
    parts.current_search_match = fill(p.warning.opacity(0.4));
    parts.matching_bracket = Some(PartStyle(
        StyleRefinement::default().border_color(p.primary).into(),
    ));
    parts.completion_menu = Some(PartStyle(
        StyleRefinement::default()
            // NSH counts each full-width detail character as one monospace cell.
            .min_w(px(18. * crate::scale::Type::Supporting.editor_metrics().0))
            .bg(p.raised)
            .border_color(p.border)
            .text_color(p.text)
            .into(),
    ));
    parts.completion_documentation = parts.completion_menu.clone();
    parts.completion_item = ink(p.text);
    parts.selected_completion_item = fill(p.tinted(p.primary));
    parts.completion_match = ink(readable(p, p.primary));
    parts.completion_detail = ink(p.muted);
    parts.completion_kind = ink(p.muted);
    parts
}

#[cfg(test)]
mod tests {
    use super::*;
    use nsh_ui_palette::operator::ThemeId;

    #[test]
    fn syntax_is_legible_on_active_and_inactive_lines_in_both_appearances() {
        for theme in ThemeId::ALL {
            for contrast in [false, true] {
                let [light, dark] =
                    [false, true].map(|dark| theme.colors(&Default::default(), dark, contrast));
                let p = crate::operator_palette_pair(&light, &dark);
                for (key, color) in syntax(p) {
                    for (ink, base) in [(color.light, &light), (color.dark, &dark)] {
                        let rgb = nsh_core::Color::from(ink).0 >> 8;
                        assert!(
                            nsh_ui_color::least(rgb, &[base.panel, base.inset]) >= 4.5,
                            "{key}"
                        );
                    }
                }
            }
        }
    }
}
