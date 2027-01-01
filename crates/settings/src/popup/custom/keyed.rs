//! Each row keeps its own bindings. Ordinals belong to a single rendered frame
//! and are resolved at dispatch, never captured at pointer-down.
use super::*;

#[derive(Clone, PartialEq)]
struct Row {
    node: WidgetNode,
    buttons: u16,
    sliders: u16,
}

#[derive(Default, PartialEq)]
pub(super) struct Routes {
    lists: Vec<Vec<Row>>,
    buttons: Vec<u16>,
    sliders: Vec<u16>,
    button_count: u16,
    slider_count: u16,
}

impl Routes {
    pub(super) fn extract(&mut self, node: &mut WidgetNode) -> bool {
        match node.kind {
            NodeKind::Select | NodeKind::Segmented | NodeKind::Menu => {
                for child in &mut node.children {
                    self.extract(child);
                }
                return true;
            }
            NodeKind::Button => {
                self.button_count += 1;
                self.buttons.push(self.button_count);
            }
            NodeKind::Slider => {
                self.slider_count += 1;
                self.sliders.push(self.slider_count);
            }
            NodeKind::List if node.keyed => {
                let mut rows = Vec::with_capacity(node.children.len());
                for child in std::mem::take(&mut node.children) {
                    let buttons = self.button_count;
                    let sliders = self.slider_count;
                    let tree = std::slice::from_ref(&child);
                    self.button_count += WidgetNode::buttons(tree).len() as u16;
                    self.slider_count += WidgetNode::of_kind(tree, NodeKind::Slider).len() as u16;
                    rows.push(Row {
                        node: child,
                        buttons,
                        sliders,
                    });
                }
                self.lists.push(rows);
                return true;
            }
            _ => {}
        }
        false
    }

    fn ordinal(&self, input: u16) -> Option<u16> {
        let slots = if input > 255 {
            &self.sliders
        } else {
            &self.buttons
        };
        let index = usize::from(input & 255).checked_sub(1)?;
        Some((input & !255) | *slots.get(index)?)
    }

    fn row_input(&self, slot: usize, key: WidgetId, input: u16) -> Option<u16> {
        let row = self
            .lists
            .get(slot)?
            .iter()
            .find(|r| r.node.row_key == Some(key))?;
        Some(
            input
                + if input > 255 {
                    row.sliders
                } else {
                    row.buttons
                },
        )
    }
}

pub(super) fn dispatch(press: &Press, bindings: Option<Bindings>, input: u16) {
    if let Some(frame) = bindings {
        if let Some(mapped) = frame.with_untracked(|(_, v)| v.routes.ordinal(input)) {
            press(mapped)
        }
    } else {
        press(input)
    }
}

pub(super) fn rows(
    region: ElementRef,
    slot: usize,
    frame: Bindings,
    data: Signal<Data>,
    press: Option<Press>,
    art: Artwork,
    filter: Signal<String>,
) -> AnyElement {
    let rows = computed(move || {
        let term = filter.get().trim().to_lowercase();
        frame.with(|(_, v)| {
            v.routes
                .lists
                .get(slot)
                .into_iter()
                .flatten()
                .filter(|row| matches(&row.node, &term))
                .cloned()
                .collect::<Vec<Row>>()
        })
    });
    let keys =
        computed(move || rows.with(|v| v.iter().map(|r| r.node.row_key).collect::<Vec<_>>()));
    let previous = stored(keys.get_untracked());
    effect(move || {
        let order = keys.get();
        if previous.replace(order.clone()) != order {
            ::ui::arrange::animate_reorder(region);
        }
    });
    nsh_core::element::each(
        move || rows.get(),
        |row: &Row| row.node.row_key,
        move |row, _| {
            let key = row.with_untracked(|r| r.node.row_key.expect("validated keyed row"));
            let outer = press.clone();
            let press: Press = Rc::new(move |input| {
                let event = frame.with_untracked(|(_, v)| v.routes.row_input(slot, key, input));
                if let (Some(n), Some(send)) = (event, &outer) {
                    send(n)
                }
            });
            live_body(move || vec![row.with(|r| r.node.clone())], data, press, art)
        },
    )
}

fn matches(node: &WidgetNode, term: &str) -> bool {
    term.is_empty()
        || node.text.to_lowercase().contains(term)
        || node.children.iter().any(|n| matches(n, term))
}
