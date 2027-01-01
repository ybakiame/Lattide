//! Optional, local review decisions. An index describes a directory, never a grant.
use super::{Catalog, MAX_PACKAGES};
use crate::project::{MAX_FILE, checked_meta, read_text};
use anyhow::{Context, Result, ensure};
use lattide_config::ExtensionRef;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    collections::HashSet,
    fs::File,
    io::{ErrorKind, Write},
    path::Path,
};

const NAME: &str = "lattide-index.toml";

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Status {
    Pending,
    Reviewed,
    Withdrawn,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Entry {
    pub status: Status,
    pub author: String,
    pub source: String,
    #[serde(default)]
    pub reason: String,
    pub extension: ExtensionRef,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Index {
    format: u16,
    pub maintainer: String,
    pub updated: String,
    pub entries: Vec<Entry>,
    #[serde(skip)]
    pub(super) digest: [u8; 32],
}

fn label(value: &str, max: usize) -> bool {
    value.trim() == value
        && value.chars().count() <= max
        && !value.chars().any(|c| {
            c.is_control() || matches!(c, '\u{2028}'..='\u{202e}' | '\u{2066}'..='\u{2069}')
        })
}

impl Index {
    pub(super) fn load(root: &Path) -> Result<Option<Self>> {
        let path = root.join(NAME);
        let meta = match checked_meta(&path) {
            Err(e) if e.kind() == ErrorKind::NotFound => return Ok(None),
            result => result.context("无法访问本地审核索引")?,
        };
        ensure!(meta.is_file(), "审核索引须为普通文件");
        let text = read_text(File::open(path)?).context("无法读取本地审核索引")?;
        let mut index: Self = toml::from_str(&text).context("本地审核索引格式错误")?;
        index.validate()?;
        index.digest = Sha256::digest(text.as_bytes()).into();
        Ok(Some(index))
    }

    fn validate(&self) -> Result<()> {
        ensure!(
            self.format == 1 && self.entries.len() <= MAX_PACKAGES,
            "审核索引需要格式 1，最多 128 项"
        );
        ensure!(label(&self.maintainer, 80), "索引维护者无效");
        if !self.updated.is_empty() {
            let date = self
                .updated
                .parse::<toml::value::Datetime>()
                .context("索引日期应为 YYYY-MM-DD")?;
            ensure!(
                date.date.is_some() && date.time.is_none(),
                "索引日期应为 YYYY-MM-DD"
            );
        }
        let mut seen = HashSet::new();
        for e in &self.entries {
            let r = &e.extension;
            r.validate().map_err(anyhow::Error::msg)?;
            semver::Version::parse(&r.version).context("索引版本无效")?;
            ensure!(seen.insert(&r.revision), "索引内容摘要重复");
            ensure!(
                label(&e.author, 80) && label(&e.source, 256) && label(&e.reason, 160),
                "索引作者、来源或原因无效"
            );
            if e.status != Status::Pending {
                ensure!(
                    !self.maintainer.is_empty()
                        && !self.updated.is_empty()
                        && !e.author.is_empty()
                        && !e.source.is_empty(),
                    "已审或撤回条目须标明维护者、日期、作者及来源"
                );
            }
            ensure!(
                e.status != Status::Withdrawn || !e.reason.is_empty(),
                "请注明撤回原因"
            );
        }
        Ok(())
    }

    pub fn entry(&self, r: &ExtensionRef) -> Option<&Entry> {
        self.entries.iter().find(|e| &e.extension == r)
    }

    pub(super) fn check(&self, r: &ExtensionRef) -> Result<()> {
        let e = self.entry(r).context("未收录或内容与索引不符")?;
        match e.status {
            Status::Reviewed => Ok(()),
            Status::Withdrawn => anyhow::bail!("已撤回 · {}", e.reason),
            Status::Pending => anyhow::bail!("等待审核"),
        }
    }

    /// Keep prior decisions, even tombstones whose package files have been removed.
    pub fn draft(root: &Path, output: &Path) -> Result<Vec<String>> {
        ensure!(
            output.extension().is_some_and(|s| s == "toml"),
            "请选择新的 .toml 文件"
        );
        let catalog = Catalog::scan_all(root)?;
        ensure!(!catalog.truncated, "目录扫描不完整，无法生成索引");
        let mut index = catalog.index.unwrap_or_else(|| Self {
            format: 1,
            maintainer: String::new(),
            updated: String::new(),
            entries: Vec::new(),
            digest: [0; 32],
        });
        for package in catalog.packages {
            if index.entry(&package.extension).is_none() {
                index.entries.push(Entry {
                    status: Status::Pending,
                    author: String::new(),
                    source: String::new(),
                    reason: String::new(),
                    extension: package.extension,
                });
            }
        }
        index.validate()?;
        let text = toml::to_string_pretty(&index)?;
        ensure!(text.len() <= MAX_FILE, "审核索引超过 128 KiB");
        let mut file = tempfile::NamedTempFile::new_in(lattide_config::parent(output))?;
        file.write_all(text.as_bytes())?;
        file.persist_noclobber(output)
            .context("索引写入失败，请选择新文件")?;
        Ok(catalog.issues)
    }
}
