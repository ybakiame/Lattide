//! One event subscription per active media service, shared by the bar and panels.
use crate::widget::cover::Cover;
pub use lattide_config::widget_data::MediaCommand as Action;
use lattide_config::widget_data::PlayerSnapshot;
mod artwork;
use std::{
    sync::{
        Arc, Mutex, Weak,
        atomic::{AtomicBool, AtomicU64, Ordering},
        mpsc::{self, RecvTimeoutError, SyncSender},
    },
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};
use windows::{
    Foundation::TypedEventHandler,
    Media::Control::{
        GlobalSystemMediaTransportControlsSession as Session,
        GlobalSystemMediaTransportControlsSessionManager as Manager,
        GlobalSystemMediaTransportControlsSessionPlaybackStatus as Status,
    },
    Win32::System::WinRT::{RO_INIT_MULTITHREADED, RoInitialize, RoUninitialize},
};

// Windows media timestamps are 100 ns intervals since 1601. Clamp missing
// or inconsistent time ranges instead of claiming a duration for live streams.
fn timeline(start: i64, end: i64, position: i64, age_ms: u64, rate: f64) -> Option<(u64, u64)> {
    let duration = u64::try_from(end.checked_sub(start)? / 10_000)
        .ok()
        .filter(|n| *n > 0)?;
    let offset = position.saturating_sub(start).max(0) as u64 / 10_000;
    let elapsed = (age_ms as f64 * rate) as u64;
    Some((offset.saturating_add(elapsed).min(duration), duration))
}

#[derive(Clone, Debug, PartialEq)]
pub struct Track {
    pub label: String,
    pub player: PlayerSnapshot,
    source: windows::core::HSTRING,
    properties: Option<artwork::Properties>,
    cover_key: u64,
    sampled: Instant,
    rate: f64,
}
impl Track {
    pub fn button(&self, index: i32) -> Option<Action> {
        [Action::Previous, Action::Toggle, Action::Next]
            .get(index as usize)
            .copied()
            .filter(|&command| self.player.supports(command))
    }

    pub fn snapshot(&self) -> PlayerSnapshot {
        let mut data = self.player.clone();
        if let (Some(pos), Some(duration)) = (data.position_ms, data.duration_ms) {
            let elapsed = (self.sampled.elapsed().as_secs_f64() * 1000. * self.rate) as u64;
            data.position_ms = Some(pos.saturating_add(elapsed).min(duration));
        }
        data
    }

    fn same_target(&self, other: &Self) -> bool {
        let (a, b) = (&self.player, &other.player);
        self.source == other.source
            && a.title == b.title
            && a.artist == b.artist
            && a.playing == b.playing
            && a.duration_ms == b.duration_ms
            && a.can_toggle == b.can_toggle
            && a.can_previous == b.can_previous
            && a.can_next == b.can_next
    }

    fn read(s: &Session) -> Option<Self> {
        let info = s.GetPlaybackInfo().ok()?;
        let playing = match info.PlaybackStatus().ok()? {
            Status::Playing => true,
            Status::Paused => false,
            _ => return None,
        };
        let controls = info.Controls().ok()?;
        let props = s.TryGetMediaPropertiesAsync().ok()?.join().ok()?;
        let title = props.Title().ok()?.to_string();
        if title.trim().is_empty() {
            return None;
        }
        let artist = props.Artist().unwrap_or_default().to_string();
        let label = if artist.trim().is_empty() {
            title.clone()
        } else {
            format!("{title}  ·  {artist}")
        };
        let toggle = controls.IsPlayPauseToggleEnabled().unwrap_or(false)
            || (if playing {
                controls.IsPauseEnabled()
            } else {
                controls.IsPlayEnabled()
            })
            .unwrap_or(false);
        let rate = if playing {
            info.PlaybackRate()
                .and_then(|v| v.Value())
                .ok()
                .filter(|r| r.is_finite() && *r >= 0.)
                .unwrap_or(1.)
        } else {
            0.
        };
        let times = s.GetTimelineProperties().ok().and_then(|t| {
            let updated = t
                .LastUpdatedTime()
                .ok()
                .map(|t| t.UniversalTime)
                .unwrap_or(0);
            let age = if updated > 0 {
                let now = SystemTime::now()
                    .duration_since(UNIX_EPOCH)
                    .ok()?
                    .as_millis() as i64
                    + 11_644_473_600_000;
                now.saturating_sub(updated / 10_000).max(0) as u64
            } else {
                0
            };
            timeline(
                t.StartTime().ok()?.Duration,
                t.EndTime().ok()?.Duration,
                t.Position().ok()?.Duration,
                age,
                rate,
            )
        });
        let clean = |s: &str| s.chars().filter(|c| !c.is_control()).take(200).collect();
        Some(Self {
            source: s.SourceAppUserModelId().ok()?,
            properties: Some(props),
            cover_key: 0,
            label: clean(&label),
            sampled: Instant::now(),
            rate,
            player: PlayerSnapshot {
                title: clean(&title),
                artist: clean(&artist),
                playing,
                can_toggle: toggle,
                can_previous: controls.IsPreviousEnabled().unwrap_or(false),
                can_next: controls.IsNextEnabled().unwrap_or(false),
                position_ms: times.map(|t| t.0),
                duration_ms: times.map(|t| t.1),
                generation: 0,
            },
        })
    }
    fn send(&self, s: &Session, action: Action) {
        if !self.player.supports(action) || !Self::read(s).is_some_and(|t| self.same_target(&t)) {
            return;
        }
        let op = match action {
            Action::Previous => s.TrySkipPreviousAsync(),
            Action::Next => s.TrySkipNextAsync(),
            Action::Toggle => {
                let Ok(info) = s.GetPlaybackInfo() else {
                    return;
                };
                if info
                    .Controls()
                    .is_ok_and(|c| c.IsPlayPauseToggleEnabled().unwrap_or(false))
                {
                    s.TryTogglePlayPauseAsync()
                } else if info.PlaybackStatus() == Ok(Status::Playing) {
                    s.TryPauseAsync()
                } else {
                    s.TryPlayAsync()
                }
            }
        };
        let _ = op.and_then(|op| op.join());
    }
}

enum Message {
    Changed,
    Control(u64, Action),
}

struct Inbox {
    tx: SyncSender<Message>,
    dirty: AtomicBool,
    artwork_changed: AtomicBool,
}
impl Inbox {
    fn invalidate(&self) {
        if !self.dirty.swap(true, Ordering::AcqRel) {
            // A full channel already wakes the reader, which always re-samples.
            let _ = self.tx.try_send(Message::Changed);
        }
    }
}

// Handlers hold only a weak sender. Releasing the last consumer wakes the
// worker, which unregisters on its own WinRT apartment before leaving it.
#[derive(Default)]
struct Subscriptions(Vec<Box<dyn FnOnce()>>);
impl Drop for Subscriptions {
    fn drop(&mut self) {
        for remove in self.0.drain(..) {
            remove();
        }
    }
}
macro_rules! watch {
    ($watch:expr, $source:expr, $inbox:expr, $add:ident, $remove:ident, $art:expr) => {{
        let weak = $inbox.clone();
        let owner = $source.clone();
        if let Ok(token) = owner.$add(&TypedEventHandler::new(move |_, _| {
            if let Some(mailbox) = weak.upgrade() {
                if $art {
                    mailbox.artwork_changed.store(true, Ordering::Release);
                }
                mailbox.invalidate();
            }
            Ok(())
        })) {
            $watch.0.push(Box::new(move || {
                let _ = owner.$remove(token);
            }));
        }
    }};
}

pub struct Player {
    latest: Arc<Mutex<Option<Track>>>,
    inbox: Arc<Inbox>,
    notify: crate::widget::tsx::Wake,
    art: Option<artwork::Reader>,
}
impl Player {
    pub fn start(notify: crate::widget::tsx::Wake) -> Option<Self> {
        Self::start_with(|m| m.GetCurrentSession().ok(), notify)
    }

    fn start_with(
        select: impl Fn(&Manager) -> Option<Session> + Send + 'static,
        notify: crate::widget::tsx::Wake,
    ) -> Option<Self> {
        let latest = Arc::new(Mutex::new(None));
        let state = latest.clone();
        let (tx, rx) = mpsc::sync_channel(8);
        let inbox = Arc::new(Inbox {
            tx,
            dirty: AtomicBool::new(false),
            artwork_changed: AtomicBool::new(false),
        });
        let weak = Arc::downgrade(&inbox);
        let signal = notify.clone();
        std::thread::Builder::new()
            .name("lattide-media".into())
            .spawn(move || {
                if unsafe { RoInitialize(RO_INIT_MULTITHREADED) }.is_err() {
                    return;
                }
                monitor(select, signal, state, weak, rx);
                unsafe { RoUninitialize() };
            })
            .ok()?;
        Some(Self {
            latest,
            inbox,
            notify,
            art: None,
        })
    }
    pub fn cover(&mut self, generation: u64) -> Option<Cover> {
        let track = self
            .snapshot()
            .filter(|t| t.player.generation == generation)?;
        if self.art.is_none() {
            self.art = artwork::Reader::start(self.notify.clone());
        }
        self.art.as_mut()?.get(track.cover_key, track.properties?)
    }
    pub fn release_cover(&mut self) {
        self.art = None;
    }
    pub fn snapshot(&self) -> Option<Track> {
        self.latest.lock().ok()?.clone()
    }
    pub fn click(&self, track: &Track, action: Action) {
        self.control(track.player.generation, action);
    }
    pub fn control(&self, generation: u64, action: Action) {
        let _ = self.inbox.tx.try_send(Message::Control(generation, action));
    }
}

fn monitor(
    select: impl Fn(&Manager) -> Option<Session>,
    notify: crate::widget::tsx::Wake,
    state: Arc<Mutex<Option<Track>>>,
    inbox: Weak<Inbox>,
    rx: mpsc::Receiver<Message>,
) {
    static NEXT: AtomicU64 = AtomicU64::new(1);
    let mut manager = None;
    let mut previous = None;
    let mut global = Subscriptions::default();
    let mut local = Subscriptions::default();
    let mut settle = None;
    let mut cover_key = 0;
    loop {
        let art_dirty = if let Some(m) = inbox.upgrade() {
            m.dirty.store(false, Ordering::Release);
            m.artwork_changed.swap(false, Ordering::AcqRel)
        } else {
            break;
        };
        if manager.is_none() {
            manager = Manager::RequestAsync().and_then(|op| op.join()).ok();
            if let Some(m) = &manager {
                watch!(
                    global,
                    m,
                    inbox,
                    CurrentSessionChanged,
                    RemoveCurrentSessionChanged,
                    false
                );
                watch!(
                    global,
                    m,
                    inbox,
                    SessionsChanged,
                    RemoveSessionsChanged,
                    false
                );
            }
        }
        let session = manager.as_ref().and_then(&select);
        let switched = session != previous;
        if switched {
            local = Subscriptions::default();
            if let Some(s) = &session {
                watch!(
                    local,
                    s,
                    inbox,
                    PlaybackInfoChanged,
                    RemovePlaybackInfoChanged,
                    false
                );
                watch!(
                    local,
                    s,
                    inbox,
                    MediaPropertiesChanged,
                    RemoveMediaPropertiesChanged,
                    true
                );
                watch!(
                    local,
                    s,
                    inbox,
                    TimelinePropertiesChanged,
                    RemoveTimelinePropertiesChanged,
                    false
                );
            }
            previous = session;
        }
        let mut track = previous.as_ref().and_then(Track::read);
        let changed = {
            let mut last = state.lock().unwrap();
            if let Some(current) = track.as_mut() {
                if switched
                    || art_dirty
                    || last.as_ref().is_none_or(|old| {
                        old.source != current.source
                            || old.player.title != current.player.title
                            || old.player.artist != current.player.artist
                            || old.player.duration_ms != current.player.duration_ms
                    })
                {
                    cover_key += 1;
                }
                current.cover_key = cover_key;
                current.player.generation = match last.as_ref() {
                    Some(old) if !switched && current.same_target(old) => old.player.generation,
                    _ => NEXT.fetch_add(1, Ordering::Relaxed),
                };
            }
            let generation = |t: &Option<Track>| t.as_ref().map(|t| t.player.generation);
            let changed = generation(&last) != generation(&track);
            *last = track.clone();
            changed
        };
        if changed {
            settle = None;
        }
        if changed || art_dirty {
            notify();
        }
        // Some providers report acceptance before publishing playback info.
        // Retry briefly in that window, then fall back to the recovery poll.
        let delay = if let Some(at) = settle
            && Instant::now() < at
        {
            Duration::from_millis(70)
        } else if global.0.len() != 2 || (previous.is_some() && local.0.len() != 3) {
            Duration::from_millis(1300)
        } else {
            Duration::from_secs(5)
        };
        match rx.recv_timeout(delay) {
            Ok(Message::Control(generation, action)) => {
                if let Some(shown) = track
                    && shown.player.generation == generation
                    && let Some(current) = manager.as_ref().and_then(&select)
                    && previous.as_ref() == Some(&current)
                    && inbox.strong_count() > 0
                {
                    shown.send(&current, action);
                    settle = Some(Instant::now() + Duration::from_millis(500));
                }
            }
            Ok(Message::Changed) | Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => break,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn timeline_bounds_and_rates() {
        assert_eq!(timeline(0, 0, 0, 0, 1.), None);
        assert_eq!(timeline(20_000, 10_000, 0, 0, 1.), None);
        assert_eq!(timeline(10_000, 110_000, 30_000, 2, 1.5), Some((5, 10)));
        assert_eq!(timeline(10_000, 110_000, 30_000, 90, 0.), Some((2, 10)));
        assert_eq!(timeline(10_000, 110_000, 30_000, 90, 1.), Some((10, 10)));
    }

    #[test]
    fn supported_controls_only() {
        let t = Track {
            label: "Demo".into(),
            source: Default::default(),
            properties: None,
            cover_key: 0,
            sampled: Instant::now(),
            rate: 1.,
            player: PlayerSnapshot {
                title: "Demo".into(),
                playing: true,
                can_toggle: true,
                can_next: true,
                ..Default::default()
            },
        };
        assert_eq!(t.button(0), None);
        assert_eq!(t.button(1), Some(Action::Toggle));
        assert_eq!(t.button(2), Some(Action::Next));
        assert_eq!(t.button(3), None);
        let mut changed = t.clone();
        changed.player.position_ms = Some(190);
        assert!(t.same_target(&changed));
        changed.player.artist = "different".into();
        assert!(!t.same_target(&changed));
    }
    #[test]
    #[ignore = "read-only system media session check"]
    fn current_session() {
        unsafe { RoInitialize(RO_INIT_MULTITHREADED).unwrap() };
        {
            let m = Manager::RequestAsync().unwrap().join().unwrap();
            if let Ok(session) = m.GetCurrentSession() {
                let item = Track::read(&session);
                println!("active track available: {}", item.is_some());
                if let Some(t) = item {
                    assert!(!t.label.is_empty());
                }
            } else {
                println!("No current player");
            }
        }
        unsafe { RoUninitialize() };
    }
}

#[cfg(test)]
#[path = "media_fixture.rs"]
mod fixture;
