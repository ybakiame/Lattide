//! One event subscription per active media service, shared by the bar and panels.
use crate::widget::cover::Cover;
pub use lattide_config::widget_data::MediaCommand as Action;
use lattide_config::widget_data::{MediaStatus, PlayerSnapshot, VolumeStatus};
mod artwork;
pub(crate) mod mixer;
mod receipt;
mod shared;
use receipt::Command;
pub(super) use receipt::Ticket;
pub(super) use shared::Subscription;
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

use windows_future::{AsyncOperationCompletedHandler, IAsyncOperation};

// Keep a stalled provider from indefinitely blocking the media worker.
fn complete<T: windows::core::RuntimeType + 'static>(
    op: IAsyncOperation<T>,
    deadline: Instant,
    register: impl FnOnce(SyncSender<bool>) -> bool,
) -> Result<T, MediaStatus> {
    let (tx, rx) = mpsc::sync_channel(1);
    let done = tx.clone();
    op.SetCompleted(&AsyncOperationCompletedHandler::new(move |_, _| {
        let _ = done.try_send(true);
        Ok(())
    }))
    .map_err(|_| MediaStatus::Failed)?;
    if !register(tx)
        || rx.recv_timeout(deadline.saturating_duration_since(Instant::now())) != Ok(true)
    {
        let _ = op.Cancel();
        return Err(MediaStatus::Timeout);
    }
    op.GetResults().map_err(|_| MediaStatus::Failed)
}

fn read_operation<T: windows::core::RuntimeType + 'static>(op: IAsyncOperation<T>) -> Option<T> {
    complete(op, Instant::now() + Duration::from_secs(2), |_| true).ok()
}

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

// Windows expects absolute 100 ns ticks, while Slider commits whole percentages.
#[derive(Clone, Copy, Debug, PartialEq)]
struct SeekRange {
    start: i64,
    end: i64,
    min: i64,
    max: i64,
}
impl SeekRange {
    fn target(self, percent: u8) -> Option<i64> {
        let span = self.end.checked_sub(self.start)?;
        let min = self.min.max(self.start);
        let max = self.max.min(self.end);
        if percent > 100 || min >= max || span < 10_000 {
            return None;
        }
        let offset = (i128::from(span) * i128::from(percent) / 100) as i64;
        Some(self.start.checked_add(offset)?.clamp(min, max))
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Track {
    seek: Option<SeekRange>,
    audio_key: Option<mixer::Route>,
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
        self.player.playing == other.player.playing && self.same_controls(other)
    }

    fn same_controls(&self, other: &Self) -> bool {
        let (a, b) = (&self.player, &other.player);
        self.source == other.source
            && a.title == b.title
            && a.artist == b.artist
            && a.duration_ms == b.duration_ms
            && a.can_toggle == b.can_toggle
            && a.can_previous == b.can_previous
            && a.can_next == b.can_next
            && self.seek == other.seek
    }

    fn read(s: &Session) -> Option<Self> {
        let info = s.GetPlaybackInfo().ok()?;
        let playing = match info.PlaybackStatus().ok()? {
            Status::Playing => true,
            Status::Paused => false,
            _ => return None,
        };
        let controls = info.Controls().ok()?;
        let props = read_operation(s.TryGetMediaPropertiesAsync().ok()?)?;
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
        let mut seek = None;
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
            let start = t.StartTime().ok()?.Duration;
            let end = t.EndTime().ok()?.Duration;
            if controls.IsPlaybackPositionEnabled().unwrap_or(false)
                && let (Ok(min), Ok(max)) = (t.MinSeekTime(), t.MaxSeekTime())
            {
                let range = SeekRange {
                    start,
                    end,
                    min: min.Duration,
                    max: max.Duration,
                };
                if range.target(0).is_some() {
                    seek = Some(range);
                }
            }
            timeline(start, end, t.Position().ok()?.Duration, age, rate)
        });
        let clean = |s: &str| s.chars().filter(|c| !c.is_control()).take(200).collect();
        Some(Self {
            seek,
            audio_key: None,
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
                can_seek: seek.is_some() && times.is_some(),
                volume: None,
                volume_status: None,
                default_output: None,
                can_previous: controls.IsPreviousEnabled().unwrap_or(false),
                can_next: controls.IsNextEnabled().unwrap_or(false),
                position_ms: times.map(|t| t.0),
                duration_ms: times.map(|t| t.1),
                generation: 0,
                control_group: 0,
            },
        })
    }
    fn send(&self, manager: &Manager, s: &Session, command: &Command) -> MediaStatus {
        let action = command.action;
        if !self.player.supports(action) {
            return MediaStatus::Unavailable;
        }
        if !Self::read(s).is_some_and(|t| self.same_target(&t)) {
            return MediaStatus::Stale;
        }
        if let Some(status) = command.invalid() {
            return status;
        }
        let op = match action {
            Action::Seek(percent) => {
                let Some(target) = self.seek.and_then(|range| range.target(percent)) else {
                    return MediaStatus::Unavailable;
                };
                s.TryChangePlaybackPositionAsync(target)
            }
            Action::Volume(percent) => {
                // Re-resolve on every write, even if this was the same track.
                return match mixer::resolve(manager, &self.source, !self.player.playing) {
                    Err(_) => MediaStatus::Unavailable,
                    Ok(b) if self.audio_key.as_ref() != Some(&b.key) => MediaStatus::Stale,
                    Ok(b) => command.invalid().unwrap_or_else(|| {
                        if b.set(percent) {
                            MediaStatus::Accepted
                        } else {
                            MediaStatus::Failed
                        }
                    }),
                };
            }
            Action::Previous => s.TrySkipPreviousAsync(),
            Action::Next => s.TrySkipNextAsync(),
            Action::Toggle => {
                let Ok(info) = s.GetPlaybackInfo() else {
                    return MediaStatus::Unavailable;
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
        match op
            .map_err(|_| MediaStatus::Failed)
            .and_then(|op| complete(op, Instant::now() + command.remaining(), |_| true))
        {
            Ok(true) => MediaStatus::Accepted,
            Ok(false) => MediaStatus::Rejected,
            Err(status) => status,
        }
    }
}

enum Message {
    Changed,
    Control(Command),
}

struct Inbox {
    tx: SyncSender<Message>,
    dirty: AtomicBool,
    artwork_changed: AtomicBool,
    volume: AtomicBool,
    adjustments: Mutex<[Option<Command>; 2]>,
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
        let (player, rx) = Self::channel(notify);
        let weak = Arc::downgrade(&player.inbox);
        let signal = player.notify.clone();
        let state = player.latest.clone();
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
        Some(player)
    }
    fn channel(notify: crate::widget::tsx::Wake) -> (Self, mpsc::Receiver<Message>) {
        let (tx, rx) = mpsc::sync_channel(8);
        let inbox = Arc::new(Inbox {
            tx,
            dirty: AtomicBool::new(false),
            artwork_changed: AtomicBool::new(false),
            volume: AtomicBool::new(false),
            adjustments: Mutex::default(),
        });
        (
            Self {
                latest: Arc::default(),
                inbox,
                notify,
                art: None,
            },
            rx,
        )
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
    pub fn watch_volume(&self, enabled: bool) {
        if self.inbox.volume.swap(enabled, Ordering::AcqRel) != enabled {
            self.inbox.invalidate();
        }
    }
    pub fn control(&self, generation: u64, action: Action) -> Ticket {
        self.control_scoped(generation, action, None)
    }
    pub(super) fn control_scoped(
        &self,
        generation: u64,
        action: Action,
        owner: Option<Weak<()>>,
    ) -> Ticket {
        let (mut command, ticket) = Command::new(generation, action);
        command.owner = owner;
        if action.percent().is_some() {
            let index = usize::from(matches!(action, Action::Volume(_)));
            let replaced = self.inbox.adjustments.lock().unwrap()[index].replace(command);
            if let Some(old) = replaced {
                old.finish(MediaStatus::Superseded);
            }
            self.inbox.invalidate();
        } else {
            use mpsc::TrySendError::*;
            match self.inbox.tx.try_send(Message::Control(command)) {
                Err(Full(Message::Control(c))) => {
                    c.finish(MediaStatus::Busy);
                }
                Err(Disconnected(Message::Control(c))) => {
                    c.finish(MediaStatus::Unavailable);
                }
                _ => {}
            }
        }
        ticket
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
    let mut next_write = Instant::now();
    let mut next_probe = Instant::now();
    let mut audio = Err(VolumeStatus::Unavailable);
    loop {
        let (art_dirty, volume) = if let Some(m) = inbox.upgrade() {
            m.dirty.store(false, Ordering::Release);
            (
                m.artwork_changed.swap(false, Ordering::AcqRel),
                m.volume.load(Ordering::Acquire),
            )
        } else {
            break;
        };
        if manager.is_none() {
            manager = Manager::RequestAsync().ok().and_then(read_operation);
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
        let now = Instant::now();
        if volume && let (Some(manager), Some(t)) = (&manager, track.as_mut()) {
            if switched
                || now >= next_probe
                || state.lock().unwrap().as_ref().is_none_or(|old| {
                    old.player.playing != t.player.playing || old.source != t.source
                })
            {
                audio = mixer::resolve(manager, &t.source, !t.player.playing).and_then(|b| {
                    b.read()
                        .map(|value| (b.key, value))
                        .ok_or(VolumeStatus::Unavailable)
                });
                next_probe = now + Duration::from_secs(1);
            }
            match &audio {
                Ok((key, value)) => {
                    t.audio_key = Some(key.clone());
                    t.player.volume = Some(*value);
                    t.player.volume_status = Some(VolumeStatus::Ready);
                    t.player.default_output = key.is_default;
                }
                Err(status) => t.player.volume_status = Some(*status),
            }
        } else {
            next_probe = now;
            audio = Err(VolumeStatus::Unavailable);
        }
        let (changed, progress) = {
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
                let previous = last.as_ref().filter(|old| {
                    !switched
                        && current.audio_key == old.audio_key
                        && current.player.volume_status == old.player.volume_status
                        && current.same_controls(old)
                });
                current.player.generation = previous
                    .filter(|old| old.player.playing == current.player.playing)
                    .map_or_else(
                        || NEXT.fetch_add(1, Ordering::Relaxed),
                        |old| old.player.generation,
                    );
                current.player.control_group =
                    previous.map_or(current.player.generation, |old| old.player.control_group);
            }
            let generation = |t: &Option<Track>| t.as_ref().map(|t| t.player.generation);
            let changed = generation(&last) != generation(&track);
            let progress = last.as_ref().zip(track.as_ref()).is_some_and(|(old, new)| {
                old.player.volume != new.player.volume
                    || old
                        .snapshot()
                        .position_ms
                        .zip(new.player.position_ms)
                        .is_some_and(|(a, b)| a.abs_diff(b) > 250)
            });
            *last = track.clone();
            (changed, progress)
        };
        if changed {
            settle = None;
        }
        if changed || art_dirty || progress {
            notify();
        }
        // Some providers report acceptance before publishing playback info.
        // Retry briefly in that window, then fall back to the recovery poll.
        let mut delay = if let Some(at) = settle
            && Instant::now() < at
        {
            Duration::from_millis(70)
        } else if global.0.len() != 2 || (previous.is_some() && local.0.len() != 3) {
            Duration::from_millis(1300)
        } else {
            Duration::from_secs(5)
        };
        if volume && track.is_some() {
            delay = delay.min(next_probe.saturating_duration_since(Instant::now()));
        }
        let send = |command: Command| {
            let status = if let Some(status) = command.invalid() {
                status
            } else if let (Some(shown), Some(m)) = (&track, &manager)
                && shown.player.generation == command.generation
                && let Some(current) = select(m)
                && previous.as_ref() == Some(&current)
                && inbox.upgrade().is_some_and(|mail| {
                    !matches!(command.action, Action::Volume(_))
                        || mail.volume.load(Ordering::Acquire)
                })
            {
                shown.send(m, &current, &command)
            } else {
                MediaStatus::Stale
            };
            if command.finish(status) {
                notify();
            }
            status == MediaStatus::Accepted
        };
        // Keep the most recent commit for each slider. Transport commands
        // have a separate queue and never wait for the rate limit.
        let Some(mail) = inbox.upgrade() else {
            break;
        };
        let due = {
            let mut pending = mail.adjustments.lock().unwrap();
            if pending.iter().all(Option::is_none) {
                None
            } else if Instant::now() < next_write {
                delay = delay.min(next_write.saturating_duration_since(Instant::now()));
                None
            } else {
                Some(std::mem::take(&mut *pending))
            }
        };
        drop(mail);
        if let Some(batch) = due {
            for command in batch.into_iter().flatten() {
                if send(command) {
                    settle = Some(Instant::now() + Duration::from_millis(500));
                }
            }
            next_probe = Instant::now();
            next_write = next_probe + Duration::from_millis(60);
            continue;
        }
        match rx.recv_timeout(delay) {
            Ok(Message::Control(command)) => {
                if send(command) {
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
    fn seek_uses_absolute_ticks_and_provider_bounds() {
        let r = SeekRange {
            start: 20_000,
            end: 120_000,
            min: 30_000,
            max: 105_000,
        };
        assert_eq!(r.target(0), Some(30_000));
        assert_eq!(r.target(50), Some(70_000));
        assert_eq!(r.target(100), Some(105_000));
        assert_eq!(r.target(101), None);
        assert_eq!(SeekRange { min: 105_000, ..r }.target(30), None);
        assert_eq!(
            SeekRange {
                start: i64::MIN,
                ..r
            }
            .target(50),
            None
        );
    }

    #[test]
    fn supported_controls_only() {
        let t = Track {
            seek: None,
            audio_key: None,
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
        changed.player.playing = false;
        assert!(t.same_controls(&changed));
        assert!(!t.same_target(&changed));
        changed.player.artist = "different".into();
        assert!(!t.same_controls(&changed));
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
                    match mixer::resolve(&m, &t.source, !t.player.playing) {
                        Ok(binding) => {
                            let expected = binding.read().zip(binding.key.is_default);
                            let actual =
                                crate::services::native::mixer_readback(&binding.key.session);
                            assert!(
                                expected.is_some() && actual == expected,
                                "current media and mixer disagree"
                            );
                            println!("Media and mixer agree on volume and output role");
                        }
                        Err(reason) => {
                            println!("Current session has no unique mixer binding: {reason:?}")
                        }
                    }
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
