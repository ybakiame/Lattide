use lattide_config::Config;
use lattide_visual_effects::{Backdrop, Capabilities, CaptionCompat, Frame, Plan, Transition};
use lattide_workspace::{Action, Desktop, Rect};
use std::{
    mem::size_of,
    process::Command,
    ptr::{null, null_mut},
    time::{Duration, Instant},
};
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
mod display;
mod native;
mod scope;
mod virtual_desktops;
use lattide_desktop_shell::bar;
use native::*;
mod events;
mod guard;
mod health;
mod layers;
mod lifecycle;
mod manager;
mod probe;
mod recovery;
mod regroup;
mod tabs;

pub fn run(cmd: Option<&str>) -> Result<(), String> {
    unsafe {
        SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
    }
    match cmd {
        Some("--widget-host") => lattide_widget_runtime::run_host(),
        Some("--feed-host") => bar::run_feed_host(),
        Some("--build-host") => bar::run_build_host(),
        Some("--guard") => guard::watch(),
        Some("recover") => {
            if lattide_control::status().is_some() {
                return Err("请先退出 Lattide".into());
            }
            recovery::recover()
        }
        Some("displays") => {
            println!(
                "{}",
                serde_json::to_string(&display::Display::all()?).map_err(|e| e.to_string())?
            );
            Ok(())
        }
        Some("verify") => probe::verify(),
        Some("--fixture") => probe::fixture(),
        Some("--interrupt") => probe::interrupt(),
        Some(mode @ ("overview" | "studio" | "settings" | "shortcuts" | "launcher" | "center")) => {
            settings(mode)
        }
        Some("demo") => demo::run(),
        Some("run") | None => manager::run(scope::Scope::from_args()?),
        _ => Err(super::USAGE.into()),
    }
}
fn panel_command(mode: &str) -> Result<Command, String> {
    let mut cmd = Command::new(
        std::env::current_exe()
            .map_err(err)?
            .with_file_name("lattide-settings.exe"),
    );
    cmd.arg(format!("--{mode}"));
    Ok(cmd)
}
fn settings(mode: &str) -> Result<(), String> {
    panel_command(mode)?.spawn().map_err(err)?;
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
