use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};

use super::text::quoted;
use crate::fsx;

pub const ALL: &str = "all";

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Switch {
    #[serde(default)]
    off: BTreeSet<String>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    tasks: BTreeMap<String, BTreeSet<String>>,
}

impl Switch {
    pub fn read(config_root: &Path) -> Result<Switch> {
        let path = file(config_root);
        let text = match std::fs::read_to_string(&path) {
            Ok(text) => text,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Switch::default()),
            Err(e) => {
                return Err(e).with_context(|| format!("horch cannot read {}", quoted(&path)))
            }
        };
        let parsed: Option<Switch> = serde_yaml::from_str(&text)
            .with_context(|| format!("{} is not valid", quoted(&path)))?;
        Ok(parsed.unwrap_or_default())
    }

    pub fn write(&self, config_root: &Path) -> Result<()> {
        std::fs::create_dir_all(config_root)
            .with_context(|| format!("creating {}", config_root.display()))?;
        let text = serde_yaml::to_string(self)?;
        fsx::write_atomic(&file(config_root), text.as_bytes(), fsx::PRIVATE_FILE)?;
        Ok(())
    }

    pub fn turn_off(&mut self, id: &str, task: Option<&str>) {
        let ids = match task {
            Some(task) => self.tasks.entry(task.to_string()).or_default(),
            None => &mut self.off,
        };
        ids.insert(id.to_string());
    }

    pub fn turn_on(&mut self, id: &str, task: Option<&str>) {
        let ids = match task {
            Some(task) => self.tasks.get_mut(task),
            None => Some(&mut self.off),
        };
        if let Some(ids) = ids {
            ids.retain(|off| id != ALL && off != id);
        }
        self.tasks.retain(|_, ids| !ids.is_empty());
    }

    pub fn turns_off(&self, id: &str, task: Option<&str>) -> bool {
        let names = |ids: &BTreeSet<String>| ids.contains(id) || ids.contains(ALL);
        names(&self.off)
            || task
                .and_then(|task| self.tasks.get(task))
                .is_some_and(names)
    }

    pub fn tasks_without(&self, id: &str) -> Vec<&str> {
        self.tasks
            .iter()
            .filter(|(_, ids)| ids.contains(id) || ids.contains(ALL))
            .map(|(task, _)| task.as_str())
            .collect()
    }
}

fn file(config_root: &Path) -> PathBuf {
    config_root.join("hooks.yaml")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn switch(yaml: &str) -> Switch {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(file(dir.path()), yaml).unwrap();
        Switch::read(dir.path()).unwrap()
    }

    #[test]
    fn a_hook_is_off_by_its_id_by_all_or_for_1_task() {
        let one = switch("off: [rust-format]\ntasks:\n  T-31: [keep-landed-work]\n");
        assert!(one.turns_off("rust-format", None));
        assert!(!one.turns_off("keep-landed-work", None));
        assert!(!one.turns_off("keep-landed-work", Some("T-3")));
        assert!(one.turns_off("keep-landed-work", Some("T-31")));
        assert_eq!(one.tasks_without("keep-landed-work"), ["T-31"]);
        assert!(switch("off: [all]").turns_off("turn-gate", Some("T-1")));
        assert!(switch("tasks: {T-1: [all]}").turns_off("turn-gate", Some("T-1")));
    }

    #[test]
    fn a_file_with_only_comments_turns_nothing_off() {
        assert_eq!(switch("# none\n"), Switch::default());
    }

    #[test]
    fn an_unknown_key_is_refused_with_the_path() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(file(dir.path()), "of: [rust-format]").unwrap();
        let e = format!("{:#}", Switch::read(dir.path()).unwrap_err());
        assert!(e.contains("hooks.yaml' is not valid"), "{e}");
        assert!(e.contains("unknown field `of`"), "{e}");
    }

    #[test]
    fn what_is_turned_off_comes_back_from_the_file_and_can_be_turned_on() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("new");
        let mut changed = Switch::default();
        changed.turn_off("a", None);
        changed.turn_off("b", None);
        changed.turn_off("a", Some("T-1"));
        changed.write(&root).unwrap();
        let mut read = Switch::read(&root).unwrap();
        assert_eq!(read, changed);
        read.turn_on("a", None);
        assert!(!read.turns_off("a", None) && read.turns_off("a", Some("T-1")));
        read.turn_on(ALL, Some("T-1"));
        assert!(!read.turns_off("a", Some("T-1")) && read.turns_off("b", None));
        read.turn_on(ALL, None);
        assert_eq!(read, Switch::default());
    }
}
