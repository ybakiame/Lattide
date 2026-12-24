// Black foreground veil. Multiplying window alpha instead would expose more wallpaper.
pub fn veil(percent: u8, focused: bool) -> u8 {
    if focused {
        0
    } else {
        ((u16::from(percent.min(80)) * 255 + 50) / 100) as u8
    }
}
