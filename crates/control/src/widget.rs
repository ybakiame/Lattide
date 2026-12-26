//! A granted channel holds one latest value. Reports contain no actions or paths.
use crate::{build::Status, snapshot_file as file};
use lattide_config::{BuildSource, Config};
use serde::{Deserialize, Serialize};
use std::{io, path::PathBuf, time::Duration};

const VERSION: u8 = 1;
const LIMIT: usize = 2048;
pub(crate) const VALUE_BYTES: usize = 128;
pub(crate) const DETAIL_BYTES: usize = 512;

#[derive(Default, Clone, Debug, PartialEq, Eq)]
pub struct Sample {
    pub value: String,
    pub detail: String,
    pub percent: Option<u8>,
    pub status: Status,
}

fn valid_text(text: &str, max: usize) -> bool {
    text.len() <= max
        && !text.chars().any(|c| {
            c.is_control() || matches!(c, '\u{2028}'..='\u{202e}' | '\u{2066}'..='\u{2069}')
        })
}

impl Sample {
    pub(crate) fn valid(&self) -> bool {
        !self.value.trim().is_empty()
            && valid_text(&self.value, VALUE_BYTES)
            && valid_text(&self.detail, DETAIL_BYTES)
            && self.percent.is_none_or(|n| n <= 100)
            && self.status.publishable()
    }
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Report {
    schema_version: u8,
    source: String,
    ttl_ms: u32,
    status: String,
    value: String,
    #[serde(default)]
    detail: String,
    percent: Option<u8>,
}

impl Report {
    fn parse(source: BuildSource, value: &str, args: &[&str]) -> Result<Self, String> {
        let mut detail = None;
        let mut status = None;
        let mut percent = None;
        let mut ttl = None;
        for pair in args.chunks(2) {
            let [option, arg] = pair else {
                return Err("选项缺少参数".into());
            };
            match *option {
                "--detail" if detail.is_none() => detail = Some(*arg),
                "--status" if status.is_none() => status = Some(*arg),
                "--percent" if percent.is_none() => {
                    percent = Some(
                        arg.parse::<u8>()
                            .ok()
                            .filter(|n| *n <= 100)
                            .ok_or("百分比应为 0–100")?,
                    )
                }
                "--ttl" if ttl.is_none() => {
                    ttl = Some(
                        arg.parse::<u32>()
                            .ok()
                            .filter(|n| (1..=3600).contains(n))
                            .ok_or("有效期应为 1–3600 秒")?,
                    )
                }
                _ => return Err("重复或未知的选项，请查看 lattidectl --help".into()),
            }
        }
        let report = Self {
            schema_version: VERSION,
            source: source.name(),
            value: value.into(),
            detail: detail.unwrap_or_default().into(),
            percent,
            status: status.unwrap_or("success").into(),
            ttl_ms: ttl.unwrap_or(60) * 1000,
        };
        if Status::published(&report.status).is_none() {
            return Err("状态应为 running、success、failed 或 warning".into());
        }
        report
            .sample(source)
            .map_err(|_| "值和详情应为单行 UTF-8 文本（上限 128 和 512 字节），值不能为空")?;
        Ok(report)
    }

    fn sample(&self, source: BuildSource) -> Result<Sample, Status> {
        if self.schema_version != VERSION {
            return Err(Status::Incompatible);
        }
        if BuildSource::parse(&self.source) != Ok(source) {
            return Err(Status::Denied);
        }
        let sample = Sample {
            value: self.value.clone(),
            detail: self.detail.clone(),
            percent: self.percent,
            status: Status::published(&self.status).ok_or(Status::Invalid)?,
        };
        if !(1000..=3_600_000).contains(&self.ttl_ms) || !sample.valid() {
            return Err(Status::Invalid);
        }
        Ok(sample)
    }
}

// The canonical eight bytes are encoded as hex, never interpolated as path components.
fn filename(source: BuildSource) -> String {
    format!("widget-{:016x}.json", u64::from_be_bytes(source.bytes()))
}

pub fn publish(args: &[&str]) -> Result<(), String> {
    publish_with(&file::config()?, args, file::path)
}

fn publish_with(
    config: &Config,
    args: &[&str],
    path: impl FnOnce(&str) -> io::Result<PathBuf>,
) -> Result<(), String> {
    let [op, name, rest @ ..] = args else {
        return Err("用法见 lattidectl --help".into());
    };
    let source = BuildSource::parse(name)?;
    if !config.source_enabled(source) {
        return Err("小组件来源未获授权，请检查 external_enabled 和 widget_sources".into());
    }
    let path = path(&filename(source)).map_err(|e| e.to_string())?;
    match (*op, rest) {
        ("clear", []) => file::clear(&path),
        ("publish", [value, options @ ..]) => {
            let report = Report::parse(source, value, options)?;
            file::replace(&path, &report).map_err(|e| e.to_string())
        }
        _ => Err("用法见 lattidectl --help".into()),
    }
}

pub(crate) fn read(source: BuildSource) -> Result<(Sample, u32, u64), Status> {
    let path = file::path(&filename(source)).map_err(|_| Status::Unavailable)?;
    decode(source, file::read(&path, LIMIT)?)
}

fn decode(source: BuildSource, snapshot: file::FileSnapshot) -> Result<(Sample, u32, u64), Status> {
    let report: Report = serde_json::from_slice(&snapshot.bytes).map_err(|_| Status::Invalid)?;
    let sample = report.sample(source)?;
    let updated = snapshot
        .modified
        .as_secs()
        .try_into()
        .map_err(|_| Status::Invalid)?;
    let ttl = Duration::from_millis(report.ttl_ms.into());
    if snapshot.age >= ttl {
        return Ok((
            Sample {
                status: Status::Stale,
                ..Default::default()
            },
            updated,
            0,
        ));
    }
    Ok((
        sample,
        updated,
        (snapshot.modified + ttl).as_millis() as u64,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn independent_atomic_snapshots_follow_grants_for_publish_and_clear() {
        let dir = tempfile::tempdir().unwrap();
        let mut c = Config::parse(
            "gap=8\ncolumn_width=45\nbar=true\nwidget_sources=['local.ci','local.jobs']",
        )
        .unwrap();
        let ci = BuildSource::parse("local.ci").unwrap();
        let jobs = BuildSource::parse("local.jobs").unwrap();
        let publish = |c: &Config, args: &[&str]| publish_with(c, args, |f| Ok(dir.path().join(f)));
        let read = |s| decode(s, file::read(&dir.path().join(filename(s)), LIMIT)?);
        assert_eq!(filename(ci), "widget-6369000000000000.json");
        assert_eq!(read(ci), Err(Status::Idle));
        publish(
            &c,
            &[
                "publish",
                "local.ci",
                "构建中",
                "--status",
                "running",
                "--detail",
                "step \"3\"",
                "--percent",
                "73",
                "--ttl",
                "3600",
            ],
        )
        .unwrap();
        publish(&c, &["publish", "local.jobs", "2"]).unwrap();
        assert_eq!(
            read(ci).unwrap().0,
            Sample {
                value: "构建中".into(),
                detail: "step \"3\"".into(),
                percent: Some(73),
                status: Status::Running
            }
        );
        let second = read(jobs).unwrap();
        assert_eq!(second.0.status, Status::Success);
        assert_eq!(second.0.percent, None);
        assert!(publish(&c, &["publish", "local.jobs", "bad", "--status", "invalid"]).is_err());
        publish(&c, &["clear", "local.ci"]).unwrap();
        assert_eq!(read(ci), Err(Status::Idle));
        c.widget_sources.retain(|s| *s == jobs);
        for name in [
            "local.ci",
            "local.build",
            "core.focus",
            "local.a/",
            "../jobs",
        ] {
            assert!(publish(&c, &["clear", name]).is_err());
            assert!(publish(&c, &["publish", name, "invalid"]).is_err());
        }
        c.external_enabled = false;
        assert!(publish(&c, &["clear", "local.jobs"]).is_err());
        assert!(publish(&c, &["publish", "local.jobs", "invalid"]).is_err());
        assert_eq!(read(jobs).unwrap(), second);
        fs::write(dir.path().join(filename(jobs)), [0; LIMIT + 1]).unwrap();
        assert_eq!(read(jobs), Err(Status::Oversize));
    }

    #[test]
    fn strict_cli_and_utf8_limits() {
        let parse =
            |value: &str, options: &[&str]| Report::parse(BuildSource::DEFAULT, value, options);
        for options in [
            &["--detail"][..],
            &["--ttl", "0"],
            &["--ttl", "3601"],
            &["--percent", "101"],
            &["--percent", "-1"],
            &["--status", "stale"],
            &["--status", "failed", "--status", "success"],
            &["--action", "quit"],
            &["--path", "x"],
            &["--detail", "\u{202e}abc"],
            &["--detail", &"x".repeat(513)],
        ] {
            assert!(parse("value", options).is_err());
        }
        for value in ["", "  ", "a\nb", "x\0y", &"界".repeat(43)] {
            assert!(parse(value, &[]).is_err());
        }
        let max = parse(
            &"\\".repeat(128),
            &[
                "--detail",
                &"\"".repeat(512),
                "--ttl",
                "3600",
                "--percent",
                "100",
            ],
        )
        .unwrap();
        assert!(serde_json::to_vec(&max).unwrap().len() <= LIMIT);
    }

    #[test]
    fn corrupt_stale_and_wrong_channel_reports_never_yield_content() {
        let ci = BuildSource::parse("local.ci").unwrap();
        let text = r#"{"schema_version":1,"source":"local.ci","value":"secret","status":"failed","ttl_ms":1000,"percent":12}"#;
        let read = |body: &str, age| {
            decode(
                ci,
                file::FileSnapshot {
                    bytes: body.as_bytes().to_vec(),
                    age: Duration::from_millis(age),
                    modified: Duration::from_secs(15),
                },
            )
        };
        assert_eq!(read(text, 999).unwrap().0.value, "secret");
        assert_eq!(
            read(text, 1000).unwrap(),
            (
                Sample {
                    status: Status::Stale,
                    ..Default::default()
                },
                15,
                0
            )
        );
        assert_eq!(
            read(&text.replace("local.ci", "local.x"), 0),
            Err(Status::Denied)
        );
        assert_eq!(
            read(&text.replace(":1,", ":2,"), 0),
            Err(Status::Incompatible)
        );
        for bad in [
            text.replace('}', r#","action":"quit"}"#),
            text.replace('}', r#","source":"local.ci"}"#),
            text.replace("1000", "999"),
            text.replace("failed", "starting"),
            text.replace("12", "101"),
            text.replace("secret", "\\u0000"),
            text.replace("secret", &"x".repeat(129)),
        ] {
            assert_eq!(read(&bad, 0), Err(Status::Invalid));
        }
    }
}
