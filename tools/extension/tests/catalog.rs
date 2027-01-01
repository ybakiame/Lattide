use lattide_ext::{archive, catalog::Catalog, project::Project};
use std::{fs, path::Path, process::Command};

fn pack(dir: &Path, name: &str, id: &str, version: &str) {
    let mut files = Project::template(id).unwrap().files;
    let m = files.get_mut("manifest.toml").unwrap();
    *m = m.replace("1.0.0", version);
    files.get_mut("README.md").unwrap().push_str(name);
    archive::pack(&Project::from_files(files).unwrap(), &dir.join(name)).unwrap();
}

#[test]
fn top_level_discovery_keeps_rebuilds_and_rechecks_before_use() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    let nested = root.join("nested");
    fs::create_dir(&nested).unwrap();
    pack(&nested, "hidden.lattide", "org.test.a", "9.9.9");
    for (file, version) in [
        ("old.lattide", "1.9.0"),
        ("rc.lattide", "1.10.0-rc.1"),
        ("b.lattide", "1.10.0"),
        ("a.lattide", "1.10.0"),
    ] {
        pack(root, file, "org.test.z", version);
    }
    pack(root, "other.lattide", "org.test.a", "0.1.0");
    fs::write(root.join("broken.LATTIDE"), "corrupt").unwrap();
    let result = Catalog::scan(root).unwrap();
    assert!(!result.truncated);
    assert_eq!(result.issues.len(), 1);
    assert!(result.issues[0].contains("压缩包损坏"));
    let p = &result.packages;
    assert_eq!(
        p.iter()
            .map(|p| p.extension.version.as_str())
            .collect::<Vec<_>>(),
        ["0.1.0", "1.10.0", "1.10.0", "1.10.0-rc.1", "1.9.0"]
    );
    assert!(p[1].path.ends_with("a.lattide"));
    assert_ne!(p[1].extension, p[2].extension);
    assert_eq!(p[1].open().unwrap().reference(), p[1].extension);
    let cli = Command::new(env!("CARGO_BIN_EXE_lattide-ext"))
        .arg("list")
        .arg(root)
        .arg("--json")
        .output()
        .unwrap();
    assert!(cli.status.success());
    assert_eq!(
        serde_json::from_slice::<serde_json::Value>(&cli.stdout).unwrap(),
        serde_json::to_value(&result).unwrap()
    );
    assert_eq!(fs::read_dir(root).unwrap().count(), 7);
    fs::copy(&p[2].path, &p[1].path).unwrap();
    assert!(p[1].open().is_err());
    fs::remove_file(&p[2].path).unwrap();
    assert!(p[2].open().is_err());
}

#[test]
fn bounded_scan_handles_empty_invalid_and_unsupported_packages() {
    use std::io::Write;
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    assert!(Catalog::scan(root).unwrap().packages.is_empty());
    let mut zip = zip::ZipWriter::new(fs::File::create(root.join("future.lattide")).unwrap());
    for (name, content) in Project::template("org.test.future").unwrap().files {
        zip.start_file(name, zip::write::SimpleFileOptions::default())
            .unwrap();
        zip.write_all(content.replace("api = 2", "api = 3").as_bytes())
            .unwrap();
    }
    zip.finish().unwrap();
    let report = Catalog::scan(root).unwrap();
    assert_eq!(report.issues.len(), 1);
    assert!(report.issues[0].contains("API 3"));
    for i in 0..130 {
        fs::write(root.join(format!("bad{i}.lattide")), []).unwrap();
    }
    let result = Catalog::scan(root).unwrap();
    assert!(result.truncated);
    assert_eq!(result.issues.len(), 128);
}

#[cfg(unix)]
#[test]
fn links_are_not_followed() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    pack(root, "test.lattide", "org.test.safe", "1.0.0");
    std::os::unix::fs::symlink(root.join("test.lattide"), root.join("link.lattide")).unwrap();
    let report = Catalog::scan(root).unwrap();
    assert_eq!(report.packages.len(), 1);
    assert_eq!(report.issues.len(), 1);
}

fn indexed(root: &Path) -> lattide_ext::catalog::Index {
    use lattide_ext::catalog::{Index, Status};
    pack(root, "one.lattide", "org.test.music", "1.0.0");
    let draft = root.join("draft.toml");
    Index::draft(root, &draft).unwrap();
    let mut index: Index = toml::from_str(&fs::read_to_string(draft).unwrap()).unwrap();
    index.maintainer = "测试维护者".into();
    index.updated = "2026-12-31".into();
    let e = &mut index.entries[0];
    assert_eq!(e.status, Status::Pending);
    e.author = "测试作者".into();
    e.source = "本地示例".into();
    e.status = Status::Reviewed;
    index
}

#[test]
fn reviewed_import_rechecks_index_and_preserves_withdrawals() {
    use lattide_ext::catalog::{Index, Status};
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    let mut index = indexed(root);
    let path = root.join("lattide-index.toml");
    let one = root.join("one.lattide");
    let unindexed = Catalog::scan(root).unwrap().packages.pop().unwrap();
    fs::write(&path, toml::to_string(&index).unwrap()).unwrap();
    assert!(unindexed.open().is_err());
    fs::copy(&one, root.join("alias.lattide")).unwrap();
    pack(root, "rebuild.lattide", "org.test.music", "1.0.0");
    let reviewed = Catalog::scan(root).unwrap();
    assert_eq!(reviewed.packages.len(), 2);
    assert_eq!(reviewed.issues.len(), 1);
    assert!(reviewed.issues[0].contains("rebuild"));
    let selected = &reviewed.packages[0];
    assert_eq!(
        selected.open().unwrap().reference(),
        index.entries[0].extension
    );
    assert!(Project::from_source(&one).is_ok());
    assert!(Project::from_source(&root.join("rebuild.lattide")).is_err());
    fs::remove_file(&path).unwrap();
    assert!(selected.open().is_err());
    index.entries[0].source = "来源发生变化".into();
    fs::write(&path, toml::to_string(&index).unwrap()).unwrap();
    assert!(selected.open().is_err());
    index.entries[0].status = Status::Withdrawn;
    index.entries[0].reason = "需要修复".into();
    fs::write(&path, toml::to_string(&index).unwrap()).unwrap();
    assert!(selected.open().is_err());
    assert!(Project::from_source(&one).is_err());
    fs::remove_file(&one).unwrap();
    fs::remove_file(root.join("alias.lattide")).unwrap();
    let revised = root.join("next.toml");
    Index::draft(root, &revised).unwrap();
    let after: Index = toml::from_str(&fs::read_to_string(revised).unwrap()).unwrap();
    assert_eq!(after.entries.len(), 2);
    assert_eq!(after.entries[0].status, Status::Withdrawn);
    assert_eq!(after.entries[1].status, Status::Pending);
    let report = Catalog::scan(root).unwrap();
    assert!(report.packages.is_empty());
    assert!(report.issues.iter().any(|s| s.contains("需要修复")));
}

#[test]
fn invalid_or_inconsistent_review_never_falls_back_to_plain_listing() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    let mut index = indexed(root);
    let path = root.join("lattide-index.toml");
    let valid = toml::to_string(&index).unwrap();
    for bad in [
        valid.replace("2026-12-31", "2026-02-31"),
        valid.replace("reviewed", "withdrawn"),
        valid.replace("测试作者", ""),
        valid.replace("format = 1", "format = 9"),
        valid.replace("本地示例", "本地\u{202e}示例"),
        "x".repeat(131073),
        format!(
            "{}[[entries]]{}",
            valid,
            valid.split_once("[[entries]]").unwrap().1
        ),
    ] {
        fs::write(&path, bad).unwrap();
        assert!(Catalog::scan(root).is_err());
        assert!(Project::from_source(&root.join("one.lattide")).is_err());
    }
    index.entries[0].extension.version = "2.0.0".into();
    fs::write(&path, toml::to_string(&index).unwrap()).unwrap();
    let report = Catalog::scan(root).unwrap();
    assert!(report.packages.is_empty());
    assert!(report.issues.iter().any(|s| s.contains("缺少已审包")));
    #[cfg(unix)]
    {
        fs::remove_file(&path).unwrap();
        std::os::unix::fs::symlink(root.join("draft.toml"), &path).unwrap();
        assert!(Catalog::scan(root).is_err());
    }
}

#[test]
fn cli_drafts_do_not_overwrite_or_grant_and_pending_files_can_be_checked() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    pack(root, "one.lattide", "org.test.music", "1.0.0");
    let run = |args: &[&str]| {
        Command::new(env!("CARGO_BIN_EXE_lattide-ext"))
            .current_dir(root)
            .args(args)
            .output()
            .unwrap()
    };
    let draft = ["index", ".", "lattide-index.toml"];
    assert!(run(&draft).status.success());
    let original = fs::read(root.join(draft[2])).unwrap();
    assert!(!run(&draft).status.success());
    assert_eq!(fs::read(root.join(draft[2])).unwrap(), original);
    let list = run(&["list", ".", "--json"]);
    assert!(list.status.success());
    let result: serde_json::Value = serde_json::from_slice(&list.stdout).unwrap();
    assert_eq!(result["index"]["entries"][0]["status"], "pending");
    assert_eq!(result["packages"], serde_json::json!([]));
    assert!(run(&["check", "one.lattide"]).status.success());
    assert!(!run(&["install", "one.lattide", "out"]).status.success());
    assert!(!root.join("out").exists());
}
