use std::fs::{self, OpenOptions};
use std::io::{ErrorKind, Write};
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Channel {
    Native,
    Prompt,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Injection {
    pub at: String,
    pub project: String,
    pub run: Option<String>,
    pub task: Option<String>,
    pub worker: String,
    pub channel: Channel,
    pub rules: Vec<String>,
    pub dropped: Vec<String>,
}

#[derive(Serialize)]
struct Line<'a> {
    v: u64,
    #[serde(flatten)]
    injection: &'a Injection,
}

impl Channel {
    pub fn as_str(self) -> &'static str {
        match self {
            Channel::Native => "native",
            Channel::Prompt => "prompt",
        }
    }
}

fn log_path(state_root: &Path) -> PathBuf {
    state_root.join("langrules").join("injected.jsonl")
}

pub fn last(state_root: &Path, project: &str, id: &str) -> Result<Option<Injection>> {
    let path = log_path(state_root);
    let text = match fs::read_to_string(&path) {
        Ok(text) => text,
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e).with_context(|| format!("reading {}", path.display())),
    };
    Ok(text
        .lines()
        .filter_map(|line| serde_json::from_str::<Injection>(line).ok())
        .filter(|i| i.project == project && i.rules.iter().any(|r| r == id))
        .last())
}

pub fn append(state_root: &Path, injection: &Injection) -> Result<()> {
    let path = log_path(state_root);
    let dir = path.parent().unwrap_or(state_root);
    fs::create_dir_all(dir).with_context(|| format!("creating {}", dir.display()))?;
    let text = serde_json::to_string(&Line { v: 1, injection })? + "\n";
    let mut file = OpenOptions::new()
        .create(true)
        .append(true)
        .open(&path)
        .with_context(|| format!("opening {}", path.display()))?;
    file.write_all(text.as_bytes())
        .with_context(|| format!("writing {}", path.display()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn injection(task: Option<&str>) -> Injection {
        Injection {
            at: "2026-12-20T10:00:00Z".into(),
            project: "/p".into(),
            run: task.map(|_| "run-a".to_string()),
            task: task.map(str::to_string),
            worker: "rust-developer".into(),
            channel: Channel::Prompt,
            rules: vec!["rust-a".into()],
            dropped: vec!["rust-b".into()],
        }
    }

    #[test]
    fn append_writes_one_line_per_injection_with_the_fields_of_the_design() {
        let state = tempfile::tempdir().unwrap();
        append(state.path(), &injection(Some("T-3"))).unwrap();
        append(state.path(), &injection(None)).unwrap();
        let text = std::fs::read_to_string(state.path().join("langrules/injected.jsonl")).unwrap();
        let lines: Vec<serde_json::Value> = text
            .lines()
            .map(|l| serde_json::from_str(l).unwrap())
            .collect();
        assert_eq!(
            lines[0],
            serde_json::json!({"v":1,"at":"2026-12-20T10:00:00Z","project":"/p","run":"run-a","task":"T-3","worker":"rust-developer","channel":"prompt","rules":["rust-a"],"dropped":["rust-b"]})
        );
        assert_eq!(lines[1]["run"], serde_json::Value::Null);
        assert_eq!(lines[1]["task"], serde_json::Value::Null);
        assert_eq!(lines.len(), 2);
    }

    #[test]
    fn last_gives_the_newest_line_of_the_project() {
        let state = tempfile::tempdir().unwrap();
        assert_eq!(last(state.path(), "/p", "rust-a").unwrap(), None);
        let older = injection(Some("T-1"));
        let newer = Injection {
            at: "2026-12-21T10:00:00Z".into(),
            channel: Channel::Native,
            ..injection(Some("T-2"))
        };
        let other_project = Injection {
            at: "2026-12-22T10:00:00Z".into(),
            project: "/q".into(),
            ..injection(None)
        };
        let other_rule = Injection {
            at: "2026-12-23T10:00:00Z".into(),
            rules: vec!["rust-c".into()],
            ..injection(None)
        };
        append(state.path(), &older).unwrap();
        append(state.path(), &newer).unwrap();
        append(state.path(), &other_project).unwrap();
        append(state.path(), &other_rule).unwrap();
        let log = state.path().join("langrules/injected.jsonl");
        let mut file = OpenOptions::new().append(true).open(&log).unwrap();
        file.write_all(b"not json\n").unwrap();
        assert_eq!(last(state.path(), "/p", "rust-a").unwrap(), Some(newer));
        assert_eq!(last(state.path(), "/p", "rust-z").unwrap(), None);
    }
}
