use std::process::ExitCode;
use std::time::Instant;

use anyhow::{anyhow, Context, Result};
use clap::{Args, ValueEnum};
use horch_core::clock;
use horch_core::clock::civil::{DateTime, Utc};
use horch_core::runtime::RuntimeContext;
use horch_core::taskledger::{self, facts, status, tasks};
use horch_core::telemetry::query::run_board::headline::{
    duration_text, estimate_text, Estimate, TimeToLand,
};
use horch_core::telemetry::query::run_board::triage::{HoursByState, Share, WentWell};
use horch_core::telemetry::query::run_board::types::{
    BoardParams, BoardScope, Fact, QueryWork, RunBoard, StageLine, StateTime, TriageVerdict,
};
use horch_core::telemetry::query::run_board::waits::WaitsByReason;
use horch_core::telemetry::query::run_board::{
    query_run_board, query_run_board_work, query_task_dive,
};
use serde::Serialize;

use super::taskledger::{resolve_run, RunArg};
use crate::output;

const TOP_PROBLEMS: usize = 5;
const TOP_RESOURCES: usize = 5;
const NOT_RECORDED: &str = "not recorded";

#[derive(Args)]
pub struct FactsArgs {
    #[command(flatten)]
    run: RunArg,
    /// The history the board compares against: this run, or the project.
    #[arg(long, value_enum, default_value_t = Scope::Run)]
    scope: Scope,
    /// Replay the board at this RFC 3339 time.
    #[arg(long = "as-of", value_name = "RFC3339")]
    as_of: Option<String>,
    /// How many past runs of the project the estimates read.
    #[arg(
        long,
        default_value_t = BoardParams::DEFAULT_PROJECT_RUNS as u8,
        value_parser = clap::value_parser!(u8).range(1..=BoardParams::MAX_PROJECT_RUNS as i64)
    )]
    project_runs: u8,
    /// Print the deep dive of 1 task (`T-<n>`) instead of the board.
    #[arg(long, value_name = "T-<n>", requires = "json")]
    task: Option<String>,
    /// Print the JSON of `GET /api/runs/<slug>/board` (or `/tasks/T-<n>`);
    /// with --records, the JSON of the recorded facts.
    #[arg(long)]
    json: bool,
    /// Print the time and the work of 1 board query as JSON, not the board.
    #[arg(long, conflicts_with_all = ["task", "json"])]
    work: bool,
    /// Print the recorded facts of the run instead of the board: run states,
    /// time split, wait spans, messages, questions, conflicts, changed files,
    /// searches, run files, auto spawns and merge checks. With --json, as JSON.
    /// A signal with no records reads `not recorded` (`"recorded": false`).
    #[arg(long, conflicts_with_all = ["scope", "as_of", "project_runs", "task", "work"])]
    records: bool,
}

#[derive(Serialize)]
struct BoardWork {
    elapsed_ms: u128,
    #[serde(flatten)]
    work: QueryWork,
}

#[derive(Clone, Copy, ValueEnum)]
enum Scope {
    Run,
    Project,
}

pub fn facts_cmd(ctx: &RuntimeContext, args: &FactsArgs) -> Result<ExitCode> {
    let now = clock::now();
    let params = args.params(ctx, now)?;
    let store = taskledger::open_existing_read_only(ctx)?
        .with_context(|| format!("no task ledger at {}", ctx.paths.ledger_db.display()))?;
    let run = resolve_run(ctx, &store, &args.run)?;
    let conn = store.conn();
    if args.records {
        let records = facts::load_run_facts(conn, &run.run_id, now)?;
        match args.json {
            true => print_json(records)?,
            false => output::println(&facts::render_text(&records)),
        }
    } else if let Some(task) = &args.task {
        print_json(query_task_dive(conn, &run.run_id, task, &params)?)?;
    } else if args.work {
        let started = Instant::now();
        let (_, work) = query_run_board_work(conn, &run.run_id, &params)?;
        print_json(BoardWork {
            elapsed_ms: started.elapsed().as_millis(),
            work,
        })?;
    } else if args.json {
        print_json(query_run_board(conn, &run.run_id, &params)?)?;
    } else {
        let mut lines = summary(&query_run_board(conn, &run.run_id, &params)?);
        lines.extend(status::missed_reviews(
            &run,
            &tasks::of_run(conn, &run.run_id)?,
        ));
        output::println(&lines.join("\n"));
    }
    Ok(ExitCode::SUCCESS)
}

impl FactsArgs {
    fn params(&self, ctx: &RuntimeContext, now: DateTime<Utc>) -> Result<BoardParams> {
        let as_of = self.as_of.as_deref().map(parse_as_of).transpose()?;
        Ok(BoardParams {
            scope: match self.scope {
                Scope::Run => BoardScope::Run,
                Scope::Project => BoardScope::Project,
            },
            as_of,
            project_runs: usize::from(self.project_runs),
            now,
            state_root: Some(ctx.paths.state_root.clone()),
        })
    }
}

fn parse_as_of(raw: &str) -> Result<DateTime<Utc>> {
    DateTime::parse_from_rfc3339(raw)
        .map(|t| t.with_timezone(&Utc))
        .map_err(|_| anyhow!("invalid --as-of `{raw}`: give an RFC 3339 time"))
}

fn print_json(value: impl Serialize) -> Result<()> {
    let value = serde_json::to_value(value).context("encoding the run board")?;
    output::print(&value.to_string());
    Ok(())
}

fn summary(board: &RunBoard) -> Vec<String> {
    let mut lines = vec![
        board.headline.text.clone(),
        stage_line(&board.stage_line),
        format!(
            "Time in each run state: {}",
            fact(&board.time_in_state, |rows| state_times(rows))
        ),
    ];
    lines.extend(time_to_land(&board.time_to_land));
    lines.push(run_header(board));
    lines.extend(triage(&board.verdicts.triage));
    lines.extend(contended_resources(board));
    lines.extend(serial_chains(board));
    lines
}

fn state_times(rows: &[StateTime]) -> String {
    let rows: Vec<String> = rows
        .iter()
        .map(|row| format!("{} {}", row.label, row.text))
        .collect();
    match rows.is_empty() {
        true => "no time yet".to_string(),
        false => rows.join(" · "),
    }
}

fn stage_line(line: &StageLine) -> String {
    let names: Vec<String> = line
        .stages
        .iter()
        .map(|s| match s.name == line.current {
            true => format!("[{}]", s.name),
            false => s.name.to_string(),
        })
        .collect();
    let off_line = !line.stages.iter().any(|s| s.name == line.current);
    let current = match off_line {
        true => format!(" ({})", line.current),
        false => String::new(),
    };
    format!("Stage: {}{current}", names.join(" · "))
}

fn time_to_land(ttl: &TimeToLand) -> Vec<String> {
    let tail = &ttl.finish_tail;
    let waiting = match &ttl.expected_waiting {
        Fact::Recorded { value } => match value.source_label {
            Some(label) => format!("{} ({label})", estimate(&value.estimate)),
            None => estimate(&value.estimate),
        },
        Fact::NotRecorded { reason } => not_recorded(reason),
    };
    vec![
        format!("Time to land ({}):", ttl.target),
        format!("1. Task work: {}", fact(&ttl.task_work, estimate)),
        format!(
            "2. Finish tail: {} (run gate: {} · CI: {} · merge wait: {})",
            fact(&tail.total, estimate),
            fact(&tail.run_gate, estimate),
            fact(&tail.ci, estimate),
            fact(&tail.merge_wait, estimate),
        ),
        format!("3. Expected waiting: {waiting}"),
    ]
}

fn run_header(board: &RunBoard) -> String {
    let run = &board.run;
    let branch = run.branch.as_deref().unwrap_or(NOT_RECORDED);
    format!(
        "Run: {} · {} · branch {branch} · started {}",
        run.slug,
        run.status,
        clock::stamp(run.started_at)
    )
}

fn triage(verdict: &TriageVerdict) -> Vec<String> {
    let mut lines = vec![
        hours_by_state(&verdict.hours_by_state),
        format!(
            "Task hours by wait reason: {}",
            fact(&verdict.waits_by_reason, waits_by_reason)
        ),
    ];
    lines.push(format!("Problems ({}):", verdict.problems.len()));
    lines.extend(
        verdict
            .problems
            .iter()
            .take(TOP_PROBLEMS)
            .enumerate()
            .map(|(i, p)| {
                format!(
                    "  {}. {}: {} ({}) - {}",
                    i + 1,
                    p.kind,
                    duration_text(p.duration_s),
                    p.unit,
                    p.evidence
                )
            }),
    );
    lines.push(went_well(&verdict.went_well));
    lines
}

fn waits_by_reason(waits: &WaitsByReason) -> String {
    let rows: Vec<String> = waits
        .rows
        .iter()
        .map(|row| format!("{} {} (worst {})", row.label, row.text, row.worst))
        .collect();
    match rows.is_empty() {
        true => "no task waited".to_string(),
        false => rows.join(" · "),
    }
}

fn hours_by_state(hours: &HoursByState) -> String {
    let states: Vec<String> = hours
        .states
        .iter()
        .map(|(state, seconds)| format!("{state} {}", fact(seconds, |s| duration_text(*s))))
        .collect();
    format!("Hours by state: {}", states.join(" · "))
}

fn went_well(well: &WentWell) -> String {
    let waves = &well.parallel_waves;
    format!(
        "Went well: 1 attempt {} · no failed step {} · parallel waves {}/{} · on or under estimate {}",
        share(&well.one_attempt),
        share(&well.no_failed_step),
        waves.full,
        waves.total,
        fact(&well.on_or_under_estimate, share),
    )
}

fn contended_resources(board: &RunBoard) -> Vec<String> {
    let resources = &board.verdicts.plan.resources;
    let mut lines = vec![format!(
        "Contended resources ({}):",
        board.verdicts.plan.resources_total
    )];
    lines.extend(resources.iter().take(TOP_RESOURCES).map(|r| {
        format!(
            "  {}: waited {} · tasks {} · {}",
            r.path,
            duration_text(r.wait_s),
            task_labels(board, &r.tasks).join(", "),
            r.remedy
        )
    }));
    lines
}

fn task_labels<'a>(board: &'a RunBoard, ids: &'a [String]) -> Vec<&'a str> {
    ids.iter()
        .map(|id| {
            board
                .tasks
                .iter()
                .find(|t| &t.id == id)
                .map_or(id.as_str(), |t| t.label.as_str())
        })
        .collect()
}

fn serial_chains(board: &RunBoard) -> Vec<String> {
    let chains = &board.verdicts.plan.chains;
    let mut lines = vec![format!("Serial chains ({}):", chains.len())];
    lines.extend(chains.iter().map(|c| {
        format!(
            "  {}: {} · cost {}",
            c.id,
            c.items.join(" -> "),
            duration_text(c.cost_s)
        )
    }));
    lines
}

fn fact<T>(fact: &Fact<T>, show: impl Fn(&T) -> String) -> String {
    match fact {
        Fact::Recorded { value } => show(value),
        Fact::NotRecorded { reason } => not_recorded(reason),
    }
}

fn not_recorded(reason: &str) -> String {
    format!("{NOT_RECORDED} ({reason})")
}

fn estimate(estimate: &Estimate) -> String {
    match estimate {
        Estimate::AtLeast { missing, .. } => format!(
            "{} (missing: {})",
            estimate_text(estimate),
            missing.join(", ")
        ),
        Estimate::NoEstimate { reason } => format!("no estimate ({reason})"),
        _ => estimate_text(estimate),
    }
}

fn share(share: &Share) -> String {
    match share.percent {
        Some(percent) => format!("{}/{} ({percent} %)", share.count, share.total),
        None => format!("{}/{}", share.count, share.total),
    }
}

#[cfg(test)]
mod tests {
    use super::duration_text;

    #[test]
    fn duration_reads_as_hours_and_2_digit_minutes() {
        assert_eq!(duration_text(59), "59 s");
        assert_eq!(duration_text(60), "1 m");
        assert_eq!(duration_text(45 * 60 + 59), "45 m");
        assert_eq!(duration_text(2 * 3600), "2 h");
        assert_eq!(duration_text(2 * 3600 + 5 * 60), "2 h 05");
    }
}
