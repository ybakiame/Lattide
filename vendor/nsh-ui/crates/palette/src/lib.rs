//! Semantic palettes and visual styles shared across platform renderers.

mod assemble;
mod custom;
pub mod oklch;
mod presets;
pub use custom::CustomPalette;
pub use presets::preset_seed;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Color {
    pub r: f32,
    pub g: f32,
    pub b: f32,
    pub a: f32,
}
impl Color {
    fn alpha(self, a: f32) -> Self {
        Self { a, ..self }
    }
}

/// Lanpath product palettes for its cross-platform resolver.
/// For the shared desktop theme chooser use [`operator::ThemeId`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum ThemeId {
    Lanpath,
    Ocean,
    Teal,
    Custom,
}

impl ThemeId {
    pub const PRESETS: [ThemeId; 3] = [ThemeId::Lanpath, ThemeId::Ocean, ThemeId::Teal];

    pub const ALL: [ThemeId; 4] = [
        ThemeId::Lanpath,
        ThemeId::Ocean,
        ThemeId::Teal,
        ThemeId::Custom,
    ];

    pub fn id_name(self) -> &'static str {
        match self {
            ThemeId::Lanpath => "lanpath",
            ThemeId::Ocean => "ocean",
            ThemeId::Teal => "teal",
            ThemeId::Custom => "custom",
        }
    }

    pub fn from_id_name(name: &str) -> Self {
        ThemeId::ALL
            .into_iter()
            .find(|id| id.id_name() == name)
            .unwrap_or(ThemeId::Lanpath)
    }
}

pub fn palette(id: ThemeId, seed: CustomPalette, dark: bool) -> Vec<(&'static str, Color)> {
    match id {
        ThemeId::Custom => custom::derive_custom_palette(seed, dark),
        _ => assemble::assemble_palette(presets::preset_spec(id, dark), dark),
    }
}

pub mod density;
pub use density::Density;

mod style;
pub use style::{Style, resolve};

pub mod operator;

/// Shape is independent of the palette and system appearance.
#[derive(Default, Debug, Clone, Copy, PartialEq, Eq)]
pub enum VisualStyle {
    #[default]
    Standard,
    Soft,
    Minimal,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Radii {
    pub control: f32,
    pub small: f32,
    pub container: f32,
    pub overlay: f32,
}

impl VisualStyle {
    pub const ALL: [Self; 3] = [Self::Standard, Self::Soft, Self::Minimal];

    pub fn id(self) -> &'static str {
        match self {
            Self::Standard => "standard",
            Self::Soft => "soft",
            Self::Minimal => "minimal",
        }
    }
    pub fn from_id(id: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|style| style.id() == id)
    }
    pub fn radii(self) -> Radii {
        let [control, small, container, overlay] = match self {
            Self::Standard => [6., 4., 10., 12.],
            Self::Soft => [10., 8., 14., 16.],
            Self::Minimal => [3., 2., 4., 6.],
        };
        Radii {
            control,
            small,
            container,
            overlay,
        }
    }
}
