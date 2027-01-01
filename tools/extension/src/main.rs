#![forbid(unsafe_code)]

mod compiler;
mod editor;
mod preview;
mod watch;
use lattide_ext::{archive, catalog, project};

use anyhow::{Context, Result, ensure};
use lattide_config::ExtensionProtocol;
use project::Project;
use std::{env, io::Read, path::Path};

const USAGE: &str = "lattide-ext new <目录> <扩展ID> | vscode <工程目录> | index <目录> <新文件.toml> | list <目录> [--json] | check <目录或文件.lattide> | pack <目录> <文件.lattide> | install <文件.lattide> <安装根目录> | prune <配置文件> [--apply] | compile <目录> | render <可信目录> [--events] | preview <可信目录> | watch <可信目录> [--events]";

fn main() -> Result<()> {
    let args: Vec<_> = env::args_os().skip(1).collect();
    match args.as_slice() {
        [cmd, dir, output] if cmd == "index" => {
            for issue in catalog::Index::draft(Path::new(dir), Path::new(output))? {
                eprintln!("{issue}");
            }
        }
        [cmd, dir, rest @ ..] if cmd == "list" => {
            ensure!(
                rest.is_empty() || matches!(rest,[flag] if flag=="--json"),
                "{USAGE}"
            );
            let catalog = catalog::Catalog::scan(Path::new(dir))?;
            if !rest.is_empty() {
                println!("{}", serde_json::to_string(&catalog)?);
            } else {
                if let Some(index) = &catalog.index {
                    println!(
                        "本地审核索引 · {} · {} · 身份未经验证",
                        index.maintainer, index.updated
                    );
                }
                for p in &catalog.packages {
                    let r = &p.extension;
                    let permissions = r
                        .permissions
                        .iter()
                        .map(|p| p.key())
                        .collect::<Vec<_>>()
                        .join(",");
                    println!(
                        "{} {} · {} · {} · {} · {}",
                        r.id,
                        r.version,
                        p.name,
                        r.revision,
                        permissions,
                        p.path.display()
                    );
                    if let Some(e) = catalog.index.as_ref().and_then(|i| i.entry(r)) {
                        println!("  索引已审 · 作者 {} · 来源 {}", e.author, e.source);
                    }
                }
                for issue in catalog.issues {
                    eprintln!("{issue}");
                }
                if catalog.truncated {
                    eprintln!("只显示部分结果，请缩小目录范围");
                }
            }
        }
        [cmd, dir] if cmd == "vscode" => editor::setup(Path::new(dir))?,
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
            let project = catalog::open_package(Path::new(archive))?;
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
                } else if cmd == "check" && Path::new(dir).is_file() {
                    // Maintainers can compile pending packages for review without installing.
                    let path = Path::new(dir);
                    if path.file_name().is_some_and(|n| n == "manifest.toml") {
                        Project::from_source(path)?
                    } else {
                        archive::open(path)?
                    }
                } else {
                    Project::from_dir(Path::new(dir))?
                };
                let module = compiler::compile(&project)?;
                Ok((project, module))
            };
            let (project, module) = match build() {
                Ok(pair) => pair,
                Err(e) if cmd == "compile" || cmd == "check" => {
                    let detail = format!("{e:#}");
                    let error = editor::diagnostic(&detail);
                    if cmd == "compile" {
                        println!("{error}");
                    } else {
                        eprintln!(
                            "{}:{}:{}: {}",
                            error["file"].as_str().unwrap(),
                            error["line"],
                            error["column"],
                            detail
                        );
                    }
                    std::process::exit(1);
                }
                Err(e) => return Err(e),
            };
            if cmd == "compile" {
                println!(
                    "{}",
                    serde_json::json!({"protocol": ExtensionProtocol::CURRENT,"extension":project.reference(),"module":module,"assets":project.manifest.assets})
                );
            } else if cmd == "check" {
                println!(
                    "{} {} · API {} · {} files · {} bytes",
                    project.manifest.name,
                    project.manifest.version,
                    ExtensionProtocol::CURRENT.api,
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
