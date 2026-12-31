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
            m.session = Some(session::Store::read(
                root.path().join(m.display.id.to_string()),
            ));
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
        verify_anchor(m)?;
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
    outputs.verify_overview(&ids)?;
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
                || root.path().join(m.display.id.to_string()).exists()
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
        verify_anchor(m)?;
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
    outputs.verify_fullscreen()?;
    let id = ids[1];
    outputs.verify_transfer(&ids)?;
    outputs.save();
    drop(outputs);
    probe::until("guard restored pre-transfer position", || {
        displays[0].contains(id as HWND)
    })?;
    let mut outputs = start()?;
    let dest = &mut outputs.screens[1];
    if !dest
        .life
        .away
        .get(&id)
        .is_some_and(|a| a.floating.is_some() && a.slot.workspace == 0)
    {
        return Err("moved float lost at restart".into());
    }
    dest.render(Instant::now(), true);
    probe::until("moved float after restart", || {
        displays[1].contains(id as HWND)
    })?;
    println!("PASS restart routes moved float by identity after native recovery");
    let token = dest.clients[&id].original.cookie;
    let saved = dest.desk.snapshot();
    outputs.rescan(vec![displays[0].clone()]);
    outputs.discover(ids.clone())?;
    let first = &mut outputs.screens[0];
    if first.clients.len() != ids.len() || first.life.identity.len() != ids.len() {
        return Err("lost client after output removal".into());
    }
    if outputs.navigate_display(lattide_control::DisplayAction::FocusNext, id) != Outcome::Unchanged
    {
        return Err("single display navigation".into());
    }
    if outputs.navigate_display(lattide_control::DisplayAction::Move(displays[1].id), id)
        != Outcome::Rejected
    {
        return Err("disconnected target must not fall back to another display".into());
    }
    println!("PASS named display focus and transfer, same and missing targets");
    let first = &mut outputs.screens[0];
    first.shell_layout();
    if first
        .bar
        .as_ref()
        .and_then(bar::Bar::probe_bounds)
        .is_none()
    {
        return Err("primary bar lost on removal".into());
    }
    if !first
        .life
        .away
        .get(&id)
        .is_some_and(|a| a.floating.is_some() && a.slot.workspace == 0)
        || saved.iter().any(|row| {
            !first
                .desk
                .snapshot()
                .iter()
                .any(|w| w.id == row.id && w.workspace == row.workspace)
        })
    {
        return Err("removal lost workspace or floating state".into());
    }
    first.desk.command(Workspace(0), false);
    first.render(Instant::now(), true);
    probe::until("float reachable on fallback", || {
        displays[0].contains(id as HWND)
    })?;
    println!("PASS simulated removal keeps clients and primary bar");
    // The actual secondary monitor is still present on this test desktop.
    // A count change must override the polling deadline before the next render.
    let now = Instant::now();
    outputs.scan_at = now + Duration::from_secs(30);
    if !outputs.scan_displays(now) || outputs.scan_displays(now) {
        return Err("did not immediately reconcile a monitor count change exactly once".into());
    }
    println!("PASS monitor count change bypasses periodic scan deadline");
    outputs.discover(ids.clone())?;
    let second = &mut outputs.screens[1];
    if second.clients.get(&id).map(|c| c.original.cookie) != Some(token)
        || second.desk.snapshot() != saved
        || second.desk.current != 0
        || second.bar.is_none()
        || !second.life.away.contains_key(&id)
    {
        return Err("output reconnect lost layout, bar or token".into());
    }
    second.render(Instant::now(), true);
    probe::until("float restored to reconnected output", || {
        displays[1].contains(id as HWND)
    })?;
    println!("PASS reconnected device reclaims its windows, slots, workspace and live guard");
    outputs.verify_reconfiguration(&displays, &ids)?;
    Ok(())
}

impl Outputs {
    fn verify_overview(&mut self, ids: &[usize]) -> Result<(), String> {
        let first = ids[1];
        let other = ids[3];
        let select_first = Operation::Activate(self.screens[0].clients[&first].original.cookie);
        let select_other = Operation::Activate(self.screens[1].clients[&other].original.cookie);
        self.active = 0;
        // A layout snapshot may outlive a window's current desktop membership.
        let identity = self.screens[1].life.identity.remove(&other).unwrap();
        let rejected = self.execute(select_other);
        self.screens[1].life.identity.insert(other, identity);
        if rejected != Outcome::Rejected || self.active != 0 {
            return Err("stale overview selection changed output".into());
        }
        unsafe {
            ShowWindowAsync(first as HWND, SW_SHOWMINNOACTIVE);
        }
        probe::until("minimize overview fixture", || unsafe {
            IsIconic(first as HWND) != 0
        })?;
        self.discover(ids.to_vec())?;
        if self.execute(select_first) == Outcome::Rejected
            || self.screens[0].pending_focus.is_none()
        {
            return Err("overview lost pending restore".into());
        }
        if self.execute(select_other) == Outcome::Rejected
            || self.active != 1
            || self.screens[0].pending_focus.is_some()
            || self.screens[1].desk.focused() != Some(other)
        {
            return Err("overview failed to supersede pending restore".into());
        }
        probe::until("overview on second screen", || {
            self.physical(other) == Some(1) && unsafe { IsIconic(first as HWND) == 0 }
        })?;
        self.discover(ids.to_vec())?;
        for index in [0, 2, 1, 3, 1, 2] {
            let id = ids[index];
            let output = index / 2;
            let cookie = self.screens[output].clients[&id].original.cookie;
            if self.execute(Operation::Activate(cookie)) == Outcome::Rejected
                || self.active != output
                || self.screens[output].desk.focused() != Some(id)
            {
                return Err("overview selected wrong window or display".into());
            }
            probe::until("overview workspace activation", || {
                self.physical(id) == Some(output)
            })?;
        }
        println!("PASS cross-display overview, stale selection and superseded restore");
        Ok(())
    }

    fn verify_transfer(&mut self, ids: &[usize]) -> Result<(), String> {
        use lattide_control::DisplayAction;
        let id = ids[1];
        let h = id as HWND;
        let token = self.screens[0].clients[&id].original.cookie;
        self.active = 0;
        let primary = self.screens[0].display.id;
        let secondary = self.screens[1].display.id;
        if self.navigate_display(DisplayAction::Move(primary), id) != Outcome::Unchanged {
            return Err("move to current display".into());
        }
        self.key(35);
        if self.active != 1 || self.screens[1].desk.focused() != Some(ids[2]) {
            return Err("next display focus".into());
        }
        self.navigate_display(DisplayAction::Focus(primary), ids[2]);
        if self.active != 0 || self.screens[0].desk.focused() != Some(id) {
            return Err("previous display focus".into());
        }
        self.screens[0].desk.set_focused_width(67);
        if self.navigate_display(DisplayAction::Move(secondary), id) != Outcome::Applied
            || self.screens[0].desk.current != 1
            || self.screens[1].desk.current != 0
            || self.screens[0].clients.contains_key(&id)
            || !self.screens[1]
                .desk
                .snapshot()
                .iter()
                .any(|r| r.id == id && r.focused && r.width == 67)
        {
            return Err("transfer to current workspace".into());
        }
        probe::until("tile on second screen", || self.physical(id) == Some(1))?;
        unsafe {
            ShowWindowAsync(h, SW_SHOWMINNOACTIVE);
        }
        probe::until("minimize after transfer", || unsafe { IsIconic(h) != 0 })?;
        self.discover(ids.to_vec())?;
        if self.transfer(1, 0, id, None) != Outcome::Rejected
            || !self.screens[1].life.away[&id].suspended
        {
            return Err("moved minimized window".into());
        }
        unsafe {
            ShowWindowAsync(h, SW_SHOWNOACTIVATE);
        }
        probe::until("restore after transfer", || unsafe { IsIconic(h) == 0 })?;
        self.discover(ids.to_vec())?;
        if !self.screens[1]
            .desk
            .group_window(id, ids[2], lattide_workspace::DropMode::Tabs)
            || self.transfer(1, 0, ids[2], None) != Outcome::Rejected
            || self.navigate_display(DisplayAction::MovePrevious, id) != Outcome::Applied
            || self.screens[1].desk.focused() != Some(ids[2])
            || self.screens[0].clients[&id].original.cookie != token
        {
            return Err("single tab transfer".into());
        }
        probe::until("tab back on first screen", || self.physical(id) == Some(0))?;
        println!(
            "PASS display navigation, independent workspaces, minimize and selected tab transfer"
        );
        let m = &mut self.screens[0];
        m.life
            .toggle(id, &mut m.desk, m.clients.get_mut(&id).unwrap());
        m.render(Instant::now(), true);
        let before = m.life.away[&id].floating.unwrap();
        let ratio = f64::from(self.screens[1].display.dpi) / f64::from(self.screens[0].display.dpi);
        let area = self.screens[1].area();
        if self.transfer(0, 1, id, None) != Outcome::Applied {
            return Err("float transfer".into());
        }
        let scaled = self.screens[1].life.away[&id].floating.unwrap();
        for i in 2..4 {
            if scaled[i] != ((f64::from(before[i]) * ratio).round() as i32).min(area[i]) {
                return Err("float scaling".into());
            }
        }
        probe::until("float on second screen", || self.physical(id) == Some(1))?;
        if self.transfer(1, 0, id, None) != Outcome::Applied {
            return Err("return floating window".into());
        }
        probe::until("float on first screen", || self.physical(id) == Some(0))?;
        // Send native moves between the manager's begin/end notifications;
        // do not synthesize any keyboard or mouse input on the live desktop.
        let [x, y, w, hgt] = self.screens[1].area();
        for cancel in [true, false] {
            self.handle_drag(id, true);
            if !position(h, [x + w / 4, y + hgt / 4, w / 2, hgt / 2]) {
                return Err(last());
            }
            probe::until("native drag to second display", || {
                self.physical(id) == Some(1)
            })?;
            if self.locate(id) != Some(0) {
                return Err("premature drag transfer".into());
            }
            if cancel {
                self.screens[0].desk.command(Workspace(0), false);
            }
            self.handle_drag(id, false);
            if cancel {
                if self.locate(id) != Some(0) {
                    return Err("stale drag transferred".into());
                }
                let src = &mut self.screens[0];
                src.render(Instant::now(), true);
                probe::until("cancelled float parked", || self.physical(id).is_none())?;
                let src = &mut self.screens[0];
                src.desk.command(Workspace(1), false);
                src.render(Instant::now(), true);
                probe::until("cancelled drag returned", || self.physical(id) == Some(0))?;
            }
        }
        self.discover(ids.to_vec())?;
        if self.locate(id) != Some(1)
            || self.screens[1].clients[&id].original.cookie != token
            || self.screens[0].drag.is_some()
        {
            return Err("drag release lost ownership".into());
        }
        let dest = &mut self.screens[1];
        dest.desk.command(Workspace(1), false);
        dest.render(Instant::now(), true);
        probe::until("moved float parked", || self.physical(id).is_none())?;
        if self.locate(id) != Some(1) {
            return Err("parked float lost owner".into());
        }
        let dest = &mut self.screens[1];
        dest.desk.command(Workspace(0), false);
        dest.render(Instant::now(), true);
        probe::until("moved float revealed", || self.physical(id) == Some(1))?;
        println!(
            "PASS floating moves across DPI, cancelled drag, drop, parking and recovery token"
        );
        Ok(())
    }
}

fn verify_anchor(m: &Manager) -> Result<(), String> {
    let bar = m.bar.as_ref().ok_or("missing bar")?;
    let ([x, y, w, h], dpi) = bar.probe_bounds().ok_or("hidden bar")?;
    let [left, top, ..] = m.display.bounds;
    let points = |pixels: i32| pixels as f32 * 96. / dpi as f32;
    for offset in [w / 4, 3 * w / 4] {
        let anchor = bar
            .probe_custom_anchor(offset)
            .ok_or("missing panel anchor")?;
        if (anchor.x - points(x - left + offset)).abs() > 0.01
            || (anchor.top - points(y - top + h)).abs() > 0.01
            || anchor.x < anchor.left
            || anchor.x > anchor.right
        {
            return Err(format!("misplaced panel at {dpi} DPI: {anchor:?}"));
        }
    }
    Ok(())
}

impl Outputs {
    fn verify_fullscreen(&mut self) -> Result<(), String> {
        // Supply the foreground identity to the normal bar policy without
        // activating any window on the user's input desktop.
        let fixture = probe::Fixture::spawn(1)?;
        let h = fixture.id().ok_or("missing fullscreen fixture")? as HWND;
        unsafe {
            SetWindowLongW(h, GWL_STYLE, (WS_VISIBLE | WS_POPUP) as i32);
        }
        for index in [1, 0] {
            let bounds = self.screens[index].display.bounds;
            if !position(h, bounds) {
                return Err(last());
            }
            probe::until("borderless fullscreen", || {
                rect(h) == Some(bounds) && fullscreen(h)
            })?;
            for (i, m) in self.screens.iter_mut().enumerate() {
                m.sync_bar(h)?;
                if m.bar.is_none() != (i == index) {
                    return Err("fullscreen affected the wrong display".into());
                }
                if i != index {
                    m.shell_layout();
                    verify_anchor(m)?;
                }
            }
        }
        drop(fixture);
        for m in &mut self.screens {
            m.sync_bar(null_mut())?;
            m.shell_layout();
            verify_anchor(m)?;
        }
        println!("PASS per-display fullscreen, bar restoration and custom popup anchors");
        Ok(())
    }

    fn verify_reconnect_sizes(
        &mut self,
        displays: &[Display],
        ids: &[usize],
        h: HWND,
    ) -> Result<(), String> {
        // Leave the fixture on its own display while the logical display list
        // changes. Windows can restore the native bounds before our scan.
        let flush = || {
            probe::until("flush fixture queue", || unsafe {
                SendMessageTimeoutW(h, WM_NULL, 0, 0, SMTO_ABORTIFHUNG, 100, null_mut()) != 0
            })
        };
        flush()?;
        let target = rect(h).ok_or("missing restored tile")?;
        let dpi = displays[1].dpi;
        let other = if dpi == 96 { 144 } else { 96 };
        for (fallback_dpi, resize, events) in [(other, false, 2), (dpi, false, 0), (other, true, 1)]
        {
            let mut fallback = displays[0].clone();
            fallback.dpi = fallback_dpi;
            self.rescan(vec![fallback]);
            self.rescan(displays.to_vec());
            self.discover(ids.to_vec())?;
            if resize {
                let mut shorter = target;
                shorter[3] -= 8;
                if !position(h, shorter) {
                    return Err(last());
                }
                probe::until("fixture needs ordinary resize", || rect(h) == Some(shorter))?;
                flush()?;
            }
            let sizes = w!("Lattide.ProbeSizes");
            if unsafe { SetPropW(h, sizes, 1usize as HANDLE) } == 0 {
                return Err(last());
            }
            let m = &mut self.screens[1];
            m.render(Instant::now(), true);
            probe::until("reconnect scale refresh", || unsafe {
                GetPropW(h, sizes) as usize == events + 1 && rect(h) == Some(target)
            })?;
            for _ in 0..3 {
                m.render(Instant::now(), true);
            }
            flush()?;
            if unsafe { RemovePropW(h, sizes) as usize } != events + 1 || rect(h) != Some(target) {
                return Err("repeated resize or changed geometry after reconnect".into());
            }
            println!(
                "PASS reconnect {fallback_dpi} -> {dpi} DPI, resize={resize}, {events} size events"
            );
        }
        Ok(())
    }

    fn verify_reconfiguration(
        &mut self,
        displays: &[Display],
        ids: &[usize],
    ) -> Result<(), String> {
        let float = ids[1];
        let tile = ids[2];
        let moved = ids[3];
        self.active = 1;
        let mut changed = displays.to_vec();
        changed[0].primary = false;
        changed[1].primary = true;
        changed.swap(0, 1);
        self.rescan(changed.clone());
        if self.active != 0
            || self.locate(float) != Some(0)
            || self.screens[0].display.config_path() != displays[1].config_path()
            || self.screens[1].display.config_path() != displays[0].config_path()
        {
            return Err("primary change reassigned state".into());
        }
        // Exercise a negative portrait work area without changing any OS
        // setting or actually positioning an HWND outside the test desktop.
        changed[0].dpi = 144;
        changed[0].bounds = [-1080, -360, 1080, 1920];
        changed[0].work = [-1080, -360, 1080, 1860];
        self.rescan(changed);
        let m = &self.screens[0];
        let r = m.life.away[&float].floating.ok_or("no mapped float")?;
        if session::fit_float(r, m.work_area(true)) != r || !m.life.away[&float].parked {
            return Err("float outside portrait area".into());
        }
        self.rescan(displays.to_vec());
        self.discover(ids.to_vec())?;
        if self.active != 1 || self.screens.iter().any(|m| m.bar.is_none()) {
            return Err("lost bar or active display after reflow".into());
        }
        self.screens[1].render(Instant::now(), true);
        probe::until("return after DPI change", || {
            displays[1].contains(float as HWND)
        })?;
        println!("PASS synthetic primary swap, negative portrait area, DPI and bar recreation");

        unsafe {
            ShowWindowAsync(tile as HWND, SW_SHOWMINNOACTIVE);
        }
        probe::until("minimize before removal", || unsafe {
            IsIconic(tile as HWND) != 0
        })?;
        self.discover(ids.to_vec())?;
        self.rescan(vec![displays[0].clone()]);
        self.discover(ids.to_vec())?;
        let first = &mut self.screens[0];
        if !first.life.away.get(&tile).is_some_and(|a| a.suspended) {
            return Err("lost minimized slot on removal".into());
        }
        first.desk.focus(moved);
        first.desk.command(Workspace(2), true);
        self.rescan(displays.to_vec());
        self.discover(ids.to_vec())?;
        if self.locate(moved) != Some(0)
            || self.locate(tile) != Some(1)
            || !self.screens[0]
                .desk
                .snapshot()
                .iter()
                .any(|w| w.id == moved && w.workspace == 2)
            || !self.screens[1]
                .life
                .away
                .get(&tile)
                .is_some_and(|a| a.suspended && a.slot.workspace == 0)
        {
            return Err("reconnect overwrote a manual move or a minimized slot".into());
        }
        unsafe {
            ShowWindowAsync(tile as HWND, SW_SHOWNOACTIVATE);
        }
        probe::until("restore after reconnect", || unsafe {
            IsIconic(tile as HWND) == 0
        })?;
        self.discover(ids.to_vec())?;
        self.screens[1].render(Instant::now(), true);
        probe::until("minimized tile after reconnect", || {
            displays[1].contains(tile as HWND)
        })?;
        if self.screens.iter().map(|m| m.clients.len()).sum::<usize>() != ids.len()
            || !self.removed.is_empty()
        {
            return Err("duplicate owner or stale output record".into());
        }
        println!("PASS repeated disconnect, manual workspace override and minimized restore");

        self.verify_reconnect_sizes(displays, ids, tile as HWND)?;

        let before = self.screens[1].life.away[&float].floating;
        let now = Instant::now();
        self.resume(now);
        if self.scan_at != now
            || self.screens.iter().any(|m| m.bar.is_some())
            || !self.screens[1].life.away[&float].parked
        {
            return Err("resume did not reset transient state".into());
        }
        self.discover(ids.to_vec())?;
        for m in &mut self.screens {
            m.render(Instant::now(), true);
            m.shell_layout();
        }
        if self.screens.iter().any(|m| m.bar.is_none())
            || self.screens[1].life.away[&float].floating != before
        {
            return Err("resume lost a bar or float".into());
        }
        println!("PASS synthetic wake refreshes topology and restores bars and floating bounds");
        Ok(())
    }
}
