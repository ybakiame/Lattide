#![cfg_attr(windows, windows_subsystem = "windows")]
#[cfg(windows)]
use nsh_core::prelude::*;
#[cfg(windows)]
#[component]
fn Settings() -> impl IntoElement {
    nsh_core::element::desktop::window()
        .id("main")
        .content(|| {
            if mode() == "--launcher" {
                lattide_settings::shell::launcher().into_element()
            } else if mode() == "--overview" {
                lattide_settings::windows::panel().into_element()
            } else if mode() == "--center" {
                lattide_settings::shell::center().into_element()
            } else if mode() == "--shortcuts" {
                lattide_settings::overview(lattide_config::path()).into_element()
            } else {
                lattide_settings::editor(lattide_config::path()).into_element()
            }
        })
        .into_element()
}
#[cfg(windows)]
fn mode() -> String {
    std::env::args().nth(1).unwrap_or_default()
}
#[cfg(windows)]
fn main() -> impl std::process::Termination {
    use nsh_platform_windows as platform;
    let (title, size, min) = if mode() == "--launcher" {
        ("Lattide · 应用启动器", (620, 620), 500)
    } else if mode() == "--overview" {
        ("Lattide · 窗口概览", (800, 660), 600)
    } else if mode() == "--center" {
        ("Lattide · 控制中心", (580, 560), 470)
    } else if mode() == "--shortcuts" {
        ("Lattide · 快捷键总览", (980, 820), 840)
    } else {
        ("Lattide · 桌面设置", (840, 860), 530)
    };
    let mut options = nsh_core::desktop::MainWindowOptions::from_json(&serde_json::json!({
        "title":title,"minSize":{"width":min,"height":440},"defaultPosition":"center"
    }))
    .unwrap();
    options.attributes.level = Some(nsh_core::desktop::WindowLevel::Floating);
    platform::run_app(
        platform::AppSource::Rust(
            platform::Root::of::<Settings>().main_window(ui::title_bar::frameless(options)),
        ),
        platform::AppOptions {
            title: title.into(),
            app_id: "org.lattide.settings".into(),
            size,
            cache: platform::CacheOptions::off(),
            ..Default::default()
        },
    )
}
#[cfg(not(windows))]
fn main() {
    eprintln!("Lattide settings requires Windows");
}
