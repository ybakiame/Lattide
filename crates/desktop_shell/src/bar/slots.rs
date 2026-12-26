//! One geometry snapshot drives both rendering and pointer input.
use crate::WidgetSkin;
use crate::switcher::Panel;
use crate::widget::Gesture;
use Widget::*;
use lattide_config::{Config, Widget, WidgetId};
use lattide_control::Command;
use std::collections::BTreeMap;
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    Dispatch(Command),
    Open(Panel),
    Custom(WidgetId, Gesture),
    #[cfg(windows)]
    Requested(WidgetId, lattide_config::WidgetAction),
    #[cfg(windows)]
    PanelButton(usize, u16),
}
use Action::{Dispatch, Open};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Slot {
    pub left: i32,
    pub right: i32,
    pub widget: Widget,
    pub workspace: Option<(usize, bool)>,
    pub skin: WidgetSkin,
}
impl Slot {
    pub fn command(self) -> Option<Action> {
        match self.widget {
            Launcher => Some(Dispatch(Command::Launcher)),
            Workspaces => self
                .workspace
                .map(|(i, _)| Dispatch(Command::Workspace(i as u8))),
            Title => Some(Open(Panel::Switcher)),
            Center => Some(Dispatch(Command::Center)),
            Clock => Some(Open(Panel::Calendar)),
            Volume => Some(Open(Panel::Volume)),
            Custom(id) => Some(Action::Custom(id, Gesture::Click)),
            Cpu | Memory | Media | Build => None,
        }
    }
    pub fn contains(&self, x: i32) -> bool {
        (self.left..self.right).contains(&x)
    }
}

pub(super) struct Layout<'a> {
    pub width: i32,
    pub height: i32,
    pub names: &'a [String],
    pub zones: &'a [Vec<Widget>; 3],
    pub config: &'a Config,
}

impl Layout<'_> {
    pub fn slots(&self) -> Vec<Slot> {
        let h = self.height.max(1);
        let width = self.width.max(0);
        let has = |w| self.zones.iter().any(|z| z.contains(&w));
        let mut spare = width;
        let mut sizes: BTreeMap<_, _> = Widget::ALL
            .into_iter()
            .chain(self.zones.iter().flatten().copied())
            .map(|w| (w, 0))
            .collect();
        let mut gaps = sizes.clone();
        let mut names = vec![];
        let mut unit = 0;
        // Compact workspaces before sacrificing actions. Never leave a clipped media button.
        let units =
            2 * i32::from(has(Launcher)) + self.names.len() as i32 * i32::from(has(Workspaces));
        if units > 0 {
            unit = h.min((width * 2 / 3) / units).max(1);
            if has(Launcher) {
                sizes.insert(Launcher, 2 * unit);
            }
            if has(Workspaces) {
                names = vec![unit; self.names.len()];
                sizes.insert(Workspaces, unit * names.len() as i32);
            }
            spare = (width - units * unit).max(0);
        }
        for (w, n) in [
            (Title, 4),
            (Clock, 2),
            (Center, 3),
            (Volume, 3),
            (Media, 3),
            (Cpu, 3),
            (Memory, 3),
            (Build, 3),
        ] {
            if has(w) && spare >= n * h {
                sizes.insert(w, n * h);
                spare -= n * h;
            }
        }
        for &widget in self.zones.iter().flatten() {
            if let Custom(id) = widget
                && let Some(instance) = self.config.custom(id)
            {
                let size = (i32::from(instance.width) * h + 18) / 36;
                if spare >= size {
                    sizes.insert(widget, size);
                    spare -= size;
                }
            }
        }
        for (&w, &size) in &sizes {
            if size > 0 {
                let gap = (WidgetSkin::new(self.config, w, h).gap).min(spare / 2);
                gaps.insert(w, gap);
                spare -= 2 * gap;
            }
        }
        for (size, name) in names
            .iter_mut()
            .zip(self.names)
            .filter(|(_, n)| !n.is_empty())
        {
            let chars: i32 = name.chars().map(|c| if c.is_ascii() { 1 } else { 2 }).sum();
            let extra = ((chars + 2) * h / 4 - unit).clamp(h / 2, 3 * h);
            if spare >= extra {
                *size += extra;
                *sizes.entry(Workspaces).or_default() += extra;
                spare -= extra;
            }
        }
        if sizes[&Media] > 0 && spare >= 4 * h {
            let extra = (spare / 2).clamp(4 * h, 9 * h);
            *sizes.entry(Media).or_default() += extra;
            spare -= extra;
        }
        if has(Title) {
            *sizes.entry(Title).or_default() += spare.min(14 * h);
        }
        let [left, middle, right] = self
            .zones
            .each_ref()
            .map(|z| z.iter().map(|&w| sizes[&w] + 2 * gaps[&w]).sum::<i32>());
        let center = ((width - middle) / 2)
            .max(left)
            .min(width - right - middle)
            .max(left);
        let mut slots = Vec::with_capacity(20);
        for (zone, mut x) in
            self.zones
                .iter()
                .zip([0, center, (width - right).max(center + middle)])
        {
            for &widget in zone {
                let skin = WidgetSkin::new(self.config, widget, h);
                let gap = gaps[&widget];
                x += gap;
                let mut push = |size: i32, workspace| {
                    let end = (x + size).min(width);
                    if end > x {
                        slots.push(Slot {
                            left: x,
                            right: end,
                            widget,
                            workspace,
                            skin,
                        });
                    }
                    x = end;
                };
                if widget == Workspaces {
                    for (i, &size) in names.iter().enumerate() {
                        push(size, Some((i, size > unit)));
                    }
                } else {
                    push(sizes[&widget], None);
                }
                x += gap;
            }
        }
        slots
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use lattide_config::{DEFAULT, WidgetStyle, Zone};
    #[test]
    fn order_and_narrow_hit_targets() {
        let mut c = Config::parse(DEFAULT).unwrap();
        let names = vec![String::new(); 9];
        c.widgets = vec![Clock, Cpu, Media, Memory, Build, Center];
        for w in Widget::ALL {
            c.widget_styles.insert(
                w,
                WidgetStyle {
                    gap: 6,
                    ..Default::default()
                },
            );
            c.place_widget(w, Some(Zone::Middle), 0);
            for h in [36, 54, 72] {
                for units in [1, 8, 14, 23, 32, 70] {
                    let width = units * h;
                    let zones = c.bar_zones();
                    let slots = Layout {
                        width,
                        height: h,
                        names: &names,
                        zones: &zones,
                        config: &c,
                    }
                    .slots();
                    for s in &slots {
                        assert!(
                            s.left >= 0
                                && s.contains(s.left)
                                && !s.contains(s.right)
                                && s.right <= width
                        );
                        if s.widget == Media {
                            assert!(s.right - s.left >= 3 * h);
                        }
                    }
                    assert!(slots.windows(2).all(|s| s[0].right <= s[1].left));
                    if units == 70 {
                        let mut order = slots.iter().map(|s| s.widget).collect::<Vec<_>>();
                        order.dedup();
                        assert_eq!(order, zones.concat());
                        assert_eq!(slots.iter().filter(|s| s.widget == Workspaces).count(), 9);
                    }
                }
            }
        }
    }
    #[test]
    fn commands_follow_moved_widgets_and_ignore_gaps() {
        let mut c = Config::parse(DEFAULT).unwrap();
        c.place_widget(Workspaces, Some(Zone::Right), 99);
        c.place_widget(Clock, Some(Zone::Left), 0);
        c.widget_styles.entry(Clock).or_default().gap = 5;
        let names = ["开发".into(), String::new()];
        let slots = Layout {
            width: 2000,
            height: 36,
            names: &names,
            zones: &c.bar_zones(),
            config: &c,
        }
        .slots();
        let click = |x| {
            slots
                .iter()
                .find(|s| s.contains(x))
                .and_then(|s| s.command())
        };
        assert_eq!(click(4), None);
        assert_eq!(click(5), Some(Open(Panel::Calendar)));
        assert_eq!(click(1000), Some(Open(Panel::Switcher)));
        assert_eq!(click(1999), Some(Dispatch(Command::Workspace(1))));
        assert_eq!(slots[slots.len() - 2].workspace, Some((0, true)));
        assert_eq!(slots.last().unwrap().workspace, Some((1, false)));
    }
}
