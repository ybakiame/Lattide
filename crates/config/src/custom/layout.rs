use super::{NodeKind, WidgetFill, is_default};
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
    pub padding_x: Option<u8>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub padding_y: Option<u8>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub margin_x: Option<u8>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub margin_y: Option<u8>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub font_size: Option<u8>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub font_weight: Option<u16>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hover_fill: Option<WidgetFill>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub focus_within_fill: Option<WidgetFill>,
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
            || [self.padding_x, self.padding_y, self.margin_x, self.margin_y]
                .into_iter()
                .flatten()
                .any(|v| v > 48)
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
        if (self.font_size.is_some() || self.font_weight.is_some())
            && !matches!(kind, Text | Heading)
        {
            return Err("字号和字重仅适用于 Label 与 Heading");
        }
        if self.font_size.is_some_and(|v| !(12..=24).contains(&v))
            || self
                .font_weight
                .is_some_and(|v| !matches!(v, 400 | 500 | 600 | 700))
        {
            return Err("字号应在 12–24 内，字重应为 400、500、600 或 700");
        }
        if (self.hover_fill.is_some() || self.focus_within_fill.is_some())
            && !matches!(kind, Row | Column | Grid | List | Wrap | Stack | Scroll)
        {
            return Err("悬停和焦点背景仅适用于布局容器");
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
