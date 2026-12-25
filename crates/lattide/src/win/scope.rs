use super::*;
pub enum Scope<'a> {
    Desktop,
    Demo(&'a [probe::Fixture]),
    Process(Process),
}
pub struct Process {
    pid: u32,
    handle: HANDLE,
}
impl Drop for Process {
    fn drop(&mut self) {
        unsafe {
            CloseHandle(self.handle);
        }
    }
}
impl Scope<'_> {
    pub fn from_args() -> Result<Self, String> {
        let args: Vec<_> = std::env::args().skip(2).collect();
        if args.is_empty() {
            return Ok(Self::Desktop);
        }
        let [flag, id] = args.as_slice() else {
            return Err("lattide run [--pid PID]".into());
        };
        if flag != "--pid" {
            return Err("lattide run [--pid PID]".into());
        }
        let pid = id.parse().map_err(|_| "invalid PID")?;
        let handle = unsafe { OpenProcess(PROCESS_SYNCHRONIZE, 0, pid) };
        if handle.is_null() {
            return Err(last());
        }
        Ok(Self::Process(Process { pid, handle }))
    }
    pub fn collect(&self) -> Option<Vec<usize>> {
        match self {
            Self::Desktop => Some(windows()),
            Self::Demo(fixtures) => {
                let ids = fixtures.iter().filter_map(|f| f.id()).collect::<Vec<_>>();
                (!ids.is_empty()).then_some(ids)
            }
            Self::Process(process) => {
                let mut ids = windows();
                ids.retain(|i| pid(*i as HWND) == process.pid);
                // Check the original process handle after enumeration to exclude PID reuse.
                (unsafe { WaitForSingleObject(process.handle, 0) } == WAIT_TIMEOUT).then_some(ids)
            }
        }
    }
}
