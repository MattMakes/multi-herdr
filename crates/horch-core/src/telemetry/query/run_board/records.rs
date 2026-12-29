use crate::clock::civil::{DateTime, Duration, Utc};
use serde::Serialize;

use super::headline::duration_text;
use super::replay::seconds;
use super::types::{Fact, OperatorItem, TaskRow};
use super::waits::{self, Clipped, WaitCause};
use super::{Index, TaskFacts};
use crate::clock;
use crate::taskledger::facts::{Compaction, Event, Question};
use crate::taskledger::model::RunActivityState;
use crate::taskledger::run_state::{needs_operator, RunStateSpan};

const FIRST_PASS_LAG_S: i64 = 900;
const TEXT_CHARS: usize = 480;
const FILES_CAP: usize = 60;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct RecordedWait {
    pub reason: WaitCause,
    pub label: &'static str,
    pub cause: Option<String>,
    pub start: String,
    pub end: Option<String>,
    pub text: String,
}

impl RecordedWait {
    pub(super) fn is_hold(&self) -> bool {
        matches!(self.reason, WaitCause::Hold | WaitCause::Gate)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct DiveQuestion {
    pub from: Option<String>,
    pub asked_at: String,
    pub question: String,
    pub answer: Option<String>,
    pub open: bool,
    pub text: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct DiveConflict {
    pub at: String,
    pub branch: Option<String>,
    pub files: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct DiveCompaction {
    pub at: Option<String>,
    pub role: Option<String>,
    pub outcome: String,
    pub tokens: Option<String>,
}

pub(super) fn cover_the_run(index: &Index<'_>) -> bool {
    covers(index, index.snapshot.run.started_at)
}

pub(super) fn waits_cover_the_run(index: &Index<'_>) -> bool {
    let first = index.snapshot.waits.iter();
    let first = first.filter_map(|w| clock::parse(&w.started_at)).min();
    let limit = index.snapshot.run.started_at + Duration::seconds(FIRST_PASS_LAG_S);
    first.is_some_and(|at| at <= limit)
}

fn covers(index: &Index<'_>, start: DateTime<Utc>) -> bool {
    recorded_since(index).is_some_and(|since| since <= start + Duration::seconds(FIRST_PASS_LAG_S))
}

fn recorded_since(index: &Index<'_>) -> Option<DateTime<Utc>> {
    let messages = index.facts.values().flat_map(|t| &t.messages.rows);
    let waits = index.snapshot.waits.iter().map(|w| w.started_at.as_str());
    waits
        .chain(messages.map(|m| m.at.as_str()))
        .filter_map(clock::parse)
        .chain(waits::states_since(index))
        .filter(|at| *at <= index.at)
        .min()
}

pub(super) fn of_task<T>(
    index: &Index<'_>,
    task: &TaskRow,
    read: fn(&Index<'_>, &TaskRow, &TaskFacts) -> Vec<T>,
    reason: &str,
) -> Fact<Vec<T>> {
    let rows = index
        .facts
        .get(task.task_id.as_str())
        .map(|found| read(index, task, found))
        .unwrap_or_default();
    if rows.is_empty() && !covers(index, task.created_at) {
        return Fact::not_recorded(reason);
    }
    Fact::recorded(rows)
}

pub(super) fn waits(index: &Index<'_>, task: &TaskRow, _: &TaskFacts) -> Vec<RecordedWait> {
    waits::of_task(index, task, index.at)
        .iter()
        .filter_map(recorded_wait)
        .collect()
}

fn recorded_wait(wait: &Clipped<'_>) -> Option<RecordedWait> {
    let reason = WaitCause::of(wait.span)?;
    let ended = wait.span.ended_at.as_deref().and_then(clock::parse);
    let refusal = wait.span.sub_reason.clone();
    Some(RecordedWait {
        reason,
        label: reason.label(),
        cause: wait.span.cause_ref.clone().or(refusal),
        start: clock::stamp(wait.from),
        end: ended.filter(|at| *at == wait.to).map(clock::stamp),
        text: duration_text(seconds(wait.from, wait.to)),
    })
}

pub(super) fn questions(index: &Index<'_>, _: &TaskRow, found: &TaskFacts) -> Vec<DiveQuestion> {
    asked(index, found)
        .map(|(question, event)| {
            let answered = answered_at(index, question);
            let asked_at = clock::parse(&question.asked_at).unwrap_or(index.at);
            let answer = question.answer_event_id.filter(|_| answered.is_some());
            DiveQuestion {
                from: question.from_role.clone(),
                asked_at: question.asked_at.clone(),
                question: capped(&event.text),
                answer: answer
                    .and_then(|id| message(index, id))
                    .map(|e| capped(&e.text)),
                open: answered.is_none(),
                text: duration_text(seconds(asked_at, answered.unwrap_or(index.at))),
            }
        })
        .collect()
}

fn asked<'a>(
    index: &'a Index<'_>,
    found: &'a TaskFacts,
) -> impl Iterator<Item = (&'a Question, &'a Event)> {
    found
        .questions
        .rows
        .iter()
        .filter(|q| happened(index, &q.asked_at))
        .filter_map(|q| {
            let mut messages = found.messages.rows.iter();
            Some((q, messages.find(|m| m.event_id == q.question_event_id)?))
        })
}

fn happened(index: &Index<'_>, at: &str) -> bool {
    clock::parse(at).is_some_and(|at| at <= index.at)
}

fn answered_at(index: &Index<'_>, question: &Question) -> Option<DateTime<Utc>> {
    clock::parse(question.answered_at.as_deref()?).filter(|at| *at <= index.at)
}

fn message<'a>(index: &Index<'a>, event_id: i64) -> Option<&'a Event> {
    let mut messages = index.facts.values().flat_map(|t| &t.messages.rows);
    messages.find(|m| m.event_id == event_id)
}

fn capped(text: &str) -> String {
    text.chars().take(TEXT_CHARS).collect()
}

pub(super) fn conflicts(index: &Index<'_>, _: &TaskRow, found: &TaskFacts) -> Vec<DiveConflict> {
    found
        .conflicts
        .rows
        .iter()
        .filter(|c| happened(index, &c.at))
        .map(|c| DiveConflict {
            at: c.at.clone(),
            branch: c.target_branch.clone(),
            files: c.files.iter().take(FILES_CAP).cloned().collect(),
        })
        .collect()
}

pub(super) fn compactions(
    index: &Index<'_>,
    _: &TaskRow,
    found: &TaskFacts,
) -> Vec<DiveCompaction> {
    let rows = found.compactions.rows.iter();
    rows.map(|c| (c, compacted_at(c)))
        .filter(|(_, at)| at.is_none_or(|at| happened(index, at)))
        .map(|(c, at)| DiveCompaction {
            at: at.map(String::from),
            role: c.role.clone(),
            outcome: c.outcome.clone(),
            tokens: match (c.tokens_before, c.tokens_after) {
                (Some(before), Some(after)) => Some(format!("{before} to {after} tokens")),
                (Some(before), None) => Some(format!("{before} tokens before")),
                _ => None,
            },
        })
        .collect()
}

fn compacted_at(compaction: &Compaction) -> Option<&str> {
    let first = compaction.requested_at.as_deref();
    first
        .or(compaction.ready_at.as_deref())
        .or(compaction.completed_at.as_deref())
}

pub(super) fn operator_questions(index: &Index<'_>) -> Vec<OperatorItem> {
    let open_tasks = index.snapshot.tasks.iter().filter(|task| {
        let state = index.states.get(task.task_id.as_str());
        state.is_some_and(|s| s.state.is_open())
    });
    let mut items: Vec<OperatorItem> = open_tasks
        .filter_map(|task| Some((task, *index.facts.get(task.task_id.as_str())?)))
        .flat_map(|(task, found)| {
            asked(index, found)
                .filter(|(question, _)| answered_at(index, question).is_none())
                .filter(|(_, event)| needs_operator(&event.text))
                .map(|(question, event)| {
                    let text = format!("{}: {}", task.label(), capped(&event.text));
                    operator_item(index, text, &question.asked_at)
                })
                .collect::<Vec<_>>()
        })
        .collect();
    items.sort_by_key(|item| std::cmp::Reverse(item.age_s));
    items
}

fn operator_item(index: &Index<'_>, text: String, since: &str) -> OperatorItem {
    let since = clock::parse(since).unwrap_or(index.at);
    let age_s = seconds(since, index.at);
    OperatorItem {
        text,
        age_s,
        age_text: duration_text(age_s),
    }
}

pub(super) fn operator_gates(index: &Index<'_>) -> Fact<Vec<OperatorItem>> {
    let Some(current) = current_state(index) else {
        return Fact::not_recorded("review gates and PR merge waits are not recorded for this run");
    };
    let named = &current.classification;
    let gate = match named.item_kind.as_deref() {
        Some("review_gate") => Some("review gate"),
        Some("pr_merge") => Some("PR merge"),
        _ => None,
    };
    if let Some(gate) = gate {
        let subject = named.item_ref.as_deref().unwrap_or_default();
        let text = format!("{gate}: {subject}");
        return Fact::recorded(vec![operator_item(index, text, &current.started_at)]);
    }
    match named.state {
        RunActivityState::Working => {
            Fact::not_recorded("a gate is recorded only while no worker works")
        }
        RunActivityState::WaitingOnOperator => {
            Fact::not_recorded("the run records only its oldest wait for the operator")
        }
        _ => Fact::recorded(Vec::new()),
    }
}

fn current_state<'a>(index: &Index<'a>) -> Option<&'a RunStateSpan> {
    let states = index.snapshot.states.iter();
    states
        .filter(|s| happened(index, &s.started_at))
        .rfind(|s| {
            s.ended_at
                .as_deref()
                .is_none_or(|end| !happened(index, end))
        })
}

pub(super) fn auto_spawns(index: &Index<'_>) -> Vec<String> {
    let facts = index.snapshot.facts.iter();
    facts
        .flat_map(|f| &f.auto_spawns.rows)
        .filter(|e| happened(index, &e.at))
        .map(|e| e.text.clone())
        .collect()
}

pub(super) fn auto_merge(index: &Index<'_>) -> Option<String> {
    let facts = index.snapshot.facts.as_ref()?;
    let mut checks = facts.auto_merge.rows.iter();
    if let Some(check) = checks.rfind(|c| happened(index, &c.at)) {
        return Some(format!(
            "{} at {}",
            check.outcome.replace('_', " "),
            check.at
        ));
    }
    match (facts.run.auto_merge, cover_the_run(index)) {
        (true, _) => Some("on".to_string()),
        (false, true) => Some("off".to_string()),
        (false, false) => None,
    }
}
