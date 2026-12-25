//! One independent, non-activating surface per visible tabbed column.
use super::*;
use lattide_config::{TabMode, TabSettings};
use lattide_workspace::WindowInfo;
use std::collections::HashMap;
mod input;
mod paint;
pub(super) use input::{Action, take};

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Strip {
    mode: TabMode,
    size: [i32; 2],
    selected: usize,
    first: usize,
    count: usize,
    ids: Vec<usize>,
}
impl Strip {
    // Reserve at most a third of the height. In long stacks keep a sliding
    // range around the selected item, with wheel access to the rest.
    pub fn reserve(
        rows: &[WindowInfo],
        settings: TabSettings,
        dpi: i32,
        tile: &mut Rect,
    ) -> Option<Self> {
        let scale = |n: u8| (i32::from(n) * dpi + 48) / 96;
        let gap = scale(settings.gap);
        let height = scale(settings.height).max(1);
        let [_, _, w, h] = *tile;
        let selected = rows.iter().position(|r| r.selected)?;
        if rows[selected].expanded
            || (rows.len() == 1 && settings.hide_single)
            || w < scale(48)
            || h < scale(64)
        {
            return None;
        }
        let mode = settings.mode;
        let (size, capacity) = match mode {
            TabMode::Hidden => return None,
            TabMode::Indicator => ([scale(8), h], h / scale(12)),
            TabMode::Tabbed => ([w, height], w / scale(90)),
            TabMode::Stacked => {
                let n = (h / 3 / height).max(1).min(rows.len() as i32);
                ([w, n * height], n)
            }
        };
        let axis = usize::from(mode != TabMode::Indicator);
        let reserve = size[axis] + gap;
        if reserve > tile[axis + 2] / 2 {
            return None;
        }
        tile[axis] += reserve;
        tile[axis + 2] -= reserve;
        let count = rows.len().min(capacity.max(1) as usize);
        Some(Self {
            mode,
            size,
            selected,
            first: selected.saturating_sub(count / 2).min(rows.len() - count),
            count,
            ids: rows.iter().map(|r| r.id).collect(),
        })
    }
    fn slot(&self, index: usize) -> RECT {
        let [w, h] = self.size;
        let offset = (index - self.first) as i32;
        let edge = |length: i32, i: i32| length * i / self.count as i32;
        if self.mode == TabMode::Tabbed {
            RECT {
                left: edge(w, offset),
                right: edge(w, offset + 1),
                top: 0,
                bottom: h,
            }
        } else {
            RECT {
                left: 0,
                right: w,
                top: edge(h, offset),
                bottom: edge(h, offset + 1),
            }
        }
    }
    fn hit(&self, [x, y]: [i32; 2]) -> Option<usize> {
        (self.first..self.first + self.count)
            .find(|&i| {
                let r = self.slot(i);
                (r.left..r.right).contains(&x) && (r.top..r.bottom).contains(&y)
            })
            .map(|i| self.ids[i])
    }
}

#[derive(Default)]
pub(super) struct Host(HashMap<(usize, usize), Surface>);
struct Surface {
    hwnd: HWND,
    glass: layers::Layers,
    last: Option<paint::Model>,
    icons: HashMap<usize, paint::Icon>,
    visible: bool,
}
impl Drop for Surface {
    fn drop(&mut self) {
        input::forget(self.hwnd);
        unsafe {
            DestroyWindow(self.hwnd);
        }
    }
}

impl Host {
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
    pub fn begin(&mut self) {
        for surface in self.0.values_mut() {
            surface.visible = false;
        }
    }
    pub fn end(&mut self) {
        self.0.retain(|_, surface| surface.visible);
    }
    pub fn update(
        &mut self,
        mut strip: Strip,
        key: (usize, usize),
        client: &layers::Client,
        titles: &HashMap<usize, lifecycle::Identity>,
        config: &Config,
        dpi: i32,
    ) {
        let settings = config.tabs;
        let [x, y, w, h] = client.bounds();
        let gap = (i32::from(settings.gap) * dpi + 48) / 96;
        let [sw, sh] = strip.size;
        let area = if strip.mode == TabMode::Indicator {
            [x - gap - sw, y, sw, h]
        } else {
            [x, y - gap - sh, w, sh]
        };
        if area[2] <= 0 || area[3] <= 0 {
            return;
        }
        strip.size = [area[2], area[3]];

        let surface = match self.0.entry(key) {
            std::collections::hash_map::Entry::Occupied(e) => e.into_mut(),
            std::collections::hash_map::Entry::Vacant(e) => {
                let Some(hwnd) = input::create() else {
                    return;
                };
                e.insert(Surface {
                    hwnd,
                    glass: Default::default(),
                    last: None,
                    icons: HashMap::new(),
                    visible: false,
                })
            }
        };
        let hwnd = surface.hwnd;
        let radius = ((i32::from(settings.radius) * dpi + 48) / 96)
            .min(area[2] / 2)
            .min(area[3] / 2);
        let target = input::set(hwnd, &strip);
        let text = strip.ids[strip.first..strip.first + strip.count]
            .iter()
            .map(|id| titles[id].title.clone())
            .collect();

        let after = client.stack_bottom();
        if unsafe { GetWindow(hwnd, GW_HWNDPREV) != after || IsWindowVisible(hwnd) == 0 }
            || rect(hwnd) != Some(area)
        {
            unsafe {
                if SetWindowPos(
                    hwnd,
                    after,
                    area[0],
                    area[1],
                    area[2],
                    area[3],
                    SWP_NOACTIVATE | SWP_NOOWNERZORDER | SWP_SHOWWINDOW,
                ) == 0
                {
                    return;
                }
            }
        }
        let transparent = settings.backdrop != Backdrop::Off;
        if !surface
            .glass
            .header_material(hwnd, settings.backdrop, area, radius)
        {
            surface.glass = layers::Layers::default();
        }

        let opacity = if transparent && surface.glass.handles().0.is_some() {
            215
        } else {
            255
        };
        let model = paint::Model {
            theme: config.appearance(),
            strip,
            text,
            radius,
            dpi,
            target,
            settings,
            opacity,
        };
        if surface.last.as_ref() != Some(&model) {
            if !unsafe {
                lattide_desktop_shell::layered::paint(hwnd, area, radius, opacity, |dc| {
                    model.draw(dc, &mut surface.icons)
                })
            } {
                return;
            }
            surface.last = Some(model);
        }
        surface.visible = true;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn rows(n: usize) -> Vec<WindowInfo> {
        let mut desk = Desktop::default();
        for i in 1..=n {
            desk.add_at(i, 50, 0, lattide_workspace::Placement::Tab, true);
        }
        desk.snapshot()
    }
    #[test]
    fn each_mode_reserves_only_its_own_axis_and_hits_exact_edges() {
        let rows = rows(2);
        for (mode, expected) in [
            (TabMode::Tabbed, [5, 39, 801, 766]),
            (TabMode::Stacked, [5, 69, 801, 736]),
            (TabMode::Indicator, [17, 5, 789, 800]),
        ] {
            let mut tile = [5, 5, 801, 800];
            let strip = Strip::reserve(
                &rows,
                TabSettings {
                    mode,
                    ..Default::default()
                },
                96,
                &mut tile,
            )
            .unwrap();
            assert_eq!(tile, expected);
            let last = strip.slot(1);
            assert_eq!(strip.hit([0, 0]), Some(1));
            assert_eq!(strip.hit([last.left, last.top]), Some(2));
            assert_eq!(strip.hit(strip.size), None);
            assert_eq!(strip.hit([-1, 0]), None);
        }
    }
    #[test]
    fn long_stack_keeps_selection_visible_and_respects_limits() {
        let original = [1, 1, 700, 900];
        let mut tile = original;
        let settings = TabSettings {
            mode: TabMode::Stacked,
            ..Default::default()
        };
        assert!(Strip::reserve(&rows(1), settings, 144, &mut tile).is_none());
        assert_eq!(tile, original);
        let strip = Strip::reserve(&rows(30), settings, 144, &mut tile).unwrap();
        assert_eq!(strip.size, [700, 270]);
        assert_eq!(strip.hit([5, 269]), Some(30));
        assert_eq!(tile, [1, 277, 700, 624]);
    }
}
