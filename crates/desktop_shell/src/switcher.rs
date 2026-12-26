//! Panel positions in logical screen points. No space is reserved in the tiling area.
use lattide_config::{PanelSettings, PanelWidth, Widget};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Panel {
    Switcher,
    Calendar,
    Volume,
    Custom(lattide_config::WidgetId, bool),
}
impl Panel {
    pub fn width(self, width: PanelWidth) -> f32 {
        let standard = match self {
            Self::Switcher | Self::Custom(..) => 420.,
            Self::Calendar => 364.,
            Self::Volume => 360.,
        };
        match width {
            PanelWidth::Compact => standard - 32.,
            PanelWidth::Standard => standard,
            PanelWidth::Wide => standard + 56.,
        }
    }
    pub fn widget(self) -> Widget {
        match self {
            Self::Switcher => Widget::Title,
            Self::Calendar => Widget::Clock,
            Self::Volume => Widget::Volume,
            Self::Custom(id, _) => Widget::Custom(id),
        }
    }
    pub fn mode(self) -> &'static str {
        match self {
            Self::Switcher => "switcher",
            Self::Calendar => "calendar",
            Self::Volume => "volume",
            Self::Custom(..) => "widget",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Anchor {
    pub center: f32,
    pub top: f32,
    pub bottom: f32,
    pub left: f32,
    pub right: f32,
}

impl Anchor {
    pub fn place(self, panel: Panel, pinned: bool, settings: PanelSettings) -> [f32; 4] {
        let w = panel.width(settings.width);
        let h = match panel {
            Panel::Switcher | Panel::Custom(..) => 484.,
            Panel::Calendar => 336.,
            Panel::Volume => 96.,
        };
        let gap = f32::from(settings.gap);
        // Leave space for the native minimum width on narrow work areas.
        let side = gap.min(((self.right - self.left - 300.) / 2.).max(0.));
        let left = self.left + side;
        let top = self.top + gap;
        let width = (self.right - side - left).clamp(1., w);
        let height = (self.bottom - gap - top).max(1.);
        let end = (self.right - side - width).max(left);
        if pinned && matches!(panel, Panel::Switcher | Panel::Custom(..)) {
            [end, top, width, height]
        } else {
            [
                (self.center - width / 2.).clamp(left, end),
                top,
                width,
                height.min(h),
            ]
        }
    }
}

#[cfg(test)]
#[test]
fn tracks_title_clamps_to_work_area_and_pins_on_the_right() {
    let style = PanelSettings::default();
    let mut a = Anchor {
        center: 820.,
        top: 60.,
        bottom: 940.,
        left: 20.,
        right: 1620.,
    };
    assert_eq!(
        a.place(Panel::Switcher, false, style),
        [610., 68., 420., 484.]
    );
    a.center = 40.;
    assert_eq!(a.place(Panel::Switcher, false, style)[0], 28.);
    assert_eq!(
        a.place(Panel::Switcher, true, style),
        [1192., 68., 420., 864.]
    );
    a.center = 1610.;
    assert_eq!(a.place(Panel::Switcher, false, style)[0], 1192.);
    assert_eq!(
        a.place(Panel::Calendar, false, style),
        [1248., 68., 364., 336.]
    );
    assert_eq!(
        a.place(Panel::Volume, false, style),
        [1252., 68., 360., 96.]
    );
    let mut custom = PanelSettings {
        gap: 24,
        width: PanelWidth::Wide,
        accent_line: true,
    };
    assert_eq!(
        a.place(Panel::Switcher, true, custom),
        [1120., 84., 476., 832.]
    );
    assert_eq!(
        a.place(Panel::Volume, false, custom),
        [1180., 84., 416., 96.]
    );
    custom.width = PanelWidth::Compact;
    assert_eq!(
        a.place(Panel::Calendar, false, custom),
        [1264., 84., 332., 336.]
    );
    a.right = 340.;
    assert_eq!(
        a.place(Panel::Switcher, true, custom),
        [30., 84., 300., 832.]
    );
    a.bottom = 370.;
    assert_eq!(
        a.place(Panel::Switcher, false, style),
        [28., 68., 304., 294.]
    );
}
