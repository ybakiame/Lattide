//! One subscription per open surface. Only the worker owns COM objects.
//! Coalesce slider motion and never replay a write against a new endpoint.
mod wheel;
use std::sync::{Arc, Mutex, mpsc};
pub use wheel::{VolumeWheel, wheel_lines};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Output {
    Loading,
    Unavailable,
    Ready {
        level: u8,
        muted: bool,
        failed: bool,
    },
}

#[derive(Default, Clone, Copy)]
struct Pending {
    level: Option<u8>,
    delta: i16,
    muted: Option<bool>,
}
impl Pending {
    fn target(self, current: u8) -> u8 {
        (i16::from(self.level.unwrap_or(current)) + self.delta).clamp(0, 100) as u8
    }
    fn preview(self, output: Output) -> Output {
        match output {
            Output::Ready {
                level,
                muted,
                failed,
            } => Output::Ready {
                level: self.target(level),
                muted: self.muted.unwrap_or(muted),
                failed,
            },
            other => other,
        }
    }
}
struct State {
    output: Output,
    pending: Pending,
}

pub struct Audio {
    state: Arc<Mutex<State>>,
    wake: mpsc::SyncSender<()>,
}
impl Audio {
    #[cfg(all(test, windows))]
    pub(crate) fn simulated(output: Output) -> Self {
        let (wake, _) = mpsc::sync_channel(1);
        Self {
            state: Arc::new(Mutex::new(State {
                output,
                pending: Pending::default(),
            })),
            wake,
        }
    }
    pub fn connect() -> Self {
        let (wake, rx) = mpsc::sync_channel(1);
        let state = Arc::new(Mutex::new(State {
            output: Output::Loading,
            pending: Pending::default(),
        }));
        #[cfg(windows)]
        {
            let shared = Arc::clone(&state);
            if std::thread::Builder::new()
                .name("output-volume".into())
                .spawn(move || native::run(shared, rx))
                .is_err()
            {
                state.lock().unwrap().output = Output::Unavailable;
            }
        }
        #[cfg(not(windows))]
        {
            drop(rx);
            state.lock().unwrap().output = Output::Unavailable;
        }
        Self { state, wake }
    }
    pub fn read(&self) -> Output {
        let state = self.state.lock().unwrap();
        state.pending.preview(state.output)
    }
    fn request(&self, f: impl FnOnce(&mut Pending)) {
        let mut state = self.state.lock().unwrap();
        if matches!(state.output, Output::Ready { .. }) {
            f(&mut state.pending);
            let _ = self.wake.try_send(());
        }
    }
    pub fn level(&self, level: u8) {
        self.request(|p| {
            p.level = Some(level.min(100));
            p.delta = 0;
        })
    }
    pub fn adjust(&self, delta: i16) {
        self.request(|p| p.delta = p.delta.saturating_add(delta).clamp(-100, 100))
    }
    pub fn mute(&self, muted: bool) {
        self.request(|p| p.muted = Some(muted))
    }
}
#[cfg(any(windows, test))]
impl State {
    fn take(&mut self, same: bool) -> Pending {
        let pending = std::mem::take(&mut self.pending);
        if same {
            // Keep the in-flight value visible until Core Audio confirms it.
            self.output = pending.preview(self.output);
            pending
        } else {
            self.output = Output::Unavailable;
            Pending::default()
        }
    }
}

#[cfg(windows)]
pub(crate) fn device_id(
    device: &windows::Win32::Media::Audio::IMMDevice,
) -> windows::core::Result<String> {
    unsafe {
        let id = device.GetId()?;
        let name = id.to_string();
        windows::Win32::System::Com::CoTaskMemFree(Some(id.0.cast()));
        Ok(name?)
    }
}

#[cfg(windows)]
mod native {
    use super::*;
    use std::{ptr::null, time::Duration};
    use windows::{
        Win32::{
            Media::Audio::{
                Endpoints::IAudioEndpointVolume, IMMDeviceEnumerator, MMDeviceEnumerator,
                eMultimedia, eRender,
            },
            System::Com::*,
        },
        core::Result,
    };

    fn endpoint() -> Result<(String, IAudioEndpointVolume)> {
        unsafe {
            let devices: IMMDeviceEnumerator =
                CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
            let device = devices.GetDefaultAudioEndpoint(eRender, eMultimedia)?;
            Ok((device_id(&device)?, device.Activate(CLSCTX_ALL, None)?))
        }
    }
    fn update(device: &IAudioEndpointVolume, p: Pending, failed: &mut bool) -> Result<Output> {
        unsafe {
            if p.level.is_some() || p.delta != 0 || p.muted.is_some() {
                *failed = false;
                if p.level.is_some() || p.delta != 0 {
                    // A hardware key or another panel may have changed it since the last poll.
                    let current = (device.GetMasterVolumeLevelScalar()? * 100.).round() as u8;
                    let level = p.target(current);
                    *failed = device
                        .SetMasterVolumeLevelScalar(f32::from(level) / 100., null())
                        .is_err();
                }
                if let Some(mute) = p.muted {
                    *failed |= device.SetMute(mute, null()).is_err();
                }
            }
            Ok(Output::Ready {
                level: (device.GetMasterVolumeLevelScalar()? * 100.).round() as u8,
                muted: device.GetMute()?.as_bool(),
                failed: *failed,
            })
        }
    }
    pub(super) fn run(shared: Arc<Mutex<State>>, rx: mpsc::Receiver<()>) {
        if unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }.is_err() {
            shared.lock().unwrap().output = Output::Unavailable;
            return;
        }
        let mut previous = None;
        let mut failed = false;
        loop {
            let next = endpoint().and_then(|(id, d)| {
                let same = previous.as_ref() == Some(&id);
                if !same {
                    failed = false
                }
                let pending = shared.lock().unwrap().take(same);
                previous = Some(id);
                update(&d, pending, &mut failed)
            });
            {
                let mut state = shared.lock().unwrap();
                match next {
                    Ok(output) => state.output = output,
                    Err(_) => {
                        previous = None;
                        state.take(false);
                    }
                }
            }
            match rx.recv_timeout(Duration::from_millis(400)) {
                Err(mpsc::RecvTimeoutError::Disconnected) => break,
                Ok(()) => std::thread::sleep(Duration::from_millis(16)),
                _ => {}
            }
        }
        unsafe { CoUninitialize() }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn coalesces_drag_and_rejects_writes_on_device_change() {
        let (wake, rx) = mpsc::sync_channel(1);
        let audio = Audio {
            state: Arc::new(Mutex::new(State {
                output: Output::Unavailable,
                pending: Pending::default(),
            })),
            wake,
        };
        audio.level(55);
        assert!(rx.try_recv().is_err());
        audio.state.lock().unwrap().output = Output::Ready {
            level: 36,
            muted: false,
            failed: false,
        };
        audio.adjust(5);
        audio.adjust(10);
        assert!(matches!(audio.read(), Output::Ready { level: 51, .. }));
        let pending = audio.state.lock().unwrap().take(true);
        assert_eq!(pending.target(40), 55);
        assert_eq!(pending.target(99), 100);
        assert!(matches!(audio.read(), Output::Ready { level: 51, .. }));
        for level in 1..=110 {
            audio.level(level)
        }
        audio.mute(true);
        assert_eq!(
            audio.read(),
            Output::Ready {
                level: 100,
                muted: true,
                failed: false
            }
        );
        assert_eq!(rx.try_iter().count(), 1);
        let mut state = audio.state.lock().unwrap();
        let p = state.take(true);
        assert_eq!((p.level, p.muted), (Some(100), Some(true)));
        state.pending.level = Some(44);
        assert!(state.take(false).level.is_none());
        assert_eq!(state.output, Output::Unavailable);
    }
}
