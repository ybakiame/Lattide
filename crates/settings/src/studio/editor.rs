//! File navigation, extension-specific suggestions and Markdown modes.
use super::*;
use ::ui::{
    button::{ButtonVariant, button},
    code_editor::CodeEditorHandle,
    markdown::{MarkdownEditor, MarkdownLabels, check_markdown},
};
use nsh_core::keymap::{OverFocused, When};

#[derive(Clone, Copy, PartialEq, Eq)]
enum Mode {
    Source,
    Blocks,
    Read,
}

const BLOCK_ERROR: &str = "本次块编辑无法保存为 Markdown，请先撤销。";
const README: &str = "README.md";
const MANIFEST: &str = "manifest.toml";

impl Document {
    pub(super) fn files(self) -> impl IntoElement {
        let new_file = signal(String::new());
        let paths = computed(move || self.files.with(|f| f.keys().cloned().collect::<Vec<_>>()));
        let select = move |name: String, id: &'static str| {
            let active = name.clone();
            let label = name.rsplit('/').next().unwrap().to_owned();
            button(palette, label)
                .spoken(name.clone())
                .variant(ButtonVariant::Ghost)
                .full_width()
                .selected(move || self.file.get() == active)
                .test_id(id)
                .disabled(move || self.block_error.get())
                .on_press(move || self.file.set(name.clone()))
        };
        view()
            .gap_2()
            .child(select(ENTRY.into(), "studio-entry"))
            .child(select(MANIFEST.into(), "studio-manifest"))
            .child(select(README.into(), "studio-readme"))
            .child(dynamic(move || {
                let mut rows = Vec::new();
                let mut previous = Vec::<String>::new();
                for name in paths
                    .get()
                    .into_iter()
                    .filter(|n| ![ENTRY, MANIFEST, README].contains(&n.as_str()))
                {
                    let mut parents: Vec<_> = name.split('/').map(str::to_owned).collect();
                    parents.pop();
                    let shared = parents
                        .iter()
                        .zip(&previous)
                        .take_while(|(a, b)| a == b)
                        .count();
                    for (depth, part) in parents.iter().enumerate().skip(shared) {
                        rows.push(
                            view()
                                .pl(px(8. * depth as f32))
                                .child(hint(format!("{part}/")))
                                .into_element(),
                        );
                    }
                    rows.push(
                        view()
                            .pl(px(8. * parents.len() as f32))
                            .child(select(name, "studio-module"))
                            .into_element(),
                    );
                    previous = parents;
                }
                rows
            }))
            .child(
                view()
                    .pt_3()
                    .gap_2()
                    .child(heading("新建模块"))
                    .child(
                        ::ui::input::input(palette, "包内相对路径")
                            .test_id("studio-module-name")
                            .auto_correct(false)
                            .placeholder("parts/Clock.tsx")
                            .value(move || new_file.get())
                            .on_change(move |v| new_file.set(v.to_owned())),
                    )
                    .child(tool("studio-add-module", "添加文件", move || {
                        let name = new_file.get_untracked();
                        if let Err(e) = self.add_module(&name) {
                            self.message.set(e)
                        } else {
                            new_file.set(String::new());
                        }
                    }))
                    .child(hint("在入口用相对路径引用新文件，写明 .ts 或 .tsx 后缀。")),
            )
    }

    fn add_module(self, name: &str) -> Result<(), String> {
        self.check_block_edit()?;
        let path = lattide_ext::project::resolve(ENTRY, &format!("./{name}"))
            .map_err(|e| e.to_string())?;
        if path != name
            || self
                .files
                .with_untracked(|f| f.keys().any(|n| n.eq_ignore_ascii_case(name)))
        {
            return Err("请使用未占用的包内路径".into());
        }
        let body = if name.ends_with(".tsx") {
            "export default function Part({ ui: { Label } }: WidgetContext) {\n  return <Label>新组件</Label>\n}\n"
        } else {
            "export const value = 0\n"
        };
        self.change(name, body.into());
        self.file.set(path);
        Ok(())
    }

    pub(super) fn editor(self) -> impl IntoElement {
        let preview = self.preview;
        let mode = signal(Mode::Blocks);
        let risk = signal(false);
        let handle = CodeEditorHandle::default();
        let height = (window().height.0 - 256.).max(240.);
        let switch = move |next| {
            if self.check_block_edit().is_err() {
                return;
            }
            let blocked = next == Mode::Blocks
                && self.files.with_untracked(|files| {
                    files
                        .get(README)
                        .is_some_and(|text| check_markdown(text).is_err())
                });
            risk.set(blocked);
            mode.set(if blocked { Mode::Source } else { next });
        };
        view()
            .gap_3()
            .p_4()
            .child(
                view()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .flex_wrap()
                    .gap_2()
                    .child(
                        text(move || self.file.get())
                            .test_id("studio-current-file")
                            .text_size(scaled_text(15.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(move || palette().text),
                    )
                    .child(when(
                        move || self.file.get() == README,
                        move || {
                            switch(mode.get_untracked());
                            for (key, next) in [
                                ("mod+1", Mode::Source),
                                ("mod+2", Mode::Blocks),
                                ("mod+3", Mode::Read),
                            ] {
                                on_key_with(
                                    key,
                                    KeyOptions {
                                        when: When::Always,
                                        for_focus: true,
                                        over_focused: OverFocused::Always,
                                        ..Default::default()
                                    },
                                    move |_| switch(next),
                                );
                            }
                            let tab = move |id, label, n| {
                                option_button(
                                    palette,
                                    id,
                                    label,
                                    move || mode.get() == n,
                                    move || switch(n),
                                )
                            };
                            option_group(palette)
                                .child(tab("markdown-source", "源码", Mode::Source))
                                .child(tab("markdown-block", "块编辑", Mode::Blocks))
                                .child(tab("markdown-read", "只读", Mode::Read))
                        },
                    )),
            )
            .child(when(
                move || self.file.get() == README && (risk.get() || self.block_error.get()),
                move || {
                    text(move || {
                        if self.block_error.get() {
                            BLOCK_ERROR
                        } else {
                            "块编辑可能改写此文档，请使用源码模式。"
                        }
                    })
                    .test_id("markdown-notice")
                    .text_color(move || palette().warning)
                },
            ))
            .child(dynamic(move || {
                let path = self.file.get();
                if lattide_ext::assets::is_image(&path) {
                    let image_src = self
                        .files
                        .with(|files| crate::popup::custom::visual::source(files, &path));
                    return match image_src {
                        Some(data) => view()
                            .items_center()
                            .child(image(data).size(px(192.)))
                            .child(hint("包内图片 · 只读"))
                            .into_element(),
                        None => hint("图片无效或超过大小限制").into_element(),
                    };
                }
                let current = if path == README {
                    mode.get()
                } else {
                    Mode::Source
                };
                untracked(move || match current {
                    Mode::Source => self.source_editor(path, handle, height),
                    Mode::Blocks | Mode::Read => {
                        let read = current == Mode::Read;
                        let id = if read {
                            "markdown-preview"
                        } else {
                            "markdown-editor"
                        };
                        MarkdownEditor::new(id, "扩展说明", README, palette)
                            .height(height)
                            .labels(MarkdownLabels::ZH_CN)
                            .read_only(read)
                            .render(
                                move || {
                                    self.files
                                        .with(|f| f.get(README).cloned().unwrap_or_default())
                                },
                                move |result| {
                                    self.block_error.set(result.is_err());
                                    if let Ok(value) = result {
                                        self.change(README, value);
                                    }
                                },
                            )
                            .into_element()
                    }
                })
            }))
            .child(when(
                move || {
                    self.file.get() != ENTRY
                        && self.file.get() != MANIFEST
                        && self.file.get() != README
                },
                move || {
                    let confirm = signal(None::<String>);
                    view()
                        .flex_row()
                        .gap_2()
                        .child(tool("studio-remove-module", "移除模块", move || {
                            confirm.set(Some(self.file.get_untracked()))
                        }))
                        .child(when(
                            move || confirm.get().as_ref() == Some(&self.file.get()),
                            move || {
                                view()
                                    .flex_row()
                                    .gap_1()
                                    .child(tool(
                                        "studio-remove-confirm",
                                        "从草稿移除",
                                        move || {
                                            let name = self.file.get_untracked();
                                            if [ENTRY, MANIFEST, README].contains(&name.as_str()) {
                                                return;
                                            }
                                            self.file.set(ENTRY.to_owned());
                                            self.files.update(|f| {
                                                f.remove(&name);
                                            });
                                            self.enabled.set(false);
                                            self.preview.busy.set(true);
                                            self.message.set("已移除，请更新引用".into());
                                        },
                                    ))
                                    .child(tool("studio-remove-cancel", "取消", move || {
                                        confirm.set(None)
                                    }))
                            },
                        ))
                },
            ))
            .child(when(
                move || {
                    preview.error.with(|d| {
                        d.as_ref()
                            .is_none_or(|e| e.file != self.file.get() || e.file == README)
                    })
                },
                move || preview.status(),
            ))
            .child(when(
                move || {
                    preview.error.with(|d| {
                        d.as_ref().is_some_and(|e| {
                            e.file != self.file.get()
                                && self.files.with(|f| f.contains_key(&e.file))
                        })
                    })
                },
                move || {
                    tool("studio-error-file", "打开报错文件", move || {
                        if self.check_block_edit().is_ok()
                            && let Some(d) = preview.error.get()
                        {
                            self.file.set(d.file);
                            nsh_core::element::after_render(move || {
                                handle.reveal(d.line, d.column);
                            });
                        }
                    })
                },
            ))
            .child(when(
                move || preview.error.get().is_some() && preview.frame.with(Option::is_some),
                || hint("预览保留上次可用画面。"),
            ))
    }

    pub(super) fn check_block_edit(self) -> Result<(), String> {
        if self.block_error.get_untracked() {
            Err(BLOCK_ERROR.into())
        } else {
            Ok(())
        }
    }

    fn source_editor(self, path: String, handle: CodeEditorHandle, height: f32) -> AnyElement {
        let language =
            CodeLanguage::from_extension(path.rsplit_once('.').map_or("", |(_, ext)| ext));
        let file = stored(path.clone());
        let mut editor = CodeEditor::new("studio-source", path.clone(), language, palette)
            .height(height)
            .labels(CodeLabels::ZH_CN)
            .handle(handle)
            .diagnostics(move || {
                self.preview.error.with(|e| {
                    e.as_ref()
                        .filter(|e| e.file == file.get())
                        .map(|d| vec![CodeDiagnostic::error(d.line, d.column, d.error.clone())])
                        .unwrap_or_default()
                })
            });
        // The properties pane also edits the manifest. Keep its value binding live.
        if path != MANIFEST {
            editor = editor.document_key(path);
        }
        if matches!(language, CodeLanguage::TypeScript | CodeLanguage::Tsx) {
            // Editing the manifest mounts its own editor. Read the settings once
            // when returning to code, not on every keystroke.
            let settings = self
                .files
                .with_untracked(|files| Manifest::parse(&files[MANIFEST]))
                .map(|m| m.settings)
                .unwrap_or_default();
            editor = editor.completion_provider(move |context| {
                self.files
                    .with_untracked(|files| completion::suggest(files, &settings, context))
            });
        }
        editor
            .render(
                move || {
                    self.files
                        .with(|f| f.get(&file.get()).cloned().unwrap_or_default())
                },
                move |s| self.change(&file.get(), s.to_owned()),
            )
            .into_element()
    }
}
