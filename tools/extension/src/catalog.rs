//! Read-only, non-recursive discovery. Retain metadata, never module bodies or grants.
mod index;
use crate::{
    archive,
    project::{Project, checked_meta},
};
use anyhow::{Result, ensure};
pub use index::{Entry, Index, Status};
use lattide_config::ExtensionRef;
use semver::Version;
use serde::Serialize;
use std::{
    fs,
    path::{Path, PathBuf},
};

const MAX_ENTRIES: usize = 4096;
const MAX_PACKAGES: usize = 128;

#[derive(Clone, Debug, Serialize)]
pub struct Package {
    pub path: PathBuf,
    pub name: String,
    pub extension: ExtensionRef,
    #[serde(skip)]
    index_digest: Option<[u8; 32]>,
}

impl Package {
    pub fn open(&self) -> Result<Project> {
        let project = read(&self.path)?;
        ensure!(
            project.reference() == self.extension,
            "扩展包已改变，请重新浏览目录"
        );
        let index = Index::load(lattide_config::parent(&self.path))?;
        ensure!(
            index.as_ref().map(|i| i.digest) == self.index_digest,
            "审核索引已改变，请重新浏览目录"
        );
        if let Some(index) = index {
            index.check(&self.extension)?;
        }
        Ok(project)
    }
}

pub fn open_package(path: &Path) -> Result<Project> {
    let project = read(path)?;
    if let Some(index) = Index::load(lattide_config::parent(path))? {
        index.check(&project.reference())?;
    }
    Ok(project)
}

fn read(path: &Path) -> Result<Project> {
    ensure!(
        checked_meta(lattide_config::parent(path))?.is_dir(),
        "无效的包目录"
    );
    ensure!(checked_meta(path)?.is_file(), "只接受普通文件");
    ensure!(path.to_str().is_some(), "文件路径不是有效的 Unicode");
    archive::open(path).map_err(|e| {
        if e.is::<zip::result::ZipError>() {
            anyhow::anyhow!("压缩包损坏或格式不受支持")
        } else {
            e
        }
    })
}

#[derive(Debug, Serialize, Default)]
pub struct Catalog {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub index: Option<Index>,
    pub packages: Vec<Package>,
    pub issues: Vec<String>,
    pub truncated: bool,
}

impl Catalog {
    pub fn scan(root: &Path) -> Result<Self> {
        let mut catalog = Self::scan_all(root)?;
        if let Some(index) = &catalog.index {
            for e in &index.entries {
                let r = &e.extension;
                if e.status == Status::Withdrawn {
                    catalog.issues.push(format!(
                        "{} {} · {} · 已撤回 · {}",
                        r.id,
                        r.version,
                        &r.revision[..10],
                        e.reason
                    ));
                } else if !catalog.truncated
                    && e.status == Status::Reviewed
                    && !catalog.packages.iter().any(|p| &p.extension == r)
                {
                    catalog.issues.push(format!(
                        "{} {} · 缺少已审包 {}",
                        r.id,
                        r.version,
                        &r.revision[..10]
                    ));
                }
            }
            catalog.packages.retain(|p| {
                if let Err(error) = index.check(&p.extension) {
                    if index
                        .entry(&p.extension)
                        .is_none_or(|e| e.status != Status::Withdrawn)
                    {
                        catalog.issues.push(format!(
                            "{} · {error}",
                            p.path.file_name().unwrap().to_string_lossy()
                        ));
                    }
                    return false;
                }
                true
            });
            catalog.issues.sort();
        }
        Ok(catalog)
    }

    fn scan_all(root: &Path) -> Result<Self> {
        ensure!(checked_meta(root)?.is_dir(), "请选择扩展包目录");
        let mut catalog = Self {
            index: Index::load(root)?,
            ..Self::default()
        };
        let mut valid = Vec::new();
        let mut count = 0;
        for (n, item) in fs::read_dir(root)?.enumerate() {
            if n >= MAX_ENTRIES {
                catalog.truncated = true;
                break;
            }
            let path = match item {
                Ok(entry) => entry.path(),
                Err(error) => {
                    catalog.issues.push(error.to_string());
                    continue;
                }
            };
            if !path
                .extension()
                .is_some_and(|s| s.eq_ignore_ascii_case("lattide"))
            {
                continue;
            }
            if count >= MAX_PACKAGES {
                catalog.truncated = true;
                break;
            }
            count += 1;
            match read(&path) {
                Ok(project) => {
                    let extension = project.reference();
                    let version = Version::parse(&extension.version)?;
                    let package = Package {
                        path,
                        name: project.manifest.name,
                        index_digest: catalog.index.as_ref().map(|i| i.digest),
                        extension,
                    };
                    valid.push((version, package));
                }
                Err(e) => catalog.issues.push(
                    format!("{} · {e:#}", path.file_name().unwrap().to_string_lossy())
                        .chars()
                        .take(360)
                        .collect(),
                ),
            }
        }
        valid.sort_by(|(a, x), (b, y)| {
            x.extension
                .id
                .cmp(&y.extension.id)
                .then_with(|| b.cmp_precedence(a))
                .then_with(|| x.path.cmp(&y.path))
        });
        catalog.packages = valid.into_iter().map(|(_, p)| p).collect();
        catalog.issues.sort();
        Ok(catalog)
    }
}
