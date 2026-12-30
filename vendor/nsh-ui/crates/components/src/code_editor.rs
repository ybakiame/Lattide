//! Controlled desktop source editor using NSH's native input, selections,
//! incremental syntax highlighter, completion menu and search engine.
mod completion;
mod style;

pub use completion::{CodeCompletion, CompletionContext};
use std::rc::Rc;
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
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum CodeLanguage {
    /// JavaScript expressions, functions and modules.
    JavaScript,
    /// TypeScript with JSX.
    Tsx,
    TypeScript,
    Markdown,
    Toml,
    PlainText,
}

impl CodeLanguage {
    /// Unsupported file types remain plain text.
    pub fn from_extension(extension: &str) -> Self {
        match extension
            .trim_start_matches('.')
            .to_ascii_lowercase()
            .as_str()
        {
            "js" | "mjs" | "cjs" => Self::JavaScript,
            "tsx" => Self::Tsx,
            "ts" | "mts" | "cts" => Self::TypeScript,
            "md" | "markdown" => Self::Markdown,
            "toml" => Self::Toml,
            _ => Self::PlainText,
        }
    }

    fn grammar(self) -> &'static str {
        match self {
            Self::JavaScript => "javascript",
            Self::Tsx => "tsx",
            Self::TypeScript => "typescript",
            Self::Toml => "toml",
            Self::Markdown => "markdown",
            Self::PlainText => "plaintext",
        }
    }
}

fn position(line: usize, column: usize) -> EditorPosition {
    let index = |n: usize| u32::try_from(n.saturating_sub(1)).unwrap_or(u32::MAX);
    EditorPosition::new(index(line), index(column))
}

/// Create in the host's reactive scope. After a switch, call from after_render.
#[derive(Clone, Copy)]
pub struct CodeEditorHandle(ComponentRef<Editor>);

impl Default for CodeEditorHandle {
    fn default() -> Self {
        Self(component_ref())
    }
}

impl CodeEditorHandle {
    pub fn focus(self) -> bool {
        let Some(api) = self.0.api::<EditorApi>() else {
            return false;
        };
        api.focus();
        true
    }

    /// Focus the editor and move the caret. Both coordinates start at one.
    pub fn reveal(self, line: usize, column: usize) -> bool {
        let Some(api) = self.0.api::<EditorApi>() else {
            return false;
        };
        let pos = position(line, column);
        api.focus();
        api.set_selections(vec![EditorSelection::caret(pos)]);
        api.reveal_position(pos, false);
        true
    }
}

/// UI strings for inline search and diagnostic messages.
#[derive(Clone, Copy)]
#[non_exhaustive]
pub struct CodeLabels {
    /// Search field.
    pub find: &'static str,
    /// Previous search result.
    pub previous: &'static str,
    /// Next search result.
    pub next: &'static str,
    /// Dismiss the search row.
    pub close: &'static str,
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
        close: "关闭查找",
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
            close: "Close find",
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
        let start = position(line, column);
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
    language: Box<dyn Fn() -> CodeLanguage>,
    document: Option<Reactive<SharedString>>,
    revision: Reactive<u64>,
    read_only: Reactive<bool>,
    handle: Option<CodeEditorHandle>,
    palette: P,
    labels: CodeLabels,
    height: f32,
    items: completion::Source,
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
            language: Box::new(move || language),
            document: None,
            revision: Reactive::Static(0),
            read_only: Reactive::Static(false),
            handle: None,
            palette,
            labels: CodeLabels::default(),
            height: 216.,
            items: completion::Source::Static(vec![]),
            diagnostics: Box::new(Vec::new),
        }
    }

    /// Total editor height in points, including the find row when open.
    pub fn height(mut self, points: f32) -> Self {
        self.height = points;
        self
    }

    /// Override the English search and status labels.
    pub fn labels(mut self, labels: CodeLabels) -> Self {
        self.labels = labels;
        self
    }

    /// Offer these entries as the user types and on Ctrl+Space.
    pub fn completions(mut self, items: Vec<CodeCompletion>) -> Self {
        self.items = completion::Source::Static(items);
        self
    }

    /// Read the current dictionary on every request, with normal member filtering.
    pub fn completions_fn(mut self, read: impl Fn() -> Vec<CodeCompletion> + 'static) -> Self {
        self.items = completion::Source::Live(Box::new(read));
        self
    }

    /// Return ready-to-insert candidates for this document and caret.
    pub fn completion_provider(
        mut self,
        provide: impl Fn(CompletionContext<'_>) -> Vec<CodeCompletion> + 'static,
    ) -> Self {
        self.items = completion::Source::Provider(Box::new(provide));
        self
    }

    /// In keyed mode, read the host text once per document/revision. An edit
    /// never reloads the document. Switching discards the old undo stack.
    pub fn document_key(mut self, key: impl IntoReactive<SharedString>) -> Self {
        self.document = Some(key.into_reactive());
        self
    }

    pub fn reload_on(mut self, revision: impl IntoReactive<u64>) -> Self {
        self.revision = revision.into_reactive();
        self
    }

    pub fn language_fn(mut self, language: impl Fn() -> CodeLanguage + 'static) -> Self {
        self.language = Box::new(language);
        self
    }

    pub fn read_only(mut self, read_only: impl IntoReactive<bool>) -> Self {
        self.read_only = read_only.into_reactive();
        self
    }

    pub fn handle(mut self, handle: CodeEditorHandle) -> Self {
        self.handle = Some(handle);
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
        let config = Rc::new(self);
        let active = config.clone();
        let value = Rc::new(value);
        let change = Rc::new(change);
        each(
            move || {
                vec![(
                    active
                        .document
                        .as_ref()
                        .map(Reactive::get)
                        .unwrap_or_default(),
                    active.revision.get(),
                    (active.language)(),
                )]
            },
            Clone::clone,
            move |doc, _| {
                let (key, _, language) = doc.get();
                config
                    .clone()
                    .mount(key, language, value.clone(), change.clone())
            },
        )
    }

    fn mount(
        self: Rc<Self>,
        key: SharedString,
        language: CodeLanguage,
        value: Rc<dyn Fn() -> String>,
        change: Rc<dyn Fn(&str)>,
    ) -> impl IntoElement {
        let (id, labels, p) = (self.id, self.labels, self.palette);
        let controls = Controls::new(self.handle.unwrap_or_default(), self.items.enabled());
        let config = self.clone();
        let problems = computed(move || {
            (config.diagnostics)()
                .into_iter()
                .map(|d| d.0)
                .collect::<Vec<_>>()
        });
        let mut triggers = match language {
            CodeLanguage::JavaScript | CodeLanguage::TypeScript => vec![".".into()],
            CodeLanguage::Tsx => vec![".".into(), "<".into()],
            _ => vec![],
        };
        if matches!(self.items, completion::Source::Provider(_)) {
            triggers.extend(["/".into(), "-".into()]);
        }
        let provider = self.clone();
        let read_only = self.read_only.clone();
        let source = nsh_base::editor()
            .component_ref(&controls.editor)
            .test_id(id)
            .accessibility_label(self.label.clone())
            .language(language.grammar())
            .read_only(read_only.clone())
            .auto_close(language != CodeLanguage::PlainText)
            .styles(move || style::parts(p()))
            .line_numbers(true)
            .highlighting(language != CodeLanguage::PlainText)
            .soft_wrap(true)
            .tab_size(2u32)
            .font_size(move || px(Type::Supporting.editor_metrics().0))
            .line_height(move || px(Type::Supporting.editor_metrics().1))
            .completion(move || controls.can_complete && !read_only.get())
            .completion_trigger_characters(triggers)
            .on_completion_request(move |req: &EditorCompletionRequest| {
                if let Some(api) = controls.editor.api::<EditorApi>() {
                    let list = provider.items.request(&key, language, &api.value(), req);
                    api.present_completions(req.id, list, None);
                }
            })
            .on_focus(move || controls.focused.set(true))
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
            .min_h_0()
            .flex_1()
            .on_change(move |v: &SharedString| change(v));
        let source = if self.document.is_some() {
            source.default_value(SharedString::from(untracked(|| value())))
        } else {
            source.value(move || SharedString::from(value()))
        };
        let frame = element_ref();
        view()
            .gap_2()
            .child(
                view()
                    .element_ref(&frame)
                    .rounded(scale::container_radius)
                    .focus_within(move |s| chrome::focus_ring(s, p))
                    .child(
                        view()
                            .h(px(self.height))
                            .bg(move || p().panel)
                            .border_1()
                            .border_color(move || p().border)
                            .rounded(scale::container_radius)
                            .overflow_hidden()
                            .child(controls.search(id, labels, p, self.read_only.clone(), frame))
                            .child(source),
                    ),
            )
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
    query: Signal<String>,
    matches: Signal<EditorSearchResult>,
}

impl Controls {
    fn new(handle: CodeEditorHandle, can_complete: bool) -> Self {
        Self {
            editor: handle.0,
            focused: signal(false),
            can_complete,
            query: signal(String::new()),
            matches: signal(EditorSearchResult::default()),
        }
    }

    fn search(
        self,
        id: &'static str,
        labels: CodeLabels,
        p: impl Palette,
        read_only: Reactive<bool>,
        frame: ElementRef,
    ) -> impl IntoElement {
        let Self {
            editor,
            focused,
            can_complete,
            query,
            matches,
        } = self;
        let open = signal(false);
        let finding = signal(false);
        let row = element_ref();
        row.on_focus_in(move || finding.set(true));
        row.on_focus_out(move || finding.set(false));
        let search = element_ref();
        let close = move || {
            open.set(false);
            query.set(String::new());
            if let Some(api) = editor.api::<EditorApi>() {
                api.focus();
            }
        };
        let find = move |cmd| {
            if let Some(api) = editor.api::<EditorApi>() {
                api.run(cmd);
            }
        };
        let options = || KeyOptions {
            when: When::Always,
            for_focus: true,
            ..Default::default()
        };
        // Keep the same Escape binding while moving between the query and
        // the source. A completion or snippet opened later gets first refusal.
        let within = signal(false);
        frame.on_focus_in(move || within.set(true));
        frame.on_focus_out(move || within.set(false));
        effect(move || {
            if within.get() && open.get() {
                on_key_with("escape", options(), move |_| close());
            }
        });
        effect(move || {
            if focused.get() && can_complete && !read_only.get() {
                for key in ["ctrl+space", "alt+/"] {
                    on_key_with(key, options(), move |_| {
                        if let Some(api) = editor.api::<EditorApi>() {
                            api.show_completions();
                        }
                    });
                }
            }
            if focused.get() || finding.get() {
                on_key_with("mod+f", options(), move |_| {
                    if let Some(api) = editor.api::<EditorApi>() {
                        api.hide_completions();
                        if focused.get_untracked() {
                            let selection = api.selected_text();
                            if !selection.is_empty() && !selection.contains(['\n', '\r']) {
                                query.set(selection);
                            }
                        }
                    }
                    if open.get_untracked() {
                        search.focus();
                        search.select_all();
                    } else {
                        open.set(true);
                    }
                });
            }
            if finding.get() {
                for (key, cmd) in [
                    ("shift+enter", EditorCommand::FindPrevious),
                    ("shift+f3", EditorCommand::FindPrevious),
                    ("f3", EditorCommand::FindNext),
                ] {
                    on_key_with(key, options(), move |_| find(cmd));
                }
            }
        });
        when(
            move || open.get(),
            move || {
                let tool = move |key: &str, name: &'static str, icon| {
                    feedback(p)
                        .test_id(&format!("{id}-{key}"))
                        .accessibility_label(name)
                        .h(|| ControlSize::Compact.height())
                        .min_w(|| ControlSize::Compact.height())
                        .rounded(|| ControlSize::Compact.radius())
                        .items_center()
                        .justify_center()
                        .text_color(move || p().text)
                        .child(glyph(icon, ControlSize::Compact.icon()))
                };
                let count = move || {
                    if query.with(String::is_empty) {
                        return String::new();
                    }
                    matches.with(|r| format!("{}/{}", r.current.map_or(0, |n| n + 1), r.count))
                };
                let empty = move || matches.with(|r| r.count == 0);
                view()
                    .element_ref(&row)
                    .bg(move || p().inset)
                    .border_b_1()
                    .border_color(move || p().hairline)
                    .p(px(scale::space::SM))
                    .flex_row()
                    .items_center()
                    .gap_1()
                    .text_color(move || p().muted)
                    .child(
                        view()
                            .px_1()
                            .child(glyph(icons::SEARCH, ControlSize::Compact.icon())),
                    )
                    .child(
                        view().min_w_0().flex_1().child(
                            input(p, labels.find)
                                .test_id(format!("{id}-find"))
                                .size(ControlSize::Compact)
                                .placeholder(labels.find)
                                .auto_correct(false)
                                .auto_focus(true)
                                .select_on_focus(true)
                                .focus_ref(search)
                                .description(move || count().into())
                                .value(move || query.get())
                                .on_change(move |s| query.set(s.to_owned()))
                                .on_submit(move |_| find(EditorCommand::FindNext))
                                .build()
                                .submit_behavior(nsh_core::SubmitBehavior::Submit),
                        ),
                    )
                    .child(Type::Supporting.apply(count).tabular_nums().px_1())
                    .child(
                        tool("previous", labels.previous, icons::CHEVRON_UP)
                            .disabled(empty)
                            .disabled_style(|s| s.opacity(scale::DISABLED))
                            .on_press(move || find(EditorCommand::FindPrevious)),
                    )
                    .child(
                        tool("next", labels.next, icons::CHEVRON_DOWN)
                            .disabled(empty)
                            .disabled_style(|s| s.opacity(scale::DISABLED))
                            .on_press(move || find(EditorCommand::FindNext)),
                    )
                    .child(tool("close", labels.close, icons::X).on_press(close))
            },
        )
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
                CodeEditorHandle(self.editor)
                    .reveal(pos.line as usize + 1, pos.column as usize + 1);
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
