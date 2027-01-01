use lattide_config::Widget;
use std::time::{Duration, Instant};
use windows_sys::Win32::{
    Foundation::FILETIME,
    System::{
        SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX},
        Threading::GetSystemTimes,
    },
};

#[derive(Default)]
pub(super) struct Meter {
    last: Option<Instant>,
    pub history: crate::widget::history::History,
    previous: Option<(u64, u64)>,
    cpu: String,
    memory: String,
}

fn cpu_ticks() -> Option<(u64, u64)> {
    let mut idle = FILETIME::default();
    let mut kernel = FILETIME::default();
    let mut user = FILETIME::default();
    if unsafe { GetSystemTimes(&mut idle, &mut kernel, &mut user) } == 0 {
        return None;
    }
    let ticks = |t: FILETIME| (u64::from(t.dwHighDateTime) << 32) | u64::from(t.dwLowDateTime);
    // Kernel ticks include idle time.
    Some((ticks(kernel) + ticks(user), ticks(idle)))
}

fn percentage(old: (u64, u64), new: (u64, u64)) -> Option<u64> {
    let total = new.0.checked_sub(old.0)?;
    let idle = new.1.checked_sub(old.1)?;
    (total > 0 && idle <= total).then(|| {
        ((u128::from(total - idle) * 100 + u128::from(total) / 2) / u128::from(total)) as u64
    })
}

impl Meter {
    pub fn read(&mut self, widgets: &[Widget]) -> (String, String) {
        let cpu = widgets.contains(&Widget::Cpu);
        let memory = widgets.contains(&Widget::Memory);
        if !cpu && !memory {
            *self = Self::default();
            return Default::default();
        }
        if self
            .last
            .is_none_or(|t| t.elapsed() >= Duration::from_secs(1))
        {
            self.last = Some(Instant::now());
            let at = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap_or_default()
                .as_millis() as u64;
            if self.history.interrupted(at) {
                self.previous = None;
            }
            let usage = if cpu {
                let now = cpu_ticks();
                let value = self.previous.zip(now).and_then(|(a, b)| percentage(a, b));
                self.previous = now;
                value
            } else {
                self.previous = None;
                None
            };
            self.cpu = usage.map_or_else(|| "CPU —".into(), |n| format!("CPU {n}%"));
            let mut info = MEMORYSTATUSEX {
                dwLength: std::mem::size_of::<MEMORYSTATUSEX>() as _,
                ..Default::default()
            };
            let load = (memory
                && unsafe { GlobalMemoryStatusEx(&mut info) } != 0
                && info.dwMemoryLoad <= 100)
                .then_some(info.dwMemoryLoad as u8);
            self.memory = load.map_or_else(|| "内存 —".into(), |v| format!("内存 {v}%"));
            self.history.push(at, usage.map(|v| v as u8), load);
        }
        (self.cpu.clone(), self.memory.clone())
    }
}

#[test]
fn cpu_samples() {
    assert_eq!(percentage((10, 5), (110, 35)), Some(70));
    assert_eq!(percentage((10, 5), (10, 5)), None);
    assert_eq!(percentage((10, 5), (1, 0)), None);
    assert_eq!(percentage((10, 5), (20, 15)), Some(0));
    assert_eq!(percentage((10, 5), (20, 16)), None);
}
