//! Manager-owned checkpoints. No extension controls a path or receives another instance's state.
use super::tsx::Checkpoint;
use lattide_config::{BuildSource, Config, ExtensionRef, Widget, WidgetId, WidgetPermission};
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeMap,
    fs::File,
    io::{self, Read, Write},
    path::{Path, PathBuf},
    sync::{Arc, Mutex, mpsc},
    thread,
    time::Duration,
};

#[derive(Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Suspended(pub(crate) BTreeMap<WidgetId, Saved>);
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Saved {
    pub project: ExtensionRef,
    pub grant: Option<BuildSource>,
    pub state: Checkpoint,
    pub toggled: bool,
}
impl Suspended {
    pub fn retain(&mut self, config: &Config) {
        if self.0.is_empty() {
            return;
        }
        let zones = config.bar_zones();
        self.0.retain(|id, saved| {
            config.bar
                && config.external_enabled
                && zones.iter().any(|z| z.contains(&Widget::Custom(*id)))
                && config.custom(*id).is_some_and(|w| {
                    w.script_enabled
                        && w.extension.as_ref() == Some(&saved.project)
                        && w.source.filter(|s| config.source_enabled(*s)) == saved.grant
                })
        });
    }
}

const MAX_FILE: usize = 64 * 1024;

fn read(path: &Path) -> io::Result<Suspended> {
    let mut buf = Vec::new();
    File::open(path)?
        .take((MAX_FILE + 1) as u64)
        .read_to_end(&mut buf)?;
    if buf.len() > MAX_FILE {
        return Err(io::ErrorKind::InvalidData.into());
    }
    let mut records: Suspended = serde_json::from_slice(&buf)?;
    records
        .0
        .retain(|_, s| serde_json::to_vec(&s.state).is_ok_and(|bytes| bytes.len() <= 4096));
    Ok(records)
}

fn write(path: &Path, records: &Suspended) -> io::Result<()> {
    let bytes = serde_json::to_vec(records)?;
    if bytes.len() > MAX_FILE {
        return Err(io::ErrorKind::InvalidData.into());
    }
    let mut file = tempfile::NamedTempFile::new_in(path.parent().unwrap())?;
    file.write_all(&bytes)?;
    file.as_file().sync_all()?;
    file.persist(path)?;
    Ok(())
}

pub struct Store {
    records: Suspended,
    path: PathBuf,
    writer: Option<Writer>,
}

impl Store {
    pub fn open(config_path: &Path, config: &Config) -> Self {
        let path = config_path.with_added_extension("widget-state.json");
        let records = match read(&path) {
            Ok(records) => records,
            Err(e) => {
                if e.kind() != io::ErrorKind::NotFound {
                    eprintln!("无法恢复扩展状态：{e}");
                }
                Suspended::default()
            }
        };
        let mut store = Self {
            records,
            path,
            writer: None,
        };
        store.update(config, |_| {});
        store
    }
    pub fn initial(&self) -> Suspended {
        self.records.clone()
    }

    pub(crate) fn update(&mut self, config: &Config, capture: impl FnOnce(&mut Suspended)) {
        let mut next = self.records.clone();
        capture(&mut next);
        next.retain(config);
        next.0.retain(|_, saved| {
            saved
                .project
                .permissions
                .contains(&WidgetPermission::Storage)
        });
        if next == self.records {
            return;
        }
        if self.writer.is_none() {
            match Writer::start(self.path.clone()) {
                Ok(writer) => self.writer = Some(writer),
                Err(e) => {
                    eprintln!("无法启动扩展状态保存：{e}");
                    return;
                }
            }
        }
        self.records = next;
        self.writer.as_ref().unwrap().publish(self.records.clone());
    }
}

// At most one queued snapshot. Writes are batched off the manager thread,
// and dropping the writer flushes the last change before normal shutdown.
struct Writer {
    tx: Option<mpsc::SyncSender<()>>,
    pending: Arc<Mutex<Option<Suspended>>>,
    worker: Option<thread::JoinHandle<()>>,
}
impl Writer {
    fn start(path: PathBuf) -> io::Result<Self> {
        let (tx, rx) = mpsc::sync_channel(1);
        let pending = Arc::new(Mutex::new(None));
        let reader = pending.clone();
        let worker = thread::Builder::new()
            .name("widget-state".into())
            .spawn(move || {
                while rx.recv().is_ok() {
                    thread::sleep(Duration::from_millis(150));
                    let Some(records) = reader.lock().unwrap().take() else {
                        continue;
                    };
                    if let Err(e) = write(&path, &records) {
                        eprintln!("无法保存扩展状态：{e}");
                    }
                }
            })?;
        Ok(Self {
            tx: Some(tx),
            pending,
            worker: Some(worker),
        })
    }
    fn publish(&self, records: Suspended) {
        if self.pending.lock().unwrap().replace(records).is_none() {
            let _ = self.tx.as_ref().unwrap().try_send(());
        }
    }
}
impl Drop for Writer {
    fn drop(&mut self) {
        self.tx.take();
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use lattide_config::Zone;

    fn add(config: &mut Config, storage: bool) -> WidgetId {
        let project = ExtensionRef {
            id: "org.example.counter".into(),
            version: "1.0.0".into(),
            revision: "b".repeat(64),
            hover_popup: false,
            permissions: if storage {
                vec![WidgetPermission::Storage]
            } else {
                vec![]
            },
        };
        let id = config
            .add_extension(project, "Counter".to_string(), vec![])
            .unwrap();
        config.custom_mut(id).unwrap().script_enabled = true;
        config.place_widget(Widget::Custom(id), Some(Zone::Right), 0);
        id
    }

    fn save(config: &Config, id: WidgetId, n: usize) -> Saved {
        Saved {
            project: config.custom(id).unwrap().extension.clone().unwrap(),
            grant: None,
            state: serde_json::Map::from_iter([("n".to_owned(), n.into())]),
            toggled: false,
        }
    }

    #[test]
    fn checkpoints_are_opt_in_isolated_and_revocable_across_restarts() {
        let mut c = Config::parse(lattide_config::DEFAULT).unwrap();
        c.external_enabled = true;
        c.bar = true;
        let a = add(&mut c, true);
        let b = add(&mut c, true);
        let transient = add(&mut c, false);
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("a.toml");
        let mut store = Store::open(&path, &c);
        for n in 1..=30 {
            store.update(&c, |s| {
                s.0.insert(a, save(&c, a, n));
                s.0.insert(b, save(&c, b, n + 100));
                s.0.insert(transient, save(&c, transient, 1));
            });
        }
        drop(store);
        assert!(
            Store::open(&dir.path().join("b.toml"), &c)
                .initial()
                .0
                .is_empty()
        );
        let mut reopened = Store::open(&path, &c);
        let s = reopened.initial();
        assert_eq!(s.0.len(), 2);
        assert_eq!(s.0[&a].state["n"], 30);
        assert_eq!(s.0[&b].state["n"], 130);
        c.custom_mut(a).unwrap().script_enabled = false;
        reopened.update(&c, |_| {});
        drop(reopened);
        c.custom_mut(a).unwrap().script_enabled = true;
        let s = Store::open(&path, &c).initial();
        assert_eq!(s.0.len(), 1);
        assert!(s.0.contains_key(&b));
        c.custom_mut(b)
            .unwrap()
            .extension
            .as_mut()
            .unwrap()
            .revision = "a".repeat(64);
        assert!(Store::open(&path, &c).initial().0.is_empty());
    }

    #[test]
    fn damaged_or_oversized_state_is_not_executed() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("test.toml");
        let mut c = Config::parse(lattide_config::DEFAULT).unwrap();
        c.external_enabled = true;
        c.bar = true;
        let id = add(&mut c, true);
        let file = path.with_added_extension("widget-state.json");
        for bad in [b"not JSON".to_vec(), vec![b' '; MAX_FILE + 1]] {
            std::fs::write(&file, bad).unwrap();
            assert!(Store::open(&path, &c).initial().0.is_empty());
        }
        let mut record = save(&c, id, 0);
        record.state.insert("x".into(), "x".repeat(4096).into());
        write(&file, &Suspended(BTreeMap::from([(id, record)]))).unwrap();
        assert!(Store::open(&path, &c).initial().0.is_empty());
    }
}
