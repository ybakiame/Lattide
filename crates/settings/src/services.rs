use crate::ui::{option_button, option_group, palette, section};
use ::ui::{button::button, scaled_text};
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
                    Outcome::Pending if d == Domain::Network => return "正在等待网络连接状态更新…",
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

fn describe(r: &Device) -> String {
    let active = |yes: &str, no: &str| match r.active {
        Some(true) => yes.to_owned(),
        Some(false) => no.to_owned(),
        None => "状态未知".into(),
    };
    match r.kind {
        Kind::Profile => active("互联网", "本地网络"),
        Kind::Radio => active("已开启", "已关闭"),
        Kind::Bluetooth | Kind::Wifi => active("已连接", "未连接"),
        Kind::Battery => {
            let mut label = r
                .level
                .map(|n| format!("{n}%"))
                .unwrap_or_else(|| "电量未知".into());
            if r.charging == Some(true) {
                label.push_str(" · 充电中")
            } else if let Some(min) = r.remaining_minutes {
                label.push_str(&format!(" · 约 {min} 分钟"))
            }
            label
        }
        Kind::Mains => active("已接通", "未接通"),
        _ => String::new(),
    }
}
fn connection(row: Device, model: Model) -> impl IntoElement {
    let label = describe(&row);
    let mut item = view().flex_row().items_center().gap_2().min_h(px(36.));
    if row.kind == Kind::Wifi
        && let Some(active) = row.active
    {
        let action = if active { "断开" } else { "连接" };
        let id = row.id;
        let control = button(palette, action)
            .test_id(if active {
                "wifi-disconnect"
            } else {
                "wifi-connect"
            })
            .spoken(format!("{action} {}", row.name))
            .disabled(move || {
                model.receipt.get().is_some_and(|r| {
                    r.command.domain() == Domain::Network && r.outcome == Outcome::Pending
                })
            })
            .on_press(move || {
                model.request(if active {
                    Command::Disconnect(id)
                } else {
                    Command::Connect(id)
                })
            });
        item = item
            .child(
                text(row.name)
                    .truncate()
                    .flex_1()
                    .text_size(scaled_text(14.))
                    .text_color(move || palette().text),
            )
            .child(control);
    } else {
        item = item
            .child(
                text(row.name)
                    .truncate()
                    .flex_1()
                    .text_size(scaled_text(14.))
                    .text_color(move || palette().text),
            )
            .child(text(label).text_size(scaled_text(13.)).text_color(move || {
                if row.primary {
                    palette().primary
                } else {
                    palette().muted
                }
            }));
    }
    item
}

pub(crate) fn center() -> impl IntoElement {
    center_body(Model::live(&[
        Domain::Network,
        Domain::Bluetooth,
        Domain::Power,
    ]))
}
fn empty_hint(domain: Domain, items: &[Device]) -> &'static str {
    match domain {
        Domain::Network
            if !items.iter().any(|r| {
                r.kind == Kind::Profile || (r.kind == Kind::Wifi && r.active == Some(true))
            }) =>
        {
            "当前没有活动网络"
        }
        Domain::Bluetooth
            if !items.iter().any(|r| {
                r.kind == Kind::Radio || (r.kind == Kind::Bluetooth && r.active == Some(true))
            }) =>
        {
            "未检测到蓝牙适配器"
        }
        Domain::Power if !items.iter().any(|r| r.kind == Kind::Battery) => "未检测到电池",
        _ => "",
    }
}

fn center_body(model: Model) -> impl IntoElement {
    let tab = signal(Domain::Network);
    let mut tabs = option_group(palette);
    for (d, id, title) in [
        (Domain::Network, "services-network", "网络"),
        (Domain::Bluetooth, "services-bluetooth", "蓝牙"),
        (Domain::Power, "services-power", "电源"),
    ] {
        tabs = tabs.child(option_button(
            palette,
            id,
            title,
            move || tab.get() == d,
            move || tab.set(d),
        ));
    }
    let expanded = signal(false);
    let current = computed(move || model.snapshot(tab.get()));
    section("系统设备").child(
        view()
            .px_5()
            .pb_4()
            .gap_2()
            .child(tabs)
            .child(dynamic(move || {
                let snap = current.get();
                let mut rows = view().gap_1();
                let mut items = snap.items;
                items.sort_by_key(|r| (r.kind == Kind::Wifi, !r.primary, r.active != Some(true)));
                if snap.status == Status::Ready {
                    let hint = empty_hint(snap.domain, &items);
                    if !hint.is_empty() {
                        rows = rows.child(
                            text(hint)
                                .text_size(scaled_text(13.))
                                .text_color(move || palette().muted),
                        )
                    }
                }
                let saved = items
                    .iter()
                    .any(|r| r.kind == Kind::Wifi && r.active != Some(true));
                for row in items {
                    if row.kind == Kind::Wifi && row.active != Some(true) && !expanded.get() {
                        continue;
                    }
                    rows = rows.child(connection(row, model));
                }
                rows = rows.child(model.feedback(snap.domain));
                let mut actions = view().flex_row().gap_2();
                if saved {
                    actions = actions.child(
                        button(
                            palette,
                            if expanded.get() {
                                "收起列表"
                            } else {
                                "已存 Wi-Fi"
                            },
                        )
                        .test_id("wifi-saved")
                        .on_press(move || expanded.set(!expanded.get_untracked())),
                    );
                }
                if snap.domain != Domain::Power {
                    let bt = snap.domain == Domain::Bluetooth;
                    actions = actions.child(
                        button(
                            palette,
                            if bt {
                                "管理蓝牙连接"
                            } else {
                                "网络设置"
                            },
                        )
                        .test_id(if bt {
                            "bluetooth-settings"
                        } else {
                            "network-settings"
                        })
                        .on_press(move || {
                            model.request(if bt {
                                Command::BluetoothSettings
                            } else {
                                Command::NetworkSettings
                            })
                        }),
                    );
                }
                rows.child(actions)
            })),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn offline_unknown_and_reconnected_device_states_are_distinct() {
        let mut radio = Device::new(Kind::Radio, "Bluetooth");
        let mut device = Device::new(Kind::Bluetooth, "耳机");
        assert_eq!(empty_hint(Domain::Bluetooth, &[]), "未检测到蓝牙适配器");
        assert_eq!(describe(&radio), "状态未知");
        radio.active = Some(false);
        device.active = Some(false);
        assert_eq!(describe(&radio), "已关闭");
        assert_eq!(describe(&device), "未连接");
        assert_eq!(empty_hint(Domain::Bluetooth, &[radio, device.clone()]), "");
        device.active = Some(true);
        assert_eq!(describe(&device), "已连接");
        assert_eq!(empty_hint(Domain::Bluetooth, &[device]), "");
        let mut wifi = Device::new(Kind::Wifi, "Home");
        wifi.active = Some(false);
        assert_eq!(
            empty_hint(Domain::Network, &[wifi.clone()]),
            "当前没有活动网络"
        );
        wifi.active = Some(true);
        assert_eq!(empty_hint(Domain::Network, &[wifi]), "");
        assert_eq!(empty_hint(Domain::Power, &[]), "未检测到电池");
    }

    #[component]
    fn DevicesPreview() -> impl IntoElement {
        let model = Model::preview();
        scroll().flex_1().child(center_body(model))
    }
    #[test]
    fn center_tabs_show_paired_device_and_battery() {
        let mut cfg = nsh_engine::EngineConfig::new(nsh_engine::Root::of::<DevicesPreview>());
        cfg.viewport = Size::new(px(520.), px(460.));
        let mut app = nsh_testing::Headless::start(cfg).unwrap();
        app.wait_for("Studio Wi-Fi").unwrap();
        assert!(!app.shows("当前没有活动网络"));
        app.press("id:services-bluetooth").unwrap();
        app.wait_for("蓝牙耳机").unwrap();
        assert!(!app.shows("未检测到蓝牙适配器"));
        app.press("id:services-power").unwrap();
        app.wait_for("68%").unwrap();
        assert!(!app.shows("蓝牙耳机"));
    }
}
