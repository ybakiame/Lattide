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
    unsafe { RoUninitialize() };
    result.unwrap();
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
    update.Update()?;
    let times = Timeline::new()?;
    times.SetEndTime(TimeSpan {
        Duration: 2_400_000_000,
    })?;
    times.SetPosition(TimeSpan {
        Duration: 600_000_000,
    })?;
    controls.UpdateTimelineProperties(&times)?;
    controls.SetPlaybackStatus(MediaPlaybackStatus::Playing)?;
    let broker = Player::start_with(move |manager| {
        manager.GetSessions().ok()?.into_iter().find(|s| {
            Track::read(s).is_some_and(|t| t.player.title == marker && t.player.artist == "Lattide")
        })
    })
    .unwrap();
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
    let t = wait(true);
    assert_eq!(t.duration_ms, Some(240_000));
    assert!(t.position_ms.unwrap() >= 60_000);
    let mut runtime = Runtime::default();
    let send = |runtime: &mut Runtime, snapshot: &PlayerSnapshot, button, expected| {
        let data = Data {
            player: Some(snapshot.clone()),
            ..Data::default()
        };
        let generation = snapshot.generation;
        let start = Instant::now();
        let mut sent = false;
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
                assert_eq!(frame.popup[0].children[0].children[1].text, snapshot.title);
                runtime.event(&data, "button", "popup", button, true);
                sent = true;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        assert_eq!(rx.recv_timeout(Duration::from_secs(4)).unwrap(), expected);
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
        Some(serde_json::to_string(&files).unwrap()),
    );
    send(&mut runtime, &t, 1, Button::Previous);
    send(&mut runtime, &t, 3, Button::Next);
    send(&mut runtime, &t, 2, Button::Pause);
    controls.SetPlaybackStatus(MediaPlaybackStatus::Paused)?;
    let paused = wait(false);
    assert_ne!(t.generation, paused.generation);
    broker.control(t.generation, Action::Next);
    send(&mut runtime, &paused, 2, Button::Play);
    controls.RemoveButtonPressed(token)?;
    controls.SetIsEnabled(false)?;
    player.Close()?;
    Ok(())
}
