//! Shared desktop metrics in points. Host text and shape preferences stay live.
use crate::{TextScale, scaled_text};
use nsh_core::prelude::*;
pub use nsh_ui_palette::VisualStyle;

pub mod space {
    pub const XS: f32 = 4.;
    pub const SM: f32 = 8.;
    pub const MD: f32 = 12.;
    pub const LG: f32 = 16.;
    pub const XL: f32 = 24.;
    pub const XXL: f32 = 32.;
}

/// Navigation glyphs have a little more room than inline actions.
pub const NAV_ICON: f32 = 18.;
pub const LINE: f32 = 1.;
pub const RING: f32 = 2.;
pub(crate) const SEGMENT_INSET: f32 = 2.;
pub const DISABLED: f32 = 0.5;
pub const PROSE: f32 = 680.;
pub const FORM: f32 = 560.;
pub const FORM_LABEL: f32 = 136.;
pub const DATA: f32 = 1080.;
pub const SIDEBAR_MIN: f32 = 168.;
pub const SIDEBAR_DEFAULT: f32 = 208.;
pub const SIDEBAR_MAX: f32 = 288.;
pub const CONTENT_MIN: f32 = 400.;
pub const NARROW: f32 = 640.;
pub const SLIDER_FIELD: f32 = 300.;
pub const READOUT: f32 = 68.;
pub const FIELD: f32 = 228.;
pub const MENU_MIN: f32 = 168.;
pub const DIALOG: f32 = 440.;

/// A host preference for spacing. Independent of shape, text scale and the
/// local choice of a compact action, a regular control or a touch target.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Density {
    Compact,
    #[default]
    Standard,
    Comfortable,
}

impl Density {
    pub const ALL: [Self; 3] = [Self::Compact, Self::Standard, Self::Comfortable];
    pub fn id(self) -> &'static str {
        match self {
            Self::Compact => "compact",
            Self::Standard => "standard",
            Self::Comfortable => "comfortable",
        }
    }

    pub fn from_id(id: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|d| d.id() == id)
    }

    pub fn metrics(self) -> Metrics {
        match self {
            Self::Compact => Metrics {
                regular: 32.,
                action: 26.,
                header: 28.,
                row: 34.,
                padding: 10.,
                row_padding: 3.,
                gap: space::SM,
                field_gap: space::MD,
                inset: space::LG,
                narrow_inset: space::MD,
            },
            Self::Standard => Metrics {
                regular: 36.,
                action: 28.,
                header: 32.,
                row: 40.,
                padding: space::MD,
                row_padding: space::XS,
                gap: space::MD,
                field_gap: space::LG,
                inset: space::XL,
                narrow_inset: space::LG,
            },
            Self::Comfortable => Metrics {
                regular: 40.,
                action: 32.,
                header: 36.,
                row: 48.,
                padding: 14.,
                row_padding: 6.,
                gap: space::LG,
                field_gap: 20.,
                inset: space::XXL,
                narrow_inset: space::LG,
            },
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Metrics {
    pub regular: f32,
    pub action: f32,
    pub header: f32,
    pub row: f32,
    pub padding: f32,
    pub row_padding: f32,
    pub gap: f32,
    pub field_gap: f32,
    pub inset: f32,
    pub narrow_inset: f32,
}

pub fn metrics() -> Metrics {
    global::<Density>().get().metrics()
}

pub fn style() -> VisualStyle {
    global::<VisualStyle>().get()
}

pub fn container_radius() -> Length {
    px(style().radii().container).into()
}

/// The gap between form sections tracks density independently of page padding.
pub fn section_gap() -> Length {
    px(metrics().field_gap + space::SM).into()
}

pub fn gap() -> Length {
    px(metrics().gap).into()
}

pub fn field_gap() -> Length {
    px(metrics().field_gap).into()
}

const EDITOR_HEIGHT: f32 = 320.;

/// Two fields, each with a label and a hint, and one row of actions.
/// Only text and controls grow with the text scale. Padding remains fixed.
pub(crate) fn editor_height() -> f32 {
    let extra = (global::<TextScale>().get().0 - 1.).max(0.);
    let lines =
        Type::Heading.metrics().1 + 2. * (Type::Label.metrics().1 + Type::Supporting.metrics().1);
    let base = Density::Standard.metrics();
    // Title and action padding plus the gap between the two fields.
    EDITOR_HEIGHT
        + extra * lines
        + 3. * (ControlSize::Regular.height_points() - base.regular)
        + 5. * (metrics().field_gap - base.field_gap)
}

/// Short title, two lines of consequences (three when narrow) and actions.
/// Longer translations scroll inside the body without moving the actions.
pub(crate) fn confirmation_height() -> f32 {
    let lines = if narrow() { 3. } else { 2. };
    let text = Type::Heading.metrics().1 + lines * Type::Body.metrics().1;
    (text * global::<TextScale>().get().0).ceil()
        + ControlSize::Regular.height_points()
        + 4. * metrics().field_gap
        + 2. * (space::XS + LINE)
}

/// Scope responsive decisions to the measured content pane. Standalone
/// pages fall back to the window until an actual pane has been laid out.
#[derive(Clone, Copy)]
pub(crate) struct PaneWidth(pub Signal<f32>);

pub fn content_width() -> f32 {
    use_context::<PaneWidth>()
        .map(|width| width.0.get())
        .filter(|w| *w > 0.)
        .unwrap_or_else(|| window().width.0)
}

/// Give the page header room to wrap before the title and its actions collide.
pub fn narrow() -> bool {
    content_width() < NARROW * global::<TextScale>().get().0.max(1.)
}

/// A dialog or nested editor can be narrower than the containing page.
/// Measure the row itself so pre-built fields also see their allocated width.
pub(crate) fn stack_field(width: f32) -> bool {
    narrow() || (width > 0. && width < FORM * global::<TextScale>().get().0.max(1.))
}

pub fn page_inset() -> Length {
    let m = metrics();
    px(if narrow() { m.narrow_inset } else { m.inset }).into()
}

/// Four full-width characters, chip padding, lane insets and borders.
pub(crate) fn lane_min_width() -> f32 {
    let glyph = (Type::Data.metrics().0 * global::<TextScale>().get().0).round();
    4. * glyph + 2. * (space::XS + space::SM + LINE)
}

pub(crate) const WIDE_EDITOR_HEIGHT: f32 = 780.;

/// Align short result labels up to three full-width glyphs plus badge insets.
pub(crate) fn result_badge_min() -> Length {
    let glyph = (Type::Caption.metrics().0 * global::<TextScale>().get().0).round();
    px(3. * glyph + 2. * space::SM).into()
}

pub fn radius() -> f32 {
    style().radii().control
}
pub fn overlay_radius() -> Length {
    px(style().radii().overlay).into()
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Type {
    /// Counts and short metadata only.
    Caption,
    /// Instructions, explanations and validation messages.
    Supporting,
    /// Field labels and column headers.
    Label,
    Body,
    /// Readouts and tabular values. Only digits use fixed advances.
    Data,
    /// Setting names, row titles and commands.
    Emphasis,
    Section,
    Heading,
    Title,
}

impl Type {
    fn metrics(self) -> (f32, f32, FontWeight) {
        match self {
            Self::Caption => (12., 18., FontWeight::NORMAL),
            Self::Supporting => (13., 20., FontWeight::NORMAL),
            Self::Label => (13., 18., FontWeight::MEDIUM),
            Self::Body => (14., 22., FontWeight::NORMAL),
            Self::Data => (14., 20., FontWeight::NORMAL),
            Self::Emphasis => (14., 20., FontWeight::MEDIUM),
            Self::Section => (16., 24., FontWeight::SEMIBOLD),
            Self::Heading => (18., 26., FontWeight::SEMIBOLD),
            Self::Title => (22., 30., FontWeight::SEMIBOLD),
        }
    }

    pub(crate) fn line_height(self) -> nsh_core::LineHeight {
        let (size, line, _) = self.metrics();
        nsh_core::LineHeight::Multiple(line / size)
    }

    #[cfg(feature = "code-editor")]
    pub(crate) fn editor_metrics(self) -> (f32, f32) {
        let (size, line, _) = self.metrics();
        let factor = global::<TextScale>().get().0;
        ((size * factor).round(), (line * factor).round())
    }

    pub fn apply(self, content: impl IntoReactive<SharedString>) -> nsh_core::element::Text {
        let (size, _, weight) = self.metrics();
        let label = text(content)
            .text_size(scaled_text(size))
            .line_height(self.line_height())
            .font_weight(weight);
        match self {
            Self::Data | Self::Caption => label.tabular_nums(),
            _ => label,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ControlSize {
    Compact,
    #[default]
    Regular,
    Large,
}

impl ControlSize {
    pub fn height(self) -> Length {
        px(self.height_points()).into()
    }
    pub(crate) fn height_points(self) -> f32 {
        let m = metrics();
        let base = match self {
            Self::Compact => m.action,
            Self::Regular => m.regular,
            Self::Large => 48.,
        };
        let text = self.font() * global::<TextScale>().get().0;
        base.max((text * 1.5).ceil() + if self == Self::Compact { 6. } else { space::SM })
    }

    pub fn padding(self) -> f32 {
        match self {
            Self::Compact => metrics().padding - space::XS,
            Self::Regular => metrics().padding,
            Self::Large => space::LG,
        }
    }
    pub(crate) fn typography(self) -> Type {
        match self {
            Self::Compact => Type::Label,
            Self::Regular => Type::Data,
            Self::Large => Type::Section,
        }
    }

    pub fn font(self) -> f32 {
        self.typography().metrics().0
    }
    pub fn icon(self) -> f32 {
        match self {
            Self::Compact => 14.,
            Self::Regular => 16.,
            Self::Large => 20.,
        }
    }
    pub fn radius(self) -> Length {
        let r = style().radii();
        px(if self == Self::Compact {
            r.small
        } else {
            r.control
        })
        .into()
    }
}
