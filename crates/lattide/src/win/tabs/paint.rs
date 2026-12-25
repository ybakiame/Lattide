use super::*;

#[derive(PartialEq)]
pub(super) struct Model {
    pub theme: lattide_config::Appearance,
    pub strip: Strip,
    pub text: Vec<String>,
    pub radius: i32,
    pub dpi: i32,
    pub target: Option<usize>,
    pub settings: TabSettings,
    pub opacity: u8,
}

pub(super) struct Icon(HICON);
impl Drop for Icon {
    fn drop(&mut self) {
        if !self.0.is_null() {
            unsafe {
                DestroyIcon(self.0);
            }
        }
    }
}
impl Icon {
    fn load(id: usize, dpi: i32) -> Self {
        unsafe {
            let mut handle = 0;
            let h = id as HWND;
            SendMessageTimeoutW(
                h,
                WM_GETICON,
                ICON_SMALL2 as _,
                dpi as _,
                SMTO_ABORTIFHUNG | SMTO_BLOCK,
                10,
                &mut handle,
            );
            if handle == 0 {
                handle = GetClassLongPtrW(h, GCLP_HICONSM);
            }
            if handle == 0 {
                handle = GetClassLongPtrW(h, GCLP_HICON);
            }
            if handle == 0 {
                handle = LoadIconW(null_mut(), IDI_APPLICATION) as usize;
            }
            Self(CopyIcon(handle as HICON))
        }
    }
}
fn color(rgb: u32) -> u32 {
    rgb.swap_bytes() >> 8
}
fn fill(dc: HDC, r: RECT, c: u32) {
    unsafe {
        let brush = CreateSolidBrush(color(c));
        FillRect(dc, &r, brush);
        DeleteObject(brush);
    }
}
impl Model {
    pub fn draw(&self, dc: HDC, icons: &mut HashMap<usize, Icon>) {
        let colors = lattide_desktop_shell::bar_palette(self.theme);
        let strip = &self.strip;
        let indicator = strip.mode == TabMode::Indicator;
        let show_icons = !indicator && self.settings.icons;
        let ids = &strip.ids[strip.first..strip.first + strip.count];
        icons.retain(|id, _| show_icons && ids.contains(id));
        let scale = |v: i32| (self.dpi * v + 48) / 96;
        let [w, h] = strip.size;
        fill(
            dc,
            RECT {
                left: 0,
                top: 0,
                right: w,
                bottom: h,
            },
            colors.base,
        );
        unsafe {
            let font = CreateFontW(
                -scale(14),
                0,
                0,
                0,
                500,
                0,
                0,
                0,
                1,
                0,
                0,
                5,
                0,
                w!("Segoe UI"),
            );
            let old = SelectObject(dc, font);
            SetBkMode(dc, TRANSPARENT as _);
            for (i, &id) in ids.iter().enumerate() {
                let index = i + strip.first;
                let selected = index == strip.selected;
                let target = self.target == Some(id);
                let mut r = strip.slot(index);
                let accent = if target { colors.text } else { colors.accent };
                if indicator {
                    r.top += scale(1);
                    r.bottom -= scale(1);
                    fill(
                        dc,
                        r,
                        if selected || target {
                            accent
                        } else {
                            colors.muted
                        },
                    );
                    continue;
                }
                if selected || target {
                    fill(dc, r, colors.tab_active);
                    fill(
                        dc,
                        RECT {
                            left: r.left + scale(8),
                            right: r.right - scale(8),
                            top: r.bottom - scale(2),
                            ..r
                        },
                        accent,
                    );
                }
                r.left += scale(10);
                r.right -= scale(10);
                if show_icons && r.right - r.left > scale(38) {
                    let icon = icons.entry(id).or_insert_with(|| Icon::load(id, self.dpi));
                    let side = scale(16);
                    if !icon.0.is_null() {
                        DrawIconEx(
                            dc,
                            r.left,
                            (r.top + r.bottom - side) / 2,
                            icon.0,
                            side,
                            side,
                            0,
                            null_mut(),
                            DI_NORMAL,
                        );
                        r.left += side + scale(7);
                    }
                }
                if r.left >= r.right {
                    continue;
                }
                SetTextColor(
                    dc,
                    color(if selected || target {
                        accent
                    } else {
                        colors.text
                    }),
                );
                let name = if self.text[i].trim().is_empty() {
                    "未命名窗口"
                } else {
                    &self.text[i]
                };
                let label = if strip.count < strip.ids.len() {
                    format!("{}/{}  {name}", index + 1, strip.ids.len())
                } else {
                    name.to_owned()
                };
                DrawTextW(
                    dc,
                    wide(&label).as_ptr(),
                    -1,
                    &mut r,
                    DT_SINGLELINE | DT_VCENTER | DT_NOPREFIX | DT_END_ELLIPSIS,
                );
            }
            SelectObject(dc, old);
            DeleteObject(font);
        }
    }
}
