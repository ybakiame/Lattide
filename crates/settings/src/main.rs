#![cfg_attr(windows, windows_subsystem = "windows")]
#[cfg(windows)]
use nsh_core::prelude::*;
#[cfg(windows)]
#[component]
fn Settings() -> impl IntoElement {
    nsh_core::element::desktop::window()
        .id("main")
        .content(|| {
            if mode() == "--studio" {
                lattide_settings::studio::studio(std::env::args().nth(2).as_deref())
            } else if mode() == "--launcher" {
                lattide_settings::shell::launcher().into_element()
            } else if matches!(mode().as_str(), "--overview" | "--switcher") {
                lattide_settings::windows::panel(dock()).into_element()
            } else if let Some(d) = dock() {
                lattide_settings::popup::utility(d).into_element()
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
fn dock() -> Option<lattide_settings::popup::Dock> {
    use lattide_desktop_shell::switcher::Panel;
    let mut args = std::env::args().skip(2);
    let mut preview = false;
    let kind = match mode().as_str() {
        "--widget" => Panel::Custom(
            lattide_config::WidgetId::parse(&args.next()?).ok()?,
            match args.next()?.as_str() {
                "sidebar" => true,
                "popup" => false,
                "hover" => {
                    preview = true;
                    false
                }
                _ => return None,
            },
        ),
        "--switcher" => Panel::Switcher,
        "--calendar" => Panel::Calendar,
        "--volume" => Panel::Volume,
        _ => return None,
    };
    Some(lattide_settings::popup::Dock {
        kind,
        preview,
        position: lattide_settings::popup::DockPosition::initial(
            matches!(kind, Panel::Custom(_, true))
                || (kind == Panel::Switcher && args.next()? == "sidebar"),
        ),
        owner: args.next()?.parse().ok()?,
        generation: args.next()?.parse().ok()?,
    })
}
#[cfg(windows)]
fn mode() -> String {
    std::env::args().nth(1).unwrap_or_default()
}
#[cfg(windows)]
fn main() -> impl std::process::Termination {
    use nsh_platform_windows as platform;
    let panel = dock();
    let initial = panel.and_then(|d| {
        let anchor = d.anchor(&[])?;
        let style = std::fs::read_to_string(lattide_config::path())
            .ok()
            .and_then(|src| lattide_config::Config::parse(&src).ok())
            .map(|c| c.panels)
            .unwrap_or_default();
        Some(anchor.place(d.kind, d.position, style))
    });
    if matches!(
        mode().as_str(),
        "--switcher" | "--calendar" | "--volume" | "--widget"
    ) && initial.is_none()
    {
        std::process::exit(0);
    }
    let (title, size, min) = if let Some([_, _, w, h]) = initial {
        (
            match mode().as_str() {
                "--calendar" => "Lattide · 日历",
                "--widget" => "Lattide · 小组件",
                "--volume" => "Lattide · 音量",
                _ => "Lattide · 工作区窗口",
            },
            (w as i32, h as i32),
            // Anchor::place owns panel sizing. A native minimum is applied
            // using the old monitor DPI during a move and can strand a
            // right-docked panel across the boundary.
            1,
        )
    } else if mode() == "--studio" {
        ("Lattide · 组件工作台", (1240, 820), 1030)
    } else if mode() == "--launcher" {
        ("Lattide · 应用启动器", (620, 620), 500)
    } else if mode() == "--overview" {
        ("Lattide · 窗口概览", (800, 660), 600)
    } else if mode() == "--center" {
        ("Lattide · 控制中心", (580, 580), 470)
    } else if mode() == "--shortcuts" {
        ("Lattide · 快捷键总览", (980, 820), 840)
    } else {
        ("Lattide · 桌面设置", (960, 820), 390)
    };
    let mut options = nsh_core::desktop::MainWindowOptions::from_json(&serde_json::json!({
        "title":title,"minSize":{"width":min,"height":if initial.is_some(){1}else{440}},"defaultPosition":"center"
    }))
    .unwrap();
    if let Some([x, y, w, h]) = initial {
        options.default_position = Some(nsh_core::desktop::WindowPosition::At(Point::new(
            px(x),
            px(y),
        )));
        options.default_size = Some(Size::new(px(w), px(h)));
    }
    if panel.is_some_and(|d| d.preview) {
        // A preview must not take keyboard focus from the foreground application.
        options.attributes.activate = Some(false);
    }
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
