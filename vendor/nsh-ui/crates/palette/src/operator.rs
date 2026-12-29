//! Presentation-only theme collection. Geometry, typography and data never vary by theme.
mod custom;
pub use custom::CustomTheme;
pub use nsh_ui_color as oklch;

const SEA_SALT_DEEP: u32 = 0x426783;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ThemeId {
    /// Deep sea salt blue on light surfaces, sea salt blue on dark surfaces.
    #[default]
    SeaSalt,
    Graphite,
    Teal,
    Linen,
    Ink,
    /// The operator's own: every role derived from primary, optional supporting color, background and text.
    Custom,
}
impl ThemeId {
    /// Shared desktop chooser. Product brand palettes live in the product resolver.
    pub const PRESETS: [Self; 5] = [
        Self::SeaSalt,
        Self::Graphite,
        Self::Teal,
        Self::Linen,
        Self::Ink,
    ];
    pub const ALL: [Self; 6] = [
        Self::SeaSalt,
        Self::Graphite,
        Self::Teal,
        Self::Linen,
        Self::Ink,
        Self::Custom,
    ];
    pub fn name(self) -> &'static str {
        match self {
            Self::SeaSalt => "Sea Salt",
            Self::Graphite => "Graphite",
            Self::Teal => "Teal",
            Self::Linen => "Linen",
            Self::Ink => "Ink",
            Self::Custom => "Custom",
        }
    }
    /// The stable id used by `--theme` and the saved appearance.
    pub fn id(self) -> &'static str {
        match self {
            Self::SeaSalt => "sea-salt",
            Self::Graphite => "graphite",
            Self::Teal => "teal",
            Self::Linen => "linen",
            Self::Ink => "ink",
            Self::Custom => "custom",
        }
    }
    pub fn from_id(id: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|t| t.id() == id)
    }
    /// Resolve optional host overrides, preserving the preset when none are set.
    /// An accent alone keeps the original surfaces. A floor seed rebuilds the
    /// surface hierarchy for this appearance. High contrast always wins.
    pub fn tinted(
        self,
        dark: bool,
        contrast: bool,
        accent: Option<u32>,
        background: Option<u32>,
    ) -> Colors {
        let mut base = self.colors(&CustomTheme::default(), dark, contrast);
        if contrast {
            return base;
        }
        if let Some(background) = background {
            return CustomTheme {
                accent: accent.unwrap_or(base.accent),
                background,
                text: base.text,
                support: None,
            }
            .colors(dark);
        }
        if let Some(color) = accent {
            let surfaces = [
                base.background,
                base.sidebar,
                base.panel,
                base.raised,
                base.inset,
            ];
            base.accent = oklch::legible(color, &surfaces, 4.5, dark);
            base.on_accent = oklch::ink_on(base.accent);
        }
        base
    }
    /// This theme's colors; `custom` holds the seeds [`ThemeId::Custom`] derives from.
    pub fn colors(self, custom: &CustomTheme, dark: bool, contrast: bool) -> Colors {
        if contrast {
            return Colors {
                background: 0,
                sidebar: 0,
                panel: 0,
                raised: 0,
                inset: 0,
                text: 0xffffff,
                muted: 0xffffff,
                border: 0xffffff,
                hairline: 0xffffff,
                accent: 0x00ffff,
                on_accent: 0,
                warning: 0xffff00,
                error: 0xffb0b0,
                success: 0xaaffaa,
                danger: 0xff9e9e,
                danger_foreground: 0,
            };
        }
        if self == Self::Custom {
            return custom.colors(dark);
        }
        use std::sync::OnceLock;
        static CACHE: [[OnceLock<Colors>; 2]; ThemeId::PRESETS.len()] =
            [const { [const { OnceLock::new() }; 2] }; ThemeId::PRESETS.len()];
        let index = Self::PRESETS
            .iter()
            .position(|&id| id == self)
            .expect("desktop preset");
        *CACHE[index][usize::from(dark)].get_or_init(|| self.preset(dark))
    }

    /// Keep the same OKLCH steps and status hues as custom palettes. Give each
    /// appearance its own floor and accent so dark mode can use a softer tint.
    fn preset(self, dark: bool) -> Colors {
        let (accent, background, support, ink, on_accent) = match (self, dark) {
            (Self::SeaSalt, false) => (SEA_SALT_DEEP, 0xf5f7f9, 0xa9bbc9, 0x1d2933, 0xffffff),
            (Self::SeaSalt, true) => (0x98b4c8, 0x14191d, 0x92a9ba, 0xdce5eb, 0x1d2933),
            (Self::Graphite, false) => (0x635891, 0xf7f6f9, 0xb6aecb, 0x292733, 0xffffff),
            (Self::Graphite, true) => (0xb9afe0, 0x19181d, 0xaaa3bf, 0xe4e1ed, 0x262138),
            (Self::Teal, false) => (0x286b66, 0xf3f7f6, 0x93bdb3, 0x1b2c2a, 0xffffff),
            (Self::Teal, true) => (0x87bfb6, 0x131b1a, 0x8bbab1, 0xdbe9e5, 0x162c29),
            (Self::Linen, false) => (0x695c43, 0xf1eee5, 0xc0ae8e, 0x332f29, 0xfcf9f0),
            (Self::Linen, true) => (0xcdb994, 0x1d1c19, 0xbca888, 0xe0dace, 0x30291f),
            (Self::Ink, false) => (0x414240, 0xe8e9e5, 0xb2b3af, 0x262724, 0xf4f4ef),
            (Self::Ink, true) => (0xc3c3c0, 0x20211f, 0xb2b3af, 0xe2e3df, 0x242522),
            (Self::Custom, _) => unreachable!("caller provides custom seeds"),
        };
        let seed = CustomTheme {
            accent,
            background,
            support: Some(support),
            text: ink,
        };
        let mut colors = seed.colors(dark);
        colors.on_accent = on_accent;
        // Leave room for the focus tint and pressed wash under secondary actions.
        colors.muted = oklch::legible(colors.muted, &[colors.inset], 5.5, dark);
        colors
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Colors {
    /// The page floor.
    pub background: u32,
    /// The sidebar and the title bar above it.
    pub sidebar: u32,
    /// Cards, lists and input fills.
    pub panel: u32,
    /// Everything that floats: dialogs, sheets, toasts, menus, popovers.
    pub raised: u32,
    /// Control fills and the selected row.
    pub inset: u32,
    pub text: u32,
    pub muted: u32,
    /// Boundaries the user interacts with (inputs, focus); at least 3:1.
    pub border: u32,
    /// Decorative edges and dividers; never the only boundary of a control.
    pub hairline: u32,
    pub accent: u32,
    pub on_accent: u32,
    pub warning: u32,
    pub error: u32,
    pub success: u32,
    /// Destructive action fill (a danger button, an armed destructive control).
    pub danger: u32,
    /// Foreground on `danger`; also the danger border/text on a surface.
    pub danger_foreground: u32,
}

#[test]
fn preset_overrides_preserve_the_floor_and_accessible_ink() {
    for id in ThemeId::PRESETS {
        for dark in [true, false] {
            let base = id.colors(&Default::default(), dark, false);
            assert_eq!(id.tinted(dark, false, None, None), base);
            for seed in [0, 0xffffff, 0xfeba11] {
                let c = id.tinted(dark, false, Some(seed), None);
                assert_eq!(c.background, base.background);
                assert_eq!(
                    id.tinted(dark, true, Some(seed), Some(seed)),
                    id.colors(&Default::default(), dark, true)
                );
                for p in [c, id.tinted(dark, false, Some(seed), Some(seed))] {
                    for floor in [
                        p.background,
                        p.sidebar,
                        p.panel,
                        p.raised,
                        p.inset,
                        p.on_accent,
                    ] {
                        assert!(oklch::ratio(p.accent, floor) >= 4.5);
                    }
                }
            }
        }
    }
}
