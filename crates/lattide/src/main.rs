#![cfg_attr(windows, windows_subsystem = "windows")]
fn main() -> std::process::ExitCode {
    #[cfg(windows)]
    if matches!(
        std::env::args().nth(1).as_deref(),
        Some(
            "defaults"
                | "displays"
                | "verify"
                | "check"
                | "recover"
                | "--help"
                | "-h"
                | "--version"
                | "-V"
        )
    ) {
        use windows_sys::Win32::System::Console::*;
        unsafe {
            AttachConsole(ATTACH_PARENT_PROCESS);
        }
    }
    match execute() {
        Ok(()) => std::process::ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("{e}");
            #[cfg(windows)]
            if matches!(
                std::env::args().nth(1).as_deref(),
                None | Some(
                    "run" | "demo" | "studio" | "settings" | "shortcuts" | "launcher" | "center"
                )
            ) {
                use windows_sys::{Win32::UI::WindowsAndMessaging::*, core::w};
                let msg: Vec<_> = e.encode_utf16().chain([0]).collect();
                unsafe {
                    MessageBoxW(
                        std::ptr::null_mut(),
                        msg.as_ptr(),
                        w!("Lattide"),
                        MB_ICONERROR,
                    );
                }
            }
            std::process::ExitCode::FAILURE
        }
    }
}
#[cfg(windows)]
mod win;

const USAGE: &str = "lattide [run [--pid PID]|demo|overview|recover|check|defaults|displays|verify [--layout|--restart|--recovery|--displays]|studio|settings|shortcuts|launcher|center]
Use lattidectl to control a running manager.";
fn execute() -> Result<(), String> {
    let command = std::env::args().nth(1);
    match command.as_deref() {
        Some("--help" | "-h") => {
            println!("{USAGE}");
            return Ok(());
        }
        Some("--version" | "-V") => {
            println!("lattide {}", env!("CARGO_PKG_VERSION"));
            return Ok(());
        }
        _ => {}
    }
    if command.as_deref() == Some("check") {
        let path = lattide_config::path();
        let config = lattide_config::Config::parse(&lattide_config::open(&path)?)?;
        println!("{} · {} rules", path.display(), config.rules.len());
        return Ok(());
    }
    if command.as_deref() == Some("defaults") {
        print!("{}", lattide_config::DEFAULT);
        return Ok(());
    }
    #[cfg(windows)]
    return win::run(command.as_deref());
    #[cfg(not(windows))]
    Err("Window management requires Windows. Use check or defaults.".into())
}
