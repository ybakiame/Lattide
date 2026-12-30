use serde_json::Value;
use std::{
    fs,
    path::Path,
    process::{Command, Output},
};

fn run(root: &Path, args: &[&str], success: bool) -> Output {
    let output = Command::new(env!("CARGO_BIN_EXE_lattide-ext"))
        .current_dir(root)
        .args(args)
        .output()
        .unwrap();
    assert_eq!(output.status.success(), success, "{args:?} {output:?}");
    output
}

#[test]
fn creates_only_template_files_and_refuses_overwrites() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    run(root, &["new", "clock", "org.test.clock"], true);
    assert_eq!(fs::read_dir(root.join("clock")).unwrap().count(), 3);
    run(root, &["new", "clock", "org.test.other"], false);
    run(root, &["check", "clock"], true);
    run(root, &["pack", "clock", "clock.lattide"], true);
    run(root, &["pack", "clock", "clock.lattide"], false);
    run(root, &["install", "clock.lattide", "installed"], true);
    let entry = root.join("installed/org.test.clock/index.tsx");
    fs::write(&entry, "user changed").unwrap();
    run(root, &["install", "clock.lattide", "installed"], false);
    assert_eq!(fs::read_to_string(&entry).unwrap(), "user changed");
}

#[test]
#[ignore = "build lattide-tsx into the same target directory first"]
fn preview_roundtrip() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    let example = Path::new(env!("CARGO_MANIFEST_DIR")).join("examples/control-center");
    let source = example.to_str().unwrap();
    let preview = |dir: &str| -> Value {
        serde_json::from_slice(&run(root, &["preview", dir], true).stdout).unwrap()
    };
    let frame = preview(source);
    assert_eq!(
        serde_json::from_slice::<Value>(&run(root, &["render", source], true).stdout).unwrap(),
        frame
    );
    let compile = |dir: &str| -> Value {
        serde_json::from_slice(&run(root, &["compile", dir], true).stdout).unwrap()
    };
    let built = compile(source);
    assert_eq!(built["extension"]["revision"].as_str().unwrap().len(), 64);
    assert!(!built["module"].as_str().unwrap().is_empty());
    assert_eq!(frame["bar"][0]["children"][0]["text"], "音量 42%");
    assert_eq!(frame["popup"][0]["children"][0]["text"], "控制中心 · 09:41");
    assert_eq!(
        frame["sidebar"][0]["children"][1]["children"][1]["text"],
        "42"
    );
    run(root, &["pack", source, "test.lattide"], true);
    run(root, &["install", "test.lattide", "installed"], true);
    let installed = "installed/org.lattide.control-center";
    assert_eq!(preview(installed), frame);
    assert_eq!(compile(installed)["extension"], built["extension"]);
    fs::write(
        root.join(installed).join("private.ts"),
        "throw Error('private')",
    )
    .unwrap();
    fs::write(root.join(installed).join(".env"), "private").unwrap();
    run(root, &["pack", installed, "second.lattide"], true);
    run(root, &["install", "second.lattide", "other"], true);
    assert!(
        !root
            .join("other/org.lattide.control-center/private.ts")
            .exists()
    );
    assert!(!root.join("other/org.lattide.control-center/.env").exists());
    assert_eq!(preview("other/org.lattide.control-center"), frame);
}

#[test]
fn compile_reports_the_nested_source_or_manifest() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    run(root, &["new", "clock", "org.test.clock"], true);
    fs::write(
        root.join("clock/index.tsx"),
        "import './mod.ts'; export default () => null",
    )
    .unwrap();
    fs::write(root.join("clock/mod.ts"), "// 中文\nconst = 1").unwrap();
    let diagnostic = || -> Value {
        serde_json::from_slice(&run(root, &["compile", "clock"], false).stdout).unwrap()
    };
    let d = diagnostic();
    assert_eq!(d["file"], "mod.ts");
    assert_eq!(
        (d["line"].as_u64(), d["column"].as_u64()),
        (Some(2), Some(7))
    );
    fs::write(root.join("clock/manifest.toml"), "api=false").unwrap();
    assert_eq!(diagnostic()["file"], "manifest.toml");
}

#[test]
#[ignore = "requires a sibling lattide-tsx executable"]
fn render_stream_retains_state_and_never_forwards_actions() {
    use std::{io::Write, process::Stdio};
    let root = tempfile::tempdir().unwrap();
    let example = root.path().join("pulse");
    let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/widgets/pulse");
    let mut project = lattide_ext::project::Project::from_dir(&source).unwrap();
    let entry = project.files.get_mut("index.tsx").unwrap();
    *entry = entry
        .replace("{ data, state,", "{ data, state, request,")
        .replace(
            "state.n = Math.min(target, n + 1)",
            "{ state.n = Math.min(target, n + 1); request('overview') }",
        );
    project.publish(&example).unwrap();
    let mut cli = Command::new(env!("CARGO_BIN_EXE_lattide-ext"))
        .arg("render")
        .arg(example)
        .arg("--events")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    cli.stdin
        .take()
        .unwrap()
        .write_all(
            br#"{"event":"button","surface":"popup","button":1}
{"event":"render","surface":"sidebar","settings":{"target":12}}
"#,
        )
        .unwrap();
    let out = cli.wait_with_output().unwrap();
    assert!(out.status.success(), "{out:?}");
    let frames: Vec<Value> = serde_json::Deserializer::from_slice(&out.stdout)
        .into_iter()
        .map(Result::unwrap)
        .collect();
    assert_eq!(frames.len(), 3);
    assert_eq!(
        frames[1]["sidebar"][0]["children"][3]["text"],
        "已完成 1 次"
    );
    assert_eq!(
        frames[2]["popup"][0]["children"][0]["text"],
        "今日进度 · 1 / 12"
    );
    assert!(frames.iter().all(|f| f.get("action").is_none()));
}

#[test]
#[ignore = "requires a sibling lattide-tsx executable"]
fn now_playing_package_uses_sample_data_and_discards_transport_requests() {
    use std::{io::Write, process::Stdio};
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("examples/now-playing");
    run(
        root,
        &["pack", source.to_str().unwrap(), "player.lattide"],
        true,
    );
    run(root, &["install", "player.lattide", "installed"], true);
    let mut cli = Command::new(env!("CARGO_BIN_EXE_lattide-ext"))
        .current_dir(root)
        .args(["render", "installed/org.lattide.now-playing", "--events"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut input = cli.stdin.take().unwrap();
    for event in [
        serde_json::json!({"event":"visibility","surface":"bar","panel":"popup"}),
        serde_json::json!({"event":"media","surface":"bar"}),
    ] {
        writeln!(input, "{event}").unwrap();
    }
    for button in 1..=3 {
        writeln!(
            input,
            "{}",
            serde_json::json!({"event":"button","surface":"popup","button":button})
        )
        .unwrap();
    }
    drop(input);
    let out = cli.wait_with_output().unwrap();
    assert!(out.status.success(), "{out:?}");
    let frames: Vec<Value> = serde_json::Deserializer::from_slice(&out.stdout)
        .into_iter()
        .map(Result::unwrap)
        .collect();
    assert_eq!(frames.len(), 6);
    for frame in frames {
        assert!(frame.get("subscriptions").is_none() && frame.get("checkpoint").is_none());
        assert_eq!(frame["bar"][0]["children"][1]["text"], "午后电台");
        assert_eq!(frame["sidebar"], frame["popup"]);
        let details = &frame["popup"][0]["children"];
        assert_eq!(details[1]["text"], "沿海观察站");
        assert_eq!(details[2]["children"][1]["text"], "1:12 / 3:46");
        let buttons = &details[3]["children"];
        assert_eq!(buttons[0]["icon"], "skip-back");
        assert_eq!(buttons[1]["icon"], "pause");
        assert_eq!(buttons[1]["text"], "暂停");
        assert_eq!(buttons[2]["icon"], "skip-forward");
        assert!(frame.get("media_command").is_none() && frame.get("action").is_none());
    }
}
