use super::*;
use crate::widget::state::{Saved, Store, Suspended};
use crate::widget::{Data, Gesture, PanelData, PanelMode, tsx};
use lattide_config::WidgetPermission as Permission;
use lattide_config::{CustomWidget, WidgetAction, WidgetId};
use lattide_widget_runtime::{Failure, Output, Worker};
use std::collections::BTreeMap;

#[derive(Default)]
pub(super) struct Instances(pub BTreeMap<WidgetId, Instance>);

#[derive(Default)]
pub(super) struct Instance {
    pub data: Data,
    input: Data,
    grant: Option<(String, Option<BuildSource>)>,
    worker: Option<Worker>,
    result: Output,
    failure: Option<Failure>,
    tick: Option<Instant>,
    toggled: bool,
    tsx: tsx::Runtime,
    services: Option<crate::services::Client>,
    ticket: Option<crate::media::Ticket>,
    media_scope: Option<std::sync::Arc<()>>,
    tsx_grant: Option<BuildSource>,
    compiled: bool,
}

impl Suspended {
    fn capture(&mut self, id: WidgetId, instance: &mut Instance) {
        if let Some((project, state)) = instance.tsx.take_checkpoint() {
            self.0.insert(
                id,
                Saved {
                    project,
                    state,
                    grant: instance.tsx_grant,
                    toggled: instance.toggled,
                },
            );
        }
    }
}

impl Store {
    pub fn sync(&mut self, config: &Config, bar: Option<&Bar>) {
        self.update(config, |records| {
            let Some(bar) = bar else { return };
            for (&id, instance) in &bar.instances.0 {
                if let Some((project, state)) = instance.tsx.checkpoint()
                    && project.permissions.contains(&Permission::Storage)
                {
                    records.0.insert(
                        id,
                        Saved {
                            project: project.clone(),
                            state: state.clone(),
                            grant: instance.tsx_grant,
                            toggled: instance.toggled,
                        },
                    );
                }
            }
        });
    }
}

impl Bar {
    pub fn suspend(&mut self) -> Suspended {
        for (id, mut instance) in std::mem::take(&mut self.instances.0) {
            self.suspended.capture(id, &mut instance);
        }
        std::mem::take(&mut self.suspended)
    }
    pub fn resume(&mut self, saved: Suspended) {
        self.suspended = saved;
    }
}

impl Instance {
    fn button_token(&self, pinned: bool) -> usize {
        self.tsx
            .frame
            .as_ref()
            .map_or(0, |frame| frame.button_token(pinned))
    }

    pub(super) fn panel_anchor(
        &self,
        sidebar: bool,
    ) -> Option<lattide_config::widget_data::PanelAnchor> {
        let names = self.tsx.frame.as_ref()?.panels;
        Some(
            if sidebar {
                names.sidebar?
            } else {
                names.popup?
            }
            .anchor,
        )
    }

    pub(super) fn hover_enabled(&self, w: &CustomWidget) -> bool {
        w.script_enabled
            && w.on_click == WidgetAction::Popup
            && w.extension
                .as_ref()
                .is_some_and(|p| p.hover_popup && self.tsx.matches(p))
            && self.tsx.frame.as_ref().is_some_and(|f| !f.popup.is_empty())
    }

    pub(super) fn panel_data(
        &self,
        mode: PanelMode,
        read_cover: impl FnOnce(u64) -> Option<crate::widget::cover::Cover>,
    ) -> Option<PanelData> {
        let pinned = mode == PanelMode::Sidebar;
        if self.compiled {
            let frame = self.tsx.frame.as_ref()?;
            Some(PanelData {
                mode,
                reuse_cover: false,
                mount_token: frame.mount_token(pinned),
                cover: frame
                    .cover_generation(pinned, &self.data)
                    .and_then(read_cover),
                button_token: self.button_token(pinned),
                data: Data {
                    percent: self.data.percent,
                    ..Default::default()
                },
                nodes: Some(frame.panel_snapshot(pinned, &self.data)),
            })
        } else {
            Some(PanelData {
                mode,
                reuse_cover: false,
                cover: None,
                mount_token: 0,
                button_token: self.button_token(pinned),
                data: self.data.clone(),
                nodes: None,
            })
        }
    }
    fn submit(&mut self, event: &str, button: u16, allow_action: bool) {
        if let Some(worker) = &self.worker {
            self.input.event = event.into();
            self.input.button = button;
            if let Ok(payload) = serde_json::to_string(&self.input) {
                worker.submit(payload, allow_action);
            }
        }
    }
    fn render(
        &mut self,
        w: &CustomWidget,
        input: Data,
        grant: Option<BuildSource>,
        enabled: bool,
        wake: &tsx::Wake,
        state: &BarState,
    ) {
        self.compiled = w.extension.is_some();
        if !enabled
            || !w.script_enabled
            || self.tsx_grant != grant
            || w.extension.as_ref().is_none_or(|p| !self.tsx.matches(p))
        {
            self.services = None;
            self.ticket = None;
            self.media_scope = None;
        }
        if let Some(p) = &w.extension {
            self.worker = None;
            self.grant = None;
            self.result = Output::default();
            self.input = input;
            self.input.state = self.toggled;
            if enabled
                && w.script_enabled
                && crate::services::Domain::ALL
                    .iter()
                    .any(|d| p.permissions.contains(&d.permission()))
            {
                let client = self.services.get_or_insert_with(|| {
                    crate::services::Client::new(
                        crate::services::Domain::ALL
                            .into_iter()
                            .filter(|d| p.permissions.contains(&d.permission())),
                    )
                });
                self.input.services = client.snapshots();
                self.input.service_result = client.result();
            }
            self.input.media_result = self.ticket.as_mut().and_then(crate::media::Ticket::poll);
            self.data = tsx::filtered(p, &self.input);
            if !enabled || !w.script_enabled {
                self.tsx = tsx::Runtime::default();
                self.data.script = "未启用".into();
                return;
            }
            if self.tsx_grant != grant {
                self.tsx_grant = grant;
                self.tsx = tsx::Runtime::default();
            }
            if !self.tsx.matches(p) {
                self.tsx.set_wake(wake.clone());
                self.tsx.load(p, &self.input, false)
            }
            for action in self.tsx.poll(&self.input) {
                match action {
                    tsx::Request::Desktop(WidgetAction::None) => {}
                    tsx::Request::Desktop(a) => state.enqueue(Action::Requested(w.id, a)),
                    tsx::Request::Service(command) => {
                        if command.allowed(&p.permissions)
                            && let Some(client) = &mut self.services
                        {
                            client.request(command)
                        }
                    }
                    tsx::Request::Media(generation, command) => {
                        if p.permissions.contains(&Permission::Media)
                            && p.permissions.contains(&Permission::MediaControl)
                            && (!matches!(command, crate::media::Action::Volume(_))
                                || p.permissions.contains(&Permission::MediaVolume))
                        {
                            let scope = self.media_scope.get_or_insert_with(Default::default);
                            self.ticket = Some(state.control(generation, command, scope));
                        }
                    }
                }
            }
            if self.tsx.error.is_some() {
                self.data.script = "组件错误".into();
            }
            return;
        }
        self.tsx = tsx::Runtime::default();
        let scripted = enabled && w.script_enabled && !w.script.is_empty();
        if self.grant.as_ref().map(|(body, s)| (body.as_str(), *s))
            != scripted.then_some((w.script.as_str(), grant))
        {
            self.worker = None;
            self.grant = scripted.then(|| (w.script.clone(), grant));
            self.tick = None;
            self.result = Output::default();
            self.failure = None;
            if scripted {
                self.worker = Worker::start(w.script.clone()).ok();
                if self.worker.is_none() {
                    self.failure = Some(Failure::Stopped);
                }
            }
        }
        self.input = input;
        self.input.state = self.toggled;
        while let Some(response) = self.worker.as_ref().and_then(Worker::poll) {
            match response {
                Ok(mut out) => {
                    if let Some(key) = out.action.take()
                        && let Ok(action) = WidgetAction::parse(&key)
                        && action != WidgetAction::None
                    {
                        state.enqueue(Action::Requested(w.id, action));
                    }
                    self.result = out;
                }
                Err(reason) => {
                    self.failure = Some(reason);
                    self.worker = None;
                    self.result = Output::default();
                    break;
                }
            }
        }
        if self.worker.is_some()
            && self
                .tick
                .is_none_or(|t| t.elapsed() >= Duration::from_millis(500))
        {
            self.submit(if self.tick.is_some() { "tick" } else { "init" }, 0, false);
            self.tick = Some(Instant::now());
        }
        self.data = self.input.clone();
        if !scripted && !w.script.is_empty() {
            self.data.script = "脚本未启用".into();
        } else if let Some(error) = self.failure {
            self.data.script = match error {
                Failure::Timeout => "脚本超时",
                Failure::Syntax => "语法错误",
                Failure::Script => "脚本错误",
                Failure::Invalid => "返回值无效",
                Failure::Stopped => "脚本断开",
            }
            .into();
        } else if let Some(s) = &self.result.text {
            self.data.script = s.clone();
        }
        if let Some(s) = &self.result.detail {
            self.data.detail = s.clone();
        }
        if let Some(n) = self.result.percent {
            self.data.percent = Some(n);
        }
    }
}

impl Bar {
    pub fn feed_status(&self) -> Vec<(BuildSource, Diagnostics)> {
        self.feeds.diagnostics()
    }
    pub fn resolve_action(
        &mut self,
        action: Action,
        config: &Config,
        current: usize,
    ) -> Option<Action> {
        let (id, gesture) = match action {
            Action::Custom(id, g) => (id, g),
            Action::PanelButton(generation, 0, _) => {
                self.repin(generation);
                return None;
            }
            Action::PanelButton(generation, n, _) => {
                (self.custom_owner(generation)?, Gesture::Button(n))
            }
            Action::Requested(id, _) => (id, Gesture::Click),
            other => return Some(other),
        };
        let w = config.custom(id)?;
        if !self.shown(&Widget::Custom(id)) {
            return None;
        }
        let pinned = match action {
            Action::PanelButton(g, _, _) => self.button_surface(g)?,
            _ => false,
        };
        let instance = self.instances.0.get_mut(&id)?;
        if let Action::PanelButton(_, _, token) = action
            && token != instance.button_token(pinned)
        {
            return None;
        }
        let binding = if let Some(project) = &w.extension {
            if !config.external_enabled
                || !w.script_enabled
                || !instance.tsx.matches(project)
                || instance.tsx.frame.is_none()
            {
                return None;
            }
            let actions = project.permissions.contains(&Permission::Actions);
            if let Action::Requested(_, a) = action {
                if !actions {
                    return None;
                }
                a
            } else {
                let mut surface = "bar";
                let mut button = 0;
                let a = if let Gesture::Button(n) = gesture {
                    button = n;
                    if let Action::PanelButton(..) = action {
                        let f = instance.tsx.frame.as_ref()?;
                        surface = if pinned && !f.sidebar.is_empty() {
                            "sidebar"
                        } else if !f.popup.is_empty() {
                            "popup"
                        } else if !f.sidebar.is_empty() {
                            "sidebar"
                        } else {
                            "bar"
                        };
                    }
                    WidgetAction::None
                } else {
                    gesture.binding(w)?
                };
                if a == WidgetAction::None
                    && matches!(gesture, Gesture::ScrollUp | Gesture::ScrollDown)
                    && let Some(output) = instance.tsx.wheel_output(&instance.input)
                    && let Some(client) = &mut instance.services
                {
                    let step = builtin::volume_step(config);
                    client.step_output(
                        output,
                        if gesture == Gesture::ScrollUp {
                            step
                        } else {
                            -step
                        },
                    );
                    return None;
                }
                instance.tsx.event(
                    &instance.input,
                    gesture.name(),
                    surface,
                    button,
                    a == WidgetAction::None,
                );
                if !actions
                    && !matches!(
                        a,
                        WidgetAction::Popup
                            | WidgetAction::Sidebar
                            | WidgetAction::Toggle
                            | WidgetAction::None
                    )
                {
                    return None;
                }
                a
            }
        } else if let Action::Requested(_, a) = action {
            if !config.external_enabled
                || !w.script_enabled
                || instance.grant.as_ref()?.0 != w.script
                || instance.grant.as_ref()?.1 != w.source.filter(|s| config.source_enabled(*s))
            {
                return None;
            }
            a
        } else {
            let a = gesture.binding(w)?;
            let button = if let Gesture::Button(n) = gesture {
                n
            } else {
                0
            };
            instance.submit(gesture.name(), button, a == WidgetAction::None);
            a
        };
        use crate::switcher::Panel;
        match binding {
            WidgetAction::Popup | WidgetAction::Sidebar => Some(Action::Open(Panel::Custom(
                id,
                binding == WidgetAction::Sidebar,
            ))),
            WidgetAction::Toggle => {
                instance.toggled = !instance.toggled;
                None
            }
            other => {
                let count = self
                    .state
                    .read(|m| config.workspace_count(current, &m.counts));
                crate::widget::command(other, current, count).map(Action::Dispatch)
            }
        }
    }
    pub(super) fn update_custom(
        &mut self,
        config: &Config,
        m: &mut Model,
        time: SYSTEMTIME,
        hidden: &[Widget],
        layout: &lattide_control::Layout,
        (area, dpi): ([i32; 4], i32),
    ) {
        let mut active = Vec::new();
        for widget in m
            .slots
            .iter()
            .map(|s| s.widget)
            .chain(hidden.iter().copied())
        {
            if let Widget::Custom(id) = widget
                && let Some(widget) = config.custom(id)
            {
                active.push(widget);
            }
        }
        self.instances.0.retain(|id, instance| {
            let keep = active.iter().any(|w| w.id == *id);
            if !keep {
                self.suspended.capture(*id, instance);
            }
            keep
        });
        self.suspended.retain(config);
        self.feeds.update(
            config,
            active
                .iter()
                .filter(|w| {
                    w.extension.as_ref().is_none_or(|p| {
                        w.script_enabled && p.permissions.contains(&Permission::Feed)
                    })
                })
                .filter_map(|w| w.source),
        );
        let mut desktop = None;
        for w in active {
            let sample = self.feeds.get(w.source);
            let slot = m
                .slots
                .iter()
                .find(|slot| slot.widget == Widget::Custom(w.id));
            let inset = margin(config);
            let anchor = slot.map_or([0, 0], |s| [s.left + inset, s.right + inset]);
            let data = Data {
                screen: crate::switcher::screen_info(
                    area,
                    dpi,
                    anchor,
                    height(dpi) + inset,
                    w.id,
                    config.panels,
                ),
                name: w.name.clone(),
                panel: self.visible_panel(w.id),
                settings: w.resolved_settings(),
                desktop: w
                    .extension
                    .as_ref()
                    .filter(|p| {
                        config.external_enabled
                            && w.script_enabled
                            && p.permissions.contains(&Permission::Desktop)
                    })
                    .map(|_| {
                        desktop
                            .get_or_insert_with(|| crate::widget::desktop_info(layout, config))
                            .clone()
                    }),
                workspace: m.current + 1,
                windows: m.counts[m.current],
                value: sample.value,
                detail: sample.detail,
                status: sample.status.key().into(),
                percent: sample.percent,
                clock: m.clock.clone(),
                time: format!("{}:{:02}", m.clock, time.wSecond),
                date: format!("{:04}-{:02}-{:02}", time.wYear, time.wMonth, time.wDay),
                samples: if config.external_enabled
                    && w.script_enabled
                    && w.extension
                        .as_ref()
                        .is_some_and(|p| p.permissions.contains(&Permission::System))
                {
                    self.meter.history.samples().to_vec()
                } else {
                    vec![]
                },
                cpu: m.cpu.clone(),
                memory: m.memory.clone(),
                volume: m.volume.clone(),
                title: m.title.chars().take(300).collect(),
                player: w
                    .extension
                    .as_ref()
                    .filter(|p| {
                        config.external_enabled
                            && w.script_enabled
                            && p.permissions.contains(&Permission::Media)
                    })
                    .and(m.track.as_ref())
                    .map(Track::snapshot),
                media: m
                    .track
                    .as_ref()
                    .map(|t| t.label.chars().take(256).collect())
                    .unwrap_or_default(),
                build: m.build.status.key().into(),
                ..Data::default()
            };
            let instance = self.instances.0.entry(w.id).or_default();
            if let Some(saved) = self.suspended.0.remove(&w.id) {
                instance.tsx_grant = saved.grant;
                instance.toggled = saved.toggled;
                instance.tsx.restore(saved.state);
            }
            instance.render(
                w,
                data,
                w.source.filter(|s| config.source_enabled(*s)),
                config.external_enabled,
                &self.wake,
                &self.state,
            );
            let label = if w.extension.is_some() {
                if let Some(frame) = instance.tsx.frame.as_ref() {
                    m.compiled.insert(
                        w.id,
                        super::spans::BarView::new(&frame.bar, instance.data.percent),
                    );
                }
                format!("{} {}", w.name, instance.data.script)
            } else {
                instance.data.format(&w.label)
            };
            m.custom.insert(w.id, label);
        }
        self.refresh_custom_panels(config);
    }
    pub(super) fn style_custom(&self, slots: &mut [Slot]) {
        let color = |s: &str| u32::from_str_radix(s.strip_prefix('#')?, 16).ok();
        for slot in slots {
            if let Widget::Custom(id) = slot.widget
                && let Some(instance) = self.instances.0.get(&id)
            {
                let out = &instance.result;
                if let Some(rgb) = out.foreground.as_deref().and_then(color) {
                    slot.skin.foreground = Some(rgb);
                }
                if let Some(rgb) = out.background.as_deref().and_then(color) {
                    slot.skin.background = Some(rgb);
                }
            }
        }
    }
    pub(super) fn shown(&self, w: &Widget) -> bool {
        !matches!(w,Widget::Custom(id) if self.instances.0.get(id).is_some_and(|i|i.result.visible==Some(false)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn suspended_state_is_scoped_to_placement_project_and_grant() {
        let mut config = Config::parse(lattide_config::DEFAULT).unwrap();
        config.external_enabled = true;
        config.bar = true;
        let project = lattide_config::ExtensionRef {
            id: "org.lattide.now-playing".into(),
            version: "0.2.1".into(),
            revision: "a".repeat(64),
            hover_popup: false,
            permissions: vec![Permission::Media],
        };
        let id = config
            .add_extension(project.clone(), "听见".into(), vec![])
            .unwrap();
        config.custom_mut(id).unwrap().script_enabled = true;
        config.place_widget(Widget::Custom(id), Some(lattide_config::Zone::Right), 0);
        let retained = |config: &Config| {
            let mut suspended = Suspended::default();
            suspended.0.insert(
                id,
                Saved {
                    project: project.clone(),
                    grant: None,
                    state: Default::default(),
                    toggled: false,
                },
            );
            suspended.retain(config);
            suspended.0.contains_key(&id)
        };
        assert!(retained(&config));
        config.external_enabled = false;
        assert!(!retained(&config));
        config.external_enabled = true;
        config.custom_mut(id).unwrap().script_enabled = false;
        assert!(!retained(&config));
        config.custom_mut(id).unwrap().script_enabled = true;
        config
            .custom_mut(id)
            .unwrap()
            .extension
            .as_mut()
            .unwrap()
            .revision = "b".repeat(64);
        assert!(!retained(&config));
        config.custom_mut(id).unwrap().extension = Some(project.clone());
        config.place_widget(Widget::Custom(id), None, 0);
        assert!(!retained(&config));
    }
}
