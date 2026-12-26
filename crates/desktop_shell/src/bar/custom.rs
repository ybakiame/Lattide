use super::*;
use crate::widget::{Data, Gesture};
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
}

impl Instance {
    fn submit(&mut self, event: &str, button: u16, allow_action: bool) {
        if let Some(worker) = &self.worker {
            self.input.event = event.into();
            self.input.button = button;
            if let Ok(payload) = serde_json::to_string(&self.input) {
                worker.submit(payload, allow_action);
            }
        }
    }
    fn render(&mut self, w: &CustomWidget, input: Data, grant: Option<BuildSource>, enabled: bool) {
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
                        enqueue(Action::Requested(w.id, action));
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
            Action::PanelButton(generation, 0) => {
                self.repin(generation);
                return None;
            }
            Action::PanelButton(generation, n) => {
                (self.custom_owner(generation)?, Gesture::Button(n))
            }
            Action::Requested(id, _) => (id, Gesture::Click),
            other => return Some(other),
        };
        let w = config.custom(id)?;
        if !self.shown(&Widget::Custom(id)) {
            return None;
        }
        let instance = self.instances.0.get_mut(&id)?;
        let binding = if let Action::Requested(_, a) = action {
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
                let count = MODEL.with_borrow(|m| config.workspace_count(current, &m.counts));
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
        self.instances
            .0
            .retain(|id, _| active.iter().any(|w| w.id == *id));
        self.feeds
            .update(config, active.iter().filter_map(|w| w.source));
        for w in active {
            let sample = self.feeds.get(w.source);
            let data = Data {
                name: w.name.clone(),
                workspace: m.current + 1,
                windows: m.counts[m.current],
                value: sample.value,
                detail: sample.detail,
                status: sample.status.key().into(),
                percent: sample.percent,
                clock: m.clock.clone(),
                time: format!("{}:{:02}", m.clock, time.wSecond),
                date: format!("{:04}-{:02}-{:02}", time.wYear, time.wMonth, time.wDay),
                cpu: m.cpu.clone(),
                memory: m.memory.clone(),
                volume: m.volume.clone(),
                title: m.title.chars().take(300).collect(),
                media: m
                    .track
                    .as_ref()
                    .map(|t| t.label.chars().take(256).collect())
                    .unwrap_or_default(),
                build: m.build.status.key().into(),
                ..Data::default()
            };
            let instance = self.instances.0.entry(w.id).or_default();
            instance.render(
                w,
                data,
                w.source.filter(|s| config.source_enabled(*s)),
                config.external_enabled,
            );
            let label = instance.data.format(&w.label);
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
