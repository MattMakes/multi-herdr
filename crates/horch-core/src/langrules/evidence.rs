use std::collections::BTreeSet;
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
    pub clean_injected_streak: usize,
    pub unmeasured_streak: usize,
    pub found_injected_since_text: usize,
    pub restores: usize,
    pub archived_at: Option<String>,
    pub archived_by: Option<String>,
    pub clean_not_injected_since_archive: usize,
    pub runs: BTreeSet<String>,
    pub last_text_sha: Option<String>,
}

pub const STATE_ACTIVE: &str = "active";
pub const STATE_ARCHIVED: &str = "archived";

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
    let archive = last_archive(events);
    let mut summary = Summary {
        last_event_at: events.last().map(|e| e.at.clone()),
        clean_injected_streak: trailing(events, |k| {
            matches!(k, EventKind::Clean { injected: true, .. })
        }),
        unmeasured_streak: trailing(events, |k| matches!(k, EventKind::Unmeasured { .. })),
        found_injected_since_text: found_injected_since_text(events),
        restores: restores(events),
        archived_at: archive.map(|i| events[i].at.clone()),
        archived_by: archive.and_then(|i| match &events[i].kind {
            EventKind::State { by, .. } => Some(by.clone()),
            _ => None,
        }),
        clean_not_injected_since_archive: archive.map_or(0, |i| {
            trailing(&events[i + 1..], |k| {
                matches!(
                    k,
                    EventKind::Clean {
                        injected: false,
                        ..
                    }
                )
            })
        }),
        last_text_sha: last_text_sha(events),
        ..Summary::default()
    };
    for event in events {
        count(&mut summary, event);
    }
    summary
}

fn count(summary: &mut Summary, event: &Event) {
    match event.kind {
        EventKind::Found { injected, .. } => {
            summary.found += 1;
            summary.found_injected += usize::from(injected);
        }
        EventKind::Clean { .. } => summary.clean += 1,
        EventKind::Unmeasured { .. } => summary.unmeasured += 1,
        _ => return,
    }
    if let Some(run) = &event.run {
        summary.runs.insert(run.clone());
    }
}

fn trailing(events: &[Event], counts: impl Fn(&EventKind) -> bool) -> usize {
    events
        .iter()
        .rev()
        .filter(|e| !matches!(e.kind, EventKind::Declined { .. }))
        .take_while(|e| counts(&e.kind))
        .count()
}

fn found_injected_since_text(events: &[Event]) -> usize {
    events
        .iter()
        .rev()
        .take_while(|e| text_sha_of(&e.kind).is_none())
        .filter(|e| matches!(e.kind, EventKind::Found { injected: true, .. }))
        .count()
}

fn restores(events: &[Event]) -> usize {
    let mut previous: Option<&str> = None;
    let mut restores = 0;
    for event in events {
        if let EventKind::State { to, .. } = &event.kind {
            restores += usize::from(to == STATE_ACTIVE && previous == Some(STATE_ARCHIVED));
            previous = Some(to);
        }
    }
    restores
}

fn last_archive(events: &[Event]) -> Option<usize> {
    let (index, event) = events
        .iter()
        .enumerate()
        .rev()
        .find(|(_, e)| matches!(e.kind, EventKind::State { .. }))?;
    match &event.kind {
        EventKind::State { to, .. } if to == STATE_ARCHIVED => Some(index),
        _ => None,
    }
}

fn last_text_sha(events: &[Event]) -> Option<String> {
    events
        .iter()
        .rev()
        .find_map(|e| text_sha_of(&e.kind))
        .map(str::to_string)
}

fn text_sha_of(kind: &EventKind) -> Option<&str> {
    match kind {
        EventKind::Created { text_sha, .. } | EventKind::Reworded { text_sha, .. } => {
            Some(text_sha)
        }
        _ => None,
    }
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
        let got = summary(&events);
        assert_eq!(
            (got.found, got.found_injected, got.clean, got.unmeasured),
            (2, 1, 1, 1)
        );
        assert_eq!(got.last_event_at.as_deref(), Some("2026-12-08T00:00:00Z"));
    }

    fn at(day: u32, run: Option<&str>, kind: EventKind) -> Event {
        Event {
            at: format!("2026-12-{day:02}T00:00:00Z"),
            run: run.map(str::to_string),
            kind,
        }
    }

    fn created(sha: &str) -> EventKind {
        EventKind::Created {
            from: "operator".into(),
            candidates: vec![],
            lanes: vec![],
            text_sha: sha.into(),
        }
    }

    fn state(to: &str, by: &str) -> EventKind {
        EventKind::State {
            to: to.into(),
            by: by.into(),
            reason: None,
        }
    }

    fn found(injected: bool) -> EventKind {
        EventKind::Found {
            injected,
            files: vec![],
            candidates: vec![],
            by: "script".into(),
        }
    }

    fn clean(injected: bool) -> EventKind {
        EventKind::Clean {
            injected,
            matched_files: 1,
            by: "script".into(),
        }
    }

    fn unmeasured() -> EventKind {
        EventKind::Unmeasured {
            reason: "lane S unavailable".into(),
        }
    }

    fn reworded(sha: &str) -> EventKind {
        EventKind::Reworded {
            text_sha: sha.into(),
            by: "operator".into(),
        }
    }

    fn of(kinds: Vec<EventKind>) -> Vec<Event> {
        kinds
            .into_iter()
            .enumerate()
            .map(|(i, kind)| {
                let run = format!("r{i}");
                at(u32::try_from(i).unwrap() + 1, Some(&run), kind)
            })
            .collect()
    }

    #[test]
    fn clean_injected_streak_counts_the_clean_injected_runs_at_the_end_since_a_reset() {
        let events = of(vec![
            created("a"),
            clean(true),
            found(true),
            clean(true),
            clean(true),
        ]);
        assert_eq!(summary(&events).clean_injected_streak, 2);
        let broken = of(vec![created("a"), clean(true), unmeasured(), clean(true)]);
        assert_eq!(summary(&broken).clean_injected_streak, 1);
        let restored = of(vec![
            clean(true),
            state("archived", "horch"),
            state("active", "horch"),
            clean(true),
        ]);
        assert_eq!(summary(&restored).clean_injected_streak, 1);
        let not_injected = of(vec![clean(true), clean(false)]);
        assert_eq!(summary(&not_injected).clean_injected_streak, 0);
    }

    #[test]
    fn unmeasured_streak_counts_the_unmeasured_runs_at_the_end() {
        let events = of(vec![unmeasured(), clean(true), unmeasured(), unmeasured()]);
        assert_eq!(summary(&events).unmeasured_streak, 2);
        assert_eq!(
            summary(&of(vec![unmeasured(), clean(true)])).unmeasured_streak,
            0
        );
    }

    #[test]
    fn found_injected_since_text_counts_from_the_last_created_or_reworded() {
        let events = of(vec![
            created("a"),
            found(true),
            found(true),
            reworded("b"),
            found(true),
            found(false),
            clean(true),
        ]);
        assert_eq!(summary(&events).found_injected_since_text, 1);
    }

    #[test]
    fn restores_counts_each_active_state_that_follows_an_archive() {
        let events = of(vec![
            created("a"),
            state("active", "operator"),
            state("archived", "horch"),
            state("active", "horch"),
            state("archived", "operator"),
            state("active", "operator"),
        ]);
        assert_eq!(summary(&events).restores, 2);
    }

    #[test]
    fn archived_at_and_by_come_from_the_last_archive_while_archived() {
        let events = of(vec![
            state("archived", "horch"),
            state("active", "horch"),
            state("archived", "operator"),
        ]);
        let got = summary(&events);
        assert_eq!(got.archived_at.as_deref(), Some("2026-12-03T00:00:00Z"));
        assert_eq!(got.archived_by.as_deref(), Some("operator"));
        let active = of(vec![state("archived", "horch"), state("active", "horch")]);
        let got = summary(&active);
        assert_eq!((got.archived_at, got.archived_by), (None, None));
    }

    #[test]
    fn clean_not_injected_since_archive_counts_the_clean_runs_in_a_row_after_the_archive() {
        let events = of(vec![
            clean(false),
            state("archived", "horch"),
            clean(false),
            found(false),
            clean(false),
            clean(false),
        ]);
        assert_eq!(summary(&events).clean_not_injected_since_archive, 2);
        let active = of(vec![
            state("archived", "horch"),
            state("active", "horch"),
            clean(false),
        ]);
        assert_eq!(summary(&active).clean_not_injected_since_archive, 0);
    }

    #[test]
    fn runs_holds_the_slugs_of_found_clean_and_unmeasured_events() {
        let events = vec![
            at(1, Some("r0"), created("a")),
            at(2, Some("r1"), found(true)),
            at(3, Some("r2"), clean(true)),
            at(4, Some("r3"), unmeasured()),
            at(5, Some("r4"), state("archived", "horch")),
            at(6, None, clean(true)),
        ];
        let runs: Vec<String> = summary(&events).runs.into_iter().collect();
        assert_eq!(runs, ["r1", "r2", "r3"]);
    }

    #[test]
    fn last_text_sha_is_the_sha_of_the_last_created_or_reworded() {
        let events = of(vec![created("a"), reworded("b"), found(true)]);
        assert_eq!(summary(&events).last_text_sha.as_deref(), Some("b"));
        assert_eq!(summary(&[]).last_text_sha, None);
    }
}
