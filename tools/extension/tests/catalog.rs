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
