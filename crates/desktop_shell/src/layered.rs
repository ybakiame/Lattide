use std::ptr::null_mut;
use windows_sys::Win32::{Foundation::*, Graphics::Gdi::*, UI::WindowsAndMessaging::*};

// Draw the same content into a premultiplied DIB. A window region would
// turn the outside curve into a staircase, especially at low display scale.
/// # Safety
/// The caller must own a live layered HWND on this thread. The draw callback
/// must restore selected objects and leave the borrowed DC alive.
pub unsafe fn paint(
    hwnd: HWND,
    [x, y, w, h]: [i32; 4],
    radius: i32,
    opacity: u8,
    draw: impl FnOnce(HDC),
) -> bool {
    if w <= 0 || h <= 0 || i64::from(w) * i64::from(h) > 16_777_216 {
        return false;
    }
    unsafe {
        let dc = CreateCompatibleDC(null_mut());
        if dc.is_null() {
            return false;
        }
        let info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: std::mem::size_of::<BITMAPINFOHEADER>() as _,
                biWidth: w,
                biHeight: -h,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut bits = null_mut();
        let bitmap = CreateDIBSection(dc, &info, DIB_RGB_COLORS, &mut bits, null_mut(), 0);
        if bitmap.is_null() {
            DeleteDC(dc);
            return false;
        }
        let old = SelectObject(dc, bitmap);
        draw(dc);
        GdiFlush();
        let pixels = std::slice::from_raw_parts_mut(bits.cast::<u32>(), w as usize * h as usize);
        let radius = radius.max(0).min(w / 2).min(h / 2);
        for (row, line) in pixels.chunks_exact_mut(w as usize).enumerate() {
            let dy = radius - (row as i32).min(h - 1 - row as i32);
            for px in line.iter_mut() {
                *px |= 0xff000000;
            }
            if dy <= 0 {
                continue;
            }
            for col in 0..radius {
                let d = ((radius - col) as f32 - 0.5).hypot(dy as f32 - 0.5);
                let alpha = ((radius as f32 + 0.5 - d).clamp(0., 1.) * 255.).round() as u32;
                for i in [col, w - 1 - col] {
                    let v = &mut line[i as usize];
                    let channel = |shift: u32| (((*v >> shift) & 255) * alpha + 127) / 255;
                    *v = alpha << 24 | channel(16) << 16 | channel(8) << 8 | channel(0);
                }
            }
        }
        let blend = BLENDFUNCTION {
            BlendOp: AC_SRC_OVER as _,
            BlendFlags: 0,
            SourceConstantAlpha: opacity,
            AlphaFormat: AC_SRC_ALPHA as _,
        };
        let ok = UpdateLayeredWindow(
            hwnd,
            null_mut(),
            &POINT { x, y },
            &SIZE { cx: w, cy: h },
            dc,
            &POINT::default(),
            0,
            &blend,
            ULW_ALPHA,
        ) != 0;
        SelectObject(dc, old);
        DeleteObject(bitmap);
        DeleteDC(dc);
        ok
    }
}
