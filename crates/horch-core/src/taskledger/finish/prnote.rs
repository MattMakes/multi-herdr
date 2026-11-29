use std::path::{Path, PathBuf};

use anyhow::{bail, Context, Result};
use rusqlite::Connection;
use serde::{Deserialize, Serialize};

use super::{held_task, task_dir};
use crate::taskledger::model::{Actor, EventKind};
use crate::taskledger::store::Store;
use crate::taskledger::tasks::Task;
use crate::taskledger::util::{self, About};
use crate::taskledger::workers::Worker;

const PRIVATE_PATHS: [&str; 2] = ["/Users/", "/home/"];
const TITLE_MAX: usize = 200;

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct PrNote {
    pub changes: String,
    pub why: String,
    pub gotchas: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PrText {
    Note(PrNote),
    NoSection(String),
}

impl PrNote {
    fn parse(text: &str) -> Result<PrNote> {
        let mut texts = [const { String::new() }; 3];
        let mut part: Option<usize> = None;
        for line in text.lines() {
            if let Some(i) = heading(line) {
                part = Some(i);
            } else if let Some(i) = part {
                texts[i].push_str(line);
                texts[i].push('\n');
            } else if !line.trim().is_empty() {
                bail!("the PR note has text before its 1st part: {line}");
            }
        }
        let [changes, why, gotchas] = texts.map(|t| t.trim().to_string());
        Ok(PrNote {
            changes,
            why,
            gotchas,
        })
    }

    fn parts(&self) -> [(&'static str, &str); 3] {
        let texts = [&self.changes, &self.why, &self.gotchas];
        std::array::from_fn(|i| (PARTS[i], texts[i].as_str()))
    }

    pub fn has_no_gotcha(&self) -> bool {
        self.gotchas
            .trim_end_matches('.')
            .eq_ignore_ascii_case("none")
    }

    pub fn markdown(&self, level: &str) -> String {
        self.parts()
            .map(|(name, text)| format!("{level} {name}\n\n{text}"))
            .join("\n\n")
    }

    pub fn check(&self, conn: &Connection, worker: &Worker) -> Result<()> {
        let labels = worker_labels(conn, worker)?;
        for (name, text) in self.parts() {
            if text.is_empty() {
                bail!("the part {name} of the PR note is empty; write \"none\" only under Gotchas");
            }
            if let Some(bad) = private_text(text, &labels) {
                bail!("the part {name} of the PR note holds {bad}; remove it");
            }
        }
        Ok(())
    }
}

const PARTS: [&str; 3] = ["What changes", "Why", "Gotchas"];

fn heading(line: &str) -> Option<usize> {
    let name = line.strip_prefix('#')?.trim_start_matches('#').trim();
    PARTS.iter().position(|p| p.eq_ignore_ascii_case(name))
}

fn words(text: &str) -> impl Iterator<Item = &str> {
    text.split(|c: char| !(c.is_ascii_alphanumeric() || c == '-' || c == '_'))
}

fn is_task_id(word: &str) -> bool {
    word.strip_prefix("T-")
        .is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
}

fn private_path(text: &str) -> Option<&'static str> {
    PRIVATE_PATHS.into_iter().find(|p| text.contains(p))
}

fn private_text(text: &str, labels: &[String]) -> Option<String> {
    if let Some(p) = private_path(text) {
        return Some(format!("a path under {p}"));
    }
    if text.contains("<!--") {
        return Some("an HTML comment (<!--)".into());
    }
    words(text)
        .find(|w| is_task_id(w) || labels.iter().any(|l| l == w))
        .map(|w| format!("the task id or worker name {w}"))
}

fn worker_labels(conn: &Connection, worker: &Worker) -> Result<Vec<String>> {
    let mut stmt = conn
        .prepare("SELECT DISTINCT role FROM workers WHERE run_id = ?1 AND role GLOB '*-*[0-9]'")?;
    let mut labels = stmt
        .query_map([&worker.run_id], |r| r.get::<_, String>(0))?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    labels.push(worker.label().to_string());
    Ok(labels)
}

pub fn public_title(title: &str) -> String {
    let line = title.lines().next().unwrap_or_default();
    let kept: Vec<&str> = line
        .split_whitespace()
        .filter(|w| private_path(w).is_none() && !words(w).any(is_task_id))
        .collect();
    kept.join(" ").chars().take(TITLE_MAX).collect()
}

fn note_path(evidence_root: &Path, task_id: &str) -> PathBuf {
    task_dir(evidence_root, task_id).join("pr-note.json")
}

pub fn load(evidence_root: &Path, task_id: &str) -> Result<Option<PrText>> {
    let path = note_path(evidence_root, task_id);
    if !path.exists() {
        return Ok(None);
    }
    let bytes = std::fs::read(&path)?;
    let text = serde_json::from_slice(&bytes)
        .with_context(|| format!("reading {}; run horch ledger pr-note again", path.display()))?;
    Ok(Some(text))
}

fn save(
    store: &Store,
    evidence_root: &Path,
    (worker, task): (&Worker, &Task),
    text: &PrText,
    event: &str,
) -> Result<()> {
    let path = note_path(evidence_root, &task.task_id);
    std::fs::create_dir_all(task_dir(evidence_root, &task.task_id))?;
    std::fs::write(&path, serde_json::to_vec_pretty(text)?)?;
    util::event(
        store.conn(),
        &About {
            run: Some(&task.run_id),
            task: Some(&task.task_id),
            worker: Some(&worker.worker_id),
        },
        Actor::Worker,
        EventKind::Note,
        &format!("{} {event}", task.short()),
    )
}

pub fn set_note(store: &Store, evidence_root: &Path, worker_id: &str, text: &str) -> Result<Task> {
    let (worker, task) = held_task(store.conn(), worker_id)?;
    let note = PrNote::parse(text)?;
    note.check(store.conn(), &worker)?;
    let text = PrText::Note(note);
    save(
        store,
        evidence_root,
        (&worker, &task),
        &text,
        "has a PR note.",
    )?;
    Ok(task)
}

pub fn set_no_section(
    store: &Store,
    evidence_root: &Path,
    worker_id: &str,
    reason: &str,
) -> Result<Task> {
    let (worker, task) = held_task(store.conn(), worker_id)?;
    let reason = reason.trim();
    if reason.is_empty() {
        bail!("give a reason: horch ledger pr-note --no-section \"<reason>\"");
    }
    save(
        store,
        evidence_root,
        (&worker, &task),
        &PrText::NoSection(reason.to_string()),
        &format!("has no PR section: {reason}"),
    )?;
    Ok(task)
}
