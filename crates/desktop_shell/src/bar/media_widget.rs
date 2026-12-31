//! Media controls share the layout slot used for hit-testing.
use super::*;
use crate::media::Player;

thread_local! {
    static PLAYER: RefCell<Option<Player>> = const { RefCell::new(None) };
}
pub(super) fn stop() {
    PLAYER.take();
}
pub(super) fn snapshot(enabled: bool, wake: &crate::widget::tsx::Wake) -> Option<Track> {
    PLAYER.with_borrow_mut(|player| {
        if !enabled {
            *player = None;
            return None;
        }
        if player.is_none() {
            *player = Player::start(wake.clone());
        }
        player.as_ref().and_then(Player::snapshot)
    })
}
pub(super) fn watch_volume(enabled: bool) {
    PLAYER.with_borrow(|p| {
        if let Some(player) = p {
            player.watch_volume(enabled);
        }
    });
}
pub(super) fn cover(generation: u64) -> Option<crate::widget::cover::Cover> {
    PLAYER.with_borrow_mut(|player| player.as_mut()?.cover(generation))
}
pub(super) fn release_cover() {
    PLAYER.with_borrow_mut(|player| {
        if let Some(p) = player {
            p.release_cover();
        }
    });
}
pub(super) fn control(
    generation: u64,
    command: crate::media::Action,
    scope: &std::sync::Arc<()>,
) -> crate::media::Ticket {
    PLAYER.with_borrow(|player| {
        player.as_ref().map_or_else(
            || crate::media::Ticket::unavailable(command),
            |p| p.control_scoped(generation, command, Some(std::sync::Arc::downgrade(scope))),
        )
    })
}
pub(super) struct MediaSlot {
    left: i32,
    controls: i32,
    right: i32,
}
impl MediaSlot {
    pub(super) fn new(slot: Slot, h: i32, hidden: bool) -> Self {
        Self {
            left: slot.left,
            controls: if hidden {
                slot.right
            } else {
                slot.right - 3 * h
            },
            right: slot.right,
        }
    }
    fn button(&self, x: i32, h: i32) -> Option<i32> {
        (x >= self.controls && x < self.right).then(|| (x - self.controls) / h.max(1))
    }

    pub(super) fn click(&self, track: &Track, x: i32, h: i32) {
        if let Some(action) = self.button(x, h).and_then(|i| track.button(i)) {
            PLAYER.with_borrow(|player| {
                if let Some(player) = player {
                    player.click(track, action);
                }
            });
        }
    }
    pub(super) fn draw(
        &self,
        track: &Track,
        dc: HDC,
        h: i32,
        colors: crate::BarPalette,
        label: impl Fn(&str, i32, i32, u32),
    ) {
        unsafe {
            if self.left < self.controls {
                label(
                    &track.label,
                    self.left,
                    self.controls,
                    if track.player.playing {
                        gdi(colors.accent)
                    } else {
                        gdi(colors.text)
                    },
                );
            }
            if self.controls >= self.right {
                return;
            }
            let icons = CreateFontW(
                -h * 4 / 9,
                0,
                0,
                0,
                400,
                0,
                0,
                0,
                1,
                0,
                0,
                5,
                0,
                w!("Segoe MDL2 Assets"),
            );
            let original = SelectObject(dc, icons);
            for (i, glyph) in [
                "\u{e892}",
                if track.player.playing {
                    "\u{e769}"
                } else {
                    "\u{e768}"
                },
                "\u{e893}",
            ]
            .into_iter()
            .enumerate()
            {
                let left = self.controls + i as i32 * h;
                let enabled = track.button(i as i32).is_some();
                label(
                    glyph,
                    left,
                    left + h,
                    if !enabled {
                        gdi(colors.muted)
                    } else if i == 1 {
                        gdi(colors.accent)
                    } else {
                        gdi(colors.text)
                    },
                );
            }
            SelectObject(dc, original);
            DeleteObject(icons);
        }
    }
}
#[test]
fn media_controls_follow_layout() {
    let h = 36;
    let slot = Slot {
        left: 100,
        right: 100 + 8 * h,
        widget: Widget::Media,
        workspace: None,
        skin: Default::default(),
    };
    assert_eq!(
        MediaSlot::new(slot, h, true).button(slot.right - 1, h),
        None
    );
    let buttons = MediaSlot::new(slot, h, false);
    assert_eq!(buttons.button(slot.left, h), None);
    for i in 0..3 {
        assert_eq!(buttons.button(slot.right - (3 - i) * h, h), Some(i));
    }
    assert_eq!(buttons.button(slot.right, h), None);
}
