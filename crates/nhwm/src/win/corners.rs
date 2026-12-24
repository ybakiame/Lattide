// Window regions are owned by USER after SetWindowRgn succeeds. Only replace
// a region we can reconstruct exactly, including during watchdog recovery.
use super::*;
const SHAPE: *const u16 = w!("NHWM.CornerMask.1");

// Persist the strip mode with the mask so guard recovery does not depend
// on the current DWM state. Earlier masks kept the entire invisible gutter.
const ALIGNED: usize = 1 << 63;
const OUTLINE_ONLY: usize = 1 << 62;
struct Region(HRGN);
impl Drop for Region {
    fn drop(&mut self) {
        unsafe {
            DeleteObject(self.0);
        }
    }
}
// On success the caller owns this region until SetWindowRgn takes it.
pub(super) fn band_mask(area: Rect, radius: i32) -> HRGN {
    unsafe {
        let region = Region(CreateRectRgn(0, 0, 0, 0));
        let part = Region(CreateRectRgn(0, 0, 0, 0));
        if region.0.is_null() || part.0.is_null() {
            return null_mut();
        }
        for [x, y, w, h] in layers::backdrop_bands(area, radius) {
            if SetRectRgn(part.0, x, y, x + w, y + h) == 0
                || CombineRgn(region.0, region.0, part.0, RGN_OR) == 0
            {
                return null_mut();
            }
        }
        let result = region.0;
        std::mem::forget(region);
        result
    }
}
fn shape(code: usize) -> Option<Region> {
    let width = (code & 65535) as i32;
    let height = ((code >> 16) & 65535) as i32;
    let [l, t, r, b, radius] = [32, 38, 44, 50, 56].map(|shift| ((code >> shift) & 63usize) as i32);
    if radius == 0 || width - l - r < 2 * radius || height - t - b < 2 * radius {
        return None;
    }
    unsafe {
        let region = if code & ALIGNED != 0 {
            Region(band_mask([l, t, width - l - r, height - t - b], radius))
        } else {
            Region(CreateRoundRectRgn(
                l,
                t,
                width - r + 1,
                height - b + 1,
                2 * radius,
                2 * radius,
            ))
        };
        if region.0.is_null() {
            return None;
        }
        // Keep invisible native resize borders reachable along straight edges.
        let [left, top, right, bottom] = if code & OUTLINE_ONLY != 0 {
            [
                (l - 2).max(0),
                (t - 2).max(0),
                width - (r - 2).max(0),
                height - (b - 2).max(0),
            ]
        } else {
            [0, 0, width, height]
        };
        for (needed, rect) in [
            (l + r > 0, [left, t + radius, right, height - b - radius]),
            (t + b > 0, [l + radius, top, width - r - radius, bottom]),
        ] {
            if needed {
                let [x, y, x2, y2] = rect;
                let edge = Region(CreateRectRgn(x, y, x2, y2));
                if edge.0.is_null() || CombineRgn(region.0, region.0, edge.0, RGN_OR) == 0 {
                    return None;
                }
            }
        }
        Some(region)
    }
}
pub fn can_suppress(h: HWND) -> bool {
    unsafe {
        let r = Region(CreateRectRgn(0, 0, 0, 0));
        !r.0.is_null()
            && (GetWindowRgn(h, r.0) == 0
                || shape(GetPropW(h, SHAPE) as usize).is_some_and(|m| EqualRgn(m.0, r.0) != 0))
    }
}

// Switching off DWM non-client rendering can asynchronously install a
// legacy top-only rounding mask. Match the entire region, never just its box.
fn legacy_frame(h: HWND, current: &Region) -> bool {
    if !guard::frame_suppressed(h) {
        return false;
    }
    let Some([_, _, width, height]) = rect(h) else {
        return false;
    };
    unsafe {
        let top = Region(CreateRoundRectRgn(0, 0, width + 1, height + 1, 9, 9));
        let bottom = Region(CreateRectRgn(0, 9, width, height));
        !top.0.is_null()
            && !bottom.0.is_null()
            && CombineRgn(top.0, top.0, bottom.0, RGN_OR) != 0
            && EqualRgn(top.0, current.0) != 0
    }
}
pub fn update(h: HWND, visible: Rect, radius: i32) -> bool {
    let Some([x, y, w, height]) = rect(h) else {
        return false;
    };
    let [vx, vy, vw, vh] = visible;
    let margins = [vx - x, vy - y, w - (vx - x) - vw, height - (vy - y) - vh];
    if !(1..=65535).contains(&w)
        || !(1..=65535).contains(&height)
        || margins.iter().any(|v| !(0..64).contains(v))
    {
        return clear(h);
    }
    let radius = radius.min(vw / 2).min(vh / 2);
    if radius < 2 {
        return clear(h);
    }
    let mut code = w as usize | ((height as usize) << 16) | ((radius as usize) << 56);
    for (i, v) in margins.into_iter().enumerate() {
        code |= (v as usize) << (32 + 6 * i);
    }
    if guard::frame_suppressed(h) {
        code |= OUTLINE_ONLY;
    }
    apply(h, code | ALIGNED)
}
pub fn clear(h: HWND) -> bool {
    apply(h, 0)
}
fn apply(h: HWND, code: usize) -> bool {
    unsafe {
        let old = GetPropW(h, SHAPE) as usize;
        if old == code && code == 0 {
            return true;
        }
        if IsHungAppWindow(h) != 0 {
            return false;
        }
        let current = Region(CreateRectRgn(0, 0, 0, 0));
        if current.0.is_null() {
            return false;
        }
        if GetWindowRgn(h, current.0) != 0 {
            if shape(old).is_some_and(|mask| EqualRgn(mask.0, current.0) != 0) {
                if old == code {
                    return true;
                }
            } else if code == 0 || !legacy_frame(h, &current) {
                if old != 0 {
                    RemovePropW(h, SHAPE);
                }
                return code == 0;
            }
        } else if old != 0 {
            // The application explicitly removed the region. Do not fight it.
            RemovePropW(h, SHAPE);
            return code == 0;
        }
        if code == 0 {
            if SetWindowRgn(h, null_mut(), 1) == 0 {
                return false;
            }
            RemovePropW(h, SHAPE);
            return true;
        }
        let Some(mask) = shape(code) else {
            return false;
        };
        if SetPropW(h, SHAPE, code as HANDLE) == 0 {
            return false;
        }
        if SetWindowRgn(h, mask.0, 1) == 0 {
            if old == 0 {
                RemovePropW(h, SHAPE);
            } else {
                SetPropW(h, SHAPE, old as HANDLE);
            }
            return false;
        }
        std::mem::forget(mask);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hard_mask_transition_is_covered_by_opaque_stroke() {
        for radius in 2..=32usize {
            let (w, h) = (83usize, 72usize);
            let region = shape(w | h << 16 | radius << 56 | ALIGNED).unwrap();
            let mut pixels = vec![0; (w + 4) * (h + 4)];
            visual_effects::border::outline(&mut pixels, w + 4, h + 4, radius, 0xffffff);
            for y in 0..h {
                for x in 0..w {
                    let a = pixels[(y + 2) * (w + 4) + x + 2] >> 24;
                    if a == 255 {
                        continue;
                    }
                    let dx = (radius as f32 - x.min(w - 1 - x) as f32 - 0.5).max(0.);
                    let dy = (radius as f32 - y.min(h - 1 - y) as f32 - 0.5).max(0.);
                    let inside = unsafe { PtInRegion(region.0, x as i32, y as i32) != 0 };
                    assert_eq!(
                        inside,
                        dx.hypot(dy) < radius as f32 + 1.0,
                        "r={radius} x={x} y={y} alpha={a}"
                    );
                }
            }
        }
    }
    #[test]
    fn resize_strip_stays_under_outline() {
        let code = 300 | 200 << 16 | 8 << 32 | 8 << 44 | 8 << 50 | 25 << 56;
        unsafe {
            let old = shape(code).unwrap();
            let clipped = shape(code | OUTLINE_ONLY).unwrap();
            for (x, y) in [(0, 100), (5, 100), (294, 100), (150, 194), (150, 199)] {
                assert_ne!(PtInRegion(old.0, x, y), 0);
                assert_eq!(PtInRegion(clipped.0, x, y), 0);
            }
            for (x, y) in [
                (6, 100),
                (7, 100),
                (293, 100),
                (150, 192),
                (150, 193),
                (150, 0),
            ] {
                assert_ne!(PtInRegion(clipped.0, x, y), 0);
            }
        }
    }
    #[test]
    fn legacy_mask_requires_our_frame_override_and_exact_shape() {
        unsafe {
            let h = CreateWindowExW(
                0,
                w!("STATIC"),
                null(),
                WS_POPUP,
                0,
                0,
                300,
                200,
                null_mut(),
                null_mut(),
                null_mut(),
                null(),
            );
            assert!(!h.is_null());
            let mask = Region(CreateRoundRectRgn(0, 0, 301, 201, 9, 9));
            let bottom = Region(CreateRectRgn(0, 9, 300, 200));
            assert_ne!(CombineRgn(mask.0, mask.0, bottom.0, RGN_OR), 0);
            assert!(!legacy_frame(h, &mask));
            let cookie = 1usize as HANDLE;
            SetPropW(h, w!("NHWM.Restore.1"), cookie);
            SetPropW(h, w!("NHWM.NativeFrame.1"), cookie);
            assert!(legacy_frame(h, &mask));
            let pixel = Region(CreateRectRgn(40, 40, 41, 41));
            CombineRgn(mask.0, mask.0, pixel.0, RGN_DIFF);
            assert!(!legacy_frame(h, &mask));
            DestroyWindow(h);
        }
    }
}
