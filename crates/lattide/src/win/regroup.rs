//! Per-Windows-desktop membership. A manual split lasts until a member
//! actually joins again, even when the manager refreshes or another app opens.
use lattide_config::WindowGroup;
use lattide_workspace::Desktop;

#[derive(Default)]
pub(super) struct Groups {
    rules: Vec<WindowGroup>,
    previous: Vec<Match>,
}

struct Match {
    workspace: usize,
    members: Vec<(usize, usize)>, // (HWND, recovery cookie)
    tabbed: bool,
}

impl Groups {
    pub fn reconcile<'a>(
        &mut self,
        desk: &mut Desktop,
        rules: &[WindowGroup],
        changed: bool,
        client: impl Fn(usize) -> Option<(&'a str, usize)>,
    ) {
        self.update(desk, rules, changed, client, false);
    }

    // Existing members did not just arrive. Remember their new cookies
    // without undoing a manual split or tab reorder across restart.
    pub fn remember<'a>(
        &mut self,
        desk: &mut Desktop,
        rules: &[WindowGroup],
        client: impl Fn(usize) -> Option<(&'a str, usize)>,
    ) {
        self.update(desk, rules, true, client, true);
    }

    fn update<'a>(
        &mut self,
        desk: &mut Desktop,
        rules: &[WindowGroup],
        changed: bool,
        client: impl Fn(usize) -> Option<(&'a str, usize)>,
        remember_only: bool,
    ) {
        if !changed && rules == self.rules {
            return;
        }
        if rules.is_empty() {
            self.rules.clear();
            self.previous.clear();
            return;
        }
        let windows = desk.snapshot();
        let mut next = Vec::new();
        for rule in rules {
            for workspace in 0..9 {
                let mut members = Vec::new();
                for app in &rule.apps {
                    let mut candidates = windows
                        .iter()
                        .filter(|w| w.workspace == workspace)
                        .filter_map(|w| {
                            let (exe, cookie) = client(w.id)?;
                            app.eq_ignore_ascii_case(exe).then_some((w.id, cookie))
                        });
                    if let Some(member) = candidates.next()
                        && candidates.next().is_none()
                    {
                        members.push(member);
                    }
                }
                if members.is_empty() {
                    continue;
                }
                let previous = self.previous.iter().find(|old| {
                    old.workspace == workspace && old.members.iter().any(|m| members.contains(m))
                });
                let anchor = previous
                    .and_then(|old| old.members.iter().find(|m| members.contains(m)))
                    .unwrap_or(&members[0])
                    .0;
                // Losing a member alone should leave the remaining column as-is.
                let retained = previous.is_some_and(|old| {
                    old.tabbed == rule.tabbed
                        && old
                            .members
                            .iter()
                            .filter(|m| members.contains(m))
                            .eq(members.iter())
                });
                if members.len() == 1
                    && previous.is_some_and(|old| old.tabbed && old.members.len() > 1)
                {
                    desk.clear_solo_tab(workspace, anchor);
                }
                if !remember_only && members.len() >= 2 && !retained {
                    let ids: Vec<_> = members.iter().map(|m| m.0).collect();
                    desk.restore_group(workspace, anchor, &ids, rule.tabbed);
                }
                next.push(Match {
                    workspace,
                    members,
                    tabbed: rule.tabbed,
                });
            }
        }
        self.previous = next;
        self.rules = rules.to_vec();
    }
}

#[test]
fn only_unique_programs_join_on_arrival_or_restart() {
    use lattide_workspace::{Action, Placement};
    let mut groups = Groups::default();
    let rules = [WindowGroup {
        name: "dev".into(),
        apps: vec!["a.exe".into(), "B.exe".into()],
        tabbed: true,
    }];
    let mut d = Desktop::default();
    let update = |g: &mut Groups, d: &mut Desktop| {
        g.reconcile(d, &rules, true, |id| {
            Some((if id == 1 || id == 4 { "a.exe" } else { "b.exe" }, id))
        })
    };
    d.add(2, 65);
    let before = d.snapshot();
    update(&mut groups, &mut d);
    assert_eq!(before, d.snapshot());
    d.add_at(3, 50, 1, Placement::Right, false);
    update(&mut groups, &mut d);
    assert!(d.snapshot().iter().all(|w| w.rows == 1));
    d.add(1, 40);
    update(&mut groups, &mut d);
    let rows = d.snapshot();
    assert_eq!(rows[0].id, 1);
    assert!(rows[0].selected && rows[0].tabbed && rows[0].width == 65 && rows[1].id == 2);
    d.remove(1);
    update(&mut groups, &mut d);
    assert!(!d.snapshot()[0].tabbed);
    d.add(1, 40);
    update(&mut groups, &mut d);
    assert!(d.snapshot()[0].tabbed);
    d.command(Action::Expel, false);
    update(&mut groups, &mut d);
    assert_eq!(d.snapshot()[0].rows, 1);
    d.add(4, 50);
    update(&mut Groups::default(), &mut d);
    assert!(d.snapshot().iter().all(|w| w.rows == 1));
    d.remove(4);
    update(&mut Groups::default(), &mut d);
    assert_eq!(d.snapshot()[0].rows, 2);
    d.remove(1);
    update(&mut groups, &mut d);
    d.add(1, 45);
    update(&mut groups, &mut d);
    assert_eq!(d.snapshot()[0].rows, 2);
}

#[test]
fn restored_members_keep_manual_split_until_a_new_member_arrives() {
    let rules = [WindowGroup {
        name: "editors".into(),
        apps: vec!["a.exe".into(), "b.exe".into(), "c.exe".into()],
        tabbed: true,
    }];
    let client = |id| {
        Some((
            match id {
                1 => "a.exe",
                2 => "b.exe",
                _ => "c.exe",
            },
            id,
        ))
    };
    let mut groups = Groups::default();
    let mut d = Desktop::default();
    d.add(1, 33);
    d.add(2, 67);
    let manual = d.snapshot();
    groups.remember(&mut d, &rules, client);
    groups.reconcile(&mut d, &rules, true, client);
    assert_eq!(d.snapshot(), manual);
    d.add(3, 50);
    groups.reconcile(&mut d, &rules, true, client);
    assert!(d.snapshot().iter().all(|r| r.tabbed && r.rows == 3));
}
