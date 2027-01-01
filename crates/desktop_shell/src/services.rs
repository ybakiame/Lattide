//! One lazy worker per service in each process. Native handles stay on the worker.
//! Only the subscribing instance receives its own action receipts.
pub use lattide_config::services::{
    Command, Device, Domain, Kind, Outcome, Receipt, Snapshot, Status,
};
use std::{
    sync::{Arc, Mutex, Weak, mpsc},
    time::{Duration, Instant},
};
#[cfg(windows)]
mod connectivity;
#[cfg(windows)]
pub(crate) mod native;
#[cfg(windows)]
mod sound;

struct Shared {
    latest: Arc<Mutex<(Instant, Snapshot)>>,
    tx: mpsc::SyncSender<Job>,
}
#[cfg_attr(not(any(windows, test)), allow(dead_code))]
struct Job {
    cmd: Command,
    // Only native wheel gestures can enqueue a relative change.
    output_step: Option<i16>,
    expires: Instant,
    reply: Arc<Mutex<Receipt>>,
    scope: Weak<()>,
}
#[cfg(any(windows, test))]
impl Job {
    fn valid(&self) -> bool {
        self.scope.strong_count() != 0 && Instant::now() < self.expires
    }
    fn resolve(&self, snapshot: &Snapshot) -> Option<Command> {
        if !self.valid() || !snapshot.supports(self.cmd) {
            return None;
        }
        if let Some(step) = self.output_step {
            let cmd = output_change(snapshot, self.cmd.target()?, step)?;
            self.reply.lock().unwrap().command = cmd;
            Some(cmd)
        } else {
            Some(self.cmd)
        }
    }
    fn finish(&self, outcome: Outcome) {
        self.reply.lock().unwrap().outcome = outcome;
    }
}
fn worker(domain: Domain) -> Arc<Shared> {
    static WORKERS: Mutex<Vec<(Domain, Weak<Shared>)>> = Mutex::new(Vec::new());
    let mut workers = WORKERS.lock().unwrap();
    workers.retain(|(_, w)| w.strong_count() != 0);
    if let Some(w) = workers
        .iter()
        .find(|(k, _)| *k == domain)
        .and_then(|(_, w)| w.upgrade())
    {
        return w;
    }
    let (tx, rx) = mpsc::sync_channel(32);
    let latest = Arc::new(Mutex::new((
        Instant::now(),
        Snapshot::empty(domain, Status::Loading),
    )));
    let shared = Arc::new(Shared {
        latest: latest.clone(),
        tx,
    });
    workers.push((domain, Arc::downgrade(&shared)));
    #[cfg(windows)]
    {
        let data = latest.clone();
        if std::thread::Builder::new()
            .name(format!("desktop-{domain:?}"))
            .spawn(move || native::run(domain, data, rx))
            .is_err()
        {
            latest.lock().unwrap().1.status = Status::Unavailable;
        }
    }
    #[cfg(not(windows))]
    {
        drop(rx);
        latest.lock().unwrap().1.status = Status::Unavailable;
    }
    shared
}

#[cfg(any(windows, test))]
fn output_change(s: &Snapshot, id: u32, step: i16) -> Option<Command> {
    if !s.supports(Command::Level(id, 0)) {
        return None;
    }
    let device = s
        .items
        .iter()
        .find(|r| r.id == id && r.kind == Kind::Output && r.primary)?;
    let level = i16::from(device.level?).saturating_add(step).clamp(0, 100);
    Some(Command::Level(id, level as u8))
}

pub struct Client {
    workers: Vec<Arc<Shared>>,
    scope: Arc<()>,
    last: Option<(Instant, Arc<Mutex<Receipt>>)>,
}
impl Client {
    pub fn new(domains: impl IntoIterator<Item = Domain>) -> Self {
        let mut workers = vec![];
        for d in domains {
            let w = worker(d);
            if !workers.iter().any(|v| Arc::ptr_eq(v, &w)) {
                workers.push(w)
            }
        }
        Self {
            workers,
            scope: Arc::new(()),
            last: None,
        }
    }
    pub fn snapshots(&self) -> Vec<Snapshot> {
        self.workers
            .iter()
            .map(|w| {
                let (at, mut s) = w.latest.lock().unwrap().clone();
                if at.elapsed() > Duration::from_secs(12) {
                    s = Snapshot::empty(s.domain, Status::Stale)
                }
                s
            })
            .collect()
    }
    pub fn result(&self) -> Option<Receipt> {
        let (at, ticket) = self.last.as_ref()?;
        let mut r = *ticket.lock().unwrap();
        if r.outcome == Outcome::Pending && at.elapsed() > Duration::from_secs(10) {
            r.outcome = Outcome::Failed
        }
        let lifetime = if r.command.domain() == Domain::Network {
            14
        } else {
            5
        };
        (at.elapsed() < Duration::from_secs(lifetime)).then_some(r)
    }
    #[cfg(any(windows, test))]
    pub(crate) fn step_output(&mut self, id: u32, step: i16) {
        let Some(cmd) = self
            .workers
            .iter()
            .find_map(|w| output_change(&w.latest.lock().unwrap().1, id, step))
        else {
            return;
        };
        self.enqueue(cmd, Some(step))
    }
    pub fn request(&mut self, cmd: Command) {
        self.enqueue(cmd, None)
    }
    fn enqueue(&mut self, cmd: Command, output_step: Option<i16>) {
        let now = Instant::now();
        let ticket = Arc::new(Mutex::new(Receipt {
            command: cmd,
            outcome: Outcome::Pending,
        }));
        let w = self.workers.iter().find(|w| {
            let (at, s) = &*w.latest.lock().unwrap();
            at.elapsed() < Duration::from_secs(12) && s.supports(cmd)
        });
        let job = Job {
            cmd,
            output_step,
            expires: now + Duration::from_secs(2),
            scope: Arc::downgrade(&self.scope),
            reply: ticket.clone(),
        };
        if let Some(w) = w {
            if w.tx.try_send(job).is_err() {
                ticket.lock().unwrap().outcome = Outcome::Failed;
            }
        } else {
            ticket.lock().unwrap().outcome = Outcome::Stale
        }
        self.last = Some((now, ticket));
    }
}

// Retain IDs only for uninterrupted observations of the exact native target.
// Retiring a key never makes it available to a subsequent row or subscriber.
#[cfg(any(windows, test))]
#[derive(Default)]
struct Keys(std::collections::HashMap<String, u32>);
#[cfg(any(windows, test))]
impl Keys {
    fn id(&mut self, previous: &Self, key: String) -> u32 {
        use std::sync::atomic::{AtomicU32, Ordering};
        // A restored extension state must not reliably address the first row
        // of the next host process. Within a process IDs advance monotonically.
        static NEXT: std::sync::LazyLock<AtomicU32> = std::sync::LazyLock::new(|| {
            use std::hash::{BuildHasher, RandomState};
            AtomicU32::new((RandomState::new().hash_one(()) as u32 >> 1) + 1)
        });
        let id = previous
            .0
            .get(&key)
            .copied()
            .unwrap_or_else(|| NEXT.fetch_add(1, Ordering::Relaxed));
        self.0.insert(key, id);
        id
    }
}

#[cfg(any(windows, test))]
fn power_snapshot(ac_line: u8, flags: u8, percent: u8, seconds: u32) -> Snapshot {
    let mut ac = Device::new(Kind::Mains, "外接电源");
    ac.active = (ac_line <= 1).then_some(ac_line == 1);
    let mut data = Snapshot::empty(Domain::Power, Status::Ready);
    data.items.push(ac);
    if flags == 255 {
        data.status = Status::Partial
    } else if flags & 128 == 0 {
        let mut b = Device::new(Kind::Battery, "电池");
        b.charging = Some(flags & 8 != 0);
        b.level = (percent <= 100).then_some(percent);
        b.remaining_minutes = (seconds != u32::MAX).then_some(seconds / 60);
        data.items.push(b);
    }
    data
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn battery_and_mains_survive_sleep_unknowns_and_real_zero() {
        let desktop = power_snapshot(1, 128, 255, u32::MAX);
        assert_eq!(desktop.items.len(), 1);
        assert_eq!(desktop.items[0].active, Some(true));
        let unknown = power_snapshot(255, 255, 255, u32::MAX);
        assert_eq!(unknown.status, Status::Partial);
        assert_eq!(unknown.items[0].active, None);
        let charging = power_snapshot(1, 8, 255, u32::MAX);
        assert_eq!(charging.items[1].charging, Some(true));
        assert_eq!(charging.items[1].level, None);
        assert_eq!(charging.items[1].remaining_minutes, None);
        let unplugged = power_snapshot(0, 4, 0, 0);
        assert_eq!(unplugged.items[1].level, Some(0));
        assert_eq!(unplugged.items[1].charging, Some(false));
        assert_eq!(unplugged.items[1].remaining_minutes, Some(0));
    }
    #[test]
    fn device_keys_survive_readback_but_not_removal_or_reroute() {
        let mut first = Keys::default();
        let id = first.id(&Keys::default(), "session/1/a".into());
        let mut second = Keys::default();
        assert_eq!(second.id(&first, "session/1/a".into()), id);
        assert_ne!(second.id(&first, "session/2/a".into()), id);
        assert_ne!(second.id(&Keys::default(), "session/1/a".into()), id);
    }
    #[test]
    fn wheel_steps_are_relative_to_the_latest_primary_output() {
        let (tx, rx) = mpsc::sync_channel(4);
        let mut state = lattide_config::services::sample().remove(0);
        let mut client = Client::new([]);
        client.workers.push(Arc::new(Shared {
            tx,
            latest: Arc::new(Mutex::new((Instant::now(), state.clone()))),
        }));
        client.step_output(3, 5);
        client.step_output(2, 5);
        assert!(rx.try_recv().is_err());
        client.step_output(1, 5);
        client.step_output(1, 5);
        let one = rx.try_recv().unwrap();
        let two = rx.try_recv().unwrap();
        assert_eq!(one.resolve(&state), Some(Command::Level(1, 55)));
        state.items[0].level = Some(55);
        assert_eq!(two.resolve(&state), Some(Command::Level(1, 60)));
        state.items[0].level = Some(98);
        assert_eq!(two.resolve(&state), Some(Command::Level(1, 100)));
        assert_eq!(output_change(&state, 1, -100), Some(Command::Level(1, 0)));
        state.items[0].primary = false;
        assert_eq!(two.resolve(&state), None);
        state.items[0].primary = true;
        drop(client);
        assert_eq!(two.resolve(&state), None);
    }
    #[test]
    fn private_receipts_expiry_and_last_owner_release() {
        let (tx, rx) = mpsc::sync_channel(4);
        let shared = Arc::new(Shared {
            tx,
            latest: Arc::new(Mutex::new((
                Instant::now(),
                lattide_config::services::sample().remove(0),
            ))),
        });
        let mut a = Client::new([]);
        let mut b = Client::new([]);
        a.workers.push(shared.clone());
        b.workers.push(shared.clone());
        a.request(Command::Level(3, 40));
        let job = rx.try_recv().unwrap();
        assert_eq!(job.cmd, Command::Level(3, 40));
        assert!(job.valid());
        job.finish(Outcome::Applied);
        assert_eq!(a.result().unwrap().outcome, Outcome::Applied);
        assert_eq!(b.result(), None);
        b.request(Command::Level(3, 44));
        let pending = rx.try_recv().unwrap();
        drop(b);
        assert!(!pending.valid());
        shared.latest.lock().unwrap().0 -= Duration::from_secs(15);
        assert_eq!(a.snapshots()[0].status, Status::Stale);
        a.request(Command::Level(3, 40));
        assert_eq!(a.result().unwrap().outcome, Outcome::Stale);
        drop(shared);
        drop(a);
        assert!(matches!(
            rx.try_recv(),
            Err(mpsc::TryRecvError::Disconnected)
        ));
    }
    #[test]
    fn clients_share_worker_and_unsubscribe_on_last_drop() {
        let a = Client::new([Domain::Power, Domain::Power]);
        let b = Client::new([Domain::Power]);
        assert_eq!(a.workers.len(), 1);
        assert!(Arc::ptr_eq(&a.workers[0], &b.workers[0]));
        let listener = Arc::downgrade(&a.workers[0]);
        drop(a);
        assert!(listener.upgrade().is_some());
        drop(b);
        assert!(listener.upgrade().is_none());
    }
}
