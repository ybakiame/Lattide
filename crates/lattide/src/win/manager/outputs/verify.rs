use super::*;

/// Use only native fixtures and temporary layout files. No global shortcuts,
/// system desktop switch, or enumeration of other applications.
pub(in crate::win) fn verify_displays() -> Result<(), String> {
    let displays = Display::all()?;
    if displays.len() < 2 {
        return Err("分屏验证需要至少两块扩展显示器".into());
    }
    let mut config = Config::parse(lattide_config::DEFAULT)?;
    config.bar_media = false;
    config.window_motion = false;
    config.bar_floating = false;
    let root = tempfile::tempdir().map_err(err)?;
    let mut fixtures = Vec::new();
    let mut ids = Vec::new();
    for display in &displays {
        for _ in 0..2 {
            let fixture = probe::Fixture::spawn(fixtures.len() + 1)?;
            let id = fixture.id().ok_or("missing display fixture")?;
            let [x, y, w, h] = display.work;
            if !position(id as HWND, [x + w / 4, y + h / 4, w / 2, h / 2]) {
                return Err(last());
            }
            probe::until("fixture on output", || display.contains(id as HWND))?;
            ids.push(id);
            fixtures.push(fixture);
        }
    }
    let start = || -> Result<Outputs, String> {
        let mut outputs = Outputs::create(config.clone(), false, displays.clone())?;
        for m in &mut outputs.screens {
            m.session = Some(session::Store::read(root.path().join(&m.display.id)));
        }
        outputs.discover(ids.clone())?;
        Ok(outputs)
    };
    let mut outputs = start()?;
    for (i, m) in outputs.screens.iter_mut().enumerate() {
        if m.clients.len() != 2
            || ids[2 * i..2 * i + 2]
                .iter()
                .any(|id| !m.clients.contains_key(id))
        {
            return Err("window assigned to wrong display".into());
        }
        m.desk.focus(ids[2 * i + 1]);
        m.apply_layout(Workspace(1), true);
        m.shell_layout();
        let [x, y, width, ..] = m.display.work;
        let expected = [x, y, width, bar::height(m.display.dpi)];
        let bounds = m.bar.as_ref().and_then(bar::Bar::probe_bounds);
        if bounds != Some((expected, m.display.dpi as u32)) {
            return Err(format!("bar bounds {bounds:?}, expected {expected:?}"));
        }
        probe::until("display work area", || {
            let h = ids[2 * i + 1] as HWND;
            m.display.contains(h) && rect(h).is_some_and(|r| r[1] == m.area()[1] + m.config.gap)
        })?;
        println!(
            "PASS display {i} dpi {} bar {expected:?} clients 2",
            m.display.dpi
        );
    }
    // Dispatch a directed message to the actual secondary HWND, without
    // moving the pointer. Its queue must survive an update on the first bar.
    outputs.screens[1].bar.as_ref().unwrap().probe_click();
    outputs.screens[0].shell_layout();
    if outputs.screens[0].bar.as_ref().unwrap().click().is_some() {
        return Err("secondary click leaked to primary".into());
    }
    let second = &mut outputs.screens[1];
    let action = second
        .bar
        .as_ref()
        .unwrap()
        .click()
        .ok_or("missing secondary click")?;
    second.bar_action(action)?;
    if second.desk.current != 0 || outputs.screens[0].desk.current != 1 {
        return Err("workspace switch crossed outputs".into());
    }
    probe::until("independent workspace switch", || {
        displays[0].contains(ids[1] as HWND) && displays[1].contains(ids[2] as HWND)
    })?;
    outputs.discover(ids.clone())?;
    if outputs.screens.iter().any(|m| m.clients.len() != 2) {
        return Err("lost parked clients".into());
    }
    println!("PASS independent bar queues, workspace selection and parked windows");
    outputs.save();
    drop(outputs);
    probe::until("guard restored both outputs", || {
        ids.iter()
            .enumerate()
            .all(|(i, &id)| displays[i / 2].contains(id as HWND))
    })?;
    let mut outputs = start()?;
    if outputs.screens[0].desk.current != 1
        || outputs.screens[1].desk.current != 0
        || outputs.screens.iter().enumerate().any(|(i, m)| {
            m.desk.counts()[..2] != [1, 1]
                || m.desk.focused() != Some(ids[i * 2 + m.desk.current])
                || root.path().join(&m.display.id).exists()
        })
    {
        return Err("display restart changed layout".into());
    }
    println!("PASS separate display checkpoints and selected workspaces");
    for m in &mut outputs.screens {
        m.config.bar_floating = true;
        m.config.bar_margin = 8;
    }
    outputs.discover(ids.clone())?;
    for m in &mut outputs.screens {
        m.shell_layout();
        let [x, y, width, ..] = m.display.work;
        let expected = [x + 8, y + 8, width - 16, bar::height(m.display.dpi)];
        if m.bar.as_ref().and_then(bar::Bar::probe_bounds) != Some((expected, m.display.dpi as u32))
            || m.area()[1] != expected[1] + expected[3]
        {
            return Err(format!(
                "floating bar on {}: expected {expected:?}",
                m.display.id
            ));
        }
    }
    println!("PASS floating bars honor physical margins at each DPI");
    outputs.rescan(vec![displays[0].clone()]);
    outputs.discover(ids.clone())?;
    let first = &mut outputs.screens[0];
    if first.clients.len() != ids.len() || first.life.identity.len() != ids.len() {
        return Err("lost client after output removal".into());
    }
    first.shell_layout();
    if first
        .bar
        .as_ref()
        .and_then(bar::Bar::probe_bounds)
        .is_none()
    {
        return Err("primary bar lost on removal".into());
    }
    println!("PASS simulated removal keeps clients and primary bar");
    Ok(())
}
