use super::slash;
use super::{has_lossy_constructs, markdown_preview, preserve_markdown, rich_classes, rich_styles};
use crate::{
    Palette,
    button::{ButtonVariant, button},
    chrome,
    icon::icons,
    scale::{self, ControlSize, Type, space},
};
use markdown::mdast;
use nsh_base::rich_editor::{
    extensions::{ExtensionManager, kit},
    formats::{DocFormat, MarkdownFormat},
    state::{EditorState, EditorStateConfig, Selection},
    view::{EditorSession, NodeViews, rich_editor},
};
use nsh_core::{
    element::{Style, StyleRefinement},
    prelude::*,
};
use serde_json::json;
use std::{
    future::poll_fn,
    rc::Rc,
    sync::{Arc, Mutex, OnceLock},
    task::{Poll, Waker},
};

/// On error retain the host's last good source. Unsupported input can be
/// reopened in source mode. On a failed edit keep the session open for undo.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MarkdownError {
    Lossy,
    Parse,
    Serialize,
}

/// The editable schema excludes image nodes even for clipboard and input
/// rules. The starter link mark has no link-opening plugin.
fn kit_manager() -> &'static ExtensionManager {
    static KIT: OnceLock<ExtensionManager> = OnceLock::new();
    KIT.get_or_init(|| {
        ExtensionManager::with_core(vec![
            kit::starter_kit().configure(json!({"image":false})),
            kit::table_kit(),
        ])
        .expect("valid Markdown editing extensions")
    })
}

fn unsupported(node: &mdast::Node) -> bool {
    use mdast::Node::*;
    match node {
        Html(_)
        | FootnoteReference(_)
        | FootnoteDefinition(_)
        | Image(_)
        | ImageReference(_)
        | Definition(_)
        | LinkReference(_)
        | Yaml(_)
        | Toml(_) => true,
        Code(code) => code.meta.is_some(),
        _ => node
            .children()
            .is_some_and(|children| children.iter().any(unsupported)),
    }
}

fn parse(source: &str, slash_menu: bool) -> Result<EditorState, MarkdownError> {
    if has_lossy_constructs(source) {
        return Err(MarkdownError::Lossy);
    }
    let tree = markdown::to_mdast(source, &markdown::ParseOptions::gfm())
        .map_err(|_| MarkdownError::Parse)?;
    if unsupported(&tree) {
        return Err(MarkdownError::Lossy);
    }
    let manager = kit_manager();
    let schema = manager.schema();
    let format = MarkdownFormat::default();
    let doc = format
        .parse(schema, source)
        .map_err(|_| MarkdownError::Parse)?;
    let canonical = format
        .serialize(&doc)
        .map_err(|_| MarkdownError::Serialize)?;
    if !format.losses(&doc).is_empty()
        || format.parse(schema, &canonical).as_ref().ok() != Some(&doc)
    {
        return Err(MarkdownError::Lossy);
    }
    let mut plugins = manager.plugins();
    if slash_menu {
        plugins.insert(0, slash::plugin());
    }
    EditorState::create(
        EditorStateConfig::new(schema.clone())
            .doc(doc)
            .plugins(plugins),
    )
    .map_err(|_| MarkdownError::Parse)
}

/// Check before switching modes. The editor also checks on mount and reload.
pub fn check_markdown(source: &str) -> Result<(), MarkdownError> {
    parse(source, false).map(|_| ())
}

#[derive(Clone, Copy)]
pub struct MarkdownLabels {
    pub hint: &'static str,
    pub insert: &'static str,
    pub format: &'static str,
    pub ordered: &'static str,
    pub task: &'static str,
    pub divider: &'static str,
    pub paragraph: &'static str,
    pub heading: &'static str,
    pub list: &'static str,
    pub quote: &'static str,
    pub block: &'static str,
    pub bold: &'static str,
    pub italic: &'static str,
    pub code: &'static str,
}

impl MarkdownLabels {
    pub const ZH_CN: Self = Self {
        hint: "输入正文，或按 / 插入块",
        insert: "插入块",
        format: "文本格式",
        ordered: "有序列表",
        task: "任务列表",
        divider: "分隔线",
        paragraph: "正文",
        heading: "标题",
        list: "列表",
        quote: "引用",
        block: "代码块",
        bold: "粗体",
        italic: "斜体",
        code: "行内代码",
    };
}

impl Default for MarkdownLabels {
    fn default() -> Self {
        Self {
            hint: "Write or type / to insert a block",
            insert: "Insert block",
            format: "Format text",
            ordered: "Numbered list",
            task: "Task list",
            divider: "Divider",
            paragraph: "Paragraph",
            heading: "Heading",
            list: "List",
            quote: "Quote",
            block: "Code block",
            bold: "Bold",
            italic: "Italic",
            code: "Inline code",
        }
    }
}

// Plugin-only transactions (arrows, Escape) don't fire on_change. A session
// may notify off-thread, so only wake the UI task here.
fn session_revision(session: &EditorSession) -> Signal<u64> {
    let pending: Arc<Mutex<(bool, Option<Waker>)>> = Arc::default();
    let notify = pending.clone();
    let subscription = session.subscribe(Arc::new(move |_| {
        let wake = {
            let mut event = notify.lock().unwrap();
            event.0 = true;
            event.1.take()
        };
        if let Some(waker) = wake {
            waker.wake();
        }
    }));
    let session = session.clone();
    cleanup(move || session.unsubscribe(subscription));
    let revision = signal(0u64);
    spawn(async move {
        loop {
            poll_fn(|cx| {
                let mut event = pending.lock().unwrap();
                if std::mem::take(&mut event.0) {
                    Poll::Ready(())
                } else {
                    event.1 = Some(cx.waker().clone());
                    Poll::Pending
                }
            })
            .await;
            revision.update(|n| *n = n.wrapping_add(1));
        }
    });
    revision
}

pub(super) fn popup(p: impl Palette) -> Style {
    chrome::popup_surface(StyleRefinement::default(), p, scale::overlay_radius).into()
}

fn toolbar(
    p: impl Palette,
    id: &'static str,
    labels: MarkdownLabels,
    editor: EditorSession,
    revision: Signal<u64>,
    first: Option<ElementRef>,
) -> impl IntoElement {
    let mut bar = view()
        .role(AccessibilityRole::Toolbar)
        .label(labels.format)
        .flex_row()
        .flex_wrap()
        .gap(px(space::XS));
    for (key, label, icon, kind, command) in [
        (
            "paragraph",
            labels.paragraph,
            icons::FILE_TEXT,
            "paragraph",
            "setParagraph",
        ),
        (
            "heading",
            labels.heading,
            icons::HEADING_2,
            "heading",
            "setHeading",
        ),
        (
            "list",
            labels.list,
            icons::LIST,
            "bulletList",
            "toggleBulletList",
        ),
        (
            "quote",
            labels.quote,
            icons::QUOTE,
            "blockquote",
            "toggleBlockquote",
        ),
        (
            "block",
            labels.block,
            icons::FILE_CODE,
            "codeBlock",
            "toggleCodeBlock",
        ),
        ("bold", labels.bold, icons::BOLD, "bold", "toggleBold"),
        (
            "italic",
            labels.italic,
            icons::ITALIC,
            "italic",
            "toggleItalic",
        ),
        ("code", labels.code, icons::CODE, "code", "toggleCode"),
    ] {
        if first.is_some() && !matches!(kind, "bold" | "italic" | "code") {
            continue;
        }
        let args = if kind == "heading" {
            json!({"level":2})
        } else {
            json!({})
        };
        let kit = kit_manager();
        let cmd = kit
            .commands()
            .make(command, &args, kit.schema())
            .expect("starter command");
        let session = editor.clone();
        let check = session.clone();
        let enabled = cmd.clone();
        let selected = session.clone();
        let mut action = button(p, label);
        if kind == "bold"
            && let Some(first) = first
        {
            action = action.focus_ref(first);
        }
        bar = bar.child(
            action
                .size(ControlSize::Compact)
                .variant(ButtonVariant::Ghost)
                .test_id(format!("{id}-{key}"))
                .leading_icon(icon)
                .selected(move || {
                    revision.get();
                    selected.is_active(Some(kind), None)
                })
                .disabled(move || {
                    revision.get();
                    !check.can(&enabled)
                })
                .on_press(move || {
                    session.run(&cmd);
                    session.focus();
                }),
        );
    }
    bar
}

fn selection_actions(
    p: impl Palette,
    id: &'static str,
    labels: MarkdownLabels,
    session: EditorSession,
    changes: Signal<u64>,
    within: Signal<bool>,
    focused: Signal<bool>,
) -> impl IntoElement {
    let selected = session.clone();
    let visible = computed(move || {
        changes.get();
        let state = selected.state();
        let selection = state.selection();
        within.get()
            && !selection.empty()
            && selection.as_node().is_none()
            && selection.resolved_from().parent().ty().name() != "codeBlock"
    });
    let first = element_ref();
    let dismiss = session.clone();
    effect(move || {
        if !visible.get() {
            return;
        }
        let options = KeyOptions {
            when: nsh_core::keymap::When::Always,
            over_focused: nsh_core::keymap::OverFocused::Always,
            ..Default::default()
        };
        if focused.get() {
            on_key_with("tab", options, move |_| first.focus());
        }
        let editor = dismiss.clone();
        on_key_with("escape", options, move |_| {
            let state = editor.state();
            if let Ok(head) = state.doc().resolve(state.selection().head()) {
                let mut tr = state.tr();
                tr.set_selection(Selection::near(&head, 1));
                let _ = editor.dispatch(tr);
            }
            editor.focus();
        });
    });
    when(visible, move || {
        view()
            .test_id(&format!("{id}-format"))
            .inline_style(move || popup(p))
            .p_1()
            .child(toolbar(
                p,
                id,
                labels,
                session.clone(),
                changes,
                Some(first),
            ))
    })
}

/// Keyed Markdown session. Keep the serialized draft in the host and bump
/// the reload revision only for an explicit external replacement.
pub struct MarkdownEditor<P> {
    id: &'static str,
    label: Reactive<SharedString>,
    key: Reactive<SharedString>,
    revision: Reactive<u64>,
    palette: P,
    pinned: bool,
    labels: MarkdownLabels,
    slash_menu: bool,
    height: f32,
    read_only: Reactive<bool>,
    selectable: bool,
}

impl<P: Palette> MarkdownEditor<P> {
    pub fn new(
        id: &'static str,
        label: impl IntoReactive<SharedString>,
        key: impl IntoReactive<SharedString>,
        palette: P,
    ) -> Self {
        Self {
            id,
            label: label.into_reactive(),
            key: key.into_reactive(),
            revision: Reactive::Static(0),
            palette,
            pinned: false,
            labels: MarkdownLabels::default(),
            slash_menu: true,
            height: 216.,
            read_only: Reactive::Static(false),
            selectable: true,
        }
    }
    /// Pin the full set of actions instead of showing a toolbar on selection.
    pub fn toolbar(mut self, labels: MarkdownLabels) -> Self {
        self.pinned = true;
        self.labels = labels;
        self
    }
    /// Localize the slash menu and text selection actions without pinning a bar.
    pub fn labels(mut self, labels: MarkdownLabels) -> Self {
        self.labels = labels;
        self
    }
    /// Turn off paragraph-start commands for fields that frequently contain paths.
    pub fn slash_menu(mut self, enabled: bool) -> Self {
        self.slash_menu = enabled;
        self
    }
    pub fn height(mut self, height: f32) -> Self {
        self.height = height;
        self
    }
    pub fn read_only(mut self, read_only: impl IntoReactive<bool>) -> Self {
        self.read_only = read_only.into_reactive();
        self
    }
    /// Allow selection in the read-only preview and raw fallback (default true).
    pub fn selectable(mut self, selectable: bool) -> Self {
        self.selectable = selectable;
        self
    }
    pub fn reload_on(mut self, revision: impl IntoReactive<u64>) -> Self {
        self.revision = revision.into_reactive();
        self
    }

    pub fn render(
        self,
        source: impl Fn() -> String + 'static,
        change: impl Fn(Result<String, MarkdownError>) + 'static,
    ) -> impl IntoElement {
        let Self {
            id,
            label,
            key,
            revision,
            palette: p,
            pinned,
            labels,
            slash_menu,
            height,
            read_only,
            selectable,
        } = self;
        let source = Rc::new(source);
        let change = Rc::new(change);
        each(
            move || vec![(key.get(), revision.get(), read_only.get())],
            Clone::clone,
            move |doc, _| {
                let label = label.clone();
                let source = source.clone();
                if doc.get().2 {
                    return scroll()
                        .h(px(height))
                        .child(
                            markdown_preview(move || source().into(), p)
                                .selectable(selectable)
                                .test_id(id)
                                .accessibility_label(label),
                        )
                        .into_element();
                }
                let source = untracked(|| source());
                let state = match parse(&source, slash_menu) {
                    Ok(state) => state,
                    Err(error) => {
                        let notify = change.clone();
                        nsh_core::element::after_render(move || notify(Err(error)));
                        return scroll()
                            .h(px(height))
                            .test_id(id)
                            .label(label)
                            .child(
                                Type::Body
                                    .apply(source)
                                    .selectable(selectable)
                                    .text_color(move || p().text),
                            )
                            .into_element();
                    }
                };
                let original = state.doc().clone();
                let session = EditorSession::new(state, NodeViews::new());
                let edited = session.clone();
                let notify = change.clone();
                let changes = session_revision(&session);
                let frame = element_ref();
                let within = signal(false);
                frame.on_focus_in(move || within.set(true));
                frame.on_focus_out(move || within.set(false));
                let mut field = rich_editor()
                    .editor(session.clone())
                    .test_id(id)
                    .accessibility_label(label.map(Some))
                    .classes(rich_classes(false))
                    .styles(move || rich_styles(p()))
                    .w_full()
                    .h(px(height))
                    .text_size(crate::scaled_text(ControlSize::Regular.font()))
                    .text_color(move || p().text)
                    .on_change(move |_: &_| {
                        let state = edited.state();
                        let result = if MarkdownFormat::default().losses(state.doc()).is_empty() {
                            preserve_markdown(&state, &original, &source)
                                .ok_or(MarkdownError::Serialize)
                        } else {
                            Err(MarkdownError::Lossy)
                        };
                        notify(result);
                    });
                let mut group = view().gap(px(space::SM));
                if slash_menu {
                    let layout = signal(0u64);
                    field = field
                        .placeholder(Some(SharedString::from(labels.hint)))
                        .content_layer(slash::menu(
                            p,
                            id,
                            labels,
                            session.clone(),
                            changes,
                            layout,
                            within,
                        ))
                        .on_content_size_change(move |_: &_| {
                            layout.update(|n| *n = n.wrapping_add(1))
                        });
                }
                if pinned {
                    group = group.child(toolbar(p, id, labels, session, changes, None));
                } else {
                    let focused = signal(false);
                    field = field
                        .on_focus(move || focused.set(true))
                        .on_blur(move || focused.set(false))
                        .bubble_menu(selection_actions(
                            p, id, labels, session, changes, within, focused,
                        ));
                }
                group
                    .child(
                        view()
                            .element_ref(&frame)
                            .rounded(scale::container_radius)
                            .border(px(scale::LINE))
                            .border_color(move || p().border)
                            .bg(move || p().panel)
                            .focus_within(move |s| chrome::focus_ring(s, p))
                            .child(field),
                    )
                    .into_element()
            },
        )
    }
}
