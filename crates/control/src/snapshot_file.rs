//! File policy shared by the offline publishers and isolated readers.
use crate::build::Status;
use lattide_config::Config;
use std::{
    fs::{self, File},
    io::{self, Read, Write},
    path::{Path, PathBuf},
    time::{Duration, SystemTime},
};

pub(crate) fn config() -> Result<Config, String> {
    let text = match fs::read_to_string(lattide_config::path()) {
        Ok(text) => text,
        Err(e) if e.kind() == io::ErrorKind::NotFound => lattide_config::DEFAULT.into(),
        Err(e) => return Err(e.to_string()),
    };
    Config::parse(&text).map_err(|_| "发布失败，请先检查配置".into())
}

pub(crate) fn path(file: &str) -> io::Result<PathBuf> {
    if std::env::var_os("LATTIDE_CONFIG").is_some() {
        let mut name = lattide_config::path().into_os_string();
        name.push(".");
        name.push(file);
        return Ok(name.into());
    }
    std::env::var_os("LOCALAPPDATA")
        .map(|root| PathBuf::from(root).join("Lattide").join(file))
        .ok_or_else(|| io::Error::other("缺少 LOCALAPPDATA"))
}

pub(crate) fn clear(path: &Path) -> Result<(), String> {
    match fs::remove_file(path) {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(e.to_string()),
    }
}

pub(crate) fn replace(path: &Path, report: &impl serde::Serialize) -> io::Result<()> {
    let dir = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    fs::create_dir_all(dir)?;
    let mut tmp = tempfile::NamedTempFile::new_in(dir)?;
    serde_json::to_writer(&mut tmp, report)?;
    tmp.flush()?;
    tmp.persist(path)?;
    Ok(())
}

pub(crate) struct FileSnapshot {
    pub bytes: Vec<u8>,
    pub age: Duration,
    pub modified: Duration,
}

pub(crate) fn read(path: &Path, limit: usize) -> Result<FileSnapshot, Status> {
    let file = File::open(path).map_err(|e| match e.kind() {
        io::ErrorKind::NotFound => Status::Idle,
        _ => Status::Unavailable,
    })?;
    let meta = file.metadata().map_err(|_| Status::Unavailable)?;
    if !meta.is_file() {
        return Err(Status::Invalid);
    }
    if meta.len() > limit as u64 {
        return Err(Status::Oversize);
    }
    let mut bytes = Vec::with_capacity(limit + 1);
    file.take((limit + 1) as u64)
        .read_to_end(&mut bytes)
        .map_err(|_| Status::Unavailable)?;
    if bytes.len() > limit {
        return Err(Status::Oversize);
    }
    let modified = meta.modified().map_err(|_| Status::Unavailable)?;
    let age = SystemTime::now()
        .duration_since(modified)
        .map_err(|_| Status::Invalid)?;
    let modified = modified
        .duration_since(SystemTime::UNIX_EPOCH)
        .map_err(|_| Status::Invalid)?;
    Ok(FileSnapshot {
        bytes,
        age,
        modified,
    })
}
