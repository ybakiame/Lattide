use super::*;
use std::{fs, io::Write};
use zip::{ZipWriter, write::SimpleFileOptions};

#[test]
fn rejects_nonlocal_and_dynamic_dependencies_before_bundling() {
    for spec in [
        "../outside.ts",
        "./dir/../../outside.ts",
        "././../out.ts",
        "C:/root.ts",
        "./a:c.ts",
        "./CON.ts",
        "./a./a.ts",
        "./node_modules/a.ts",
        "./a//b.ts",
        "./.private.ts",
        "./a.asp",
        "file:///a.ts",
        "nsh",
        "nsh:rt",
        "pkg",
    ] {
        for form in [
            format!("import type {{T}} from '{spec}'"),
            format!("export * from '{spec}'"),
        ] {
            assert!(
                lattide_ext::imports::imports("index.tsx", &form).is_err(),
                "{form}"
            );
        }
    }
    for code in [
        "import('./a.ts')",
        "import.meta.url",
        "const x = require('./a.ts')",
        "import X = require('outside')",
        "type T = import('x').T",
    ] {
        assert!(
            lattide_ext::imports::imports("index.tsx", code).is_err(),
            "{code}"
        );
    }
    assert_eq!(
        lattide_ext::imports::imports("components/Row.tsx", "import {n} from '../n.ts'").unwrap(),
        ["n.ts"]
    );
}

#[test]
fn invalid_metadata_and_local_grants_cannot_enter_packages() {
    let temp = tempfile::tempdir().unwrap();
    let dir = temp.path().join("example");
    for id in [
        "../a", "a.b/abs", "A.B", "con.demo", "a..b", "foo", "demo.1",
    ] {
        assert!(Project::create(&dir, id).is_err());
    }
    Project::create(&dir, "org.example.clock").unwrap();
    let path = dir.join("manifest.toml");
    let original = fs::read_to_string(&path).unwrap();
    for invalid in [
        original.replace("api = 2", "api = 1"),
        original.replace("1.0.0", "one"),
        original.replace("index.tsx", "../escape.tsx"),
        original.replace("[]", "['unknown']"),
        original.replace("[]", "['media','media']"),
        original.replace("[]", "['media_control']"),
        original.replace("[]", "['media','media_volume']"),
        format!("{original}script_enabled = true"),
        format!("{original}hover_popup = 1"),
        format!("{original}[[settings]]\nkey='a'\nlabel='a'\ntype='number'\ndefault=1"),
    ] {
        fs::write(&path, &invalid).unwrap();
        assert!(Project::from_dir(&dir).is_err(), "{invalid}");
    }
}

#[test]
fn reports_nested_errors_and_stops_case_collisions() {
    let temp = tempfile::tempdir().unwrap();
    let dir = temp.path().join("project");
    Project::create(&dir, "org.example.clock").unwrap();
    fs::write(
        dir.join("index.tsx"),
        "import './A.ts'; import './a.ts'; export default () => null",
    )
    .unwrap();
    fs::write(dir.join("A.ts"), "export const n = 1").unwrap();
    let e = Project::from_dir(&dir).err().unwrap();
    assert!(e.to_string().contains("大小写"), "{e}");
    fs::write(
        dir.join("index.tsx"),
        "import './A.ts'; export default () => null",
    )
    .unwrap();
    fs::write(dir.join("A.ts"), "// 模块\nconst = 1").unwrap();
    let e = Project::from_dir(&dir).err().unwrap();
    assert!(format!("{e:#}").contains("A.ts: 2:7"), "{e:#}");
}

#[test]
fn rejects_links_and_unreferenced_or_oversized_entries() {
    let temp = tempfile::tempdir().unwrap();
    let dir = temp.path().join("project");
    Project::create(&dir, "org.example.clock").unwrap();
    let base = Project::from_dir(&dir).unwrap();
    for name in [
        "unused.ts",
        "../outside.ts",
        "/absolute",
        "C:/a.ts",
        "link.ts",
        "oversize.ts",
    ] {
        let path = temp.path().join("test.lattide");
        let mut writer = ZipWriter::new(fs::File::create(&path).unwrap());
        let opts = SimpleFileOptions::default();
        for (name, src) in &base.files {
            writer.start_file(name, opts).unwrap();
            writer.write_all(src.as_bytes()).unwrap();
        }
        if name == "link.ts" {
            writer.add_symlink(name, "index.tsx", opts).unwrap();
        } else {
            writer.start_file(name, opts).unwrap();
            if name == "oversize.ts" {
                writer.write_all(&vec![0; 128 * 1024 + 1]).unwrap();
            }
        }
        writer.finish().unwrap();
        assert!(archive::open(&path).is_err(), "{name}");
    }
}

#[cfg(unix)]
#[test]
fn does_not_follow_directory_links() {
    let temp = tempfile::tempdir().unwrap();
    let dir = temp.path().join("project");
    Project::create(&dir, "org.example.clock").unwrap();
    fs::write(temp.path().join("outside.ts"), "export const x = 1").unwrap();
    std::os::unix::fs::symlink(temp.path(), dir.join("other")).unwrap();
    fs::write(dir.join("index.tsx"), "import './other/outside.ts'").unwrap();
    assert!(Project::from_dir(&dir).is_err());
}

#[test]
fn nsh_compiles_without_executing_the_entry_and_requires_a_default_export() {
    let temp = tempfile::tempdir().unwrap();
    let dir = temp.path().join("project");
    Project::create(&dir, "org.example.clock").unwrap();
    fs::write(
        dir.join("index.tsx"),
        "throw Error('never run'); export default function Test() {return null}",
    )
    .unwrap();
    assert!(
        compiler::compile(&Project::from_dir(&dir).unwrap())
            .unwrap()
            .contains("never run")
    );
    fs::write(dir.join("index.tsx"), "export const value = 1").unwrap();
    assert!(compiler::compile(&Project::from_dir(&dir).unwrap()).is_err());
}

#[test]
fn entry_rejects_default_values_and_async_functions() {
    for code in [
        "export default 1",
        "export default async () => null",
        "export default function* f() {}",
    ] {
        assert!(lattide_ext::imports::imports("index.tsx", code).is_err());
        assert!(lattide_ext::imports::imports("helper.ts", code).is_ok());
    }
    assert!(lattide_ext::imports::imports("index.tsx", "export default () => null").is_ok());
}

#[test]
fn limits_dependency_count_and_total_source_bytes() {
    let temp = tempfile::tempdir().unwrap();
    let dir = temp.path().join("project");
    Project::create(&dir, "org.example.clock").unwrap();
    let imports = |n| {
        (0..n)
            .map(|i| format!("import './part{i}.ts';"))
            .collect::<String>()
    };
    fs::write(dir.join("index.tsx"), imports(128)).unwrap();
    let err = Project::from_dir(&dir).err().unwrap();
    assert!(err.to_string().contains("128"));
    fs::write(dir.join("index.tsx"), imports(8)).unwrap();
    for i in 0..8 {
        fs::write(dir.join(format!("part{i}.ts")), " ".repeat(128 * 1024)).unwrap();
    }
    let err = Project::from_dir(&dir).err().unwrap();
    assert!(err.to_string().contains("1 MiB"));
}

#[test]
fn images_are_validated_preserved_and_part_of_the_reviewed_revision() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path().join("src");
    Project::create(&dir, "org.test.visual").unwrap();
    fs::create_dir(dir.join("assets")).unwrap();
    let name = "assets/sample.png";
    let asset = dir.join(name);
    let manifest = dir.join("manifest.toml");
    let raw = fs::read_to_string(&manifest).unwrap();
    fs::write(&manifest, format!("{raw}\nassets = ['{name}']\n")).unwrap();
    let paint = |width: u32| image::RgbaImage::new(width, 8).save(&asset).unwrap();
    paint(8);
    let project = Project::from_dir(&dir).unwrap();
    assert!(project.unchanged(&dir));
    let package = tmp.path().join("asset.lattide");
    archive::pack(&project, &package).unwrap();
    let copy = archive::open(&package).unwrap();
    assert_eq!(project.reference(), copy.reference());
    let install = tmp.path().join("installed");
    copy.publish(&install).unwrap();
    assert_eq!(
        fs::read(&asset).unwrap(),
        fs::read(install.join(name)).unwrap()
    );
    paint(16);
    assert!(!project.unchanged(&dir));
    assert_ne!(
        project.reference(),
        Project::from_dir(&dir).unwrap().reference()
    );
    paint(1025);
    assert!(Project::from_dir(&dir).is_err());
    fs::write(&asset, b"not png").unwrap();
    assert!(Project::from_dir(&dir).is_err());
    for invalid in [
        "../sample.png",
        "assets/../sample.png",
        "assets/sample.svg",
        "assets/sample.png','assets/sample.png",
    ] {
        fs::write(&manifest, format!("{raw}\nassets = ['{invalid}']\n")).unwrap();
        assert!(Project::from_dir(&dir).is_err());
    }
}
