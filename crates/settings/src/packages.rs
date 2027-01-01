//! Shared, read-only browser for new instances and explicit updates.
use crate::ui::*;
use ::ui::{button::button, chrome, scaled_text};
use lattide_config::{ExtensionProtocol, ExtensionRef};
use lattide_ext::catalog::{Catalog, Package};
use nsh_base::SelectItem;
use nsh_core::prelude::*;
use std::{path::PathBuf, rc::Rc};

pub(crate) struct Directory {
    pub path: PathBuf,
    pub catalog: Catalog,
    current: Option<ExtensionRef>,
}

pub(crate) async fn choose_directory(
    current: Option<ExtensionRef>,
    message: Signal<String>,
) -> Result<Option<Rc<Directory>>, String> {
    let Some(path) = file_dialog()
        .title("选择存放 .lattide 扩展包的目录")
        .open_folder()
        .await?
    else {
        return Ok(None);
    };
    message.try_set("正在检查本地扩展包…".into());
    let root = path.clone();
    let mut catalog = blocking(move || Catalog::scan(&root).map_err(|e| format!("{e:#}")))
        .await
        .map_err(|_| "无法读取扩展目录")??;
    if let Some(old) = &current {
        catalog.packages.retain(|p| p.extension.id == old.id);
    }
    message.try_set(String::new());
    Ok(Some(Rc::new(Directory {
        path,
        catalog,
        current,
    })))
}

pub(crate) fn review_header(index: &lattide_ext::catalog::Index) -> String {
    if index.maintainer.is_empty() || index.updated.is_empty() {
        "本地审核索引 · 尚未发布审核信息".to_owned()
    } else {
        format!(
            "本地审核索引 · {} · {}\n作者与来源由维护者声明，身份未经验证。",
            index.maintainer, index.updated
        )
    }
}

impl Directory {
    pub fn describe(&self, p: &Package) -> String {
        let mut details = format!(
            "{} · {} · API {}",
            p.name,
            p.extension.version,
            ExtensionProtocol::CURRENT.api
        );
        if let Some(entry) = self
            .catalog
            .index
            .as_ref()
            .and_then(|index| index.entry(&p.extension))
        {
            details.push_str(&format!(
                "\n索引已审 · 作者 {}\n来源 · {}",
                entry.author, entry.source
            ));
        }
        details
    }
}

pub(crate) fn browser(
    message: Signal<String>,
    baseline: Option<Stored<Option<ExtensionRef>>>,
    accept: impl AsyncFn(Package) -> Result<(), String> + Copy + 'static,
) -> impl IntoElement {
    let directory = signal_with(None::<Rc<Directory>>, SignalEquals::Never);
    let busy = signal(false);
    let trigger = element_ref();
    let close = move || {
        // A successful import may already have navigated away from the library.
        if directory.try_set(None) {
            trigger.focus();
        }
    };
    let browse = move || {
        let current = baseline.and_then(|s| s.get());
        if baseline.is_some() && current.is_none() {
            message.set("请先保存当前扩展".into());
            return;
        }
        busy.set(true);
        spawn(async move {
            let result = async {
                if let Some(dir) = choose_directory(current, message).await? {
                    directory.try_set(Some(dir));
                }
                Ok(())
            }
            .await;
            busy.set(false);
            if let Err(e) = result {
                message.set(e);
            }
        });
    };
    view()
        .child(
            button(
                palette,
                if baseline.is_some() {
                    "浏览可用版本"
                } else {
                    "浏览目录"
                },
            )
            .test_id("packages-browse")
            .focus_ref(trigger)
            .disabled(move || busy.get())
            .on_press(browse),
        )
        .child(dynamic(move || {
            let dir = directory.get()?;
            Some(untracked(|| dialog(dir, close, accept).into_element()))
        }))
}

fn note_label(label: &'static str) -> impl IntoElement {
    text(label)
        .text_size(scaled_text(13.))
        .text_color(move || palette().muted)
}

fn dialog(
    dir: Rc<Directory>,
    close: impl Fn() + Copy + 'static,
    accept: impl AsyncFn(Package) -> Result<(), String> + Copy + 'static,
) -> impl IntoElement {
    track_dialog();
    let saving = signal(false);
    let error = signal(String::new());
    let cancel = move || {
        if !saving.get_untracked() {
            close();
        }
    };
    let packages = &dir.catalog.packages;
    let mut body = view().gap_3().child(
        text(dir.path.display().to_string())
            .text_size(scaled_text(13.))
            .text_color(move || palette().muted),
    );
    if let Some(index) = &dir.catalog.index {
        let header = review_header(index);
        body = body.child(
            text(header)
                .test_id("packages-maintainer")
                .text_size(scaled_text(13.))
                .text_color(move || palette().muted),
        );
        if let Some(current) = dir.current.as_ref().and_then(|r| index.entry(r))
            && current.status == lattide_ext::catalog::Status::Withdrawn
        {
            body = body.child(
                text(format!(
                    "当前版本已撤回 · {}\n已安装实例仍保留，请检查后决定是否停用或更换版本。",
                    current.reason
                ))
                .test_id("packages-withdrawn")
                .text_color(move || palette().error),
            );
        }
    }
    let mut footer = view()
        .flex_row()
        .items_center()
        .justify_end()
        .gap_2()
        .child(
            button(palette, "关闭")
                .test_id("packages-cancel")
                .disabled(move || saving.get())
                .on_press(cancel),
        );
    if packages.is_empty() {
        let empty = if let Some(current) = &dir.current {
            format!("未找到 {} 的可用版本。", current.id)
        } else {
            "此目录没有可用的 .lattide 扩展包。请检查目录顶层的文件。".into()
        };
        body = body.child(text(empty).text_color(move || palette().text));
    } else {
        let groups: Vec<_> = packages
            .iter()
            .enumerate()
            .filter(|(i, p)| *i == 0 || packages[*i - 1].extension.id != p.extension.id)
            .map(|(i, p)| {
                SelectItem::new(i.to_string(), format!("{} · {}", p.name, p.extension.id))
            })
            .collect();
        let selected = signal(0usize);
        let group = signal(0usize);
        let data = stored(dir.clone());
        if dir.current.is_none() {
            let mut selector = ::ui::form::Choice::new("packages-id", "扩展")
                .full_width()
                .disabled(move || saving.get());
            if groups.len() > 8 {
                selector = selector.filterable("未找到扩展");
            }
            body = body.child(note_label("扩展")).child(selector.render(
                palette,
                move || groups.clone(),
                move || group.get().to_string(),
                move |key| {
                    if let Ok(i) = key.parse::<usize>() {
                        group.set(i);
                        selected.set(i);
                    }
                },
            ));
        } else if let Some(old) = &dir.current {
            body = body.child(
                text(format!("{} · 当前版本 {}", old.id, old.version))
                    .text_color(move || palette().text),
            );
        }
        body = body
            .child(note_label("版本与文件"))
            .child(
                ::ui::form::Choice::new("packages-version", "版本与文件")
                    .full_width()
                    .disabled(move || saving.get())
                    .render(
                        palette,
                        move || {
                            let d = data.get();
                            let list = &d.catalog.packages;
                            let first = group.get();
                            list.iter()
                                .enumerate()
                                .skip(first)
                                .take_while(|(_, p)| p.extension.id == list[first].extension.id)
                                .map(|(i, p)| {
                                    let live = if d.current.as_ref() == Some(&p.extension) {
                                        " · 已安装"
                                    } else {
                                        ""
                                    };
                                    SelectItem::new(
                                        i.to_string(),
                                        format!(
                                            "{}{} · {} · {}",
                                            p.extension.version,
                                            live,
                                            &p.extension.revision[..10],
                                            p.path.file_name().unwrap().to_string_lossy()
                                        ),
                                    )
                                })
                                .collect()
                        },
                        move || selected.get().to_string(),
                        move |key| {
                            if let Ok(i) = key.parse::<usize>() {
                                selected.set(i);
                            }
                        },
                    ),
            )
            .child(
                text(move || {
                    let d = data.get();
                    let p = &d.catalog.packages[selected.get()];
                    let mut details = d.describe(p);
                    if d.current
                        .as_ref()
                        .is_none_or(|old| old.permissions != p.extension.permissions)
                    {
                        details.push_str(&format!(
                            "\n请求权限 · {}",
                            crate::studio::requested(&p.extension)
                        ));
                    }
                    if d.current.is_none() {
                        details.push_str("\n导入后默认停用，预览并授权后才能运行。");
                    }
                    details
                })
                .text_size(scaled_text(14.))
                .text_color(move || palette().text),
            )
            .child(
                text(move || {
                    let d = data.get();
                    let p = &d.catalog.packages[selected.get()];
                    format!(
                        "文件 · {}\nSHA-256\n{}",
                        p.path.file_name().unwrap().to_string_lossy(),
                        p.extension.revision
                    )
                })
                .text_size(scaled_text(13.))
                .text_color(move || palette().muted),
            );
        if dir.current.is_some() {
            body = body.child(
                text(move || {
                    let d = data.get();
                    let old = d.current.as_ref().unwrap();
                    let next = &d.catalog.packages[selected.get()].extension;
                    if old == next {
                        "与已安装内容相同".into()
                    } else {
                        crate::studio::update_summary(old, next)
                    }
                })
                .text_size(scaled_text(14.))
                .text_color(move || palette().text),
            );
        }
        footer = footer.child(
            button(
                palette,
                if dir.current.is_some() {
                    "载入更新草稿"
                } else {
                    "导入副本"
                },
            )
            .variant(::ui::button::ButtonVariant::Primary)
            .test_id("packages-accept")
            .disabled(move || {
                let d = data.get();
                saving.get()
                    || d.current.as_ref() == Some(&d.catalog.packages[selected.get()].extension)
            })
            .on_press(move || {
                let d = data.get();
                let package = d.catalog.packages[selected.get_untracked()].clone();
                saving.set(true);
                spawn(async move {
                    match accept(package).await {
                        Ok(()) => close(),
                        Err(e) => {
                            error.set(e);
                            saving.set(false);
                        }
                    }
                });
            }),
        );
    }
    if dir.catalog.truncated {
        body = body.child(
            text("目录较大，仅显示部分结果。请选择更小的目录。")
                .text_color(move || palette().error),
        );
    }
    if !dir.catalog.issues.is_empty() {
        let issues = &dir.catalog.issues;
        body = body.child(
            text(format!(
                "目录提示 · {} 项\n{}",
                issues.len(),
                issues
                    .iter()
                    .take(5)
                    .cloned()
                    .collect::<Vec<_>>()
                    .join("\n")
            ))
            .text_size(scaled_text(13.))
            .text_color(move || palette().error),
        );
    }
    chrome::editor_dialog(
        palette,
        "packages-dialog",
        "本地扩展包",
        body.child(when(
            move || !error.with(String::is_empty),
            move || {
                text(move || error.get())
                    .test_id("packages-error")
                    .text_color(move || palette().error)
            },
        )),
        footer,
        cancel,
    )
    .size(chrome::EditorSize::Wide)
}
