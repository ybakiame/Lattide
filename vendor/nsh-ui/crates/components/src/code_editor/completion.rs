use nsh_base::editor::{EditorCompletionItem, EditorCompletionKind};
use nsh_core::prelude::SharedString;

/// A host-provided symbol or snippet. NSH filters the menu as typing continues.
#[derive(Clone)]
pub struct CodeCompletion(EditorCompletionItem);

impl CodeCompletion {
    /// Insert a literal symbol. A dotted label (e.g. `Math.max`) also offers
    /// just its member (`max`) after the user types the receiver and dot.
    pub fn new(label: impl Into<SharedString>, detail: impl Into<SharedString>) -> Self {
        let mut item = EditorCompletionItem::new(label);
        item.detail = Some(detail.into());
        Self(item)
    }

    /// Insert an LSP snippet with tab stops and an optional final caret ($0).
    pub fn snippet(
        label: impl Into<SharedString>,
        body: impl Into<SharedString>,
        detail: impl Into<SharedString>,
    ) -> Self {
        let mut item = Self::new(label, detail);
        item.0.kind = Some(EditorCompletionKind::Snippet);
        item.0.insert_text = Some(body.into());
        item
    }
}

/// Inspect only the text before the query on its own line. Editor positions
/// count UTF-16 units and Rust slices count bytes, including around emoji.
fn before_query(line: &str, column: usize) -> Option<&str> {
    let mut units = 0;
    for (i, ch) in line.char_indices() {
        if units == column {
            return Some(&line[..i]);
        }
        units += ch.len_utf16();
    }
    (units == column).then_some(line)
}

fn receiver(before: &str) -> Option<&str> {
    before
        .strip_suffix('.')?
        .trim_end_matches('?')
        .rsplit(|c: char| !c.is_alphanumeric() && !matches!(c, '_' | '$' | '.'))
        .next()
        .filter(|s| !s.is_empty())
}

pub(super) fn suggestions(
    items: &[CodeCompletion],
    source: &str,
    line: u32,
    column: u32,
    query: &str,
) -> Vec<EditorCompletionItem> {
    let start = (column as usize).saturating_sub(query.encode_utf16().count());
    let before = source
        .split('\n')
        .nth(line as usize)
        .and_then(|text| before_query(text, start))
        .unwrap_or_default();
    let owner = receiver(before);
    items
        .iter()
        .filter_map(|CodeCompletion(item)| {
            if before.ends_with('<') {
                // The trigger is outside NSH's replacement range.
                let mut entry = item.clone();
                if let Some(body) = item.insert_text.as_deref() {
                    entry.insert_text = Some(body.strip_prefix('<')?.to_owned().into());
                } else if !item.label.starts_with(char::is_uppercase) {
                    return None;
                }
                return Some(entry);
            }
            let Some(owner) = owner else {
                return Some(item.clone());
            };
            let member = item.label.strip_prefix(owner)?.strip_prefix('.')?;
            let mut entry = item.clone();
            entry.label = member.to_owned().into();
            if let Some(body) = &item.insert_text
                && let Some(rest) = body.strip_prefix(owner).and_then(|s| s.strip_prefix('.'))
            {
                entry.insert_text = Some(rest.to_owned().into());
            }
            Some(entry)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn member_completion_uses_utf16_and_keeps_snippet_placeholders() {
        let items = [
            CodeCompletion::new("data.clock", "时钟"),
            CodeCompletion::snippet("data.format", "data.format(${1:date})$0", "格式化"),
            CodeCompletion::new("date", "日期"),
        ];
        let line = "const 你 = '🌙'; data?.fo";
        let source = format!("one\r\n{line}");
        let rows = suggestions(&items, &source, 1, line.encode_utf16().count() as u32, "fo");
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0].label.as_str(), "clock");
        assert_eq!(rows[1].insert_text.as_deref(), Some("format(${1:date})$0"));
        assert_eq!(suggestions(&items, "da", 0, 2, "da").len(), 3);
        assert_eq!(before_query("🌙data.", 1), None);
    }

    #[test]
    fn tsx_opening_tag_keeps_exactly_one_bracket() {
        let rows = suggestions(
            &[
                CodeCompletion::snippet("Row", "<Row>$0</Row>", "横向布局"),
                CodeCompletion::new("Label", "文本"),
                CodeCompletion::new("data", "参数"),
            ],
            "  <Ro",
            0,
            5,
            "Ro",
        );
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0].insert_text.as_deref(), Some("Row>$0</Row>"));
    }
}
