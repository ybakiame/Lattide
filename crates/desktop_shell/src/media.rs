//! The bar never waits for a player. Only display the current system session.
use std::{
    sync::{
        Arc, Mutex,
        mpsc::{self, RecvTimeoutError, SyncSender},
    },
    time::Duration,
};
use windows::{
    Media::Control::{
        GlobalSystemMediaTransportControlsSession as Session,
        GlobalSystemMediaTransportControlsSessionManager as Manager,
        GlobalSystemMediaTransportControlsSessionPlaybackStatus as Status,
    },
    Win32::System::WinRT::{RO_INIT_MULTITHREADED, RoInitialize, RoUninitialize},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    Previous,
    Toggle,
    Next,
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Track {
    pub label: String,
    pub title: String,
    pub playing: bool,
    pub previous: bool,
    pub toggle: bool,
    pub next: bool,
    source: windows::core::HSTRING,
}
impl Track {
    pub fn button(&self, index: i32) -> Option<Action> {
        match index {
            0 if self.previous => Some(Action::Previous),
            1 if self.toggle => Some(Action::Toggle),
            2 if self.next => Some(Action::Next),
            _ => None,
        }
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
        Some(Self {
            source: s.SourceAppUserModelId().ok()?,
            title: title
                .chars()
                .filter(|c| !c.is_control())
                .take(200)
                .collect(),
            label: label
                .chars()
                .filter(|c| !c.is_control())
                .take(200)
                .collect(),
            playing,
            toggle,
            previous: controls.IsPreviousEnabled().unwrap_or(false),
            next: controls.IsNextEnabled().unwrap_or(false),
        })
    }
    fn send(&self, s: &Session, action: Action) {
        if !s.SourceAppUserModelId().is_ok_and(|id| id == self.source) {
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

pub struct Player {
    latest: Arc<Mutex<Option<Track>>>,
    commands: SyncSender<(Track, Action)>,
}
impl Player {
    pub fn start() -> Option<Self> {
        let latest = Arc::new(Mutex::new(None));
        let state = latest.clone();
        let (commands, rx) = mpsc::sync_channel::<(Track, Action)>(4);
        std::thread::Builder::new()
            .name("lattide-media".into())
            .spawn(move || {
                if unsafe { RoInitialize(RO_INIT_MULTITHREADED) }.is_err() {
                    return;
                }
                {
                    let mut manager = None;
                    loop {
                        if manager.is_none() {
                            manager = Manager::RequestAsync().and_then(|op| op.join()).ok();
                        }
                        let session = manager.as_ref().and_then(|m| m.GetCurrentSession().ok());
                        let track = session.as_ref().and_then(Track::read);
                        let delay = if track.is_some() {
                            Duration::from_millis(1300)
                        } else {
                            Duration::from_secs(3)
                        };
                        *state.lock().unwrap() = track;
                        match rx.recv_timeout(delay) {
                            Ok((shown, action)) => {
                                if let Some(current) =
                                    manager.as_ref().and_then(|m| m.GetCurrentSession().ok())
                                {
                                    shown.send(&current, action);
                                }
                            }
                            Err(RecvTimeoutError::Disconnected) => break,
                            Err(RecvTimeoutError::Timeout) => {}
                        }
                    }
                }
                unsafe { RoUninitialize() };
            })
            .ok()?;
        Some(Self { latest, commands })
    }
    pub fn snapshot(&self) -> Option<Track> {
        self.latest.lock().ok()?.clone()
    }
    pub fn click(&self, track: &Track, action: Action) {
        let _ = self.commands.try_send((track.clone(), action));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn supported_controls_only() {
        let t = Track {
            label: "Demo".into(),
            title: "Demo".into(),
            source: Default::default(),
            playing: true,
            previous: false,
            toggle: true,
            next: true,
        };
        assert_eq!(t.button(0), None);
        assert_eq!(t.button(1), Some(Action::Toggle));
        assert_eq!(t.button(2), Some(Action::Next));
        assert_eq!(t.button(3), None);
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
