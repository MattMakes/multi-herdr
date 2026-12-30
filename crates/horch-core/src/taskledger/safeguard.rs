use std::fs::File;
use std::io::{ErrorKind, Read, Seek, SeekFrom};
use std::path::Path;

use anyhow::Result;
use rusqlite::Connection;
use serde::Deserialize;

use super::model::{HeldReason, OutboxEvent};
use super::outbox::Wake;
use super::tasks::Task;
use super::util;
use super::workers::{self, Worker};
use crate::fsx;

pub const REASON: &str = "safeguard stop: the operator decides";

const RETRY_STARTS_WITHIN_S: i64 = 120;

const TAIL_BYTES: u64 = 1024 * 1024;

pub(super) fn stopped_the_holder_of(conn: &Connection, task: &Task) -> Result<bool> {
    let Some(holder) = &task.current_worker_id else {
        return Ok(false);
    };
    Ok(is_stopped(&workers::get(conn, holder)?))
}

pub(super) fn is_left_stopped(w: &Worker, now: &str) -> bool {
    quiet_seconds(w, now).is_some_and(|quiet| quiet >= RETRY_STARTS_WITHIN_S) && is_stopped(w)
}

pub(super) fn held_question(task: &Task) -> Option<Wake> {
    let held = task.held_reason.as_deref()?;
    if held.strip_prefix(HeldReason::OPERATOR_PREFIX) != Some(REASON) {
        return None;
    }
    let text = format!("[horch] {}", question(&task.short()));
    let subject = format!("safeguard:{}", task.task_id);
    Some(Wake::new(OutboxEvent::Held, subject, text).on_board(task.attempts.to_string()))
}

pub fn question(task: &str) -> String {
    format!(
        "QUESTION: {task} is held: {REASON}. A safeguard of the model stopped its worker, and horch starts no other worker for it. \
         Ask the operator. Before the answer: no 2nd attempt, no fallback, no other model. \
         When the operator says go on: horch ledger requeue {task} \"<reason>\". When not: horch ledger cancel {task} \"<reason>\"."
    )
}

fn quiet_seconds(w: &Worker, now: &str) -> Option<i64> {
    let written = std::fs::metadata(w.transcript_path.as_deref()?)
        .ok()?
        .modified()
        .ok()?;
    util::seconds_between(&crate::clock::stamp(written.into()), now)
}

fn is_stopped(w: &Worker) -> bool {
    let Some(path) = w.transcript_path.as_deref().map(Path::new) else {
        return false;
    };
    match tail(path) {
        Ok(tail) => ends_at_a_stop(&tail),
        Err(e) if e.kind() == ErrorKind::NotFound => false,
        Err(e) => {
            let warning = format!(
                "horch ledger: the transcript {} was not read, so horch does not know if a safeguard stopped {}: {e}",
                path.display(),
                w.label()
            );
            fsx::warn_once_per_file(path, &warning);
            false
        }
    }
}

fn tail(path: &Path) -> std::io::Result<Vec<u8>> {
    let mut file = File::open(path)?;
    let start = file.metadata()?.len().saturating_sub(TAIL_BYTES);
    file.seek(SeekFrom::Start(start))?;
    let mut tail = Vec::new();
    file.take(TAIL_BYTES).read_to_end(&mut tail)?;
    Ok(tail)
}

fn ends_at_a_stop(tail: &[u8]) -> bool {
    tail.rsplit(|byte| *byte == b'\n')
        .filter_map(|line| serde_json::from_slice::<Entry>(line).ok())
        .find_map(|entry| entry.is_stop())
        .unwrap_or(false)
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Entry {
    r#type: String,
    #[serde(default)]
    is_sidechain: bool,
    #[serde(default)]
    refusal_retry: bool,
    message: Option<Message>,
    payload: Option<CodexEvent>,
}

#[derive(Deserialize)]
struct Message {
    stop_reason: Option<String>,
}

#[derive(Deserialize)]
struct CodexEvent {
    r#type: Option<String>,
    error: Option<CodexError>,
}

#[derive(Deserialize)]
struct CodexError {
    codex_error_info: Option<serde_json::Value>,
}

impl CodexEvent {
    fn is_stop(&self) -> Option<bool> {
        match self.r#type.as_deref()? {
            "task_started" => Some(false),
            "task_complete" => {
                let info = self
                    .error
                    .as_ref()
                    .and_then(|e| e.codex_error_info.as_ref());
                Some(info.is_some_and(|info| info == "cyber_policy"))
            }
            _ => None,
        }
    }
}

impl Entry {
    fn is_stop(&self) -> Option<bool> {
        if self.is_sidechain {
            return None;
        }
        match self.r#type.as_str() {
            "assistant" => {
                let reason = self.message.as_ref()?.stop_reason.as_deref();
                Some(reason == Some("refusal"))
            }
            "user" if self.refusal_retry => Some(true),
            "event_msg" => self.payload.as_ref()?.is_stop(),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const STOP: &str = r#"{"type":"assistant","message":{"stop_reason":"refusal"}}"#;

    #[test]
    fn a_stop_is_found_behind_a_line_that_the_read_cut_in_2() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("t.jsonl");
        let long = "x".repeat(TAIL_BYTES as usize);
        std::fs::write(&path, format!("{{\"type\":\"{long}\"}}\n{STOP}\n")).unwrap();
        let tail = tail(&path).unwrap();
        assert_eq!(tail.len() as u64, TAIL_BYTES);
        assert!(ends_at_a_stop(&tail));
    }

    #[test]
    fn a_turn_that_is_not_complete_yet_ends_the_stop() {
        let next = r#"{"type":"assistant","message":{"stop_reason":null}}"#;
        assert!(!ends_at_a_stop(format!("{STOP}\n{next}\n").as_bytes()));
    }

    #[test]
    fn a_message_that_was_typed_after_the_stop_is_no_turn_of_the_agent() {
        let typed = r#"{"type":"user","message":{"role":"user","content":"status?"}}"#;
        assert!(ends_at_a_stop(format!("{STOP}\n{typed}\n").as_bytes()));
    }
}
