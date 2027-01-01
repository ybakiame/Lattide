use crate::ui::palette;
use ::ui::scaled_text;
use lattide_desktop_shell::services::*;
use nsh_core::prelude::*;
use std::time::Duration;

#[derive(Clone, Copy)]
pub(crate) struct Model {
    client: Stored<Option<Client>>,
    pub data: Signal<Vec<Snapshot>>,
    pub receipt: Signal<Option<Receipt>>,
}
impl Model {
    pub fn live(domains: &[Domain]) -> Self {
        let client = Client::new(domains.iter().copied());
        let data = signal(client.snapshots());
        let model = Self {
            client: stored(Some(client)),
            data,
            receipt: signal(None),
        };
        set_interval(
            Duration::from_millis(if domains.contains(&Domain::Audio) {
                80
            } else {
                500
            }),
            move || {
                model.client.with(|c| {
                    let Some(client) = c else { return };
                    let next = client.snapshots();
                    if data.with_untracked(|v| *v != next) {
                        data.set(next)
                    }
                    let result = client.result();
                    if result != model.receipt.get_untracked() {
                        model.receipt.set(result)
                    }
                })
            },
        );
        model
    }
    #[cfg(test)]
    pub fn preview() -> Self {
        Self {
            client: stored(None),
            data: signal(lattide_config::services::sample()),
            receipt: signal(None),
        }
    }
    pub fn request(self, cmd: Command) {
        self.client.with(|c| {
            if let Some(client) = c {
                client.request(cmd);
                self.receipt.set(client.result());
            } else {
                self.receipt.set(Some(Receipt {
                    command: cmd,
                    outcome: Outcome::Pending,
                }));
            }
        });
    }
    pub fn snapshot(self, d: Domain) -> Snapshot {
        self.data
            .with(|v| v.iter().find(|s| s.domain == d).cloned())
            .unwrap_or_else(|| Snapshot::empty(d, Status::Loading))
    }
    pub fn feedback(self, d: Domain) -> impl IntoElement {
        let note = computed(move || {
            if let Some(r) = self.receipt.get().filter(|r| r.command.domain() == d) {
                match r.outcome {
                    Outcome::Failed => return "操作未确认，请检查设备或系统权限",
                    Outcome::Stale => return "设备已变化，请重新选择",
                    Outcome::Opened => return "已打开 Windows 设置",
                    _ => {}
                }
            }
            match self.snapshot(d).status {
                Status::Loading => "正在读取…",
                Status::Partial => "部分状态不可用，请检查系统权限或设备",
                Status::Unavailable => "暂时无法读取设备状态",
                Status::Stale => "数据已过期，正在重试",
                Status::Ready => "",
            }
        });
        when(
            move || !note.get().is_empty(),
            move || {
                text(move || note.get())
                    .text_size(scaled_text(13.))
                    .text_color(move || palette().muted)
            },
        )
    }
}
