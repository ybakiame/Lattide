//! Local channels. Never use a channel name as a path.
use serde::{Deserialize, Deserializer, de::Error};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct BuildSource([u8; 8]);

impl serde::Serialize for BuildSource {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(&self.name())
    }
}
impl<'de> Deserialize<'de> for BuildSource {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        Self::parse(&String::deserialize(d)?).map_err(D::Error::custom)
    }
}

impl BuildSource {
    pub const DEFAULT: Self = Self(*b"build\0\0\0");

    pub fn parse(name: &str) -> Result<Self, &'static str> {
        name.strip_prefix("local.")
            .and_then(|id| Self::from_id(id.as_bytes()))
            .ok_or("构建来源应为 local. 加 1–8 个小写字母或数字，以字母开头")
    }

    fn from_id(id: &[u8]) -> Option<Self> {
        if !(1..=8).contains(&id.len())
            || !id[0].is_ascii_lowercase()
            || !id
                .iter()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit())
        {
            return None;
        }
        let mut bytes = [0; 8];
        bytes[..id.len()].copy_from_slice(id);
        Some(Self(bytes))
    }

    pub fn name(self) -> String {
        format!(
            "local.{}",
            std::str::from_utf8(&self.0).unwrap().trim_end_matches('\0')
        )
    }

    pub fn bytes(self) -> [u8; 8] {
        self.0
    }

    pub fn from_bytes(bytes: [u8; 8]) -> Option<Self> {
        let end = bytes.iter().rposition(|&b| b != 0)?;
        Self::from_id(&bytes[..=end])
    }
}

pub(super) fn default_source() -> Option<BuildSource> {
    Some(BuildSource::DEFAULT)
}

pub(super) fn deserialize<'de, D: Deserializer<'de>>(
    d: D,
) -> Result<Option<BuildSource>, D::Error> {
    let name = String::deserialize(d)?;
    match name.as_str() {
        "off" => Ok(None),
        s => BuildSource::parse(s).map(Some).map_err(D::Error::custom),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Config;

    #[test]
    fn one_canonical_local_source_survives_settings_edits() {
        let parse =
            |line: &str| Config::parse(&format!("{line}\ngap=8\ncolumn_width=50\nbar=true"));
        assert_eq!(parse("").unwrap().build_source, Some(BuildSource::DEFAULT));
        for name in ["off", "local.ci2", "local.abcdefgh"] {
            let mut config = parse(&format!("build_source='{name}'")).unwrap();
            if let Some(source) = config.build_source {
                assert_eq!(source.name(), name);
                assert_eq!(BuildSource::from_bytes(source.bytes()), Some(source));
            } else {
                assert_eq!(name, "off");
            }
            config.gap = 9;
            let saved = config.edit("gap=8\ncolumn_width=50\nbar=true").unwrap();
            assert_eq!(Config::parse(&saved).unwrap(), config);
        }
        for bad in [
            "core.build",
            "workspace.active",
            "local.",
            "local.Build",
            "local.3ci",
            "local.ci.a",
            "local.abcdefghi",
            "local.ci/",
            " local.ci",
            "local.*",
        ] {
            assert!(parse(&format!("build_source='{bad}'")).is_err());
        }
        assert!(parse("build_source='local.ci'\nbuild_source='local.build'").is_err());
        assert!(parse("widgets=['build','build']").is_err());
        assert_eq!(BuildSource::from_bytes(*b"ci\0abcde"), None);
    }
}
