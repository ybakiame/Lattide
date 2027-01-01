//! Panel positions in logical screen points. No space is reserved in the tiling area.
use lattide_config::widget_data::PanelAnchor;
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
    pub x: f32,
    pub align: PanelAnchor,
    pub top: f32,
    pub bottom: f32,
    pub left: f32,
    pub right: f32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum DockPosition {
    #[default]
    Anchor,
    Left,
    Center,
    Right,
}

impl DockPosition {
    pub fn pinned(self) -> bool {
        matches!(self, Self::Left | Self::Right)
    }
    pub fn initial(sidebar: bool) -> Self {
        if sidebar { Self::Right } else { Self::Anchor }
    }
}

#[cfg(any(windows, test))]
pub(crate) fn screen_info(
    [_, _, width, height]: [i32; 4],
    dpi: i32,
    [start, end]: [i32; 2],
    bar_bottom: i32,
    id: lattide_config::WidgetId,
    settings: PanelSettings,
) -> lattide_config::widget_data::ScreenInfo {
    let dpi = dpi.max(1) as u32;
    let points = |v: i32| ((v.max(0) as f32) * 96. / dpi as f32).round() as u32;
    let anchor = Anchor::from_pixels(
        start,
        PanelAnchor::Start,
        bar_bottom,
        [0, 0, width, height],
        dpi,
    );
    let panel = Panel::Custom(id, false);
    let bounds = |position| anchor.map_or([0.; 4], |a| a.place(panel, position, settings));
    let popup = bounds(DockPosition::Anchor);
    lattide_config::widget_data::ScreenInfo {
        width: points(width),
        height: points(height),
        scale_percent: (dpi * 100 + 48) / 96,
        anchor_start: points(start.min(width)),
        anchor_end: points(end.min(width)),
        panel_width: popup[2].floor() as u32,
        popup_max_height: popup[3].floor() as u32,
        sidebar_height: bounds(DockPosition::Right)[3].floor() as u32,
    }
}

#[test]
fn screen_info_is_local_and_scales_exactly_once() {
    let id = lattide_config::WidgetId::parse("player").unwrap();
    let info = |k| {
        screen_info(
            [-1200, 99, 320 * k, 400 * k],
            96 * k,
            [100 * k, 200 * k],
            36 * k,
            id,
            PanelSettings::default(),
        )
    };
    let a = info(1);
    assert_eq!(a.panel_width, 304);
    assert_eq!(a.popup_max_height, 348);
    assert_eq!(a.anchor_start, 100);
    assert_eq!(
        info(3),
        lattide_config::widget_data::ScreenInfo {
            scale_percent: 300,
            ..a
        }
    );
}

impl Anchor {
    #[cfg(any(windows, test))]
    pub(crate) fn from_pixels(
        x: i32,
        align: PanelAnchor,
        bar_bottom: i32,
        work: [i32; 4],
        dpi: u32,
    ) -> Option<Self> {
        let [left, top, right, bottom] = work;
        if dpi == 0 || right <= left || bottom <= top.max(bar_bottom) {
            return None;
        }
        let points = |v: i32| v as f32 * 96. / dpi as f32;
        Some(Self {
            x: points(x),
            align,
            top: points(top.max(bar_bottom)),
            bottom: points(bottom),
            left: points(left),
            right: points(right),
        })
    }

    // NSH lays out each display in points. Only offsets from its origin
    // use that display's DPI, never the origin of the virtual desktop.
    #[cfg(any(windows, test))]
    pub(crate) fn on_display(mut self, native: [i32; 2], logical: [f32; 2], dpi: u32) -> Self {
        let dx = logical[0] - native[0] as f32 * 96. / dpi as f32;
        let dy = logical[1] - native[1] as f32 * 96. / dpi as f32;
        self.x += dx;
        self.left += dx;
        self.right += dx;
        self.top += dy;
        self.bottom += dy;
        self
    }

    pub fn place(self, panel: Panel, position: DockPosition, settings: PanelSettings) -> [f32; 4] {
        let w = panel.width(settings.width);
        let h = match panel {
            Panel::Switcher | Panel::Custom(..) => 484.,
            Panel::Calendar => 336.,
            Panel::Volume => 464.,
        };
        let gap = f32::from(settings.gap);
        // Keep 300 points for content when possible on narrow work areas.
        let side = gap.min(((self.right - self.left - 300.) / 2.).max(0.));
        let left = self.left + side;
        let vertical_gap = gap.min(((self.bottom - self.top - 1.) / 2.).max(0.));
        let top = self.top + vertical_gap;
        let width = (self.right - side - left).clamp(1., w);
        let height = (self.bottom - vertical_gap - top).max(1.);
        let end = (self.right - side - width).max(left);
        if panel == Panel::Switcher && position == DockPosition::Center {
            let h = height.min(h);
            [(left + end) / 2., top + (height - h) / 2., width, h]
        } else if position.pinned() && matches!(panel, Panel::Switcher | Panel::Custom(..)) {
            [
                if position == DockPosition::Left
                    || (matches!(panel, Panel::Custom(..)) && self.align == PanelAnchor::Start)
                {
                    left
                } else {
                    end
                },
                top,
                width,
                height,
            ]
        } else {
            [
                match self.align {
                    PanelAnchor::Start => self.x,
                    PanelAnchor::Center => self.x - width / 2.,
                    PanelAnchor::End => self.x - width,
                }
                .clamp(left, end),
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
        x: 820.,
        align: PanelAnchor::Center,
        top: 60.,
        bottom: 940.,
        left: 20.,
        right: 1620.,
    };
    assert_eq!(
        a.place(Panel::Switcher, DockPosition::Anchor, style),
        [610., 68., 420., 484.]
    );
    a.x = 40.;
    assert_eq!(
        a.place(Panel::Switcher, DockPosition::Anchor, style)[0],
        28.
    );
    assert_eq!(
        a.place(Panel::Switcher, DockPosition::Right, style),
        [1192., 68., 420., 864.]
    );
    assert_eq!(
        a.place(Panel::Switcher, DockPosition::Left, style),
        [28., 68., 420., 864.]
    );
    assert_eq!(
        a.place(Panel::Switcher, DockPosition::Center, style),
        [610., 258., 420., 484.]
    );
    a.x = 1610.;
    assert_eq!(
        a.place(Panel::Switcher, DockPosition::Anchor, style)[0],
        1192.
    );
    assert_eq!(
        a.place(Panel::Calendar, DockPosition::Anchor, style),
        [1248., 68., 364., 336.]
    );
    assert_eq!(
        a.place(Panel::Volume, DockPosition::Anchor, style),
        [1252., 68., 360., 464.]
    );
    let mut custom = PanelSettings {
        gap: 24,
        width: PanelWidth::Wide,
        accent_line: true,
        ..Default::default()
    };
    assert_eq!(
        a.place(Panel::Switcher, DockPosition::Right, custom),
        [1120., 84., 476., 832.]
    );
    assert_eq!(
        a.place(Panel::Volume, DockPosition::Anchor, custom),
        [1180., 84., 416., 464.]
    );
    custom.width = PanelWidth::Compact;
    assert_eq!(
        a.place(Panel::Calendar, DockPosition::Anchor, custom),
        [1264., 84., 332., 336.]
    );
    a.right = 340.;
    assert_eq!(
        a.place(Panel::Switcher, DockPosition::Right, custom),
        [30., 84., 300., 832.]
    );
    a.bottom = 370.;
    assert_eq!(
        a.place(Panel::Switcher, DockPosition::Anchor, style),
        [28., 68., 304., 294.]
    );
}

#[cfg(test)]
#[test]
fn named_anchors_follow_the_bar_monitor_and_its_dpi() {
    use PanelAnchor::*;
    let work = [-2400, -600, 0, 840];
    let style = PanelSettings::default();
    let id = lattide_config::WidgetId::parse("now-playing").unwrap();
    let place = |align, position| {
        Anchor::from_pixels(-1200, align, -546, work, 144)
            .unwrap()
            .place(Panel::Custom(id, false), position, style)
    };
    assert_eq!(
        place(Center, DockPosition::Anchor),
        [-1010., -356., 420., 484.]
    );
    assert_eq!(place(Start, DockPosition::Anchor)[0], -800.);
    assert_eq!(place(End, DockPosition::Anchor)[0], -1220.);
    assert_eq!(
        place(Start, DockPosition::Right),
        [-1592., -356., 420., 908.]
    );
    assert_eq!(place(End, DockPosition::Right)[0], -428.);
    let shifted = Anchor::from_pixels(5000, Start, 60, [3840, 0, 6000, 2000], 192).unwrap();
    assert_eq!(
        shifted.place(Panel::Custom(id, false), DockPosition::Anchor, style),
        [2500., 38., 420., 484.]
    );
    for dpi in [96, 120, 144, 192] {
        let anchor = Anchor::from_pixels(-20, End, 30, [-360, 0, 0, 45], dpi).unwrap();
        for position in [
            DockPosition::Anchor,
            DockPosition::Left,
            DockPosition::Right,
        ] {
            let [x, y, w, h] = anchor.place(Panel::Custom(id, false), position, style);
            assert!(x >= anchor.left && x + w <= anchor.right + 0.01);
            assert!(y >= anchor.top && y + h <= anchor.bottom + 0.01);
        }
    }
    assert!(Anchor::from_pixels(0, Center, 0, work, 0).is_none());
    assert!(Anchor::from_pixels(0, Center, 900, work, 96).is_none());
}

#[test]
fn secondary_display_scales_local_offsets_only() {
    let a = Anchor::from_pixels(3065, PanelAnchor::Center, 36, [2560, 0, 6400, 2022], 288)
        .unwrap()
        .on_display([2560, 0], [2560., 0.], 288);
    assert!((a.left - 2560.).abs() < 0.001);
    assert!((a.right - 3840.).abs() < 0.001);
    assert!((a.x - 2560. - 505. / 3.).abs() < 0.001);
    let b = Anchor::from_pixels(-200, PanelAnchor::Center, -900, [-1600, -960, 0, 0], 192)
        .unwrap()
        .on_display([-1600, -960], [-800., -480.], 192);
    assert_eq!([b.left, b.top, b.right, b.bottom], [-800., -450., 0., 0.]);
}
