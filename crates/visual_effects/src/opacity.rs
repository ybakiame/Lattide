pub fn alpha(percent: u8) -> u8 {
    ((u16::from(percent.clamp(20, 100)) * 255 + 50) / 100) as u8
}
