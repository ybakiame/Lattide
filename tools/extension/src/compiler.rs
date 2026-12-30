use anyhow::{Result, ensure};
use lattide_ext::project::{ENTRY, Project};
use nsh_bundler::{BundleOptions, Imported, bundle};
pub fn compile(project: &Project) -> Result<String> {
    // NSH normally searches ancestor directories and resolves packages outside the entry.
    // Only materialize our validated dependency closure, with our own project root.
    let temp = tempfile::tempdir()?;
    project.write_to(temp.path())?;
    std::fs::write(temp.path().join("nsh.json"), "{}")?;
    let built = bundle(&BundleOptions {
        entry: temp.path().join(ENTRY),
        extension: Some(project.manifest.id.clone()),
        ..Default::default()
    })
    .map_err(|e| {
        anyhow::anyhow!(
            "{}",
            e.plain.replace(&temp.path().to_string_lossy()[..], ".")
        )
    })?;
    ensure!(
        built.natives.iter().all(|s| s == "nsh:rt")
            && built.assets.is_empty()
            && built.chunks.is_empty(),
        "不支持附加原生模块、资源或动态分块"
    );
    for imports in built.native_use.imports.values() {
        ensure!(
            matches!(imports, Imported::Names(names) if names.iter().all(|name|matches!(name.as_str(), "component" | "merge"))),
            "需要当前预览宿主未提供的 NSH 接口"
        );
    }
    ensure!(built.code.len() <= 256 * 1024, "编译结果超过 256 KiB");
    Ok(built.code)
}
