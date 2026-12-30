//! One demand-driven reader per media service. Never wait for a provider on
//! the playback or UI thread. A late result can only populate its own track.
use super::*;
use crate::widget::cover::MAX_BYTES;
use windows::Storage::Streams::DataReader;
use windows_future::{AsyncOperationCompletedHandler, IAsyncOperation};

pub(super) type Properties =
    windows::Media::Control::GlobalSystemMediaTransportControlsSessionMediaProperties;

// Waiting on the reader's apartment keeps WinRT streams off the UI thread.
// A new track or the last panel closing wakes this same wait immediately.
struct Request<'a> {
    slot: &'a Weak<Mutex<Slot>>,
    key: u64,
    deadline: Instant,
}

impl Request<'_> {
    fn current(&self, apply: impl FnOnce(&mut Slot)) -> bool {
        if let Some(state) = self.slot.upgrade()
            && let Ok(mut slot) = state.lock()
            && slot.key == self.key
        {
            apply(&mut slot);
            return true;
        }
        false
    }

    fn wait<T: windows::core::RuntimeType + 'static>(&self, op: IAsyncOperation<T>) -> Option<T> {
        let (tx, rx) = mpsc::sync_channel(1);
        let done = tx.clone();
        op.SetCompleted(&AsyncOperationCompletedHandler::new(move |_, _| {
            let _ = done.try_send(true);
            Ok(())
        }))
        .ok()?;
        if !self.current(|slot| slot.cancel = Some(tx))
            || rx.recv_timeout(self.deadline.saturating_duration_since(Instant::now())) != Ok(true)
        {
            let _ = op.Cancel();
            return None;
        }
        self.current(|slot| slot.cancel = None)
            .then(|| op.GetResults().ok())
            .flatten()
    }

    fn read(&self, properties: &Properties) -> Option<Cover> {
        let stream = self.wait(properties.Thumbnail().ok()?.OpenReadAsync().ok()?)?;
        let size = usize::try_from(stream.Size().ok()?).ok()?;
        if !(1..=MAX_BYTES).contains(&size) {
            return None;
        }
        let reader = DataReader::CreateDataReader(&stream.GetInputStreamAt(0).ok()?).ok()?;
        if self.wait(reader.LoadAsync(size as u32).ok()?)? as usize != size {
            return None;
        }
        let mut bytes = vec![0; size];
        reader.ReadBytes(&mut bytes).ok()?;
        Cover::decode(&bytes)
    }
}

#[derive(Default)]
struct Slot {
    key: u64,
    pending: Option<Properties>,
    cover: Option<Cover>,
    cancel: Option<SyncSender<bool>>,
}
impl Slot {
    fn cancel(&mut self) {
        if let Some(tx) = self.cancel.take() {
            let _ = tx.try_send(false);
        }
    }
    fn replace_track(&mut self, key: u64) {
        self.cancel();
        self.key = key;
        self.cover = None;
    }
}
impl Drop for Slot {
    fn drop(&mut self) {
        self.cancel();
    }
}

pub(super) struct Reader {
    slot: Arc<Mutex<Slot>>,
    send: SyncSender<()>,
}
impl Reader {
    pub fn start(wake: crate::widget::tsx::Wake) -> Option<Self> {
        let (send, rx) = mpsc::sync_channel(1);
        let slot = Arc::new(Mutex::new(Slot::default()));
        let state = Arc::downgrade(&slot);
        std::thread::Builder::new()
            .name("media-cover".into())
            .spawn(move || {
                if unsafe { RoInitialize(RO_INIT_MULTITHREADED) }.is_err() {
                    return;
                }
                for () in rx {
                    let Some((key, source)) = state.upgrade().and_then(|s| {
                        let mut slot = s.lock().ok()?;
                        Some((slot.key, slot.pending.take()?))
                    }) else {
                        continue;
                    };
                    let request = Request {
                        slot: &state,
                        key,
                        deadline: Instant::now() + Duration::from_secs(3),
                    };
                    if let Some(image) = request.read(&source)
                        && request.current(|slot| slot.cover = Some(image))
                    {
                        wake();
                    }
                }
                unsafe { RoUninitialize() };
            })
            .ok()?;
        Some(Self { slot, send })
    }
    pub fn get(&self, key: u64, properties: Properties) -> Option<Cover> {
        let mut slot = self.slot.lock().ok()?;
        if slot.key != key {
            slot.replace_track(key);
            if slot.pending.replace(properties).is_none() {
                let _ = self.send.try_send(());
            }
        }
        slot.cover.clone()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn superseded_or_closed_panels_stop_waiting_for_a_slow_provider() {
        for close in [false, true] {
            let state = Arc::new(Mutex::new(Slot::default()));
            let weak = Arc::downgrade(&state);
            let (release, blocked) = mpsc::channel();
            let worker = std::thread::spawn(move || {
                let op = IAsyncOperation::spawn(move || {
                    let _ = blocked.recv_timeout(Duration::from_secs(5));
                    Ok(1_u32)
                });
                let old = Request {
                    slot: &weak,
                    key: 0,
                    deadline: Instant::now() + Duration::from_secs(4),
                };
                assert!(old.wait(op).is_none());
                assert!(!old.current(|_| panic!("late cover published")));
            });
            let start = Instant::now();
            while state.lock().unwrap().cancel.is_none() {
                assert!(start.elapsed() < Duration::from_secs(2));
                std::thread::sleep(Duration::from_millis(5));
            }
            let start = Instant::now();
            if close {
                drop(state);
            } else {
                state.lock().unwrap().replace_track(1);
                let weak = Arc::downgrade(&state);
                let next = Request {
                    slot: &weak,
                    key: 1,
                    deadline: start + Duration::from_secs(2),
                };
                assert_eq!(next.wait(IAsyncOperation::ready(Ok(2_u32))), Some(2));
            }
            worker.join().unwrap();
            let _ = release.send(());
            assert!(start.elapsed() < Duration::from_secs(2));
        }
    }
}
