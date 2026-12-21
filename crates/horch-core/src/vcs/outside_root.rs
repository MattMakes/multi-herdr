use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use crate::digest::sha256_bytes;

pub const KEY_LEN: usize = 8;

const SUFFIX: &str = "-worktrees";

const HEX: &str = "0123456789abcdef";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PaneRoots {
    pub own: PathBuf,
    pub group: Option<PathBuf>,
}

impl From<PathBuf> for PaneRoots {
    fn from(own: PathBuf) -> PaneRoots {
        PaneRoots { own, group: None }
    }
}

impl PaneRoots {
    pub fn folders(&self) -> Vec<PathBuf> {
        let own = std::iter::once(&self.own);
        own.chain(&self.group).cloned().collect()
    }
}

pub fn of_group(state_root: &Path, run_id: &str, group: &str) -> Option<PathBuf> {
    of_record(state_root, &format!("group {run_id} {group}"))
}

pub fn of_record(state_root: &Path, record_id: &str) -> Option<PathBuf> {
    let mut top = state_root.file_name()?.to_os_string();
    top.push(SUFFIX);
    let key = &sha256_bytes(record_id.as_bytes()).hex()[..KEY_LEN];
    Some(state_root.with_file_name(top).join(key))
}

pub fn name(path: &Path) -> Option<String> {
    let name = path.file_name()?.to_str()?;
    let root = path.parent()?;
    let key = root.file_name()?.to_str()?;
    let top = root.parent()?.file_name()?.to_str()?;
    let is_key = key.len() == KEY_LEN && key.chars().all(|c| HEX.contains(c));
    (is_key && top.ends_with(SUFFIX)).then(|| format!("{key}/{name}"))
}

pub fn other_keys(keys: &[&str]) -> Vec<String> {
    let mut open: BTreeMap<&str, String> = BTreeMap::new();
    for key in keys {
        for (at, digit) in key.char_indices() {
            open.entry(&key[..at]).or_default().push(digit);
        }
    }
    open.iter()
        .map(|(head, digits)| format!("{head}[{}]*", HEX.replace(|c| digits.contains(c), "")))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_record_has_its_own_root_next_to_the_state_root() {
        let state = Path::new("/home/me/state/horch");

        let a = of_record(state, "record-a").unwrap();
        let b = of_record(state, "record-b").unwrap();

        assert_eq!(
            a.parent(),
            Some(Path::new("/home/me/state/horch-worktrees"))
        );
        assert_eq!(of_record(state, "record-a"), Some(a.clone()));
        assert_ne!(a, b);
        let key = a.file_name().unwrap().to_str().unwrap();
        assert_eq!(key.len(), KEY_LEN);
        assert!(key
            .chars()
            .all(|c| c.is_ascii_digit() || ('a'..='f').contains(&c)));
    }

    #[test]
    fn a_worktree_of_a_root_has_a_name_with_the_key_and_no_other_path_has() {
        let root = of_record(Path::new("/s/horch"), "r").unwrap();
        let key = root.file_name().unwrap().to_str().unwrap().to_string();

        assert_eq!(name(&root.join("T1-x")), Some(format!("{key}/T1-x")));
        assert_eq!(name(&root), None);
        assert_eq!(name(&root.join("T1-x/src")), None);
        assert_eq!(name(Path::new("/repo/.worktrees/T1-x")), None);
        assert_eq!(name(Path::new("/s/horch-worktrees/notakeyx/T1-x")), None);
        assert_eq!(name(Path::new("/s/horch-worktrees/ABCDEF01/T1-x")), None);
        assert_eq!(name(Path::new("/s/checkouts/abcdef01/T1-x")), None);
    }

    fn matches(pattern: &str, key: &str) -> bool {
        let (head, rest) = pattern.split_once('[').unwrap();
        let (class, tail) = rest.split_once(']').unwrap();
        assert_eq!(tail, "*");
        key.strip_prefix(head)
            .and_then(|k| k.chars().next())
            .is_some_and(|c| class.contains(c))
    }

    #[test]
    fn the_other_keys_are_each_key_that_differs_in_1_digit_or_more() {
        let patterns = other_keys(&["f4d29c3e"]);

        assert_eq!(patterns.len(), KEY_LEN);
        assert!(!patterns.iter().any(|p| matches(p, "f4d29c3e")));
        for other in ["a1d29c3e", "f4d29c3a", "04d29c3e", "f4d2903e", "00000000"] {
            assert!(patterns.iter().any(|p| matches(p, other)), "{other}");
        }
    }

    #[test]
    fn the_other_keys_of_2_roots_leave_both_roots_open_and_no_third() {
        for mine in [["f4d29c3e", "f4a00000"], ["f4d29c3e", "01234567"]] {
            let patterns = other_keys(&mine);

            for key in mine {
                assert!(!patterns.iter().any(|p| matches(p, key)), "{key}");
            }
            for other in ["f4d29c3a", "f4a00001", "f5a00000", "0123456f", "99999999"] {
                assert!(patterns.iter().any(|p| matches(p, other)), "{other}");
            }
        }
    }

    #[test]
    fn each_group_of_a_run_has_its_own_root() {
        let state = Path::new("/s/horch");
        let root = of_group(state, "run-1", "pair").unwrap();

        assert_eq!(root.parent(), Some(Path::new("/s/horch-worktrees")));
        assert_eq!(of_group(state, "run-1", "pair"), Some(root.clone()));
        assert_ne!(of_group(state, "run-1", "other"), Some(root.clone()));
        assert_ne!(of_group(state, "run-2", "pair"), Some(root));
    }
}
