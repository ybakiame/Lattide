use super::super::transfer::{read, write};
use super::*;
use lattide_ext::{archive, project::Project};

fn dialog() -> FileDialog {
    file_dialog().filter(FileFilter::new("Lattide 小组件", ["toml"]))
}

pub(super) async fn import_package(
    editor: Editor,
    package: lattide_ext::catalog::Package,
) -> Result<(), String> {
    load_project(editor, move || package.open().map_err(|e| format!("{e:#}"))).await
}

async fn load_project(
    editor: Editor,
    load: impl FnOnce() -> Result<Project, String> + Send + 'static,
) -> Result<(), String> {
    let config = editor.config_path.get();
    let (reference, name, settings) = blocking(move || {
        let p = load()?;
        let r = p.store(&config).map_err(|e| format!("{e:#}"))?;
        Ok::<_, String>((r, p.manifest.name, p.manifest.settings))
    })
    .await
    .map_err(|_| "读取扩展失败")??;
    editor.try_insert(|c| c.add_extension(reference, name, settings))
}

pub(super) fn import(editor: Editor) {
    spawn(async move {
        let result = async {
            if let Some(path) = file_dialog()
                .filter(FileFilter::new("Lattide 组件", ["lattide", "toml"]))
                .title("导入组件副本 · 选择扩展包、manifest.toml 或普通组件 TOML")
                .open_file()
                .await?
            {
                let manifest = path.file_name().is_some_and(|n| n == "manifest.toml");
                if manifest
                    || path
                        .extension()
                        .is_some_and(|ext| ext.eq_ignore_ascii_case("lattide"))
                {
                    load_project(editor, move || {
                        Project::from_source(&path).map_err(|e| format!("{e:#}"))
                    })
                    .await?;
                    return Ok(());
                }
                let src = blocking(move || read(&path))
                    .await
                    .map_err(|_| "读取失败")??;
                editor.insert(|c| c.import_custom(&src));
            }
            Ok::<_, String>(())
        }
        .await;
        if let Err(e) = result {
            editor.message.set(e)
        }
    });
}

pub(super) fn export(item: Instance) {
    let editor = item.editor;
    let extension = item.read(|w| w.extension.clone());
    let src = editor.draft.with(|c| c.export_custom(item.id));
    spawn(async move {
        let result = async {
            if let Some(reference) = extension {
                let dir = reference.directory(&editor.config_path.get())?;
                if let Some(path) = file_dialog()
                    .filter(FileFilter::new("Lattide 扩展", ["lattide"]))
                    .title("导出扩展")
                    .file_name(format!("{}.lattide", reference.id))
                    .save_file()
                    .await?
                {
                    blocking(move || {
                        let p = Project::from_dir(&dir).map_err(|e| format!("{e:#}"))?;
                        if p.reference() != reference {
                            return Err("扩展内容已改变，请重新载入".into());
                        }
                        archive::pack(&p, &path).map_err(|e| format!("{e:#}"))
                    })
                    .await
                    .map_err(|_| "导出失败")??;
                    editor
                        .message
                        .set("已导出扩展包，不含实例参数与授权。".into());
                }
                return Ok(());
            }
            let src = src?;
            if let Some(path) = dialog()
                .title("导出组件副本")
                .file_name(format!("Lattide.{}.toml", item.id.as_str()))
                .save_file()
                .await?
            {
                blocking(move || write(&path, &src))
                    .await
                    .map_err(|_| "写入失败")??;
                editor
                    .message
                    .set("组件已导出，副本中的脚本已停用。".into());
            }
            Ok::<_, String>(())
        }
        .await;
        if let Err(e) = result {
            editor.message.set(e)
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn share_does_not_overwrite_or_grant_permissions() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("counter.toml");
        let mut c = Config::parse(lattide_config::DEFAULT).unwrap();
        let id = templates::create(&mut c, templates::Template::Counter).unwrap();
        let src = lattide_config::BuildSource::parse("local.ci").unwrap();
        let w = c.custom_mut(id).unwrap();
        w.script_enabled = true;
        w.source = Some(src);
        write(&path, &c.export_custom(id).unwrap()).unwrap();
        assert!(write(&path, "overwrite").is_err());
        let copy = c.import_custom(&read(&path).unwrap()).unwrap();
        assert_ne!(copy, id);
        assert!(c.custom(id).unwrap().script_enabled);
        assert!(!c.custom(copy).unwrap().script_enabled);
        assert!(!c.source_enabled(src));
        std::fs::write(&path, vec![b'a'; lattide_config::MAX_SHARE_BYTES + 1]).unwrap();
        assert!(read(&path).is_err());
    }
}
