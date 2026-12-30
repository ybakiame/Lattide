//! Top-level insertions. NSH tracks the trigger range through edits and IME.
use super::block::{MarkdownLabels, popup};
use crate::{
    Palette, feedback,
    icon::{glyph, icons},
    scale::{self, ControlSize, Type, space},
};
use nsh_base::rich_editor::{
    extensions::{
        close_history,
        suggestion::{SuggestionOptions, set_suggestion_open, suggestion, suggestion_state},
    },
    model::Fragment,
    state::{Plugin, Selection},
    view::EditorSession,
};
use nsh_core::prelude::*;
use serde_json::{Value, json};
use std::sync::Arc;

const KEY: &str = "markdown-insert";

pub(super) fn plugin() -> Plugin {
    let mut options = SuggestionOptions::default();
    options.key = KEY.into();
    options.trigger.char = "/".into();
    options.trigger.start_of_line = true;
    options.capture_keys = ["ArrowUp", "ArrowDown", "Enter"].map(str::to_owned).into();
    options.allow = Some(Arc::new(|state, range, _| {
        state.doc().resolve(range.from).is_ok_and(|pos| {
            pos.depth == 1
                && pos.parent_offset == 0
                && pos.parent().ty().name() == "paragraph"
                && pos.node_after().is_none_or(|n| n.marks().is_empty())
        })
    }));
    suggestion(options)
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Block {
    Heading,
    Bullet,
    Ordered,
    Task,
    Quote,
    Code,
    Divider,
}

impl Block {
    fn item(self, l: MarkdownLabels) -> (&'static str, &'static str, &'static str, &'static str) {
        match self {
            Self::Heading => ("heading", l.heading, icons::HEADING_1, "heading h1 title"),
            Self::Bullet => ("bullet", l.list, icons::LIST, "bullet unordered list"),
            Self::Ordered => (
                "ordered",
                l.ordered,
                icons::LIST_ORDERED,
                "numbered ordered list",
            ),
            Self::Task => ("task", l.task, icons::LIST_TODO, "task checklist todo"),
            Self::Quote => ("quote", l.quote, icons::QUOTE, "blockquote quote"),
            Self::Code => ("code", l.block, icons::FILE_CODE, "code block"),
            Self::Divider => ("divider", l.divider, icons::MINUS, "divider rule hr"),
        }
    }

    fn matches(l: MarkdownLabels, query: &str) -> Vec<Self> {
        let q = query.to_lowercase();
        [
            Self::Heading,
            Self::Bullet,
            Self::Ordered,
            Self::Task,
            Self::Quote,
            Self::Code,
            Self::Divider,
        ]
        .into_iter()
        .filter(|b| {
            let (_, label, _, aliases) = b.item(l);
            label.to_lowercase().contains(&q)
                || aliases.split_whitespace().any(|s| s.starts_with(&q))
        })
        .collect()
    }

    fn row(
        self,
        p: impl Palette,
        id: &str,
        labels: MarkdownLabels,
        editor: EditorSession,
        picked: Signal<usize>,
        index: usize,
    ) -> AnyElement {
        let (key, label, icon, _) = self.item(labels);

        feedback(p)
            .test_id(&format!("{id}-slash-{key}"))
            .accessibility_label(label)
            .flex_row()
            .items_center()
            .gap_2()
            .px_2()
            .min_h(|| ControlSize::Compact.height())
            .rounded(|| ControlSize::Compact.radius())
            .bg(move || {
                if picked.get() == index {
                    p().tinted(p().primary)
                } else {
                    p().raised
                }
            })
            .text_color(move || {
                if picked.get() == index {
                    p().primary
                } else {
                    p().text
                }
            })
            .child(glyph(icon, ControlSize::Compact.icon()))
            .child(Type::Label.apply(label))
            .on_press(move || self.insert(&editor))
            .into_element()
    }

    fn empty(self) -> Value {
        let paragraph = json!({"type":"paragraph"});
        let list =
            |kind, item| json!({"type":kind,"content":[{"type":item,"content":[paragraph]}]});
        match self {
            Self::Heading => json!({"type":"heading","attrs":{"level":1}}),
            Self::Bullet => list("bulletList", "listItem"),
            Self::Ordered => list("orderedList", "listItem"),
            Self::Task => list("taskList", "taskItem"),
            Self::Quote => json!({"type":"blockquote","content":[paragraph]}),
            Self::Code => json!({"type":"codeBlock"}),
            Self::Divider => json!({"type":"horizontalRule"}),
        }
    }

    fn insert(self, editor: &EditorSession) {
        let state = editor.state();
        let Some(active) = suggestion_state(&state, KEY).filter(|s| s.active) else {
            return;
        };
        let Ok(start) = state.doc().resolve(active.range.from) else {
            return;
        };
        let Ok(node) = state.schema().node_from_json(&self.empty()) else {
            return;
        };
        let paragraph = start.parent();
        let from = start.before(1);
        let next = from + node.node_size();
        let rest = paragraph.content().cut(
            active.range.to - active.range.from,
            paragraph.content().size(),
        );
        let mut nodes = vec![node];
        if rest.size() > 0 || self == Self::Divider {
            nodes.push(paragraph.copy(rest));
        }
        let mut tr = state.tr();
        if tr
            .replace_with(from, from + paragraph.node_size(), Fragment::from(nodes))
            .is_err()
        {
            return;
        }
        let cursor = if self == Self::Divider {
            next + 1
        } else {
            from + 1
        };
        if let Ok(pos) = tr.doc().resolve(cursor) {
            tr.set_selection(Selection::near(&pos, 1));
        }
        close_history(&mut tr);
        tr.scroll_into_view();
        if editor.dispatch(tr).is_ok() {
            editor.focus();
        }
    }
}

pub(super) fn menu(
    p: impl Palette,
    id: &'static str,
    labels: MarkdownLabels,
    session: EditorSession,
    revision: Signal<u64>,
    layout: Signal<u64>,
    within: Signal<bool>,
) -> impl IntoElement {
    let choices = signal(Vec::<Block>::new());
    let picked = signal(0usize);
    let last = signal(0u64);
    let watch = session.clone();
    effect(move || {
        revision.get();
        let visible = within.get();
        let state = watch.state();
        let Some(s) = suggestion_state(&state, KEY).filter(|s| s.active && visible) else {
            if choices.with_untracked(|v| !v.is_empty()) {
                choices.set(vec![]);
            }
            return;
        };
        let items = Block::matches(labels, s.query.as_deref().unwrap_or_default());
        if choices.with_untracked(|v| v != &items) {
            picked.set(0);
            choices.set(items.clone());
        }
        if s.open == items.is_empty() {
            watch.run(&set_suggestion_open(KEY, !items.is_empty()));
        }
        let previous = last.get_untracked();
        last.set(s.key_count);
        if s.key_count == previous || items.is_empty() {
            return;
        }
        let i = picked.get_untracked();
        match s.last_key.as_deref() {
            Some("ArrowDown") => picked.set((i + 1) % items.len()),
            Some("ArrowUp") => picked.set((i + items.len() - 1) % items.len()),
            Some("Enter") => items[i].insert(&watch),
            _ => {}
        }
    });
    effect(move || {
        if let Some(item) = choices.with(|v| v.get(picked.get()).copied()) {
            announce_for_accessibility(item.item(labels).1);
        }
    });
    when(
        move || choices.with(|v| !v.is_empty()),
        move || {
            let anchor = element_ref();
            let editor = session.clone();
            let bounds = computed(move || {
                revision.get();
                layout.get();
                suggestion_state(&editor.state(), KEY)
                    .and_then(|s| editor.coords_at_pos(s.range.from, 1))
                    .unwrap_or_default()
            });
            let editor = session.clone();
            view()
                .absolute()
                .inset(px(0.))
                .pointer_events(PointerEvents::BoxNone)
                .child(
                    view()
                        .absolute()
                        .element_ref(&anchor)
                        .pointer_events(PointerEvents::None)
                        .left(move || bounds.get().origin.x)
                        .top(move || bounds.get().origin.y)
                        .w(px(1.))
                        .h(move || bounds.get().size.height),
                )
                .child(
                    overlay()
                        .anchor_content(&anchor)
                        .placement(Placement::Bottom)
                        .align(Align::Start)
                        .offset(px(space::XS))
                        .child(
                            view()
                                .test_id(&format!("{id}-slash"))
                                .role(AccessibilityRole::Menu)
                                .label(labels.insert)
                                .inline_style(move || popup(p))
                                .p_1()
                                .min_w(px(scale::MENU_MIN))
                                .child(dynamic(move || {
                                    choices
                                        .get()
                                        .into_iter()
                                        .enumerate()
                                        .map(|(index, block)| {
                                            block.row(p, id, labels, editor.clone(), picked, index)
                                        })
                                        .collect::<Vec<_>>()
                                })),
                        ),
                )
        },
    )
}
