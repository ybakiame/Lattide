#![cfg_attr(windows, windows_subsystem = "windows")]
fn main() -> std::process::ExitCode {
    #[cfg(windows)]
    if matches!(
        std::env::args().nth(1).as_deref(),
        Some("defaults" | "verify" | "check" | "recover" | "status" | "watch")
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
                None | Some("run" | "demo" | "settings" | "shortcuts" | "launcher" | "center")
            ) {
                use windows_sys::{Win32::UI::WindowsAndMessaging::*, core::w};
                let msg: Vec<_> = e.encode_utf16().chain([0]).collect();
                unsafe {
                    MessageBoxW(std::ptr::null_mut(), msg.as_ptr(), w!("NHWM"), MB_ICONERROR);
                }
            }
            std::process::ExitCode::FAILURE
        }
    }
}
#[cfg(windows)]
mod win;

fn execute() -> Result<(), String> {
    let command = std::env::args().nth(1);
    if command.as_deref() == Some("check") {
        let path = nhwm_config::path();
        let config = nhwm_config::Config::parse(&nhwm_config::open(&path)?)?;
        println!("{} · {} rules", path.display(), config.rules.len());
        return Ok(());
    }
    if command.as_deref() == Some("defaults") {
        print!("{}", nhwm_config::DEFAULT);
        return Ok(());
    }
    #[cfg(windows)]
    return win::run(command.as_deref());
    #[cfg(not(windows))]
    Err("Window management requires Windows. Use check or defaults.".into())
}
