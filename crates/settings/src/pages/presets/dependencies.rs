//! Review the exact files requested by a preset, without installing them.
use super::*;
use ::ui::button::button;

impl Editor {
    fn browse(self, review: Arc<Review>) {
        if self.busy.get_untracked() {
            return;
        }
        self.busy.set(true);
        spawn(async move {
            let result = packages::choose_directory(None, self.message).await;
            self.busy.set(false);
            if !self.active(&review) {
                return;
            }
            match result {
                Ok(Some(directory)) => self.directory.set(Some(directory)),
                Ok(None) => {}
                Err(e) => {
                    self.directory.set(None);
                    self.message.set(e);
                }
            }
        });
    }

    fn supplement(self, review: Arc<Review>, package: Package) {
        if self.busy.get_untracked() || !self.active(&review) {
            return;
        }
        self.busy.set(true);
        let previous = review.clone();
        spawn(async move {
            let result = blocking(move || review.supplement(&package)).await;
            self.busy.set(false);
            if !self.active(&previous)
                || self
                    .selection
                    .with_untracked(|s| s.excluded.contains(&PresetPart::Bar))
            {
                return;
            }
            match result {
                Ok(Ok(next)) => {
                    self.message
                        .set("已加入预览。保存前不会安装扩展，新实例默认停用。".into());
                    self.review.set(Some(Arc::new(next)));
                }
                Ok(Err(e)) => self.message.set(e),
                Err(_) => self.message.set("复核扩展包失败。".into()),
            }
        });
    }
}

pub(super) fn panel(editor: Editor, review: Arc<Review>) -> impl IntoElement {
    let trigger = review.clone();
    section("补齐扩展")
        .description("按扩展 ID 和完整内容摘要匹配。确认后加入预览，新实例默认停用。")
        .trailing(
            button(palette, "选择目录")
                .test_id("preset-browse")
                .disabled(move || editor.busy.get())
                .on_press(move || editor.browse(trigger.clone())),
        )
        .child(dynamic(move || {
            let directory = editor.directory.get();
            let mut list = view().gap_3().px_4().py_3();
            if let Some(dir) = &directory {
                let header = dir
                    .catalog
                    .index
                    .as_ref()
                    .map(packages::review_header)
                    .unwrap_or_else(|| "普通目录 · 请自行确认扩展来源。".into());
                list = list.child(
                    text(format!("{}\n{header}", dir.path.display()))
                        .test_id("preset-directory")
                        .text_size(scaled_text(13.))
                        .text_color(move || palette().muted),
                );
            }
            for (index, slot) in review.full.dependencies().filter(|(_, s)| s.missing() > 0) {
                let mut item = view().gap_2().child(
                    text(format!("{} · {}", slot.package, slot.reason()))
                        .text_size(scaled_text(14.))
                        .text_color(move || palette().text),
                );
                let mut info = format!(
                    "需要 {} 个实例，已有 {} 个\n摘要 · {}",
                    slot.required,
                    slot.candidates.len(),
                    slot.revision
                );
                let package = directory
                    .as_ref()
                    .and_then(|dir| match dir.catalog.for_slot(slot) {
                        Ok(p) => {
                            info.push_str(&format!(
                                "\n{}\n文件 · {}\n请求权限 · {}",
                                dir.describe(p),
                                p.path.file_name().unwrap().to_string_lossy(),
                                crate::studio::requested(&p.extension)
                            ));
                            Some(p.clone())
                        }
                        Err(e) => {
                            info.push_str(&format!("\n{e}"));
                            None
                        }
                    });
                let id = if package.is_some() {
                    format!("preset-source-{index}")
                } else {
                    format!("preset-unavailable-{index}")
                };
                item = item.child(
                    text(info)
                        .test_id(&id)
                        .text_size(scaled_text(13.))
                        .text_color(move || palette().muted),
                );
                if let Some(p) = package {
                    let review = review.clone();
                    let label = format!("补齐 {} 个实例", slot.missing());
                    item = item.child(
                        view().flex_row().child(
                            button(palette, label.clone())
                                .test_id(format!("preset-add-{index}"))
                                .spoken(format!("{} · {label}", slot.package))
                                .disabled(move || editor.busy.get())
                                .on_press(move || editor.supplement(review.clone(), p.clone())),
                        ),
                    );
                }
                list = list.child(item);
            }
            if let Some(dir) = directory {
                if dir.catalog.truncated {
                    list = list.child(
                        text("扫描不完整，请选择更小的目录。").text_color(move || palette().error),
                    );
                }
                if !dir.catalog.issues.is_empty() {
                    list = list.child(
                        text(format!(
                            "目录提示 · {} 项\n{}",
                            dir.catalog.issues.len(),
                            dir.catalog
                                .issues
                                .iter()
                                .take(5)
                                .cloned()
                                .collect::<Vec<_>>()
                                .join("\n")
                        ))
                        .test_id("preset-directory-issues")
                        .text_size(scaled_text(13.))
                        .text_color(move || palette().error),
                    );
                }
            }
            list
        }))
}
