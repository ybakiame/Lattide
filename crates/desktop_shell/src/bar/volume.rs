use crate::audio::{Audio, Output, VolumeWheel};
use std::cell::RefCell;

thread_local! {
    static CONTROL: RefCell<Option<(Audio, VolumeWheel)>> = const { RefCell::new(None) };
}
pub(super) fn stop() {
    CONTROL.take();
}
pub(super) fn label(enabled: bool) -> String {
    if !enabled {
        stop();
        return String::new();
    }
    CONTROL.with_borrow_mut(|control| {
        let (audio, _) = control.get_or_insert_with(|| (Audio::connect(), VolumeWheel::default()));
        match audio.read() {
            Output::Ready {
                level,
                muted,
                failed: false,
            } => format!("{} {level}%", if muted { "静音" } else { "音量" }),
            Output::Loading => "音量".into(),
            _ => "音量 —".into(),
        }
    })
}

pub(super) fn wheel(units: i16, step: i16) {
    CONTROL.with_borrow_mut(|control| {
        if let Some((audio, wheel)) = control {
            let delta = wheel.push(units, step);
            if delta != 0 {
                audio.adjust(delta);
            }
        }
    })
}

#[cfg(test)]
#[test]
fn native_wheel_only_affects_the_volume_slot() {
    use super::*;
    let bar = Bar::new(false).unwrap();
    let audio = Audio::simulated(Output::Ready {
        level: 46,
        muted: true,
        failed: false,
    });
    CONTROL.set(Some((audio, VolumeWheel::default())));
    MODEL.with_borrow_mut(|m| {
        m.height = 36;
        m.volume_step = 5;
        m.slots = vec![Slot {
            left: 40,
            right: 148,
            widget: Widget::Volume,
            workspace: None,
            skin: Default::default(),
        }];
    });
    // A hidden HWND receives directed messages. Never move the pointer or write to a real device.
    let send = |x: i32, y: i32, delta: i16, flags: u32| {
        let mut pt = POINT { x, y };
        unsafe {
            assert_ne!(ClientToScreen(bar.hwnd, &mut pt), 0);
            let pos = (pt.y as isize) << 16 | pt.x as u16 as isize;
            let wp = ((delta as u16 as usize) << 16) | flags as usize;
            SendMessageW(bar.hwnd, WM_MOUSEWHEEL, wp, pos);
        }
    };
    send(39, 6, 120, 0);
    send(148, 6, 120, 0);
    send(40, 36, 120, 0);
    send(60, 6, 120, MK_CONTROL);
    assert_eq!(label(true), "静音 46%");
    send(40, 6, 120, 0);
    assert_eq!(label(true), "静音 51%");
    send(147, 6, -240, 0);
    assert_eq!(label(true), "静音 41%");
    MODEL.with_borrow_mut(|m| m.volume_step = 3);
    send(40, 6, 120, 0);
    assert_eq!(label(true), "静音 44%");
    drop(bar);
    assert!(CONTROL.with_borrow(Option::is_none));
}
