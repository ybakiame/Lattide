//! Only a bounded, host-decoded square crosses the native panel pipe.
//! Scripts never receive image bytes, file paths, URLs or system handles.
use base64::prelude::*;
use image::{ImageFormat, ImageReader, Limits, imageops::FilterType};
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use std::{io::Cursor, sync::Arc};

pub const EDGE: u32 = 160;
pub const MAX_BYTES: usize = 2 * 1024 * 1024;
const PIXELS: usize = (EDGE * EDGE * 4) as usize;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Cover(Arc<[u8]>);
impl Cover {
    pub fn decode(bytes: &[u8]) -> Option<Self> {
        if bytes.len() > MAX_BYTES {
            return None;
        }
        let format = image::guess_format(bytes).ok()?;
        if !matches!(format, ImageFormat::Png | ImageFormat::Jpeg) {
            return None;
        }
        let mut reader = ImageReader::with_format(Cursor::new(bytes), format);
        let mut limits = Limits::default();
        limits.max_image_width = Some(4096);
        limits.max_image_height = Some(4096);
        limits.max_alloc = Some(48 * 1024 * 1024);
        reader.limits(limits);
        let input = reader.decode().ok()?;
        let side = input.width().min(input.height());
        if side == 0 {
            return None;
        }
        let thumb = input
            .crop_imm(
                (input.width() - side) / 2,
                (input.height() - side) / 2,
                side,
                side,
            )
            .resize_exact(EDGE, EDGE, FilterType::Triangle)
            .to_rgba8();
        Some(Self(thumb.into_raw().into()))
    }
    pub fn pixels(&self) -> Vec<u8> {
        self.0.to_vec()
    }
}
impl Serialize for Cover {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(&BASE64_STANDARD.encode(&self.0))
    }
}
impl<'de> Deserialize<'de> for Cover {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let text = String::deserialize(d)?;
        let invalid = || serde::de::Error::custom("无效的封面数据");
        if text.len() != PIXELS.div_ceil(3) * 4 {
            return Err(invalid());
        }
        let bytes = BASE64_STANDARD.decode(text).map_err(|_| invalid())?;
        if bytes.len() != PIXELS {
            return Err(invalid());
        }
        Ok(Self(bytes.into()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn restricted_thumbnail_roundtrip_and_bad_inputs() {
        assert!(Cover::decode(&vec![0; MAX_BYTES + 1]).is_none());
        assert!(Cover::decode(b"<svg/>").is_none());
        assert!(Cover::decode(b"\x89PNG\r\n\x1a\n").is_none());
        assert!(serde_json::from_str::<Cover>(r#""file:///cover.png""#).is_err());
        for format in [ImageFormat::Png, ImageFormat::Jpeg] {
            let mut bytes = Cursor::new(Vec::new());
            let img = image::RgbImage::from_pixel(250, 150, image::Rgb([70, 123, 211]));
            img.write_to(&mut bytes, format).unwrap();
            let cover = Cover::decode(bytes.get_ref()).unwrap();
            assert_eq!(cover.pixels().len(), PIXELS);
            assert_eq!(
                serde_json::from_slice::<Cover>(&serde_json::to_vec(&cover).unwrap()).unwrap(),
                cover
            );
        }
    }
}
