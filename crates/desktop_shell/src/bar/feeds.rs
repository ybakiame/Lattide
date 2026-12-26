//! One subscription per distinct active grant, shared across widget instances.
pub(super) mod reader;
use lattide_config::{BuildSource, Config};
use lattide_control::{
    build::{Diagnostics, Status},
    reader::Channel,
    widget::Sample,
};
use reader::Subscription;
use std::collections::{BTreeMap, BTreeSet, btree_map::Entry};

pub fn run_build_host() -> Result<(), String> {
    reader::run_host(Channel::Build)
}

pub fn run_feed_host() -> Result<(), String> {
    reader::run_host(Channel::Widget)
}

#[derive(Default)]
pub(super) struct Feeds {
    active: BTreeMap<BuildSource, Subscription>,
    samples: BTreeMap<BuildSource, (Sample, Diagnostics)>,
}

impl Feeds {
    pub(super) fn update(
        &mut self,
        config: &Config,
        sources: impl IntoIterator<Item = BuildSource>,
    ) {
        let requested: BTreeSet<_> = sources.into_iter().collect();
        self.active
            .retain(|s, _| requested.contains(s) && config.source_enabled(*s));
        self.samples.clear();
        for source in requested {
            if config.source_enabled(source)
                && let Entry::Vacant(slot) = self.active.entry(source)
                && let Ok(subscription) = Subscription::subscribe(Channel::Widget, source)
            {
                slot.insert(subscription);
            }
            // All instances and the scalar diagnostics see one coherent frame.
            let snapshot = if let Some(subscription) = self.active.get(&source) {
                subscription.snapshot()
            } else {
                let status = if config.source_enabled(source) {
                    Status::Disconnected
                } else {
                    Status::Denied
                };
                (
                    Sample {
                        status,
                        ..Default::default()
                    },
                    Diagnostics {
                        status,
                        ..Default::default()
                    },
                )
            };
            self.samples.insert(source, snapshot);
        }
    }

    pub(super) fn get(&self, source: Option<BuildSource>) -> Sample {
        source
            .and_then(|s| self.samples.get(&s))
            .map(|(sample, _)| sample.clone())
            .unwrap_or_default()
    }

    pub(super) fn diagnostics(&self) -> Vec<(BuildSource, Diagnostics)> {
        self.samples
            .iter()
            .map(|(&source, (_, info))| (source, *info))
            .collect()
    }
}
