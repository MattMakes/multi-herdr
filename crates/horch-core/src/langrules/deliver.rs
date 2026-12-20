use std::collections::BTreeMap;
use std::path::Path;

use anyhow::Result;

use super::rule::{Rule, State};
use super::select::{render, select, Scope};
use super::{evidence, store};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Delivered {
    pub text: String,
    pub rules: Vec<String>,
    pub dropped: Vec<String>,
}

pub fn prompt_text(
    user_root: &Path,
    project_root: Option<&Path>,
    scope: &Scope,
) -> Result<Option<Delivered>> {
    let config = store::load_config(user_root, project_root)?;
    let loaded = store::load(user_root, project_root);
    let needed = needed(&loaded.rules, user_root, project_root)?;
    let selection = select(&loaded.rules, &needed, scope, Some(config.prompt_max_bytes));
    if selection.chosen.is_empty() {
        return Ok(None);
    }
    Ok(Some(Delivered {
        text: render(&selection),
        rules: selection.chosen.iter().map(|r| r.id.clone()).collect(),
        dropped: selection.dropped,
    }))
}

pub fn needed(
    rules: &[Rule],
    user_root: &Path,
    project_root: Option<&Path>,
) -> Result<BTreeMap<String, usize>> {
    let mut needed = BTreeMap::new();
    for rule in rules.iter().filter(|r| r.state == State::Active) {
        if needed.contains_key(&rule.id) {
            continue;
        }
        let root = store::store_root(rule.level, user_root, project_root);
        let events = evidence::read(root, &rule.id)?.events;
        needed.insert(rule.id.clone(), evidence::summary(&events).found);
    }
    Ok(needed)
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;

    fn write_rule(root: &Path, id: &str, body: &str) {
        fs::create_dir_all(root).unwrap();
        let text = format!(
            "---\nhorch-rule: 1\nid: {id}\nlanguage: rust\npaths: [\"**/*.rs\"]\nstate: active\n---\n# Rule {id}.\n\n{body}\n"
        );
        fs::write(root.join(format!("{id}.md")), text).unwrap();
    }

    fn found_twice(root: &Path, id: &str) {
        let line = "{\"v\":1,\"at\":\"2026-12-01T00:00:00Z\",\"event\":\"found\",\"run\":null,\"injected\":false,\"by\":\"script\"}\n";
        fs::create_dir_all(root.join("evidence")).unwrap();
        fs::write(
            root.join("evidence").join(format!("{id}.jsonl")),
            line.repeat(2),
        )
        .unwrap();
    }

    fn rust_scope() -> Scope {
        Scope::of_files(&["src/a.rs".to_string()])
    }

    #[test]
    fn prompt_text_is_none_for_an_empty_store() {
        let home = tempfile::tempdir().unwrap();
        let user = home.path().join("user");
        assert_eq!(prompt_text(&user, None, &rust_scope()).unwrap(), None);
    }

    #[test]
    fn prompt_text_names_the_chosen_and_the_dropped_rules() {
        let home = tempfile::tempdir().unwrap();
        let (user, project) = (home.path().join("user"), home.path().join("project"));
        let long = "x".repeat(400);
        write_rule(&user, "rust-a", &long);
        write_rule(&user, "rust-b", &long);
        found_twice(&user, "rust-b");
        write_rule(&project, "rust-c", &long);
        fs::write(project.join("config.yaml"), "prompt_max_bytes: 1100\n").unwrap();
        let delivered = prompt_text(&user, Some(&project), &rust_scope())
            .unwrap()
            .unwrap();
        assert_eq!(delivered.rules, ["rust-c", "rust-b"]);
        assert_eq!(delivered.dropped, ["rust-a"]);
        assert!(delivered.text.contains("[rust-b]"));
        assert!(delivered.text.contains("Not shown (size limit): rust-a."));
    }
}
