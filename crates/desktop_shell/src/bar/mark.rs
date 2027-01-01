use super::Slot;
use crate::BarPalette;
use resvg::{tiny_skia, usvg};
use windows_sys::Win32::Graphics::Gdi::*;

/// One raster per bar, including when different monitor DPIs repaint in turn.
#[derive(Default)]
pub(super) struct Mark {
    key: (i32, u32, u32),
    pixels: Vec<u8>,
}

impl Mark {
    pub(super) fn draw(&mut self, dc: HDC, slot: Slot, height: i32, colors: BarPalette) {
        let width = slot.right - slot.left;
        let size = (height * 2 / 3).min(width);
        if size <= 0 {
            return;
        }
        let bg = slot.skin.background.unwrap_or(colors.base);
        let key = (size, colors.accent, bg);
        if self.key != key {
            self.pixels = raster(size as u32, colors.accent, bg);
            self.key = key;
        }
        let info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as _,
                biWidth: size,
                biHeight: -size,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB,
                ..Default::default()
            },
            ..Default::default()
        };
        // The top-down DIB and the cache have identical dimensions and stride.
        unsafe {
            SetDIBitsToDevice(
                dc,
                slot.left + (width - size) / 2,
                (height - size) / 2,
                size as _,
                size as _,
                0,
                0,
                0,
                size as _,
                self.pixels.as_ptr().cast(),
                &info,
                DIB_RGB_COLORS,
            );
        }
    }
}

fn raster(size: u32, fg: u32, bg: u32) -> Vec<u8> {
    let svg = crate::LAUNCHER_MARK.replace("currentColor", &format!("#{fg:06x}"));
    let tree =
        usvg::Tree::from_str(&svg, &usvg::Options::default()).expect("embedded launcher mark");
    let mut pixels = tiny_skia::Pixmap::new(size, size).unwrap();
    let [_, r, g, b] = bg.to_be_bytes();
    pixels.fill(tiny_skia::Color::from_rgba8(r, g, b, 255));
    let scale = size as f32 / tree.size().width();
    resvg::render(
        &tree,
        tiny_skia::Transform::from_scale(scale, scale),
        &mut pixels.as_mut(),
    );
    let mut data = pixels.take();
    for pixel in data.as_chunks_mut::<4>().0 {
        pixel.swap(0, 2);
    }
    data
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bar::{Model, gdi, paint};
    use std::{cell::RefCell, ptr::null_mut};

    #[test]
    fn launcher_paints_three_sails_in_the_configured_color_at_each_dpi() {
        let mark = RefCell::default();
        for (height, foreground) in [(36, None), (36, Some(0xb45634)), (108, Some(0xb45634))] {
            let slot = Slot {
                left: 0,
                right: 2 * height,
                widget: lattide_config::Widget::Launcher,
                workspace: None,
                skin: crate::WidgetSkin {
                    foreground,
                    background: Some(0x19232d),
                    ..Default::default()
                },
            };
            let model = Model {
                width: slot.right,
                height,
                slots: vec![slot],
                ..Default::default()
            };
            let fg = foreground.unwrap_or_else(|| crate::bar_palette(model.theme).accent);
            // Exercise the actual GDI paint path without showing or activating a window.
            let row = unsafe {
                let dc = CreateCompatibleDC(null_mut());
                let bitmap = CreateBitmap(model.width, height, 1, 32, null_mut());
                let old = SelectObject(dc, bitmap);
                paint(dc, &model, &mark);
                let row = (0..model.width)
                    .map(|x| GetPixel(dc, x, height * 5 / 12))
                    .collect::<Vec<_>>();
                SelectObject(dc, old);
                DeleteObject(bitmap);
                DeleteDC(dc);
                row
            };
            assert_eq!(row[height as usize], gdi(fg));
            assert_eq!(row[height as usize / 2], gdi(0x19232d));
            assert_eq!(
                row.split(|&color| color == gdi(0x19232d))
                    .filter(|group| group.contains(&gdi(fg)))
                    .count(),
                3
            );
        }
    }
}
