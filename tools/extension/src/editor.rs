//! Local editor files live outside the extension dependency graph.
use anyhow::{Result, ensure};
use lattide_ext::project::Project;
use serde_json::{Value, json};
use std::{env, fs, io::Write, path::Path};

pub fn diagnostic(detail: &str) -> Value {
    let mut fields = detail.splitn(4, ':');
    let file = fields.next().unwrap_or_default().trim();
    let line = fields
        .next()
        .and_then(|s| s.trim().parse::<usize>().ok())
        .unwrap_or(1);
    let column = fields
        .next()
        .and_then(|s| s.split_whitespace().next()?.parse::<usize>().ok())
        .unwrap_or(1);
    let file = if file.ends_with(".ts") || file.ends_with(".tsx") {
        file
    } else if detail.contains("manifest.toml") {
        "manifest.toml"
    } else {
        "index.tsx"
    };

    json!({"error":detail.chars().take(1600).collect::<String>(),"file":file,"line":line,"column":column})
}

pub fn setup(root: &Path) -> Result<()> {
    Project::from_dir(root)?;
    let exe = env::current_exe()?;
    let cwd = "${workspaceFolder:extension}";
    let task = |name: &str, args: &[&str]| {
        json!({
            "type":"process", "command":exe, "options":{"cwd":cwd},
            "label":format!("Lattide · {name}"), "args":args, "problemMatcher":[],
            "presentation":{"panel":"dedicated","clear":true,"reveal":"always"}
        })
    };
    let mut check = task("检查", &["check", "."]);
    check["group"] = json!({"kind":"build","isDefault":true});
    check["problemMatcher"] = json!({
        "owner":"lattide","source":"Lattide","fileLocation":["relative",cwd],
        "pattern":{"regexp":r"^([^:]+):(\d+):(\d+): (.+)$","file":1,"line":2,"column":3,"message":4}
    });
    let workspace = json!({
        "folders":[{"name":"extension","path":"."}],
        "tasks":{"version":"2.0.0","tasks":[check,task("编译",&["compile","."]),
            task("模拟预览",&["render","."]),task("交互预览",&["render",".","--events"]),
            task("监听与交互",&["watch",".","--events"])]}
    });
    let config = json!({"compilerOptions":{"strict":true,"noEmit":true,"jsx":"preserve",
        "target":"ES2022","module":"ESNext","lib":["ES2022"],"types":[],
        "allowImportingTsExtensions":true},"include":["**/*.ts","**/*.tsx"]});
    let files = [
        (
            "lattide.d.ts",
            include_str!("../../../docs/widgets/lattide.d.ts").to_owned(),
        ),
        ("tsconfig.json", serde_json::to_string_pretty(&config)?),
        (
            "Lattide.code-workspace",
            serde_json::to_string_pretty(&workspace)?,
        ),
    ];
    let mut pending = Vec::new();
    for (name, content) in files {
        let path = root.join(name);
        if path.try_exists()? {
            let meta = path.symlink_metadata()?;
            ensure!(
                meta.is_file()
                    && meta.len() == content.len() as u64
                    && fs::read(&path)? == content.as_bytes(),
                "{name} 已存在且内容不同，未覆盖"
            );
        } else {
            let mut f = tempfile::NamedTempFile::new_in(root)?;
            f.write_all(content.as_bytes())?;
            pending.push((f, path));
        }
    }
    for (f, path) in pending {
        f.persist_noclobber(path)?;
    }
    println!("{}", root.join("Lattide.code-workspace").display());
    Ok(())
}
