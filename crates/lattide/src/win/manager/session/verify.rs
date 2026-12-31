use super::*;

/// Exercise real HWNDs and guard teardown without enumerating user windows,
/// taking global shortcuts or reading the user's checkpoint.
pub(in crate::win) fn verify_restart() -> Result<(), String> {
    let temp = tempfile::tempdir().map_err(err)?;
    let path = temp.path().join("layout.json");
    let fixtures = (1..=5)
        .map(probe::Fixture::spawn)
        .collect::<Result<Vec<_>, _>>()?;
    let ids = fixtures
        .iter()
        .filter_map(probe::Fixture::id)
        .collect::<Vec<_>>();
    let [first, second, float, other, iconic] = ids[..] else {
        return Err("restart fixtures".into());
    };
    let original: Vec<_> = ids.iter().map(|&id| rect(id as HWND)).collect();
    let start = |order: Vec<usize>| -> Result<Manager, String> {
        let mut m = Manager::new(Config::parse(lattide_config::DEFAULT)?, false)?;
        m.session = Some(Store::read(path.clone()));
        m.animate = false;
        m.reconcile(order, 0);
        Ok(m)
    };
    let snapshot = |m: &Manager| {
        let mut layout = m.layout_snapshot();
        for row in &mut layout.windows {
            row.instance = 0;
        }
        layout
    };
    let mut m = start(ids.clone())?;
    if m.clients.len() != 5 {
        return Err("restart discovery".into());
    }
    m.desk.focus(first);
    m.desk.command(Consume, false);
    m.desk.command(ToggleTabs, false);
    m.desk.focus(second);
    m.desk.set_focused_width(67);
    m.life
        .toggle(float, &mut m.desk, m.clients.get_mut(&float).unwrap());
    for id in [other, iconic] {
        m.desk.focus(id);
        m.desk.command(Workspace(1), true);
    }
    unsafe {
        ShowWindowAsync(iconic as HWND, SW_SHOWMINNOACTIVE);
    }
    probe::until("minimized before restart", || unsafe {
        IsIconic(iconic as HWND) != 0
    })?;
    m.reconcile(ids.clone(), 0);
    for workspace in [1, 0] {
        m.desk.command(Workspace(workspace), false);
        m.render(Instant::now(), true);
        let before = snapshot(&m);
        if before.current != workspace
            || before.windows.len() != 5
            || !before
                .windows
                .iter()
                .any(|r| r.id == second && r.tabbed && r.selected && r.width == 67)
            || !before
                .windows
                .iter()
                .any(|r| r.id == iconic && r.minimized && r.workspace == 1)
            || !before.windows.iter().any(|r| r.id == float && r.floating)
        {
            return Err("restart preparation".into());
        }
        m.save_session();
        drop(m);
        probe::until("release before restart", || {
            ids.iter()
                .zip(&original)
                .all(|(&id, r)| id == iconic || rect(id as HWND) == *r)
        })?;
        let raw = fs::read_to_string(&path).map_err(err)?;
        if raw.contains("Demo") || raw.contains("title") {
            return Err("workspace contains client content".into());
        }
        m = start(ids.iter().rev().copied().collect())?;
        m.render(Instant::now(), true);
        if snapshot(&m) != before
            || ids
                .iter()
                .any(|&id| unsafe { !GetPropW(id as HWND, MARK).is_null() })
        {
            return Err(format!(
                "workspace {} restart changed layout",
                workspace + 1
            ));
        }
        println!(
            "PASS restart from workspace {}, five windows, tabs, float, minimized",
            workspace + 1
        );
    }
    unsafe {
        ShowWindowAsync(iconic as HWND, SW_SHOWNOACTIVATE);
    }
    probe::until("unminimize after restart", || eligible(iconic as HWND))?;
    m.reconcile(ids.clone(), 0);
    if !m
        .desk
        .snapshot()
        .iter()
        .any(|r| r.id == iconic && r.workspace == 1)
    {
        return Err("minimized slot lost".into());
    }
    m.save_session();
    drop(m);
    probe::until("release before stale token", || {
        ids.iter()
            .zip(&original)
            .all(|(&id, r)| rect(id as HWND) == *r)
    })?;
    unsafe {
        RemovePropW(other as HWND, MARK);
    }
    let m = start(ids.clone())?;
    if !m
        .desk
        .snapshot()
        .iter()
        .any(|r| r.id == other && r.workspace == 0)
        || !m
            .desk
            .snapshot()
            .iter()
            .any(|r| r.id == iconic && r.workspace == 1)
    {
        return Err("stale window identity reused".into());
    }
    println!("PASS restored minimized slot and rejected missing HWND token");
    Ok(())
}
