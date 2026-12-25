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
                nhwm_settings::shell::launcher().into_element()
            } else if mode() == "--overview" {
                nhwm_settings::windows::panel().into_element()
            } else if mode() == "--center" {
                nhwm_settings::shell::center().into_element()
            } else if mode() == "--shortcuts" {
                nhwm_settings::overview(nhwm_config::path()).into_element()
            } else {
                nhwm_settings::editor(nhwm_config::path()).into_element()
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
        ("NHWM · 应用启动器", (560, 572), 500)
    } else if mode() == "--overview" {
        ("NHWM · 窗口概览", (760, 628), 600)
    } else if mode() == "--center" {
        ("NHWM · 控制中心", (530, 480), 470)
    } else if mode() == "--shortcuts" {
        ("NHWM · 快捷键总览", (904, 780), 840)
    } else {
        ("NHWM · 桌面设置", (620, 816), 530)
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
            app_id: "org.nhwm.settings".into(),
            size,
            cache: platform::CacheOptions::off(),
            ..Default::default()
        },
    )
}
#[cfg(not(windows))]
fn main() {
    eprintln!("NHWM settings requires Windows");
}
