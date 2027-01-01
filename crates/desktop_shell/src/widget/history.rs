use lattide_config::widget_data::SystemSample;

#[derive(Default)]
pub(crate) struct History(Vec<SystemSample>);
impl History {
    pub fn interrupted(&self, now: u64) -> bool {
        self.0
            .last()
            .is_some_and(|p| now <= p.time_ms || now - p.time_ms > 2500)
    }
    pub fn push(&mut self, time_ms: u64, cpu: Option<u8>, memory: Option<u8>) {
        if let Some(last) = self.0.last().map(|p| p.time_ms) {
            if time_ms <= last {
                self.0.clear()
            } else if time_ms - last > 2500 {
                self.0.push(SystemSample {
                    time_ms: last + 1000,
                    cpu: None,
                    memory: None,
                });
            }
        }
        self.0.push(SystemSample {
            time_ms,
            cpu: cpu.filter(|v| *v <= 100),
            memory: memory.filter(|v| *v <= 100),
        });
        self.0.drain(..self.0.len().saturating_sub(60));
    }
    pub fn samples(&self) -> &[SystemSample] {
        &self.0
    }
}

#[test]
fn history_separates_unknowns_zero_gaps_and_clock_resets() {
    let mut h = History::default();
    for n in 1..=100 {
        h.push(n * 1000, Some(0), Some(150));
    }
    assert_eq!(h.samples().len(), 60);
    assert_eq!(h.samples()[0].cpu, Some(0));
    assert_eq!(h.samples()[0].memory, None);
    assert!(h.interrupted(110000));
    h.push(110000, None, Some(42));
    assert_eq!(h.samples()[58].cpu, None);
    assert_eq!(h.samples()[59].memory, Some(42));
    h.push(500, None, None);
    assert_eq!(h.samples().len(), 1);
}
