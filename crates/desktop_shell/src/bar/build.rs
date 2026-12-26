//! Only the isolated process opens the input. A supervisor owns the child
//! and its bounded pipe. The window thread only reads the latest byte.
use lattide_control::build::{self, Status};
use std::{
    io::{self, Read, Write},
    os::windows::io::AsRawHandle,
    process::{Child, Command, Stdio},
    ptr::null_mut,
    sync::{
        Arc,
        atomic::{AtomicU8, Ordering},
        mpsc::{self, Receiver, RecvTimeoutError, Sender},
    },
    thread,
    time::{Duration, Instant},
};
use windows_sys::Win32::System::Pipes::PeekNamedPipe;

const INTERVAL: Duration = Duration::from_millis(500);
const DEADLINE: Duration = Duration::from_secs(2);

/// Private entry point of the same Lattide binary. The parent keeps stdin
/// open as a lifetime signal, even when the source read itself is blocked.
pub fn run_host() -> Result<(), String> {
    let mut input = io::stdin().lock();
    let mut hello = [0; 1];
    if input.read_exact(&mut hello).is_err() || hello != [1] {
        return Ok(());
    }
    drop(input);
    thread::Builder::new()
        .name("build-owner".into())
        .spawn(|| {
            let _ = io::stdin().read(&mut [0; 1]);
            std::process::exit(0);
        })
        .map_err(|e| e.to_string())?;
    let mut out = io::stdout();
    loop {
        let status = build::sample();
        if out
            .write_all(&[status as u8])
            .and_then(|_| out.flush())
            .is_err()
        {
            return Ok(());
        }
        thread::sleep(INTERVAL);
    }
}

pub(super) struct Subscription {
    latest: Arc<AtomicU8>,
    // Disconnecting this channel wakes a sleeping supervisor immediately.
    _owner: Sender<()>,
}

impl Subscription {
    pub fn start() -> io::Result<Self> {
        let latest = Arc::new(AtomicU8::new(Status::Starting as u8));
        let state = latest.clone();
        let (owner, stop) = mpsc::channel();
        thread::Builder::new()
            .name("build-supervisor".into())
            .spawn(move || supervise(state, stop, Host::launch))?;
        Ok(Self {
            latest,
            _owner: owner,
        })
    }
    pub fn status(&self) -> Status {
        Status::decode(self.latest.load(Ordering::Relaxed)).unwrap_or(Status::Disconnected)
    }
}

struct Host(Child);
impl Drop for Host {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}
impl Host {
    fn launch() -> io::Result<Self> {
        let mut host = Self(
            Command::new(std::env::current_exe()?)
                .arg("--build-host")
                .stdin(Stdio::piped())
                .stdout(Stdio::piped())
                .stderr(Stdio::null())
                .spawn()?,
        );
        host.0.stdin.as_mut().unwrap().write_all(&[1])?;
        Ok(host)
    }
    fn poll(&mut self) -> io::Result<Option<Status>> {
        if self.0.try_wait()?.is_some() {
            return Err(io::ErrorKind::BrokenPipe.into());
        }
        let pipe = self.0.stdout.as_mut().unwrap();
        let mut size = 0;
        if unsafe {
            PeekNamedPipe(
                pipe.as_raw_handle(),
                null_mut(),
                0,
                null_mut(),
                &mut size,
                null_mut(),
            )
        } == 0
        {
            return Err(io::Error::last_os_error());
        }
        if size == 0 {
            return Ok(None);
        }
        // A healthy reader produces only four frames per deadline. Do not
        // grow a buffer or drain an unbounded backlog from a faulty host.
        let mut frames = [0u8; 8];
        let Some(data) = frames.get_mut(..size as usize) else {
            return Err(io::ErrorKind::InvalidData.into());
        };
        pipe.read_exact(data)?;
        let status = Status::decode(data[data.len() - 1])
            .filter(|s| {
                matches!(
                    s,
                    Status::Idle
                        | Status::Running
                        | Status::Success
                        | Status::Warning
                        | Status::Failed
                        | Status::Stale
                        | Status::Invalid
                        | Status::Oversize
                        | Status::Unavailable
                )
            })
            .ok_or(io::ErrorKind::InvalidData)?;
        Ok(Some(status))
    }
}

fn supervise(
    latest: Arc<AtomicU8>,
    stop: Receiver<()>,
    mut launch: impl FnMut() -> io::Result<Host>,
) {
    let mut retry = Duration::from_millis(500);
    loop {
        if stop.try_recv() != Err(mpsc::TryRecvError::Empty) {
            return;
        }
        let reason = match launch() {
            Err(_) => Status::Disconnected,
            Ok(mut host) => {
                let start = Instant::now();
                let mut last = start;
                loop {
                    match host.poll() {
                        Ok(Some(value)) => {
                            latest.store(value as u8, Ordering::Relaxed);
                            last = Instant::now();
                            if start.elapsed() >= DEADLINE {
                                retry = INTERVAL;
                            }
                        }
                        Ok(None) if last.elapsed() >= DEADLINE => break Status::Timeout,
                        Ok(None) => {}
                        Err(_) => break Status::Disconnected,
                    }
                    if stop.recv_timeout(Duration::from_millis(200))
                        != Err(RecvTimeoutError::Timeout)
                    {
                        return;
                    }
                }
            }
        };
        latest.store(reason as u8, Ordering::Relaxed);
        if stop.recv_timeout(retry) != Err(RecvTimeoutError::Timeout) {
            return;
        }
        retry = (retry * 2).min(Duration::from_secs(8));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::windows::process::CommandExt;
    use windows_sys::Win32::System::Threading::CREATE_NO_WINDOW;

    #[test]
    fn silent_process_times_out_and_stop_interrupts_retry() {
        let (owner, stop) = mpsc::channel();
        let (events, observed) = mpsc::channel();
        let latest = Arc::new(AtomicU8::new(Status::Starting as u8));
        let state = latest.clone();
        let worker = thread::spawn(move || {
            let mut first = true;
            supervise(state.clone(), stop, move || {
                if !first {
                    events.send(state.load(Ordering::Relaxed)).unwrap();
                    return Err(io::ErrorKind::NotFound.into());
                }
                first = false;
                let path = std::path::PathBuf::from(std::env::var_os("SystemRoot").unwrap())
                    .join("System32/WindowsPowerShell/v1.0/powershell.exe");
                let child = Command::new(path)
                    .args([
                        "-NoProfile",
                        "-NonInteractive",
                        "-Command",
                        "Start-Sleep -Seconds 30",
                    ])
                    .stdin(Stdio::null())
                    .stdout(Stdio::piped())
                    .stderr(Stdio::null())
                    .creation_flags(CREATE_NO_WINDOW)
                    .spawn()
                    .unwrap();
                Ok(Host(child))
            })
        });
        let result = observed.recv_timeout(Duration::from_secs(8));
        drop(owner);
        worker.join().unwrap();
        assert_eq!(result, Ok(Status::Timeout as u8));
    }
}
