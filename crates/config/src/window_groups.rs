//! Saved column membership is independent of per-application appearance rules.
use std::collections::HashSet;

#[derive(Clone, Debug, PartialEq, Eq, serde::Deserialize, serde::Serialize)]
#[serde(deny_unknown_fields)]
pub struct WindowGroup {
    pub name: String,
    pub apps: Vec<String>,
    #[serde(default = "crate::enabled")]
    pub tabbed: bool,
}

impl Default for WindowGroup {
    fn default() -> Self {
        Self {
            name: String::new(),
            apps: Vec::new(),
            tabbed: true,
        }
    }
}

impl WindowGroup {
    pub fn validate_member(app: &str) -> Result<String, String> {
        let key = app.to_ascii_lowercase();
        if key.len() <= 4
            || !key.ends_with(".exe")
            || app.trim() != app
            || app.chars().any(char::is_control)
            || app.contains(['/', '\\', ':', '*', '?', '"', '<', '>', '|'])
        {
            return Err(format!("请输入有效的程序文件名 {app}"));
        }
        Ok(key)
    }
    pub fn position(&self, exe: &str) -> Option<usize> {
        self.apps
            .iter()
            .position(|app| app.eq_ignore_ascii_case(exe))
    }
}

pub fn validate(groups: &[WindowGroup]) -> Result<(), String> {
    let mut names = HashSet::new();
    let mut members = HashSet::new();
    for group in groups {
        let name = &group.name;
        if name.is_empty()
            || name.trim() != name
            || name.chars().any(char::is_control)
            || !names.insert(name.to_lowercase())
        {
            return Err("编组名称不能为空或重复".into());
        }
        if group.apps.len() < 2 {
            return Err("请至少选择两个不同的程序".into());
        }
        for app in &group.apps {
            let key = WindowGroup::validate_member(app)?;
            if !members.insert(key) {
                return Err(format!("{app} 已在编组中"));
            }
        }
    }
    Ok(())
}

#[test]
fn round_trip_independent_of_effect_groups() {
    use crate::{Config, DEFAULT};
    let src = format!("{DEFAULT}\n# keep\n");
    let mut c = Config::parse(&src).unwrap();
    c.window_groups.push(WindowGroup {
        name: "开发".into(),
        apps: vec!["code.exe".into(), "wt.exe".into()],
        tabbed: true,
    });
    let saved = c.edit(&src).unwrap();
    assert!(saved.contains("# keep"));
    assert_eq!(Config::parse(&saved).unwrap(), c);
    assert_eq!(c.window_groups[0].position("WT.EXE"), Some(1));
    c.window_groups.clear();
    assert!(!c.edit(&saved).unwrap().contains("window_groups"));
    for apps in [
        "[]",
        "['one.exe']",
        "['a.exe','A.exe']",
        "['a.exe','x/b.exe']",
        "['a.exe','*.exe']",
    ] {
        assert!(Config::parse(&format!("{src}[[window_groups]]\nname='x'\napps={apps}")).is_err());
    }
    assert!(
        Config::parse(&format!(
            "{saved}\n[[window_groups]]\nname='y'\napps=['WT.exe','test.exe']"
        ))
        .is_err()
    );
}

#[test]
fn new_groups_use_tabs_and_respect_explicit_tiling() {
    let src = format!(
        "{}\n[[window_groups]]\nname='test'\napps=['a.exe','b.exe']\n",
        crate::DEFAULT
    );
    assert!(WindowGroup::default().tabbed);
    assert!(crate::Config::parse(&src).unwrap().window_groups[0].tabbed);
    assert!(
        !crate::Config::parse(&(src + "tabbed=false"))
            .unwrap()
            .window_groups[0]
            .tabbed
    );
}
