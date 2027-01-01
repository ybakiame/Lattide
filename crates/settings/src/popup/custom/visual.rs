use super::*;
use lattide_config::{WidgetFill, WidgetTone};
use lattide_ext::project::{Files, Project};
use std::collections::BTreeMap;

#[derive(Clone, Default, PartialEq)]
pub(crate) struct Pictures(Rc<BTreeMap<String, ImageSrc>>);

pub(crate) fn source(files: &Files, name: &str) -> Option<ImageSrc> {
    let data = lattide_ext::assets::decode(name, files.get(name)?).ok()?;
    Some(ImageSrc::rgba(data.width(), data.height(), data.into_raw()))
}

impl Pictures {
    pub(crate) fn from_project(project: &Project) -> Self {
        Self(Rc::new(
            project
                .manifest
                .assets
                .iter()
                .filter_map(|name| source(&project.files, name).map(|image| (name.clone(), image)))
                .collect(),
        ))
    }
    pub(crate) fn installed(reference: &lattide_config::ExtensionRef) -> Option<Self> {
        let dir = reference.directory(&lattide_config::path()).ok()?;
        let project = Project::from_dir(&dir).ok()?;
        (&project.reference() == reference).then(|| Self::from_project(&project))
    }
}

pub(super) fn picture(name: String, alt: String) -> AnyElement {
    let source = use_context::<Signal<Pictures>>();
    view()
        .role(AccessibilityRole::Image)
        .accessible(true)
        .optional_label({
            let name = alt.clone();
            move || Some(name.clone().into())
        })
        .size_full()
        .child(dynamic(move || {
            let image_src = source.and_then(|s| s.with(|p| p.0.get(&name).cloned()));
            if let Some(data) = image_src {
                image(data)
                    .test_id("widget-image")
                    .size_full()
                    .into_element()
            } else {
                text(alt.clone())
                    .test_id("widget-image-alt")
                    .truncate()
                    .text_color(move || palette().muted)
                    .into_element()
            }
        }))
        .into_element()
}

#[derive(Clone, Copy)]
pub(super) struct Accent(pub Signal<Option<AdaptiveColor>>);

/// Prefer saturated opaque pixels, then bound each channel separately so
/// text stays dark on light surfaces and light on dark surfaces.
pub(super) fn representative(rgba: &[u8]) -> Option<AdaptiveColor> {
    let mut sums = [0u64; 3];
    let mut total = 0;
    for px in rgba.as_chunks::<4>().0.iter().step_by(7) {
        let hi = *px[..3].iter().max()?;
        let lo = *px[..3].iter().min()?;
        if px[3] < 160 || hi - lo < 24 {
            continue;
        }
        let weight = u64::from(hi - lo);
        total += weight;
        for (sum, c) in sums.iter_mut().zip(px) {
            *sum += weight * u64::from(*c);
        }
    }
    if total == 0 {
        return None;
    }
    let mut light = 0;
    let mut dark = 0;
    for sum in sums {
        let c = (sum / total) as u32;
        light = (light << 8) | (c * 90 / 255);
        dark = (dark << 8) | (170 + c * 85 / 255);
    }
    Some(AdaptiveColor::rgb(light, dark))
}

fn cover(accent: Option<Accent>) -> AdaptiveColor {
    accent
        .and_then(|a| a.0.get())
        .unwrap_or_else(|| palette().primary)
}

pub(super) fn ink(tone: WidgetTone, accent: Option<Accent>) -> AdaptiveColor {
    match tone {
        WidgetTone::Text => palette().text,
        WidgetTone::Muted => palette().muted,
        WidgetTone::Primary => palette().primary,
        WidgetTone::Success => palette().success,
        WidgetTone::Warning => palette().warning,
        WidgetTone::Danger => palette().danger,
        WidgetTone::Cover => cover(accent),
    }
}
pub(super) fn fill(fill: WidgetFill, accent: Option<Accent>) -> AdaptiveColor {
    let p = palette();
    match fill {
        WidgetFill::Panel => p.panel,
        WidgetFill::Raised => p.raised,
        WidgetFill::Inset => p.inset,
        WidgetFill::Accent => p.tinted(p.primary),
        WidgetFill::Cover => p.tinted(cover(accent)),
    }
}

pub(super) fn status(
    tone: Option<WidgetTone>,
    badge: bool,
    label: impl Fn() -> String + 'static,
) -> AnyElement {
    use ::ui::status::{badge_fn, status_dot};
    let (b, s) = tones(tone);
    if badge {
        badge_fn(move || label().into(), b, palette, || px(6.).into())
    } else {
        view()
            .flex_row()
            .items_center()
            .gap_1()
            .child(status_dot(move || s, palette, reduce_motion))
            .child(
                text(label)
                    .text_size(scaled_text(13.))
                    .text_color(move || palette().text),
            )
            .into_element()
    }
}

#[test]
fn transparent_and_gray_art_use_theme_fallback() {
    assert!(representative(&[255, 0, 0, 0]).is_none());
    assert!(representative(&[100, 101, 100, 255]).is_none());
    assert!(representative(&[200, 40, 70, 255]).is_some());
}

pub(super) fn tones(
    tone: Option<WidgetTone>,
) -> (::ui::status::BadgeTone, ::ui::status::StatusTone) {
    use ::ui::status::{BadgeTone as B, StatusTone as S};
    match tone {
        Some(WidgetTone::Primary | WidgetTone::Cover) => (B::Info, S::Live),
        Some(WidgetTone::Success) => (B::Success, S::Ok),
        Some(WidgetTone::Warning) => (B::Warning, S::Warning),
        Some(WidgetTone::Danger) => (B::Danger, S::Down),
        _ => (B::Neutral, S::Idle),
    }
}
