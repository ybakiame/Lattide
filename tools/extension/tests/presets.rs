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

use lattide_ext::{
    catalog::{Catalog, Index, Status},
    installed,
    preset::Import,
};

fn example(name: &str) -> Project {
    Project::from_dir(
        &Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("examples")
            .join(name),
    )
    .unwrap()
}

fn transfer(root: &Path, local: Config) -> Import {
    let mut sender = Config::parse(config::DEFAULT).unwrap();
    sender.gap = 17;
    sender.set_theme(Theme::Graphite);
    for name in ["now-playing", "control-center", "system-monitor"] {
        let project = example(name);
        archive::pack(&project, &root.join(format!("{name}.lattide"))).unwrap();
        let id = sender
            .add_extension(
                project.reference(),
                project.manifest.name,
                project.manifest.settings,
            )
            .unwrap();
        sender.custom_mut(id).unwrap().script_enabled = true;
        if name == "now-playing" {
            let second = sender.duplicate_custom(id).unwrap();
            sender.place_widget(Widget::Custom(id), Some(Zone::Left), 0);
            sender.place_widget(Widget::Custom(second), Some(Zone::Middle), 0);
        }
    }
    Import::new(&DesktopPreset::export(&sender).unwrap(), local).unwrap()
}

fn complete(root: &Path, mut review: Import) -> (Import, PresetSelection) {
    let catalog = Catalog::scan(root).unwrap();
    for p in &catalog.packages {
        review = review.supplement(p).unwrap();
    }
    let mut selection = PresetSelection::default();
    let choices = &review.full.slots[0].candidates;
    assert_eq!(choices.len(), 2);
    selection.bindings.insert(0, choices[1]);
    selection.bindings.insert(1, choices[0]);
    (review, selection)
}

#[test]
fn staged_dependencies_never_leak_into_unresolved_or_excluded_bars() {
    let dir = tempfile::tempdir().unwrap();
    let data = tempfile::tempdir().unwrap();
    let path = data.path().join("lattide.toml");
    let mut local = Config::parse(config::DEFAULT).unwrap();
    let listener = example("now-playing");
    let existing = local
        .add_extension(listener.store(&path).unwrap(), "本机听见".into(), vec![])
        .unwrap();
    local.custom_mut(existing).unwrap().script_enabled = true;
    local.custom_mut(existing).unwrap().width = 218;
    local.workspace_names[0] = "本机".into();
    let disk = local.edit(config::DEFAULT).unwrap();
    fs::write(&path, &disk).unwrap();
    let review = transfer(dir.path(), local.clone());
    let cat = Catalog::scan(dir.path()).unwrap();
    let slot = &review.full.slots[0];
    assert_eq!(slot.missing(), 1);
    let one = review.supplement(cat.for_slot(slot).unwrap()).unwrap();
    assert!(one.supplement(cat.for_slot(slot).unwrap()).is_err());
    let mut select = PresetSelection::default();
    let partial = one.preview(&select).unwrap();
    assert_eq!(partial.candidate.bar_zones(), local.bar_zones());
    assert_eq!(partial.candidate.custom_widgets, local.custom_widgets);
    assert_eq!(partial.candidate.gap, 17);
    assert!(one.pending(&partial.candidate).is_empty());
    select.excluded.insert(PresetPart::Bar);
    let skipped = one.preview(&select).unwrap();
    assert!(skipped.conflicts.is_empty() && skipped.slots.is_empty());
    assert_eq!(skipped.candidate, partial.candidate);
    drop(one);
    assert_eq!(fs::read_to_string(&path).unwrap(), disk);
    let (review, mut select) = complete(dir.path(), review);
    let unresolved = review.preview(&PresetSelection::default()).unwrap();
    assert_eq!(unresolved.candidate.custom_widgets, local.custom_widgets);
    select.excluded.insert(PresetPart::Spacing);
    let candidate = review.preview(&select).unwrap().candidate;
    let pending = review.pending(&candidate);
    assert_eq!(pending.len(), 3);
    assert_eq!(candidate.custom_widgets.len(), 4);
    assert!(
        candidate.custom_widgets[1..]
            .iter()
            .all(|w| !w.script_enabled && w.values.is_empty())
    );
    assert_eq!(candidate.custom(existing), local.custom(existing));
    assert_eq!(candidate.widgets_middle[0], Widget::Custom(existing));
    assert_eq!(candidate.gap, local.gap);
    assert_eq!(candidate.workspace_names, local.workspace_names);
    assert!(
        !example("control-center")
            .reference()
            .directory(&path)
            .unwrap()
            .exists()
    );
    // An edit can remove the added copies before save. An existing instance
    // alone must never reinstall a package from a now-invalid source.
    let mut removed = pending.clone();
    removed[0].path = dir.path().join("deleted.lattide");
    assert_eq!(
        installed::save_with_packages(&path, &disk, &local, &removed).unwrap(),
        disk
    );
    let mut unauthorized = candidate.clone();
    unauthorized.custom_widgets[1].script_enabled = true;
    assert!(installed::save_with_packages(&path, &disk, &unauthorized, &pending).is_err());
    let saved = installed::save_with_packages(&path, &disk, &candidate, &pending).unwrap();
    assert_eq!(Config::parse(&saved).unwrap(), candidate);
    assert_eq!(fs::read_to_string(&path).unwrap(), saved);
    for p in pending {
        let source = Project::from_dir(&p.extension.directory(&path).unwrap()).unwrap();
        assert_eq!(source.reference(), p.extension);
    }
}

#[test]
fn preset_requires_current_review_and_exact_package_at_selection_and_save() {
    let dir = tempfile::tempdir().unwrap();
    let data = tempfile::tempdir().unwrap();
    let path = data.path().join("lattide.toml");
    fs::write(&path, config::DEFAULT).unwrap();
    let root = dir.path();
    let review = transfer(root, Config::parse(config::DEFAULT).unwrap());
    let slot = &review.full.slots[0];
    let src = root.join("now-playing.lattide");
    let orig = fs::read(&src).unwrap();
    let old = Catalog::scan(root).unwrap();
    let mut files = example("now-playing").files;
    files.get_mut("README.md").unwrap().push_str("changed");
    fs::remove_file(&src).unwrap();
    archive::pack(&Project::from_files(files).unwrap(), &src).unwrap();
    assert!(review.supplement(old.for_slot(slot).unwrap()).is_err());
    let wrong = Catalog::scan(root).unwrap();
    assert!(wrong.for_slot(slot).unwrap_err().contains("摘要不同"));
    let other = wrong
        .packages
        .iter()
        .find(|p| p.extension.id == slot.package)
        .unwrap();
    assert!(review.supplement(other).is_err());
    fs::write(&src, &orig).unwrap();
    let index_path = root.join("lattide-index.toml");
    Index::draft(root, &index_path).unwrap();
    let cat = Catalog::scan(root).unwrap();
    assert!(cat.for_slot(slot).unwrap_err().contains("等待审核"));
    let mut index = cat.index.unwrap();
    index.maintainer = "本机维护者".into();
    index.updated = "2027-01-01".into();
    for e in &mut index.entries {
        e.author = "示例".into();
        e.source = "本地示例".into();
        e.status = Status::Reviewed;
    }
    fs::write(&index_path, toml::to_string(&index).unwrap()).unwrap();
    let (ready, select) = complete(root, review);
    let candidate = ready.preview(&select).unwrap().candidate;
    let pending = ready.pending(&candidate);
    let e = index
        .entries
        .iter_mut()
        .find(|e| e.extension.id == "org.lattide.now-playing")
        .unwrap();
    e.status = Status::Withdrawn;
    e.reason = "测试撤回".into();
    fs::write(&index_path, toml::to_string(&index).unwrap()).unwrap();
    let withdrawn = Catalog::scan(root).unwrap();
    assert!(
        withdrawn
            .for_slot(&ready.full.slots[0])
            .unwrap_err()
            .contains("测试撤回")
    );
    assert!(installed::save_with_packages(&path, config::DEFAULT, &candidate, &pending).is_err());
    assert_eq!(fs::read_to_string(&path).unwrap(), config::DEFAULT);
    assert!(!data.path().join("extensions").exists());
}

#[test]
fn failed_batch_only_retires_fresh_unreferenced_snapshots() {
    let dir = tempfile::tempdir().unwrap();
    let data = tempfile::tempdir().unwrap();
    let path = data.path().join("lattide.toml");
    fs::write(&path, config::DEFAULT).unwrap();
    let review = transfer(dir.path(), Config::parse(config::DEFAULT).unwrap());
    let (ready, select) = complete(dir.path(), review);
    let candidate = ready.preview(&select).unwrap().candidate;
    let pending = ready.pending(&candidate);
    let dirs: Vec<_> = pending
        .iter()
        .map(|p| p.extension.directory(&path).unwrap())
        .collect();
    let keep = pending[0].open().unwrap();
    keep.store(&path).unwrap();
    let obstruction = dirs[2].parent().unwrap();
    fs::write(obstruction, "occupied").unwrap();
    assert!(installed::save_with_packages(&path, config::DEFAULT, &candidate, &pending).is_err());
    assert_eq!(fs::read_to_string(&path).unwrap(), config::DEFAULT);
    assert!(dirs[0].is_dir() && !dirs[1].exists());
    assert_eq!(fs::read_to_string(obstruction).unwrap(), "occupied");
    fs::remove_file(obstruction).unwrap();
    let external = format!("{}\n# changed\n", config::DEFAULT);
    fs::write(&path, &external).unwrap();
    assert!(installed::save_with_packages(&path, config::DEFAULT, &candidate, &pending).is_err());
    assert_eq!(fs::read_to_string(&path).unwrap(), external);
    assert!(dirs[0].is_dir() && !dirs[1].exists() && !dirs[2].exists());
    fs::write(&pending[2].path, "corrupt").unwrap();
    assert!(installed::save_with_packages(&path, &external, &candidate, &pending).is_err());
    assert_eq!(fs::read_to_string(&path).unwrap(), external);
    assert!(dirs[0].is_dir() && !dirs[1].exists() && !dirs[2].exists());
    assert_eq!(
        Project::from_dir(&dirs[0]).unwrap().reference(),
        keep.reference()
    );
}
