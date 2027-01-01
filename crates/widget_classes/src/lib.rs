//! Bounded subset shared by the TSX bridge generator and Studio completion.
//! Resolve geometry with NSH once, without linking the UI engine into QuickJS.
use nsh_core::{
    Style,
    tailwind::{self, Context, Theme},
};
use serde_json::Value;
use std::{collections::BTreeMap, sync::LazyLock};

pub type Classes = BTreeMap<String, (&'static str, Value)>;
pub static CLASSES: LazyLock<Classes> = LazyLock::new(utilities);

fn utilities() -> Classes {
    let theme = Theme::default();
    let cx = Context {
        env: Default::default(),
        window: Default::default(),
        rtl: false,
        states: 0,
        position: 0,
        group: &|_| 0,
    };
    let resolve = |name: &str| {
        let classes = tailwind::parse(&theme, name);
        assert!(classes.unknown().is_empty(), "unknown NSH class: {name}");
        let mut style = Style::default();
        classes.apply(&cx, &theme, &mut style, &mut Default::default(), |_| {});
        style
    };
    let mut result = Classes::new();
    let points = |v: f32| {
        assert_eq!(v, f32::from(v as u16));
        Value::from(v as u16)
    };
    for half in 0..=24 {
        let step = (half as f32 / 2.).to_string();
        for (prefix, prop) in [
            ("p", "padding"),
            ("px", "paddingX"),
            ("py", "paddingY"),
            ("m", "margin"),
            ("mx", "marginX"),
            ("my", "marginY"),
            ("gap", "gap"),
        ] {
            if prefix == "gap" && half > 8 {
                continue;
            }
            let name = format!("{prefix}-{step}");
            let layout = resolve(&name).layout;
            let value = match prefix {
                "p" | "px" => layout.padding.left.into_raw().value(),
                "py" => layout.padding.top.into_raw().value(),
                "m" | "mx" => layout.margin.left.into_raw().value(),
                "my" => layout.margin.top.into_raw().value(),
                _ => layout.gap.width.into_raw().value(),
            };
            result.insert(name, (prop, points(value)));
        }
    }
    for step in [
        1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 14, 16, 20, 24, 28, 32, 36, 40, 44, 48, 52, 56, 60,
        64, 72, 80, 96,
    ] {
        for (prefix, prop) in [
            ("w", "width"),
            ("h", "height"),
            ("min-w", "minWidth"),
            ("max-w", "maxWidth"),
        ] {
            let name = format!("{prefix}-{step}");
            let layout = resolve(&name).layout;
            let value = match prefix {
                "h" => layout.size.height.into_raw().value(),
                "min-w" => layout.min_size.width.into_raw().value(),
                "max-w" => layout.max_size.width.into_raw().value(),
                _ => layout.size.width.into_raw().value(),
            };
            result.insert(name, (prop, points(value)));
        }
    }
    for step in ["xs", "sm", "base", "lg", "xl", "2xl"] {
        let name = format!("text-{step}");
        let size = resolve(&name).text.font_size.expect("NSH font size");
        result.insert(name, ("fontSize", points(size.0)));
    }
    for step in ["normal", "medium", "semibold", "bold"] {
        let name = format!("font-{step}");
        let weight = resolve(&name).text.font_weight.expect("NSH font weight");
        result.insert(name, ("fontWeight", weight.into()));
    }
    for step in ["none", "xs", "sm", "md", "lg", "xl", "2xl"] {
        let name = format!("rounded-{step}");
        let radius = resolve(&name).view.border_radius.0;
        result.insert(name, ("radius", points(radius)));
    }
    for (prefix, prop, values) in [
        ("items", "align", ["start", "center", "end", "stretch"]),
        ("justify", "justify", ["start", "center", "end", "between"]),
    ] {
        for value in values {
            let name = format!("{prefix}-{value}");
            resolve(&name);
            result.insert(name, (prop, value.into()));
        }
    }
    result.insert("overflow-hidden".into(), ("clip", true.into()));
    // Preserve semantic roles until the panel resolves its current theme and cover.
    for (name, role) in [
        ("text-foreground", "text"),
        ("text-muted", "muted"),
        ("text-primary", "primary"),
        ("text-success", "success"),
        ("text-warning", "warning"),
        ("text-danger", "danger"),
        ("text-cover-accent", "cover"),
    ] {
        result.insert(name.into(), ("tone", role.into()));
    }
    for role in ["panel", "raised", "inset", "accent", "cover"] {
        let name = if role == "cover" {
            "cover-accent"
        } else {
            role
        };
        for (prefix, prop) in [
            ("", "fill"),
            ("hover:", "hoverFill"),
            ("focus-within:", "focusWithinFill"),
        ] {
            result.insert(format!("{prefix}bg-{name}"), (prop, role.into()));
        }
    }
    result
}
