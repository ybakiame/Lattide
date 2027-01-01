use anyhow::{Context, Result, bail, ensure};
use lattide_config::{
    ExtensionProtocol, WidgetPermission, WidgetSetting, validate_widget_settings,
};
use serde::Deserialize;
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    io::Read,
    path::Path,
};

pub const ENTRY: &str = "index.tsx";
const MANIFEST: &str = "manifest.toml";
const README: &str = "README.md";
pub const MAX_FILES: usize = 128;
pub const MAX_TOTAL: usize = 1024 * 1024;
pub(crate) const MAX_FILE: usize = 128 * 1024;
pub type Files = BTreeMap<String, String>;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Manifest {
    pub id: String,
    pub name: String,
    pub version: String,
    api: u16,
    entry: String,
    #[serde(default)]
    pub permissions: Vec<WidgetPermission>,
    #[serde(default)]
    pub hover_popup: bool,
    #[serde(default)]
    pub settings: Vec<WidgetSetting>,
    #[serde(default)]
    pub assets: Vec<String>,
}

fn check_segment(part: &str) -> Result<()> {
    let stem = part.split('.').next().unwrap().to_ascii_lowercase();
    ensure!(
        !part.is_empty()
            && !part.starts_with('.')
            && !part.ends_with('.')
            && part.len() <= 80
            && part
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || b"_-.".contains(&c))
            && !matches!(
                stem.as_str(),
                "aux" | "con" | "nul" | "prn" | "node_modules"
            )
            && !matches!(
                stem.as_bytes(),
                [b'c', b'o', b'm', b'0'..=b'9'] | [b'l', b'p', b't', b'0'..=b'9']
            ),
        "文件名无效或保留 {part:?}"
    );
    Ok(())
}

fn check_id(id: &str) -> Result<()> {
    check_segment(id)?;
    ensure!(
        id.contains('.')
            && id
                .split('.')
                .all(|s| s.starts_with(|c: char| c.is_ascii_lowercase())
                    && s.bytes()
                        .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'-')),
        "扩展 ID 应为小写域名形式，如 com.example.clock"
    );
    Ok(())
}

pub fn check_path(name: &str) -> Result<()> {
    ensure!(
        name.len() <= 180 && name.split('/').count() <= 12,
        "路径过长或过深"
    );
    for part in name.split('/') {
        check_segment(part)?;
    }
    Ok(())
}

pub fn resolve(from: &str, spec: &str) -> Result<String> {
    ensure!(
        spec.starts_with("./") || spec.starts_with("../"),
        "只允许包内相对导入 {spec:?}"
    );
    ensure!(
        spec.ends_with(".tsx") || spec.ends_with(".ts"),
        "请写明 .ts 或 .tsx 后缀 {spec:?}"
    );
    let mut parts: Vec<_> = from.split('/').collect();
    parts.pop();
    for part in spec.split('/') {
        match part {
            "." => (),
            ".." => {
                ensure!(parts.pop().is_some(), "导入超出项目目录 {spec:?}");
            }
            _ => {
                check_segment(part)?;
                parts.push(part);
            }
        }
    }
    let path = parts.join("/");
    check_path(&path)?;
    Ok(path)
}

pub fn read_text(reader: impl Read) -> Result<String> {
    let mut text = String::new();
    reader.take(MAX_FILE as u64 + 1).read_to_string(&mut text)?;
    ensure!(text.len() <= MAX_FILE, "单文件超过 128 KiB");
    Ok(text)
}

pub(crate) fn checked_meta(path: &Path) -> std::io::Result<fs::Metadata> {
    let meta = path.symlink_metadata()?;
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        if meta.file_attributes() & 0x400 != 0 {
            return Err(std::io::Error::other("拒绝重解析点"));
        }
    }
    if meta.is_symlink() {
        return Err(std::io::Error::other("拒绝符号链接"));
    }
    Ok(meta)
}

pub struct Project {
    pub manifest: Manifest,
    pub files: Files,
}

impl Project {
    pub fn create(dir: &Path, id: &str) -> Result<()> {
        Self::template(id)?.publish(dir)
    }

    pub fn template(id: &str) -> Result<Self> {
        check_id(id)?;
        let files = Files::from([
            (
                MANIFEST.into(),
                format!(
                    "id = \"{id}\"\nname = \"Clock\"\nversion = \"1.0.0\"\napi = {}\nentry = \"index.tsx\"\npermissions = []\n",
                    ExtensionProtocol::CURRENT.api
                ),
            ),
            (ENTRY.into(), include_str!("../template/index.tsx").into()),
            (README.into(), include_str!("../template/README.md").into()),
        ]);
        Self::from_files(files)
    }

    pub fn from_source(path: &Path) -> Result<Self> {
        if path.file_name().is_some_and(|n| n == MANIFEST) {
            Self::from_dir(path.parent().context("扩展目录不存在")?)
        } else {
            crate::catalog::open_package(path)
        }
    }

    pub fn from_dir(root: &Path) -> Result<Self> {
        ensure!(checked_meta(root)?.is_dir(), "请选择工程目录");
        Self::load(|name| Self::read_source(root, name))
    }

    /// Compare bytes, not timestamps. A dependency graph can only change
    /// when a known input changes or the optional README appears.
    pub fn unchanged(&self, root: &Path) -> bool {
        if !checked_meta(root).is_ok_and(|meta| meta.is_dir()) {
            return false;
        }
        self.files.iter().all(|(name, text)|
            matches!(Self::read_source(root, name), Ok(Some(value)) if value == *text))
            && (self.files.contains_key(README) || matches!(Self::read_source(root, README), Ok(None)))
    }

    fn read_source(root: &Path, name: &str) -> Result<Option<String>> {
        check_path(name)?;
        let mut path = root.to_owned();
        for segment in name.split('/') {
            path.push(segment);
            match checked_meta(&path) {
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
                Err(e) => return Err(e.into()),
                Ok(meta) if meta.is_dir() => continue,
                Ok(meta) => ensure!(meta.is_file(), "只支持普通文件"),
            }
        }
        Ok(Some(crate::assets::read(name, fs::File::open(path)?)?))
    }

    pub fn from_files(mut files: Files) -> Result<Self> {
        ensure!(
            files.len() <= MAX_FILES
                && files
                    .iter()
                    .all(|(k, v)| crate::assets::bytes(k, v).is_ok_and(|b| b.len() <= MAX_FILE)),
            "文件数量或大小超限"
        );
        let project = Self::load(|name| Ok(files.remove(name)))?;
        if let Some(name) = files.keys().next() {
            bail!("包内含未引用文件 {name:?}");
        }
        Ok(project)
    }

    fn load(mut read: impl FnMut(&str) -> Result<Option<String>>) -> Result<Self> {
        let raw = read(MANIFEST)?.context("缺少 manifest.toml")?;
        let manifest = Manifest::parse(&raw).context(MANIFEST)?;
        let mut files = Files::from([(MANIFEST.into(), raw)]);
        if let Some(doc) = read(README)? {
            files.insert(README.into(), doc);
        }
        let mut total: usize = files.values().map(String::len).sum();
        let mut pending = BTreeSet::from([ENTRY.to_owned()]);
        pending.extend(manifest.assets.iter().cloned());
        let mut names = BTreeMap::new();
        while let Some(name) = pending.pop_first() {
            if files.contains_key(&name) {
                continue;
            }
            for (i, _) in name
                .match_indices('/')
                .chain(std::iter::once((name.len(), "")))
            {
                let part = &name[..i];
                if let Some(prev) = names.insert(part.to_ascii_lowercase(), part.to_string()) {
                    ensure!(prev == part, "文件名大小写冲突 {part} 和 {prev}");
                }
            }
            let src = read(&name)
                .with_context(|| name.clone())?
                .with_context(|| format!("缺少 {name}"))?;
            total += crate::assets::bytes(&name, &src)?.len();
            ensure!(
                files.len() < MAX_FILES && total <= MAX_TOTAL,
                "项目超过 128 个文件或 1 MiB"
            );
            if crate::assets::is_image(&name) {
                crate::assets::decode(&name, &src).with_context(|| name.clone())?;
                files.insert(name, src);
                continue;
            }
            let deps = crate::imports::imports(&name, &src).with_context(|| name.clone())?;
            files.insert(name, src);
            pending.extend(deps.into_iter().filter(|dep| !files.contains_key(dep)));
            ensure!(
                pending.len() + files.len() <= MAX_FILES,
                "项目超过 128 个文件"
            );
        }
        Ok(Self { manifest, files })
    }

    pub fn write_to(&self, dir: &Path) -> Result<()> {
        for (name, text) in &self.files {
            let file = dir.join(name);
            fs::create_dir_all(file.parent().unwrap())?;
            std::io::Write::write_all(
                &mut fs::File::create_new(file)?,
                &crate::assets::bytes(name, text)?,
            )?;
        }
        Ok(())
    }

    pub fn publish(&self, dir: &Path) -> Result<()> {
        let parent = dir.parent().context("需要新目录名称")?;
        fs::create_dir_all(parent)?;
        let tmp = tempfile::tempdir_in(parent)?;
        self.write_to(tmp.path())?;
        ensure!(!dir.try_exists()?, "目标目录已存在 {}", dir.display());
        fs::rename(tmp.path(), dir)?;
        Ok(())
    }
}

impl Manifest {
    pub fn parse(raw: &str) -> Result<Self> {
        let manifest: Manifest = toml::from_str(raw).context("manifest.toml 无效")?;
        check_id(&manifest.id)?;
        let mut assets = BTreeSet::new();
        ensure!(manifest.assets.len() <= 8, "最多声明 8 个包内图片资源");
        for name in &manifest.assets {
            crate::assets::check_name(name)?;
            ensure!(assets.insert(name.to_ascii_lowercase()), "资源路径重复");
        }
        ensure!(
            manifest.api == ExtensionProtocol::CURRENT.api,
            "manifest.toml 请求 API {}，当前支持 API {}，请检查扩展与工具版本",
            manifest.api,
            ExtensionProtocol::CURRENT.api
        );
        ensure!(manifest.entry == ENTRY, "manifest.toml 入口必须是 {ENTRY}");
        ensure!(
            !manifest.name.trim().is_empty()
                && manifest.name.chars().count() <= 64
                && !manifest.name.contains(char::is_control),
            "扩展名称无效"
        );
        ensure!(manifest.version.len() <= 128, "扩展版本过长");
        semver::Version::parse(&manifest.version).context("版本无效")?;
        WidgetPermission::validate(&manifest.permissions).map_err(anyhow::Error::msg)?;
        validate_widget_settings(&manifest.settings, &Default::default())
            .map_err(anyhow::Error::msg)?;

        Ok(manifest)
    }
    pub fn reference(&self, files: &Files) -> lattide_config::ExtensionRef {
        use sha2::{Digest, Sha256};
        let mut hash = Sha256::new();
        for (name, text) in files {
            for part in [name, text] {
                hash.update((part.len() as u64).to_le_bytes());
                hash.update(part.as_bytes());
            }
        }
        lattide_config::ExtensionRef {
            id: self.id.clone(),
            version: self.version.clone(),
            permissions: self.permissions.clone(),
            hover_popup: self.hover_popup,
            revision: format!("{:x}", hash.finalize()),
        }
    }
}

impl Project {
    pub fn reference(&self) -> lattide_config::ExtensionRef {
        self.manifest.reference(&self.files)
    }

    pub fn store(&self, config: &Path) -> Result<lattide_config::ExtensionRef> {
        fs::create_dir_all(lattide_config::parent(config))?;
        let _lock = lattide_config::lock_directory(config).map_err(anyhow::Error::msg)?;
        self.store_locked(config).map(|(r, _)| r)
    }

    /// Caller holds the shared configuration lock. Report ownership of newly
    /// created snapshots so a failed batch never removes a pre-existing copy.
    pub(crate) fn store_locked(
        &self,
        config: &Path,
    ) -> Result<(lattide_config::ExtensionRef, bool)> {
        let reference = self.reference();
        let dir = reference.directory(config).map_err(anyhow::Error::msg)?;
        let parent = dir.parent().unwrap();
        for folder in [parent.parent().unwrap(), parent] {
            if !folder.try_exists()? {
                fs::create_dir(folder)?
            }
            ensure!(checked_meta(folder)?.is_dir(), "无效的扩展存储路径");
        }
        let exists = dir.try_exists()?;
        if exists {
            ensure!(
                Self::from_dir(&dir)?.files == self.files,
                "扩展目录已被外部修改"
            );
        } else {
            let temp = tempfile::tempdir_in(parent)?;
            self.write_to(temp.path())?;
            fs::write(
                temp.path().join(crate::installed::OWNER),
                crate::installed::owner(config)?,
            )?;
            fs::rename(temp.path(), &dir)?;
        }
        Ok((reference, !exists))
    }
}
