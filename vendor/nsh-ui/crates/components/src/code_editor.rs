//! Controlled desktop source editor using NSH's native input, selections,
//! incremental syntax highlighter, completion menu and search engine.
mod completion;
mod style;

pub use completion::CodeCompletion;
pub use style::sync_syntax_palette;

use crate::{
    Palette, chrome, feedback,
    icon::{glyph, icons},
    input::input,
    scale::{self, ControlSize, Type},
};
use nsh_base::{
    Editor, EditorApi, EditorCommand, EditorDiagnostic, EditorDiagnosticSeverity, EditorPosition,
    EditorRange, EditorSearch, EditorSearchResult, EditorSelection,
    editor::EditorCompletionRequest,
};
use nsh_core::{keymap::When, prelude::*};

/// Source grammar, including indentation and bracket handling.
#[derive(Clone, Copy)]
pub enum CodeLanguage {
    /// JavaScript expressions, functions and modules.
    JavaScript,
    /// TypeScript with JSX.
    Tsx,
}

/// UI strings for the toolbar and diagnostic messages.
#[derive(Clone, Copy)]
#[non_exhaustive]
pub struct CodeLabels {
    /// Search field.
    pub find: &'static str,
    /// Previous search result.
    pub previous: &'static str,
    /// Next search result.
    pub next: &'static str,
    /// Request a completion.
    pub complete: &'static str,
    /// Error severity.
    pub error: &'static str,
    /// Warning severity.
    pub warning: &'static str,
}

impl CodeLabels {
    /// Simplified Chinese.
    pub const ZH_CN: Self = Self {
        find: "查找",
        previous: "上一处",
        next: "下一处",
        complete: "补全",
        error: "错误",
        warning: "警告",
    };
}

impl Default for CodeLabels {
    fn default() -> Self {
        Self {
            find: "Find",
            previous: "Previous match",
            next: "Next match",
            complete: "Complete",
            error: "Error",
            warning: "Warning",
        }
    }
}

/// A diagnostic in the current document. Positions start at one and columns
/// count UTF-16 code units, matching JavaScript strings. Empty ranges mark the
/// next character or the end of the line.
#[derive(Clone, PartialEq)]
pub struct CodeDiagnostic(EditorDiagnostic);

impl CodeDiagnostic {
    /// Mark an error at a one-based line and column.
    pub fn error(line: usize, column: usize, message: impl Into<SharedString>) -> Self {
        let index = |n: usize| u32::try_from(n.saturating_sub(1)).unwrap_or(u32::MAX);
        let start = EditorPosition::new(index(line), index(column));
        let mut diagnostic = EditorDiagnostic::default();
        diagnostic.range = EditorRange::new(start, start);
        diagnostic.message = message.into();
        Self(diagnostic)
    }

    /// Mark a warning at a one-based line and column.
    pub fn warning(line: usize, column: usize, message: impl Into<SharedString>) -> Self {
        let mut value = Self::error(line, column, message);
        value.0.severity = EditorDiagnosticSeverity::Warning;
        value
    }

    /// Highlight this many UTF-16 code units within the line.
    pub fn length(mut self, units: usize) -> Self {
        self.0.range.end.column = self
            .0
            .range
            .start
            .column
            .saturating_add(u32::try_from(units).unwrap_or(u32::MAX));
        self
    }
}

/// Styled source editor. The host owns the document, completion dictionary
/// and diagnostics. The native editor owns IME composition, undo and selection.
pub struct CodeEditor<P> {
    id: &'static str,
    label: SharedString,
    language: CodeLanguage,
    palette: P,
    labels: CodeLabels,
    height: f32,
    items: Vec<CodeCompletion>,
    diagnostics: Box<dyn Fn() -> Vec<CodeDiagnostic>>,
}

impl<P: Palette> CodeEditor<P> {
    /// Set a stable automation ID, a localized accessible name and the grammar.
    pub fn new(
        id: &'static str,
        label: impl Into<SharedString>,
        language: CodeLanguage,
        palette: P,
    ) -> Self {
        Self {
            id,
            label: label.into(),
            language,
            palette,
            labels: CodeLabels::default(),
            height: 216.,
            items: vec![],
            diagnostics: Box::new(Vec::new),
        }
    }

    /// Height of the scrolling text viewport in points, excluding the toolbar.
    pub fn height(mut self, points: f32) -> Self {
        self.height = points;
        self
    }

    /// Override the English toolbar and status labels.
    pub fn labels(mut self, labels: CodeLabels) -> Self {
        self.labels = labels;
        self
    }

    /// Offer these entries as the user types and on Ctrl+Space.
    pub fn completions(mut self, items: Vec<CodeCompletion>) -> Self {
        self.items = items;
        self
    }

    /// Bind to diagnostics for the current document.
    pub fn diagnostics(mut self, read: impl Fn() -> Vec<CodeDiagnostic> + 'static) -> Self {
        self.diagnostics = Box::new(read);
        self
    }

    /// Mount the editor. Update the host's document from `change` on every edit.
    pub fn render(
        self,
        value: impl Fn() -> String + 'static,
        change: impl Fn(&str) + 'static,
    ) -> impl IntoElement {
        let Self {
            id,
            label,
            language,
            palette: p,
            labels,
            height,
            items,
            diagnostics,
        } = self;
        let controls = Controls::new(!items.is_empty());
        let problems = computed(move || diagnostics().into_iter().map(|d| d.0).collect::<Vec<_>>());
        let triggers = match language {
            CodeLanguage::JavaScript => vec![".".into()],
            CodeLanguage::Tsx => vec![".".into(), "<".into()],
        };
        let source = nsh_base::editor()
            .component_ref(&controls.editor)
            .test_id(id)
            .accessibility_label(label)
            .language(match language {
                CodeLanguage::JavaScript => "javascript",
                CodeLanguage::Tsx => "tsx",
            })
            .styles(move || style::parts(p()))
            .line_numbers(true)
            .highlighting(true)
            .soft_wrap(true)
            .tab_size(2u32)
            .font_size(move || px(Type::Supporting.editor_metrics().0))
            .line_height(move || px(Type::Supporting.editor_metrics().1))
            .completion(controls.can_complete)
            .completion_trigger_characters(triggers)
            .on_completion_request(move |req: &EditorCompletionRequest| {
                if let Some(api) = controls.editor.api::<EditorApi>() {
                    let list = completion::suggestions(
                        &items,
                        &api.value(),
                        req.position.line,
                        req.position.column,
                        &req.query,
                    );
                    api.present_completions(req.id, list, None);
                }
            })
            .on_focus(move || {
                controls.focused.set(true);
                if controls.waiting.get_untracked() {
                    controls.waiting.set(false);
                    controls.complete();
                }
            })
            .on_blur(move || controls.focused.set(false))
            .diagnostics(move || problems.get())
            .search(move || {
                controls
                    .query
                    .with(|s| (!s.is_empty()).then(|| EditorSearch::new(s.clone())))
            })
            .on_search_change(move |result: &EditorSearchResult| {
                controls.matches.set(result.clone())
            })
            .text_color(move || p().text)
            .bg(move || p().panel)
            .border_1()
            .border_color(move || p().border)
            .rounded(scale::container_radius)
            .focus_within(move |s| chrome::focus_ring(s, p))
            .h(px(height))
            .value(move || SharedString::from(value()))
            .on_change(move |v: &SharedString| change(v));
        view()
            .gap_2()
            .child(controls.toolbar(id, labels, p))
            .child(source)
            .child(dynamic(move || {
                problems.with(|all| {
                    all.iter()
                        .enumerate()
                        .map(|(i, d)| controls.problem(id, labels, p, i, d))
                        .collect::<Vec<_>>()
                })
            }))
    }
}

#[derive(Clone, Copy)]
struct Controls {
    editor: ComponentRef<Editor>,
    focused: Signal<bool>,
    can_complete: bool,
    waiting: Signal<bool>,
    query: Signal<String>,
    matches: Signal<EditorSearchResult>,
}

impl Controls {
    fn new(can_complete: bool) -> Self {
        Self {
            editor: component_ref::<Editor>(),
            focused: signal(false),
            can_complete,
            waiting: signal(false),
            query: signal(String::new()),
            matches: signal(EditorSearchResult::default()),
        }
    }

    fn complete(self) {
        if let Some(api) = self.editor.api::<EditorApi>() {
            if self.focused.get_untracked() {
                api.show_completions();
            } else {
                // NSH drops completion replies until its IME sink has focus.
                self.waiting.set(true);
                api.focus();
            }
        }
    }

    fn toolbar(self, id: &'static str, labels: CodeLabels, p: impl Palette) -> impl IntoElement {
        let Self {
            editor,
            focused,
            can_complete,
            query,
            matches,
            ..
        } = self;
        let search = element_ref();
        let finding = signal(false);
        let find = move |cmd| {
            if let Some(api) = editor.api::<EditorApi>() {
                api.run(cmd);
            }
        };
        effect(move || {
            let options = || KeyOptions {
                when: When::Always,
                for_focus: true,
                ..Default::default()
            };
            if focused.get() {
                if can_complete {
                    on_key_with("ctrl+space", options(), move |_| self.complete());
                }
                on_key_with("mod+f", options(), move |_| {
                    search.focus();
                    search.select_all();
                });
            }
            if finding.get() {
                on_key_with("escape", options(), move |_| {
                    query.set(String::new());
                    if let Some(api) = editor.api::<EditorApi>() {
                        api.focus();
                    }
                });
                on_key_with("shift+enter", options(), move |_| {
                    find(EditorCommand::FindPrevious)
                });
            }
        });
        let tool = move |key: &str, name: String, content: AnyElement| {
            feedback(p)
                .test_id(&format!("{id}-{key}"))
                .accessibility_label(name)
                .h(|| ControlSize::Regular.height())
                .min_w(|| ControlSize::Regular.height())
                .px_2()
                .rounded(|| ControlSize::Regular.radius())
                .items_center()
                .justify_center()
                .text_color(move || p().text)
                .child(content)
        };
        let mut toolbar = view()
            .flex_row()
            .items_center()
            .gap_1()
            .child(
                view().min_w_0().flex_1().child(
                    input(p, labels.find)
                        .test_id(format!("{id}-find"))
                        .placeholder(format!("{}  {}", labels.find, key_label("mod+f")))
                        .auto_correct(false)
                        .value(move || query.get())
                        .on_change(move |s| query.set(s.to_owned()))
                        .on_submit(move |_| find(EditorCommand::FindNext))
                        .build()
                        .element_ref(&search)
                        .on_focus(move || finding.set(true))
                        .on_blur(move || finding.set(false)),
                ),
            )
            .child(
                Type::Supporting
                    .apply(move || {
                        if query.with(String::is_empty) {
                            return String::new();
                        }
                        matches.with(|r| format!("{}/{}", r.current.map_or(0, |n| n + 1), r.count))
                    })
                    .tabular_nums()
                    .text_color(move || p().muted),
            )
            .child(
                tool(
                    "previous",
                    labels.previous.into(),
                    glyph(icons::CHEVRON_UP, ControlSize::Regular.icon()),
                )
                .disabled(move || matches.with(|result| result.count == 0))
                .disabled_style(|s| s.opacity(scale::DISABLED))
                .on_press(move || find(EditorCommand::FindPrevious)),
            )
            .child(
                tool(
                    "next",
                    labels.next.into(),
                    glyph(icons::CHEVRON_DOWN, ControlSize::Regular.icon()),
                )
                .disabled(move || matches.with(|result| result.count == 0))
                .disabled_style(|s| s.opacity(scale::DISABLED))
                .on_press(move || find(EditorCommand::FindNext)),
            );
        if can_complete {
            let hint = format!("{}  {}", labels.complete, key_label("ctrl+space"));
            toolbar = toolbar.child(
                tool(
                    "complete",
                    hint.clone(),
                    Type::Label.apply(hint).into_element(),
                )
                .on_press(move || self.complete()),
            );
        }
        toolbar
    }

    fn problem(
        self,
        id: &'static str,
        labels: CodeLabels,
        p: impl Palette,
        i: usize,
        d: &EditorDiagnostic,
    ) -> AnyElement {
        let warning = d.severity == EditorDiagnosticSeverity::Warning;
        let kind = if warning {
            labels.warning
        } else {
            labels.error
        };
        let pos = d.range.start;
        let title = format!(
            "{}  {}:{}  {}",
            kind,
            pos.line.saturating_add(1),
            pos.column.saturating_add(1),
            d.message
        );
        feedback(p)
            .test_id(&format!("{id}-problem-{i}"))
            .accessibility_label(title.clone())
            .px_2()
            .py_1()
            .rounded(|| ControlSize::Compact.radius())
            .items_start()
            .on_press(move || {
                if let Some(api) = self.editor.api::<EditorApi>() {
                    api.focus();
                    api.set_selections(vec![EditorSelection::caret(pos)]);
                    api.reveal_position(pos, false);
                }
            })
            .child(
                Type::Supporting
                    .apply(title)
                    .text_color(move || if warning { p().warning } else { p().error }),
            )
            .into_element()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn diagnostics_use_utf16_positions_and_exclusive_end() {
        let col = "🙂时".encode_utf16().count() + 1;
        let diagnostic = CodeDiagnostic::warning(3, col, "检查此处").length(2).0;
        assert_eq!(diagnostic.range.start, EditorPosition::new(2, 3));
        assert_eq!(diagnostic.range.end, EditorPosition::new(2, 5));
        assert_eq!(diagnostic.severity, EditorDiagnosticSeverity::Warning);
        assert_eq!(
            CodeDiagnostic::error(0, 0, "").0.range.start,
            EditorPosition::default()
        );
    }
}
