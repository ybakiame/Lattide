//! Panel positions in logical screen points. No space is reserved in the tiling area.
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
        let gap = 8.;
        let left = self.left + gap;
        let top = self.top + gap;
        let width = (self.right - gap - left).clamp(1., 420.);
        let height = (self.bottom - gap - top).max(1.);
        let end = (self.right - gap - width).max(left);
        if pinned {
            [end, top, width, height]
        } else {
            [
                (self.center - width / 2.).clamp(left, end),
                top,
                width,
                height.min(484.),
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
    a.right = 340.;
    a.bottom = 370.;
    assert_eq!(a.bounds(false), [28., 68., 304., 294.]);
}
