use super::*;
#[test]
fn policy_matrix() {
    let e = Effects::default();
    for mask in 0..32 {
        let cap = Capabilities {
            opacity: mask & 1 != 0,
            border: mask & 2 != 0,
            dim: mask & 4 != 0,
            motion: mask & 8 != 0,
            backdrop: mask & 16 != 0,
        };
        for focus in [true, false] {
            let p = e.plan([0; 4], focus, cap);
            assert_eq!(
                p.frame.alpha,
                if !cap.opacity {
                    255
                } else if focus {
                    245
                } else {
                    219
                }
            );
            assert_eq!(p.frame.veil, if cap.dim && !focus { 36 } else { 0 });
            assert_eq!(p.backdrop != Backdrop::Off, cap.opacity && cap.backdrop);
            assert_eq!(p.ms != 0, cap.motion);
            assert_eq!(
                p.border,
                cap.border
                    .then_some(if focus { 0xccda76 } else { 0x554841 })
            );
        }
    }
}
#[test]
fn interrupt_without_jump() {
    let now = std::time::Instant::now();
    let a = Frame {
        rect: [-800, 0, 10, 40],
        alpha: 255,
        veil: 0,
    };
    let b = Frame {
        rect: [0, 300, 20, 40],
        alpha: 55,
        veil: 80,
    };
    let mut t = Transition::new(now, a, b, 200);
    let mid = now + std::time::Duration::from_millis(100);
    let x = t.sample(mid);
    assert_eq!(x.rect[0], -100);
    assert_eq!(x.veil, 70);
    t.redirect(mid, a, 100);
    assert_eq!(t.sample(mid), x);
    assert_eq!(t.sample(mid + std::time::Duration::from_millis(100)), a);
    t.redirect(mid, b, 0);
    assert_eq!(t.sample(mid), b);
}
#[test]
fn rollback_retries_only_failures() {
    let mut j = recovery::Journal::default();
    j.record(1, 4);
    j.record(1, 5);
    j.record(2, 9);
    assert_eq!(j.restore(|i, _| i == 2), 1);
    assert_eq!(
        j.restore(|i, s| {
            assert_eq!((i, *s), (1, 4));
            true
        }),
        0
    );
}
#[test]
fn validation() {
    for bad in ["#1234", "#🎉aa", "#+00000", "112233", "GGGGGG"] {
        assert!(border::colorref(bad).is_none());
    }
    assert!(
        Effects {
            dim: 81,
            ..Default::default()
        }
        .validate()
        .is_err()
    );
    assert_eq!(Backdrop::Mica.resolve(true, 255), Backdrop::Off);
}

#[test]
fn focus_material_and_disabled_plan() {
    let mut e = Effects {
        active_backdrop: Some(Backdrop::Mica),
        inactive_backdrop: Some(Backdrop::Acrylic),
        ..Default::default()
    };
    let caps = Capabilities {
        opacity: true,
        dim: true,
        backdrop: true,
        motion: true,
        border: true,
    };
    let rect = [1, 2, 300, 200];
    assert_eq!(e.plan(rect, true, caps).backdrop, Backdrop::Mica);
    assert_eq!(e.plan(rect, true, caps).caption_compat, CaptionCompat::Auto);
    assert_eq!(e.plan(rect, false, caps).backdrop, Backdrop::Acrylic);
    e.active = 100;
    assert_eq!(e.plan(rect, true, caps).backdrop, Backdrop::Off);
    e.enabled = false;
    for focused in [true, false] {
        assert_eq!(
            e.plan(rect, focused, caps),
            Plan {
                frame: Frame {
                    rect,
                    alpha: 255,
                    veil: 0
                },
                border: None,
                backdrop: Backdrop::Off,
                radius: 0,
                caption_compat: CaptionCompat::Off,
                ms: 0
            }
        );
    }
}
