//! Win32 reports 120 units per detent. NSH converts this into system lines
//! or 16-point lines for precision input. Restore detents before stepping.
#[derive(Default)]
pub struct VolumeWheel {
    remainder: i32,
}
impl VolumeWheel {
    pub fn push(&mut self, units: i16, step: i16) -> i16 {
        self.remainder += i32::from(units);
        let steps = self.remainder / 120;
        self.remainder %= 120;
        (steps * i32::from(step.clamp(1, 20))) as i16
    }
}

/// Match the Windows platform's lines_per_notch, including page scrolling.
pub fn wheel_lines() -> f32 {
    #[cfg(windows)]
    {
        use windows_sys::Win32::UI::WindowsAndMessaging::{
            SPI_GETWHEELSCROLLLINES, SystemParametersInfoW,
        };
        let mut lines = 3u32;
        unsafe {
            SystemParametersInfoW(
                SPI_GETWHEELSCROLLLINES,
                0,
                (&mut lines as *mut u32).cast(),
                0,
            );
        }
        lines.clamp(1, 20) as f32
    }
    #[cfg(not(windows))]
    {
        3.
    }
}

#[cfg(test)]
#[test]
fn combines_fractional_notches_and_respects_direction() {
    let mut wheel = VolumeWheel::default();
    assert_eq!(wheel.push(60, 5), 0);
    assert_eq!(wheel.push(-60, 5), 0);
    assert_eq!(wheel.push(30, 5), 0);
    assert_eq!(wheel.push(90, 5), 5);
    assert_eq!(wheel.push(-300, 5), -10);
    assert_eq!(wheel.push(-60, 5), -5);
    assert_eq!(wheel.push(360, 5), 15);
    assert_eq!(wheel.push(-240, 7), -14);
}
