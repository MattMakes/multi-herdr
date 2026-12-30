use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::time::Duration;

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};

use super::text::quoted;
use crate::fsx::{self, DirLock};

pub const ALL: &str = "all";
const LOCK_STALE_AFTER: Duration = Duration::from_secs(30);
const LOCK_WAIT: Duration = Duration::from_secs(10);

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
        parsed(config_root, &text_of(config_root)?)
    }

    pub fn change(config_root: &Path, edit: impl FnOnce(&mut Switch)) -> Result<Changed> {
        let _lock = DirLock::acquire(config_root, "hooks", LOCK_STALE_AFTER, LOCK_WAIT)?;
        let old_text = text_of(config_root)?;
        let mut switch = parsed(config_root, &old_text)?;
        let removed = switch.old_entries().map(str::to_string).collect();
        switch.tasks.retain(|task, _| !names_no_run(task));
        edit(&mut switch);
        let text = comments(&old_text) + &crate::yaml::to_string(&switch)?;
        fsx::write_atomic(&file(config_root), text.as_bytes(), fsx::PRIVATE_FILE)?;
        Ok(Changed { switch, removed })
    }

    pub fn turn_off(&mut self, id: &str, task_id: Option<&str>) {
        let ids = match task_id {
            Some(task) => self.tasks.entry(task.to_string()).or_default(),
            None => &mut self.off,
        };
        ids.insert(id.to_string());
    }

    pub fn turn_on(&mut self, id: &str, task_id: Option<&str>) {
        let ids = match task_id {
            Some(task) => self.tasks.get_mut(task),
            None => Some(&mut self.off),
        };
        if let Some(ids) = ids {
            ids.retain(|off| id != ALL && off != id);
        }
        self.tasks.retain(|_, ids| !ids.is_empty());
    }

    pub fn turns_off(&self, id: &str, task_id: Option<&str>) -> bool {
        names(&self.off, id)
            || task_id
                .filter(|task| !names_no_run(task))
                .and_then(|task| self.tasks.get(task))
                .is_some_and(|ids| names(ids, id))
    }

    pub fn old_entries(&self) -> impl Iterator<Item = &str> {
        self.tasks
            .keys()
            .map(String::as_str)
            .filter(|task| names_no_run(task))
    }

    pub(super) fn old_entry_for(&self, id: &str, task_name: Option<&str>) -> Option<String> {
        let task_name = task_name?;
        let ids = self.tasks.get(task_name)?;
        names(ids, id).then(|| no_effect(task_name))
    }

    pub fn tasks_without(&self, id: &str) -> Vec<&str> {
        self.tasks
            .iter()
            .filter(|(task, ids)| !names_no_run(task) && names(ids, id))
            .map(|(task, _)| task.as_str())
            .collect()
    }
}

pub struct Changed {
    pub switch: Switch,
    pub removed: Vec<String>,
}

pub fn no_effect(old_entry: &str) -> String {
    format!("the old entry {old_entry} in hooks.yaml turns no hook off, because it names no run")
}

fn names(ids: &BTreeSet<String>, id: &str) -> bool {
    ids.contains(id) || ids.contains(ALL)
}

fn names_no_run(task: &str) -> bool {
    task.strip_prefix("T-")
        .is_some_and(|number| number.bytes().all(|byte| byte.is_ascii_digit()))
}

fn text_of(config_root: &Path) -> Result<String> {
    let path = file(config_root);
    match std::fs::read_to_string(&path) {
        Ok(text) => Ok(text),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(String::new()),
        Err(e) => Err(e).with_context(|| format!("horch cannot read {}", quoted(&path))),
    }
}

fn parsed(config_root: &Path, text: &str) -> Result<Switch> {
    let switch: Option<Switch> = horch_marketplace::yaml::from_str(text)
        .with_context(|| format!("{} is not valid", quoted(&file(config_root))))?;
    Ok(switch.unwrap_or_default())
}

fn comments(yaml: &str) -> String {
    yaml.lines().filter_map(comment_of).collect()
}

fn comment_of(line: &str) -> Option<String> {
    let mut quote = None;
    let mut before = ' ';
    for (at, c) in line.char_indices() {
        let starts_a_word = before.is_whitespace() || matches!(before, '[' | '{' | ',' | ':');
        match (quote, c) {
            (None, '#') if before.is_whitespace() => {
                let subject = line[..at]
                    .trim()
                    .trim_start_matches("- ")
                    .trim_end_matches(':');
                let said = line[at + 1..].trim();
                return Some(match subject {
                    "" => format!("# {said}\n"),
                    _ => format!("# {subject}: {said}\n"),
                });
            }
            (None, '"' | '\'') if starts_a_word => quote = Some(c),
            (Some(open), _) if open == c => quote = None,
            _ => {}
        }
        before = c;
    }
    None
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
        let one = switch("off: [rust-format]\ntasks:\n  id-31: [keep-landed-work]\n");
        assert!(one.turns_off("rust-format", None));
        assert!(!one.turns_off("keep-landed-work", None));
        assert!(!one.turns_off("keep-landed-work", Some("id-3")));
        assert!(one.turns_off("keep-landed-work", Some("id-31")));
        assert_eq!(one.tasks_without("keep-landed-work"), ["id-31"]);
        assert!(switch("off: [all]").turns_off("turn-gate", Some("id-1")));
        assert!(switch("tasks: {id-1: [all]}").turns_off("turn-gate", Some("id-1")));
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
        let changed = Switch::change(&root, |switch| {
            switch.turn_off("a", None);
            switch.turn_off("b", None);
            switch.turn_off("a", Some("id-1"));
        });
        let mut read = Switch::read(&root).unwrap();
        assert_eq!(read, changed.unwrap().switch);
        read.turn_on("a", None);
        assert!(!read.turns_off("a", None) && read.turns_off("a", Some("id-1")));
        read.turn_on(ALL, Some("id-1"));
        assert!(!read.turns_off("a", Some("id-1")) && read.turns_off("b", None));
        read.turn_on(ALL, None);
        assert_eq!(read, Switch::default());
    }
}
