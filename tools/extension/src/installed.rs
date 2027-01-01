//! Only retire intact, application-owned snapshots. Imports and authoring
//! directories are never candidates. All writers share the config directory lock.
use crate::project::{Project, checked_meta};
use anyhow::{Context, Result, ensure};
use lattide_config::{Config, ExtensionRef};
use std::{collections::BTreeSet, fs, path::Path};

pub(crate) const OWNER: &str = ".lattide-owner";

pub(crate) fn owner(config: &Path) -> Result<&str> {
    config
        .file_name()
        .and_then(|s| s.to_str())
        .context("配置文件名无效")
}

fn refs(c: &Config) -> impl Iterator<Item = &ExtensionRef> {
    c.custom_widgets.iter().filter_map(|w| w.extension.as_ref())
}

fn same(a: &ExtensionRef, b: &ExtensionRef) -> bool {
    a.id == b.id && a.revision == b.revision
}

fn intact(root: &Path, files: &mut BTreeSet<std::path::PathBuf>) -> Result<()> {
    for item in fs::read_dir(root)? {
        let path = item?.path();
        let meta = checked_meta(&path)?;
        if meta.is_dir() {
            ensure!(
                files.iter().any(|file| file.starts_with(&path)),
                "存在额外目录"
            );
            intact(&path, files)?;
        } else {
            ensure!(meta.is_file() && files.remove(&path), "存在额外文件");
        }
    }
    Ok(())
}

fn owned(config: &Path, dir: &Path) -> Result<Project> {
    ensure!(checked_meta(dir)?.is_dir());
    let marker = dir.join(OWNER);
    let meta = checked_meta(&marker)?;
    ensure!(meta.is_file() && meta.len() <= 1024 && fs::read_to_string(&marker)? == owner(config)?);
    let project = Project::from_dir(dir)?;
    let r = project.reference();
    ensure!(r.directory(config).map_err(anyhow::Error::msg)? == dir);
    let mut files = project
        .files
        .keys()
        .map(|name| dir.join(name))
        .collect::<BTreeSet<_>>();
    files.insert(marker);
    intact(dir, &mut files)?;
    ensure!(files.is_empty());
    Ok(project)
}

// Multiple config files can share the extensions directory.
fn protected(config: &Path, current: &Config) -> Result<BTreeSet<(String, String)>> {
    let mut live = BTreeSet::new();
    let mut include = |c: &Config| live.extend(refs(c).map(|r| (r.id.clone(), r.revision.clone())));
    include(current);
    for item in fs::read_dir(lattide_config::parent(config))? {
        let path = item?.path();
        if path.file_name() == config.file_name()
            || !path
                .extension()
                .is_some_and(|s| s.eq_ignore_ascii_case("toml"))
        {
            continue;
        }
        let meta = checked_meta(&path)?;
        ensure!(meta.is_file() && meta.len() <= 8 * 1024 * 1024);
        let text = fs::read_to_string(path)?;
        if text.contains("custom_widgets") {
            include(&Config::parse(&text).map_err(anyhow::Error::msg)?);
        }
    }
    Ok(live)
}

fn retire(
    config: &Path,
    dir: &Path,
    apply: bool,
    live: &BTreeSet<(String, String)>,
) -> Result<bool> {
    let Some((id, rev)) = dir
        .parent()
        .and_then(Path::file_name)
        .and_then(|s| s.to_str())
        .zip(dir.file_name().and_then(|s| s.to_str()))
    else {
        return Ok(false);
    };
    if rev.len() != 64 || live.contains(&(id.into(), rev.into())) || owned(config, dir).is_err() {
        return Ok(false);
    }
    if apply {
        // Rename within the same parent before deleting. A later install at
        // the original name can never be removed by this operation.
        let stage = tempfile::tempdir_in(dir.parent().unwrap())?;
        let old = stage.path().join("retired");
        fs::rename(dir, &old)?;
        stage.close()?;
    }
    Ok(true)
}

/// A manual sweep also finds abandoned imports that were never saved.
pub fn prune(config: &Path, apply: bool) -> Result<Vec<std::path::PathBuf>> {
    let _lock = lattide_config::lock_directory(config).map_err(anyhow::Error::msg)?;
    let c = Config::parse(&fs::read_to_string(config)?).map_err(anyhow::Error::msg)?;
    let live = protected(config, &c)?;
    let root = lattide_config::parent(config).join("extensions");
    let mut removed = Vec::new();
    if !root.try_exists()? {
        return Ok(removed);
    }
    ensure!(checked_meta(&root)?.is_dir());
    for item in fs::read_dir(root)? {
        let folder = item?.path();
        if !checked_meta(&folder).is_ok_and(|m| m.is_dir()) {
            continue;
        }
        for rev in fs::read_dir(&folder)? {
            let path = rev?.path();
            if retire(config, &path, apply, &live)? {
                removed.push(path)
            }
        }
    }
    removed.sort();
    Ok(removed)
}

pub fn save(path: &Path, src: &str, next: &Config) -> Result<String, String> {
    save_with_packages(path, src, next, &[])
}

/// Install only packages still referenced by the draft. Re-open the exact
/// selection including its index, then commit the configuration under one lock.
pub fn save_with_packages(
    path: &Path,
    src: &str,
    next: &Config,
    packages: &[crate::catalog::Package],
) -> Result<String, String> {
    let before = Config::parse(src)?;
    let lock = lattide_config::lock_directory(path)?;
    if !packages.is_empty() && fs::read_to_string(path).map_err(|e| e.to_string())? != src {
        return Err("文件已更改，请重新加载".into());
    }
    let mut created = Vec::new();
    let result = (|| {
        for package in packages {
            if !next.custom_widgets.iter().any(|w| {
                w.extension.as_ref() == Some(&package.extension)
                    && before.custom(w.id).and_then(|old| old.extension.as_ref())
                        != w.extension.as_ref()
            }) {
                continue;
            }
            if next.custom_widgets.iter().any(|w| {
                w.extension.as_ref() == Some(&package.extension)
                    && w.script_enabled
                    && !before
                        .custom(w.id)
                        .is_some_and(|old| old.extension == w.extension && old.script_enabled)
            }) {
                return Err("请先保存新实例，再单独预览和授权。".into());
            }
            let project = package
                .open()
                .map_err(|e| format!("无法补齐 {} · {e:#}", package.name))?;
            let (r, new) = project
                .store_locked(path)
                .map_err(|e| format!("无法安装 {} · {e:#}", package.name))?;
            if new {
                created.push(r);
            }
        }
        validate_snapshots(path, &before, next)?;
        lock.save(src, next)
    })();
    if result.is_err()
        && !created.is_empty()
        && let Ok(text) = fs::read_to_string(path)
        && let Ok(current) = Config::parse(&text)
    {
        cleanup(path, &current, created.iter());
    }
    let saved = result?;
    cleanup(
        path,
        next,
        refs(&before).filter(|r| !refs(next).any(|n| same(r, n))),
    );
    Ok(saved)
}

fn validate_snapshots(path: &Path, before: &Config, next: &Config) -> Result<(), String> {
    for w in &next.custom_widgets {
        let Some(r) = &w.extension else { continue };
        let prev = before.custom(w.id);
        if prev.is_some_and(|old| {
            old.extension.as_ref() == Some(r) && (!w.script_enabled || old.script_enabled)
        }) {
            continue;
        }
        let folder = r.directory(path)?;
        let project =
            Project::from_dir(&folder).map_err(|e| format!("无法验证扩展 {} · {e:#}", r.id))?;
        if project.reference() != *r || project.manifest.settings != w.settings {
            return Err(format!("扩展 {} 已被修改，请重新导入", r.id));
        }
    }
    Ok(())
}

// Cleanup must never turn a committed save into a reported failure.
fn cleanup<'a>(path: &Path, next: &Config, retired: impl Iterator<Item = &'a ExtensionRef>) {
    let mut retired = retired.peekable();
    if retired.peek().is_some()
        && let Ok(live) = protected(path, next)
    {
        for r in retired {
            if let Ok(dir) = r.directory(path)
                && dir
                    .ancestors()
                    .skip(1)
                    .take(2)
                    .all(|p| checked_meta(p).is_ok_and(|m| m.is_dir()))
                && let Err(e) = retire(path, &dir, true, &live)
            {
                eprintln!("扩展快照回收失败 · {e}");
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn player() -> Project {
        Project::from_dir(&Path::new(env!("CARGO_MANIFEST_DIR")).join("examples/now-playing"))
            .unwrap()
    }
    #[test]
    fn panel_examples_require_explicit_grants_and_release_the_last_snapshot() {
        for name in ["now-playing", "control-center", "system-monitor"] {
            let root = tempfile::tempdir().unwrap();
            let path = root.path().join("private.toml");
            let source = lattide_config::open(&path).unwrap();
            let mut config = Config::parse(&source).unwrap();
            let project = Project::from_dir(
                &Path::new(env!("CARGO_MANIFEST_DIR"))
                    .join("examples")
                    .join(name),
            )
            .unwrap();
            let reference = project.store(&path).unwrap();
            let dir = reference.directory(&path).unwrap();
            let id = config
                .add_extension(reference, project.manifest.name, project.manifest.settings)
                .unwrap();
            assert!(!config.custom(id).unwrap().script_enabled);
            let mut source = save(&path, &source, &config).unwrap();
            for granted in [true, false] {
                config.custom_mut(id).unwrap().script_enabled = granted;
                source = save(&path, &source, &config).unwrap();
                config = Config::parse(&fs::read_to_string(&path).unwrap()).unwrap();
                assert_eq!(config.custom(id).unwrap().script_enabled, granted);
                assert!(dir.exists());
            }
            assert!(config.remove_custom(id));
            save(&path, &source, &config).unwrap();
            assert!(!dir.exists());
        }
    }

    #[test]
    fn upgrade_then_remove_only_retires_unreferenced_versions_after_commit() {
        let root = tempfile::tempdir().unwrap();
        let path = root.path().join("private.toml");
        let src = lattide_config::open(&path).unwrap();
        let mut c = Config::parse(&src).unwrap();
        let p = player();
        let old = p.store(&path).unwrap();
        let dir = old.directory(&path).unwrap();
        let a = c
            .add_extension(
                old.clone(),
                p.manifest.name.clone(),
                p.manifest.settings.clone(),
            )
            .unwrap();
        c.custom_mut(a).unwrap().script_enabled = true;
        let b = c.duplicate_custom(a).unwrap();
        assert!(!c.custom(b).unwrap().script_enabled);
        let current = save(&path, &src, &c).unwrap();
        let mut files = p.files;
        files.get_mut("README.md").unwrap().push_str("\n# Update\n");
        let updated = Project::from_files(files).unwrap().store(&path).unwrap();
        let folder = updated.directory(&path).unwrap();
        c.custom_mut(b).unwrap().extension = Some(updated.clone());
        assert!(save(&path, &src, &c).is_err());
        assert_eq!(fs::read_to_string(&path).unwrap(), current);
        let current = save(&path, &current, &c).unwrap();
        assert!(dir.exists() && folder.exists());
        assert!(prune(&path, true).unwrap().is_empty());
        assert!(c.remove_custom(a));
        let locked = lattide_config::lock_directory(&path).unwrap();
        assert!(save(&path, &current, &c).is_err());
        drop(locked);
        let current = save(&path, &current, &c).unwrap();
        assert!(!dir.exists() && folder.exists());
        let sibling = root.path().join("other.toml");
        fs::write(&sibling, &current).unwrap();
        assert!(c.remove_custom(b));
        save(&path, &current, &c).unwrap();
        assert!(folder.exists());
        assert!(prune(&path, true).unwrap().is_empty());
        fs::write(sibling, src).unwrap();
        assert_eq!(prune(&path, false).unwrap(), std::slice::from_ref(&folder));
        assert!(folder.exists());
        assert_eq!(prune(&path, true).unwrap(), std::slice::from_ref(&folder));
        assert!(!folder.exists());
    }

    #[test]
    fn never_collect_external_edits_extra_files_or_unmanaged_sources() {
        let root = tempfile::tempdir().unwrap();
        let path = root.path().join("lattide.toml");
        let src = lattide_config::open(&path).unwrap();
        let p = player();
        let r = p.store(&path).unwrap();
        let dir = r.directory(&path).unwrap();
        fs::write(dir.join("personal.txt"), "notes").unwrap();
        assert!(prune(&path, true).unwrap().is_empty());
        fs::remove_file(dir.join("personal.txt")).unwrap();
        fs::write(dir.join("index.tsx"), "export default () => null").unwrap();
        let mut c = Config::parse(&src).unwrap();
        c.add_extension(r, p.manifest.name.clone(), p.manifest.settings.clone())
            .unwrap();
        assert!(save(&path, &src, &c).is_err());
        assert!(prune(&path, true).unwrap().is_empty());
        fs::write(dir.join("index.tsx"), &p.files["index.tsx"]).unwrap();
        fs::remove_file(dir.join(OWNER)).unwrap();
        assert!(prune(&path, true).unwrap().is_empty());
        assert!(dir.is_dir());
    }

    #[cfg(unix)]
    #[test]
    fn store_and_prune_reject_redirected_roots() {
        let root = tempfile::tempdir().unwrap();
        let path = root.path().join("lattide.toml");
        lattide_config::open(&path).unwrap();
        let external = tempfile::tempdir().unwrap();
        std::os::unix::fs::symlink(external.path(), root.path().join("extensions")).unwrap();
        assert!(player().store(&path).is_err());
        assert!(prune(&path, true).is_err());
        assert_eq!(external.path().read_dir().unwrap().count(), 0);
    }
}
