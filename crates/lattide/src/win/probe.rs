use super::*;
use std::{
    io::{BufRead, BufReader},
    process::{Child, Stdio},
};
const FIXTURE: *const u16 = w!("Lattide.NativeTest");

pub fn fixture() -> Result<(), String> {
    unsafe {
        let index = std::env::args()
            .nth(2)
            .and_then(|s| s.parse::<isize>().ok())
            .unwrap_or_default();
        let is_demo = index > 0;
        let parent = std::env::args()
            .nth(3)
            .and_then(|s| s.parse::<u32>().ok())
            .unwrap_or_default();
        let owner = OpenProcess(PROCESS_SYNCHRONIZE, 0, parent);
        if owner.is_null() {
            return Err(last());
        }
        let instance = GetModuleHandleW(null());
        let wc = WNDCLASSW {
            lpfnWndProc: Some(if is_demo { demo::paint } else { DefWindowProcW }),
            hInstance: instance,
            lpszClassName: FIXTURE,
            hbrBackground: GetStockObject(WHITE_BRUSH) as _,
            ..Default::default()
        };
        RegisterClassW(&wc);
        let h = CreateWindowExW(
            0,
            FIXTURE,
            w!("Lattide • effect probe"),
            WS_OVERLAPPEDWINDOW,
            100,
            140,
            480,
            300,
            null_mut(),
            null_mut(),
            instance,
            null(),
        );
        if h.is_null() {
            return Err(last());
        }
        if is_demo {
            SetWindowLongPtrW(h, GWLP_USERDATA, index);
            SetWindowTextW(h, wide(&format!("Lattide Demo · {index}")).as_ptr());
        }
        ShowWindow(h, SW_SHOWNOACTIVATE);
        println!("{}", h as usize);
        let start = Instant::now();
        while IsWindow(h) != 0
            && (is_demo || start.elapsed() < Duration::from_secs(20))
            && WaitForSingleObject(owner, 0) == WAIT_TIMEOUT
        {
            pump();
            MsgWaitForMultipleObjects(1, &owner, 0, 250, QS_ALLINPUT);
        }
        CloseHandle(owner);
        Ok(())
    }
}
pub(super) struct Fixture {
    child: Child,
    h: HWND,
}
impl Drop for Fixture {
    fn drop(&mut self) {
        if self.id().is_some() {
            unsafe {
                PostMessageW(self.h, WM_CLOSE, 0, 0);
            }
        }
        let _ = self.child.wait();
    }
}
impl Fixture {
    pub fn id(&self) -> Option<usize> {
        (pid(self.h) == self.child.id()).then_some(self.h as usize)
    }
    fn new() -> Result<Self, String> {
        Self::spawn(0)
    }
    pub fn spawn(index: usize) -> Result<Self, String> {
        let mut child = Command::new(std::env::current_exe().map_err(err)?)
            .arg("--fixture")
            .arg(index.to_string())
            .arg(std::process::id().to_string())
            .stdout(Stdio::piped())
            .spawn()
            .map_err(err)?;
        let mut line = String::new();
        BufReader::new(child.stdout.take().unwrap())
            .read_line(&mut line)
            .map_err(err)?;
        let h = line.trim().parse::<usize>().map_err(|e| e.to_string())? as HWND;
        if pid(h) != child.id() {
            return Err("fixture mismatch".into());
        }
        Ok(Self { child, h })
    }
}
fn alpha(h: HWND) -> Option<u8> {
    let mut a = 0;
    unsafe { (GetLayeredWindowAttributes(h, null_mut(), &mut a, null_mut()) != 0).then_some(a) }
}
pub(super) fn until(name: &str, mut f: impl FnMut() -> bool) -> Result<(), String> {
    let start = Instant::now();
    while !f() {
        pump();
        if start.elapsed() > Duration::from_secs(3) {
            return Err(format!("timeout: {name}"));
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    Ok(())
}
pub fn interrupt() -> Result<(), String> {
    let h = std::env::args()
        .nth(2)
        .and_then(|s| s.parse::<usize>().ok())
        .unwrap_or_default() as HWND;
    if h.is_null() || title(h) != "Lattide • effect probe" || exe(h) != exe_for_self() {
        return Err("fixture missing".into());
    }
    let mut guard = guard::Guard::start()?;
    let snapshot = guard.attach(h as usize)?;
    snapshot.suppress_backdrop();
    if !opacity(h, 133) || !position(h, [190, 210, 400, 240]) {
        return Err(last());
    }
    if original_border(h, attr(h, DWMWA_WINDOW_CORNER_PREFERENCE)).is_some() {
        set_attr(h, DWMWA_BORDER_COLOR, 0xff00aa);
    }
    until("move", || rect(h) == Some([190, 210, 400, 240]))?;
    if !corners::update(h, rect(h).unwrap(), 19) {
        return Err("fixture clip".into());
    }
    if std::env::args().nth(3).as_deref() == Some("both") {
        guard.interrupt_fixture()?;
    }
    std::process::exit(42)
}
fn exe_for_self() -> Option<String> {
    Some(
        std::env::current_exe()
            .ok()?
            .file_name()?
            .to_str()?
            .to_owned(),
    )
}
fn clipped(h: HWND) -> bool {
    unsafe {
        let region = CreateRectRgn(0, 0, 0, 0);
        let yes = GetWindowRgn(h, region) != 0 && PtInRegion(region, 0, 0) == 0;
        DeleteObject(region);
        yes
    }
}
fn border(c: &layers::Client, p: Plan) -> bool {
    if let Some(h) = c.layers.ring() {
        unsafe {
            if p.radius > 0 && !clipped(c.original.id as HWND) {
                return false;
            }
            DwmFlush();
            let [x, y, w, _] = rect(h).unwrap();
            let dc = GetDC(null_mut());
            let color = GetPixel(dc, x + w / 2, y);
            ReleaseDC(null_mut(), dc);
            println!("overlay border {color:06x}");
            p.border.is_some_and(|expected| {
                [0, 8, 16].into_iter().all(|shift| {
                    ((color >> shift) & 255u32).abs_diff((expected >> shift) & 255u32) <= 2
                })
            })
        }
    } else {
        attr(c.original.id as HWND, DWMWA_BORDER_COLOR).is_none_or(|v| Some(v) == p.border)
    }
}
fn verify_interruptions(id: usize, restored: impl Fn() -> bool) -> Result<(), String> {
    let exit = Command::new(std::env::current_exe().map_err(err)?)
        .arg("--interrupt")
        .arg(id.to_string())
        .status()
        .map_err(err)?;
    if exit.code() != Some(42) {
        return Err("interruption failed".into());
    }
    until("watchdog recovery", &restored)?;
    println!("PASS cross-process recovery after exit(42)");
    let exit = Command::new(std::env::current_exe().map_err(err)?)
        .arg("--interrupt")
        .arg(id.to_string())
        .arg("both")
        .status()
        .map_err(err)?;
    if exit.code() != Some(42) || restored() {
        return Err("dual interruption fixture".into());
    }
    recovery::recover_only(Some(id))?;
    until("persistent recovery", restored)?;
    println!("PASS simultaneous manager and guard interruption");
    Ok(())
}

pub fn verify() -> Result<(), String> {
    if std::env::args().nth(2).as_deref() == Some("--displays") {
        return manager::verify_displays();
    }
    if std::env::args().nth(2).as_deref() == Some("--restart") {
        return manager::verify_restart();
    }
    let fixture = Fixture::new()?;
    if std::env::args().nth(2).as_deref() == Some("--layout") {
        return verify_layout(&fixture);
    }
    let h = fixture.h;
    let id = h as usize;
    let mut guard = guard::Guard::start()?;
    let previous_material = attr(h, DWMWA_SYSTEMBACKDROP_TYPE);
    if previous_material.is_some() {
        set_attr(h, DWMWA_SYSTEMBACKDROP_TYPE, DWMSBT_MAINWINDOW as u32);
    }
    let o = guard.attach(id)?;
    let restored = || {
        rect(h) == Some(o.rect)
            && ex(h) & WS_EX_LAYERED == 0
            && attr(h, DWMWA_BORDER_COLOR).is_none_or(|v| Some(v) == o.border)
            && !clipped(h)
            && attr(h, DWMWA_SYSTEMBACKDROP_TYPE) == o.backdrop
            && !guard::Original::occupied(h)
    };
    if std::env::args().nth(2).as_deref() == Some("--recovery") {
        guard.release(o);
        until("fixture baseline", restored)?;
        return verify_interruptions(id, restored);
    }
    println!("original {o:?}");
    let mut c = layers::Client::new(o, "fixture".into());
    let mut effects = lattide_visual_effects::Effects {
        corner_radius: 19,
        active_backdrop: Some(Backdrop::Mica),
        inactive_backdrop: Some(Backdrop::Acrylic),
        ..Default::default()
    };
    let area = [160, 180, 520, 340];
    let now = Instant::now();
    let p = effects.plan(area, false, c.caps);
    c.tick(now, p, false, true);
    c.tick(now + Duration::from_millis(70), p, false, false);
    let mid = alpha(h).ok_or("alpha unavailable")?;
    if mid <= p.frame.alpha || mid == 255 {
        return Err(format!("midpoint {mid}"));
    }
    let end = now + Duration::from_millis(200);
    c.tick(end, p, false, true);
    until("final position", || rect(h) == Some(area))?;
    c.tick(end, p, false, true);
    let (glass, shade) = c.layers.handles();
    let glass = glass.ok_or("backdrop unavailable")?;
    let shade = shade.ok_or("veil unavailable")?;
    let b = attr(h, DWMWA_BORDER_COLOR);
    let mat = attr(glass, DWMWA_SYSTEMBACKDROP_TYPE);
    println!(
        "animation 255 -> {mid} -> {:?}, dim {:?}, DWM attribute {mat:?}, border {b:?}",
        alpha(h),
        alpha(shade)
    );
    until("composited inactive border", || border(&c, p))?;
    if o.corner.is_some()
        && attr(h, DWMWA_WINDOW_CORNER_PREFERENCE) != Some(DWMWCP_DONOTROUND as u32)
    {
        return Err("duplicate native corners".into());
    }
    if alpha(h) != Some(p.frame.alpha) || alpha(shade) != Some(p.frame.veil) {
        return Err("effect readback mismatch".into());
    }
    until("z-order", || unsafe {
        GetWindow(h, GW_HWNDNEXT) == glass && GetWindow(h, GW_HWNDPREV) == shade
    })?;

    effects.animation_ms = 0;
    let p = effects.plan(area, true, c.caps);
    c.tick(end, p, false, true);
    until("composited active border", || border(&c, p))?;
    if c.layers.handles().1.is_some()
        || c.layers
            .handles()
            .0
            .and_then(|g| attr(g, DWMWA_SYSTEMBACKDROP_TYPE))
            != Some(2)
        || alpha(h) != Some(p.frame.alpha)
    {
        return Err("focus or mica mismatch".into());
    }
    // Simulate a compositor-backed application clearing our region.
    unsafe {
        SetWindowRgn(h, null_mut(), 1);
    }
    for _ in 0..3 {
        c.tick(end, p, false, true);
    }
    if clipped(h)
        || (o.corner.is_some()
            && attr(h, DWMWA_WINDOW_CORNER_PREFERENCE) != Some(DWMWCP_ROUND as u32))
    {
        return Err("application region reset was overridden".into());
    }
    println!("PASS native radius fallback after application reset");
    effects.enabled = false;
    c.tick(end, effects.plan(area, false, c.caps), false, true);
    if ex(h) & WS_EX_LAYERED != 0
        || clipped(h)
        || c.layers.ring().is_some()
        || c.layers.handles() != (None, None)
        || attr(h, DWMWA_WINDOW_CORNER_PREFERENCE) != o.corner
        || attr(h, DWMWA_BORDER_COLOR).is_some_and(|v| Some(v) != o.border)
    {
        return Err("disabled effects left artifacts".into());
    }
    println!("PASS independent focus materials and disabled effects");
    contrast(&mut c, area)?;
    c.tick(end, p, true, true);
    until("park", || {
        rect(h).is_some_and(|r| r[0] + r[2] <= unsafe { GetSystemMetrics(SM_XVIRTUALSCREEN) })
    })?;
    if c.layers.ring().is_some() || c.layers.handles() != (None, None) {
        return Err("park left surfaces".into());
    }
    drop(c);
    guard.release(o);
    until("normal recovery", restored)?;
    println!("PASS focus, mica, z-order, park, normal recovery");
    {
        use std::os::windows::fs::OpenOptionsExt;
        let owned = guard.attach(id)?;
        let path = recovery::fixture_path(&owned)?;
        let reader = std::fs::OpenOptions::new()
            .read(true)
            .share_mode(1)
            .open(&path)
            .map_err(err)?;
        guard.release(owned);
        if !path.exists() {
            return Err("fixture record not locked".into());
        }
        drop(reader);
        if !guard.alive() || path.exists() {
            return Err("record cleanup failed".into());
        }
        println!("PASS detached record retry after file lock");
    }
    verify_interruptions(id, restored)?;
    if let Some(v) = previous_material {
        set_attr(h, DWMWA_SYSTEMBACKDROP_TYPE, v);
    }
    effects.enabled = true;
    // Layered clients retain their own alpha, including through detachment.
    if !opacity(h, 171) {
        return Err("fixture alpha".into());
    }
    let original = guard.attach(id)?;
    let mut layered = layers::Client::new(original, "layered".into());
    let plan = effects.plan(area, true, layered.caps);
    layered.tick(Instant::now(), plan, false, true);
    until("layered move", || rect(h) == Some(area))?;
    if alpha(h) != Some(171) || layered.layers.handles().0.is_some() {
        return Err("layered state overwritten".into());
    }
    drop(layered);
    unsafe {
        ShowWindowAsync(h, SW_MINIMIZE);
    }
    until("minimize", || unsafe { IsIconic(h) != 0 })?;
    guard.release(original);
    until("minimized restore bounds", || unsafe {
        let mut wp = WINDOWPLACEMENT {
            length: size_of::<WINDOWPLACEMENT>() as _,
            ..Default::default()
        };
        let [x, y, w, height] = original.rect;
        let [ox, oy, ..] = work();
        GetWindowPlacement(h, &mut wp) != 0
            && IsIconic(h) != 0
            && wp.rcNormalPosition.left == x - ox
            && wp.rcNormalPosition.top == y - oy
            && wp.rcNormalPosition.right == x - ox + w
            && wp.rcNormalPosition.bottom == y - oy + height
    })?;
    unsafe {
        ShowWindowAsync(h, SW_SHOWNOACTIVATE);
    }
    until("layered recovery", || {
        rect(h) == Some(original.rect) && alpha(h) == Some(171)
    })?;
    if !opacity(h, 255) {
        return Err("clear fixture alpha".into());
    }
    println!("PASS pre-layered alpha, minimized restore bounds");
    verify_layout(&fixture)
}

fn verify_layout(fixture: &Fixture) -> Result<(), String> {
    let id = fixture.h as usize;
    let another = Fixture::new()?;
    let third = Fixture::new()?;
    let ids = [id, another.h as usize, third.h as usize];
    let originals = ids.map(|i| rect(i as HWND));
    manager::exercise(&ids)?;
    until("multi restore", || {
        ids.map(|i| rect(i as HWND)) == originals
            && ids.iter().all(|i| ex(*i as HWND) & WS_EX_LAYERED == 0)
    })?;
    println!("PASS three clients, scroll, stack, workspace, bar, float, restore");
    Ok(())
}

// Compare a high-frequency pattern with and without the acrylic surface.
// Only sample the interior of our test fixture while it is unobscured.
fn sample(h: HWND) -> Result<[u32; 10], String> {
    let start = Instant::now();
    while start.elapsed() < Duration::from_millis(350) {
        pump();
        std::thread::sleep(Duration::from_millis(10));
    }
    unsafe {
        DwmFlush();
        let dc = GetDC(null_mut());
        let mut colors = [0; 10];
        for (i, c) in colors.iter_mut().enumerate() {
            let p = POINT {
                x: match i {
                    8 => 246,
                    9 => 500,
                    _ => 320 + i as i32 * 12 + 6,
                },
                y: 320,
            };
            if WindowFromPoint(p) != h {
                ReleaseDC(null_mut(), dc);
                return Err("probe covered".into());
            }
            *c = GetPixel(dc, p.x, p.y);
        }
        ReleaseDC(null_mut(), dc);
        Ok(colors)
    }
}
fn contrast(c: &mut layers::Client, area: Rect) -> Result<(), String> {
    let h = c.original.id as HWND;
    let pattern = Fixture::new()?;
    unsafe {
        SetWindowPos(
            h,
            HWND_TOP,
            0,
            0,
            0,
            0,
            SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
        );
        SetWindowPos(
            pattern.h,
            h,
            0,
            0,
            0,
            0,
            SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
        );
        let dc = GetWindowDC(pattern.h);
        FillRect(
            dc,
            &RECT {
                left: 0,
                top: 0,
                right: 220,
                bottom: 300,
            },
            GetStockObject(BLACK_BRUSH) as _,
        );
        for i in 0..8 {
            let r = RECT {
                left: 220 + i * 12,
                top: 100,
                right: 232 + i * 12,
                bottom: 240,
            };
            FillRect(
                dc,
                &r,
                GetStockObject(if i % 2 == 0 { BLACK_BRUSH } else { WHITE_BRUSH }) as _,
            );
        }
        ReleaseDC(pattern.h, dc);
    }
    let mut e = lattide_visual_effects::Effects {
        active: 30,
        animation_ms: 0,
        backdrop: Backdrop::Off,
        ..Default::default()
    };
    c.tick(Instant::now(), e.plan(area, true, c.caps), false, true);
    let plain = sample(h)?;
    e.backdrop = Backdrop::Acrylic;
    c.tick(Instant::now(), e.plan(area, true, c.caps), false, true);
    let blur = sample(h)?;
    let detail = |colors: [u32; 10]| {
        colors[..8]
            .windows(2)
            .map(|w| (w[1] & 255).abs_diff(w[0] & 255))
            .sum::<u32>()
            / 7
    };
    let coarse = |colors: [u32; 10]| (colors[8] & 255).abs_diff(colors[9] & 255);
    println!(
        "contrast fine {} -> {}, coarse {} -> {}",
        detail(plain),
        detail(blur),
        coarse(plain),
        coarse(blur)
    );
    if detail(plain) < 80 || coarse(plain) < 80 {
        return Err("pattern obscured or low contrast".into());
    }
    if detail(blur) > detail(plain) / 3 || coarse(blur) < 15 {
        return Err("acrylic unavailable or solid fallback".into());
    }
    println!("PASS composed acrylic");
    Ok(())
}
