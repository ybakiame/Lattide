use nhwm_config::Config;
use nhwm_workspace::{Action, Desktop, Rect};
use std::{
    mem::size_of,
    process::Command,
    ptr::{null, null_mut},
    time::{Duration, Instant},
};
use visual_effects::{Backdrop, Capabilities, Frame, Plan, Transition};
use windows_sys::{
    Win32::{
        Foundation::*,
        Graphics::{Dwm::*, Gdi::*},
        System::{LibraryLoader::GetModuleHandleW, Threading::*},
        UI::{Controls::MARGINS, HiDpi::*, WindowsAndMessaging::*},
    },
    core::w,
};
mod corners;
mod demo;
mod native;
mod scope;
mod virtual_desktops;
use native::*;
use nhwm_desktop_shell::bar;
mod events;
mod guard;
mod health;
mod layers;
mod lifecycle;
mod manager;
mod probe;
mod recovery;
mod tabs;

pub fn run(cmd: Option<&str>) -> Result<(), String> {
    unsafe {
        SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
    }
    match cmd {
        Some("--guard") => guard::watch(),
        Some("recover")=>{if nhwm_control::status().is_some(){return Err("请先退出 NHWM".into())}recovery::recover()},
        Some("status")=>{println!("{:?}",nhwm_control::snapshot());Ok(())},
        Some("watch") => {
            use std::io::Write;
            let once=std::env::args().nth(2).as_deref()==Some("--once");
            nhwm_control::watch(|s| {
                let windows=s.windows.iter().map(|r|serde_json::json!({
                    "id":r.id, "workspace":r.workspace+1, "column":r.column+1, "row":r.row+1,
                    "selected":r.selected, "rows":r.rows,
                    "active":r.active, "floating":r.floating, "tabbed":r.tabbed,
                    "minimized":r.minimized, "expanded":r.expanded, "width":r.width
                })).collect::<Vec<_>>();
                let event=serde_json::json!({"event":"layout","version":1,"workspace":s.current+1,"windows":windows,"paused":s.paused,"warning":s.warning});
                let mut out=std::io::stdout().lock();
                writeln!(out,"{event}").and_then(|_|out.flush()).is_ok() && !once
            })
        }
        Some("verify") => probe::verify(),
        Some("--fixture") => probe::fixture(),
        Some("--interrupt") => probe::interrupt(),
        Some(mode @ ("overview" | "settings" | "shortcuts" | "launcher" | "center")) => settings(mode),
        Some("demo") => demo::run(),
        Some("run") | None => manager::run(scope::Scope::from_args()?),
        _ => Err("nhwm [run|demo|overview|recover|status|watch|check|defaults|verify|settings|shortcuts|launcher|center]".into()),
    }
}
fn settings(mode: &str) -> Result<(), String> {
    Command::new(
        std::env::current_exe()
            .map_err(err)?
            .with_file_name("nhwm-settings.exe"),
    )
    .arg(format!("--{mode}"))
    .spawn()
    .map_err(err)?;
    Ok(())
}
fn err(e: std::io::Error) -> String {
    e.to_string()
}
fn last() -> String {
    std::io::Error::last_os_error().to_string()
}
fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}
fn pump() {
    unsafe {
        let mut msg = MSG::default();
        while PeekMessageW(&mut msg, null_mut(), 0, 0, PM_REMOVE) != 0 {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
}
mod acrylic;
