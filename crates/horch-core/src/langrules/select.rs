use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet};

use super::glob;
use super::rule::{Level, Rule, State};

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Scope {
    pub paths: Vec<String>,
}

pub const MAX_WORKSPACE_PATHS: usize = 20_000;

const HEADER: &str = "== Language rules ==\nThese rules are from the rule store. The project's AGENTS.md and linters win over them.\nAfter a compaction, run: horch rules brief\n";

impl Scope {
    pub fn of_task(own: &[String], tracked: &[String]) -> Scope {
        let mut paths: BTreeSet<String> = own.iter().cloned().collect();
        for folder in own {
            let prefix = format!("{}/", folder.trim_end_matches('/'));
            paths.extend(tracked.iter().filter(|t| t.starts_with(&prefix)).cloned());
        }
        Scope {
            paths: paths.into_iter().collect(),
        }
    }

    pub fn of_workspace(tracked: &[String]) -> Scope {
        Scope {
            paths: tracked.iter().take(MAX_WORKSPACE_PATHS).cloned().collect(),
        }
    }

    pub fn of_files(files: &[String]) -> Scope {
        Scope {
            paths: files.to_vec(),
        }
    }

    fn touches(&self, rule: &Rule) -> bool {
        rule.paths
            .iter()
            .any(|pattern| self.paths.iter().any(|path| glob::matches(pattern, path)))
    }
}

#[derive(Debug, Default)]
pub struct Selection<'a> {
    pub chosen: Vec<&'a Rule>,
    pub dropped: Vec<String>,
}

pub fn select<'a>(
    rules: &'a [Rule],
    needed: &BTreeMap<String, usize>,
    scope: &Scope,
    max_bytes: Option<usize>,
) -> Selection<'a> {
    let shadowing: BTreeSet<&str> = rules
        .iter()
        .filter(|r| r.level == Level::Project && r.state != State::Proposed)
        .map(|r| r.id.as_str())
        .collect();
    let mut ordered: Vec<&Rule> = rules
        .iter()
        .filter(|r| r.state == State::Active && scope.touches(r))
        .filter(|r| r.level == Level::Project || !shadowing.contains(r.id.as_str()))
        .collect();
    let count = |r: &Rule| needed.get(&r.id).copied().unwrap_or(0);
    ordered.sort_by(|a, b| {
        (a.level, Reverse(count(a)), &a.id).cmp(&(b.level, Reverse(count(b)), &b.id))
    });
    match max_bytes {
        None => Selection {
            chosen: ordered,
            dropped: Vec::new(),
        },
        Some(max) => fit(ordered, max),
    }
}

pub fn render(selection: &Selection<'_>) -> String {
    if selection.chosen.is_empty() {
        return String::new();
    }
    let mut text = HEADER.to_string();
    for rule in &selection.chosen {
        text.push_str(&format!("\n### {} [{}]\n", rule.title, rule.id));
        if !rule.body.is_empty() {
            text.push_str(&format!("{}\n", rule.body));
        }
    }
    if !selection.dropped.is_empty() {
        text.push_str(&format!(
            "\nNot shown (size limit): {}. Read one with: horch rules show <id>\n",
            selection.dropped.join(", ")
        ));
    }
    text
}

fn fit(ordered: Vec<&Rule>, max_bytes: usize) -> Selection<'_> {
    let split = |kept: usize| Selection {
        chosen: ordered[..kept].to_vec(),
        dropped: ordered[kept..].iter().map(|r| r.id.clone()).collect(),
    };
    let kept = (1..=ordered.len())
        .take_while(|&kept| render(&split(kept)).len() <= max_bytes)
        .last()
        .unwrap_or(0);
    split(kept)
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::*;
    use crate::langrules::rule::{parse, Level};

    fn rule(id: &str, level: Level, state: &str, body: &str) -> Rule {
        let text = format!(
            "---\nhorch-rule: 1\nid: {id}\nlanguage: rust\npaths: [\"**/*.rs\"]\nstate: {state}\n---\n# Rule {id}.\n\n{body}\n"
        );
        parse(id, level, Path::new(&format!("{id}.md")), &text).unwrap()
    }

    fn ids(selection: &Selection<'_>) -> Vec<(String, Level)> {
        selection
            .chosen
            .iter()
            .map(|r| (r.id.clone(), r.level))
            .collect()
    }

    fn rust_files() -> Scope {
        Scope::of_files(&["src/a.rs".to_string()])
    }

    #[test]
    fn a_project_rule_shadows_a_user_rule_with_the_same_id() {
        let rules = [
            rule("rust-a", Level::Project, "active", "project text"),
            rule("rust-a", Level::User, "active", "user text"),
            rule("rust-b", Level::User, "active", ""),
        ];
        let selection = select(&rules, &BTreeMap::new(), &rust_files(), None);
        assert_eq!(
            ids(&selection),
            [
                ("rust-a".to_string(), Level::Project),
                ("rust-b".to_string(), Level::User)
            ]
        );
    }

    #[test]
    fn a_task_with_no_own_path_selects_no_rule() {
        let rules = [rule("rust-a", Level::User, "active", "")];
        let scope = Scope::of_task(&[], &["src/a.rs".to_string()]);
        assert!(scope.paths.is_empty());
        let selection = select(&rules, &BTreeMap::new(), &scope, None);
        assert!(selection.chosen.is_empty());
        assert_eq!(render(&selection), "");
    }

    #[test]
    fn an_archived_rule_is_not_selected() {
        let rules = [
            rule("rust-a", Level::User, "archived", ""),
            rule("rust-b", Level::User, "active", ""),
        ];
        let selection = select(&rules, &BTreeMap::new(), &rust_files(), None);
        assert_eq!(ids(&selection), [("rust-b".to_string(), Level::User)]);
    }

    #[test]
    fn a_rule_whose_paths_match_no_scope_path_is_not_selected() {
        let rules = [rule("rust-a", Level::User, "active", "")];
        let scope = Scope::of_files(&["web/a.ts".to_string()]);
        assert!(select(&rules, &BTreeMap::new(), &scope, None)
            .chosen
            .is_empty());
    }

    #[test]
    fn rules_over_the_limit_are_dropped_in_order_and_named() {
        let long = "x".repeat(300);
        let rules = [
            rule("rust-a", Level::User, "active", &long),
            rule("rust-b", Level::User, "active", &long),
            rule("rust-c", Level::User, "active", &long),
            rule("rust-d", Level::Project, "active", &long),
        ];
        let needed = BTreeMap::from([("rust-c".to_string(), 4), ("rust-b".to_string(), 1)]);
        let all = select(&rules, &needed, &rust_files(), None);
        let order: Vec<&str> = all.chosen.iter().map(|r| r.id.as_str()).collect();
        assert_eq!(order, ["rust-d", "rust-c", "rust-b", "rust-a"]);
        let limited = select(&rules, &needed, &rust_files(), Some(900));
        let kept: Vec<&str> = limited.chosen.iter().map(|r| r.id.as_str()).collect();
        assert_eq!(kept, ["rust-d", "rust-c"]);
        assert_eq!(limited.dropped, ["rust-b", "rust-a"]);
        let text = render(&limited);
        assert!(text.len() <= 900, "{} bytes", text.len());
        assert!(text.starts_with("== Language rules ==\nThese rules are from the rule store. The project's AGENTS.md and linters win over them.\nAfter a compaction, run: horch rules brief\n\n### Rule rust-d. [rust-d]\nxxx"));
        assert!(
            text.ends_with(
                "\nNot shown (size limit): rust-b, rust-a. Read one with: horch rules show <id>\n"
            ),
            "{text}"
        );
    }

    #[test]
    fn of_task_adds_the_tracked_files_below_an_own_folder() {
        let tracked: Vec<String> = [
            "crates/a/src/x.rs",
            "crates/a/src/y/z.rs",
            "crates/ab/q.rs",
            "README.md",
        ]
        .iter()
        .map(|s| s.to_string())
        .collect();
        let own = [
            "crates/a/src/".to_string(),
            "README.md".to_string(),
            "new/file.rs".to_string(),
        ];
        let scope = Scope::of_task(&own, &tracked);
        assert_eq!(
            scope.paths,
            [
                "README.md",
                "crates/a/src/",
                "crates/a/src/x.rs",
                "crates/a/src/y/z.rs",
                "new/file.rs"
            ]
        );
    }

    #[test]
    fn of_workspace_keeps_at_most_20000_paths() {
        let tracked: Vec<String> = (0..20_005).map(|n| format!("f{n}.rs")).collect();
        assert_eq!(Scope::of_workspace(&tracked).paths.len(), 20_000);
    }
}
