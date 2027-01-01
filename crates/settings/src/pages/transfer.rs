//! Bounded plain TOML transfers shared by component copies and desktop presets.
use lattide_config::MAX_SHARE_BYTES;
use std::{
    io::{Read, Write},
    path::Path,
};
pub(super) fn read(path: &Path) -> Result<String, String> {
    let file = std::fs::File::open(path).map_err(|e| e.to_string())?;
    if !file.metadata().map_err(|e| e.to_string())?.is_file() {
        return Err("请选择 TOML 文件".into());
    }
    let mut src = String::new();
    file.take(MAX_SHARE_BYTES as u64 + 1)
        .read_to_string(&mut src)
        .map_err(|e| e.to_string())?;
    if src.len() > MAX_SHARE_BYTES {
        return Err("分享文件不能超过 1 MiB".into());
    }
    Ok(src)
}

pub(super) fn write(path: &Path, src: &str) -> Result<(), String> {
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
