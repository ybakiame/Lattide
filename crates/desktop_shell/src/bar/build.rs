//! Only the isolated process opens the input. A supervisor owns the child
//! and its bounded pipe. The window thread only reads the latest snapshot.
use lattide_config::BuildSource;
use lattide_control::build::{self, Diagnostics, Status, pipe};
use std::{
    io::{self, Read, Write},
    os::windows::io::AsRawHandle,
    process::{Child, Command, Stdio},
    ptr::null_mut,
    sync::{
        Arc,
        atomic::{AtomicU64, Ordering},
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
    let mut out = io::stdout();
    let Ok(session) = pipe::Session::accept(&mut input, &mut out) else {
        return Ok(());
    };
    drop(input);
    thread::Builder::new()
        .name("build-owner".into())
        .spawn(|| {
            let _ = io::stdin().read(&mut [0; 1]);
            std::process::exit(0);
        })
        .map_err(|e| e.to_string())?;
    loop {
        if session
            .send(&mut out, build::sample(session.source()))
            .is_err()
        {
            return Ok(());
        }
        thread::sleep(INTERVAL);
    }
}

pub(super) struct Subscription {
    pub source: BuildSource,
    latest: Arc<AtomicU64>,
    // Disconnecting this channel wakes a sleeping supervisor immediately.
    _owner: Sender<()>,
}

impl Subscription {
    pub fn start(source: BuildSource) -> io::Result<Self> {
        let latest = Arc::new(AtomicU64::new(Status::Starting as u64));
        let state = latest.clone();
        let (owner, stop) = mpsc::channel();
        thread::Builder::new()
            .name("build-supervisor".into())
            .spawn(move || supervise(state, stop, || Host::launch(source)))?;
        Ok(Self {
            source,
            latest,
            _owner: owner,
        })
    }
    pub fn status(&self) -> Diagnostics {
        Diagnostics::unpack(self.latest.load(Ordering::Relaxed))
    }
}

struct Host {
    child: Child,
    source: BuildSource,
    session: Option<pipe::Session>,
}
impl Drop for Host {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}
impl Host {
    fn launch(source: BuildSource) -> io::Result<Self> {
        let mut host = Self {
            source,
            session: None,
            child: Command::new(std::env::current_exe()?)
                .arg("--build-host")
                .stdin(Stdio::piped())
                .stdout(Stdio::piped())
                .stderr(Stdio::null())
                .spawn()?,
        };
        host.child
            .stdin
            .as_mut()
            .unwrap()
            .write_all(&pipe::offer(source))?;
        Ok(host)
    }
    fn poll(&mut self) -> io::Result<Option<Diagnostics>> {
        if self.child.try_wait()?.is_some() {
            return Err(io::ErrorKind::BrokenPipe.into());
        }
        let pipe = self.child.stdout.as_mut().unwrap();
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
        let mut available = size as usize;
        if self.session.is_none() {
            if available < pipe::HEADER {
                return Ok(None);
            }
            let mut ack = [0; pipe::HEADER];
            pipe.read_exact(&mut ack)?;
            self.session = Some(pipe::Session::confirm(self.source, ack)?);
            available -= pipe::HEADER;
        }
        let session = self.session.unwrap();
        let width = session.width();
        // Leave partial frames in the pipe. Validate every complete frame
        // even though only the most recent value is displayed.
        let mut frames = [0; 8 * pipe::MAX_FRAME];
        if available > 8 * width {
            return Err(io::ErrorKind::InvalidData.into());
        }
        let data = &mut frames[..available / width * width];
        pipe.read_exact(data)?;
        let mut latest = None;
        for frame in data.chunks_exact(width) {
            let (status, updated) = session.decode(frame)?;
            latest = Some(Diagnostics {
                status,
                updated,
                version: session.version(),
                retries: 0,
            });
        }
        Ok(latest)
    }
}

fn supervise(
    latest: Arc<AtomicU64>,
    stop: Receiver<()>,
    mut launch: impl FnMut() -> io::Result<Host>,
) {
    let mut retry = INTERVAL;
    let mut retries = 0u16;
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
                        Ok(Some(mut value)) => {
                            value.retries = retries;
                            latest.store(value.pack(), Ordering::Relaxed);
                            last = Instant::now();
                            if start.elapsed() >= DEADLINE {
                                retry = INTERVAL;
                            }
                        }
                        Ok(None) if last.elapsed() >= DEADLINE => break Status::Timeout,
                        Ok(None) => {}
                        Err(e) if e.kind() == io::ErrorKind::InvalidData => {
                            break Status::Incompatible;
                        }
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
        retries = retries.saturating_add(1);
        latest.store(
            Diagnostics {
                status: reason,
                retries,
                ..Default::default()
            }
            .pack(),
            Ordering::Relaxed,
        );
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
        let latest = Arc::new(AtomicU64::new(Status::Starting as u64));
        let state = latest.clone();
        let worker = thread::spawn(move || {
            let mut first = true;
            supervise(state.clone(), stop, move || {
                if !first {
                    events
                        .send(Diagnostics::unpack(state.load(Ordering::Relaxed)))
                        .unwrap();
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
                Ok(Host {
                    child,
                    source: BuildSource::DEFAULT,
                    session: None,
                })
            })
        });
        let result = observed.recv_timeout(Duration::from_secs(8));
        drop(owner);
        worker.join().unwrap();
        assert_eq!(
            result,
            Ok(Diagnostics {
                status: Status::Timeout,
                retries: 1,
                ..Default::default()
            })
        );
    }
}
