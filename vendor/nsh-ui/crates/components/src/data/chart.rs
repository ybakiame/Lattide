use crate::{Palette, scale, status::BadgeTone};
use nsh_core::{
    element::{Painter, canvas, color},
    prelude::*,
};
use std::f32::consts::{FRAC_PI_2, TAU};

/// A single series in chronological order. Missing samples occupy a slot.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ChartKind {
    Sparkline,
    Line,
    Bars,
    /// Last sample only. Defaults to a 0..1 fraction.
    Ring,
}

/// Static native drawing, with a required spoken readout. Sampling, time
/// windows, units and any visible legend belong to the host.
#[derive(Clone, Copy)]
pub struct Chart {
    kind: ChartKind,
    range: Option<(f64, f64)>,
    tone: BadgeTone,
}

impl Chart {
    pub fn new(kind: ChartKind) -> Self {
        Self {
            kind,
            range: (kind == ChartKind::Ring).then_some((0., 1.)),
            tone: BadgeTone::Info,
        }
    }

    /// Clamp to a fixed range for comparable readings over time.
    pub fn range(mut self, min: f64, max: f64) -> Self {
        if min.is_finite() && max.is_finite() && min < max {
            self.range = Some((min, max));
        }
        self
    }

    pub fn tone(mut self, tone: BadgeTone) -> Self {
        self.tone = tone;
        self
    }

    pub fn render(
        self,
        p: impl Palette,
        samples: impl Fn() -> Vec<Option<f64>> + 'static,
        summary: impl IntoReactive<SharedString>,
    ) -> nsh_core::element::View {
        let size = signal((0., 0.));
        let data = computed(samples);
        let height = if self.kind == ChartKind::Sparkline {
            scale::SPARK_HEIGHT
        } else {
            scale::CHART_HEIGHT
        };
        view()
            .role(AccessibilityRole::Image)
            .label(summary)
            .w_full()
            .h(px(height))
            .on_layout(move |bounds: &Bounds<Points>| {
                size.set((bounds.size.width.0, bounds.size.height.0))
            })
            .child(
                canvas(move || {
                    let palette = p();
                    let ink = color(self.tone.colors(palette).1);
                    let track = color(palette.border);
                    data.with(|values| self.draw(size.get(), values, ink, track))
                })
                .size_full()
                .accessibility_elements_hidden(true)
                .pointer_events(PointerEvents::None),
            )
    }

    fn draw(self, (w, h): (f32, f32), samples: &[Option<f64>], ink: Hsla, track: Hsla) -> Painter {
        let mut pen = Painter::new()
            .stroke_color(ink)
            .fill_color(ink)
            .line_width(scale::RING);
        let inset = scale::RING;
        if w.min(h) <= 2. * inset {
            return pen;
        }
        let range = self
            .range
            .or_else(|| extent(samples, self.kind == ChartKind::Bars));
        if self.kind == ChartKind::Ring {
            let stroke = (w.min(h) / 10.).min(scale::space::SM);
            let r = (w.min(h) - stroke) / 2.;
            let Some(v) = samples
                .last()
                .copied()
                .flatten()
                .and_then(|v| ratio(v, range))
            else {
                return pen;
            };
            // Keep the remainder distinguishable when both theme colors
            // are bright, including forced high contrast.
            pen = pen
                .line_width(stroke / 2.)
                .stroke_color(track)
                .begin_path()
                .arc(w / 2., h / 2., r, 0., TAU)
                .stroke();
            if v > 0. {
                pen = pen
                    .line_width(stroke)
                    .stroke_color(ink)
                    .begin_path()
                    .arc(w / 2., h / 2., r, -FRAC_PI_2, TAU * v - FRAC_PI_2)
                    .stroke();
            }
            return pen;
        }
        let y = |t: f32| inset + (1. - t) * (h - 2. * inset);
        let zero = y(ratio(0., range).unwrap_or(0.));
        let n = samples.len();
        let mut previous = None;
        let mut alone = false;
        for (i, sample) in samples.iter().chain([&None]).enumerate() {
            let Some(t) = sample.and_then(|v| ratio(v, range)) else {
                if alone && let Some((x, y)) = previous {
                    pen = pen.begin_path().arc(x, y, inset, 0., TAU).fill();
                }
                previous = None;
                alone = false;
                continue;
            };
            if self.kind == ChartKind::Bars {
                let slot = w / n as f32;
                pen = pen.fill_rect(
                    slot * (i as f32 + 0.1),
                    zero.min(y(t)),
                    slot * 0.8,
                    (zero - y(t)).abs(),
                );
                continue;
            }
            let x = if n == 1 {
                w / 2.
            } else {
                inset + (w - 2. * inset) * i as f32 / (n - 1) as f32
            };
            let y = y(t);
            alone = previous.is_none();
            if let Some((a, b)) = previous {
                pen = pen.begin_path().move_to(a, b).line_to(x, y).stroke();
            }
            if self.kind == ChartKind::Line && w / n as f32 >= scale::space::MD {
                pen = pen.begin_path().arc(x, y, inset, 0., TAU).fill();
                alone = false;
            }
            previous = Some((x, y));
        }
        pen
    }
}

fn extent(samples: &[Option<f64>], include_zero: bool) -> Option<(f64, f64)> {
    samples
        .iter()
        .flatten()
        .copied()
        .filter(|v| v.is_finite())
        .chain(include_zero.then_some(0.))
        .fold(None, |bounds, v| {
            Some(bounds.map_or((v, v), |(lo, hi): (f64, f64)| (lo.min(v), hi.max(v))))
        })
}

fn ratio(v: f64, range: Option<(f64, f64)>) -> Option<f32> {
    let (lo, hi) = range?;
    if !v.is_finite() {
        return None;
    }
    if lo == hi {
        return Some(0.5);
    }
    let v = v.clamp(lo, hi);
    // Only rescale when subtraction overflows. Keep close, large readings distinct.
    let span = hi - lo;
    Some(if span.is_finite() {
        (v - lo) / span
    } else {
        (v / 2. - lo / 2.) / (hi / 2. - lo / 2.)
    } as f32)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn preserve_gaps_constants_and_extremes() {
        assert_eq!(extent(&[None, Some(f64::NAN)], false), None);
        let flat = extent(&[Some(5.), None, Some(5.)], false);
        assert_eq!(ratio(5., flat), Some(0.5));
        assert_eq!(ratio(f64::INFINITY, flat), None);
        assert_eq!(extent(&[Some(-5.)], true), Some((-5., 0.)));
        assert_eq!(ratio(0., Some((f64::MIN, f64::MAX))), Some(0.5));
        assert_eq!(ratio(f64::MAX, Some((0., 1.))), Some(1.));
        for kind in [
            ChartKind::Line,
            ChartKind::Sparkline,
            ChartKind::Bars,
            ChartKind::Ring,
        ] {
            for series in [
                &[][..],
                &[Some(9.)],
                &[Some(f64::MIN), None, Some(f64::MAX), Some(f64::NAN)],
            ] {
                Chart::new(kind).draw((96., 32.), series, Hsla::default(), Hsla::default());
            }
        }
    }
}
