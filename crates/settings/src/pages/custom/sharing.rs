use super::*;
use lattide_config::MAX_SHARE_BYTES;
use std::{
    io::{Read, Write},
    path::Path,
};

fn dialog() -> FileDialog {
    file_dialog().filter(FileFilter::new("Lattide 小组件", ["toml"]))
}

fn read(path: &Path) -> Result<String, String> {
    let file = std::fs::File::open(path).map_err(|e| e.to_string())?;
    if !file.metadata().map_err(|e| e.to_string())?.is_file() {
        return Err("请选择 TOML 文件".into());
    }
    let mut src = String::new();
    file.take(MAX_SHARE_BYTES as u64 + 1)
        .read_to_string(&mut src)
        .map_err(|e| e.to_string())?;
    if src.len() > MAX_SHARE_BYTES {
        return Err("组件分享包不能超过 1 MiB".into());
    }
    Ok(src)
}

fn write(path: &Path, src: &str) -> Result<(), String> {
    let parent = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    let mut file = tempfile::NamedTempFile::new_in(parent).map_err(|e| e.to_string())?;
    file.write_all(src.as_bytes()).map_err(|e| e.to_string())?;
    file.persist_noclobber(path).map_err(|e| {
        if e.error.kind() == std::io::ErrorKind::AlreadyExists {
            "文件已存在，请使用新文件名".into()
        } else {
            e.error.to_string()
        }
    })?;
    Ok(())
}

pub(super) fn import(editor: Editor) {
    spawn(async move {
        let result = async {
            if let Some(path) = dialog().title("导入组件副本").open_file().await? {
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
    let src = editor.draft.with(|c| c.export_custom(item.id));
    spawn(async move {
        let result = async {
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
        std::fs::write(&path, vec![b'a'; MAX_SHARE_BYTES + 1]).unwrap();
        assert!(read(&path).is_err());
    }
}
