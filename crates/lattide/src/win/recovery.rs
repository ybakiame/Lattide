//! Durable records survive simultaneous loss of the manager and its guard.
//! No window titles, executable paths or other user content are persisted.
use super::*;
use guard::Original;
use serde::{Deserialize, Serialize};
use std::{fs, io::Write, path::PathBuf};

#[derive(Serialize, Deserialize)]
struct Record {
    manager: u32,
    started: u64,
    target_started: u64,
    original: Original,
}

pub fn started(pid: u32) -> Option<u64> {
    unsafe {
        let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if h.is_null() {
            return None;
        }
        let [mut creation, mut exit, mut kernel, mut user] = [FILETIME::default(); 4];
        let ok = GetProcessTimes(h, &mut creation, &mut exit, &mut kernel, &mut user);
        CloseHandle(h);
        (ok != 0 && exit.dwLowDateTime == 0 && exit.dwHighDateTime == 0).then_some(
            (u64::from(creation.dwHighDateTime) << 32) | u64::from(creation.dwLowDateTime),
        )
    }
}
fn root() -> Result<PathBuf, String> {
    let path = std::env::var_os("LOCALAPPDATA").ok_or("LOCALAPPDATA unavailable")?;
    Ok(PathBuf::from(path).join("Lattide/recovery-v1"))
}
fn filename(o: &Original) -> String {
    format!("{:x}-{:x}.json", o.cookie, o.id)
}
pub fn save(original: Original) -> Result<(), String> {
    let manager = std::process::id();
    let record = Record {
        manager,
        started: started(manager).ok_or("manager identity")?,
        target_started: started(original.pid).ok_or("window identity")?,
        original,
    };
    let dir = root()?;
    fs::create_dir_all(&dir).map_err(err)?;
    let mut tmp = tempfile::NamedTempFile::new_in(&dir).map_err(err)?;
    tmp.write_all(&serde_json::to_vec(&record).map_err(|e| e.to_string())?)
        .map_err(err)?;
    tmp.as_file().sync_all().map_err(err)?;
    tmp.persist_noclobber(dir.join(filename(&original)))
        .map_err(|e| e.to_string())?;
    Ok(())
}
pub fn forget(o: &Original) -> bool {
    let Ok(dir) = root() else { return false };
    match fs::remove_file(dir.join(filename(o))) {
        Ok(()) => true,
        Err(e) => e.kind() == std::io::ErrorKind::NotFound,
    }
}
pub fn fixture_path(o: &Original) -> Result<PathBuf, String> {
    Ok(root()?.join(filename(o)))
}
pub fn recover() -> Result<(), String> {
    recover_only(None)
}
pub fn recover_only(fixture: Option<usize>) -> Result<(), String> {
    let dir = root()?;
    if !dir.try_exists().map_err(err)? {
        return Ok(());
    }
    let mut pending = 0;
    let mut restored = 0;
    for item in fs::read_dir(&dir).map_err(err)? {
        let item = item.map_err(err)?;
        let path = item.path();
        if !item.file_type().map_err(err)?.is_file() || path.extension().is_none_or(|s| s != "json")
        {
            continue;
        }
        let Some(record) = fs::read(&path)
            .ok()
            .and_then(|v| serde_json::from_slice::<Record>(&v).ok())
        else {
            pending += 1;
            continue;
        };
        let o = record.original;
        if fixture.is_some_and(|id| id != o.id) {
            continue;
        }
        if path != dir.join(filename(&o)) || started(record.manager) == Some(record.started) {
            continue;
        }
        if !o.valid() {
            forget(&o);
            continue;
        }
        if started(o.pid) != Some(record.target_started) || !o.restore() {
            pending += 1;
            continue;
        }
        // SetWindowPos is asynchronous across application threads. Let it settle
        // before the manager takes its next recovery snapshot.
        let h = o.id as HWND;
        if unsafe { IsIconic(h) == 0 && IsZoomed(h) == 0 } {
            let start = Instant::now();
            while rect(h) != Some(o.rect) && start.elapsed() < Duration::from_millis(200) {
                std::thread::sleep(Duration::from_millis(5));
            }
        }
        restored += 1;
    }
    println!("Recovered {restored}, pending {pending}");
    if pending != 0 {
        Err(format!("{pending} 条恢复记录未处理，已保留供重试"))
    } else {
        Ok(())
    }
}
