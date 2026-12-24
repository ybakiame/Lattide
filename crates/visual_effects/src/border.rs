pub fn colorref(hex: &str) -> Option<u32> {
    let s = hex.strip_prefix('#')?;
    if s.len() != 6 || !s.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    Some(u32::from_str_radix(s, 16).ok()?.swap_bytes() >> 8)
}

// Top-down premultiplied BGRA for UpdateLayeredWindow. Straight spans are
// opaque; only the four corners need a distance calculation.
pub fn outline(pixels: &mut [u32], width: usize, height: usize, radius: usize, color: u32) {
    assert!(width >= 5 && height >= 5 && pixels.len() == width * height);
    let r = if radius == 0 {
        0
    } else {
        (radius + 2).min(width.min(height) / 2)
    };
    let pack = |a: u32| {
        let channel = |shift: u32| ((color >> shift & 255) * a + 127) / 255;
        (a << 24) | (channel(0) << 16) | (channel(8) << 8) | channel(16)
    };
    let full = pack(255);
    for (y, row) in pixels.chunks_exact_mut(width).enumerate() {
        let v = y.min(height - 1 - y);
        if v < 2 {
            row.fill(full)
        } else {
            row[..2].fill(full);
            row[2..width - 2].fill(0);
            row[width - 2..].fill(full);
        }
        if v < r {
            for u in 0..r {
                let x = (r - u) as f32 - 0.5;
                let y = (r - v) as f32 - 0.5;
                let d = x.hypot(y) - r as f32;
                let coverage = (0.5 - d).min(d + 2.5).clamp(0., 1.);
                let px = pack((coverage * 255.).round() as u32);
                row[u] = px;
                row[width - 1 - u] = px;
            }
        }
    }
}
#[test]
fn smooth_symmetric_outline() {
    let mut buf = [0; 40 * 30];
    outline(&mut buf, 40, 30, 8, 0x0080ff);
    assert_eq!(buf[0], 0);
    assert_eq!(buf[20], 0xffff8000);
    assert_eq!(buf[40 * 15 + 20], 0);
    assert!(buf.iter().any(|v| (1..255).contains(&(v >> 24))));
    for (i, v) in buf.iter().enumerate() {
        assert_eq!(*v, buf[buf.len() - 1 - i]);
        assert_eq!(v >> 24, (v >> 16) & 255);
    }
    outline(&mut buf, 40, 30, 0, 0);
    assert_eq!(buf[0], 0xff000000);
    assert_eq!(buf[2 * 40 + 2], 0);
}
