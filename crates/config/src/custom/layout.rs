use super::{NodeKind, is_default};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Align {
    Start,
    Center,
    End,
    Stretch,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Justify {
    Start,
    Center,
    End,
    Between,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default, deny_unknown_fields)]
pub struct WidgetLayout {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub width: Option<u16>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub height: Option<u16>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub min_width: Option<u16>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub max_width: Option<u16>,
    #[serde(skip_serializing_if = "is_default")]
    pub padding: u8,
    #[serde(skip_serializing_if = "is_default")]
    pub margin: u8,
    #[serde(skip_serializing_if = "is_default")]
    pub clip: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub align: Option<Align>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub justify: Option<Justify>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub columns: Option<u8>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub min_cell: Option<u16>,
}
impl WidgetLayout {
    pub(super) fn validate(self, kind: NodeKind) -> Result<(), &'static str> {
        use NodeKind::*;
        if self.padding > 48
            || self.margin > 48
            || [self.width, self.height, self.min_width, self.max_width]
                .into_iter()
                .flatten()
                .any(|v| !(1..=2048).contains(&v))
            || self.min_width.unwrap_or(1) > self.max_width.unwrap_or(2048)
            || self.width.is_some_and(|w| {
                w < self.min_width.unwrap_or(1) || w > self.max_width.unwrap_or(2048)
            })
        {
            return Err("逻辑尺寸需在 1–2048 内并符合最小与最大宽度，内外边距最大 48");
        }
        if kind == Grid {
            if !matches!(self.columns, Some(1..=12))
                || self.min_cell.is_some_and(|v| !(16..=1024).contains(&v))
            {
                return Err("Grid 需要 1–12 列，最小单元宽度可设为 16–1024");
            }
        } else if self.columns.is_some() || self.min_cell.is_some() {
            return Err("columns 和 minCell 仅适用于 Grid");
        }
        if (self.align.is_some() || self.justify.is_some())
            && !matches!(kind, Row | Column | Wrap | List)
        {
            return Err("align 和 justify 适用于 Row、Column、Wrap、List");
        }
        if kind == Scroll && self.height.is_none() {
            return Err("Scroll 需要明确指定 height");
        }
        Ok(())
    }
}
