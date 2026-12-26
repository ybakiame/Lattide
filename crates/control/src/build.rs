//! One local build snapshot. The bar never accepts free-form text or actions.
use serde::{Deserialize, Serialize};
use std::{
    fs::{self, File},
    io::{self, Read, Write},
    path::{Path, PathBuf},
    time::{Duration, SystemTime},
};

const LIMIT: usize = 512;
const SOURCE: &str = "local.build";
const VERSION: u8 = 1;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[repr(u8)]
pub enum Status {
    #[default]
    Off,
    Starting,
    Idle,
    Running,
    Success,
    Failed,
    Warning,
    Stale,
    Invalid,
    Oversize,
    Unavailable,
    Disconnected,
    Timeout,
}

impl Status {
    pub fn decode(code: u8) -> Option<Self> {
        use Status::*;
        [
            Off,
            Starting,
            Idle,
            Running,
            Success,
            Failed,
            Warning,
            Stale,
            Invalid,
            Oversize,
            Unavailable,
            Disconnected,
            Timeout,
        ]
        .get(code as usize)
        .copied()
    }
    pub fn key(self) -> &'static str {
        match self {
            Self::Off => "off",
            Self::Starting => "starting",
            Self::Idle => "idle",
            Self::Running => "running",
            Self::Success => "success",
            Self::Failed => "failed",
            Self::Warning => "warning",
            Self::Stale => "stale",
            Self::Invalid => "invalid",
            Self::Oversize => "oversize",
            Self::Unavailable => "unavailable",
            Self::Disconnected => "disconnected",
            Self::Timeout => "timeout",
        }
    }
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Report<'a> {
    schema_version: u8,
    source: &'a str,
    state: &'a str,
    ttl_ms: u32,
}

impl Report<'_> {
    fn state(&self) -> Option<Status> {
        if self.schema_version != VERSION
            || self.source != SOURCE
            || !(1000..=3_600_000).contains(&self.ttl_ms)
        {
            return None;
        }
        [
            Status::Running,
            Status::Success,
            Status::Failed,
            Status::Warning,
        ]
        .into_iter()
        .find(|s| s.key() == self.state)
    }
}

/// Test and portable configurations have their own sibling snapshot.
fn path() -> io::Result<PathBuf> {
    if std::env::var_os("LATTIDE_CONFIG").is_some() {
        let mut name = lattide_config::path().into_os_string();
        name.push(".build.json");
        return Ok(name.into());
    }
    std::env::var_os("LOCALAPPDATA")
        .map(|root| PathBuf::from(root).join("Lattide/build.json"))
        .ok_or_else(|| io::Error::other("缺少 LOCALAPPDATA"))
}

pub fn publish(args: &[&str]) -> Result<(), String> {
    let path = path().map_err(|e| e.to_string())?;
    if args == ["clear"] {
        return match fs::remove_file(path) {
            Ok(()) => Ok(()),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
            Err(e) => Err(e.to_string()),
        };
    }
    let (state, ttl) = match args {
        [state] => (*state, 60),
        [state, seconds] => (
            *state,
            seconds.parse::<u32>().map_err(|_| "有效期应为 1–3600 秒")?,
        ),
        _ => return Err("用法见 lattidectl --help".into()),
    };
    write(&path, state, ttl).map_err(|e| e.to_string())
}

fn write(path: &Path, state: &str, seconds: u32) -> io::Result<()> {
    let report = Report {
        schema_version: VERSION,
        source: SOURCE,
        state,
        ttl_ms: seconds.saturating_mul(1000),
    };
    if report.state().is_none() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "构建状态应为 running、success、failed 或 warning，有效期为 1–3600 秒",
        ));
    }
    let dir = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    fs::create_dir_all(dir)?;
    let mut tmp = tempfile::NamedTempFile::new_in(dir)?;
    serde_json::to_writer(&mut tmp, &report)?;
    tmp.flush()?;
    tmp.persist(path)?;
    Ok(())
}

fn decode(bytes: &[u8], age: Duration) -> Status {
    if bytes.len() > LIMIT {
        return Status::Oversize;
    }
    let Ok(report) = serde_json::from_slice::<Report>(bytes) else {
        return Status::Invalid;
    };
    let Some(state) = report.state() else {
        return Status::Invalid;
    };
    if age >= Duration::from_millis(report.ttl_ms.into()) {
        Status::Stale
    } else {
        state
    }
}

fn read(path: &Path) -> io::Result<Status> {
    let file = match File::open(path) {
        Ok(f) => f,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Status::Idle),
        Err(e) => return Err(e),
    };
    let meta = file.metadata()?;
    if !meta.is_file() {
        return Ok(Status::Invalid);
    }
    if meta.len() > LIMIT as u64 {
        return Ok(Status::Oversize);
    }
    let mut buf = Vec::with_capacity(LIMIT + 1);
    file.take((LIMIT + 1) as u64).read_to_end(&mut buf)?;
    let Ok(age) = SystemTime::now().duration_since(meta.modified()?) else {
        return Ok(Status::Invalid);
    };
    Ok(decode(&buf, age))
}

/// Only the isolated reader calls this. The layout and drawing threads do no file I/O.
pub fn sample() -> Status {
    path().and_then(|p| read(&p)).unwrap_or(Status::Unavailable)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn strict_bounded_snapshot() {
        let valid =
            br#"{"schema_version":1,"source":"local.build","state":"success","ttl_ms":1000}"#;
        assert_eq!(decode(valid, Duration::from_millis(999)), Status::Success);
        assert_eq!(decode(valid, Duration::from_secs(1)), Status::Stale);
        let raw = std::str::from_utf8(valid).unwrap();
        for bad in [
            raw.replace("local.build", "core.focus"),
            raw.replace("success", "timeout"),
            raw.replace(":1,", ":2,"),
            raw.replace("1000", "999"),
            raw.replace("1000", "3600001"),
            raw.replace('}', ",\"action\":\"quit\"}"),
        ] {
            assert_eq!(decode(bad.as_bytes(), Duration::ZERO), Status::Invalid);
        }
        assert_eq!(decode(&[0; LIMIT + 1], Duration::ZERO), Status::Oversize);
        for code in 0..=Status::Timeout as u8 {
            assert_eq!(Status::decode(code).unwrap() as u8, code);
        }
        assert_eq!(Status::decode(255), None);
    }
    #[test]
    fn atomic_latest_value_and_invalid_write_preserves_previous() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("build.json");
        assert_eq!(read(&path).unwrap(), Status::Idle);
        for s in [
            Status::Running,
            Status::Warning,
            Status::Success,
            Status::Failed,
        ] {
            write(&path, s.key(), 60).unwrap();
            assert_eq!(read(&path).unwrap(), s);
        }
        assert!(write(&path, "off", 60).is_err());
        assert!(write(&path, "success", u32::MAX).is_err());
        assert_eq!(read(&path).unwrap(), Status::Failed);
        fs::write(&path, [0; LIMIT + 1]).unwrap();
        assert_eq!(read(&path).unwrap(), Status::Oversize);
    }
}
