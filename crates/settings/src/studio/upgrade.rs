//! An update belongs to the selected instance. Keep the last saved version
//! running until the user has previewed and saved the replacement.
use super::*;

fn check_candidate(
    previous: &ExtensionRef,
    draft: &Files,
    next: &ExtensionRef,
) -> Result<(), String> {
    if reference(draft).as_ref() != Ok(previous) {
        return Err("还有未保存的修改，请先保存或重新打开工作台".into());
    }
    if next.id != previous.id {
        return Err(format!("请选择 {} 的扩展包或清单", previous.id));
    }
    if next == previous {
        return Err("所选内容与已保存版本相同".into());
    }
    Ok(())
}

impl Document {
    pub(super) fn upgrade_controls(self) -> impl IntoElement {
        view()
            .gap_2()
            .child(tool(
                "studio-upgrade",
                "从扩展包或目录更新",
                move || self.choose_update(),
            ))
            .child(hint(move || {
                if self.upgrading.get() {
                    let next = self.reference();
                    let Some(old) = self.baseline.get() else {
                        return String::new();
                    };
                    format!(
                        "{} → {} · 请重新预览并核对权限\n{}",
                        old.version,
                        next.version,
                        requested(&next)
                    )
                } else {
                    "仅更新当前实例，保存前继续运行原版。".into()
                }
            }))
    }

    fn choose_update(self) {
        let Some(original) = self.baseline.get() else {
            self.message.set("请先保存当前扩展".into());
            return;
        };
        spawn(async move {
            let result = async {
                let Some(path) = file_dialog()
                    .filter(FileFilter::new(
                        "扩展包或 manifest.toml",
                        ["lattide", "toml"],
                    ))
                    .title("更新此实例 · 选择同一扩展的包或 manifest.toml")
                    .open_file()
                    .await?
                else {
                    return Ok::<_, String>(());
                };
                let project =
                    blocking(move || Project::from_source(&path).map_err(|e| format!("{e:#}")))
                        .await
                        .map_err(|_| "读取扩展失败")??;
                self.stage_update(&original, project)
            }
            .await;
            if let Err(e) = result {
                self.message.set(e)
            }
        });
    }

    fn stage_update(self, previous: &ExtensionRef, project: Project) -> Result<(), String> {
        self.check_block_edit()?;
        if self.baseline.get().as_ref() != Some(previous)
            || self.config.with_untracked(|c| {
                c.custom(self.id).is_none_or(|w| {
                    w.script_enabled != self.enabled.get_untracked()
                        || w.name != self.name.get_untracked()
                })
            })
        {
            return Err("实例已更改，请先保存后重试".into());
        }
        let next = project.reference();
        self.files
            .with_untracked(|draft| check_candidate(previous, draft, &next))?;
        // A trusted preview of the old package grants no right to run new code.
        self.preview.running.set(false);
        self.preview.busy.set(true);
        self.preview.validated.set(None);
        self.enabled.set(false);
        self.upgrading.set(true);
        self.file.set(ENTRY.to_owned());
        self.files.set(project.files);
        self.message.set("新版已载入草稿 · 请预览并重新授权".into());
        Ok(())
    }
}

#[test]
fn updates_need_a_clean_draft_and_the_same_package_id() {
    let p = Project::from_dir(
        &std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../tools/extension/examples/now-playing"),
    )
    .unwrap();
    let r = p.reference();
    let mut next = p.files.clone();
    next.get_mut("manifest.toml").unwrap().push('\n');
    let candidate = reference(&next).unwrap();
    assert!(check_candidate(&r, &p.files, &candidate).is_ok());
    assert!(check_candidate(&r, &next, &candidate).is_err());
    assert!(check_candidate(&r, &p.files, &r).is_err());
    assert!(check_candidate(&r, &p.files, &example().unwrap().reference()).is_err());
}
