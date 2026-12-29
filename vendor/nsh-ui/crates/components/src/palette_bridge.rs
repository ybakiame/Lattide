use crate::{SliderColors, SurfacePalette};
use nsh_core::prelude::AdaptiveColor;
use nsh_ui_palette::operator::{Colors, ThemeId};

/// Desktop defaults for a host without an explicit theme or high-contrast override.
pub fn default_palette() -> SurfacePalette {
    let [light, dark] =
        [false, true].map(|dark| ThemeId::default().colors(&Default::default(), dark, false));
    operator_palette_pair(&light, &dark)
}

/// Pin both appearances to a single resolved palette.
pub fn operator_palette(colors: &Colors) -> SurfacePalette {
    operator_palette_pair(colors, colors)
}

/// Preserve both appearances so NSH can switch them without rebuilding the tree.
pub fn operator_palette_pair(light: &Colors, dark: &Colors) -> SurfacePalette {
    let pair = AdaptiveColor::rgb;
    SurfacePalette {
        background: pair(light.background, dark.background),
        sidebar: pair(light.sidebar, dark.sidebar),
        panel: pair(light.panel, dark.panel),
        raised: pair(light.raised, dark.raised),
        inset: pair(light.inset, dark.inset),
        text: pair(light.text, dark.text),
        muted: pair(light.muted, dark.muted),
        border: pair(light.border, dark.border),
        hairline: pair(light.hairline, dark.hairline),
        primary: pair(light.accent, dark.accent),
        on_primary: pair(light.on_accent, dark.on_accent),
        warning: pair(light.warning, dark.warning),
        error: pair(light.error, dark.error),
        success: pair(light.success, dark.success),
        danger: pair(light.danger, dark.danger),
        on_danger: pair(light.danger_foreground, dark.danger_foreground),
    }
}

pub fn slider_colors(p: SurfacePalette) -> SliderColors {
    SliderColors {
        track: p.inset,
        border: p.border,
        primary: p.primary,
        thumb: p.raised,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn desktop_defaults_follow_the_system_appearance() {
        let p = default_palette();
        assert!(p.primary == AdaptiveColor::rgb(0x426783, 0x98b4c8));
        assert!(p.on_primary == AdaptiveColor::rgb(0xffffff, 0x1d2933));
    }

    #[test]
    fn desktop_actions_and_focused_rows_remain_legible() {
        for id in ThemeId::PRESETS {
            for dark in [false, true] {
                let c = id.colors(&Default::default(), dark, false);
                let p = operator_palette(&c);
                let check = |ink, fill: AdaptiveColor| {
                    let rgb = nsh_core::Color::from(fill.light).0 >> 8;
                    let ratio = nsh_ui_color::ratio(ink, rgb);
                    assert!(
                        ratio >= 4.5,
                        "{id:?} dark={dark} {ink:06x} on {rgb:06x} = {ratio}"
                    );
                };
                for bg in [p.primary, p.primary_hover(), p.primary_press()] {
                    check(c.on_accent, bg);
                }
                let focus = nsh_ui_theme::mix(p.background, p.primary, crate::tint::REST);
                check(c.accent, focus);
                for bg in [focus, p.hover(p.background), p.press(p.background)] {
                    check(c.muted, bg);
                }
            }
        }
    }

    #[test]
    fn fixed_and_paired_modes_keep_semantic_roles() {
        for id in ThemeId::ALL {
            for contrast in [false, true] {
                let [l, d] =
                    [false, true].map(|dark| id.colors(&Default::default(), dark, contrast));
                let p = operator_palette_pair(&l, &d);
                assert!(p.primary == AdaptiveColor::rgb(l.accent, d.accent));
                assert!(p.on_primary == AdaptiveColor::rgb(l.on_accent, d.on_accent));
                assert!(
                    p.on_danger == AdaptiveColor::rgb(l.danger_foreground, d.danger_foreground)
                );
                assert!(p.hairline == AdaptiveColor::rgb(l.hairline, d.hairline));
                let fixed = operator_palette(&d);
                assert!(fixed.text.light == p.text.dark && fixed.text.dark == p.text.dark);
                let slider = slider_colors(p);
                assert!(slider.track == p.inset && slider.thumb == p.raised);
                assert!(slider.primary == p.primary && slider.border == p.border);
            }
        }
    }
}

#[cfg(test)]
mod contrast {
    use super::*;
    use nsh_ui_color::{channels, pack, ratio};

    // Composite the role over its actual host surface before testing its ink.
    fn overlay(base: u32, role: u32, amount: f32) -> u32 {
        let bg = channels(base);
        let fg = channels(role);
        pack(std::array::from_fn(|i| {
            bg[i] + (fg[i] - bg[i]) * f64::from(amount)
        }))
    }

    #[test]
    fn semantic_text_survives_tinted_surfaces_in_both_appearances() {
        for id in ThemeId::ALL {
            for dark in [false, true] {
                let c = id.colors(&Default::default(), dark, false);
                let check = |ink, fill, minimum| {
                    let actual = ratio(ink, fill);
                    assert!(
                        actual >= minimum,
                        "{id:?} dark={dark} {ink:06x} on {fill:06x} = {actual}"
                    );
                };
                for fill in [c.background, c.panel, c.inset, c.raised, c.sidebar] {
                    check(c.muted, fill, 4.5);
                    check(c.border, fill, 3.);
                    check(c.accent, fill, 3.);
                }
                for base in [c.background, c.panel, c.raised] {
                    for role in [c.warning, c.success, c.danger, c.accent] {
                        check(role, overlay(base, role, crate::tint::REST), 4.5);
                    }
                    check(c.danger, overlay(base, c.danger, crate::tint::HOVER), 4.5);
                }
            }
        }
    }
}
