use super::{Action::*, *};

const AREA: Rect = [-100, 40, 1010, 810];
fn visible(d: &mut Desktop, paged: bool) -> Vec<Id> {
    d.layout_mode(AREA, 10, paged)
        .into_iter()
        .filter(|t| !t.hidden)
        .map(|t| t.id)
        .collect()
}

#[test]
fn single_column_manual_alignment_survives_repeated_configuration() {
    let mut d = Desktop::default();
    d.configure(Center::Never, true, &[]);
    d.add(1, 50);
    assert_eq!(d.layout(AREA, 10)[0].rect, [160, 50, 490, 790]);
    d.command(Right, true);
    d.configure(Center::Never, true, &[50, 80]);
    assert_eq!(d.layout(AREA, 10)[0].rect[0], 410);
    d.command(Left, true);
    assert_eq!(d.layout(AREA, 10)[0].rect[0], -90);
    d.configure(Center::Always, false, &[]);
    assert_eq!(d.layout(AREA, 10)[0].rect[0], 160);
}

#[test]
fn center_only_when_columns_do_not_fit_and_keep_pages_aligned() {
    let mut d = Desktop::default();
    d.configure(Center::OnOverflow, false, &[]);
    d.add(1, 50);
    d.add(2, 50);
    assert_eq!(d.layout(AREA, 10)[1].rect[0], 410);
    d.add(3, 70);
    assert_eq!(d.layout(AREA, 10)[2].rect[0], 60);
    // Reconciliation often re-selects the same window.
    d.focus(3);
    assert_eq!(d.layout(AREA, 10)[2].rect[0], 60);
    d.command(Left, false);
    assert_eq!(d.layout(AREA, 10)[1].rect[0], 160);
    d.command(Left, false);
    assert_eq!(d.layout(AREA, 10)[0].rect[0], -90);
    d.configure(Center::Always, false, &[]);
    assert_eq!(d.layout(AREA, 10)[0].rect[0], 160);
    assert_eq!(visible(&mut d, true), [1, 2]);
    d.turn_page(AREA, 10, true);
    assert_eq!(d.layout_mode(AREA, 10, true)[2].rect[0], -90);
}

#[test]
fn width_cycle_preserves_user_order_and_resets_drag_width() {
    let mut d = Desktop::default();
    d.add(1, 60);
    d.configure(Center::Never, false, &[60, 25, 100]);
    for width in [25, 100, 60] {
        d.command(Width, false);
        assert_eq!(d.snapshot()[0].width, width);
    }
    let start = d.layout(AREA, 10)[0].rect;
    d.commit_drag(1, start, [-90, 50, 320, 790], AREA, 10, false);
    assert_eq!(d.snapshot()[0].width, 33);
    d.command(Width, false);
    assert_eq!(d.layout(AREA, 10)[0].rect[2], 590);
    d.configure(Center::Never, false, &[]);
    d.command(Width, false);
    assert_eq!(d.snapshot()[0].width, 67);
}

#[test]
fn placement_order_and_background_ownership() {
    let mut d = Desktop::default();
    d.add(1, 50);
    d.command(Maximize, false);
    for (id, place) in [
        (2, Placement::Right),
        (3, Placement::Left),
        (4, Placement::First),
        (5, Placement::Last),
    ] {
        d.add_at(id, 25, 0, place, false);
    }
    d.add_at(6, 67, 2, Placement::Tab, false);
    d.add_at(7, 33, 2, Placement::Right, false);
    d.add_at(6, 33, 0, Placement::Last, true);
    d.add_at(8, 33, 9, Placement::Right, true);
    assert_eq!(d.current, 0);
    assert_eq!(d.focused(), Some(1));
    assert!(d.expanded(1));
    assert_eq!(visible(&mut d, false), [1]);
    let rows = d.snapshot();
    assert_eq!(
        rows.iter().map(|i| i.id).collect::<Vec<_>>(),
        [4, 3, 1, 2, 5, 6, 7]
    );
    assert_eq!(
        rows[5],
        WindowInfo {
            id: 6,
            workspace: 2,
            column: 0,
            row: 0,
            rows: 1,
            tabbed: true,
            selected: true,
            focused: true,
            expanded: false,
            width: 67,
        }
    );
    d.add_at(8, 33, 2, Placement::Stack, true);
    assert_eq!(d.current, 2);
    assert_eq!(d.focused(), Some(8));
    assert_eq!(visible(&mut d, false), [6, 8, 7]);
    let info = &d.snapshot()[6];
    assert_eq!(
        (info.workspace, info.column, info.row, info.rows, info.width),
        (2, 0, 1, 2, 67)
    );
    assert!(info.focused && info.selected && !info.tabbed);
    d.command(PreviousWorkspace, false);
    assert!(d.expanded(1));
}

#[test]
fn previous_focus_and_workspace_toggle_prune_absent_windows() {
    let mut d = Desktop::default();
    d.command(PreviousWorkspace, false);
    d.command(PreviousFocus, false);
    d.add(1, 50);
    d.add(2, 50);
    d.add_at(3, 50, 4, Placement::Right, true);
    d.command(PreviousFocus, false);
    assert_eq!(d.focused(), Some(2));
    d.command(PreviousFocus, false);
    assert_eq!(d.focused(), Some(3));
    d.command(PreviousWorkspace, false);
    assert_eq!(d.current, 0);
    d.command(PreviousWorkspace, false);
    assert_eq!(d.current, 4);
    let slot = d.take(2).unwrap();
    d.command(PreviousFocus, false);
    assert_eq!(d.focused(), Some(1));
    d.put(20, slot);
    d.command(PreviousFocus, false);
    assert_eq!(d.focused(), Some(3));
    d.remove(1);
    d.command(PreviousFocus, false);
    assert_eq!(d.focused(), Some(3));
    assert_eq!(d.history, [3]);
    d.command(Workspace(2), true);
    d.command(PreviousWorkspace, false);
    assert_eq!((d.current, d.focused()), (4, None));
    d.command(PreviousFocus, false);
    assert_eq!((d.current, d.focused()), (2, Some(3)));
}

#[test]
fn closing_a_temporary_tab_reveals_the_returning_foreground_client() {
    let mut d = Desktop::default();
    d.add(1, 50);
    d.add_at(2, 50, 0, Placement::Tab, false);
    d.focus(1);
    d.add_at(3, 50, 0, Placement::Tab, true);
    let parked = d.layout(AREA, 10);
    let first = parked.iter().find(|t| t.id == 1).unwrap();
    assert!(first.hidden && !first.on_workspace);
    d.remove(3);
    d.focus(1);
    assert_eq!(visible(&mut d, false), [1]);
    assert_eq!(d.snapshot().len(), 2);
}

#[test]
fn tabbed_columns_preserve_heights_focus_and_hidden_state() {
    let mut d = Desktop::default();
    d.add(1, 50);
    d.add_at(2, 50, 0, Placement::Stack, true);
    let r = d.layout(AREA, 10)[1].rect;
    d.commit_drag(2, r, [410, 240, 490, 600], AREA, 10, false);
    let stack = d.layout(AREA, 10);
    d.command(ToggleTabs, false);
    let tabs = d.layout(AREA, 10);
    assert_eq!(tabs[0].rect, tabs[1].rect);
    assert!(tabs[0].hidden && !tabs[0].on_workspace);
    assert_eq!(tabs[1].rect, [-90, 50, 490, 790]);
    d.add(3, 50);
    assert_eq!(visible(&mut d, false), [2, 3]);
    d.command(Left, false);
    assert_eq!(d.focused(), Some(2));
    d.command(Up, false);
    assert_eq!(visible(&mut d, false), [1, 3]);
    d.command(PreviousFocus, false);
    d.command(Maximize, false);
    assert_eq!(visible(&mut d, false), [2]);
    d.command(Maximize, false);
    d.command(ToggleTabs, false);
    assert_eq!(&d.layout(AREA, 10)[..2], &stack);
}

#[test]
fn tabbed_column_rebuild_and_move_preserve_other_tabs() {
    let mut d = Desktop::default();
    d.add(1, 70);
    d.add_at(2, 70, 0, Placement::Tab, true);
    d.add_at(3, 70, 0, Placement::Tab, false);
    d.add(4, 70);
    let first = d.take(1).unwrap();
    let second = d.take(2).unwrap();
    let third = d.take(3).unwrap();
    d.put(30, third);
    d.put(20, second);
    d.put(10, first);
    assert_eq!(d.focused(), Some(4));
    d.turn_page(AREA, 10, false);
    assert_eq!(d.focused(), Some(20));
    assert_eq!(visible(&mut d, true), [20]);
    d.command(Up, true);
    d.command(Expel, false);
    assert_eq!(d.focused(), Some(20));
    d.command(Left, false);
    assert_eq!(visible(&mut d, true), [10]);
    d.command(Workspace(1), true);
    assert_eq!(visible(&mut d, true), [10]);
    d.command(PreviousWorkspace, false);
    assert_eq!(visible(&mut d, true), [30]);
    d.focus(20);
    assert_eq!(visible(&mut d, true), [20]);
}

#[test]
fn overview_jump_after_tab_rebuild_preserves_columns_and_scroll() {
    let mut d = Desktop::default();
    d.add(1, 50);
    d.add_at(2, 50, 0, Placement::Stack, true);
    d.command(ToggleTabs, false);
    d.add(3, 50);
    d.add(4, 50);
    assert_eq!(visible(&mut d, false), [3, 4]);
    assert_eq!(d.strips[0].scroll, 500);

    // A background tab is minimized and recreated while the user is elsewhere.
    d.command(Workspace(1), false);
    d.add(5, 67);
    let slot = d.take(1).unwrap();
    d.put(10, slot);
    assert_eq!(d.focused(), Some(5));
    d.command(PreviousWorkspace, false);
    assert_eq!(visible(&mut d, false), [3, 4]);
    assert_eq!(d.strips[0].scroll, 500);
    assert_eq!(d.strips[0].cols[0].selected, 2);
    let before = d.snapshot();

    // Selecting a row from the overview brings its column into the viewport.
    d.focus(10);
    assert_eq!(visible(&mut d, false), [10, 3]);
    assert_eq!(d.strips[0].scroll, 0);
    assert_eq!(d.strips[0].cols[0].selected, 10);
    let shape = |rows: &[WindowInfo]| {
        rows.iter()
            .map(|r| (r.id, r.workspace, r.column, r.row, r.width))
            .collect::<Vec<_>>()
    };
    assert_eq!(shape(&d.snapshot()), shape(&before));
    d.command(Right, false);
    d.command(Right, false);
    assert_eq!(visible(&mut d, false), [3, 4]);
    assert_eq!(d.strips[0].scroll, 500);
    d.command(Workspace(2), true);
    assert_eq!(visible(&mut d, false), [4]);
    d.command(PreviousWorkspace, false);
    assert_eq!(visible(&mut d, false), [10, 3]);
    d.command(Left, false);
    assert_eq!(d.focused(), Some(10));
    d.command(Expel, false);
    assert_eq!(d.strips[0].cols.len(), 3);
    assert!(d.strips[0].cols.iter().all(|column| column.width == 50));
}

#[test]
fn direct_width_changes_only_the_focused_column_and_resumes_the_cycle() {
    let mut d = Desktop::default();
    assert_eq!(d.set_focused_width(33), None);
    d.add(1, 50);
    d.add(2, 50);
    d.add_at(3, 50, 0, Placement::Stack, true);
    assert_eq!(d.set_focused_width(19), None);
    assert_eq!(d.set_focused_width(101), None);
    assert_eq!(d.set_focused_width(67), Some(true));
    assert_eq!(d.set_focused_width(67), Some(false));
    assert_eq!(
        d.snapshot().iter().map(|w| w.width).collect::<Vec<_>>(),
        [50, 67, 67]
    );
    d.command(Width, false);
    assert_eq!(d.snapshot()[2].width, 100);
    d.set_adaptive(true);
    assert_eq!(d.set_focused_width(33), Some(true));
    assert_eq!(d.snapshot()[2].width, 33);
    assert_eq!(d.layout(AREA, 10)[2].rect[2], 320);
    assert_eq!(d.set_focused_width(100), Some(true));
    assert_eq!(d.set_focused_width(100), Some(false));
    assert_eq!(d.snapshot()[0].width, 25);
    d.set_adaptive(false);
    assert_eq!(d.snapshot()[2].width, 100);
}
