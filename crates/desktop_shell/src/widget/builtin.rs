//! Shared by the desktop and the simulated arrangement preview.
use lattide_config::{
    Config,
    Widget::{self, *},
    WidgetValue,
};

pub(crate) fn flag(c: &Config, w: Widget, key: &str) -> bool {
    matches!(c.builtin_value(w, key), Some(WidgetValue::Bool(true)))
}
pub(crate) fn number(c: &Config, w: Widget, key: &str) -> i32 {
    match c.builtin_value(w, key) {
        Some(WidgetValue::Number(n)) => *n as i32,
        _ => 0,
    }
}
pub(crate) fn text<'a>(c: &'a Config, w: Widget, key: &str) -> &'a str {
    match c.builtin_value(w, key) {
        Some(WidgetValue::Text(s)) => s,
        _ => "",
    }
}
pub fn volume_step(c: &Config) -> i16 {
    number(c, Volume, "step").clamp(1, 20) as i16
}
pub(crate) fn clock(c: &Config, [year, month, day, hour, minute, second]: [u16; 6]) -> String {
    let date = match text(c, Clock, "date") {
        "月-日" => format!("{month:02}-{day:02} "),
        "年-月-日" => format!("{year:04}-{month:02}-{day:02} "),
        _ => String::new(),
    };
    let (h, suffix) = if text(c, Clock, "format") == "12h" {
        ((hour + 11) % 12 + 1, if hour < 12 { " AM" } else { " PM" })
    } else {
        (hour, "")
    };
    let seconds = if flag(c, Clock, "showSeconds") {
        format!(":{second:02}")
    } else {
        String::new()
    };
    format!("{date}{h:02}:{minute:02}{seconds}{suffix}")
}

pub(crate) fn caption(c: &Config, w: Widget, raw: &str) -> String {
    match w {
        Launcher if text(c, w, "label").trim().is_empty() => String::new(),
        Launcher | Center => text(c, w, "label").to_owned(),
        Volume if !flag(c, w, "showPercent") && raw.ends_with('%') => {
            raw.split_once(' ').map_or(raw, |s| s.0).to_owned()
        }
        Cpu | Memory if !flag(c, w, "showLabel") => {
            raw.split_once(' ').map_or(raw, |s| s.1).to_owned()
        }
        Title => {
            let n = number(c, w, "maxLength") as usize;
            if raw.chars().nth(n).is_some() {
                raw.chars().take(n.saturating_sub(1)).chain(['…']).collect()
            } else {
                raw.into()
            }
        }
        _ => raw.into(),
    }
}

pub fn builtin_sample(c: &Config, w: Widget) -> String {
    let raw = match w {
        Clock => return clock(c, [2026, 12, 26, 9, 41, 28]),
        Workspaces => {
            let mut label = String::new();
            for i in 1..3 {
                if i == 1 && flag(c, w, "hideEmpty") {
                    continue;
                }
                label.push_str("  ");
                if flag(c, w, "showNames") && !c.workspace_names[i].is_empty() {
                    label.push_str(&c.workspace_names[i]);
                } else {
                    label.push_str(&(i + 1).to_string());
                }
            }
            return label;
        }
        Title => "桌面设置 · Lattide",
        Media => {
            let artist = if flag(c, w, "showArtist") {
                " · 午后电台"
            } else {
                ""
            };
            let buttons = if flag(c, w, "showControls") {
                "  ‹  Ⅱ  ›"
            } else {
                ""
            };
            return format!("潮汐{artist}{buttons}");
        }
        Volume => "音量 50%",
        Cpu => "CPU 12%",
        Memory => "内存 36%",
        Build if flag(c, w, "hideSuccess") => "构建中",
        Build => "构建通过",
        _ => "",
    };
    caption(c, w, raw)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn launcher_uses_the_mark_unless_text_is_configured() {
        let mut c = Config::parse(lattide_config::DEFAULT).unwrap();
        assert!(builtin_sample(&c, Launcher).is_empty());
        for (input, expected) in [("应用", "应用"), ("  ", ""), ("", "")] {
            c.set_widget_value(Launcher, "label".into(), WidgetValue::Text(input.into()))
                .unwrap();
            assert_eq!(builtin_sample(&c, Launcher), expected);
            assert_eq!(caption(&c, Launcher, ""), expected);
        }
    }

    #[test]
    fn preview_and_bar_share_defaults_and_overrides() {
        let mut c = Config::parse(lattide_config::DEFAULT).unwrap();
        assert_eq!(builtin_sample(&c, Clock), "09:41");
        for (key, value) in [
            ("format", WidgetValue::Text("12h".into())),
            ("showSeconds", WidgetValue::Bool(true)),
            ("date", WidgetValue::Text("月-日".into())),
        ] {
            c.set_widget_value(Clock, key.into(), value).unwrap();
        }
        assert_eq!(clock(&c, [2026, 1, 2, 0, 4, 5]), "01-02 12:04:05 AM");
        assert_eq!(clock(&c, [2026, 1, 2, 12, 4, 5]), "01-02 12:04:05 PM");
        c.set_widget_value(Title, "maxLength".into(), WidgetValue::Number(4))
            .unwrap();
        assert_eq!(caption(&c, Title, "你好★hello"), "你好★…");
        c.set_widget_value(Volume, "showPercent".into(), WidgetValue::Bool(false))
            .unwrap();
        assert_eq!(caption(&c, Volume, "静音 12%"), "静音");
        assert_eq!(volume_step(&c), 5);
    }
}
