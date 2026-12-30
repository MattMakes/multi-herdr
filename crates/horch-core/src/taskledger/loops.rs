use std::collections::BTreeSet;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use anyhow::{bail, Context, Result};
use rusqlite::{params, Connection};

use super::evidence;
use super::finish;
use super::git::Git;
use super::map::runs_on::RunsOn;
use super::map::team_fields::NO_TEAMMATE;
use super::map::{self, TicketFacts, TICKET_VERSION};
use super::model::{
    Actor, EventKind, FileMode, HeldReason, ReviewMode, TaskKind, TaskStatus, WorkKind,
    WorktreeMode,
};
use super::runs::{self, Run};
use super::store::optional;
use super::tasks::{self, GateSpec, NewTask, Task, ONE_OFF_TICKET};
use super::teams;
use super::util::{self, About};
use crate::skill_graph::Category;
use crate::workflows::checks::{is_open_finding, OPEN_FINDING};

const EARLIER_ROUND: &str = "\n## Earlier round\n";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Verdict {
    Accept,
    Changes,
}

#[derive(Debug)]
pub(super) struct Report {
    text: String,
    verdict: Verdict,
}

impl Report {
    fn read(text: String) -> Result<Report> {
        let verdict = verdict_of(&text)?;
        let open = open_findings(&text);
        match (verdict, open) {
            (Verdict::Accept, 1..) => {
                bail!("the verdict accepts the work, but the report has {open} open findings (lines that start with {OPEN_FINDING})")
            }
            (Verdict::Changes, 0) => {
                bail!("the verdict asks for changes, but the report has no open finding (a line that starts with {OPEN_FINDING})")
            }
            _ => Ok(Report { text, verdict }),
        }
    }
}

fn verdict_of(report: &str) -> Result<Verdict> {
    let last = report.trim_end().lines().last().unwrap_or_default();
    match last.strip_prefix("Verdict: ") {
        Some("accept" | "PASS" | "go") => Ok(Verdict::Accept),
        Some("changes" | "HOLD" | "no-go") => Ok(Verdict::Changes),
        Some("not-run") => bail!("the verdict is not-run, so the review is not done"),
        _ => bail!("the last line of the report is not 'Verdict: accept' or 'Verdict: changes'"),
    }
}

fn open_findings(report: &str) -> usize {
    findings(report).count()
}

fn findings(report: &str) -> impl Iterator<Item = &str> {
    report.lines().filter(|line| is_open_finding(line))
}

pub(super) fn report_of(
    conn: &Connection,
    task: &Task,
    outputs: &[PathBuf],
) -> Result<Option<Report>> {
    let facts = facts_of(task);
    if facts.review_loop.is_none() {
        return Ok(None);
    }
    let (path, text) = match outputs.iter().find(|path| is_markdown(path)) {
        Some(output) => (output.clone(), read_if_there(output)?),
        None => {
            let path = report_path(&facts).with_context(|| {
                format!(
                    "{} has a Loop, but its ticket names no .md report: pass it with --output <path>",
                    task.short()
                )
            })?;
            let text = landed_text(conn, task, &path)?;
            (path, text)
        }
    };
    let text = text.with_context(|| format!("no review report at {}", path.display()))?;
    Report::read(text)
        .with_context(|| format!("reading the verdict in {}", path.display()))
        .map(Some)
}

fn report_path(facts: &TicketFacts) -> Option<PathBuf> {
    let named = facts.review_loop.as_ref()?.report.as_ref();
    let mut own = facts.own.iter().filter(|path| is_markdown(Path::new(path)));
    named.or_else(|| own.next()).map(PathBuf::from)
}

fn facts_of(task: &Task) -> TicketFacts {
    map::ticket_facts(task.ticket_snapshot.as_deref().unwrap_or_default())
}

fn is_markdown(path: &Path) -> bool {
    path.extension().is_some_and(|e| e == "md")
}

fn read_if_there(path: &Path) -> Result<Option<String>> {
    match std::fs::read_to_string(path) {
        Ok(text) => Ok(Some(text)),
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e).with_context(|| format!("reading {}", path.display())),
    }
}

fn landed_text(conn: &Connection, task: &Task, path: &Path) -> Result<Option<String>> {
    if let Some(worktree) = finish::worktree_of(conn, &task.task_id)? {
        if let Some(text) = read_if_there(&Path::new(&worktree.path).join(path))? {
            return Ok(Some(text));
        }
    }
    if let Some(copy) = copy_from_removed_worktree(conn, task, path)? {
        return read_if_there(&copy);
    }
    let run = runs::get(conn, &task.run_id)?;
    let root = Path::new(&run.project_root);
    if let Some(branch) = &run.run_branch {
        let blob = format!("{branch}:{}", path.display());
        let shown = Git::new("git").try_run(root, &["show", &blob])?;
        if shown.ok {
            return Ok(Some(shown.stdout));
        }
    }
    read_if_there(&root.join(path))
}

fn copy_from_removed_worktree(
    conn: &Connection,
    task: &Task,
    path: &Path,
) -> Result<Option<PathBuf>> {
    let Some(worktree) = finish::cleaned_worktree_of(conn, &task.task_id)? else {
        return Ok(None);
    };
    let original = Path::new(&worktree.path).join(path);
    let copy: Option<String> = optional(conn.query_row(
        "SELECT evidence_path FROM run_files
         WHERE task_id = ?1 AND original_path = ?2 AND evidence_path IS NOT NULL
         ORDER BY rowid DESC LIMIT 1",
        params![task.task_id, original.to_string_lossy()],
        |r| r.get(0),
    ))?;
    Ok(copy.map(PathBuf::from))
}

struct Round<'a> {
    conn: &'a Connection,
    run: Run,
    review: &'a Task,
    fix: Vec<String>,
    max_rounds: u8,
    workflow: &'a str,
    phase: &'a str,
    number: i64,
    report: &'a Report,
    copy: PathBuf,
}

pub(super) fn advance(conn: &Connection, review: &Task, report: &Report) -> Result<()> {
    if report.verdict == Verdict::Accept {
        return Ok(());
    }
    let round = Round::open(conn, review, report)?;
    let dependents = review.direct_dependents(conn)?;
    let question = (!round.may_continue()?).then(|| round.question());
    match question {
        Some(question) if can_all_wait_at_a_gate(&dependents)? => {
            for dependent in &dependents {
                hold_at(conn, dependent, &question)?;
            }
            Ok(())
        }
        question => {
            let fix = round.add_fix(question)?;
            let next = round.add_next_review(&fix)?;
            for dependent in &dependents {
                dependent.also_wait_for(conn, std::slice::from_ref(&next))?;
            }
            Ok(())
        }
    }
}

impl<'a> Round<'a> {
    fn open(conn: &'a Connection, review: &'a Task, report: &'a Report) -> Result<Round<'a>> {
        let short = review.short();
        let spec = facts_of(review)
            .review_loop
            .with_context(|| format!("{short} has no Loop"))?;
        let (workflow, phase) = review
            .phase
            .as_deref()
            .and_then(|phase| phase.split_once('/'))
            .with_context(|| format!("{short} has a Loop, but no Phase"))?;
        record_round(conn, &review.task_id, &spec.fix, spec.max_rounds, 1)?;
        let number = conn.query_row(
            "SELECT round FROM task_loops WHERE review_task_id = ?1",
            [&review.task_id],
            |r| r.get(0),
        )?;
        let copy = evidence::write_evidence(
            &evidence::root_of(conn)?,
            &report_copy(&review.task_id),
            report.text.as_bytes(),
        )
        .context("keeping the review report")?;
        Ok(Round {
            conn,
            run: runs::get(conn, &review.run_id)?,
            review,
            fix: spec.fix,
            max_rounds: spec.max_rounds,
            workflow,
            phase,
            number,
            report,
            copy: copy.path,
        })
    }

    fn may_continue(&self) -> Result<bool> {
        if self.number >= i64::from(self.max_rounds) {
            return Ok(false);
        }
        let Some(earlier) = &self.review.supersedes_task_id else {
            return Ok(true);
        };
        let copy = evidence::root_of(self.conn)?.join(report_copy(earlier));
        let before = read_if_there(&copy)?;
        Ok(before.is_none_or(|text| open_findings(&self.report.text) < open_findings(&text)))
    }

    fn question(&self) -> String {
        let rounds = if self.number == 1 { "round" } else { "rounds" };
        format!(
            "Phase {} still asks for changes after {} {rounds}. Continue?",
            self.phase, self.number
        )
    }

    fn fix_phases(&self) -> Result<Vec<Vec<Task>>> {
        let all = tasks::of_run(self.conn, &self.run.run_id)?;
        let phases: Vec<Vec<Task>> = self
            .fix
            .iter()
            .map(|id| {
                let phase = format!("{}/{id}", self.workflow);
                all.iter()
                    .filter(|t| t.phase.as_ref() == Some(&phase))
                    .filter(|t| t.status != TaskStatus::Cancelled.as_str())
                    .filter(|t| {
                        t.task_file.as_deref() != Some(ONE_OFF_TICKET) || teams::is_member(t)
                    })
                    .cloned()
                    .collect()
            })
            .filter(|tasks: &Vec<Task>| !tasks.is_empty())
            .collect();
        Ok(phases)
    }

    fn add_fix(&self, question: Option<String>) -> Result<Task> {
        let phases = self.fix_phases()?;
        let has_teammate = |t: &&Task| t.primary_persona.as_deref() != Some(NO_TEAMMATE);
        let Some(model) = phases.iter().flatten().find(has_teammate) else {
            bail!(
                "{} asks for changes, but the run has no task of its fix phases {}",
                self.review.short(),
                self.fix.join(", ")
            );
        };
        let mut own = BTreeSet::new();
        for task in phases.iter().flatten() {
            own.extend(tasks::changed_files(self.conn, &task.task_id)?);
            if facts_of(task).fan_out.is_none() && has_teammate(&task) {
                own.extend(tasks::files(self.conn, &task.task_id, FileMode::Own)?);
            }
        }
        let mut fix = like(self.conn, model)?;
        fix.title = format!(
            "Fix phase {} after round {} of phase {}",
            model.phase.as_deref().unwrap_or_default(),
            self.number,
            self.phase
        );
        fix.task_file = ONE_OFF_TICKET.to_string();
        fix.own = own.into_iter().collect();
        fix.ticket_snapshot = Some(self.fix_ticket(&fix, &facts_of(model)));
        fix.gate = question.map(GateSpec::from);
        tasks::add(self.conn, &self.run, &fix, Actor::Horch)
    }

    fn fix_ticket(&self, fix: &NewTask, model: &TicketFacts) -> String {
        let findings: Vec<&str> = findings(&self.report.text).collect();
        format!(
            "# {title}\n\n{fields}\n\n## Goal\n\n\
             Close each open finding of the report of {review}: `{report}`. \
             Then make again each output that a later phase built from the files that you change, \
             for example a rendered video.\n\n\
             ## Open findings\n\n{findings}\n\n\
             ## Done when\n\nEach finding is closed, and the Check passes.\n",
            title = fix.title,
            fields = field_block(fix, model).join("\n"),
            review = self.review.short(),
            report = self.copy.display(),
            findings = findings.join("\n"),
        )
    }

    fn add_next_review(&self, fix: &Task) -> Result<Task> {
        let ticket = self.review.ticket_snapshot.as_deref().unwrap_or_default();
        let first = ticket.split(EARLIER_ROUND).next().unwrap_or_default();
        let mut next = like(self.conn, self.review)?;
        next.blocked_by = vec![fix.task_id.clone()];
        next.supersedes_task_id = Some(self.review.task_id.clone());
        next.ticket_snapshot = Some(format!(
            "{first}\n{EARLIER_ROUND}\n\
             This is round {round}. {fix} answers the findings of round {before}: `{report}`. \
             Review the work again and write the whole report again. \
             Write an earlier finding that is still open as an open line `{OPEN_FINDING}`.\n",
            first = first.trim_end(),
            round = self.number + 1,
            fix = fix.short(),
            before = self.number,
            report = self.copy.display(),
        ));
        let next = tasks::add(self.conn, &self.run, &next, Actor::Horch)?;
        let round = self.number + 1;
        record_round(self.conn, &next.task_id, &self.fix, self.max_rounds, round)?;
        Ok(next)
    }
}

pub(super) fn fix_before_review(conn: &Connection, task_id: &str) -> Result<Option<String>> {
    optional(conn.query_row(
        "SELECT fix.task_id FROM task_loops
         JOIN tasks review ON review.task_id = task_loops.review_task_id
         JOIN task_deps ON task_deps.task_id = review.task_id
         JOIN tasks fix ON fix.task_id = task_deps.blocked_by AND fix.seq < review.seq
         WHERE review.task_id = ?1 AND task_loops.round > 1
         ORDER BY fix.seq DESC LIMIT 1",
        [task_id],
        |r| r.get(0),
    ))
}

fn report_copy(review_task_id: &str) -> PathBuf {
    Path::new(review_task_id).join("review-report.md")
}

fn record_round(
    conn: &Connection,
    task_id: &str,
    fix: &[String],
    max_rounds: u8,
    round: i64,
) -> Result<()> {
    conn.execute(
        "INSERT OR IGNORE INTO task_loops (review_task_id, fix_phases, max_rounds, round)
         VALUES (?1, ?2, ?3, ?4)",
        params![task_id, util::json_list(fix), max_rounds, round],
    )?;
    Ok(())
}

pub(super) fn like(conn: &Connection, task: &Task) -> Result<NewTask> {
    let primary = task.primary_persona.as_deref().unwrap_or_default();
    let file = task.task_file.as_deref().unwrap_or_default();
    let shared = task.worktree_mode == WorktreeMode::Shared.as_str();
    Ok(NewTask {
        issue_url: task.issue_url.clone(),
        spec_ref: task.spec_ref.clone(),
        fallback: task.fallback_persona.clone(),
        phase: task.phase.clone(),
        parallel: task.parallel,
        priority: task.priority,
        wave: task.wave,
        worktree_mode: if shared {
            WorktreeMode::Shared
        } else {
            WorktreeMode::Worktree
        },
        land_check: task.land_check.clone(),
        kind: TaskKind::parse(&task.kind)?,
        own: tasks::files(conn, &task.task_id, FileMode::Own)?,
        no_touch: tasks::files(conn, &task.task_id, FileMode::DoNotTouch)?,
        work_kind: task.work_kind.as_deref().map(WorkKind::parse).transpose()?,
        review_mode: task
            .review_mode
            .as_deref()
            .map(ReviewMode::parse)
            .transpose()?,
        check_none: task.check_none,
        skills: task.skills.clone(),
        category: task.category.as_deref().map(Category::parse).transpose()?,
        ..NewTask::work(&task.title, file, primary)
    })
}

fn field_block(new: &NewTask, model: &TicketFacts) -> Vec<String> {
    let ticked = |items: &[String]| format!("`{}`", items.join("`, `"));
    let list = |name: &str, items: &[String]| {
        (!items.is_empty()).then(|| format!("**{name}:** {}", ticked(items)))
    };
    let fallback = new.fallback.as_ref();
    let check = match &new.land_check {
        Some(check) => Some(format!("`{check}`")),
        None => new.check_none.then(|| "none".to_string()),
    };
    let own: Vec<String> = new
        .own
        .iter()
        .map(|path| match path.ends_with('/') {
            true => format!("`{path}` (output of a fix phase)"),
            false => format!("`{path}`"),
        })
        .collect();
    [
        Some(format!("<!-- horch-ticket: {TICKET_VERSION} -->")),
        Some(format!(
            "**Persona:** primary `{}`{} · **Parallel:** {}",
            new.primary,
            fallback.map_or(String::new(), |f| format!(", fallback `{f}`")),
            if new.parallel { "yes" } else { "no" }
        )),
        (model.runs_on != RunsOn::default()).then(|| model.runs_on.to_string()),
        new.work_kind.map(|kind| format!("**Kind:** {kind}")),
        new.category
            .map(|category| format!("**Category:** {}", category.as_str())),
        new.review_mode.map(|mode| format!("**Review:** {mode}")),
        check.map(|check| format!("**Check:** {check}")),
        list("Skills", &new.skills),
        (!own.is_empty()).then(|| format!("**Own:** {}", own.join(", "))),
        list("Do not touch", &new.no_touch),
        new.phase
            .as_ref()
            .map(|phase| format!("**Phase:** `{phase}`")),
        list("Reviewers", &model.reviewers),
    ]
    .into_iter()
    .flatten()
    .collect()
}

fn can_all_wait_at_a_gate(dependents: &[Task]) -> Result<bool> {
    for task in dependents {
        let has_another_hold = task.held_reason.is_some() && !task.is_gate_hold();
        if task.status()? != TaskStatus::Queued || has_another_hold {
            return Ok(false);
        }
    }
    Ok(!dependents.is_empty())
}

fn hold_at(conn: &Connection, task: &Task, question: &str) -> Result<()> {
    let question = task.gate_question().map_or(question.to_string(), |own| {
        format!("{question} Then the gate of the task: {own}")
    });
    conn.execute(
        "UPDATE tasks SET held_reason = ?2, updated_at = ?3 WHERE task_id = ?1",
        params![
            task.task_id,
            format!("{}{question}", HeldReason::GATE_PREFIX),
            util::now()
        ],
    )?;
    conn.execute("DELETE FROM task_gates WHERE task_id = ?1", [&task.task_id])?;
    util::event(
        conn,
        &About {
            run: Some(&task.run_id),
            task: Some(&task.task_id),
            worker: None,
        },
        Actor::Horch,
        EventKind::Note,
        &format!("{} waits at an operator gate: {question}", task.short()),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::taskledger::finish::{complete, complete_with_outputs};
    use crate::taskledger::model::RunFileKind;
    use crate::taskledger::runs::NewRun;
    use crate::taskledger::status::unsettled;
    use crate::taskledger::tasks::{ClaimOutcome, GateAnswer};
    use crate::taskledger::workers::{self, NewWorker};
    use crate::taskledger::Store;
    use crate::workflows::catalog::WorkflowCatalog;
    use crate::workflows::plan::{plan, render_ticket, PlanOptions};
    use crate::workflows::schema::Workflow;

    const ACCEPT: &str = "# Review\n\n- [x] a\n\nVerdict: accept\n";

    fn changes(open: usize) -> String {
        format!(
            "# Review\n\n{}\nVerdict: changes\n",
            "- [ ] fix this\n".repeat(open)
        )
    }

    fn ticket(fields: &str) -> String {
        format!("# 01: A\n\n<!-- horch-ticket: 1 -->\n**Persona:** primary `dev`\n{fields}\n\n## Goal\n\nG.\n")
    }

    struct World {
        dir: tempfile::TempDir,
        store: Store,
        run: Run,
    }

    impl World {
        fn new(max: u8) -> World {
            let mut w = World::empty();
            w.add("build", |new| {
                new.phase = Some("wf-a/04".into());
                new.own = vec!["src/a.rs".into()];
                new.skills = vec!["tdd".into()];
                new.review_mode = Some(ReviewMode::Full);
                new.land_check = Some("cargo test".into());
            });
            w.end("T-1");
            w.add("review", |new| {
                new.primary = "reviewer".into();
                new.phase = Some("wf-a/09".into());
                new.ticket_snapshot = Some(ticket(&format!(
                    "**Own:** `docs/review.md`\n**Phase:** `wf-a/09`\n**Loop:** fix `03`, `04`, `05` · max {max}"
                )));
            });
            w
        }

        fn empty() -> World {
            let dir = tempfile::tempdir().unwrap();
            let mut store = Store::open(&dir.path().join("ledger.sqlite3")).unwrap();
            let new_run = NewRun {
                slug: "r1".into(),
                run_branch: Some("fleet/r1".into()),
                ..Default::default()
            };
            let run = store
                .immediate(|tx| runs::create(tx, dir.path(), &new_run))
                .unwrap();
            store
                .conn()
                .execute("UPDATE runs SET finish_steps = '[]'", [])
                .unwrap();
            World { dir, store, run }
        }

        fn add(&mut self, title: &str, edit: impl Fn(&mut NewTask)) -> Task {
            let mut new = NewTask::work(title, &format!("t/{title}.md"), "dev");
            edit(&mut new);
            let run = &self.run;
            self.store
                .immediate(|tx| tasks::add(tx, run, &new, Actor::Orchestrator))
                .unwrap()
        }

        fn add_after(&mut self, title: &str) -> Task {
            self.add(title, |new| new.blocked_by = vec!["T-2".into()])
        }

        fn task(&self, key: &str) -> Task {
            tasks::resolve(self.store.conn(), &self.run.run_id, key).unwrap()
        }

        fn end(&self, key: &str) {
            self.set(key, TaskStatus::Done);
        }

        fn set(&self, key: &str, status: TaskStatus) {
            self.store
                .conn()
                .execute(
                    "UPDATE tasks SET status = ?2 WHERE task_id = ?1",
                    [self.task(key).task_id.as_str(), status.as_str()],
                )
                .unwrap();
        }

        fn changed(&self, task: &Task, paths: &[&str]) {
            for path in paths {
                self.store
                    .conn()
                    .execute(
                        "INSERT INTO task_changed_files (task_id, worker_id, path) VALUES (?1, 'w', ?2)",
                        [task.task_id.as_str(), path],
                    )
                    .unwrap();
            }
        }

        fn claim(&mut self, key: &str) -> String {
            let task = self.task(key);
            let new = NewWorker {
                run_id: self.run.run_id.clone(),
                persona: task.claimable_by.unwrap(),
                target_task_id: Some(task.task_id),
                ..Default::default()
            };
            self.store
                .immediate(|tx| {
                    let worker = workers::insert(tx, &new)?;
                    let claimed = tasks::claim(tx, &worker)?;
                    assert!(matches!(claimed, ClaimOutcome::Claimed(_)), "{key}");
                    Ok(worker)
                })
                .unwrap()
        }

        fn report(&self, text: &str) -> PathBuf {
            let path = self.dir.path().join("review.md");
            std::fs::write(&path, text).unwrap();
            path
        }

        fn review(&mut self, key: &str, text: &str) -> Result<()> {
            let worker = self.claim(key);
            let report = self.report(text);
            complete_with_outputs(&mut self.store, &worker, "reviewed", None, &[report]).map(drop)
        }

        fn count(&self) -> usize {
            tasks::of_run(self.store.conn(), &self.run.run_id)
                .unwrap()
                .len()
        }

        fn startable(&self) -> Vec<String> {
            tasks::startable(self.store.conn(), &self.run.run_id)
                .unwrap()
                .iter()
                .map(Task::short)
                .collect()
        }

        fn waits_for(&self, key: &str) -> Vec<String> {
            tasks::blockers(self.store.conn(), &self.task(key).task_id)
                .unwrap()
                .iter()
                .map(Task::short)
                .collect()
        }

        fn round(&self, key: &str) -> i64 {
            self.store
                .conn()
                .query_row(
                    "SELECT round FROM task_loops WHERE review_task_id = ?1",
                    [self.task(key).task_id],
                    |r| r.get(0),
                )
                .unwrap()
        }

        fn second_round(max: u8, open: usize) -> World {
            let mut w = World::new(max);
            w.add_after("ship");
            w.review("T-2", &changes(2)).unwrap();
            w.end("T-4");
            w.review("T-5", &changes(open)).unwrap();
            w
        }
    }

    #[test]
    fn a_verdict_is_the_last_line_of_the_report() {
        for word in ["accept", "PASS", "go"] {
            let text = format!("a\nVerdict: changes\nVerdict: {word}\n");
            assert_eq!(verdict_of(&text).unwrap(), Verdict::Accept, "{word}");
        }
        for word in ["changes", "HOLD", "no-go"] {
            let text = format!("Verdict: {word}\n");
            assert_eq!(verdict_of(&text).unwrap(), Verdict::Changes, "{word}");
        }
        for text in [
            "",
            "Verdict: not-run\n",
            "Verdict: maybe\n",
            "Verdict: accept\nend\n",
        ] {
            assert!(verdict_of(text).is_err(), "{text}");
        }
    }

    #[test]
    fn an_open_finding_is_an_unticked_line_with_or_without_an_indent() {
        assert_eq!(open_findings("- [ ] a\n- [x] b\n  - [ ] c\n- [ ] d\n"), 3);
    }

    #[test]
    fn a_review_that_did_not_run_is_not_done() {
        for text in ["# Review\n\nVerdict: not-run\n", "# Review\n"] {
            let mut w = World::new(3);
            w.add_after("ship");
            assert!(w.review("T-2", text).is_err(), "{text}");
            assert_eq!(w.task("T-2").status, "running");
            assert!(w.startable().is_empty());
        }
    }

    #[test]
    fn a_verdict_that_disagrees_with_its_findings_is_not_done() {
        let accepts_with_open = "- [ ] a\nVerdict: accept\n";
        for text in [accepts_with_open, "- [x] a\nVerdict: changes\n"] {
            let mut w = World::new(3);
            let refused = format!("{:#}", w.review("T-2", text).unwrap_err());
            assert!(refused.contains("open finding"), "{refused}");
            assert_eq!(w.task("T-2").status, "running");
        }
    }

    #[test]
    fn an_accept_frees_the_dependents_and_adds_no_task() {
        let mut w = World::new(3);
        w.add_after("ship");
        w.review("T-2", ACCEPT).unwrap();
        assert_eq!(w.count(), 3);
        assert_eq!(w.startable(), ["T-3"]);
    }

    #[test]
    fn changes_add_a_fix_and_a_new_review_that_the_dependents_wait_for() {
        let mut w = World::new(3);
        w.add_after("ship");
        w.review("T-2", &changes(2)).unwrap();
        assert_eq!(w.task("T-2").status, "done");
        assert_eq!(w.startable(), ["T-4"]);
        assert_eq!(w.waits_for("T-5"), ["T-4"]);
        assert_eq!(w.waits_for("T-3"), ["T-2", "T-5"]);
        assert_eq!((w.round("T-2"), w.round("T-5")), (1, 2));
        w.end("T-4");
        assert_eq!(w.startable(), ["T-5"]);
    }

    #[test]
    fn the_fix_takes_the_teammate_and_the_files_of_the_first_active_fix_phase() {
        let mut w = World::new(3);
        let cancelled = w.add("old", |new| new.phase = Some("wf-a/03".into()));
        w.set(&cancelled.short(), TaskStatus::Cancelled);
        w.add("film", |new| {
            new.primary = "filmer".into();
            new.phase = Some("wf-a/05".into());
            new.own = vec!["film/".into()];
        });
        w.add("other", |new| {
            new.phase = Some("wf-b/04".into());
            new.own = vec!["other.rs".into()];
        });
        w.review("T-2", &changes(1)).unwrap();
        let fix = w.task("T-6");
        assert_eq!(fix.primary_persona.as_deref(), Some("dev"));
        assert_eq!(fix.skills, ["tdd"]);
        assert_eq!(fix.review_mode.as_deref(), Some("full"));
        assert_eq!(fix.land_check.as_deref(), Some("cargo test"));
        assert_eq!(fix.phase.as_deref(), Some("wf-a/04"));
        let own = tasks::files(w.store.conn(), &fix.task_id, FileMode::Own).unwrap();
        assert_eq!(own, ["film/", "src/a.rs"]);
    }

    #[test]
    fn the_fix_runs_on_what_the_ticket_of_the_fix_phase_names() {
        let mut w = World::empty();
        let runs_on = "**Runs on:** primary harness `codex` model `sol`, fallback model `sonnet`";
        w.add("build", |new| {
            new.fallback = Some("dev".into());
            new.phase = Some("wf-a/04".into());
            new.ticket_snapshot = Some(ticket(runs_on));
        });
        w.end("T-1");
        w.add("review", |new| {
            new.phase = Some("wf-a/09".into());
            new.ticket_snapshot = Some(ticket("**Phase:** `wf-a/09`\n**Loop:** fix `04` · max 3"));
        });
        w.review("T-2", &changes(1)).unwrap();
        let fix = w.task("T-3");
        assert_eq!(fix.run_choice().model.as_deref(), Some("sol"));
        let text = fix.ticket_snapshot.unwrap();
        assert_eq!(text.lines().find(|l| l.contains("Runs on")), Some(runs_on));
    }

    #[test]
    fn the_ticket_of_the_fix_follows_the_format_and_holds_the_findings() {
        let mut w = World::new(3);
        w.review("T-2", &changes(2)).unwrap();
        let fix = w.task("T-3");
        let text = fix.ticket_snapshot.as_deref().unwrap();
        let catalog = crate::skills::SkillCatalog::bundled().unwrap();
        let problems = map::ticket_problems(text, &catalog);
        assert!(
            problems.iter().all(|(_, p)| p.contains("Kind")),
            "{problems:?}\n{text}"
        );
        assert_eq!(open_findings(text), 2);
        let facts = map::ticket_facts(text);
        assert_eq!(facts.workflow_phase.as_deref(), Some("wf-a/04"));
        assert_eq!(facts.own, ["src/a.rs"]);
        let report = text.split('`').find(|p| p.ends_with("review-report.md"));
        let kept = std::fs::read_to_string(report.unwrap()).unwrap();
        assert_eq!(kept, changes(2));
    }

    #[test]
    fn the_fix_of_a_fan_out_phase_owns_the_files_of_its_expanded_tickets() {
        let mut w = World::empty();
        w.add("slices", |new| {
            new.phase = Some("wf-a/04".into());
            new.primary = "lead".into();
            new.own = vec!["src/".into()];
            new.ticket_snapshot = Some(ticket("**Fan-out:** `x/MAP.md`\n**Team:** `dev`"));
        });
        w.end("T-1");
        w.add("review", |new| {
            new.phase = Some("wf-a/09".into());
            new.ticket_snapshot = Some(ticket("**Loop:** fix `04` · max 2"));
        });
        for name in ["a", "b"] {
            w.add(name, |new| {
                new.phase = Some("wf-a/04".into());
                new.own = vec![format!("src/{name}.rs")];
            });
        }
        w.review("T-2", &changes(1)).unwrap();
        let fix = w.task("T-5");
        assert_eq!(fix.primary_persona.as_deref(), Some("lead"));
        let own = tasks::files(w.store.conn(), &fix.task_id, FileMode::Own).unwrap();
        assert_eq!(own, ["src/a.rs", "src/b.rs"]);
    }

    #[test]
    fn the_fix_owns_the_document_and_each_source_file_that_its_phase_changed() {
        let mut w = World::empty();
        let build = w.add("build", |new| {
            new.phase = Some("wf-a/04".into());
            new.own = vec!["docs/report.md".into()];
        });
        let other = w.add("other", |new| new.phase = Some("wf-a/02".into()));
        w.changed(&build, &["docs/report.md", "src/app.mjs"]);
        w.changed(&other, &["src/other.mjs"]);
        w.end("T-1");
        w.add("review", |new| {
            new.phase = Some("wf-a/09".into());
            new.ticket_snapshot = Some(ticket("**Loop:** fix `04` · max 2"));
        });
        w.review("T-3", &changes(1)).unwrap();
        let fix = w.task("T-4");
        let own = tasks::files(w.store.conn(), &fix.task_id, FileMode::Own).unwrap();
        assert_eq!(own, ["docs/report.md", "src/app.mjs"]);
        assert_eq!(facts_of(&fix).own, own);
    }

    #[test]
    fn the_fix_of_a_team_goes_to_a_member_and_never_to_the_orchestrator() {
        let mut w = World::empty();
        w.add("team", |new| {
            new.phase = Some("wf-a/04".into());
            new.primary = NO_TEAMMATE.into();
            new.ticket_snapshot = Some(ticket("**Fan-out:** `x/MAP.md`\n**Member:** 1 x `dev`"));
        });
        w.end("T-1");
        w.add("review", |new| {
            new.phase = Some("wf-a/09".into());
            new.ticket_snapshot = Some(ticket("**Loop:** fix `04` · max 2"));
        });
        w.add("member", |new| new.phase = Some("wf-a/04".into()));
        w.review("T-2", &changes(1)).unwrap();
        assert_eq!(w.task("T-4").primary_persona.as_deref(), Some("dev"));
    }

    #[test]
    fn the_fix_of_a_team_that_horch_made_goes_to_a_member() {
        let mut w = World::empty();
        w.add("answers", |new| {
            new.phase = Some("wf-a/04".into());
            new.primary = NO_TEAMMATE.into();
            new.own = vec!["docs/answer-{member}.md".into()];
            new.ticket_snapshot = Some(
                ticket(
                    "**Kind:** report\n**Check:** none\n**Member:** 2 x `dev`\n**Teamwork:** same",
                )
                .replace("**Persona:** primary `dev`\n", "")
                .replace("G.", "Write `docs/answer-{member}.md`."),
            );
        });
        w.add("review", |new| {
            new.phase = Some("wf-a/09".into());
            new.blocked_by = vec!["T-1".into()];
            new.ticket_snapshot = Some(ticket("**Loop:** fix `04` · max 3"));
        });
        teams::make_ready(&w.store, &w.run).unwrap();
        w.end("T-3");
        w.end("T-4");
        w.review("T-2", &changes(2)).unwrap();
        let fix = w.task("T-5");
        assert_eq!(fix.primary_persona.as_deref(), Some("dev"));
        let own = tasks::files(w.store.conn(), &fix.task_id, FileMode::Own).unwrap();
        assert_eq!(own, ["docs/answer-1.md", "docs/answer-2.md"]);
        w.end("T-5");
        w.review("T-6", &changes(1)).unwrap();
        assert_eq!(w.task("T-7").primary_persona.as_deref(), Some("dev"));
    }

    #[test]
    fn a_loop_without_a_task_to_fix_leaves_the_review_running() {
        let mut w = World::new(3);
        w.add_after("ship");
        w.set("T-1", TaskStatus::Cancelled);
        let refused = w.review("T-2", &changes(1)).unwrap_err().to_string();
        assert!(refused.contains("03, 04, 05"), "{refused}");
        assert_eq!(w.task("T-2").status, "running");
        assert_eq!(w.count(), 3);
        assert!(w.startable().is_empty());
    }

    #[test]
    fn the_new_review_is_the_same_ticket_in_a_new_session() {
        let w = World::second_round(3, 1);
        let (first, second, third) = (w.task("T-2"), w.task("T-5"), w.task("T-7"));
        for next in [&second, &third] {
            assert_eq!(next.title, first.title);
            assert_eq!(next.task_file, first.task_file);
            assert_eq!(next.primary_persona, first.primary_persona);
            assert_eq!(next.phase, first.phase);
            let text = next.ticket_snapshot.as_deref().unwrap();
            assert_eq!(text.matches(EARLIER_ROUND).count(), 1, "{text}");
            assert_eq!(facts_of(next).review_loop, facts_of(&first).review_loop);
        }
        assert_eq!(second.supersedes_task_id, Some(first.task_id));
        assert_eq!(third.supersedes_task_id, Some(second.task_id));
        assert_eq!(third.current_worker_id, None);
        assert_eq!(w.round("T-7"), 3);
    }

    #[test]
    fn the_round_limit_holds_the_dependents_and_adds_no_fix() {
        let mut w = World::new(1);
        w.add_after("ship");
        w.review("T-2", &changes(1)).unwrap();
        assert_eq!(w.count(), 3);
        assert_eq!(
            w.task("T-3").held_reason.as_deref(),
            Some("gate: Phase 09 still asks for changes after 1 round. Continue?")
        );
        assert!(w.startable().is_empty());
    }

    #[test]
    fn a_round_with_no_fewer_findings_than_before_stops_the_loop() {
        for open in [2, 3] {
            let w = World::second_round(5, open);
            assert_eq!(w.count(), 5, "{open}");
            assert_eq!(
                w.task("T-3").gate_question(),
                Some("Phase 09 still asks for changes after 2 rounds. Continue?")
            );
        }
    }

    #[test]
    fn a_round_with_fewer_findings_continues() {
        let w = World::second_round(3, 1);
        assert_eq!(w.count(), 7);
        assert_eq!(w.task("T-3").held_reason, None);
        assert_eq!(w.waits_for("T-3"), ["T-2", "T-5", "T-7"]);
        assert_eq!(w.startable(), ["T-6"]);
        let own = tasks::files(w.store.conn(), &w.task("T-6").task_id, FileMode::Own).unwrap();
        assert_eq!(own, ["src/a.rs"]);
    }

    #[test]
    fn the_last_phase_at_its_limit_keeps_the_run_unsettled() {
        let mut w = World::new(1);
        w.review("T-2", &changes(1)).unwrap();
        let fix = w.task("T-3");
        assert_eq!(
            fix.gate_question(),
            Some("Phase 09 still asks for changes after 1 round. Continue?")
        );
        assert_eq!(w.waits_for("T-4"), ["T-3"]);
        assert!(w.startable().is_empty());
        let open = unsettled(w.store.conn(), &w.run.run_id).unwrap();
        assert!(!open.is_empty());
    }

    #[test]
    fn a_dependent_keeps_its_own_gate_question_and_loses_its_default() {
        let mut w = World::new(1);
        w.add("demo", |new| {
            new.blocked_by = vec!["T-2".into()];
            new.gate = Some(GateSpec {
                default: Some(GateAnswer::Yes),
                timeout_s: Some(30),
                ..GateSpec::from("Create a video?")
            });
        });
        w.review("T-2", &changes(1)).unwrap();
        let demo = w.task("T-3");
        let question = demo.gate_question().unwrap();
        assert!(question.starts_with("Phase 09 still asks"), "{question}");
        assert!(question.ends_with("Create a video?"), "{question}");
        let defaults: i64 = w
            .store
            .conn()
            .query_row("SELECT count(*) FROM task_gates", [], |r| r.get(0))
            .unwrap();
        assert_eq!(defaults, 0);
    }

    #[test]
    fn a_dependent_that_the_operator_holds_keeps_that_hold() {
        let mut w = World::new(1);
        let ship = w.add_after("ship");
        w.store
            .immediate(|tx| tasks::hold(tx, &ship, "wait for legal"))
            .unwrap();
        w.review("T-2", &changes(1)).unwrap();
        assert_eq!(
            w.task("T-3").held_reason.as_deref(),
            Some("operator: wait for legal")
        );
    }

    #[test]
    fn a_dependent_that_the_operator_releases_does_not_start_on_refused_work() {
        let mut w = World::new(1);
        let ship = w.add_after("ship");
        w.add_after("announce");
        w.store
            .immediate(|tx| tasks::hold(tx, &ship, "wait for legal"))
            .unwrap();
        w.review("T-2", &changes(1)).unwrap();
        let fix = w.task("T-5");
        assert_eq!(
            fix.gate_question(),
            Some("Phase 09 still asks for changes after 1 round. Continue?")
        );
        for dependent in ["T-3", "T-4"] {
            assert_eq!(w.waits_for(dependent), ["T-2", "T-6"], "{dependent}");
        }
        let held = w.task("T-3");
        w.store
            .immediate(|tx| tasks::requeue_by_operator(tx, &held, "legal agreed"))
            .unwrap();
        assert!(w.startable().is_empty(), "{:?}", w.startable());
    }

    #[test]
    fn an_unlanded_review_does_not_advance_the_loop() {
        let mut w = World::new(3);
        let worker = w.claim("T-2");
        complete(&mut w.store, &worker, "stopped", Some("no access")).unwrap();
        assert_eq!(w.count(), 2);
    }

    #[test]
    fn a_ticket_without_a_loop_needs_no_verdict() {
        let mut w = World::empty();
        w.add("notes", |new| {
            new.ticket_snapshot = Some(ticket("**Kind:** report"));
        });
        w.review("T-1", "no verdict here\n").unwrap();
        assert_eq!(w.task("T-1").status, "done");
        assert_eq!(w.count(), 1);
    }

    #[test]
    fn a_report_that_landed_is_read_from_the_run_branch() {
        let mut w = World::new(3);
        let root = w.dir.path().canonicalize().unwrap();
        std::fs::create_dir_all(root.join("docs")).unwrap();
        std::fs::write(root.join("docs/review.md"), changes(2)).unwrap();
        for args in [
            &["init", "-q", "-b", "fleet/r1"][..],
            &["add", "docs/review.md"],
            &[
                "-c",
                "user.name=t",
                "-c",
                "user.email=t@example.com",
                "-c",
                "commit.gpgsign=false",
                "commit",
                "-q",
                "-m",
                "r",
            ],
        ] {
            Git::new("git").run(&root, args).unwrap();
        }
        std::fs::write(root.join("docs/review.md"), ACCEPT).unwrap();
        let worker = w.claim("T-2");
        complete(&mut w.store, &worker, "reviewed", None).unwrap();
        assert_eq!(w.count(), 4);
        assert_eq!(
            open_findings(w.task("T-3").ticket_snapshot.as_deref().unwrap()),
            2
        );
    }

    const REPORT: &str = "ai_docs/feature/08-security.md";

    fn planned_loop_tickets(workflow: &Workflow) -> Vec<String> {
        let ids = workflow.phases.iter().map(|phase| phase.id.clone());
        let answers = workflow.fire.answers.iter();
        let options = PlanOptions {
            answers: answers.map(|(id, a)| (id.clone(), a.0.clone())).collect(),
            include: ids.collect(),
            repo_check: Some("cargo test".into()),
            ..PlanOptions::default()
        };
        let last = WorkflowCatalog::bundled().final_steps().unwrap();
        let plan = plan(workflow, &last, &options).unwrap();
        let reviews = plan.tickets.iter().filter(|t| t.review_loop.is_some());
        reviews
            .map(|t| render_ticket(&plan.id, "source", t, Path::new("/plans/request.md")))
            .collect()
    }

    fn with_loop_reports_in_ai_docs(mut workflow: Workflow) -> Workflow {
        for phase in &mut workflow.phases {
            if phase.review_loop.is_some() {
                for path in &mut phase.artifact {
                    *path = path.replacen("docs/", "ai_docs/", 1);
                }
            }
        }
        workflow
    }

    fn world_with_a_planned_review() -> World {
        let workflow = WorkflowCatalog::bundled().load("wf-new-feature").unwrap();
        let tickets = planned_loop_tickets(&with_loop_reports_in_ai_docs(workflow));
        let review = tickets.iter().find(|text| text.contains(REPORT)).unwrap();
        let mut w = World::empty();
        w.add("build", |new| new.phase = Some("wf-new-feature/06".into()));
        w.end("T-1");
        w.add("review", |new| {
            new.phase = Some("wf-new-feature/08".into());
            new.ticket_snapshot = Some(review.clone());
        });
        w
    }

    fn write_report(checkout: &Path, text: &str) {
        let path = checkout.join(REPORT);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }

    fn add_worktree(w: &World, status: &str) -> PathBuf {
        let path = w.dir.path().join("worktree");
        w.store
            .conn()
            .execute(
                "INSERT INTO worktrees (worktree_id, task_id, repo_root, path, branch, base, status, created_at)
                 VALUES ('wt', ?1, ?2, ?3, 'b', 'main', ?4, '2026-12-28T00:00:00Z')",
                params![
                    w.task("T-2").task_id,
                    w.run.project_root,
                    path.to_string_lossy(),
                    status
                ],
            )
            .unwrap();
        path
    }

    fn open_findings_after_done(w: &mut World) -> usize {
        let worker = w.claim("T-2");
        complete(&mut w.store, &worker, "reviewed", None).unwrap();
        open_findings(w.task("T-3").ticket_snapshot.as_deref().unwrap())
    }

    #[test]
    fn a_planned_review_reads_its_ai_docs_report_in_the_main_checkout() {
        let mut w = world_with_a_planned_review();
        write_report(w.dir.path(), &changes(2));
        assert_eq!(open_findings_after_done(&mut w), 2);
    }

    #[test]
    fn the_ai_docs_report_in_the_worktree_comes_before_an_old_one_in_the_main_checkout() {
        let mut w = world_with_a_planned_review();
        write_report(w.dir.path(), &changes(1));
        write_report(&add_worktree(&w, "open"), &changes(2));
        assert_eq!(open_findings_after_done(&mut w), 2);
    }

    #[test]
    fn the_ai_docs_report_of_a_removed_worktree_is_read_from_its_kept_copy() {
        let mut w = world_with_a_planned_review();
        write_report(w.dir.path(), &changes(1));
        let original = add_worktree(&w, "cleaned").join(REPORT);
        let root = evidence::root_of(w.store.conn()).unwrap();
        let kept = Path::new("kept/08-security.md");
        let copy = evidence::write_evidence(&root, kept, changes(2).as_bytes()).unwrap();
        evidence::record_run_file(
            w.store.conn(),
            &evidence::NewRunFile {
                run_id: &w.run.run_id,
                task_id: Some(&w.task("T-2").task_id),
                worker_id: None,
                kind: RunFileKind::Report,
                original_path: &original,
                evidence_path: Some(&copy.path),
                sha256: &copy.sha256,
            },
        )
        .unwrap();
        assert_eq!(open_findings_after_done(&mut w), 2);
    }

    #[test]
    fn each_planned_loop_of_a_bundled_workflow_has_a_report_in_docs_and_in_ai_docs() {
        let catalog = WorkflowCatalog::bundled();
        let mut without_report = Vec::new();
        for id in catalog.ids() {
            let workflow = catalog.load(&id).unwrap();
            let loops = workflow.phases.iter().filter(|p| p.review_loop.is_some());
            let loops = loops.count();
            let moved = with_loop_reports_in_ai_docs(workflow.clone());
            for (place, workflow) in [("as bundled", workflow), ("in ai_docs", moved)] {
                let tickets = planned_loop_tickets(&workflow);
                assert_eq!(tickets.len(), loops, "{id}");
                let missing = tickets
                    .iter()
                    .filter(|text| report_path(&map::ticket_facts(text)).is_none());
                without_report.extend(missing.map(|_| format!("{id} {place}")));
            }
        }
        assert_eq!(without_report, Vec::<String>::new());
    }
}
