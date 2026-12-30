use anyhow::{anyhow, bail, Context, Result};
use rusqlite::{params, Connection};

use super::approval::Approval;
use super::{add_many, blockers, gate, get, refuse_queued, NewTask, Task};
use crate::taskledger::finish::group::waits_for_no_task;
use crate::taskledger::gates::{self, AnsweredBy, Release};
use crate::taskledger::map::runs_on::{RunsOn, NAME as RUNS_ON};
use crate::taskledger::map::{self, TicketFacts, TICKET_VERSION};
use crate::taskledger::model::{Actor, EventKind, ReviewMode, TaskStatus, MAX_TASK_SKILLS};
use crate::taskledger::runs::Run;
use crate::taskledger::sql_words::{self, word};
use crate::taskledger::teams::{self, Team};
use crate::taskledger::util::{self, About};

#[derive(Debug)]
pub struct Expanded {
    pub placeholder: Task,
    pub tasks: Vec<Task>,
    pub raised: Vec<Raised>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Raised {
    pub ticket: String,
    pub from: ReviewMode,
    pub to: ReviewMode,
}

struct Expansion {
    placeholder: Task,
    reviewers: Vec<String>,
    team: Option<Team>,
    opened: Vec<Release>,
    by: Actor,
}

impl Expansion {
    fn queue(
        self,
        conn: &Connection,
        run: &Run,
        mut items: Vec<(String, NewTask)>,
    ) -> Result<Expanded> {
        let placeholder = &self.placeholder;
        let floor = stored_review(placeholder.review_mode.as_deref())?;
        let mut raised = Vec::new();
        for (key, new) in &mut items {
            let from = raise_review(new, floor);
            raised.extend(from.map(|from| Raised {
                ticket: key.clone(),
                from,
                to: floor,
            }));
            new.phase.clone_from(&placeholder.phase);
            copy_fields(key, new, from.map(|_| floor), &self.reviewers)?;
            if let Some(team) = &self.team {
                join_team(key, new, placeholder, team)?;
            }
        }
        let dependents = placeholder.direct_dependents(conn)?;
        let tasks = add_many(conn, run, &items, self.by)?;
        for task in &tasks {
            for opened in &self.opened {
                gates::record_release(conn, task, opened)?;
            }
        }
        for dependent in &dependents {
            dependent.also_wait_for(conn, &tasks)?;
        }
        Ok(Expanded {
            placeholder: end_placeholder(conn, placeholder, &tasks, self.by)?,
            tasks,
            raised,
        })
    }
}

impl Task {
    pub fn expand_into(
        &self,
        conn: &Connection,
        run: &Run,
        items: Vec<(String, NewTask)>,
        answer: Option<&str>,
    ) -> Result<Expanded> {
        let placeholder = get(conn, &self.task_id)?;
        let facts = map::ticket_facts(placeholder.ticket_snapshot.as_deref().unwrap_or_default());
        refuse_placeholder(conn, &placeholder, &facts)?;
        let ticket = placeholder.ticket_snapshot.as_deref().unwrap_or_default();
        let team = teams::read(ticket).map_err(|problem| {
            anyhow!("{}: {problem}. Nothing was queued.", placeholder.short())
        })?;
        let named = team.as_ref().map_or(facts.team.clone(), Team::personas);
        refuse_items(&placeholder, &named, team.as_ref(), &items)?;
        refuse_queued(conn, &run.run_id, &items)?;
        let opened = answered_gate(conn, &placeholder, &facts, answer)?;
        let expansion = Expansion {
            placeholder,
            reviewers: facts.reviewers,
            team,
            opened: opened.into_iter().collect(),
            by: Actor::Orchestrator,
        };
        expansion.queue(conn, run, items)
    }

    pub(in crate::taskledger) fn make_team(&self, conn: &Connection, run: &Run) -> Result<Task> {
        let placeholder = get(conn, &self.task_id)?;
        refuse_closed(conn, &placeholder)?;
        let ticket = placeholder.ticket_snapshot.as_deref().unwrap_or_default();
        let team = teams::read(ticket)
            .map_err(|problem| anyhow!("{}: {problem}", placeholder.short()))?
            .with_context(|| format!("{} has no Member line", placeholder.short()))?;
        let items = teams::tickets(conn, &placeholder, &team)?;
        let expansion = Expansion {
            reviewers: map::ticket_facts(ticket).reviewers,
            team: Some(team),
            opened: gates::releases(conn, &placeholder.task_id)?,
            by: Actor::Horch,
            placeholder,
        };
        Ok(expansion.queue(conn, run, items)?.placeholder)
    }

    pub(in crate::taskledger) fn direct_dependents(&self, conn: &Connection) -> Result<Vec<Task>> {
        let mut stmt = conn.prepare(&format!(
            "SELECT t.task_id FROM task_deps d JOIN tasks t ON t.task_id = d.task_id
             WHERE d.blocked_by = ?1 AND t.status NOT IN ({ended}) ORDER BY t.seq",
            ended = sql_words::list(sql_words::TASKS_ENDED)
        ))?;
        let ids = stmt
            .query_map([&self.task_id], |r| r.get(0))?
            .collect::<rusqlite::Result<Vec<String>>>()?;
        ids.iter().map(|id| get(conn, id)).collect()
    }

    pub(in crate::taskledger) fn also_wait_for(
        &self,
        conn: &Connection,
        blockers: &[Task],
    ) -> Result<()> {
        for blocker in blockers {
            gate::wait_for(conn, &self.task_id, &blocker.task_id)?;
        }
        Ok(())
    }
}

fn refuse_placeholder(conn: &Connection, task: &Task, facts: &TicketFacts) -> Result<()> {
    let short = task.short();
    if facts.fan_out.is_none() {
        let own_way = match teams::is_made_by_horch(task) {
            true => " horch makes the tickets of this team itself when its blockers are done.",
            false => "",
        };
        bail!("{short} has no Fan-out field, so no map expands it.{own_way} Nothing was queued.");
    }
    refuse_closed(conn, task)
}

fn refuse_closed(conn: &Connection, task: &Task) -> Result<()> {
    let short = task.short();
    match task.status()? {
        TaskStatus::Queued | TaskStatus::Cancelled => {}
        TaskStatus::Done => bail!(
            "{short} is already done ({}). Nothing was queued.",
            task.summary.as_deref().unwrap_or("no summary")
        ),
        other => bail!(
            "{short} is {other}; only a queued or cancelled task expands. Nothing was queued."
        ),
    }
    if let Some(held) = task
        .held_reason
        .as_ref()
        .filter(|_| task.is_operator_hold())
    {
        bail!(
            "{short} is held: {held}. Release it first with horch ledger requeue {short} \"<reason>\". Nothing was queued."
        );
    }
    let open: Vec<String> = blockers(conn, &task.task_id)?
        .iter()
        .filter(|b| b.status != TaskStatus::Done.as_str())
        .map(|b| format!("{} ({})", b.short(), b.status))
        .collect();
    if !open.is_empty() {
        bail!(
            "{short} still waits for {}. Nothing was queued.",
            open.join(", ")
        );
    }
    Ok(())
}

fn refuse_items(
    placeholder: &Task,
    team: &[String],
    counts: Option<&Team>,
    items: &[(String, NewTask)],
) -> Result<()> {
    if items.is_empty() {
        bail!("the map has no tickets. Nothing was queued.");
    }
    let mut problems = Vec::new();
    let approved = Approval::all_of(placeholder);
    for (key, new) in items {
        let own = Approval::of_a_new_task(new).into_iter();
        problems.extend(own.filter(|a| !approved.contains(a)).map(|approval| {
            format!(
                "ticket {key} {approval}, and {t} does not. Ask the operator. After a yes, write the approval in the ticket of {t} and run horch ledger refresh {t}",
                t = placeholder.short()
            )
        }));
        let personas = std::iter::once(&new.primary).chain(&new.fallback);
        problems.extend(personas.filter(|name| !team.contains(name)).map(|name| {
            format!(
                "ticket {key} names {name}, which is not in the Team of {}: {}",
                placeholder.short(),
                team.join(", ")
            )
        }));
        if new.check_none {
            problems.push(format!(
                "ticket {key} has Check: none; a ticket of a fan-out needs a check"
            ));
        }
    }
    if let Some(counts) = counts {
        let primaries: Vec<&str> = items.iter().map(|(_, new)| new.primary.as_str()).collect();
        problems.extend(counts.count_problems(&primaries));
    }
    if !problems.is_empty() {
        bail!("{}\nNothing was queued.", problems.join("\n"));
    }
    Ok(())
}

fn answered_gate(
    conn: &Connection,
    placeholder: &Task,
    facts: &TicketFacts,
    answer: Option<&str>,
) -> Result<Option<Release>> {
    let t = placeholder.short();
    let answer = answer.filter(|text| !text.trim().is_empty());
    match (gates::question_to_release(conn, placeholder)?, answer) {
        (Some(question), Some(answer)) => Ok(Some(Release {
            question,
            answer: answer.to_string(),
            by: AnsweredBy::Operator,
        })),
        (Some(question), None) => bail!(
            "{t} waits at an operator gate: {question}. Give the answer of the operator, word for word: {}\nNothing was queued.",
            gates::answered_expansion_command(placeholder, facts.fan_out.as_deref().unwrap_or_default())
        ),
        (None, Some(_)) => {
            bail!("{t} waits at no operator gate, so --answer answers nothing. Nothing was queued.")
        }
        (None, None) => Ok(None),
    }
}

fn stored_review(mode: Option<&str>) -> Result<ReviewMode> {
    mode.map_or(Ok(ReviewMode::NoReview), ReviewMode::parse)
}

fn raise_review(new: &mut NewTask, floor: ReviewMode) -> Option<ReviewMode> {
    let from = new.review_mode.unwrap_or(ReviewMode::NoReview);
    if from >= floor {
        return None;
    }
    new.review_mode = Some(floor);
    Some(from)
}

fn copy_fields(
    key: &str,
    new: &mut NewTask,
    raised_to: Option<ReviewMode>,
    phase_reviewers: &[String],
) -> Result<()> {
    if raised_to.is_none() && phase_reviewers.is_empty() {
        return Ok(());
    }
    let mut text = new.ticket_snapshot.take().unwrap_or_default();
    if let Some(mode) = raised_to {
        text = with_field(&text, "Review", mode.as_str());
    }
    let mut reviewers = phase_reviewers.to_vec();
    if !reviewers.is_empty() {
        let own = map::ticket_facts(&text).reviewers;
        reviewers.extend(own.into_iter().filter(|r| !phase_reviewers.contains(r)));
        text = with_field(&text, "Reviewers", &format!("`{}`", reviewers.join("`, `")));
    }
    let stored = map::ticket_facts(&text);
    let review_is_stored = raised_to.is_none_or(|mode| stored.review == Some(mode));
    let reviewers_are_stored = phase_reviewers.is_empty() || stored.reviewers == reviewers;
    if !review_is_stored || !reviewers_are_stored {
        bail!(
            "ticket {key} cannot take the Review and the Reviewers of its phase: the first line after its heading must be <!-- horch-ticket: {TICKET_VERSION} -->. Nothing was queued."
        );
    }
    new.ticket_snapshot = Some(text);
    Ok(())
}

fn join_team(key: &str, new: &mut NewTask, placeholder: &Task, team: &Team) -> Result<()> {
    let ticket = new.ticket_snapshot.as_deref().unwrap_or_default();
    let joined = as_member(ticket, &new.primary, placeholder, team)
        .with_context(|| format!("ticket {key} cannot join the team. Nothing was queued."))?;
    new.skills = map::ticket_facts(&joined).skills;
    new.ticket_snapshot = Some(joined);
    Ok(())
}

pub(super) fn as_member(
    ticket: &str,
    persona: &str,
    placeholder: &Task,
    team: &Team,
) -> Result<String> {
    let mut text = with_field(
        ticket,
        teams::IN_TEAM,
        &format!("`{}`", placeholder.short()),
    );
    if teams::values(&text, teams::IN_TEAM).is_empty() {
        bail!(
            "a member of {} needs <!-- horch-ticket: {TICKET_VERSION} --> as the first line after its heading",
            placeholder.short()
        );
    }
    let Some(member) = team.members.iter().find(|m| m.persona == persona) else {
        return Ok(text);
    };
    let facts = map::ticket_facts(ticket);
    if !member.choice.is_default() {
        let runs_on = RunsOn {
            primary: member.choice.clone(),
            fallback: facts.runs_on.fallback,
        };
        let line = runs_on.to_string();
        let (_, value) = line.split_once(":** ").unwrap_or_default();
        text = with_field(&text, RUNS_ON, value);
    }
    let mut skills = member.skills.clone();
    skills.extend(
        facts
            .skills
            .into_iter()
            .filter(|s| !member.skills.contains(s)),
    );
    skills.truncate(MAX_TASK_SKILLS);
    if !skills.is_empty() {
        text = with_field(&text, "Skills", &format!("`{}`", skills.join("`, `")));
    }
    Ok(text)
}

fn with_field(text: &str, name: &str, value: &str) -> String {
    let mut lines: Vec<&str> = text.split('\n').collect();
    let Some(marker) = lines.iter().position(|l| l.contains("horch-ticket:")) else {
        return text.to_string();
    };
    let end = (marker + 1..lines.len())
        .find(|&i| lines[i].trim().is_empty())
        .unwrap_or(lines.len());
    let prefix = format!("**{}:**", name.to_lowercase());
    let line = format!("**{name}:** {value}");
    match (marker + 1..end).find(|&i| lines[i].trim().to_lowercase().starts_with(&prefix)) {
        Some(at) => lines[at] = &line,
        None => lines.insert(end, &line),
    }
    lines.join("\n")
}

fn end_placeholder(
    conn: &Connection,
    placeholder: &Task,
    tasks: &[Task],
    by: Actor,
) -> Result<Task> {
    let summary = match tasks {
        [first, .., last] => format!("expanded into {} to {}", first.short(), last.short()),
        [only] => format!("expanded into {}", only.short()),
        [] => bail!("{} expands into no task", placeholder.short()),
    };
    conn.execute(
        &format!(
            "UPDATE tasks SET status = {done}, held_reason = NULL, updated_at = ?2, finished_at = ?2
             WHERE task_id = ?1",
            done = word(TaskStatus::Done)
        ),
        params![placeholder.task_id, util::now()],
    )?;
    let summary = match group_left_to_land(conn, placeholder)? {
        Some(group) => format!(
            "{summary}. No open task is left to land group {group}: run horch ledger group land {group}"
        ),
        None => summary,
    };
    conn.execute(
        "UPDATE tasks SET summary = ?2 WHERE task_id = ?1",
        params![placeholder.task_id, summary],
    )?;
    util::event(
        conn,
        &About {
            run: Some(&placeholder.run_id),
            task: Some(&placeholder.task_id),
            worker: None,
        },
        by,
        EventKind::Done,
        &format!("{} is done: {summary}.", placeholder.short()),
    )?;
    get(conn, &placeholder.task_id)
}

fn group_left_to_land<'a>(conn: &Connection, ended: &'a Task) -> Result<Option<&'a str>> {
    let Some(group) = ended.worktree_group.as_deref() else {
        return Ok(None);
    };
    Ok(waits_for_no_task(conn, &ended.run_id, group)?.then_some(group))
}

pub(super) fn refuse_requeue(conn: &Connection, task: &Task) -> Result<()> {
    if task.is_operator_hold() {
        return Ok(());
    }
    let ticket = task.ticket_snapshot.as_deref().unwrap_or_default();
    let Some(fan_out) = map::ticket_facts(ticket).fan_out else {
        return Ok(());
    };
    let command = match gates::question_to_release(conn, task)? {
        Some(_) => gates::answered_expansion_command(task, &fan_out),
        None => gates::expansion_command(task, &fan_out),
    };
    bail!(
        "{} is a fan-out ticket, so no worker claims it. Queue the tickets of its map: {command}",
        task.short()
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::taskledger::model::Actor;
    use crate::taskledger::runs::Run;
    use crate::taskledger::tasks::tests::{queue, store_with_run};
    use crate::taskledger::tasks::{
        add, blockers, cancel, get, hold, of_run, repeat_by_operator, requeue_by_operator, resolve,
        startable, GateSpec, NewTask,
    };
    use crate::taskledger::Store;

    fn ticket(fields: &str) -> String {
        format!("# 01: A\n\n<!-- horch-ticket: 1 -->\n**Persona:** primary `dev`\n{fields}\n")
    }

    const FAN_OUT: &str = "**Fan-out:** `x/MAP.md`\n**Team:** `dev`, `sonnet`";

    struct World {
        _dir: tempfile::TempDir,
        store: Store,
        run: Run,
        placeholder: Task,
    }

    impl World {
        fn new(fields: &str, edit: impl Fn(&mut NewTask)) -> World {
            let dir = tempfile::tempdir().unwrap();
            let (mut store, run) = store_with_run(dir.path());
            let placeholder = queue(&mut store, &run, "build", "dev", |new| {
                new.ticket_snapshot = Some(ticket(fields));
                new.phase = Some("wf-a/04".into());
                edit(new);
            });
            World {
                _dir: dir,
                store,
                run,
                placeholder,
            }
        }

        fn expand(&mut self, items: Vec<(String, NewTask)>) -> Result<Expanded> {
            let answer = self.placeholder.is_gate_hold().then_some("approved");
            self.expand_with(items, answer)
        }

        fn expand_with(
            &mut self,
            items: Vec<(String, NewTask)>,
            answer: Option<&str>,
        ) -> Result<Expanded> {
            let (run, placeholder) = (&self.run, &self.placeholder);
            self.store
                .immediate(|tx| placeholder.expand_into(tx, run, items, answer))
        }

        fn refusal(&mut self, items: Vec<(String, NewTask)>) -> String {
            let before = self.shape();
            let refused = self.expand(items).unwrap_err().to_string();
            assert_eq!(self.shape(), before, "{refused}");
            refused
        }

        fn shape(&self) -> Vec<(String, String, usize)> {
            of_run(self.store.conn(), &self.run.run_id)
                .unwrap()
                .into_iter()
                .map(|t| {
                    let waits_for = blockers(self.store.conn(), &t.task_id).unwrap().len();
                    (t.short(), t.status, waits_for)
                })
                .collect()
        }

        fn end(&self, task: &Task, status: TaskStatus) {
            self.store
                .conn()
                .execute(
                    "UPDATE tasks SET status = ?2 WHERE task_id = ?1",
                    [task.task_id.as_str(), status.as_str()],
                )
                .unwrap();
        }
    }

    fn item(key: &str, edit: impl Fn(&mut NewTask)) -> (String, NewTask) {
        let mut new = NewTask::work(key, &format!("x/{key}.md"), "dev");
        new.ticket_snapshot = Some(ticket("**Kind:** feature"));
        edit(&mut new);
        (key.to_string(), new)
    }

    fn two_items() -> Vec<(String, NewTask)> {
        let second = item("2", |new| new.blocked_by = vec!["1".into()]);
        vec![item("1", |_| {}), second]
    }

    #[test]
    fn expand_into_queues_the_tickets_and_ends_the_placeholder() {
        let mut w = World::new(FAN_OUT, |new| new.gate = Some(GateSpec::from("Go?")));
        let expanded = w.expand(two_items()).unwrap();
        let queued: Vec<String> = expanded.tasks.iter().map(Task::short).collect();
        assert_eq!(queued, ["T-2", "T-3"]);
        let ended = expanded.placeholder;
        assert_eq!(ended.status, "done");
        assert_eq!(ended.held_reason, None);
        assert_eq!(ended.summary.as_deref(), Some("expanded into T-2 to T-3"));
        assert!(ended.finished_at.is_some());
        let events: i64 = w
            .store
            .conn()
            .query_row(
                "SELECT count(*) FROM events WHERE task_id = ?1 AND kind = ?2",
                [ended.task_id.as_str(), EventKind::Done.as_str()],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(events, 1);
    }

    #[test]
    fn expand_into_refuses_an_answer_when_no_gate_asks() {
        let mut w = World::new(FAN_OUT, |_| {});
        let before = w.shape();
        let refused = w.expand_with(two_items(), Some("only F1")).unwrap_err();
        assert!(refused.to_string().contains("--answer"), "{refused}");
        assert_eq!(w.shape(), before);
    }

    #[test]
    fn expand_into_refuses_a_task_without_a_fan_out() {
        let mut w = World::new("**Kind:** feature", |_| {});
        let refused = w.refusal(two_items());
        assert!(refused.contains("T-1 has no Fan-out field"), "{refused}");
    }

    #[test]
    fn expand_into_refuses_a_placeholder_whose_blocker_is_not_done() {
        let mut w = World::new(FAN_OUT, |_| {});
        let plan = queue(&mut w.store, &w.run, "plan", "dev", |_| {});
        w.placeholder
            .also_wait_for(w.store.conn(), std::slice::from_ref(&plan))
            .unwrap();
        for status in [
            TaskStatus::Queued,
            TaskStatus::Running,
            TaskStatus::Cancelled,
        ] {
            w.end(&plan, status);
            let refused = w.refusal(two_items());
            assert!(refused.contains(&format!("T-2 ({status})")), "{refused}");
        }
        w.end(&plan, TaskStatus::Done);
        assert!(w.expand(two_items()).is_ok());
    }

    #[test]
    fn expand_into_a_second_time_is_refused_and_queues_nothing() {
        let mut w = World::new(FAN_OUT, |_| {});
        w.expand(two_items()).unwrap();
        let refused = w.refusal(two_items());
        assert_eq!(
            refused,
            "T-1 is already done (expanded into T-2 to T-3). Nothing was queued."
        );
    }

    fn cancelled(fields: &str, edit: impl Fn(&mut NewTask)) -> World {
        let mut w = World::new(fields, edit);
        let placeholder = w.placeholder.clone();
        w.store
            .immediate(|tx| cancel(tx, &placeholder, "not now"))
            .unwrap();
        w
    }

    #[test]
    fn a_cancelled_placeholder_expands_when_the_operator_changes_the_decision() {
        let mut w = cancelled(FAN_OUT, |_| {});
        queue(&mut w.store, &w.run, "after", "dev", |new| {
            new.blocked_by = vec!["T-1".into()];
        });

        let expanded = w.expand(two_items()).unwrap();

        assert_eq!(expanded.placeholder.status, "done");
        assert_eq!(expanded.tasks.len(), 2);
        let after = resolve(w.store.conn(), &w.run.run_id, "T-2").unwrap();
        let waits = blockers(w.store.conn(), &after.task_id).unwrap();
        assert_eq!(waits.len(), 3);
        assert!(waits.iter().all(|b| b.status != "cancelled"));
    }

    #[test]
    fn a_placeholder_whose_gate_was_refused_expands_only_with_an_answer() {
        let mut w = cancelled(FAN_OUT, |new| {
            new.gate = Some(GateSpec::from("Build it?"));
        });
        let task = resolve(w.store.conn(), &w.run.run_id, "T-1").unwrap();
        let requeued = requeue_by_operator(w.store.conn(), &task, "yes").unwrap_err();
        let command = "add-map x/MAP.md --into T-1 --answer";
        assert!(requeued.to_string().contains(command), "{requeued}");

        let refused = w.expand_with(two_items(), None).unwrap_err().to_string();
        assert!(refused.contains("Build it?"), "{refused}");
        assert!(refused.contains(command), "{refused}");

        w.expand_with(two_items(), Some("yes, build it")).unwrap();
        let task = resolve(w.store.conn(), &w.run.run_id, "T-1").unwrap();
        assert_eq!(task.status, "done");
    }

    #[test]
    fn expand_into_refuses_a_primary_or_a_fallback_outside_the_team() {
        let mut w = World::new(FAN_OUT, |_| {});
        let primary = item("7", |new| new.primary = "opus".into());
        let fallback = item("8", |new| new.fallback = Some("haiku".into()));
        let refused = w.refusal(vec![primary, fallback]);
        assert!(refused.contains("ticket 7 names opus"), "{refused}");
        assert!(refused.contains("ticket 8 names haiku"), "{refused}");
        assert!(refused.contains("dev, sonnet"), "{refused}");
    }

    const MEMBERS: &str =
        "**Fan-out:** `x/MAP.md`\n**Member:** 1 to 2 x `dev`\n**Member:** 1 x `sonnet`";

    fn planned(primaries: &[&str]) -> Vec<(String, NewTask)> {
        let named = |(at, primary): (usize, &&str)| {
            item(&(at + 1).to_string(), |new| {
                new.primary = primary.to_string()
            })
        };
        primaries.iter().enumerate().map(named).collect()
    }

    #[test]
    fn expand_into_takes_the_number_of_each_kind_that_the_team_asks_for() {
        for primaries in [&["dev", "sonnet"][..], &["dev", "sonnet", "dev"]] {
            let mut w = World::new(MEMBERS, |_| {});
            let expanded = w.expand(planned(primaries)).unwrap();
            let team = teams::view(w.store.conn(), &expanded.placeholder)
                .unwrap()
                .unwrap();
            let members: Vec<String> = team.members.into_iter().map(|m| m.task).collect();
            let queued: Vec<String> = expanded.tasks.iter().map(Task::short).collect();
            assert_eq!(members, queued);
            assert_eq!(members.len(), primaries.len());
        }
    }

    #[test]
    fn expand_into_refuses_too_many_or_too_few_of_a_kind_and_names_the_number() {
        for (primaries, want) in [
            (
                &["dev", "dev", "dev", "sonnet"][..],
                "the map has 3 x dev, and the team takes 1 to 2",
            ),
            (&["dev"], "the map has 0 x sonnet, and the team takes 1"),
            (&["dev", "sonnet", "opus"], "names opus"),
        ] {
            let mut w = World::new(MEMBERS, |_| {});
            let refused = w.refusal(planned(primaries));
            assert!(refused.contains(want), "{want}: {refused}");
        }
    }

    fn seat(line: &str) -> Vec<(String, NewTask)> {
        vec![item("7", |new| {
            new.fallback = Some("dev".into());
            new.ticket_snapshot = Some(ticket(&format!("**Runs on:** {line}")));
        })]
    }

    #[test]
    fn a_map_approves_no_model_that_the_expanded_ticket_does_not_approve() {
        let approved = "**Fan-out:** `x/MAP.md`\n**Member:** 1 x `dev` · model `fable` · **Approved:** `fable`";
        for line in [
            "primary model `fable` · **Approved:** `fable`",
            "fallback model `fable` · **Approved:** `fable`",
        ] {
            for fields in [FAN_OUT, "**Fan-out:** `x/MAP.md`\n**Member:** 1 x `dev`"] {
                let mut w = World::new(fields, |_| {});
                let refused = w.refusal(seat(line));
                for part in ["ticket 7 approves the model fable", "the operator", "T-1"] {
                    assert!(refused.contains(part), "{part}: {refused}");
                }
            }
        }
        let mut w = World::new(approved, |_| {});
        w.expand(seat("primary model `fable` · **Approved:** `fable`"))
            .unwrap();
    }

    #[test]
    fn a_refresh_approves_no_model_for_a_member_that_its_team_does_not_approve() {
        let mut w = World::new("**Fan-out:** `x/MAP.md`\n**Member:** 1 x `dev`", |_| {});
        let items = vec![item("7", |_| {})];
        let member = w.expand(items).unwrap().tasks.remove(0);
        let line = "**Runs on:** primary model `fable` · **Approved:** `fable`";
        let text = ticket(&format!("{line}\n**Kind:** report"));
        let catalog = crate::skills::SkillCatalog::bundled().unwrap();
        let root = std::path::PathBuf::from(&w.run.project_root);
        let refused = w
            .store
            .immediate(|tx| member.refresh_with(tx, &catalog, &text, &root))
            .unwrap_err();
        let refused = format!("{refused:#}");
        assert!(refused.contains("approves the model fable"), "{refused}");
    }

    #[test]
    fn expand_into_refuses_a_ticket_with_check_none() {
        let mut w = World::new(FAN_OUT, |_| {});
        let refused = w.refusal(vec![item("7", |new| new.check_none = true)]);
        assert!(refused.contains("ticket 7 has Check: none"), "{refused}");
    }

    #[test]
    fn expand_into_refuses_a_map_without_tickets() {
        let mut w = World::new(FAN_OUT, |_| {});
        let refused = w.refusal(Vec::new());
        assert!(refused.contains("no tickets"), "{refused}");
    }

    #[test]
    fn expand_into_refuses_a_ticket_that_is_already_queued() {
        let mut w = World::new(FAN_OUT, |_| {});
        queue(&mut w.store, &w.run, "1", "dev", |new| {
            new.task_file = "x/1.md".into();
        });
        let refused = w.refusal(two_items());
        assert!(refused.contains("x/1.md is already T-2"), "{refused}");
    }

    #[test]
    fn expand_into_raises_a_weaker_review_and_keeps_a_stronger_one() {
        let modes = [None, Some(ReviewMode::Light), Some(ReviewMode::Full)];
        let mut w = World::new(FAN_OUT, |new| new.review_mode = Some(ReviewMode::Light));
        let items = ["1", "2", "3"]
            .into_iter()
            .zip(modes)
            .map(|(key, mode)| item(key, |new| new.review_mode = mode))
            .collect();
        let expanded = w.expand(items).unwrap();
        let stored: Vec<&str> = expanded
            .tasks
            .iter()
            .filter_map(|t| t.review_mode.as_deref())
            .collect();
        assert_eq!(stored, ["light", "light", "full"]);
        assert_eq!(
            expanded.raised,
            [Raised {
                ticket: "1".into(),
                from: ReviewMode::NoReview,
                to: ReviewMode::Light,
            }]
        );
        let text = expanded.tasks[0].ticket_snapshot.as_deref().unwrap();
        assert_eq!(map::ticket_facts(text).review, Some(ReviewMode::Light));
    }

    #[test]
    fn expand_into_replaces_the_review_line_of_a_raised_ticket() {
        let mut w = World::new(FAN_OUT, |new| new.review_mode = Some(ReviewMode::Full));
        let weak = item("1", |new| {
            new.review_mode = Some(ReviewMode::NoReview);
            new.ticket_snapshot = Some(ticket("**Review:** none\n**Kind:** docs\n\n## Goal"));
        });
        let expanded = w.expand(vec![weak]).unwrap();
        assert_eq!(
            expanded.tasks[0].ticket_snapshot,
            Some(ticket("**Review:** full\n**Kind:** docs\n\n## Goal"))
        );
    }

    #[test]
    fn expand_into_copies_the_reviewers_and_the_phase() {
        let fields = format!("{FAN_OUT}\n**Reviewers:** `rust-reviewer`, `opus`");
        let mut w = World::new(&fields, |_| {});
        let own = item("2", |new| {
            new.ticket_snapshot = Some(ticket("**Reviewers:** `opus`, `sonnet`\n\n## Goal"));
        });
        let expanded = w.expand(vec![item("1", |_| {}), own]).unwrap();
        let reviewers: Vec<Vec<String>> = expanded
            .tasks
            .iter()
            .map(|t| map::ticket_facts(t.ticket_snapshot.as_deref().unwrap()).reviewers)
            .collect();
        assert_eq!(reviewers[0], ["rust-reviewer", "opus"]);
        assert_eq!(reviewers[1], ["rust-reviewer", "opus", "sonnet"]);
        for task in &expanded.tasks {
            assert_eq!(task.phase.as_deref(), Some("wf-a/04"));
        }
    }

    #[test]
    fn expand_into_refuses_reviewers_for_a_ticket_without_the_marker() {
        let fields = format!("{FAN_OUT}\n**Reviewers:** `opus`");
        let mut w = World::new(&fields, |_| {});
        let old = item("7", |new| {
            new.ticket_snapshot = Some("# 07: Old\n\n**Kind:** feature\n".into());
        });
        let refused = w.refusal(vec![old]);
        assert!(refused.contains("ticket 7"), "{refused}");
        assert!(refused.contains("<!-- horch-ticket: 1 -->"), "{refused}");
    }

    #[test]
    fn expand_into_makes_each_dependent_wait_for_every_ticket() {
        let mut w = World::new(FAN_OUT, |_| {});
        let after = queue(&mut w.store, &w.run, "after", "dev", |new| {
            new.blocked_by = vec!["T-1".into()];
        });
        let expanded = w.expand(two_items()).unwrap();
        let waits_for: Vec<String> = blockers(w.store.conn(), &after.task_id)
            .unwrap()
            .iter()
            .map(Task::short)
            .collect();
        assert_eq!(waits_for, ["T-1", "T-3", "T-4"]);
        let free = startable(w.store.conn(), &w.run.run_id).unwrap();
        let free: Vec<String> = free.iter().map(Task::short).collect();
        assert_eq!(free, [expanded.tasks[0].short()]);
    }

    #[test]
    fn expand_into_that_fails_in_the_insert_leaves_no_row() {
        let mut w = World::new(FAN_OUT, |_| {});
        let ring = vec![
            item("1", |new| new.blocked_by = vec!["2".into()]),
            item("2", |new| new.blocked_by = vec!["1".into()]),
        ];
        assert!(w.refusal(ring).contains("cycle"));
    }

    #[test]
    fn a_requeue_of_a_fan_out_ticket_names_add_map_and_keeps_the_gate() {
        let dir = tempfile::tempdir().unwrap();
        let (mut store, run) = store_with_run(dir.path());
        let mut gated = NewTask::work("a", "tickets/a.md", "dev");
        gated.gate = Some(GateSpec::from("Go?"));
        gated.ticket_snapshot = Some(ticket("**Fan-out:** `x/MAP.md`\n**Team:** `dev`"));
        let task = store
            .immediate(|tx| add(tx, &run, &gated, Actor::Orchestrator))
            .unwrap();
        for requeue in [requeue_by_operator, repeat_by_operator] {
            let refused = store
                .immediate(|tx| requeue(tx, &task, "approved"))
                .unwrap_err()
                .to_string();
            assert!(
                refused.contains("horch ledger add-map x/MAP.md --into T-1"),
                "{refused}"
            );
        }
        assert!(get(store.conn(), &task.task_id).unwrap().is_gate_hold());
    }

    #[test]
    fn a_placeholder_on_an_operator_hold_expands_only_after_a_requeue() {
        let mut w = World::new(FAN_OUT, |_| {});
        let placeholder = w.placeholder.clone();
        w.store
            .immediate(|tx| hold(tx, &placeholder, "wait for legal"))
            .unwrap();

        let refused = w.refusal(two_items());

        assert!(refused.contains("operator: wait for legal"), "{refused}");
        assert!(refused.contains("horch ledger requeue T-1"), "{refused}");
        let held = get(w.store.conn(), &placeholder.task_id).unwrap();
        w.store
            .immediate(|tx| requeue_by_operator(tx, &held, "legal agreed"))
            .unwrap();
        w.expand(two_items()).unwrap();
    }

    #[test]
    fn a_requeue_of_a_gate_without_a_fan_out_opens_it() {
        let dir = tempfile::tempdir().unwrap();
        let (mut store, run) = store_with_run(dir.path());
        let mut gated = NewTask::work("a", "tickets/a.md", "dev");
        gated.gate = Some(GateSpec::from("Go?"));
        gated.ticket_snapshot = Some(ticket("**Kind:** feature"));
        let opened = store
            .immediate(|tx| {
                let task = add(tx, &run, &gated, Actor::Orchestrator)?;
                requeue_by_operator(tx, &task, "approved")
            })
            .unwrap();
        assert_eq!(opened.held_reason, None);
    }
}
