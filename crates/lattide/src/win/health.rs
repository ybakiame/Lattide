//! Bounded, local-only samples. Never log window identities or contents.
use super::*;
use std::{fs, io::Write, path::PathBuf, time::SystemTime};
use windows_sys::Win32::System::ProcessStatus::*;

pub struct Health {
    next: Instant,
    start: Instant,
    path: PathBuf,
}
impl Health {
    pub fn new() -> Option<Self> {
        let path = PathBuf::from(std::env::var_os("LOCALAPPDATA")?).join("Lattide/health.csv");
        fs::create_dir_all(path.parent()?).ok()?;
        let start = Instant::now();
        Some(Self {
            next: start,
            start,
            path,
        })
    }
    pub fn sample(&mut self, windows: usize, event: &str) {
        let now = Instant::now();
        if event == "sample" && now < self.next {
            return;
        }
        self.next = now + Duration::from_secs(300);
        if fs::metadata(&self.path).is_ok_and(|m| m.len() > 1024 * 1024) {
            let _ = fs::rename(&self.path, self.path.with_extension("previous.csv"));
        }
        let Ok(mut f) = fs::OpenOptions::new()
            .append(true)
            .create(true)
            .open(&self.path)
        else {
            return;
        };
        if f.metadata().is_ok_and(|m| m.len() == 0) {
            let _ = writeln!(
                f,
                "unix,pid,uptime_s,event,windows,working_set_bytes,handles,gdi,user,cpu_ms"
            );
        }
        let epoch = SystemTime::now()
            .duration_since(SystemTime::UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs();
        unsafe {
            let h = GetCurrentProcess();
            let mut mem = PROCESS_MEMORY_COUNTERS::default();
            let mut handles = 0;
            GetProcessMemoryInfo(h, &mut mem, size_of::<PROCESS_MEMORY_COUNTERS>() as u32);
            GetProcessHandleCount(h, &mut handles);
            let [mut start, mut end, mut kernel, mut user] = [FILETIME::default(); 4];
            GetProcessTimes(h, &mut start, &mut end, &mut kernel, &mut user);
            let ticks =
                |t: FILETIME| (u64::from(t.dwHighDateTime) << 32) | u64::from(t.dwLowDateTime);
            // Build the whole row before appending so an interrupted process
            // cannot leave a sequence of separately written fields behind.
            let row = format!(
                "{epoch},{},{},{event},{windows},{},{handles},{},{},{}\n",
                std::process::id(),
                self.start.elapsed().as_secs(),
                mem.WorkingSetSize,
                GetGuiResources(h, GR_GDIOBJECTS),
                GetGuiResources(h, GR_USEROBJECTS),
                (ticks(kernel) + ticks(user)) / 10000
            );
            let _ = f.write_all(row.as_bytes());
        }
    }
}
impl Drop for Health {
    fn drop(&mut self) {
        self.sample(0, "stop");
    }
}
