//! Panel positions in logical screen points. No space is reserved in the tiling area.
use lattide_config::Widget;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Panel {
    Switcher,
    Calendar,
    Volume,
}
impl Panel {
    pub fn widget(self) -> Widget {
        match self {
            Self::Switcher => Widget::Title,
            Self::Calendar => Widget::Clock,
            Self::Volume => Widget::Volume,
        }
    }
    pub fn mode(self) -> &'static str {
        match self {
            Self::Switcher => "switcher",
            Self::Calendar => "calendar",
            Self::Volume => "volume",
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
    pub fn bounds(self, pinned: bool) -> [f32; 4] {
        self.fit(420., 484., pinned)
    }
    pub fn place(self, panel: Panel, pinned: bool) -> [f32; 4] {
        match panel {
            Panel::Switcher => self.bounds(pinned),
            Panel::Calendar => self.fit(364., 384., false),
            Panel::Volume => self.fit(360., 156., false),
        }
    }
    fn fit(self, w: f32, h: f32, pinned: bool) -> [f32; 4] {
        let gap = 8.;
        let left = self.left + gap;
        let top = self.top + gap;
        let width = (self.right - gap - left).clamp(1., w);
        let height = (self.bottom - gap - top).max(1.);
        let end = (self.right - gap - width).max(left);
        if pinned {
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
    let mut a = Anchor {
        center: 820.,
        top: 60.,
        bottom: 940.,
        left: 20.,
        right: 1620.,
    };
    assert_eq!(a.bounds(false), [610., 68., 420., 484.]);
    a.center = 40.;
    assert_eq!(a.bounds(false)[0], 28.);
    assert_eq!(a.bounds(true), [1192., 68., 420., 864.]);
    a.center = 1610.;
    assert_eq!(a.bounds(false)[0], 1192.);
    assert_eq!(a.place(Panel::Calendar, false), [1248., 68., 364., 384.]);
    assert_eq!(a.place(Panel::Volume, false), [1252., 68., 360., 156.]);
    a.right = 340.;
    a.bottom = 370.;
    assert_eq!(a.bounds(false), [28., 68., 304., 294.]);
}
