use super::*;
use windows::{
    Win32::System::WinRT::{RO_INIT_MULTITHREADED, RoInitialize, RoUninitialize},
    core::Result,
};
use windows_sys::Win32::System::Power::GetSystemPowerStatus;

pub(super) enum Target {
    Audio(sound::Control),
    Wifi(connectivity::Profile),
}
pub(super) struct Scan<'a> {
    pub data: Snapshot,
    previous: &'a Keys,
    keys: Keys,
    targets: Vec<(u32, Target)>,
}
impl Scan<'_> {
    pub fn add(&mut self, key: String, mut row: Device, target: Option<Target>) -> u32 {
        let id = self.keys.id(self.previous, key);
        row.id = id;
        self.data.items.push(row);
        if let Some(t) = target {
            self.targets.push((id, t))
        }
        id
    }
    pub fn partial(&mut self) {
        self.data.status = Status::Partial
    }
    fn apply(&self, job: &Job) -> Outcome {
        use Outcome::*;
        let Some(cmd) = job.resolve(&self.data) else {
            return Stale;
        };
        if let Some(id) = cmd.target() {
            let Some((_, target)) = self.targets.iter().find(|(k, _)| *k == id) else {
                return Stale;
            };
            return match target {
                Target::Audio(a) => a.apply(cmd),
                Target::Wifi(p) => p.apply(cmd),
            };
        }
        let uri = match cmd {
            Command::BluetoothSettings => windows::core::w!("ms-settings:bluetooth"),
            Command::NetworkSettings => windows::core::w!("ms-settings:network-status"),
            Command::SoundSettings => windows::core::w!("ms-settings:sound"),
            _ => return Stale,
        };
        use windows::Win32::UI::Shell::ShellExecuteW;
        use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
        let status = unsafe { ShellExecuteW(None, None, uri, None, None, SW_SHOWNORMAL) };
        if status.0 as isize > 32 {
            Opened
        } else {
            Failed
        }
    }
}
fn sample(domain: Domain, keys: &Keys) -> Scan<'_> {
    let mut scan = Scan {
        data: Snapshot::empty(domain, Status::Ready),
        previous: keys,
        keys: Keys::default(),
        targets: vec![],
    };
    let result = match domain {
        Domain::Audio => sound::collect(&mut scan),
        Domain::Network => connectivity::network(&mut scan),
        Domain::Bluetooth => connectivity::bluetooth(&mut scan),
        Domain::Power => power(&mut scan),
    };
    if result.is_err() {
        scan.data = Snapshot::empty(domain, Status::Unavailable);
        scan.keys = Keys::default();
        scan.targets.clear();
    }
    scan
}

fn power(scan: &mut Scan) -> Result<()> {
    let mut p = Default::default();
    if unsafe { GetSystemPowerStatus(&mut p) } == 0 {
        return Err(windows::core::Error::from_thread());
    }
    let data = power_snapshot(
        p.ACLineStatus,
        p.BatteryFlag,
        p.BatteryLifePercent,
        p.BatteryLifeTime,
    );
    scan.data.status = data.status;
    for row in data.items {
        scan.add(format!("{:?}", row.kind), row, None);
    }
    Ok(())
}

pub(super) fn run(
    domain: Domain,
    latest: Arc<Mutex<(Instant, Snapshot)>>,
    rx: mpsc::Receiver<Job>,
) {
    if unsafe { RoInitialize(RO_INIT_MULTITHREADED) }.is_err() {
        latest.lock().unwrap().1.status = Status::Unavailable;
        return;
    }
    let delay = Duration::from_millis(match domain {
        Domain::Audio => 500,
        Domain::Network => 3000,
        Domain::Bluetooth => 5000,
        Domain::Power => 6000,
    });
    let mut keys = Keys::default();
    let mut job: Option<Job> = None;
    loop {
        let completed = job.take().map(|request| {
            let scan = sample(domain, &keys);
            let result = scan.apply(&request);
            keys = scan.keys;
            (request, result)
        });
        // Publish the readback before the receipt, including on partial failure.
        let scan = sample(domain, &keys);
        *latest.lock().unwrap() = (Instant::now(), scan.data);
        drop(scan.targets);
        keys = scan.keys;
        if let Some((request, result)) = completed {
            request.finish(result);
        }
        match rx.recv_timeout(delay) {
            Ok(next) => job = Some(next),
            Err(mpsc::RecvTimeoutError::Disconnected) => break,
            _ => {}
        }
    }
    unsafe { RoUninitialize() }
}

#[cfg(test)]
pub(crate) fn mixer_readback(instance: &str) -> Option<(u8, bool)> {
    let keys = Keys::default();
    let scan = sample(Domain::Audio, &keys);
    let (_, id) = scan.keys.0.iter().find(|(key, _)| {
        key.strip_prefix("session/")
            .and_then(|s| s.split_once('/'))
            .is_some_and(|(_, token)| token == instance)
    })?;
    let session = scan.data.items.iter().find(|r| r.id == *id)?;
    let endpoint = scan
        .data
        .items
        .iter()
        .find(|r| Some(r.id) == session.output)?;
    Some((session.level?, endpoint.primary))
}

#[cfg(test)]
pub(crate) fn probe_private(key: &str) -> Result<()> {
    let keys = Keys::default();
    let scan = sample(Domain::Audio, &keys);
    let id = *scan
        .keys
        .0
        .iter()
        .find(|(k, _)| {
            k.strip_prefix("session/")
                .and_then(|s| s.split_once('/'))
                .is_some_and(|(_, instance)| instance == key)
        })
        .expect("silent test stream")
        .1;
    let next = sample(Domain::Audio, &scan.keys);
    let scope = Arc::new(());
    let cmd = Command::Level(id, 42);
    let job = Job {
        cmd,
        output_step: None,
        scope: Arc::downgrade(&scope),
        reply: Arc::new(Mutex::new(Receipt {
            command: cmd,
            outcome: Outcome::Pending,
        })),
        expires: Instant::now() + Duration::from_secs(2),
    };
    assert_eq!(next.apply(&job), Outcome::Applied);
    drop(scope);
    assert_eq!(next.apply(&job), Outcome::Stale);
    Ok(())
}
#[test]
#[ignore = "Read-only device inventory on a Windows desktop"]
fn inspect_devices() {
    unsafe { RoInitialize(RO_INIT_MULTITHREADED).unwrap() }
    for d in Domain::ALL {
        let keys = Keys::default();
        let s = sample(d, &keys);
        let count = |kind| s.data.items.iter().filter(|r| r.kind == kind).count();
        println!(
            "{d:?} {:?}, rows {}, outputs {}, sessions {}, wifi {}, bluetooth {}, batteries {}",
            s.data.status,
            s.data.items.len(),
            count(Kind::Output),
            count(Kind::Session),
            count(Kind::Wifi),
            count(Kind::Bluetooth),
            count(Kind::Battery)
        );
        assert!(matches!(s.data.status, Status::Ready | Status::Partial));
        if d == Domain::Audio {
            assert_eq!(s.data.items.iter().filter(|r| r.primary).count(), 1);
            assert!(s.data.items.iter().filter_map(|r| r.output).all(|id| {
                s.data
                    .items
                    .iter()
                    .any(|r| r.id == id && r.kind == Kind::Output)
            }));
        }
    }
    println!("Output policy available: {}", sound::can_switch());
    unsafe { RoUninitialize() }
}
