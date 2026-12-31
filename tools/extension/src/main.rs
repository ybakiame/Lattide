#![forbid(unsafe_code)]

mod compiler;
mod preview;
mod watch;
use lattide_ext::{archive, project};

use anyhow::{Context, Result, ensure};
use project::Project;
use std::{env, io::Read, path::Path};

const USAGE: &str = "lattide-ext new <目录> <扩展ID> | check <目录> | pack <目录> <文件.lattide> | install <文件.lattide> <安装根目录> | prune <配置文件> [--apply] | compile <目录> | render <可信目录> [--events] | preview <可信目录> | watch <可信目录> [--events]";

fn main() -> Result<()> {
    let args: Vec<_> = env::args_os().skip(1).collect();
    match args.as_slice() {
        [cmd, path, rest @ ..] if cmd == "prune" => {
            let apply = matches!(rest,[flag] if flag=="--apply");
            ensure!(rest.is_empty() || apply, "{USAGE}");
            for path in lattide_ext::installed::prune(Path::new(path), apply)? {
                println!(
                    "{} {}",
                    if apply { "已回收" } else { "可回收" },
                    path.display()
                );
            }
        }
        [cmd, dir, id] if cmd == "new" => {
            Project::create(Path::new(dir), id.to_str().context("ID 需要 UTF-8")?)?;
        }
        [cmd, archive, root] if cmd == "install" => {
            let project = archive::open(Path::new(archive))?;
            compiler::compile(&project)?;
            let dir = Path::new(root).join(&project.manifest.id);
            project.publish(&dir)?;
            println!("{}", dir.display());
        }
        [cmd, dir] if cmd == "watch" && dir != "-" => watch::run(Path::new(dir), false)?,
        [cmd, dir, flag] if cmd == "watch" && flag == "--events" && dir != "-" => {
            watch::run(Path::new(dir), true)?;
        }
        [cmd, dir, flag] if cmd == "render" && flag == "--events" && dir != "-" => {
            let project = Project::from_dir(Path::new(dir))?;
            preview::render(&project, &compiler::compile(&project)?, true)?;
        }
        [cmd, dir] if cmd == "compile" || cmd == "check" || cmd == "render" || cmd == "preview" => {
            let build = || -> Result<(Project, String)> {
                let project = if dir == "-" {
                    let mut input = Vec::new();
                    std::io::stdin()
                        .take(8 * 1024 * 1024 + 1)
                        .read_to_end(&mut input)?;
                    ensure!(input.len() <= 8 * 1024 * 1024, "工程输入超限");
                    Project::from_files(serde_json::from_slice(&input)?)?
                } else {
                    Project::from_dir(Path::new(dir))?
                };
                let module = compiler::compile(&project)?;
                Ok((project, module))
            };
            let (project, module) = match build() {
                Ok(pair) => pair,
                Err(e) if cmd == "compile" => {
                    let detail = format!("{e:#}");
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
                    println!(
                        "{}",
                        serde_json::json!({"error":detail.chars().take(1600).collect::<String>(),"file":file,"line":line,"column":column})
                    );
                    std::process::exit(1);
                }
                Err(e) => return Err(e),
            };
            if cmd == "compile" {
                println!(
                    "{}",
                    serde_json::json!({"extension":project.reference(),"module":module})
                );
            } else if cmd == "check" {
                println!(
                    "{} {} · {} files · {} bytes",
                    project.manifest.name,
                    project.manifest.version,
                    project.files.len(),
                    module.len()
                );
            } else {
                preview::render(&project, &module, false)?;
            }
        }
        [cmd, dir, output] if cmd == "pack" => {
            let project = Project::from_dir(Path::new(dir))?;
            compiler::compile(&project)?;
            archive::pack(&project, Path::new(output))?;
        }
        _ => anyhow::bail!(USAGE),
    }
    Ok(())
}

#[cfg(test)]
mod tests;
