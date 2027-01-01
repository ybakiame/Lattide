//! A disposable instance with sample data only. Editing never dispatches actions.
use super::*;
use crate::popup::custom::visual::Pictures;
use lattide_config::WidgetValues;
use lattide_desktop_shell::widget::tsx::Draft;
use lattide_desktop_shell::widget::{
    Data,
    tsx::{Diagnostic, Frame, Runtime, filtered},
};
use std::time::{Duration, Instant};

#[derive(Clone, Copy)]
pub(crate) struct Preview {
    pub runtime: Stored<Runtime>,
    pub frame: Signal<Option<Frame>>,
    pub error: Signal<Option<Diagnostic>>,
    pub running: Signal<bool>,
    pub busy: Signal<bool>,
    pub log: Signal<String>,
    pub surface: Signal<usize>,
    pub restart: Signal<usize>,
    sample: Stored<Data>,
    pictures: Signal<Pictures>,
    pub validated: Signal<Option<ExtensionRef>>,
}
impl Preview {
    pub fn new(
        project: impl Fn() -> ExtensionRef + 'static,
        name: String,
        settings: impl Fn() -> WidgetValues + 'static,
    ) -> Self {
        Self::draft(project, name, settings, None)
    }
    pub fn draft(
        project: impl Fn() -> ExtensionRef + 'static,
        name: String,
        settings: impl Fn() -> WidgetValues + 'static,
        files: Option<Signal<Files>>,
    ) -> Self {
        // A draft can change without changing the source. Keep the live VM and
        // its state while the runtime refreshes views with new sample settings.
        let project = computed(project);
        let next_pictures = stored(None::<Pictures>);
        let this = Self {
            pictures: signal(Pictures::default()),
            validated: signal(None),
            runtime: stored(Runtime::default()),
            sample: stored(Data::sample(&name)),
            frame: signal(None),
            error: signal(None),
            running: signal(false),
            busy: signal(true),
            log: signal(String::new()),
            surface: signal(0),
            restart: signal(0),
        };
        effect(move || {
            let values = settings();
            let panel = match this.surface.get() {
                1 => Some("popup".to_owned()),
                2 => Some("sidebar".to_owned()),
                _ => None,
            };
            this.sample.with(|data| {
                data.settings = values;
                data.panel = panel;
            });
        });
        let pending = stored(None);
        effect(move || {
            let p = project.get();
            if let Some(f) = files {
                f.with(|_| ());
            }
            this.validated.set(None);
            let run = this.running.get();
            this.restart.get();
            if !run {
                this.runtime.replace(Runtime::default());
                this.frame.set(None);
                this.pictures.set(Pictures::default());
            }
            this.error.set(None);
            this.busy.set(true);
            pending.replace(Some((Instant::now(), p, run)));
        });
        let settings = use_context::<crate::SettingsHistory>();
        set_interval(Duration::from_millis(75), move || {
            if settings.is_some_and(|s| {
                s.0.with_untracked(|h| h.current() != crate::pages::Page::Bar)
            }) {
                return;
            }
            if pending.with(|v| {
                v.as_ref()
                    .is_some_and(|(t, _, _)| t.elapsed() < Duration::from_millis(300))
            }) {
                return;
            }
            if let Some((_, p, run)) = pending.replace(None) {
                let valid = match files {
                    Some(f) => f.with_untracked(reference).and_then(|r| r.validate()),
                    None => p.validate(),
                };
                let prepared = valid.and_then(|_| prepare(files, &p, run));
                let (draft, pictures) = match prepared {
                    Ok(pair) => pair,
                    Err(error) => {
                        let diagnostic = Diagnostic {
                            error,
                            file: "manifest.toml".into(),
                            line: 1,
                            column: 1,
                        };
                        this.runtime.with(|r| {
                            *r = Runtime::default();
                            r.error = Some(diagnostic.clone());
                            r.frame = this.frame.get_untracked();
                        });
                        this.error.set(Some(diagnostic));
                        this.busy.set(false);
                        return;
                    }
                };
                next_pictures.replace(pictures);
                this.runtime
                    .with(|r| r.load_draft(&p, &this.sample.get(), !run, draft));
                this.log.set(
                    if run {
                        "正在构建预览…"
                    } else {
                        "正在检查语法…"
                    }
                    .into(),
                );
            }
            this.runtime.with(|r| {
                let _ = r.poll(&this.sample.get());
                if !r.pending() && this.busy.get_untracked() {
                    this.busy.set(false);
                    if r.error.is_none() {
                        this.validated.set(Some(project.get_untracked()));
                        if let Some(cache) = next_pictures.replace(None) {
                            this.pictures.set(cache)
                        }
                    }
                    this.log.set(
                        if r.error.is_some() {
                            "检查失败"
                        } else if r.frame.is_some() {
                            "已刷新 · 模拟数据"
                        } else {
                            "语法检查通过"
                        }
                        .into(),
                    );
                }
                if this.error.with_untracked(|v| v != &r.error) {
                    this.error.set(r.error.clone());
                }
                if this.frame.with_untracked(|v| v != &r.frame) {
                    this.frame.set(r.frame.clone());
                }
            });
        });
        this
    }
    pub fn ready(self) -> bool {
        !self.busy.get()
            && self.error.get().is_none()
            && self.running.get()
            && self.frame.with(Option::is_some)
    }
    fn event(self, ev: &str, surface: usize, n: u16) {
        if !self.ready() {
            return;
        }
        self.runtime.with(|r| {
            r.event(
                &self.sample.get(),
                ev,
                ["bar", "popup", "sidebar"][surface],
                n,
                false,
            )
        });
        if ev == "button" && n > 255 {
            self.frame.with_untracked(|frame| {
                if let Some((node, value)) = frame
                    .as_ref()
                    .and_then(|f| f.slider_change(["bar", "popup", "sidebar"][surface], n))
                {
                    self.log.set(format!(
                        "{} · {} {}% · 仅模拟",
                        ["顶栏", "弹窗", "侧栏"][surface],
                        node.text,
                        value
                    ));
                }
            });
            return;
        }
        self.log.set(format!(
            "{} · {ev}{} · 仅模拟",
            ["顶栏", "弹窗", "侧栏"][surface],
            if n > 0 {
                format!(" #{n}")
            } else {
                String::new()
            }
        ));
    }
    pub fn toggle(self) -> impl IntoElement {
        dynamic(move || {
            if self.running.get() {
                tool("tsx-stop", "停止预览", move || self.running.set(false)).into_element()
            } else {
                tool("tsx-run", "隔离预览", move || self.running.set(true)).into_element()
            }
        })
    }
    pub fn status(self) -> impl IntoElement {
        text(move || {
            if let Some(d) = self.error.get() {
                let at = match d.file.as_str() {
                    "" => String::new(),
                    "bar" => "顶栏 · ".into(),
                    "popup" => "弹窗 · ".into(),
                    "sidebar" => "侧栏 · ".into(),
                    file => format!("{file}  {}:{}  ", d.line, d.column),
                };
                format!("{at}{}", d.error)
            } else {
                let log = self.log.get();
                let panel = self.frame.with(|frame| {
                    let names = frame.as_ref()?.panels;
                    match self.surface.get() {
                        1 => names.popup,
                        2 => names.sidebar,
                        _ => None,
                    }
                });
                if let Some(panel) = panel {
                    use lattide_config::widget_data::PanelAnchor;
                    let edge = match panel.anchor {
                        PanelAnchor::Start => "左对齐",
                        PanelAnchor::Center => "居中",
                        PanelAnchor::End => "右对齐",
                    };
                    format!("{log} · {} · {edge}", panel.id.as_str())
                } else {
                    log
                }
            }
        })
        .test_id("tsx-log")
        .text_size(scaled_text(13.5))
        .text_color(move || {
            if self.error.get().is_some() {
                palette().error
            } else {
                palette().muted
            }
        })
    }
    pub fn views(self, p: impl Fn() -> ExtensionRef + Copy + 'static) -> impl IntoElement {
        view()
            .gap_3()
            .child(view().items_start().child(self.surfaces()))
            .child(self.canvas(p))
    }
    pub(super) fn surfaces(self) -> impl IntoElement {
        let tab = move |id, label, n| {
            option_button(
                palette,
                id,
                label,
                move || self.surface.get() == n,
                move || self.surface.set(n),
            )
        };
        option_group(palette)
            .child(tab("tsx-show-bar", "顶栏", 0))
            .child(tab("tsx-show-popup", "弹窗", 1))
            .child(tab("tsx-show-sidebar", "侧栏", 2))
    }
    pub(super) fn canvas(self, p: impl Fn() -> ExtensionRef + Copy + 'static) -> impl IntoElement {
        let selected = computed(move || {
            let n = self.surface.get();
            self.frame.with(|frame| {
                frame.as_ref().map(|frame| {
                    if n == 2 && !frame.sidebar.is_empty() {
                        2
                    } else if n > 0 && !frame.popup.is_empty() {
                        1
                    } else if n > 0 && !frame.sidebar.is_empty() {
                        2
                    } else {
                        0
                    }
                })
            })
        });
        view()
            .gap_3()
            .child(
                view()
                    .p_3()
                    .rounded_lg()
                    .border_1()
                    .border_color(move || palette().hairline)
                    .bg(move || palette().panel)
                    .child(dynamic(move || {
                        if let Some(surface) = selected.get() {
                            provide_context(self.pictures);
                            let nodes = move || {
                                self.frame.with(|frame| {
                                    frame
                                        .as_ref()
                                        .map(|f| match surface {
                                            1 => f.popup.clone(),
                                            2 => f.sidebar.clone(),
                                            _ => f.bar.clone(),
                                        })
                                        .unwrap_or_default()
                                })
                            };
                            let sample = filtered(&p(), &self.sample.get());
                            let percent = sample.percent;
                            provide_context(crate::popup::custom::records::Source::Sample(
                                sample.services.clone(),
                            ));
                            return untracked(|| {
                                crate::popup::custom::project(
                                    nodes,
                                    percent,
                                    sample.player.is_some(),
                                    move |i| self.event("button", surface, i),
                                )
                            });
                        }
                        hint(if self.running.get() {
                            "等待组件首帧"
                        } else {
                            "预览会在独立进程中运行代码，使用模拟数据。请先确认来源可信。"
                        })
                        .into_element()
                    })),
            )
            .child(when(
                move || self.running.get(),
                move || {
                    view().flex_row().gap_1().children(
                        [
                            ("tsx-click", "单击", "click"),
                            ("tsx-right", "右键", "right"),
                            ("tsx-middle", "中键", "middle"),
                            ("tsx-scroll-up", "上滚", "scroll_up"),
                            ("tsx-scroll-down", "下滚", "scroll_down"),
                        ]
                        .map(|(id, label, event)| {
                            ::ui::button::surface_button(palette)
                                .test_id(id)
                                .spoken(move || format!("模拟{label}").into())
                                .flex_1()
                                .height(34.)
                                .padding(0., 0.)
                                .child(
                                    view().flex_1().items_center().child(
                                        text(label)
                                            .text_size(scaled_text(13.))
                                            .text_color(move || palette().text),
                                    ),
                                )
                                .on_press(move || self.event(event, 0, 0))
                        }),
                    )
                },
            ))
    }
}

fn prepare(
    files: Option<Signal<Files>>,
    p: &ExtensionRef,
    run: bool,
) -> Result<(Option<Draft>, Option<Pictures>), String> {
    let Some(files) = files else {
        return Ok((
            None,
            run.then(|| Pictures::installed(p).unwrap_or_default()),
        ));
    };
    let has_images =
        files.with_untracked(|files| files.keys().any(|k| lattide_ext::assets::is_image(k)));
    if !has_images {
        return Ok((
            Some(Draft::Sources(files.with_untracked(|files| {
                serde_json::to_string(files).unwrap()
            }))),
            Some(Pictures::default()),
        ));
    }
    let project = Project::from_files(files.get_untracked()).map_err(|e| format!("{e:#}"))?;
    let folder = tempfile::tempdir().map_err(|e| e.to_string())?;
    project.write_to(folder.path()).map_err(|e| e.to_string())?;
    Ok((
        Some(Draft::Folder(folder)),
        run.then(|| Pictures::from_project(&project)),
    ))
}
