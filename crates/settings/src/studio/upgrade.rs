//! An update belongs to the selected instance. Keep the last saved version
//! running until the user has previewed and saved the replacement.
use super::*;

pub(crate) fn update_summary(old: &ExtensionRef, next: &ExtensionRef) -> String {
    if old.id != next.id {
        return "请检查清单和扩展 ID".into();
    }
    let (Ok(from), Ok(to)) = (
        semver::Version::parse(&old.version),
        semver::Version::parse(&next.version),
    ) else {
        return "请检查清单中的扩展版本".into();
    };
    let kind = match to.cmp_precedence(&from) {
        std::cmp::Ordering::Greater => "升级",
        std::cmp::Ordering::Less => "降级",
        std::cmp::Ordering::Equal => "同版替换",
    };
    let mut lines = vec![format!("{kind} {from} → {to} · 请重新预览并核对权限")];
    for (label, source, other) in [("新增", next, old), ("移除", old, next)] {
        let delta = source
            .permissions
            .iter()
            .filter(|p| !other.permissions.contains(p))
            .map(|p| permission(*p))
            .collect::<Vec<_>>();
        if !delta.is_empty() {
            lines.push(format!("{label} · {}", delta.join("、")));
        }
    }
    if lines.len() == 1 {
        lines.push(format!("权限不变 · {}", requested(next)));
    }
    lines.join("\n")
}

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
            .child(crate::packages::browser(
                self.message,
                Some(self.baseline),
                async move |package| {
                    let previous = self.baseline.get().ok_or("请先保存当前扩展")?;
                    let project = blocking(move || package.open().map_err(|e| format!("{e:#}")))
                        .await
                        .map_err(|_| "读取扩展失败")??;
                    self.stage_update(&previous, project)
                },
            ))
            .child(hint(move || {
                if self.upgrading.get() {
                    let next = self.reference();
                    let Some(old) = self.baseline.get() else {
                        return String::new();
                    };
                    update_summary(&old, &next)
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
        self.message
            .set("所选版本已载入草稿 · 请预览并重新授权".into());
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

#[test]
fn update_review_uses_semver_precedence_and_lists_permission_changes() {
    let old = ExtensionRef {
        id: "org.test.review".into(),
        version: "1.10.0".into(),
        permissions: vec![WidgetPermission::Media, WidgetPermission::MediaControl],
        ..Default::default()
    };
    let mut next = old.clone();
    for (version, label) in [
        ("1.9.0", "降级"),
        ("1.10.0-rc.1", "降级"),
        ("1.10.0+local", "同版替换"),
        ("1.10.0", "同版替换"),
        ("1.11.0", "升级"),
    ] {
        next.version = version.into();
        let summary = update_summary(&old, &next);
        assert!(summary.starts_with(label) && summary.contains("权限不变"));
    }
    next.permissions = vec![WidgetPermission::Media, WidgetPermission::Audio];
    let summary = update_summary(&old, &next);
    assert!(summary.contains(&format!("新增 · {}", permission(WidgetPermission::Audio))));
    assert!(summary.contains(&format!(
        "移除 · {}",
        permission(WidgetPermission::MediaControl)
    )));
    assert!(!summary.contains(permission(WidgetPermission::Media)));
}
