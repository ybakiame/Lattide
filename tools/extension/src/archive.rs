use crate::project::{Files, MAX_FILES, MAX_TOTAL, Project};
use anyhow::{Result, ensure};
use std::{
    fs::File,
    io::{Cursor, Read, Write},
    path::Path,
};
use zip::{ZipArchive, ZipWriter, write::SimpleFileOptions};

pub fn pack(project: &Project, path: &Path) -> Result<()> {
    ensure!(
        path.extension().is_some_and(|ext| ext == "lattide"),
        "请使用 .lattide 后缀"
    );
    let mut temp = tempfile::NamedTempFile::new_in(path.parent().unwrap())?;
    let mut zip = ZipWriter::new(temp.as_file_mut());
    for (name, text) in &project.files {
        zip.start_file(
            name,
            SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated),
        )?;
        zip.write_all(&crate::assets::bytes(name, text)?)?;
    }
    zip.finish()?;
    temp.persist_noclobber(path)?;
    Ok(())
}

pub fn open(path: &Path) -> Result<Project> {
    let mut bytes = Vec::new();
    File::open(path)?
        .take(2 * MAX_TOTAL as u64 + 1)
        .read_to_end(&mut bytes)?;
    ensure!(bytes.len() <= 2 * MAX_TOTAL, "压缩包超过 2 MiB");
    let mut zip = ZipArchive::new(Cursor::new(bytes))?;
    ensure!(zip.len() <= MAX_FILES, "文件数超过 128");
    zip.validate_header_consistency()?;
    let mut files = Files::new();
    let mut total = 0;
    for i in 0..zip.len() {
        let file = zip.by_index(i)?;
        ensure!(
            file.is_file() && !file.is_symlink(),
            "压缩包只能包含普通文件"
        );
        let name = std::str::from_utf8(file.name_raw())?.to_owned();
        ensure!(name.is_ascii() && file.name()? == name, "文件名编码无效");
        crate::project::check_path(&name)?;
        let size = file.size();
        let text = crate::assets::read(&name, file)?;
        let actual = crate::assets::bytes(&name, &text)?.len();
        total += actual;
        ensure!(
            actual as u64 == size && total <= MAX_TOTAL,
            "解压长度不匹配或超过 1 MiB"
        );
        ensure!(files.insert(name, text).is_none(), "压缩包内有重名文件");
    }
    // Never extract by ZIP path. Rebuild the project from its entry, rejecting extras.
    Project::from_files(files)
}
