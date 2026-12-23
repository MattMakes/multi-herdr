use std::collections::{BTreeMap, BTreeSet};

use anyhow::Result;
use rusqlite::{params, Connection, Params, Row};
use serde::Serialize;

use super::god_files::LedgerSignal;
use crate::taskledger::model::{
    EventKind, FileMode, RunStatus, TaskKind, TaskStatus, TaskWaitReason,
};
use crate::taskledger::sql_words::{list, word};
use crate::taskledger::util;

pub const DEFAULT_HISTORY_RUNS: usize = 20;
pub const MAX_HISTORY_RUNS: usize = 50;

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct LedgerFileHistory {
    pub past_owners: usize,
    pub past_runs: usize,
    pub past_waits: usize,
    pub past_conflicts: usize,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct LandedWorktree {
    pub run_id: String,
    pub task_id: String,
    pub base_commit: Option<String>,
    pub landed_commit: String,
    pub landed_at: String,
    pub seq: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ConflictWithoutFiles {
    pub run_id: String,
    pub task_id: String,
    pub own: BTreeSet<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct LedgerWindowStats {
    pub window_runs: usize,
    pub files: BTreeMap<String, LedgerFileHistory>,
    pub landed: Vec<LandedWorktree>,
    pub conflicts_without_files: Vec<ConflictWithoutFiles>,
}

impl LedgerWindowStats {
    pub fn signals(&self) -> BTreeMap<String, LedgerSignal> {
        self.files
            .iter()
            .map(|(path, file)| {
                let signal = LedgerSignal {
                    window_runs: self.window_runs,
                    past_owners: file.past_owners,
                    past_runs: file.past_runs,
                    past_waits: file.past_waits,
                    past_conflicts: file.past_conflicts,
                };
                (path.clone(), signal)
            })
            .collect()
    }
}

pub fn load_project_window(
    conn: &Connection,
    project_id: &str,
    max_runs: usize,
) -> Result<LedgerWindowStats> {
    let run_ids = newest_runs(conn, project_id, max_runs.clamp(1, MAX_HISTORY_RUNS))?;
    let mut files = BTreeMap::new();
    let mut landed = Vec::new();
    let mut conflicts_without_files = Vec::new();
    for run_id in &run_ids {
        let run = RunWork::load(conn, run_id)?;
        run.count_into(&mut files);
        conflicts_without_files.extend(run.conflicts_without_files(run_id));
        landed.extend(landed_worktrees(conn, run_id)?);
    }
    landed.sort_by(|a, b| (&a.landed_at, a.seq).cmp(&(&b.landed_at, b.seq)));
    Ok(LedgerWindowStats {
        window_runs: run_ids.len(),
        files,
        landed,
        conflicts_without_files,
    })
}

fn newest_runs(conn: &Connection, project_id: &str, limit: usize) -> Result<Vec<String>> {
    collect(
        conn,
        &format!(
            "SELECT run_id FROM runs WHERE project_id = ?1 AND status != {abandoned}
             ORDER BY EXISTS (
                 SELECT 1 FROM tasks t JOIN worktrees w ON w.task_id = t.task_id
                 WHERE t.run_id = runs.run_id AND w.landed_commit IS NOT NULL
             ) DESC, started_at DESC, rowid DESC LIMIT ?2",
            abandoned = word(RunStatus::Abandoned)
        ),
        params![project_id, limit as i64],
        |r| r.get(0),
    )
}

fn landed_worktrees(conn: &Connection, run_id: &str) -> Result<Vec<LandedWorktree>> {
    collect(
        conn,
        &format!(
            "SELECT t.run_id, t.task_id, w.base_commit, w.landed_commit, w.landed_at, t.seq
             FROM worktrees w JOIN tasks t ON t.task_id = w.task_id
             WHERE {counted} AND w.landed_commit IS NOT NULL AND w.landed_at IS NOT NULL
             ORDER BY w.rowid",
            counted = counted_tasks()
        ),
        [run_id],
        |r| {
            Ok(LandedWorktree {
                run_id: r.get(0)?,
                task_id: r.get(1)?,
                base_commit: r.get(2)?,
                landed_commit: r.get(3)?,
                landed_at: r.get(4)?,
                seq: r.get(5)?,
            })
        },
    )
}

fn counted_tasks() -> String {
    format!(
        "t.run_id = ?1 AND t.kind = {work} AND t.status != {cancelled}",
        work = word(TaskKind::Work),
        cancelled = word(TaskStatus::Cancelled)
    )
}

struct RunWork {
    tasks: BTreeMap<String, WorkTask>,
}

#[derive(Default)]
struct WorkTask {
    seq: i64,
    created_at: String,
    finished_at: Option<String>,
    own: BTreeSet<String>,
    blockers: BTreeSet<String>,
    claims: Vec<Claim>,
    recorded_waits: Vec<RecordedWait>,
    conflict_files: Option<BTreeSet<String>>,
}

struct Claim {
    from: String,
    to: Option<String>,
}

struct RecordedWait {
    reason: String,
    cause: Option<String>,
}

impl RunWork {
    fn count_into(&self, files: &mut BTreeMap<String, LedgerFileHistory>) {
        let mut owned = BTreeSet::new();
        for task in self.tasks.values() {
            for path in file_paths(&task.own) {
                files.entry(path.clone()).or_default().past_owners += 1;
                owned.insert(path);
            }
            for path in file_paths(&self.awaited_paths(task)) {
                files.entry(path.clone()).or_default().past_waits += 1;
            }
            for path in file_paths(&task.conflicted_paths()) {
                files.entry(path.clone()).or_default().past_conflicts += 1;
            }
        }
        for path in owned {
            files.entry(path.clone()).or_default().past_runs += 1;
        }
    }

    fn conflicts_without_files<'a>(
        &'a self,
        run_id: &'a str,
    ) -> impl Iterator<Item = ConflictWithoutFiles> + 'a {
        self.tasks
            .iter()
            .filter(|(_, task)| task.conflict_files.as_ref().is_some_and(BTreeSet::is_empty))
            .map(|(task_id, task)| ConflictWithoutFiles {
                run_id: run_id.to_string(),
                task_id: task_id.clone(),
                own: task.own.clone(),
            })
    }

    fn awaited_paths(&self, task: &WorkTask) -> BTreeSet<String> {
        if task.recorded_waits.is_empty() {
            return self.replayed_waits(task);
        }
        task.recorded_waits
            .iter()
            .flat_map(|wait| self.paths_of_recorded_wait(task, wait))
            .collect()
    }

    fn paths_of_recorded_wait(&self, task: &WorkTask, wait: &RecordedWait) -> BTreeSet<String> {
        let Some((subject, detail)) = wait.cause.as_deref().and_then(split_cause) else {
            return BTreeSet::new();
        };
        match TaskWaitReason::parse(&wait.reason) {
            Ok(TaskWaitReason::BlockedBy) => self
                .by_short_name(subject)
                .map(|blocker| shared_paths(&task.own, &blocker.own))
                .unwrap_or_default(),
            Ok(TaskWaitReason::OwnOverlap) => {
                let path = BTreeSet::from([subject.to_string()]);
                self.by_short_name(detail)
                    .map(|holder| shared_paths(&path, &holder.own))
                    .filter(|shared| !shared.is_empty())
                    .unwrap_or(path)
            }
            _ => BTreeSet::new(),
        }
    }

    fn by_short_name(&self, short: &str) -> Option<&WorkTask> {
        let seq: i64 = short.strip_prefix("T-")?.parse().ok()?;
        self.tasks.values().find(|t| t.seq == seq)
    }

    fn replayed_waits(&self, task: &WorkTask) -> BTreeSet<String> {
        let blockers: Vec<&WorkTask> = task
            .blockers
            .iter()
            .filter_map(|id| self.tasks.get(id))
            .filter(|blocker| blocker.is_unfinished_at(&task.created_at))
            .collect();
        let ready_at = blockers.iter().try_fold(&task.created_at, |ready, b| {
            b.finished_at.as_ref().map(|at| ready.max(at))
        });
        let ready_until_claimed = ready_at.zip(task.claimed_at());
        let holders = self.tasks.values().filter(|holder| {
            ready_until_claimed.is_some_and(|(ready, claimed)| holder.held_between(ready, claimed))
        });
        blockers
            .iter()
            .copied()
            .chain(holders)
            .flat_map(|other| shared_paths(&task.own, &other.own))
            .collect()
    }
}

impl WorkTask {
    fn is_unfinished_at(&self, at: &str) -> bool {
        self.finished_at.as_deref().is_none_or(|end| end > at)
    }

    fn claimed_at(&self) -> Option<&str> {
        self.claims.iter().map(|c| c.from.as_str()).min()
    }

    fn held_between(&self, from: &str, to: &str) -> bool {
        from < to
            && self.claims.iter().any(|claim| {
                claim.from.as_str() < to && claim.to.as_deref().is_none_or(|end| end > from)
            })
    }

    fn conflicted_paths(&self) -> BTreeSet<String> {
        self.conflict_files
            .iter()
            .flat_map(|files| files.union(&self.own))
            .cloned()
            .collect()
    }
}

fn file_paths(paths: &BTreeSet<String>) -> impl Iterator<Item = &String> {
    paths.iter().filter(|path| !path.ends_with('/'))
}

fn split_cause(cause: &str) -> Option<(&str, &str)> {
    cause.strip_suffix(')')?.rsplit_once(" (")
}

fn shared_paths(mine: &BTreeSet<String>, theirs: &BTreeSet<String>) -> BTreeSet<String> {
    mine.iter()
        .flat_map(|a| theirs.iter().map(move |b| (a, b)))
        .filter(|(a, b)| util::paths_overlap(a, b))
        .map(|(a, b)| if a.len() >= b.len() { a } else { b })
        .cloned()
        .collect()
}

impl RunWork {
    fn load(conn: &Connection, run_id: &str) -> Result<RunWork> {
        let rows = collect(
            conn,
            &format!(
                "SELECT t.task_id, t.seq, t.created_at, t.finished_at FROM tasks t WHERE {}",
                counted_tasks()
            ),
            [run_id],
            |r| {
                let task = WorkTask {
                    seq: r.get(1)?,
                    created_at: r.get(2)?,
                    finished_at: r.get(3)?,
                    ..WorkTask::default()
                };
                Ok((r.get(0)?, task))
            },
        )?;
        let mut run = RunWork {
            tasks: rows.into_iter().collect(),
        };
        run.load_plan(conn, run_id)?;
        run.load_claims(conn, run_id)?;
        run.load_recorded_waits(conn, run_id)?;
        run.load_conflicts(conn, run_id)?;
        Ok(run)
    }

    fn load_plan(&mut self, conn: &Connection, run_id: &str) -> Result<()> {
        let own = format!(
            "SELECT f.task_id, f.path FROM task_files f JOIN tasks t ON t.task_id = f.task_id
             WHERE t.run_id = ?1 AND f.mode = {}",
            word(FileMode::Own)
        );
        self.attach(
            conn,
            &own,
            run_id,
            |r| r.get(1),
            |task, path| {
                task.own.insert(path);
            },
        )?;
        let blockers = "SELECT d.task_id, d.blocked_by FROM task_deps d
             JOIN tasks t ON t.task_id = d.task_id WHERE t.run_id = ?1";
        self.attach(
            conn,
            blockers,
            run_id,
            |r| r.get(1),
            |task, blocker| {
                task.blockers.insert(blocker);
            },
        )
    }

    fn load_claims(&mut self, conn: &Connection, run_id: &str) -> Result<()> {
        let claims = "SELECT task_id, claimed_at, ended_at FROM workers
             WHERE run_id = ?1 AND task_id IS NOT NULL AND claimed_at IS NOT NULL";
        let claim = |r: &Row<'_>| {
            Ok(Claim {
                from: r.get(1)?,
                to: r.get(2)?,
            })
        };
        self.attach(conn, claims, run_id, claim, |task, claim| {
            task.claims.push(claim);
        })
    }

    fn load_recorded_waits(&mut self, conn: &Connection, run_id: &str) -> Result<()> {
        if !conn.table_exists(None, "task_waits")? {
            return Ok(());
        }
        let waits = "SELECT task_id, reason, cause_ref FROM task_waits WHERE run_id = ?1";
        let wait = |r: &Row<'_>| {
            Ok(RecordedWait {
                reason: r.get(1)?,
                cause: r.get(2)?,
            })
        };
        self.attach(conn, waits, run_id, wait, |task, wait| {
            task.recorded_waits.push(wait);
        })
    }

    fn load_conflicts(&mut self, conn: &Connection, run_id: &str) -> Result<()> {
        let events = format!(
            "SELECT DISTINCT e.task_id FROM events e JOIN tasks t ON t.task_id = e.task_id
             WHERE t.run_id = ?1 AND e.kind IN ({}) AND e.text LIKE '%conflict%'",
            list(&[EventKind::LandRed, EventKind::StepFailed])
        );
        self.attach(
            conn,
            &events,
            run_id,
            |_| Ok(()),
            |task, ()| {
                task.conflict_files.get_or_insert_default();
            },
        )?;
        if !conn.table_exists(None, "task_conflicts")? {
            return Ok(());
        }
        let conflicts = "SELECT task_id, files_json FROM task_conflicts
             WHERE run_id = ?1 AND task_id IS NOT NULL";
        let files = |r: &Row<'_>| r.get::<_, String>(1);
        self.attach(conn, conflicts, run_id, files, |task, json| {
            task.conflict_files
                .get_or_insert_default()
                .extend(util::parse_json_list(Some(&json)));
        })
    }

    fn attach<T>(
        &mut self,
        conn: &Connection,
        sql: &str,
        run_id: &str,
        read: impl Fn(&Row<'_>) -> rusqlite::Result<T>,
        mut put: impl FnMut(&mut WorkTask, T),
    ) -> Result<()> {
        let rows = collect(conn, sql, [run_id], |r| {
            Ok((r.get::<_, String>(0)?, read(r)?))
        })?;
        for (task_id, value) in rows {
            if let Some(task) = self.tasks.get_mut(&task_id) {
                put(task, value);
            }
        }
        Ok(())
    }
}

fn collect<T>(
    conn: &Connection,
    sql: &str,
    params: impl Params,
    read: impl FnMut(&Row<'_>) -> rusqlite::Result<T>,
) -> Result<Vec<T>> {
    let mut stmt = conn.prepare_cached(sql)?;
    let rows = stmt.query_map(params, read)?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}
