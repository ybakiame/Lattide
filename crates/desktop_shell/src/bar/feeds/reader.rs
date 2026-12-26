//! Only the isolated process opens the input. A supervisor owns the child
//! and its bounded pipe. The window thread only reads the latest snapshot.
use lattide_config::BuildSource;
use lattide_control::{
    build::{Diagnostics, Status},
    reader::{self as pipe, Channel, Frame},
    widget::Sample,
};
use std::{
    io::{self, Read, Write},
    os::windows::io::AsRawHandle,
    process::{Child, Command, Stdio},
    ptr::null_mut,
    sync::{
        Arc, Mutex,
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
pub(in crate::bar) fn run_host(channel: Channel) -> Result<(), String> {
    let mut input = io::stdin().lock();
    let mut out = io::stdout();
    let Ok(session) = pipe::Session::accept(channel, &mut input, &mut out) else {
        return Ok(());
    };
    drop(input);
    thread::Builder::new()
        .name("reader-owner".into())
        .spawn(|| {
            let _ = io::stdin().read(&mut [0; 1]);
            std::process::exit(0);
        })
        .map_err(|e| e.to_string())?;
    loop {
        if session.sample(&mut out).is_err() {
            return Ok(());
        }
        thread::sleep(INTERVAL);
    }
}

#[derive(Default)]
struct Latest {
    frame: Frame,
    version: u8,
    retries: u16,
}

impl Latest {
    fn status(status: Status, retries: u16) -> Self {
        Self {
            frame: Frame::status(status, 0),
            retries,
            version: 0,
        }
    }
    fn snapshot(&self) -> (Sample, Diagnostics) {
        let sample = self.frame.current();
        let info = Diagnostics {
            status: sample.status,
            updated: self.frame.updated,
            version: self.version,
            retries: self.retries,
        };
        (sample, info)
    }
}

// Held only to replace or copy one bounded in-memory snapshot. No process,
// pipe or file operations are performed while holding this lock.
type Shared = Arc<Mutex<Latest>>;

pub(in crate::bar) struct Subscription {
    pub source: BuildSource,
    latest: Shared,
    // Disconnecting this channel wakes a sleeping supervisor immediately.
    _owner: Sender<()>,
}

impl Subscription {
    pub fn start(source: BuildSource) -> io::Result<Self> {
        Self::subscribe(Channel::Build, source)
    }
    pub(super) fn subscribe(channel: Channel, source: BuildSource) -> io::Result<Self> {
        let latest = Arc::new(Mutex::new(Latest::status(Status::Starting, 0)));
        let state = latest.clone();
        let (owner, stop) = mpsc::channel();
        thread::Builder::new()
            .name("reader-supervisor".into())
            .spawn(move || supervise(state, stop, || Host::launch(channel, source)))?;
        Ok(Self {
            source,
            latest,
            _owner: owner,
        })
    }
    pub fn status(&self) -> Diagnostics {
        self.snapshot().1
    }
    pub(super) fn snapshot(&self) -> (Sample, Diagnostics) {
        self.latest.lock().unwrap().snapshot()
    }
}

struct Host {
    child: Child,
    channel: Channel,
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
    fn launch(channel: Channel, source: BuildSource) -> io::Result<Self> {
        let mut host = Self {
            channel,
            source,
            session: None,
            child: Command::new(std::env::current_exe()?)
                .arg(match channel {
                    Channel::Build => "--build-host",
                    Channel::Widget => "--feed-host",
                })
                .stdin(Stdio::piped())
                .stdout(Stdio::piped())
                .stderr(Stdio::null())
                .spawn()?,
        };
        host.child
            .stdin
            .as_mut()
            .unwrap()
            .write_all(&channel.offer(source))?;
        Ok(host)
    }
    fn poll(&mut self) -> io::Result<Option<Latest>> {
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
            self.session = Some(pipe::Session::confirm(self.channel, self.source, ack)?);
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
            latest = Some(Latest {
                frame: session.decode(frame)?,
                version: session.version(),
                retries: 0,
            });
        }
        Ok(latest)
    }
}

fn supervise(latest: Shared, stop: Receiver<()>, mut launch: impl FnMut() -> io::Result<Host>) {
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
                            *latest.lock().unwrap() = value;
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
        *latest.lock().unwrap() = Latest::status(reason, retries);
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
        let latest = Arc::new(Mutex::new(Latest::status(Status::Starting, 0)));
        let state = latest.clone();
        let worker = thread::spawn(move || {
            let mut first = true;
            supervise(state.clone(), stop, move || {
                if !first {
                    events.send(state.lock().unwrap().snapshot().1).unwrap();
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
                    channel: Channel::Widget,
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

    #[test]
    fn duplicate_widgets_share_one_snapshot_and_revoke_immediately() {
        use super::super::Feeds;
        let mut feeds = Feeds::default();
        let mut config = lattide_config::Config::parse(
            "gap=8\ncolumn_width=45\nbar=true\nwidget_sources=['local.ci','local.jobs']",
        )
        .unwrap();
        let ci = BuildSource::parse("local.ci").unwrap();
        let jobs = BuildSource::parse("local.jobs").unwrap();
        let mut receivers = Vec::new();
        // Stand in for the supervisors without launching any real process.
        for source in [ci, jobs] {
            let mut latest = Latest::status(Status::Success, 2);
            latest.frame.sample.value = source.name();
            let (_owner, stop) = mpsc::channel();
            feeds.active.insert(
                source,
                Subscription {
                    source,
                    latest: Arc::new(Mutex::new(latest)),
                    _owner,
                },
            );
            receivers.push(stop);
        }
        feeds.update(&config, [ci, jobs, ci]);
        assert_eq!(feeds.diagnostics().len(), 2);
        assert_eq!(feeds.get(Some(ci)).value, "local.ci");
        assert_eq!(feeds.get(Some(jobs)).value, "local.jobs");
        feeds.update(&config, [jobs, ci]);
        for stop in &receivers {
            assert_eq!(stop.try_recv(), Err(mpsc::TryRecvError::Empty));
        }
        config.widget_sources.retain(|s| *s == jobs);
        feeds.update(&config, [ci, jobs]);
        assert_eq!(
            receivers[0].try_recv(),
            Err(mpsc::TryRecvError::Disconnected)
        );
        assert_eq!(
            feeds.get(Some(ci)),
            Sample {
                status: Status::Denied,
                ..Default::default()
            }
        );
        assert_eq!(feeds.diagnostics()[0].1.retries, 0);
        assert_eq!(feeds.get(Some(jobs)).value, "local.jobs");
        config.external_enabled = false;
        feeds.update(&config, [ci, jobs]);
        assert_eq!(
            receivers[1].try_recv(),
            Err(mpsc::TryRecvError::Disconnected)
        );
        assert_eq!(
            feeds.get(Some(jobs)),
            Sample {
                status: Status::Denied,
                ..Default::default()
            }
        );
        feeds.update(&config, []);
        assert!(feeds.diagnostics().is_empty());
        assert_eq!(feeds.get(Some(ci)), Sample::default());
    }
}
