//! Raw PNG/JPEG on disk and in archives. The editor's text map carries a
//! canonical encoding, never exposed to the extension module or native tree.
use crate::project::{MAX_FILE, check_path};
use anyhow::{Result, ensure};
use base64::prelude::*;
use image::{ImageFormat, ImageReader, Limits};
use std::{
    borrow::Cow,
    io::{Cursor, Read},
};

pub fn is_image(name: &str) -> bool {
    name.starts_with("assets/")
        && (name.ends_with(".png") || name.ends_with(".jpg") || name.ends_with(".jpeg"))
}

pub fn check_name(name: &str) -> Result<()> {
    check_path(name)?;
    ensure!(is_image(name), "图片必须是 assets/ 下的 PNG 或 JPEG");
    Ok(())
}

pub(crate) fn read(name: &str, reader: impl Read) -> Result<String> {
    if !is_image(name) {
        return crate::project::read_text(reader);
    }
    let mut buf = Vec::new();
    reader.take(MAX_FILE as u64 + 1).read_to_end(&mut buf)?;
    ensure!(buf.len() <= MAX_FILE, "图片超过 128 KiB");
    Ok(BASE64_STANDARD.encode(buf))
}

pub fn bytes<'a>(name: &str, content: &'a str) -> Result<Cow<'a, [u8]>> {
    if !is_image(name) {
        return Ok(Cow::Borrowed(content.as_bytes()));
    }
    ensure!(
        content.len() <= MAX_FILE.div_ceil(3) * 4,
        "图片超过 128 KiB"
    );
    let buf = BASE64_STANDARD.decode(content)?;
    ensure!(buf.len() <= MAX_FILE, "图片超过 128 KiB");
    Ok(Cow::Owned(buf))
}

pub fn decode(name: &str, content: &str) -> Result<image::RgbaImage> {
    check_name(name)?;
    let buf = bytes(name, content)?;
    let format = image::guess_format(&buf)?;
    ensure!(
        format
            == if name.ends_with(".png") {
                ImageFormat::Png
            } else {
                ImageFormat::Jpeg
            },
        "图片格式与后缀不一致"
    );
    let mut reader = ImageReader::with_format(Cursor::new(&*buf), format);
    let mut limits = Limits::default();
    limits.max_image_width = Some(1024);
    limits.max_image_height = Some(1024);
    limits.max_alloc = Some(16 * 1024 * 1024);
    reader.limits(limits);
    let data = reader.decode()?;
    ensure!(data.width() > 0 && data.height() > 0, "图片尺寸为空");
    Ok(if data.width().max(data.height()) > 256 {
        data.thumbnail(256, 256).into_rgba8()
    } else {
        data.into_rgba8()
    })
}
