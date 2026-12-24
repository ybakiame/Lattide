use std::time::{Duration, Instant};
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Frame {
    pub rect: [i32; 4],
    pub alpha: u8,
    pub veil: u8,
}

pub struct Transition {
    start: Instant,
    duration: Duration,
    from: Frame,
    pub target: Frame,
}
impl Transition {
    pub fn new(now: Instant, from: Frame, target: Frame, ms: u16) -> Self {
        Self {
            start: now,
            duration: Duration::from_millis(ms.into()),
            from,
            target,
        }
    }
    pub fn sample(&self, now: Instant) -> Frame {
        let elapsed = now.saturating_duration_since(self.start);
        if elapsed >= self.duration {
            return self.target;
        }
        let t = elapsed.as_secs_f64() / self.duration.as_secs_f64();
        let mix =
            |a: i32, b: i32| (b as f64 + (a as f64 - b as f64) * (1. - t).powi(3)).round() as i32;
        let (a, b) = (self.from, self.target);
        Frame {
            rect: std::array::from_fn(|i| mix(a.rect[i], b.rect[i])),
            alpha: mix(a.alpha.into(), b.alpha.into()) as u8,
            veil: mix(a.veil.into(), b.veil.into()) as u8,
        }
    }
    pub fn redirect(&mut self, now: Instant, target: Frame, ms: u16) {
        if self.target != target || (ms == 0 && !self.duration.is_zero()) {
            *self = Self::new(now, self.sample(now), target, ms);
        }
    }
}
