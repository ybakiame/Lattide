//! Only a change in the selected project may replace the preview. Stop before
//! rendering replacement source so that it requires an explicit start again.
use super::*;
use crate::studio::Preview;
use lattide_config::Widget;

pub(super) fn card(draft: Signal<Config>, selected: Signal<Widget>) -> impl IntoElement {
    let source = computed(move || {
        let widget = selected.get();
        let Widget::Custom(id) = widget else {
            return None;
        };
        draft.with(|c| {
            let w = c.custom(id)?;
            Some((widget, w.name.clone(), w.extension.clone()?))
        })
    });
    dynamic(move || {
        let (widget, name, project) = source.get()?;
        Some(untracked(move || {
            let p = stored(project);
            let preview = Preview::new(
                move || p.get(),
                name,
                move || draft.with(|c| c.setting_values(widget)),
            );
            section("组件预览")
                .trailing(preview.toggle())
                .child(
                    view()
                        .gap_3()
                        .px_5()
                        .pb_4()
                        .child(preview.views(move || p.get()))
                        .child(preview.status()),
                )
                .into_element()
        }))
    })
}
