//! A bar is a single native line. Flatten the bounded TSX tree once, using
//! the same allocation for hit testing and paint even when space is tight.
use lattide_config::{NodeKind, WidgetNode, WidgetStyle};

#[derive(Default, PartialEq)]
pub(super) struct BarView(Vec<Span>);
#[derive(PartialEq)]
struct Span {
    label: String,
    button: Option<u16>,
    style: WidgetStyle,
    units: i32,
}
fn glyph(name: &str) -> &'static str {
    match name {
        "clock" => "◷",
        "calendar" => "▦",
        "cpu" => "▣",
        "memory" => "▥",
        "volume" => "◖",
        "music" => "♫",
        "skip-back" => "│◀",
        "play" => "▶",
        "pause" => "Ⅱ",
        "skip-forward" => "▶│",
        "layers" => "◈",
        "window" => "▢",
        "activity" => "∿",
        "battery" => "▰",
        "cloud" => "☁",
        "star" => "★",
        "terminal" => ">_",
        "settings" => "⚙",
        "check" => "✓",
        "pin" => "⚑",
        _ => "·",
    }
}
impl BarView {
    pub(super) fn new(nodes: &[WidgetNode], percent: Option<u8>) -> Self {
        let mut view = Self::default();
        view.append(nodes, &WidgetStyle::default(), &mut 0, percent);
        view
    }
    fn append(
        &mut self,
        nodes: &[WidgetNode],
        parent: &WidgetStyle,
        n: &mut u16,
        percent: Option<u8>,
    ) {
        use NodeKind::*;
        for node in nodes {
            let mut style = node.style.clone();
            style.foreground = style.foreground.or_else(|| parent.foreground.clone());
            style.background = style.background.or_else(|| parent.background.clone());
            style.gap = style.gap.max(parent.gap);
            style.radius = style.radius.max(parent.radius);
            if matches!(node.kind, Row | List | Column) {
                self.append(&node.children, &style, n, percent);
                continue;
            }
            let label = match node.kind {
                Icon => glyph(&node.text).to_owned(),
                Button => node
                    .icon
                    .as_deref()
                    .map_or_else(|| node.text.clone(), |name| glyph(name).to_owned()),
                Divider => "│".to_owned(),
                Progress => node
                    .text
                    .parse::<u8>()
                    .ok()
                    .or(percent)
                    .map_or_else(|| "—".into(), |n| format!("{n}%")),
                _ => node.text.clone(),
            };
            let units = label
                .chars()
                .map(|c| if c.is_ascii() { 1 } else { 2 })
                .sum::<i32>()
                .clamp(1, 32)
                + 2;
            let button = if node.kind == Button {
                *n += 1;
                Some(*n)
            } else {
                None
            };
            self.0.push(Span {
                label,
                style,
                button,
                units,
            });
        }
    }
    fn ranges(&self, l: i32, r: i32) -> impl Iterator<Item = (i32, i32, &Span)> {
        let total = self.0.iter().map(|s| s.units).sum::<i32>().max(1);
        let mut pos = 0;
        self.0.iter().map(move |span| {
            let x = l + (r - l) * pos / total;
            pos += span.units;
            let end = l + (r - l) * pos / total;
            let pad = ((span.style.gap as i32) / 2).min((end - x) / 3);
            (x + pad, end - pad, span)
        })
    }
    pub(super) fn hit(&self, l: i32, r: i32, x: i32) -> Option<u16> {
        self.ranges(l, r)
            .find(|(a, b, _)| (*a..*b).contains(&x))?
            .2
            .button
    }
    pub(super) fn draw(
        &self,
        l: i32,
        r: i32,
        text: u32,
        label: impl Fn(&str, i32, i32, u32),
        panel: impl Fn(i32, i32, u32, i32),
    ) {
        let rgb = |s: &str| u32::from_str_radix(s.strip_prefix('#')?, 16).ok();
        for (a, b, span) in self.ranges(l, r) {
            if b <= a {
                continue;
            }
            if let Some(bg) = span.style.background.as_deref().and_then(rgb) {
                panel(a, b, bg, span.style.radius.into());
            }
            label(
                &span.label,
                a,
                b,
                span.style
                    .foreground
                    .as_deref()
                    .and_then(rgb)
                    .unwrap_or(text),
            );
        }
    }
}
