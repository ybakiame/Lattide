//! Opt-in round trip through a silent, test-owned Windows media session.
//! Never send commands to the default session or to a pre-existing player.
use super::*;
use crate::widget::{
    Data,
    tsx::{Request, Runtime},
};
use windows::{
    Foundation::{TimeSpan, TypedEventHandler},
    Media::{
        MediaPlaybackStatus, MediaPlaybackType, Playback::MediaPlayer,
        SystemMediaTransportControls as Controls, SystemMediaTransportControlsButton as Button,
        SystemMediaTransportControlsButtonPressedEventArgs as Pressed,
        SystemMediaTransportControlsTimelineProperties as Timeline,
    },
};

#[test]
#[ignore = "requires sibling lattide-ext and lattide-tsx, publishes a silent SMTC session"]
fn private_transport() {
    unsafe { RoInitialize(RO_INIT_MULTITHREADED).unwrap() };
    let result = roundtrip();
    // Mixer fixtures leave idle sessions until this process exits. Run them
    // after the transport assertions that require exactly one idle session.
    if result.is_ok() {
        verify_private_mixer();
    }
    unsafe { RoUninitialize() };
    result.unwrap();
}

fn wait_receipt(ticket: &mut Ticket) -> MediaStatus {
    loop {
        if let Some(result) = ticket.poll() {
            return result.status;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
}

fn roundtrip() -> windows::core::Result<()> {
    let player = MediaPlayer::new()?;
    player.CommandManager()?.SetIsEnabled(false)?;
    let controls = player.SystemMediaTransportControls()?;
    let (tx, rx) = mpsc::channel();
    let handler = TypedEventHandler::<Controls, Pressed>::new(move |_, args| {
        let _ = tx.send(args.ok()?.Button()?);
        Ok(())
    });
    let token = controls.ButtonPressed(&handler)?;
    let (seek_tx, seeks) = mpsc::channel();
    let seek_token = controls.PlaybackPositionChangeRequested(&TypedEventHandler::<
        Controls,
        windows::Media::PlaybackPositionChangeRequestedEventArgs,
    >::new(move |_, args| {
        let _ = seek_tx.send(args.ok()?.RequestedPlaybackPosition()?.Duration);
        Ok(())
    }))?;
    let audio = SilentSession::new()?;
    let master = audio.master()?;
    controls.SetIsEnabled(true)?;
    controls.SetIsPlayEnabled(true)?;
    controls.SetIsPauseEnabled(true)?;
    controls.SetIsPreviousEnabled(true)?;
    controls.SetIsNextEnabled(true)?;
    let marker = format!("Lattide SMTC test {}", std::process::id());
    let update = controls.DisplayUpdater()?;
    update.SetType(MediaPlaybackType::Music)?;
    update.MusicProperties()?.SetTitle(&marker.clone().into())?;
    update.MusicProperties()?.SetArtist(&"Lattide".into())?;
    use windows::Storage::Streams::{
        DataWriter, InMemoryRandomAccessStream, RandomAccessStreamReference,
    };
    let mut png = std::io::Cursor::new(Vec::new());
    image::RgbImage::from_pixel(48, 48, image::Rgb([20, 90, 180]))
        .write_to(&mut png, image::ImageFormat::Png)
        .unwrap();
    let stream = InMemoryRandomAccessStream::new()?;
    let writer = DataWriter::CreateDataWriter(&stream.GetOutputStreamAt(0)?)?;
    writer.WriteBytes(png.get_ref())?;
    writer.StoreAsync()?.join()?;
    writer.FlushAsync()?.join()?;
    stream.Seek(0)?;
    update.SetThumbnail(&RandomAccessStreamReference::CreateFromStream(&stream)?)?;
    update.Update()?;
    let times = Timeline::new()?;
    times.SetEndTime(TimeSpan {
        Duration: 2_400_000_000,
    })?;
    times.SetMinSeekTime(TimeSpan { Duration: 0 })?;
    times.SetMaxSeekTime(TimeSpan {
        Duration: 2_400_000_000,
    })?;
    times.SetPosition(TimeSpan {
        Duration: 600_000_000,
    })?;
    controls.UpdateTimelineProperties(&times)?;
    controls.SetPlaybackStatus(MediaPlaybackStatus::Playing)?;
    let (events, notifications) = mpsc::channel();
    let mut broker = Player::start_with(
        move |manager| {
            manager.GetSessions().ok()?.into_iter().find(|s| {
                Track::read(s)
                    .is_some_and(|t| t.player.title == marker && t.player.artist == "Lattide")
            })
        },
        Arc::new(move || {
            let _ = events.send(());
        }),
    )
    .unwrap();
    broker.watch_volume(true);
    let wait = |playing| {
        let start = Instant::now();
        loop {
            if let Some(t) = broker.snapshot().filter(|t| t.player.playing == playing) {
                return t.snapshot();
            }
            assert!(
                start.elapsed() < Duration::from_secs(9),
                "no matching test session"
            );
            std::thread::sleep(Duration::from_millis(50));
        }
    };
    let mut t = wait(true);
    println!(
        "test source={:?} seek={} volume={:?}",
        broker.snapshot().unwrap().source,
        t.can_seek,
        t.volume
    );
    if t.volume.is_none() {
        std::thread::sleep(Duration::from_millis(1300));
        t = wait(true);
    }
    assert_eq!(t.duration_ms, Some(240_000));
    assert!(t.position_ms.unwrap() >= 60_000);
    let mut runtime = Runtime::default();
    let (frames, replies) = mpsc::channel();
    runtime.set_wake(Arc::new(move || {
        let _ = frames.send(());
    }));
    let send = |runtime: &mut Runtime, snapshot: &PlayerSnapshot, button, expected| {
        let data = Data {
            player: Some(snapshot.clone()),
            ..Data::default()
        };
        let generation = snapshot.generation;
        let start = Instant::now();
        let mut sent = false;
        let mut pressed = start;
        loop {
            assert!(
                start.elapsed() < Duration::from_secs(10),
                "missing player response"
            );
            let actions = runtime.poll(&data);
            assert!(runtime.error.is_none(), "{:?}", runtime.error);
            if let [Request::Media(id, command)] = actions.as_slice() {
                assert!(sent);
                assert_eq!(*id, generation);
                broker.control(*id, *command);
                break;
            }
            assert!(actions.is_empty());
            if !sent
                && let Some(frame) = &runtime.frame
                && frame.generation == generation
            {
                assert_eq!(
                    frame.popup[0].children[0].children[1].children[0].text,
                    snapshot.title
                );
                pressed = Instant::now();
                runtime.event(&data, "button", "popup", button, true);
                sent = true;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        assert_eq!(rx.recv_timeout(Duration::from_secs(4)).unwrap(), expected);
        pressed
    };
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../tools/extension/examples/now-playing");
    let exe = std::env::current_exe()
        .unwrap()
        .with_file_name("lattide-ext.exe");
    let compiled = std::process::Command::new(exe)
        .arg("compile")
        .arg(&root)
        .output()
        .unwrap();
    assert!(compiled.status.success());
    let result: serde_json::Value = serde_json::from_slice(&compiled.stdout).unwrap();
    let project = serde_json::from_value(result["extension"].clone()).unwrap();
    let files: std::collections::BTreeMap<_, _> =
        ["manifest.toml", "README.md", "index.tsx", "format.ts"]
            .into_iter()
            .map(|name| (name, std::fs::read_to_string(root.join(name)).unwrap()))
            .collect();
    runtime.load_draft(
        &project,
        &Data {
            player: Some(t.clone()),
            ..Default::default()
        },
        false,
        Some(crate::widget::tsx::Draft::Sources(
            serde_json::to_string(&files).unwrap(),
        )),
    );
    send(&mut runtime, &t, 1, Button::Previous);
    send(&mut runtime, &t, 3, Button::Next);
    let mut current = t;
    for i in 0..6 {
        let playing = !current.playing;
        let pressed = send(
            &mut runtime,
            &current,
            2,
            if playing { Button::Play } else { Button::Pause },
        );
        let transport = pressed.elapsed();
        // Simulate a player acknowledging the OS command asynchronously.
        std::thread::sleep(Duration::from_millis(40));
        controls.SetPlaybackStatus(if playing {
            MediaPlaybackStatus::Playing
        } else {
            MediaPlaybackStatus::Paused
        })?;
        let changed = wait(playing);
        let observed = pressed.elapsed();
        assert_ne!(current.generation, changed.generation);
        let data = Data {
            player: Some(changed.clone()),
            ..Data::default()
        };
        while runtime.frame.as_ref().unwrap().generation != changed.generation {
            assert!(pressed.elapsed() < Duration::from_secs(6));
            assert!(runtime.poll(&data).is_empty());
            std::thread::sleep(Duration::from_millis(10));
        }
        let frame = runtime.frame.as_ref().unwrap();
        assert_eq!(frame.popup, frame.sidebar);
        assert!(frame.checkpoint.is_some());
        assert!(
            frame
                .subscriptions
                .is_some_and(|s| s.visibility && s.media && !s.tick)
        );
        assert_eq!(
            frame.popup[0].children[2].children[1].icon.as_deref(),
            Some(if playing { "pause" } else { "play" })
        );
        println!(
            "toggle {i}: command={}ms observed={}ms frame={}ms",
            transport.as_millis(),
            observed.as_millis(),
            pressed.elapsed().as_millis()
        );
        if i == 0 {
            broker.control(current.generation, Action::Next);
        }
        current = changed;
    }
    // Wait past any command retry window. Only the OS event should wake us.
    std::thread::sleep(Duration::from_millis(650));
    assert!(replies.try_iter().count() >= 6);
    while notifications.try_recv().is_ok() {}
    let external = Instant::now();
    controls.SetPlaybackStatus(MediaPlaybackStatus::Paused)?;
    notifications
        .recv_timeout(Duration::from_millis(1200))
        .expect("missing OS notification");
    let paused = wait(false);
    assert_ne!(current.generation, paused.generation);
    let data = Data {
        player: Some(paused.clone()),
        ..Default::default()
    };
    assert!(runtime.poll(&data).is_empty());
    replies
        .recv_timeout(Duration::from_secs(1))
        .expect("missing extension wake");
    assert!(runtime.poll(&data).is_empty());
    assert_eq!(
        runtime.frame.as_ref().unwrap().generation,
        paused.generation
    );
    println!(
        "external pause to frame: {}ms",
        external.elapsed().as_millis()
    );
    // Exercise the same path with wake-ups instead of benchmark polling.
    let pressed = Instant::now();
    runtime.event(&data, "button", "popup", 2, true);
    replies.recv_timeout(Duration::from_secs(1)).unwrap();
    let actions = runtime.poll(&data);
    assert_eq!(actions, [Request::Media(paused.generation, Action::Toggle)]);
    broker.control(paused.generation, Action::Toggle);
    assert_eq!(
        rx.recv_timeout(Duration::from_secs(2)).unwrap(),
        Button::Play
    );
    let command = pressed.elapsed();
    std::thread::sleep(Duration::from_millis(40));
    controls.SetPlaybackStatus(MediaPlaybackStatus::Playing)?;
    notifications.recv_timeout(Duration::from_secs(1)).unwrap();
    let playing = broker.snapshot().unwrap().snapshot();
    assert!(playing.playing);
    let fresh = Data {
        player: Some(playing.clone()),
        ..Default::default()
    };
    assert!(runtime.poll(&fresh).is_empty());
    replies.recv_timeout(Duration::from_secs(1)).unwrap();
    assert!(runtime.poll(&fresh).is_empty());
    assert_eq!(
        runtime.frame.as_ref().unwrap().generation,
        playing.generation
    );
    println!(
        "wake-driven play: command={}ms frame={}ms",
        command.as_millis(),
        pressed.elapsed().as_millis()
    );

    let slider = |rt: &mut Runtime, index, value, expected| {
        rt.event(
            &fresh,
            "button",
            "popup",
            crate::widget::tsx::slider_input(index, value),
            true,
        );
        let deadline = Instant::now() + Duration::from_secs(3);
        loop {
            let actions = rt.poll(&fresh);
            if !actions.is_empty() {
                assert_eq!(actions, [Request::Media(playing.generation, expected)]);
                let mut ticket = broker.control(playing.generation, expected);
                assert_eq!(wait_receipt(&mut ticket), MediaStatus::Accepted);
                break;
            }
            assert!(
                Instant::now() < deadline,
                "no slider action {expected:?}, {:?}",
                rt.error
            );
            std::thread::sleep(Duration::from_millis(10));
        }
    };
    assert!(playing.can_seek);
    slider(&mut runtime, 1, 50, Action::Seek(50));
    let position = seeks.recv_timeout(Duration::from_secs(3)).unwrap();
    assert_eq!(position, 1_200_000_000);
    times.SetPosition(TimeSpan { Duration: position })?;
    controls.UpdateTimelineProperties(&times)?;
    let deadline = Instant::now() + Duration::from_secs(3);
    while !wait(true)
        .position_ms
        .is_some_and(|ms| (120000..125000).contains(&ms))
    {
        assert!(Instant::now() < deadline, "no seek readback");
        std::thread::sleep(Duration::from_millis(20));
    }
    println!("seek readback confirmed at 120 seconds");
    assert!(
        broker
            .snapshot()
            .unwrap()
            .audio_key
            .as_ref()
            .map(|k| &k.session)
            == Some(&audio.key),
        "only the test-created audio session may be modified"
    );
    assert_eq!(playing.volume, Some(35));
    let retired = Arc::new(());
    let handle = Arc::downgrade(&retired);
    drop(retired);
    let mut revoked = broker.control_scoped(playing.generation, Action::Volume(96), Some(handle));
    assert_eq!(wait_receipt(&mut revoked), MediaStatus::Stale);
    assert_eq!(audio.level()?, 35);
    println!("revoked instance write blocked, volume remains 35");
    slider(&mut runtime, 2, 61, Action::Volume(61));
    let deadline = Instant::now() + Duration::from_secs(3);
    while wait(true).volume != Some(61) {
        assert!(Instant::now() < deadline, "no audio readback");
        std::thread::sleep(Duration::from_millis(20));
    }
    assert_eq!(audio.level()?, 61);
    assert_eq!(audio.master()?, master);
    println!("session volume 35 -> 61, endpoint unchanged");
    let confirm = |rt: &mut Runtime, volume: u8| {
        let deadline = Instant::now() + Duration::from_secs(4);
        loop {
            let data = Data {
                player: Some(wait(true)),
                panel: Some("popup".into()),
                ..Default::default()
            };
            assert!(rt.poll(&data).is_empty());
            let frame = rt.frame.as_ref().unwrap();
            let popup = frame.panel_snapshot(false, &data);
            assert_eq!(popup, frame.panel_snapshot(true, &data));
            let rows = &popup[0].children;
            if rows[1].children[0]
                .value
                .is_some_and(|v| (50..=53).contains(&v))
                && rows[3].children[1].value == Some(volume)
            {
                break;
            }
            assert!(
                Instant::now() < deadline,
                "readback did not reach both views"
            );
            std::thread::sleep(Duration::from_millis(25));
        }
    };
    confirm(&mut runtime, 61);
    // Simulate a mixer change originating outside of the widget.
    unsafe {
        audio.volume.SetMasterVolume(0.42, std::ptr::null())?;
    }
    confirm(&mut runtime, 42);
    for percent in 43..=61 {
        broker.control(playing.generation, Action::Volume(percent));
    }
    confirm(&mut runtime, 61);
    assert_eq!(audio.level()?, 61);
    println!("external mixer change and final burst value reached popup and sidebar");
    // A paused player may retain exactly one controllable session.
    unsafe { audio.client.Stop()? };
    controls.SetPlaybackStatus(MediaPlaybackStatus::Paused)?;
    let deadline = Instant::now() + Duration::from_secs(4);
    let paused = loop {
        let current = wait(false);
        if broker
            .snapshot()
            .unwrap()
            .audio_key
            .is_some_and(|k| !k.active && k.session == audio.key)
        {
            break current;
        }
        assert!(Instant::now() < deadline, "missing paused session");
        std::thread::sleep(Duration::from_millis(30));
    };
    assert_eq!(paused.volume, Some(61));
    let mut ticket = broker.control(paused.generation, Action::Volume(48));
    assert_eq!(wait_receipt(&mut ticket), MediaStatus::Accepted);
    assert_eq!(audio.level()?, 48);
    assert_eq!(audio.master()?, master);
    unsafe {
        audio.volume.SetMasterVolume(0.61, std::ptr::null())?;
        audio.client.Start()?;
    }
    controls.SetPlaybackStatus(MediaPlaybackStatus::Playing)?;
    let playing = wait(true);
    assert_ne!(playing.generation, paused.generation);
    assert_eq!(playing.volume, Some(61));
    println!("paused single session 61 -> 48, endpoint unchanged, resumed");
    let t_generation = playing.generation;
    let other = SilentSession::new()?;
    let mut ambiguous = broker.control(playing.generation, Action::Volume(10));
    assert!(matches!(
        wait_receipt(&mut ambiguous),
        MediaStatus::Unavailable | MediaStatus::Stale
    ));
    let deadline = Instant::now() + Duration::from_secs(3);
    while wait(true).volume.is_some() {
        assert!(
            Instant::now() < deadline,
            "multiple active sessions must disable volume"
        );
        std::thread::sleep(Duration::from_millis(20));
    }
    assert_eq!(audio.level()?, 61);
    assert_eq!(other.level()?, 35);
    assert_eq!(wait(true).volume_status, Some(VolumeStatus::Ambiguous));
    assert_eq!(audio.master()?, master);
    println!("ambiguous write rejected; other session and endpoint unchanged");
    drop(other);
    let deadline = Instant::now() + Duration::from_secs(4);
    let playing = loop {
        let t = wait(true);
        if t.volume == Some(61) {
            break t;
        }
        assert!(Instant::now() < deadline, "single session did not recover");
        std::thread::sleep(Duration::from_millis(30));
    };
    assert_eq!(playing.default_output, Some(true));
    assert_eq!(
        crate::services::native::mixer_readback(&audio.key),
        Some((61, true))
    );
    assert_eq!(playing.volume_status, Some(VolumeStatus::Ready));
    let mut stale = broker.control(t_generation, Action::Volume(0));
    assert_eq!(wait_receipt(&mut stale), MediaStatus::Stale);
    assert_eq!(audio.level()?, 61);
    unsafe { audio.client.Stop()? };
    let deadline = Instant::now() + Duration::from_secs(4);
    while wait(true).volume_status != Some(VolumeStatus::Inactive) {
        assert!(Instant::now() < deadline, "dormant session not reported");
        std::thread::sleep(Duration::from_millis(30));
    }
    if let Some(alternate) = SilentSession::alternate()? {
        let before = alternate.master()?;
        let deadline = Instant::now() + Duration::from_secs(4);
        let routed = loop {
            let current = wait(true);
            if current.default_output == Some(false) {
                break current;
            }
            assert!(Instant::now() < deadline, "missing alternate device");
            std::thread::sleep(Duration::from_millis(30));
        };
        assert!(
            broker
                .snapshot()
                .unwrap()
                .audio_key
                .as_ref()
                .is_some_and(|k| k.session == alternate.key)
        );
        let mut old = broker.control(playing.generation, Action::Volume(11));
        assert_eq!(wait_receipt(&mut old), MediaStatus::Stale);
        assert_eq!(alternate.level()?, 35);
        let mut request = broker.control(routed.generation, Action::Volume(23));
        assert_eq!(wait_receipt(&mut request), MediaStatus::Accepted);
        assert_eq!(alternate.level()?, 23);
        assert_eq!(
            crate::services::native::mixer_readback(&alternate.key),
            Some((23, false))
        );
        assert_eq!(audio.level()?, 61);
        assert_eq!(alternate.master()?, before);
        assert_eq!(audio.master()?, master);
        println!("alternate render device 35 -> 23, stale write rejected, both masters unchanged");
    } else {
        println!("no second usable render device");
    }
    unsafe { audio.client.Start()? };
    let deadline = Instant::now() + Duration::from_secs(4);
    let playing = loop {
        let t = wait(true);
        if t.volume == Some(61) {
            break t;
        }
        assert!(Instant::now() < deadline, "resumed session not recovered");
        std::thread::sleep(Duration::from_millis(30));
    };
    let fresh = Data {
        player: Some(playing.clone()),
        ..Default::default()
    };
    println!("accepted and stale receipts checked, inactive and resumed session recovered");
    let (reference, checkpoint) = runtime.take_checkpoint().unwrap();
    drop(runtime);
    let mut resumed = Runtime::default();
    let (tx, restored) = mpsc::channel();
    resumed.set_wake(Arc::new(move || {
        let _ = tx.send(());
    }));
    resumed.restore(checkpoint);
    let empty = Data::default();
    resumed.load_draft(
        &reference,
        &empty,
        false,
        Some(crate::widget::tsx::Draft::Sources(
            serde_json::to_string(&files).unwrap(),
        )),
    );
    restored.recv_timeout(Duration::from_secs(10)).unwrap();
    assert!(resumed.poll(&empty).is_empty());
    let frame = resumed.frame.as_ref().unwrap();
    assert_eq!(frame.generation, 0);
    assert_eq!(frame.popup[0].children[1].text, "暂无媒体");
    assert!(resumed.poll(&fresh).is_empty());
    restored.recv_timeout(Duration::from_secs(1)).unwrap();
    assert!(resumed.poll(&fresh).is_empty());
    assert_eq!(resumed.frame.unwrap().generation, playing.generation);
    assert!(broker.cover(0).is_none());
    let start = Instant::now();
    let cover = loop {
        if let Some(image) = broker.cover(playing.generation) {
            break image;
        }
        assert!(
            start.elapsed() < Duration::from_secs(6),
            "missing SMTC thumbnail"
        );
        std::thread::sleep(Duration::from_millis(20));
    };
    assert!(
        cover.pixels()[..3]
            .iter()
            .zip([20, 90, 180])
            .all(|(a, b)| a.abs_diff(b) < 8)
    );
    assert_eq!(broker.cover(playing.generation), Some(cover));
    broker.release_cover();
    let worker = Arc::downgrade(&broker.latest);
    drop(broker);
    let start = Instant::now();
    while worker.upgrade().is_some() {
        assert!(
            start.elapsed() < Duration::from_secs(2),
            "media worker still alive"
        );
        std::thread::sleep(Duration::from_millis(10));
    }
    controls.RemovePlaybackPositionChangeRequested(seek_token)?;
    controls.RemoveButtonPressed(token)?;
    controls.SetIsEnabled(false)?;
    player.Close()?;
    Ok(())
}

use windows::Win32::Media::Audio::{
    self, Endpoints::IAudioEndpointVolume, IAudioClient, ISimpleAudioVolume,
};
// Allocate a private GUID and start an empty stream. Never submit audio samples.
struct SilentSession {
    client: IAudioClient,
    key: String,
    volume: ISimpleAudioVolume,
    endpoint: IAudioEndpointVolume,
}
impl SilentSession {
    fn new() -> windows::core::Result<Self> {
        let device = unsafe {
            Self::devices()?.GetDefaultAudioEndpoint(Audio::eRender, Audio::eMultimedia)?
        };
        Self::open(&device)
    }
    fn devices() -> windows::core::Result<Audio::IMMDeviceEnumerator> {
        use windows::Win32::System::Com::{CLSCTX_ALL, CoCreateInstance};
        unsafe { CoCreateInstance(&Audio::MMDeviceEnumerator, None, CLSCTX_ALL) }
    }
    fn alternate() -> windows::core::Result<Option<Self>> {
        use crate::audio::device_id;
        unsafe {
            let devices = Self::devices()?;
            let default =
                device_id(&devices.GetDefaultAudioEndpoint(Audio::eRender, Audio::eMultimedia)?)?;
            let outputs = devices.EnumAudioEndpoints(Audio::eRender, Audio::DEVICE_STATE_ACTIVE)?;
            for i in 0..outputs.GetCount()? {
                let device = outputs.Item(i)?;
                if device_id(&device)? != default
                    && let Ok(session) = Self::open(&device)
                {
                    return Ok(Some(session));
                }
            }
        }
        Ok(None)
    }
    fn open(device: &Audio::IMMDevice) -> windows::core::Result<Self> {
        use windows::Win32::System::Com::{CLSCTX_ALL, CoTaskMemFree};
        unsafe {
            let client: IAudioClient = device.Activate(CLSCTX_ALL, None)?;
            let id = windows::core::GUID::new()?;
            let format = client.GetMixFormat()?;
            let init = client.Initialize(
                Audio::AUDCLNT_SHAREMODE_SHARED,
                Audio::AUDCLNT_STREAMFLAGS_NOPERSIST,
                1_000_000,
                0,
                format,
                Some(&id),
            );
            CoTaskMemFree(Some(format.cast()));
            init?;
            use windows::core::Interface;
            let control: Audio::IAudioSessionControl2 =
                client.GetService::<Audio::IAudioSessionControl>()?.cast()?;
            assert_eq!(control.GetProcessId()?, std::process::id());
            let raw = control.GetSessionInstanceIdentifier()?;
            let key = raw.to_string();
            CoTaskMemFree(Some(raw.0.cast()));
            let volume: ISimpleAudioVolume = client.GetService()?;
            volume.SetMasterVolume(0.35, std::ptr::null())?;
            client.Start()?;
            Ok(Self {
                client,
                key: key?,
                volume,
                endpoint: device.Activate(CLSCTX_ALL, None)?,
            })
        }
    }
    fn level(&self) -> windows::core::Result<u8> {
        Ok((unsafe { self.volume.GetMasterVolume()? } * 100.).round() as u8)
    }
    fn master(&self) -> windows::core::Result<f32> {
        unsafe { self.endpoint.GetMasterVolumeLevelScalar() }
    }
}

fn verify_private_mixer() {
    let first = SilentSession::new().unwrap();
    let other = SilentSession::new().unwrap();
    let master = first.master().unwrap();
    crate::services::native::probe_private(&first.key).unwrap();
    assert_eq!((first.level().unwrap(), other.level().unwrap()), (42, 35));
    assert_eq!(first.master().unwrap(), master);
    if let Some(second) = SilentSession::alternate().unwrap() {
        let before = second.master().unwrap();
        crate::services::native::probe_private(&second.key).unwrap();
        assert_eq!((second.level().unwrap(), other.level().unwrap()), (42, 35));
        assert_eq!(second.master().unwrap(), before);
        assert_eq!(first.master().unwrap(), master);
        println!("Alternate output verified");
    }
}
