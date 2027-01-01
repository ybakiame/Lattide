//! Read-only package matching and private, unsaved copies for a desktop preset.
use crate::catalog::{Catalog, Package, Status};
use lattide_config::{
    Config, DesktopPreset, PresetPart, PresetPreview, PresetSelection, PresetSlot,
};
use std::sync::Arc;

impl Catalog {
    /// Identical archives can be present more than once. Only the displayed
    /// file may be reopened, and a version string is never a substitute for content.
    pub fn for_slot(&self, slot: &PresetSlot) -> Result<&Package, String> {
        if let Some(p) = self.packages.iter().find(|p| slot.matches(&p.extension)) {
            return Ok(p);
        }
        if let Some(entry) = self
            .index
            .as_ref()
            .and_then(|i| i.entries.iter().find(|e| slot.matches(&e.extension)))
        {
            return Err(match entry.status {
                Status::Pending => "等待审核".into(),
                Status::Withdrawn => format!("已撤回 · {}", entry.reason),
                Status::Reviewed if self.truncated => "目录扫描不完整，请选择更小的目录".into(),
                Status::Reviewed => "缺少对应的已审包，或文件已损坏".into(),
            });
        }
        if self.truncated {
            Err("目录扫描不完整，请选择更小的目录".into())
        } else if self.index.is_some() {
            Err("所需内容未收录在审核索引中".into())
        } else if self.packages.iter().any(|p| p.extension.id == slot.package) {
            Err("目录中有同名扩展，但内容摘要不同".into())
        } else {
            Err("目录中未找到所需扩展".into())
        }
    }
}

pub struct Import {
    preset: Arc<DesktopPreset>,
    pub before: Config,
    pub receiving: Config,
    pub full: PresetPreview,
    staged: Vec<Package>,
}

impl Import {
    pub fn new(src: &str, before: Config) -> Result<Self, String> {
        Self::start(Arc::new(DesktopPreset::parse(src)?), before)
    }

    pub fn restart(&self) -> Result<Self, String> {
        Self::start(self.preset.clone(), self.before.clone())
    }

    fn start(preset: Arc<DesktopPreset>, before: Config) -> Result<Self, String> {
        let full = preset.merge(&before, &PresetSelection::default())?;
        Ok(Self {
            preset,
            receiving: before.clone(),
            before,
            full,
            staged: vec![],
        })
    }

    /// Rebuild the receiver in memory. Never install, execute, grant, or
    /// copy private values from another instance during review.
    pub fn supplement(&self, package: &Package) -> Result<Self, String> {
        let slot = self
            .full
            .slots
            .iter()
            .find(|s| s.matches(&package.extension) && s.missing() > 0)
            .ok_or("该扩展与缺少的内容不匹配")?;
        let p = package.open().map_err(|e| format!("{e:#}"))?;
        let mut receiving = self.receiving.clone();
        for _ in 0..slot.missing() {
            receiving.add_extension(
                package.extension.clone(),
                p.manifest.name.clone(),
                p.manifest.settings.clone(),
            )?;
        }
        let full = self.preset.merge(&receiving, &PresetSelection::default())?;
        let mut staged = self.staged.clone();
        staged.push(package.clone());
        Ok(Self {
            preset: self.preset.clone(),
            before: self.before.clone(),
            receiving,
            full,
            staged,
        })
    }

    pub fn preview(&self, selection: &PresetSelection) -> Result<PresetPreview, String> {
        if selection.excluded.contains(&PresetPart::Bar) {
            return self.preset.merge(&self.before, selection);
        }
        let mut preview = self.preset.merge(&self.receiving, selection)?;
        if !preview.conflicts.is_empty() && !self.staged.is_empty() {
            // add_extension places a new widget on the right. Partial imports
            // must not leak either those widgets or that intermediate layout.
            let mut partial = selection.clone();
            partial.excluded.insert(PresetPart::Bar);
            preview.candidate = self.preset.merge(&self.before, &partial)?.candidate;
        }
        Ok(preview)
    }

    pub fn pending(&self, candidate: &Config) -> Vec<Package> {
        self.staged
            .iter()
            .filter(|p| {
                candidate.custom_widgets.iter().any(|w| {
                    self.before.custom(w.id).is_none() && w.extension.as_ref() == Some(&p.extension)
                })
            })
            .cloned()
            .collect()
    }
}
