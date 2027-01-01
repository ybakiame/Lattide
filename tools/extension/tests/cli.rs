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
fn checks_archives_and_reports_incompatible_manifests_without_installing() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    run(root, &["new", "clock", "org.test.clock"], true);
    run(root, &["pack", "clock", "clock.lattide"], true);
    let check = run(root, &["check", "clock.lattide"], true);
    assert!(String::from_utf8(check.stdout).unwrap().contains("API 2"));
    let built: Value =
        serde_json::from_slice(&run(root, &["compile", "clock"], true).stdout).unwrap();
    assert_eq!(built["protocol"], serde_json::json!({"api":2,"wire":1}));
    fs::write(root.join("clock.lattide"), "invalid").unwrap();
    run(root, &["check", "clock.lattide"], false);
    let path = root.join("clock/manifest.toml");
    let original = fs::read_to_string(&path).unwrap();
    for api in [1, 3] {
        fs::write(&path, original.replace("api = 2", &format!("api = {api}"))).unwrap();
        let error: Value =
            serde_json::from_slice(&run(root, &["compile", "clock"], false).stdout).unwrap();
        assert_eq!(error["file"], "manifest.toml");
        assert!(
            error["error"]
                .as_str()
                .unwrap()
                .contains(&format!("请求 API {api}，当前支持 API 2"))
        );
        run(root, &["pack", "clock", "broken.lattide"], false);
    }
    assert_eq!(fs::read_dir(root).unwrap().count(), 2);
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
    fs::write(root.join("clock.lattide"), "damaged").unwrap();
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
    assert_eq!(frame["bar"][0]["children"][1]["text"], "50%");
    assert_eq!(frame["bar"][0]["volumeWheel"], 1);
    for view in ["popup", "sidebar"] {
        let nodes = &frame[view][0]["children"];
        assert_eq!(nodes[1]["selected"], "apps");
        assert_eq!(nodes[3]["selected"], "out-1");
        assert_eq!(nodes[4]["children"][1]["volumeWheel"], 1);
        assert!(
            nodes[5]["children"][0]["children"][1]
                .get("volumeWheel")
                .is_none()
        );
        assert_eq!(nodes[5]["children"][0]["rowKey"], "app-3");
    }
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
    let compiled = run(
        root,
        &["compile", "installed/org.lattide.now-playing"],
        true,
    );
    let project: Value = serde_json::from_slice(&compiled.stdout).unwrap();
    assert_eq!(project["extension"]["hover_popup"], true);
    let mut cli = Command::new(env!("CARGO_BIN_EXE_lattide-ext"))
        .current_dir(root)
        .args(["render", "installed/org.lattide.now-playing", "--events"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut input = cli.stdin.take().unwrap();
    for event in [
        serde_json::json!({"event":"visibility","surface":"bar","panel":"panel:player"}),
        serde_json::json!({"event":"media","surface":"bar"}),
    ] {
        writeln!(input, "{event}").unwrap();
    }
    for button in ["previous", "toggle", "next"] {
        writeln!(
            input,
            "{}",
            serde_json::json!({"event":"button","surface":"popup","buttonId":button})
        )
        .unwrap();
    }
    for (surface, id, value) in [
        ("panel:player", "position", 50),
        ("panel:player-side", "volume", 72),
    ] {
        writeln!(
            input,
            "{}",
            serde_json::json!({"event":"slider","surface":surface,"slider":{"id":id,"value":value}})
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
    assert_eq!(frames.len(), 8);
    for (i, frame) in frames.into_iter().enumerate() {
        assert!(frame.get("subscriptions").is_none() && frame.get("checkpoint").is_none());
        assert_eq!(frame["bar"][0]["children"][1]["text"], "午后电台");
        assert_eq!(
            frame["panels"],
            serde_json::json!({
                "popup":{"id":"player","anchor":"center"},
                "sidebar":{"id":"player-side","anchor":"end"}
            })
        );
        assert_eq!(frame["sidebar"], frame["popup"]);
        let details = &frame["popup"][0]["children"];
        let header = &details[0]["children"];
        assert_eq!(header[0]["kind"], "cover");
        assert_eq!(header[1]["children"][0]["truncate"], true);
        assert_eq!(header[1]["children"][1]["text"], "沿海观察站");
        assert_eq!(
            details[1]["children"][1]["text"],
            if i < 6 { "1:12 / 3:46" } else { "1:53 / 3:46" }
        );
        assert_eq!(
            details[3]["children"][1]["value"],
            if i < 7 { 35 } else { 72 }
        );
        let buttons = &details[2]["children"];
        assert_eq!(buttons[0]["icon"], "skip-back");
        assert_eq!(buttons[1]["icon"], "pause");
        assert_eq!(buttons[1]["id"], "toggle");
        assert_eq!(buttons[1]["text"], "暂停");
        assert_eq!(buttons[2]["icon"], "skip-forward");
        assert!(frame.get("media_command").is_none() && frame.get("action").is_none());
    }
}

#[test]
#[ignore = "requires a sibling lattide-tsx executable"]
fn watch_retains_preview_on_failed_build_and_swaps_only_a_valid_first_frame() {
    use std::{
        io::{BufRead, BufReader, Write},
        process::Stdio,
        sync::mpsc,
        time::Duration,
    };
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let mut project = lattide_ext::project::Project::template("org.test.counter").unwrap();
    project.files.insert(
        "index.tsx".into(),
        r#"
        import {format} from "./counter.ts"
        export default function Counter({ui:{Button}, state, request, data}) {
            return <Button id="plus" onPress={() => {
                state.count = (state.count ?? 0) + 1
                request("center")
            }}>{format(state.count ?? 0) + "/" + data.panel}</Button>
        }
    "#
        .into(),
    );
    project.files.insert(
        "counter.ts".into(),
        "export function format(n:number){ return 'a'+n }".into(),
    );
    let counter = root.join("counter");
    project.publish(&counter).unwrap();
    let dependency = counter.join("counter.ts");
    let mut watcher = Command::new(env!("CARGO_BIN_EXE_lattide-ext"))
        .arg("watch")
        .arg(&counter)
        .arg("--events")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut input = watcher.stdin.take().unwrap();
    let stream = watcher.stdout.take().unwrap();
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        for line in BufReader::new(stream).lines() {
            if tx.send(line.unwrap()).is_err() {
                break;
            }
        }
    });
    let read = || {
        let line = rx.recv_timeout(Duration::from_secs(8)).unwrap();
        let frame: Value = serde_json::from_str(&line).unwrap();
        assert!(frame.get("checkpoint").is_none() && frame.get("action").is_none());
        frame
    };
    let click = r#"{"event":"button","surface":"popup","buttonId":"plus"}"#;
    let first = read();
    assert_eq!(first["popup"][0]["text"], "a0/null", "{first}");
    writeln!(
        input,
        r#"{{"event":"visibility","surface":"bar","panel":"sidebar"}}"#
    )
    .unwrap();
    assert_eq!(read()["popup"][0]["text"], "a0/sidebar");
    writeln!(input, "{click}").unwrap();
    assert_eq!(read()["bar"][0]["text"], "a1/sidebar");
    fs::write(&dependency, "export const = broken").unwrap();
    assert_eq!(read()["retained"], true);
    writeln!(input, "{click}").unwrap();
    assert_eq!(read()["sidebar"][0]["text"], "a2/sidebar");
    fs::write(
        &dependency,
        "export function format(){throw Error('bad view')}",
    )
    .unwrap();
    let rejected = read();
    assert_eq!(rejected["retained"], true);
    assert!(rejected["error"].as_str().unwrap().contains("bad view"));
    fs::write(
        &dependency,
        "export function format(n:number){ return 'b'+n }",
    )
    .unwrap();
    let fresh = read();
    assert_ne!(first["revision"], fresh["revision"]);
    assert_eq!(fresh["bar"][0]["text"], "b2/sidebar");
    let manifest = counter.join("manifest.toml");
    let changed = fs::read_to_string(&manifest)
        .unwrap()
        .replace("permissions = []", "permissions = [\"storage\"]");
    fs::write(manifest, changed).unwrap();
    assert_eq!(read()["popup"][0]["text"], "b0/null");
    drop(input);
    assert!(watcher.wait().unwrap().success());
}

#[test]
fn vscode_tasks_use_the_same_cli_and_do_not_change_the_package() {
    let root = tempfile::tempdir().unwrap();
    let dir = root.path();
    run(dir, &["new", "clock", "org.test.clock"], true);
    let compile = || run(dir, &["compile", "clock"], true).stdout;
    let baseline = compile();
    let project = dir.join("clock");
    fs::write(project.join("tsconfig.json"), "personal").unwrap();
    run(dir, &["vscode", "clock"], false);
    assert!(!project.join("lattide.d.ts").exists());
    assert_eq!(
        fs::read_to_string(project.join("tsconfig.json")).unwrap(),
        "personal"
    );
    fs::remove_file(project.join("tsconfig.json")).unwrap();
    for _ in 0..2 {
        run(dir, &["vscode", "clock"], true);
    }
    let workspace: Value =
        serde_json::from_slice(&fs::read(project.join("Lattide.code-workspace")).unwrap()).unwrap();
    let tasks = workspace["tasks"]["tasks"].as_array().unwrap();
    assert_eq!(tasks.len(), 5);
    assert!(tasks.iter().all(|t| t["type"] == "process"));
    assert_eq!(
        tasks[4]["args"],
        serde_json::json!(["watch", ".", "--events"])
    );
    assert_eq!(baseline, compile());
    fs::write(
        project.join("index.tsx"),
        "import './part.ts'; export default () => null",
    )
    .unwrap();
    fs::write(project.join("part.ts"), "// line\nconst = 42").unwrap();
    let error = run(dir, &["check", "clock"], false);
    assert!(
        String::from_utf8(error.stderr)
            .unwrap()
            .starts_with("part.ts:2:7: ")
    );
}

#[test]
#[ignore = "requires a sibling lattide-tsx executable"]
fn device_preview_uses_samples_and_never_forwards_service_commands() {
    use std::{io::Write, process::Stdio};
    let mut cli = Command::new(env!("CARGO_BIN_EXE_lattide-ext"))
        .arg("render")
        .arg(Path::new(env!("CARGO_MANIFEST_DIR")).join("examples/device-panel"))
        .arg("--events")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    cli.stdin
        .take()
        .unwrap()
        .write_all(
            br#"{"event":"slider","surface":"popup","slider":{"id":"master-1","value":30}}
{"event":"button","surface":"popup","buttonId":"output-2"}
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
    for frame in frames {
        assert!(frame.get("service_command").is_none() && frame.get("error").is_none());
        assert_eq!(frame["popup"][0]["children"][1]["value"], 50);
        assert_eq!(frame["sidebar"][0]["children"][2]["id"], "output-2");
    }
}

#[test]
#[ignore = "requires a sibling lattide-tsx executable"]
fn system_monitor_preserves_missing_samples_in_packaged_views() {
    let root = tempfile::tempdir().unwrap();
    let example = Path::new(env!("CARGO_MANIFEST_DIR")).join("examples/system-monitor");
    run(
        root.path(),
        &["pack", example.to_str().unwrap(), "system.lattide"],
        true,
    );
    run(
        root.path(),
        &["install", "system.lattide", "installed"],
        true,
    );
    let frame: Value = serde_json::from_slice(
        &run(
            root.path(),
            &["render", "installed/org.lattide.system-monitor"],
            true,
        )
        .stdout,
    )
    .unwrap();
    let series = &frame["bar"][0]["points"];
    assert_eq!(series.as_array().unwrap().len(), 60);
    assert!(series[25].is_null());
    for view in ["popup", "sidebar"] {
        let nodes = &frame[view][0]["children"];
        assert_eq!(frame[view][0]["style"]["gap"], 12);
        assert_eq!(nodes[1]["style"]["gap"], 8);
        assert_eq!(nodes[1]["children"][1]["tone"], "success");
        assert_eq!(nodes[2]["tone"], "muted");
        assert_eq!(nodes[1]["children"][0]["chart"], "ring");
        assert_eq!(&nodes[3]["points"], series);
        assert_eq!(nodes[4]["chart"], "bars");
    }
}

#[test]
#[ignore = "requires a sibling lattide-tsx executable"]
fn center_pages_share_selection_and_preview_is_read_only() {
    use std::{io::Write, process::Stdio};
    let mut cli = Command::new(env!("CARGO_BIN_EXE_lattide-ext"))
        .arg("render")
        .arg(Path::new(env!("CARGO_MANIFEST_DIR")).join("examples/control-center"))
        .arg("--events")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut input = cli.stdin.take().unwrap();
    for id in ["mute-3", "out-2", "devices", "system", "apps"] {
        writeln!(
            input,
            "{}",
            serde_json::json!({"surface":"popup","event":"button","buttonId":id})
        )
        .unwrap();
    }
    drop(input);
    let result = cli.wait_with_output().unwrap();
    assert!(result.status.success());
    let frames: Vec<Value> = serde_json::Deserializer::from_slice(&result.stdout)
        .into_iter()
        .map(Result::unwrap)
        .collect();
    assert_eq!(frames.len(), 6);
    for (frame, page) in frames
        .iter()
        .zip(["apps", "apps", "apps", "devices", "system", "apps"])
    {
        assert!(
            frame.get("service_command").is_none() && frame.get("error").is_none(),
            "{frame}"
        );
        for view in ["popup", "sidebar"] {
            let nodes = &frame[view][0]["children"];
            assert_eq!(nodes[1]["selected"], page);
            match page {
                "apps" => {
                    assert_eq!(nodes[3]["selected"], "out-1");
                    let volume = &nodes[5]["children"][0];
                    assert_eq!(volume["layout"]["paddingX"], 8);
                    assert_eq!(volume["layout"]["paddingY"], 6);
                    assert_eq!(volume["layout"]["hoverFill"], "inset");
                    assert_eq!(volume["layout"]["focusWithinFill"], "accent");
                    let header = volume["children"][0]["children"].as_array().unwrap();
                    assert_eq!(header.len(), 2, "only the slider shows the percentage");
                    assert_eq!(header[0]["layout"]["fontWeight"], 500);
                    assert_eq!(header[0]["layout"]["fontSize"], 14);
                    assert_eq!(header[1]["checked"], false);
                    assert_eq!(volume["children"][1]["kind"], "slider");
                }
                "devices" => assert_eq!(nodes[4]["model"], "bluetooth"),
                _ => assert_eq!(nodes[3]["kind"], "grid"),
            }
        }
    }
}

#[test]
#[ignore = "requires a sibling lattide-tsx executable"]
fn full_size_component_tree_leaves_room_for_helpers_and_callbacks() {
    use std::{io::Write, process::Stdio};
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    run(root, &["new", "stack", "org.test.stack"], true);
    // One column, a title and 21 six-node rows. 24 nested calls before
    // building those rows exercise the interpreter stack on Windows.
    let source = r#"// Deliberately use components, closures, map, action handlers and real NSH TSX.
function Card({ ui, n, press }) {
    const { Column, Row, Label, Button } = ui
    return <Column><Row><Column><Row>
        <Label>{String(n)}</Label>
        <Button id={"pick-" + n} onPress={() => press(n)}>Inspect</Button>
    </Row></Column></Row></Column>
}
function through(depth, children) {
    if (!depth) return children()
    const output = through(depth - 1, children)
    if (output == null) throw Error("missing child")
    return output
}
export default function Stress({ ui, state, surface }) {
    const { Label, Column } = ui
    if (surface === "bar") return <Label>{state.selected ?? "init"}</Label>
    const depth = 24
    const choose = (n) => through(depth, () => { state.selected = n; return n })
    return through(depth, () => <Column>
        <Label>Sessions</Label>
        {Array.from({length:21}, (_, n) => <Card ui={ui} n={n} press={choose} />)}
    </Column>)
}
"#;
    fs::write(root.join("stack/index.tsx"), source).unwrap();
    let mut cli = Command::new(env!("CARGO_BIN_EXE_lattide-ext"))
        .current_dir(root)
        .args(["render", "stack", "--events"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    writeln!(
        cli.stdin.take().unwrap(),
        "{}",
        serde_json::json!({"surface":"popup","event":"button","buttonId":"pick-20"})
    )
    .unwrap();
    let out = cli.wait_with_output().unwrap();
    assert!(out.status.success(), "{out:?}");
    let frames: Vec<Value> = serde_json::Deserializer::from_slice(&out.stdout)
        .into_iter()
        .map(Result::unwrap)
        .collect();
    assert_eq!(frames.len(), 2);
    assert_eq!(
        frames[0]["popup"][0]["children"].as_array().unwrap().len(),
        22
    );
    assert_eq!(frames[1]["bar"][0]["text"], "20");
}
