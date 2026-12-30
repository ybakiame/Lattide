//! Desktop spacing data. The host owns preference storage and defaults.
pub mod space {
    pub const XS: f32 = 4.;
    pub const SM: f32 = 8.;
    pub const MD: f32 = 12.;
    pub const LG: f32 = 16.;
    pub const XL: f32 = 24.;
    pub const XXL: f32 = 32.;
}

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

#[test]
fn stable_density_ids() {
    for (density, id) in Density::ALL
        .into_iter()
        .zip(["compact", "standard", "comfortable"])
    {
        assert_eq!(density.id(), id);
        assert_eq!(Density::from_id(id), Some(density));
    }
    assert_eq!(Density::from_id("unknown"), None);
}
