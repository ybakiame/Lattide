//! One demand-driven reader per media service. Never wait for a provider on
//! the playback or UI thread. A late result can only populate its own track.
use super::*;
use crate::widget::cover::MAX_BYTES;
use windows::Storage::Streams::DataReader;
use windows_future::{AsyncOperationCompletedHandler, IAsyncOperation};

pub(super) type Properties =
    windows::Media::Control::GlobalSystemMediaTransportControlsSessionMediaProperties;

// A stalled player must not block the next track or keep a closed panel's
// worker around indefinitely. Keep the stream on the reader's apartment.
fn wait<T: windows::core::RuntimeType + 'static>(
    op: IAsyncOperation<T>,
    deadline: Instant,
) -> Option<T> {
    let (tx, rx) = mpsc::sync_channel(1);
    op.SetCompleted(&AsyncOperationCompletedHandler::new(move |_, _| {
        let _ = tx.try_send(());
        Ok(())
    }))
    .ok()?;
    if rx
        .recv_timeout(deadline.saturating_duration_since(Instant::now()))
        .is_err()
    {
        let _ = op.Cancel();
        return None;
    }
    op.GetResults().ok()
}

fn read(properties: &Properties) -> Option<Cover> {
    let deadline = Instant::now() + Duration::from_secs(3);
    let stream = wait(properties.Thumbnail().ok()?.OpenReadAsync().ok()?, deadline)?;
    let size = usize::try_from(stream.Size().ok()?).ok()?;
    if !(1..=MAX_BYTES).contains(&size) {
        return None;
    }
    let reader = DataReader::CreateDataReader(&stream.GetInputStreamAt(0).ok()?).ok()?;
    if wait(reader.LoadAsync(size as u32).ok()?, deadline)? as usize != size {
        return None;
    }
    let mut bytes = vec![0; size];
    reader.ReadBytes(&mut bytes).ok()?;
    Cover::decode(&bytes)
}

#[derive(Default)]
struct Slot {
    key: u64,
    pending: Option<Properties>,
    cover: Option<Cover>,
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
                    let image = read(&source);
                    if let Some(s) = state.upgrade()
                        && let Ok(mut slot) = s.lock()
                        && slot.key == key
                        && image.is_some()
                    {
                        slot.cover = image;
                        drop(slot);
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
            slot.key = key;
            slot.cover = None;
            if slot.pending.replace(properties).is_none() {
                let _ = self.send.try_send(());
            }
        }
        slot.cover.clone()
    }
}
