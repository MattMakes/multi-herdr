use std::fmt;

use anyhow::Result;
use rusqlite::Connection;
use serde::Serialize;

use super::progress::{is_finished, placeholder_of};
use super::{known_team, members_of, Way};
use crate::taskledger::model::EventKind;
use crate::taskledger::tasks::Task;
use crate::taskledger::workers;

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct TeamView {
    pub team: String,
    pub title: String,
    pub teamwork: &'static str,
    pub at_least: Option<usize>,
    pub goal: String,
    pub finished: usize,
    pub members: Vec<MemberNow>,
    pub notes: Vec<TeamNote>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct MemberNow {
    pub task: String,
    pub status: String,
    pub title: String,
    pub persona: String,
    pub role: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct TeamNote {
    pub at: String,
    pub task: String,
    pub role: String,
    pub text: String,
}

pub fn view(conn: &Connection, placeholder: &Task) -> Result<Option<TeamView>> {
    let Some(team) = known_team(placeholder) else {
        return Ok(None);
    };
    let members = members_of(conn, placeholder)?;
    let mut finished = 0;
    for member in &members {
        finished += usize::from(is_finished(conn, member)?);
    }
    Ok(Some(TeamView {
        finished,
        team: placeholder.short(),
        title: placeholder.title.clone(),
        teamwork: team.way.word(),
        at_least: team.at_least,
        goal: body(placeholder),
        members: members
            .iter()
            .map(|member| member_now(conn, member))
            .collect::<Result<_>>()?,
        notes: notes_of(conn, &members)?,
    }))
}

pub fn view_for_member(conn: &Connection, member: &Task) -> Result<Option<TeamView>> {
    let Some(placeholder) = placeholder_of(conn, member)? else {
        return Ok(None);
    };
    match known_team(&placeholder) {
        Some(team) if team.way == Way::Together => view(conn, &placeholder),
        _ => Ok(None),
    }
}

fn body(task: &Task) -> String {
    let ticket = task.ticket_snapshot.as_deref().unwrap_or_default();
    let after_marker = ticket
        .lines()
        .skip_while(|l| !l.contains("horch-ticket:"))
        .skip_while(|l| !l.trim().is_empty());
    let lines: Vec<&str> = after_marker.collect();
    lines.join("\n").trim().to_string()
}

fn member_now(conn: &Connection, member: &Task) -> Result<MemberNow> {
    let attempts = workers::attempts_at(conn, &member.task_id)?;
    Ok(MemberNow {
        task: member.short(),
        status: member.status.clone(),
        title: member.title.clone(),
        persona: member.claimable_by.clone().unwrap_or_default(),
        role: attempts.last().map(|worker| worker.label().to_string()),
    })
}

fn notes_of(conn: &Connection, members: &[Task]) -> Result<Vec<TeamNote>> {
    let mut stmt = conn.prepare(
        "SELECT e.event_id, e.at, coalesce(w.role, w.worker_id, e.actor), e.text
           FROM events e LEFT JOIN workers w ON w.worker_id = e.worker_id
          WHERE e.task_id = ?1 AND e.kind = ?2",
    )?;
    let mut notes: Vec<(i64, TeamNote)> = Vec::new();
    for member in members {
        let rows = stmt.query_map([&member.task_id, EventKind::Note.as_str()], |r| {
            let note = TeamNote {
                at: r.get(1)?,
                task: member.short(),
                role: r.get(2)?,
                text: r.get(3)?,
            };
            Ok((r.get(0)?, note))
        })?;
        for row in rows {
            notes.push(row?);
        }
    }
    notes.sort_by_key(|(event, _)| *event);
    Ok(notes.into_iter().map(|(_, note)| note).collect())
}

impl fmt::Display for TeamView {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let at_least = self.at_least.map(|n| format!(", at least {n}"));
        writeln!(
            f,
            "Team {}: {}. Teamwork: {}{}. {} of {} members done.",
            self.team,
            self.title,
            self.teamwork,
            at_least.unwrap_or_default(),
            self.finished,
            self.members.len()
        )?;
        writeln!(f, "Goal of the team:\n-----\n{}\n-----", self.goal)?;
        for m in &self.members {
            let who = m.role.as_deref().unwrap_or("No worker yet");
            writeln!(
                f,
                "  {} {}: {}. {who} ({})",
                m.task, m.status, m.title, m.persona
            )?;
        }
        if !self.notes.is_empty() {
            writeln!(f, "Notes of the team:")?;
        }
        for note in &self.notes {
            writeln!(
                f,
                "  {} {} {}: {}",
                note.at, note.task, note.role, note.text
            )?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::taskledger::model::{Actor, TaskStatus};
    use crate::taskledger::runs::{self, NewRun, Run};
    use crate::taskledger::tasks::{self, NewTask};
    use crate::taskledger::util::{self, About};
    use crate::taskledger::workers::NewWorker;
    use crate::taskledger::Store;

    const TOGETHER: &str = "**Member:** 2 x `dev`\n**Teamwork:** together · at least 1";

    struct World {
        _dir: tempfile::TempDir,
        store: Store,
        run: Run,
    }

    fn ticket(fields: &str, body: &str) -> Option<String> {
        Some(format!(
            "# 04: Parser\n\n<!-- horch-ticket: 1 -->\n{fields}\n\n{body}\n"
        ))
    }

    impl World {
        fn new(team: &str) -> World {
            let dir = tempfile::tempdir().unwrap();
            let mut store = Store::open(&dir.path().join("ledger.sqlite3")).unwrap();
            let new = NewRun {
                slug: "r1".into(),
                ..Default::default()
            };
            let run = store
                .immediate(|tx| runs::create(tx, dir.path(), &new))
                .unwrap();
            let world = World {
                _dir: dir,
                store,
                run,
            };
            world.add("Parser", ticket(team, "Build 1 fast parser."));
            world.set_status("T-1", TaskStatus::Done);
            world.add("Lexer", ticket("**In team:** `T-1`", "Build the lexer."));
            world.add("Tree", ticket("**In team:** `T-1`", "Build the tree."));
            world.add("Docs", ticket("**Kind:** docs", "Write docs."));
            world
        }

        fn add(&self, title: &str, snapshot: Option<String>) {
            let mut new = NewTask::work(title, &format!("{title}.md"), "dev");
            new.ticket_snapshot = snapshot;
            tasks::add(self.store.conn(), &self.run, &new, Actor::Orchestrator).unwrap();
        }

        fn set_status(&self, key: &str, status: TaskStatus) {
            let sql = "UPDATE tasks SET status = ?2 WHERE task_id = ?1";
            let id = self.task(key).task_id;
            let changed = self.store.conn().execute(sql, [&id, status.as_str()]);
            assert_eq!(changed.unwrap(), 1);
        }

        fn task(&self, key: &str) -> Task {
            tasks::resolve(self.store.conn(), &self.run.run_id, key).unwrap()
        }

        fn claim(&mut self, role: &str) -> String {
            let new = NewWorker {
                run_id: self.run.run_id.clone(),
                persona: "dev".into(),
                role: Some(role.into()),
                ..Default::default()
            };
            self.store
                .immediate(|tx| {
                    let worker = workers::insert(tx, &new)?;
                    tasks::claim(tx, &worker)?;
                    Ok(worker)
                })
                .unwrap()
        }

        fn note(&self, worker: &str, text: &str) {
            let worker = workers::get(self.store.conn(), worker).unwrap();
            let about = About {
                run: worker.run_id.as_deref(),
                task: worker.task_id.as_deref(),
                worker: Some(&worker.worker_id),
            };
            let conn = self.store.conn();
            util::event(conn, &about, Actor::Worker, EventKind::Note, text).unwrap();
        }

        fn view(&self) -> TeamView {
            view(self.store.conn(), &self.task("T-1"))
                .unwrap()
                .expect("T-1 is a team")
        }
    }

    #[test]
    fn a_team_shows_its_goal_and_the_present_role_of_each_member() {
        let mut world = World::new(TOGETHER);
        world.claim("dev-7");
        let shown = world.view();
        assert_eq!(shown.goal, "Build 1 fast parser.");
        assert_eq!((shown.teamwork, shown.at_least), ("together", Some(1)));
        let members: Vec<_> = shown
            .members
            .iter()
            .map(|m| (m.task.as_str(), m.title.as_str(), m.role.as_deref()))
            .collect();
        assert_eq!(
            members,
            [("T-2", "Lexer", Some("dev-7")), ("T-3", "Tree", None)]
        );
    }

    #[test]
    fn a_team_shows_the_notes_of_all_its_members_in_the_order_of_time() {
        let mut world = World::new(TOGETHER);
        let first = world.claim("dev-7");
        let second = world.claim("dev-8");
        let outside = world.claim("dev-9");
        world.note(&second, "the tree needs spans");
        world.note(&outside, "not of this team");
        world.note(&first, "tokens carry spans");
        let shown = world.view();
        let notes: Vec<_> = shown
            .notes
            .iter()
            .map(|n| (n.task.as_str(), n.role.as_str(), n.text.as_str()))
            .collect();
        assert_eq!(
            notes,
            [
                ("T-3", "dev-8", "the tree needs spans"),
                ("T-2", "dev-7", "tokens carry spans")
            ]
        );
    }

    #[test]
    fn the_text_of_a_team_names_who_to_ask_and_who_is_missing() {
        let mut world = World::new(TOGETHER);
        let first = world.claim("dev-7");
        world.note(&first, "tokens carry spans");
        let text = world.view().to_string();
        for part in [
            "Team T-1: Parser. Teamwork: together, at least 1. 0 of 2 members done.",
            "Build 1 fast parser.",
            "  T-2 running: Lexer. dev-7 (dev)",
            "  T-3 queued: Tree. No worker yet (dev)",
            "T-2 dev-7: tokens carry spans",
        ] {
            assert!(text.contains(part), "{part}: {text}");
        }
    }

    #[test]
    fn only_a_member_of_a_team_that_works_together_gets_the_team_in_its_claim() {
        for (team, want) in [
            (TOGETHER, Some("T-1")),
            ("**Member:** 2 x `dev`", None),
            ("**Member:** 2 x `dev`\n**Teamwork:** same", None),
        ] {
            let world = World::new(team);
            let seen = |key: &str| {
                view_for_member(world.store.conn(), &world.task(key))
                    .unwrap()
                    .map(|view| view.team)
            };
            assert_eq!(seen("T-2").as_deref(), want, "{team}");
            assert_eq!(seen("T-4"), None, "{team}");
        }
    }

    #[test]
    fn a_ticket_with_no_member_line_is_no_team() {
        let world = World::new("**Kind:** feature");
        assert_eq!(view(world.store.conn(), &world.task("T-1")).unwrap(), None);
    }
}
