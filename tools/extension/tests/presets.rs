//! Exercise a portable preset and its independently transferred extension in two profiles.
use lattide_config::{
    self as config, Config, DesktopPreset, PresetPart, PresetSelection, Theme, Widget, Zone,
};
use lattide_ext::{archive, project::Project};
use std::{fs, path::Path};

#[test]
fn transfer_then_resolve_two_local_instances_without_copying_consent() {
    let a = tempfile::tempdir().unwrap();
    let b = tempfile::tempdir().unwrap();
    let sender = a.path().join("lattide.toml");
    let receiver = b.path().join("lattide.toml");
    let source =
        Project::from_dir(&Path::new(env!("CARGO_MANIFEST_DIR")).join("examples/now-playing"))
            .unwrap();
    let mut origin = Config::parse(config::DEFAULT).unwrap();
    let main = origin
        .add_extension(source.store(&sender).unwrap(), "听见".into(), vec![])
        .unwrap();
    let second = origin.duplicate_custom(main).unwrap();
    origin.custom_mut(main).unwrap().script_enabled = true;
    origin.place_widget(Widget::Custom(main), Some(Zone::Left), 0);
    origin.place_widget(Widget::Custom(second), Some(Zone::Middle), 0);
    origin.gap = 18;
    origin.set_theme(Theme::Graphite);
    origin.workspace_names[0] = "private".into();
    fs::write(&sender, origin.edit(config::DEFAULT).unwrap()).unwrap();
    let share = DesktopPreset::export(&origin).unwrap();
    assert!(
        !share.contains("private")
            && !share.contains("script_enabled")
            && !share.contains("permissions")
    );
    let mut dest = Config::parse(config::DEFAULT).unwrap();
    dest.interface.text_percent = 125;
    dest.workspace_names[0] = "接收方".into();
    let missing = DesktopPreset::preview(&share, &dest).unwrap();
    assert_eq!(missing.conflicts.len(), 1);
    assert_eq!(missing.candidate.bar_zones(), dest.bar_zones());
    assert!(!receiver.exists());

    let archive = a.path().join("listen.lattide");
    archive::pack(&source, &archive).unwrap();
    let copy = Project::from_source(&archive).unwrap();
    let reference = copy.store(&receiver).unwrap();
    let x = dest
        .add_extension(reference.clone(), "听见".into(), vec![])
        .unwrap();
    let one = DesktopPreset::preview(&share, &dest).unwrap();
    assert!(one.conflicts[0].contains("数量不足"));
    assert_eq!(one.candidate.bar_zones(), dest.bar_zones());
    let y = dest.duplicate_custom(x).unwrap();
    dest.custom_mut(y).unwrap().name = "听见".into();
    dest.custom_mut(y).unwrap().width = 180;
    let baseline = dest.edit(config::DEFAULT).unwrap();
    fs::write(&receiver, &baseline).unwrap();
    let preset = DesktopPreset::parse(&share).unwrap();
    let mut select = PresetSelection::default();
    select.excluded.insert(PresetPart::Spacing);
    select.bindings.insert(0, y);
    let partial = preset.merge(&dest, &select).unwrap();
    assert_eq!(partial.candidate.bar_zones(), dest.bar_zones());
    select.bindings.insert(1, y);
    assert!(preset.merge(&dest, &select).is_err());
    select.bindings.insert(1, x);
    let ready = preset.merge(&dest, &select).unwrap();
    assert!(ready.conflicts.is_empty());
    assert_eq!(fs::read_to_string(&receiver).unwrap(), baseline);
    config::save(&receiver, &baseline, &ready.candidate).unwrap();
    let restored = Config::parse(&fs::read_to_string(&receiver).unwrap()).unwrap();
    assert_eq!(restored, ready.candidate);
    assert_eq!(restored.gap, dest.gap);
    assert_eq!(restored.theme, Theme::Graphite);
    assert_eq!(restored.interface.text_percent, 125);
    assert_eq!(restored.workspace_names[0], "接收方");
    assert_eq!(restored.widgets_left[0], Widget::Custom(y));
    assert_eq!(restored.widgets_middle[0], Widget::Custom(x));
    assert_eq!(restored.custom_widgets, dest.custom_widgets);
    assert!(restored.custom_widgets.iter().all(|w| !w.script_enabled));
    assert_eq!(
        Project::from_dir(&reference.directory(&receiver).unwrap())
            .unwrap()
            .reference(),
        reference
    );
}
