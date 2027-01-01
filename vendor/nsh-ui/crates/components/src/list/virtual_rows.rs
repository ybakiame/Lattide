use nsh_core::{
    element::{List, ViewableItems},
    prelude::*,
};
use std::{hash::Hash, ops::RangeInclusive, rc::Rc};

type IndexLookup<K> = Rc<dyn Fn(&K) -> Option<usize>>;

/// Stable record and logical offset into that record.
#[derive(Clone, Debug, PartialEq)]
pub struct ScrollAnchor<K> {
    pub key: K,
    pub offset: Points,
}

/// A native scrolling viewport. Use distinct keys for records and section
/// headings. Keep selection and drafts in the host, indexed by those keys.
#[derive(Clone)]
pub struct VirtualRows<K> {
    viewport: ElementRef,
    first: Signal<Option<usize>>,
    key: Rc<dyn Fn(usize) -> Option<K>>,
    index: IndexLookup<K>,
}

impl<K: Clone + Eq + Hash + 'static> VirtualRows<K> {
    /// The lookups read the same current snapshot. Return None for a
    /// recycled position beyond the new count or an item no longer present.
    pub fn new(
        key_at: impl Fn(usize) -> Option<K> + 'static,
        index_of: impl Fn(&K) -> Option<usize> + 'static,
    ) -> Self {
        Self {
            viewport: element_ref(),
            first: signal(None),
            key: Rc::new(key_at),
            index: Rc::new(index_of),
        }
    }

    /// Capture the first visible key before filtering. Restore it with
    /// `scroll_to` after replacing the rows.
    pub fn anchor(&self) -> Option<K> {
        self.first.get().and_then(|i| (self.key)(i))
    }

    /// Await before mutating the records when a partial first row matters.
    pub async fn measure_anchor(&self) -> Option<ScrollAnchor<K>> {
        let position = self.viewport.measure_scroll_position().await?;
        Some(ScrollAnchor {
            key: (self.key)(position.index as usize)?,
            offset: position.offset,
        })
    }

    /// Restore a measured anchor after the model update, even after a prepend.
    pub fn restore(&self, anchor: &ScrollAnchor<K>) -> bool {
        self.align(&anchor.key, -anchor.offset)
    }

    /// Align a surviving key with the viewport start. Missing keys do nothing.
    pub fn scroll_to(&self, key: &K) -> bool {
        self.align(key, px(0.))
    }

    fn align(&self, key: &K, offset: Points) -> bool {
        let Some(index) = (self.index)(key) else {
            return false;
        };
        if (self.key)(index).as_ref() != Some(key) {
            return false;
        }
        self.viewport
            .scroll_to_index(index as u32, percentage(0.), offset, false);
        true
    }

    /// Render once per viewport. Use the native sticky_header_indices,
    /// empty, prefetch and load-more builders directly on the returned list.
    pub fn render<E: IntoElement>(
        &self,
        count: impl IntoReactive<usize>,
        visible: impl Fn(RangeInclusive<usize>) + 'static,
        row: impl Fn(K) -> E + 'static,
    ) -> List {
        let key = self.key.clone();
        let lookup = key.clone();
        let first = self.first;
        let row = Rc::new(row);
        nsh_core::element::list(count, move |pos| {
            let key = key.clone();
            let row = row.clone();
            // The native pool retains the cell. Bind its child lifetime to
            // the record so that input focus, handlers and local state don't leak.
            each(
                move || key(pos.index()).into_iter().collect::<Vec<_>>(),
                Clone::clone,
                move |id, _| row(id.get_untracked()).into_element(),
            )
        })
        .element_ref(&self.viewport)
        .key_at(move |index| lookup(index))
        .on_viewable_items_change(move |event: &ViewableItems| {
            first.set(event.viewable.map(|(start, _)| start));
            visible(event.indices());
        })
    }
}
