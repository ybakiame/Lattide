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
    // The restore is asynchronous. A second selection before reconciliation
    // must win even if it stays on the current workspace.
    m.select(iconic);
    if m.pending_focus.is_none() {
        return Err("restore not queued".into());
    }
    m.select(first);
    probe::until("unminimize after restart", || eligible(iconic as HWND))?;
    m.reconcile(ids.clone(), first);
    if m.desk.current != 0 || m.desk.focused() != Some(first) {
        return Err("stale restore displaced newer selection".into());
    }
    unsafe {
        ShowWindowAsync(iconic as HWND, SW_SHOWMINNOACTIVE);
    }
    probe::until("minimize again", || unsafe {
        IsIconic(iconic as HWND) != 0
    })?;
    m.reconcile(ids.clone(), first);
    m.select(iconic);
    probe::until("unminimize from switcher", || eligible(iconic as HWND))?;
    m.reconcile(ids.clone(), 0);
    if m.desk.current != 1 || m.desk.focused() != Some(iconic) {
        return Err("missed switcher restore".into());
    }
    println!("PASS latest selection wins during minimized restore");
    if !m
        .desk
        .snapshot()
        .iter()
        .any(|r| r.id == iconic && r.workspace == 1)
    {
        return Err("minimized slot lost".into());
    }
    // An unmatched window should be newly placed on workspace 1, distinct
    // from the old slot on workspace 2.
    m.desk.command(Workspace(0), false);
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
    drop(m);
    verify_desktops(&ids, path)
}

fn verify_desktops(ids: &[usize], path: PathBuf) -> Result<(), String> {
    // Use synthetic Explorer IDs with real windows. Do not switch the user's
    // input desktop or require Task View to expose a particular topology.
    let open = |key: u128| -> Result<Manager, String> {
        let mut m = Manager::new(Config::parse(lattide_config::DEFAULT)?, false)?;
        m.session = Some(Store::read(path.clone()));
        m.desktops.switch(
            windows::core::GUID::from_u128(key),
            &mut m.desk,
            &mut m.life,
        );
        Ok(m)
    };
    let (left, right) = ids.split_at(3);
    for (key, group) in [(1, left), (2, right)] {
        let mut m = open(key)?;
        m.reconcile(group.to_vec(), 0);
        m.desk.command(Workspace(key as usize), true);
        m.save_session();
    }
    let mut m = open(2)?;
    m.restoring = Some(Instant::now());
    m.reconcile(right[..1].to_vec(), 0);
    if !m.clients.is_empty() || Store::read(path.clone()).file.desktops.len() != 2 {
        return Err("partial enumeration consumed desktop".into());
    }
    m.reconcile(right.to_vec(), 0);
    if m.desk.current != 2 || m.clients.len() != right.len() {
        return Err("late desktop window lost".into());
    }
    m.desktops
        .switch(windows::core::GUID::from_u128(1), &mut m.desk, &mut m.life);
    m.reset_desktop(Instant::now());
    if !m.restore_session(left, 0)
        || m.desk.current != 1
        || m.clients.len() != ids.len()
        || right.iter().any(|id| m.life.identity.contains_key(id))
        || path.exists()
    {
        return Err("desktop snapshots not isolated".into());
    }
    println!("PASS independent desktop snapshots and deferred discovery (synthetic desktop IDs)");
    Ok(())
}
