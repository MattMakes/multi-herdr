use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use anyhow::{bail, Context, Result};
use rusqlite::{params, Connection};
use serde::{Deserialize, Serialize, Serializer};

use super::finish::{self, codesweep, Tools};
use super::gh;
use super::model::{Actor, EventKind, MergeOutcome, RunStatus, StepName, StepStatus, TaskStatus};
use super::runs::{self, Gate, Run};
use super::store::Store;
use super::tasks::{self, Task};
use super::util::{self, About};
use super::{status, workers};
use crate::messaging::mail::Mail;
use crate::workspace::paneshell::shell_word;

pub const DEFAULT_METHOD: &str = "squash";

pub fn method_flag(method: &str) -> Result<&'static str> {
    match method {
        "squash" => Ok("--squash"),
        "merge" => Ok("--merge"),
        "rebase" => Ok("--rebase"),
        other => bail!("'{other}' is not a merge method; expected one of: squash, merge, rebase"),
    }
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct MergeAttempt {
    pub run: String,
    #[serde(serialize_with = "outcome_word")]
    pub outcome: MergeOutcome,
    pub pr_number: Option<i64>,
    pub pr_tip_sha: Option<String>,
    pub merge_commit: Option<String>,
    pub failure: Option<String>,
    pub conditions: Vec<Condition>,
}

fn outcome_word<S: Serializer>(
    outcome: &MergeOutcome,
    s: S,
) -> std::result::Result<S::Ok, S::Error> {
    s.serialize_str(outcome.as_str())
}

pub fn verify_and_merge(
    store: &mut Store,
    tools: &Tools,
    state_root: &Path,
    run: &Run,
    dry_run: bool,
) -> Result<MergeAttempt> {
    refuse_ineligible(run)?;
    let flag = method_flag(run.merge_method.as_deref().unwrap_or(DEFAULT_METHOD))?;
    let input = gather(store.conn(), tools, state_root, run)?;
    let report = evaluate_conditions(&input);
    let ready = report.ready();
    let mut attempt = MergeAttempt {
        run: run.slug.clone(),
        outcome: match (dry_run, ready) {
            (true, true) => MergeOutcome::DryRunReady,
            (true, false) => MergeOutcome::DryRunBlocked,
            (false, _) => MergeOutcome::Blocked,
        },
        pr_number: run.pr_number,
        pr_tip_sha: input.pr.ok().map(|pr| pr.head_ref_oid),
        merge_commit: None,
        failure: None,
        conditions: report.conditions,
    };
    if ready && !dry_run {
        merge_pull_request(tools, run, flag, &mut attempt);
    }
    store
        .immediate(|tx| record(tx, run, &attempt))
        .with_context(|| {
            format!(
                "recording that the merge of run {} {}",
                run.slug, attempt.outcome
            )
        })?;
    Ok(attempt)
}

fn refuse_ineligible(run: &Run) -> Result<()> {
    if run.status != RunStatus::Active.as_str() {
        bail!("run {} is already {}", run.slug, run.status);
    }
    if run.remote.is_none() {
        bail!(
            "run {} is local only: it has no remote and no pull request to merge. Close it with horch ledger run close --run {}",
            run.slug,
            shell_word(&run.slug)
        );
    }
    if !run.auto_merge {
        bail!(
            "auto-merge is off for run {}: the operator merges the pull request. Only the operator turns auto-merge on, with horch fleet --auto-merge, before the run is created",
            run.slug
        );
    }
    Ok(())
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct MergeCheckReport {
    pub conditions: Vec<Condition>,
}

impl MergeCheckReport {
    pub fn ready(&self) -> bool {
        self.conditions.iter().all(|c| c.ok)
    }
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Condition {
    pub name: &'static str,
    pub ok: bool,
    pub detail: String,
}

#[derive(Debug, Clone)]
pub struct MergeCheckInput {
    pub pr: std::result::Result<PullRequest, String>,
    pub run_tip: std::result::Result<String, String>,
    pub gate: Option<Gate>,
    pub open_questions: Vec<String>,
    pub open_work: Vec<String>,
    pub open_findings: Vec<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PullRequest {
    pub head_ref_oid: String,
    pub state: String,
    pub is_draft: bool,
    pub mergeable: String,
    pub merge_state_status: String,
    pub status_check_rollup: Option<Vec<CiCheck>>,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct CiCheck {
    pub name: Option<String>,
    pub context: Option<String>,
    pub status: Option<String>,
    pub conclusion: Option<String>,
    pub state: Option<String>,
}

type Verdict = std::result::Result<String, String>;

pub fn evaluate_conditions(input: &MergeCheckInput) -> MergeCheckReport {
    let verdicts = [
        ("run_gate_green", run_gate_green(input)),
        ("ci_green", ci_green(input)),
        ("pr_mergeable", pr_mergeable(input)),
        (
            "no_open_question",
            none_open(&input.open_questions, "no open question"),
        ),
        (
            "no_held_task",
            none_open(&input.open_work, "the run is settled and no task is held"),
        ),
        (
            "no_unanswered_important_finding",
            none_open(
                &input.open_findings,
                "no open Critical or Important finding",
            ),
        ),
    ];
    MergeCheckReport {
        conditions: verdicts
            .into_iter()
            .map(|(name, verdict)| Condition {
                name,
                ok: verdict.is_ok(),
                detail: verdict.unwrap_or_else(|why| why),
            })
            .collect(),
    }
}

fn run_gate_green(input: &MergeCheckInput) -> Verdict {
    let pr = input.pr.as_ref().map_err(String::clone)?;
    let tip = input.run_tip.as_ref().map_err(String::clone)?;
    if pr.head_ref_oid != *tip {
        return Err(format!(
            "the PR head is at {}, and the run branch is at {tip}",
            pr.head_ref_oid
        ));
    }
    match &input.gate {
        Some(gate) if gate.tip_sha != *tip => Err(format!(
            "the run gate ran on {}, and the PR tip is {tip}",
            gate.tip_sha
        )),
        Some(gate) if gate.passed() => Ok(format!("the run gate passed on {tip}")),
        Some(gate) => Err(format!(
            "the last run gate on {tip} ended with exit {}",
            gate.exit_code
                .map_or_else(|| "none".to_string(), |code| code.to_string())
        )),
        None => Err(format!(
            "no gate ran on the PR tip {tip}; run horch ledger run gate"
        )),
    }
}

fn ci_green(input: &MergeCheckInput) -> Verdict {
    let pr = input.pr.as_ref().map_err(String::clone)?;
    let checks = pr.status_check_rollup.as_deref().unwrap_or_default();
    if checks.is_empty() {
        return Err("no CI checks reported on PR tip; CI may not have started yet".into());
    }
    let not_green: Vec<String> = checks.iter().filter_map(CiCheck::not_green).collect();
    if not_green.is_empty() {
        Ok(format!("{} CI checks passed", checks.len()))
    } else {
        Err(not_green.join("; "))
    }
}

impl CiCheck {
    fn not_green(&self) -> Option<String> {
        let green = match (&self.state, &self.status) {
            (Some(state), _) => state == "SUCCESS",
            (None, Some(status)) => {
                status == "COMPLETED"
                    && matches!(
                        self.conclusion.as_deref(),
                        Some("SUCCESS" | "NEUTRAL" | "SKIPPED")
                    )
            }
            (None, None) => false,
        };
        let name = self.name.as_deref().or(self.context.as_deref());
        let word = [&self.state, &self.conclusion, &self.status]
            .into_iter()
            .flatten()
            .find(|word| !word.is_empty());
        (!green).then(|| {
            format!(
                "{}: {}",
                name.unwrap_or("(unnamed check)"),
                word.map_or("no result", String::as_str)
            )
        })
    }
}

fn pr_mergeable(input: &MergeCheckInput) -> Verdict {
    let pr = input.pr.as_ref().map_err(String::clone)?;
    let mut problems = Vec::new();
    if pr.state != "OPEN" {
        problems.push(format!("the PR is {}", pr.state));
    }
    if pr.is_draft {
        problems.push("the PR is a draft".to_string());
    }
    if pr.mergeable != "MERGEABLE" {
        problems.push(format!("GitHub reports mergeable {}", pr.mergeable));
    }
    if matches!(
        pr.merge_state_status.as_str(),
        "DIRTY" | "BLOCKED" | "BEHIND"
    ) {
        problems.push(format!("the merge state is {}", pr.merge_state_status));
    }
    none_open(&problems, "the PR is open and mergeable")
}

fn none_open(open: &[String], clear: &str) -> Verdict {
    if open.is_empty() {
        Ok(clear.to_string())
    } else {
        Err(open.join("; "))
    }
}

fn gather(
    conn: &Connection,
    tools: &Tools,
    state_root: &Path,
    run: &Run,
) -> Result<MergeCheckInput> {
    let run_tip = run_branch_tip(tools, run).map_err(|e| format!("{e:#}"));
    let gate = match &run_tip {
        Ok(tip) => runs::last_gate(conn, &run.run_id, tip)?,
        Err(_) => None,
    };
    Ok(MergeCheckInput {
        pr: pull_request(tools, run).map_err(|e| format!("{e:#}")),
        run_tip,
        gate,
        open_questions: open_questions(conn, state_root, run)?,
        open_work: open_work(conn, run)?,
        open_findings: open_findings(conn, &tools.evidence_root, run)?,
    })
}

fn run_branch_tip(tools: &Tools, run: &Run) -> Result<String> {
    let branch = run
        .run_branch
        .as_deref()
        .context("the run has no run branch")?;
    tools.git.rev(Path::new(&run.project_root), branch)
}

fn pull_request(tools: &Tools, run: &Run) -> Result<PullRequest> {
    let number = run
        .pr_number
        .context("the run has no pull request")?
        .to_string();
    let fields = "headRefOid,state,isDraft,mergeable,mergeStateStatus,statusCheckRollup";
    let text = gh(tools, run, &["pr", "view", &number, "--json", fields])?;
    serde_json::from_str(&text).context("reading the answer of gh pr view")
}

fn gh(tools: &Tools, run: &Run, args: &[&str]) -> Result<String> {
    let answer = gh::run(&tools.git, &tools.gh, Path::new(&run.project_root), args)?;
    Ok(answer)
}

fn open_questions(conn: &Connection, state_root: &Path, run: &Run) -> Result<Vec<String>> {
    let mut open = waits_on_a_question(conn, &run.run_id)?;
    open.extend(questions_in_mail(conn, state_root, &run.run_id)?);
    open.extend(unanswered_events(conn, &run.run_id)?);
    Ok(open)
}

fn waits_on_a_question(conn: &Connection, run_id: &str) -> Result<Vec<String>> {
    let mut stmt = conn.prepare(
        "SELECT COALESCE(w.role, w.worker_id), q.reason FROM worker_waits q
         JOIN workers w ON w.worker_id = q.worker_id
         WHERE w.run_id = ?1 AND q.kind = 'question' ORDER BY q.started_at",
    )?;
    let waits = stmt
        .query_map([run_id], |r| {
            Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?))
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(waits
        .into_iter()
        .map(|(role, reason)| format!("{role} waits on a question: {}", first_line(&reason)))
        .collect())
}

fn questions_in_mail(conn: &Connection, state_root: &Path, run_id: &str) -> Result<Vec<String>> {
    let mut roles: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    for worker in workers::of_run(conn, run_id)? {
        if let (Some(workspace), Some(role)) = (worker.workspace_id, worker.role) {
            roles.entry(workspace).or_default().insert(role);
        }
    }
    let mut open = Vec::new();
    for (workspace, roles) in roles {
        match Mail::under(state_root, &workspace).open_questions() {
            Ok(questions) => open.extend(questions.iter().filter(|q| roles.contains(&q.from)).map(
                |q| {
                    format!(
                        "open question #{} of {}: {}",
                        q.id.short(),
                        q.from,
                        first_line(&q.text)
                    )
                },
            )),
            Err(e) => open.push(format!(
                "horch cannot read the questions of workspace {workspace}: {e:#}"
            )),
        }
    }
    Ok(open)
}

fn unanswered_events(conn: &Connection, run_id: &str) -> Result<Vec<String>> {
    let mut stmt = conn.prepare(
        "SELECT asked.kind, COALESCE(asked.mail_id, 'no id'), asked.text FROM events asked
         WHERE asked.run_id = ?1
           AND (asked.kind = ?2 OR (asked.kind = ?3 AND asked.mail_id IS NOT NULL))
           AND NOT EXISTS (SELECT 1 FROM events answer
                WHERE answer.run_id = asked.run_id AND answer.kind = ?4
                  AND answer.mail_id = asked.mail_id)
         ORDER BY asked.event_id",
    )?;
    let rows = stmt
        .query_map(
            params![
                run_id,
                EventKind::Question.as_str(),
                EventKind::Blocked.as_str(),
                EventKind::Answered.as_str()
            ],
            |r| {
                Ok(format!(
                    "{} event #{} has no answer: {}",
                    r.get::<_, String>(0)?,
                    r.get::<_, String>(1)?,
                    first_line(&r.get::<_, String>(2)?)
                ))
            },
        )?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(rows)
}

fn first_line(text: &str) -> String {
    text.lines()
        .next()
        .unwrap_or_default()
        .chars()
        .take(200)
        .collect()
}

fn open_work(conn: &Connection, run: &Run) -> Result<Vec<String>> {
    let mut open: Vec<String> = status::unsettled(conn, &run.run_id)?
        .iter()
        .map(ToString::to_string)
        .collect();
    let held_after_its_end = tasks::of_run(conn, &run.run_id)?
        .into_iter()
        .filter(|t| {
            t.status == TaskStatus::Done.as_str() || t.status == TaskStatus::Cancelled.as_str()
        })
        .filter_map(|t| Some(format!("{} (held: {})", t.short(), t.held_reason.as_ref()?)));
    open.extend(held_after_its_end);
    Ok(open)
}

fn open_findings(conn: &Connection, evidence_root: &Path, run: &Run) -> Result<Vec<String>> {
    let mut open = Vec::new();
    for task in tasks::of_run(conn, &run.run_id)? {
        if task.status == TaskStatus::Cancelled.as_str() && !has_landed(conn, &task.task_id)? {
            continue;
        }
        let findings = findings_of(conn, evidence_root, &task)?;
        open.extend(
            findings
                .into_iter()
                .map(|f| format!("{} {f}", task.short())),
        );
    }
    Ok(open)
}

fn has_landed(conn: &Connection, task_id: &str) -> Result<bool> {
    Ok(conn.query_row(
        "SELECT EXISTS (SELECT 1 FROM worktrees WHERE task_id = ?1 AND landed_commit IS NOT NULL)",
        [task_id],
        |r| r.get(0),
    )?)
}

fn findings_of(conn: &Connection, evidence_root: &Path, task: &Task) -> Result<Vec<String>> {
    let path = finish::task_dir(evidence_root, &task.task_id).join("code-sweep-state.json");
    let bytes = match std::fs::read(&path) {
        Ok(bytes) => bytes,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            let lost = passed_code_sweep(conn, &task.task_id)?;
            return Ok(lost
                .then(|| format!("passed code-sweep, but {} is gone", path.display()))
                .into_iter()
                .collect());
        }
        Err(e) => return Ok(vec![format!("horch cannot read {}: {e}", path.display())]),
    };
    Ok(match serde_json::from_slice::<SweepRound>(&bytes) {
        Ok(round) => round.open_findings(&codesweep::waivers(evidence_root, &task.task_id)),
        Err(e) => vec![format!("horch cannot read {}: {e}", path.display())],
    })
}

fn passed_code_sweep(conn: &Connection, task_id: &str) -> Result<bool> {
    Ok(conn.query_row(
        "SELECT EXISTS (SELECT 1 FROM task_steps WHERE task_id = ?1 AND name = ?2 AND status = ?3)",
        params![
            task_id,
            StepName::CodeSweep.as_str(),
            StepStatus::Passed.as_str()
        ],
        |r| r.get(0),
    )?)
}

#[derive(Deserialize)]
struct SweepRound {
    round: u32,
    dir: PathBuf,
    reviews: Vec<(String, String, PathBuf)>,
    #[serde(default)]
    ids: BTreeMap<String, String>,
}

impl SweepRound {
    fn open_findings(&self, waivers: &[codesweep::Waiver]) -> Vec<String> {
        let reviews: Vec<(&str, String)> = self
            .reviews
            .iter()
            .map(|(code, _, file)| {
                let text = std::fs::read_to_string(file).unwrap_or_default();
                (reviewer_name(code), text)
            })
            .collect();
        let answered = self.answered(&reviews);
        let mut open = Vec::new();
        for (reviewer, text) in &reviews {
            if text.trim().is_empty() {
                open.push(format!(
                    "round {}: the findings of {reviewer} are missing",
                    self.round
                ));
            }
            for (severity, _, finding) in codesweep::parse_findings(reviewer, text) {
                let id = self.finding_id(reviewer, &finding);
                let settled = id.is_some_and(|id| {
                    waivers.iter().any(|w| w.id == id)
                        || (severity == "Important" && answered.contains(id))
                });
                if severity != "Minor" && !settled {
                    open.push(format!(
                        "round {}: {} [{severity}] {finding}",
                        self.round,
                        id.unwrap_or("(no id)")
                    ));
                }
            }
        }
        open
    }

    fn finding_id(&self, reviewer: &str, finding: &str) -> Option<&str> {
        let first = finding
            .split([' ', ':'])
            .next()
            .and_then(|word| self.ids.values().find(|id| *id == word));
        first
            .or_else(|| self.ids.get(&codesweep::finding_key(reviewer, finding)))
            .map(String::as_str)
    }

    fn answered(&self, reviews: &[(&str, String)]) -> BTreeSet<String> {
        let rejected: BTreeSet<String> = reviews
            .iter()
            .flat_map(|(reviewer, text)| codesweep::parse_verdicts(reviewer, text))
            .filter(|verdict| verdict.rejected.is_some())
            .map(|verdict| verdict.id)
            .collect();
        let judged = self.answers_through(self.round.saturating_sub(1));
        self.answers_through(self.round)
            .into_iter()
            .filter(|(id, answer)| !(rejected.contains(id) && judged.get(id) == Some(answer)))
            .map(|(id, _)| id)
            .collect()
    }

    fn answers_through(&self, round: u32) -> BTreeMap<String, String> {
        let rounds = self.dir.parent().unwrap_or(&self.dir);
        (1..=round)
            .map(|n| rounds.join(format!("round-{n}")).join("answers.md"))
            .flat_map(|file| {
                codesweep::parse_answers(&std::fs::read_to_string(file).unwrap_or_default())
            })
            .collect()
    }
}

fn reviewer_name(code: &str) -> &'static str {
    codesweep::REVIEWERS
        .iter()
        .find(|(known, _, _)| *known == code)
        .map_or("reviewer", |(_, name, _)| name)
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct AfterMerge {
    state: String,
    merge_commit: Option<Commit>,
}

#[derive(Deserialize)]
struct Commit {
    oid: String,
}

fn merge_pull_request(tools: &Tools, run: &Run, flag: &str, attempt: &mut MergeAttempt) {
    let number = attempt.pr_number.unwrap_or_default().to_string();
    let tip = attempt.pr_tip_sha.clone().unwrap_or_default();
    let merge = gh(
        tools,
        run,
        &["pr", "merge", &number, flag, "--match-head-commit", &tip],
    );
    let after = gh(
        tools,
        run,
        &["pr", "view", &number, "--json", "state,mergeCommit"],
    )
    .and_then(|text| {
        serde_json::from_str::<AfterMerge>(&text).context("reading the answer of gh pr view")
    });
    attempt.outcome = MergeOutcome::Failed;
    match (merge, after) {
        (_, Ok(after)) if after.state == "MERGED" => {
            attempt.outcome = MergeOutcome::Merged;
            attempt.merge_commit = after.merge_commit.map(|c| c.oid);
        }
        (Err(e), _) => attempt.failure = Some(format!("{e:#}")),
        (Ok(_), Ok(after)) => {
            attempt.failure = Some(format!(
                "gh pr merge exited 0, but the PR is still {}. Read the PR on GitHub",
                after.state
            ));
        }
        (Ok(_), Err(e)) => {
            attempt.failure = Some(format!(
                "gh pr merge exited 0, but horch cannot confirm the merge: {e:#}. Read the PR on GitHub"
            ));
        }
    }
}

fn record(conn: &Connection, run: &Run, attempt: &MergeAttempt) -> Result<()> {
    let now = util::now();
    conn.execute(
        "INSERT INTO run_merges (run_id, pr_number, pr_tip_sha, outcome, conditions_json,
            merge_commit, actor, at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
        params![
            run.run_id,
            attempt.pr_number,
            attempt.pr_tip_sha,
            attempt.outcome.as_str(),
            serde_json::to_string(&attempt.conditions)?,
            attempt.merge_commit,
            Actor::Horch.as_str(),
            now
        ],
    )?;
    let merged = attempt.outcome == MergeOutcome::Merged;
    if merged {
        conn.execute(
            "UPDATE runs SET pr_merged_at = ?2, pr_merge_commit = ?3 WHERE run_id = ?1",
            params![run.run_id, now, attempt.merge_commit],
        )?;
    }
    let about = About {
        run: Some(&run.run_id),
        ..Default::default()
    };
    let kind = if merged {
        EventKind::PrMerged
    } else {
        EventKind::Note
    };
    util::event_at(conn, &now, &about, Actor::Horch, kind, &attempt.summary())
}

impl MergeAttempt {
    pub fn summary(&self) -> String {
        let pr = self
            .pr_number
            .map_or_else(|| "The PR".to_string(), |n| format!("PR #{n}"));
        match self.outcome {
            MergeOutcome::Merged => format!(
                "{pr} of run {} is merged at {}.",
                self.run,
                self.merge_commit
                    .as_deref()
                    .unwrap_or("a commit that GitHub did not name")
            ),
            MergeOutcome::DryRunReady => {
                format!(
                    "{pr} of run {} is ready to merge: all 6 conditions hold.",
                    self.run
                )
            }
            MergeOutcome::Failed => format!(
                "{pr} of run {} is not merged: {}",
                self.run,
                self.failure.as_deref().unwrap_or("unknown failure")
            ),
            MergeOutcome::Blocked | MergeOutcome::DryRunBlocked => format!(
                "{pr} of run {} does not merge. False conditions:\n{}",
                self.run,
                self.false_conditions().join("\n")
            ),
        }
    }

    fn false_conditions(&self) -> Vec<String> {
        self.conditions
            .iter()
            .filter(|c| !c.ok)
            .map(|c| format!("- {}: {}", c.name, c.detail))
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::taskledger::finish::land::tests::World;

    fn merge_past_the_limit(state_after: &str) -> MergeAttempt {
        let w = World::new("true");
        let script = format!(
            r#"#!/bin/sh
case "$1 $2" in
"pr merge") exec sleep 600;;
"pr view") printf '{{"state":"{state_after}","mergeCommit":{{"oid":"abc"}}}}';;
esac
"#
        );
        let warm = crate::test_support::write_warmed(&w.tools.gh, &script, &["warm"]);
        assert!(warm.status.success());
        crate::vcs::network::set_test_bound(std::time::Duration::from_secs(30));
        let mut attempt = MergeAttempt {
            run: w.run.slug.clone(),
            outcome: MergeOutcome::Failed,
            pr_number: Some(7),
            pr_tip_sha: Some("tip".into()),
            merge_commit: None,
            failure: None,
            conditions: Vec::new(),
        };
        merge_pull_request(&w.tools, &w.run, "--squash", &mut attempt);
        attempt
    }

    #[cfg(unix)]
    #[test]
    fn the_refusal_of_a_local_run_quotes_the_run() {
        let mut run = World::new("true").run;
        run.slug = "a $(b) `c` d'e\nf".into();
        run.remote = None;
        let refused = refuse_ineligible(&run).unwrap_err().to_string();
        let command = "run close --run 'a $(b) `c` d'\\''e\nf'";
        assert!(refused.ends_with(command), "{refused}");
    }

    #[test]
    fn a_merge_past_the_limit_that_did_not_merge_fails_and_names_the_command() {
        let attempt = merge_past_the_limit("OPEN");
        assert_eq!(attempt.outcome, MergeOutcome::Failed);
        let why = attempt.failure.unwrap();
        assert!(
            why.contains("gh pr merge 7 ran past its limit of 30 s"),
            "{why}"
        );
    }

    #[test]
    fn a_merge_past_the_limit_that_merged_is_a_merge() {
        let attempt = merge_past_the_limit("MERGED");
        assert_eq!(attempt.outcome, MergeOutcome::Merged, "{attempt:?}");
        assert_eq!(attempt.merge_commit.as_deref(), Some("abc"));
    }
}
