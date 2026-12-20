use std::fs::{self, OpenOptions};
use std::io::{ErrorKind, Write};
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};

const FORMAT: u64 = 1;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Event {
    pub at: String,
    #[serde(default)]
    pub run: Option<String>,
    #[serde(flatten)]
    pub kind: EventKind,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "event", rename_all = "lowercase")]
pub enum EventKind {
    Created {
        from: String,
        #[serde(default)]
        candidates: Vec<String>,
        #[serde(default)]
        lanes: Vec<String>,
        text_sha: String,
    },
    State {
        to: String,
        by: String,
        #[serde(default)]
        reason: Option<String>,
    },
    Declined {
        text_sha: String,
        #[serde(default)]
        reason: Option<String>,
    },
    Reworded {
        text_sha: String,
        by: String,
    },
    Found {
        injected: bool,
        #[serde(default)]
        files: Vec<String>,
        #[serde(default)]
        candidates: Vec<String>,
        by: String,
    },
    Clean {
        injected: bool,
        matched_files: usize,
        by: String,
    },
    Unmeasured {
        reason: String,
    },
}

#[derive(Serialize)]
struct Line<'a> {
    v: u64,
    #[serde(flatten)]
    event: &'a Event,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Read {
    pub events: Vec<Event>,
    pub skipped: usize,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct Summary {
    pub found: usize,
    pub found_injected: usize,
    pub clean: usize,
    pub unmeasured: usize,
    pub last_event_at: Option<String>,
}

pub fn file(store_root: &Path, id: &str) -> PathBuf {
    store_root.join("evidence").join(format!("{id}.jsonl"))
}

pub fn read(store_root: &Path, id: &str) -> Result<Read> {
    let path = file(store_root, id);
    let text = match fs::read_to_string(&path) {
        Ok(text) => text,
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(Read::default()),
        Err(e) => return Err(e).with_context(|| format!("reading {}", path.display())),
    };
    let mut read = Read::default();
    for line in text.lines().filter(|l| !l.trim().is_empty()) {
        match parse_line(line) {
            Some(event) => read.events.push(event),
            None => read.skipped += 1,
        }
    }
    Ok(read)
}

pub fn append(store_root: &Path, id: &str, event: &Event) -> Result<()> {
    let path = file(store_root, id);
    let folder = store_root.join("evidence");
    fs::create_dir_all(&folder).with_context(|| format!("creating {}", folder.display()))?;
    let mut line = serde_json::to_string(&Line { v: FORMAT, event })?;
    line.push('\n');
    let mut out = OpenOptions::new()
        .create(true)
        .append(true)
        .open(&path)
        .with_context(|| format!("opening {}", path.display()))?;
    out.write_all(line.as_bytes())
        .with_context(|| format!("writing {}", path.display()))
}

pub fn summary(events: &[Event]) -> Summary {
    let mut summary = Summary {
        last_event_at: events.last().map(|e| e.at.clone()),
        ..Summary::default()
    };
    for event in events {
        match event.kind {
            EventKind::Found { injected, .. } => {
                summary.found += 1;
                summary.found_injected += usize::from(injected);
            }
            EventKind::Clean { .. } => summary.clean += 1,
            EventKind::Unmeasured { .. } => summary.unmeasured += 1,
            _ => {}
        }
    }
    summary
}

fn parse_line(line: &str) -> Option<Event> {
    let value: serde_json::Value = serde_json::from_str(line).ok()?;
    let format = value.get("v").and_then(serde_json::Value::as_u64)?;
    if format > FORMAT {
        return None;
    }
    serde_json::from_value(value).ok()
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;

    const EVERY_KIND: &str = r#"{"v":1,"at":"2026-12-01T00:00:00Z","event":"created","run":null,"from":"retro","candidates":["c1"],"lanes":["S"],"text_sha":"aa"}
{"v":1,"at":"2026-12-02T00:00:00Z","event":"state","run":"r1","to":"archived","by":"horch","reason":"clean-streak"}
{"v":1,"at":"2026-12-03T00:00:00Z","event":"declined","run":null,"text_sha":"bb","reason":"no"}
{"v":1,"at":"2026-12-04T00:00:00Z","event":"reworded","run":null,"text_sha":"cc","by":"operator"}
{"v":1,"at":"2026-12-05T00:00:00Z","event":"found","run":"r2","injected":true,"files":["a.rs"],"candidates":["c2"],"by":"script"}
{"v":1,"at":"2026-12-06T00:00:00Z","event":"clean","run":"r3","injected":false,"matched_files":3,"by":"script"}
{"v":1,"at":"2026-12-07T00:00:00Z","event":"unmeasured","run":"r4","reason":"lane S unavailable"}
"#;

    fn store_with(id: &str, text: &str) -> tempfile::TempDir {
        let root = tempfile::tempdir().unwrap();
        fs::create_dir_all(root.path().join("evidence")).unwrap();
        fs::write(file(root.path(), id), text).unwrap();
        root
    }

    #[test]
    fn evidence_reads_each_event_kind() {
        let root = store_with("rust-a", EVERY_KIND);
        let read = read(root.path(), "rust-a").unwrap();
        assert_eq!(read.skipped, 0);
        let kinds: Vec<&str> = read
            .events
            .iter()
            .map(|e| match e.kind {
                EventKind::Created { .. } => "created",
                EventKind::State { .. } => "state",
                EventKind::Declined { .. } => "declined",
                EventKind::Reworded { .. } => "reworded",
                EventKind::Found { .. } => "found",
                EventKind::Clean { .. } => "clean",
                EventKind::Unmeasured { .. } => "unmeasured",
            })
            .collect();
        assert_eq!(
            kinds,
            [
                "created",
                "state",
                "declined",
                "reworded",
                "found",
                "clean",
                "unmeasured"
            ]
        );
        assert_eq!(read.events[1].run.as_deref(), Some("r1"));
        assert_eq!(
            read.events[5].kind,
            EventKind::Clean {
                injected: false,
                matched_files: 3,
                by: "script".into()
            }
        );
    }

    #[test]
    fn append_then_read_gives_the_same_events() {
        let source = store_with("rust-a", EVERY_KIND);
        let events = read(source.path(), "rust-a").unwrap().events;
        let root = tempfile::tempdir().unwrap();
        for event in &events {
            append(root.path(), "rust-a", event).unwrap();
        }
        let again = read(root.path(), "rust-a").unwrap();
        assert_eq!(again.skipped, 0);
        assert_eq!(again.events, events);
        let text = fs::read_to_string(file(root.path(), "rust-a")).unwrap();
        assert_eq!(text.lines().count(), 7);
        assert!(text.lines().all(|l| l.starts_with("{\"v\":1,")), "{text}");
        assert!(text.contains("\"run\":null"), "{text}");
    }

    #[test]
    fn append_keeps_the_older_lines() {
        let old = "{\"v\":1,\"at\":\"2026-12-01T00:00:00Z\",\"event\":\"unmeasured\",\"run\":null,\"reason\":\"x\"}\n";
        let root = store_with("rust-a", old);
        let event = Event {
            at: "2026-12-02T00:00:00Z".into(),
            run: None,
            kind: EventKind::State {
                to: "archived".into(),
                by: "operator".into(),
                reason: None,
            },
        };
        append(root.path(), "rust-a", &event).unwrap();
        let text = fs::read_to_string(file(root.path(), "rust-a")).unwrap();
        assert!(text.starts_with(old), "{text}");
        assert_eq!(read(root.path(), "rust-a").unwrap().events[1], event);
    }

    #[test]
    fn an_absent_evidence_file_gives_no_event() {
        let root = tempfile::tempdir().unwrap();
        assert_eq!(read(root.path(), "rust-a").unwrap(), Read::default());
    }

    #[test]
    fn a_damaged_line_is_skipped_and_counted() {
        let text = concat!(
            "{\"v\":1,\"at\":\"2026-12-01T00:00:00Z\",\"event\":\"unmeasured\",\"run\":null,\"reason\":\"x\"}\n",
            "{\"v\":1,\"at\":\"2026-12-02T00:0\n",
            "{\"v\":2,\"at\":\"2026-12-03T00:00:00Z\",\"event\":\"unmeasured\",\"run\":null,\"reason\":\"x\"}\n",
            "{\"v\":1,\"at\":\"2026-12-04T00:00:00Z\",\"event\":\"retired\",\"run\":null}\n",
        );
        let root = store_with("rust-a", text);
        let read = read(root.path(), "rust-a").unwrap();
        assert_eq!(read.events.len(), 1);
        assert_eq!(read.skipped, 3);
    }

    #[test]
    fn summary_counts_found_and_clean() {
        let root = store_with("rust-a", EVERY_KIND);
        let mut events = read(root.path(), "rust-a").unwrap().events;
        events.push(Event {
            at: "2026-12-08T00:00:00Z".into(),
            run: None,
            kind: EventKind::Found {
                injected: false,
                files: vec![],
                candidates: vec![],
                by: "judgement".into(),
            },
        });
        assert_eq!(
            summary(&events),
            Summary {
                found: 2,
                found_injected: 1,
                clean: 1,
                unmeasured: 1,
                last_event_at: Some("2026-12-08T00:00:00Z".into()),
            }
        );
    }
}
