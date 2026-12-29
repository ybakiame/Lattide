use super::{AdaptiveColor, SegmentColors, mix};

/// Amount of foreground mixed into an opaque control surface.
pub mod wash {
    pub const HOVER: f32 = 0.06;
    pub const PRESS: f32 = 0.12;
    // Accent and foreground are closer than background and foreground.
    pub const PRIMARY_HOVER: f32 = 0.15;
    pub const PRIMARY_PRESS: f32 = 0.30;
}

/// Opacity of a semantic fill over its surrounding surface.
pub mod tint {
    pub const REST: f32 = 0.14;
    // Foreground and fill share a hue on semantic actions.
    pub const HOVER: f32 = 0.18;
}

#[derive(Clone, Copy, PartialEq)]
pub struct SurfacePalette {
    pub background: AdaptiveColor,
    pub sidebar: AdaptiveColor,
    pub panel: AdaptiveColor,
    pub raised: AdaptiveColor,
    pub inset: AdaptiveColor,
    pub text: AdaptiveColor,
    pub muted: AdaptiveColor,
    pub border: AdaptiveColor,
    pub hairline: AdaptiveColor,
    pub primary: AdaptiveColor,
    pub on_primary: AdaptiveColor,
    pub warning: AdaptiveColor,
    pub error: AdaptiveColor,
    pub success: AdaptiveColor,
    pub danger: AdaptiveColor,
    pub on_danger: AdaptiveColor,
}

impl SurfacePalette {
    pub fn hover(self, base: AdaptiveColor) -> AdaptiveColor {
        mix(base, self.text, wash::HOVER)
    }

    pub fn press(self, base: AdaptiveColor) -> AdaptiveColor {
        mix(base, self.text, wash::PRESS)
    }

    pub fn primary_hover(self) -> AdaptiveColor {
        mix(self.primary, self.text, wash::PRIMARY_HOVER)
    }

    pub fn primary_press(self) -> AdaptiveColor {
        mix(self.primary, self.text, wash::PRIMARY_PRESS)
    }

    pub fn tinted(self, role: AdaptiveColor) -> AdaptiveColor {
        role.opacity(tint::REST)
    }

    pub fn tinted_hover(self, role: AdaptiveColor) -> AdaptiveColor {
        role.opacity(tint::HOVER)
    }

    pub fn segment_colors(self) -> SegmentColors {
        SegmentColors {
            track: self.inset,
            surface: self.panel,
        }
    }
}

/// Dim the host behind a modal in either appearance.
pub fn scrim() -> AdaptiveColor {
    AdaptiveColor::rgb(0, 0).opacity(0.36)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn washes_move_toward_ink_and_tints_preserve_the_role() {
        let base = AdaptiveColor::rgb(0xffffff, 0);
        let ink = AdaptiveColor::rgb(0, 0xffffff);
        let p = SurfacePalette {
            background: base,
            sidebar: base,
            panel: base,
            raised: base,
            inset: AdaptiveColor::rgb(0xeeeeee, 0x111111),
            text: ink,
            muted: ink,
            border: ink,
            hairline: ink,
            primary: AdaptiveColor::rgb(0x224466, 0xaabbff),
            on_primary: base,
            warning: ink,
            error: ink,
            success: ink,
            danger: ink,
            on_danger: base,
        };
        let hover = p.hover(p.inset);
        let press = p.press(p.inset);
        assert!(
            p.inset.light.l > hover.light.l
                && hover.light.l > press.light.l
                && press.light.l > ink.light.l
        );
        assert!(
            p.inset.dark.l < hover.dark.l
                && hover.dark.l < press.dark.l
                && press.dark.l < ink.dark.l
        );
        assert!(p.tinted(p.primary) == p.primary.opacity(0.14));
        assert!(p.tinted_hover(p.primary) == p.primary.opacity(0.18));
        let colors = p.segment_colors();
        assert!(colors.track == p.inset && colors.surface == p.panel);
    }
}
