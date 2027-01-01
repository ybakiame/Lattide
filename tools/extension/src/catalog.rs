//! Read-only, non-recursive discovery. Retain metadata, never module bodies or grants.
use crate::{
    archive,
    project::{Project, checked_meta},
};
use anyhow::{Result, ensure};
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
}

impl Package {
    pub fn open(&self) -> Result<Project> {
        let project = read(&self.path)?;
        ensure!(
            project.reference() == self.extension,
            "扩展包已改变，请重新浏览目录"
        );
        Ok(project)
    }
}

fn read(path: &Path) -> Result<Project> {
    ensure!(
        checked_meta(path.parent().unwrap_or(Path::new(".")))?.is_dir(),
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
    pub packages: Vec<Package>,
    pub issues: Vec<String>,
    pub truncated: bool,
}

impl Catalog {
    pub fn scan(root: &Path) -> Result<Self> {
        ensure!(checked_meta(root)?.is_dir(), "请选择扩展包目录");
        let mut catalog = Self::default();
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
