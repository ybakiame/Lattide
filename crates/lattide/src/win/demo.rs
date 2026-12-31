// Demo views are standard top-level Win32 windows in independent processes.
use super::*;
pub fn run() -> Result<(), String> {
    let fixtures = (1..=3)
        .map(probe::Fixture::spawn)
        .collect::<Result<Vec<_>, _>>()?;
    manager::run(scope::Scope::Demo(&fixtures))
}
pub unsafe extern "system" fn paint(h: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    if msg == WM_SIZE {
        unsafe {
            let count = GetPropW(h, w!("Lattide.ProbeSizes")) as usize;
            if count != 0 {
                SetPropW(h, w!("Lattide.ProbeSizes"), (count + 1) as HANDLE);
            }
        }
    }
    if msg != WM_PAINT {
        return unsafe { DefWindowProcW(h, msg, wp, lp) };
    }
    unsafe {
        let mut ps = PAINTSTRUCT::default();
        let dc = BeginPaint(h, &mut ps);
        let mut area = RECT::default();
        GetClientRect(h, &mut area);
        let brush = CreateSolidBrush(0x231d18);
        FillRect(dc, &area, brush);
        DeleteObject(brush);
        SetBkMode(dc, TRANSPARENT as _);
        let index = GetWindowLongPtrW(h, GWLP_USERDATA).clamp(1, 3) as usize - 1;
        let (headline, detail) = [
            (
                "滚动平铺",
                "Ctrl + Alt + H / L    切换列\nCtrl + Alt + R    切换列宽",
            ),
            (
                "列内堆叠",
                "Ctrl + Alt + ,    合入右侧窗口\nCtrl + Alt + .    移出当前窗口",
            ),
            (
                "工作区",
                "Ctrl + Alt + 1 … 9    切换工作区\n加 Shift 将窗口一起移入",
            ),
        ][index];
        let row = |y: i32, size: i32, color: u32, s: &str| {
            let mut r = RECT {
                left: 32,
                top: y,
                right: area.right - 24,
                bottom: area.bottom,
            };
            let font = CreateFontW(
                -size,
                0,
                0,
                0,
                if size > 24 { 650 } else { 450 },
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
            SetTextColor(dc, color);
            DrawTextW(
                dc,
                wide(s).as_ptr(),
                -1,
                &mut r,
                DT_LEFT | DT_WORDBREAK | DT_NOPREFIX,
            );
            SelectObject(dc, old);
            DeleteObject(font);
        };
        row(
            32,
            16,
            0xccda76,
            &format!("Lattide     /     0{}", index + 1),
        );
        row(82, 34, 0xf5f1ea, headline);
        row(156, 18, 0xded2c4, detail);
        row(
            260,
            15,
            0xccda76,
            "Ctrl + Alt + P    设置\nCtrl + Alt + Q    退出演示",
        );
        EndPaint(h, &ps);
    }
    0
}
