//! One geometry snapshot drives both rendering and pointer input.
use lattide_control::Command;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum Widget {
    Media,
    Center,
    Clock,
    Cpu,
    Memory,
}

impl Widget {
    pub(super) fn parse(name: &str) -> Option<Self> {
        Some(match name {
            "media" => Self::Media,
            "center" => Self::Center,
            "clock" => Self::Clock,
            "cpu" => Self::Cpu,
            "memory" => Self::Memory,
            _ => return None,
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Part {
    Launcher,
    Workspace(usize, bool),
    Title,
    Right(Widget),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Slot {
    pub left: i32,
    pub right: i32,
    pub part: Part,
}

impl Part {
    /// Media buttons use a sub-region of the slot and are handled by the player.
    pub fn command(self) -> Option<Command> {
        match self {
            Self::Launcher => Some(Command::Launcher),
            Self::Workspace(i, _) => Some(Command::Workspace(i as u8)),
            Self::Title => Some(Command::Overview),
            Self::Right(Widget::Center | Widget::Clock) => Some(Command::Center),
            Self::Right(Widget::Cpu | Widget::Memory | Widget::Media) => None,
        }
    }
}

impl Slot {
    pub fn contains(&self, x: i32) -> bool {
        (self.left..self.right).contains(&x)
    }
}

pub(super) struct Layout<'a> {
    pub width: i32,
    pub height: i32,
    pub names: &'a [String],
    pub widgets: &'a [Widget],
}
impl Layout<'_> {
    pub fn slots(&self) -> Vec<Slot> {
        let h = self.height.max(1);
        let width = self.width.max(0);
        let mut slots = Vec::with_capacity(20);
        let mut start = 0;
        let mut push = |part, end: i32| {
            let end = end.min(width);
            if end > start {
                slots.push(Slot {
                    part,
                    left: start,
                    right: end,
                });
                start = end;
            }
        };
        // At unusually high DPI shorten the workspace buttons before hiding actions.
        let unit = h
            .min((width * 2 / 3) / (2 + self.names.len() as i32))
            .max(1);
        let mut left = 2 * unit;
        push(Part::Launcher, left);
        let mut spare = (width - left - unit * self.names.len() as i32 - 4 * h).max(0);
        let mut sizes = Vec::with_capacity(self.widgets.len());
        for &kind in self.widgets {
            let size = if kind == Widget::Clock { 2 * h } else { 3 * h };
            sizes.push((kind, size));
        }
        // Reserve essential widgets first. Preserve the configured visual order.
        for priority in [
            Widget::Clock,
            Widget::Center,
            Widget::Media,
            Widget::Cpu,
            Widget::Memory,
        ] {
            if let Some((_, size)) = sizes.iter_mut().find(|(kind, _)| *kind == priority) {
                if spare >= *size {
                    spare -= *size;
                } else {
                    *size = 0;
                }
            }
        }
        let mut names = vec![unit; self.names.len()];
        for (i, name) in self.names.iter().enumerate().filter(|(_, n)| !n.is_empty()) {
            let chars: i32 = name.chars().map(|c| if c.is_ascii() { 1 } else { 2 }).sum();
            let extra = ((chars + 2) * h / 4 - unit).clamp(h / 2, 3 * h);
            if spare >= extra {
                names[i] += extra;
                spare -= extra;
            }
        }
        for (index, size) in names.into_iter().enumerate() {
            left += size;
            push(Part::Workspace(index, size > unit), left);
        }
        if let Some((_, size)) = sizes.iter_mut().find(|(w, _)| *w == Widget::Media)
            && *size > 0
            && spare >= 4 * h
        {
            *size += ((spare) / 2).clamp(4 * h, 9 * h);
        }
        let mut right = width - sizes.iter().map(|(_, size)| *size).sum::<i32>();
        push(Part::Title, right);
        for (kind, size) in sizes {
            right += size;
            push(Part::Right(kind), right);
        }
        slots
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use Widget::*;
    #[test]
    fn order_and_narrow_hit_targets() {
        let names = vec![String::new(); 9];
        let widgets: Vec<_> = ["clock", "cpu", "media", "memory", "center"]
            .iter()
            .filter_map(|id| Widget::parse(id))
            .collect();
        assert_eq!(widgets, [Clock, Cpu, Media, Memory, Center]);
        for h in [36, 54, 72] {
            for units in [8, 14, 23, 32, 70] {
                let w = units * h;
                let slots = Layout {
                    width: w,
                    height: h,
                    names: &names,
                    widgets: &widgets,
                }
                .slots();
                assert_eq!(slots[0].left, 0);
                assert_eq!(slots.last().unwrap().right, w);
                for pair in slots.windows(2) {
                    let x = pair[0].right;
                    assert_eq!(x, pair[1].left);
                    assert!(!pair[0].contains(x));
                    assert!(pair[1].contains(x));
                }
                if units == 70 {
                    let right: Vec<_> = slots
                        .iter()
                        .filter_map(|slot| match slot.part {
                            Part::Right(w) => Some(w),
                            _ => None,
                        })
                        .collect();
                    assert_eq!(right, widgets);
                }
            }
        }
    }
    #[test]
    fn title_hit_region_follows_dynamic_neighbours() {
        for count in [1, 4, 9] {
            let names = vec!["Code".to_owned(); count];
            let slots = Layout {
                width: 1600,
                height: 36,
                names: &names,
                widgets: &[Clock, Media],
            }
            .slots();
            let title = slots.iter().find(|s| s.part == Part::Title).unwrap();
            let click = |x| {
                slots
                    .iter()
                    .find(|s| s.contains(x))
                    .and_then(|s| s.part.command())
            };
            assert_eq!(
                click(title.left - 1),
                Some(Command::Workspace(count as u8 - 1))
            );
            assert_eq!(click(title.left), Some(Command::Overview));
            assert_eq!(click(title.right - 1), Some(Command::Overview));
            assert_eq!(click(title.right), Some(Command::Center));
            assert_eq!(click(1599), None);
        }
    }
    #[test]
    fn workspace_names_and_dynamic_count() {
        let names = ["开发".to_owned(), String::new()];
        let slots = Layout {
            width: 1280,
            height: 36,
            names: &names,
            widgets: &[Clock],
        }
        .slots();
        assert_eq!(slots[1].part, Part::Workspace(0, true));
        assert_eq!(slots[2].part, Part::Workspace(1, false));
        assert_eq!(slots[3].part, Part::Title);
    }
}
