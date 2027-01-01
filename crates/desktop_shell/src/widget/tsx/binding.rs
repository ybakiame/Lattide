//! Resolve hot readings on the native side, after the instance's permission filter.
use super::{Data, Frame, WidgetNode};
use lattide_config::{NodeKind, WidgetBinding, widget_data::PlayerSnapshot};

fn elapsed(ms: u64) -> String {
    let s = ms / 1000;
    if s >= 3600 {
        format!("{}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60)
    } else {
        format!("{}:{:02}", s / 60, s % 60)
    }
}

fn resolve(nodes: &mut [WidgetNode], player: Option<&PlayerSnapshot>) {
    use WidgetBinding::*;
    for n in nodes {
        resolve(&mut n.children, player);
        let Some(binding) = n.bind else { continue };
        let timing = player
            .and_then(|p| p.position_ms.zip(p.duration_ms))
            .filter(|(_, d)| *d > 0);
        let volume = player.and_then(|p| p.volume);
        match binding {
            MediaTime => {
                n.text = timing.map_or_else(
                    || "—".into(),
                    |(pos, d)| format!("{} / {}", elapsed(pos.min(d)), elapsed(d)),
                )
            }
            MediaVolumeText => n.text = volume.map_or_else(|| "—".into(), |v| format!("{v}%")),
            MediaProgress | MediaVolume => {
                let value = if binding == MediaVolume {
                    volume
                } else {
                    timing.map(|(pos, d)| (u128::from(pos.min(d)) * 100 / u128::from(d)) as u8)
                };
                if n.kind == NodeKind::Slider {
                    n.value = Some(value.unwrap_or_default());
                    n.disabled |= value.is_none()
                        || (binding == MediaProgress && !player.is_some_and(|p| p.can_seek));
                } else {
                    n.text = value.map_or_else(|| "—".into(), |v| v.to_string());
                }
            }
        }
    }
}

impl Frame {
    #[cfg_attr(not(windows), allow(dead_code))]
    pub(crate) fn panel_snapshot(&self, pinned: bool, filtered: &Data) -> Vec<WidgetNode> {
        let mut nodes = self.panel(pinned).to_vec();
        let player = filtered
            .player
            .as_ref()
            .filter(|p| p.generation == self.generation);
        resolve(&mut nodes, player);
        nodes
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn values_only_follow_the_authorized_track_and_bound_fields() {
        let mut data = Data::sample("test");
        let p = data.player.as_mut().unwrap();
        p.generation = 9;
        p.position_ms = Some(3723000);
        p.duration_ms = Some(7446000);
        p.volume = Some(31);
        p.can_seek = true;
        let frame=Frame { generation:9,popup:serde_json::from_str(r#"[
            {"kind":"text","bind":"mediaTime"},{"kind":"slider","bind":"mediaProgress","id":"seek","value":0,"text":"时间"},
            {"kind":"text","bind":"mediaVolumeText"},{"kind":"slider","bind":"mediaVolume","id":"level","value":0,"text":"音量"}
        ]"#).unwrap(),..Default::default() };
        let values = frame.panel_snapshot(false, &data);
        assert_eq!(values[0].text, "1:02:03 / 2:04:06");
        assert_eq!(values[1].value, Some(50));
        assert_eq!(values[2].text, "31%");
        assert_eq!(values[3].value, Some(31));
        data.player.as_mut().unwrap().volume = None;
        assert!(frame.panel_snapshot(false, &data)[3].disabled);
        data.player.as_mut().unwrap().generation = 10;
        let stale = frame.panel_snapshot(false, &data);
        assert_eq!(stale[0].text, "—");
        assert!(stale[1].disabled);
        assert_eq!(frame.popup[0].text, "");
    }
}
