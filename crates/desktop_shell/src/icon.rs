//! Read a Start Menu link's native shell icon on a blocking thread.
use std::{os::windows::ffi::OsStrExt, path::Path, ptr::null_mut};
use windows_sys::Win32::{
    Graphics::Gdi::*,
    System::Com::*,
    UI::{
        Controls::{ILD_TRANSPARENT, ImageList_GetIcon},
        Shell::*,
        WindowsAndMessaging::*,
    },
};

pub fn read(path: &Path) -> Option<Vec<u8>> {
    let path: Vec<_> = path.as_os_str().encode_wide().chain([0]).collect();
    unsafe {
        if CoInitializeEx(null_mut(), COINIT_APARTMENTTHREADED as _) < 0 {
            return None;
        }
        let mut info = SHFILEINFOW::default();
        let list = SHGetFileInfoW(
            path.as_ptr(),
            0,
            &mut info,
            std::mem::size_of::<SHFILEINFOW>() as _,
            SHGFI_SYSICONINDEX | SHGFI_LARGEICON,
        );
        // Read the base icon without the shortcut-arrow overlay. The list
        // belongs to the shell; only the returned HICON belongs to us.
        let icon = if list == 0 {
            null_mut()
        } else {
            ImageList_GetIcon(list as _, info.iIcon, ILD_TRANSPARENT)
        };
        let result = if !icon.is_null() {
            let pixels = render(icon);
            DestroyIcon(icon);
            pixels
        } else {
            None
        };
        CoUninitialize();
        result
    }
}

fn render(icon: HICON) -> Option<Vec<u8>> {
    unsafe {
        let dc = CreateCompatibleDC(null_mut());
        if dc.is_null() {
            return None;
        }
        let info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: std::mem::size_of::<BITMAPINFOHEADER>() as _,
                biWidth: 32,
                biHeight: -32,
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
            return None;
        }
        let old = SelectObject(dc, bitmap);
        // Drawing over both backgrounds preserves legacy AND masks as well
        // as alpha icons. NSH expects straight RGBA rather than DIB BGRA.
        let draw = |base: u8| {
            std::ptr::write_bytes(bits.cast::<u8>(), base, 4096);
            let ok = DrawIconEx(dc, 0, 0, icon, 32, 32, 0, null_mut(), DI_NORMAL) != 0;
            GdiFlush();
            ok.then(|| std::slice::from_raw_parts(bits.cast::<u8>(), 4096).to_vec())
        };
        let black = draw(0);
        let white = draw(255);
        SelectObject(dc, old);
        DeleteObject(bitmap);
        DeleteDC(dc);
        let mut rgba = black?;
        for (p, w) in rgba
            .as_chunks_mut::<4>()
            .0
            .iter_mut()
            .zip(white?.as_chunks::<4>().0)
        {
            let a = 255 - w[0].saturating_sub(p[0]);
            p[3] = a;
            if a > 0 {
                for c in &mut p[..3] {
                    *c = ((u32::from(*c) * 255 + u32::from(a) / 2) / u32::from(a)).min(255) as u8;
                }
            }
            p.swap(0, 2);
        }
        rgba.as_chunks::<4>()
            .0
            .iter()
            .any(|p| p[3] > 0)
            .then_some(rgba)
    }
}
