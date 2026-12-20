use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::Path;

use anyhow::{Context, Result};
use serde::Serialize;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Channel {
    Native,
    Prompt,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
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

pub fn append(state_root: &Path, injection: &Injection) -> Result<()> {
    let dir = state_root.join("langrules");
    fs::create_dir_all(&dir).with_context(|| format!("creating {}", dir.display()))?;
    let path = dir.join("injected.jsonl");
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
}
