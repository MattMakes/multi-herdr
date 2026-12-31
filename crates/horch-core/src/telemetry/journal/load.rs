use std::collections::HashMap;

use crate::clock::civil::Duration;
use anyhow::{Context, Result};
use rusqlite::Connection;

use super::{summaries, time, DayRequest, JournalInputs, ProgressNote, Window};
use crate::execution::store as execution_store;
use crate::runtime::RuntimeContext;
use crate::taskledger::{self, model::EventKind, runs, tasks, tasks::Task, workers::Worker};
use crate::telemetry::hooks::{self, HookEvent};

const HOOK_REACH_DAYS: i64 = 35;

impl JournalInputs {
    pub fn load(ctx: &RuntimeContext, req: &DayRequest) -> Result<JournalInputs> {
        let window = Window::of(req);
        let reach = Duration::days(HOOK_REACH_DAYS);
        let hooks = hooks::read_between(
            &ctx.paths.state_root,
            window.from - reach,
            window.to + reach,
        );
        JournalInputs::load_with_hooks(ctx, req, hooks)
    }

    pub fn load_with_hooks(
        ctx: &RuntimeContext,
        req: &DayRequest,
        hooks: Vec<HookEvent>,
    ) -> Result<JournalInputs> {
        let window = Window::of(req);
        let state_root = &ctx.paths.state_root;
        let mut inputs = JournalInputs {
            records: execution_store::read_all_sessions(
                state_root,
                &execution_store::session_db(&ctx.paths),
                None,
            )
            .into_iter()
            .flat_map(|(_, records)| records)
            .collect(),
            hooks,
            summaries: summaries::load(state_root),
            ..JournalInputs::default()
        };
        if let Some(store) = taskledger::open_existing_read_only(ctx)? {
            fleet(store.conn(), &window, &mut inputs).with_context(|| {
                format!("reading the task ledger {}", ctx.paths.ledger_db.display())
            })?;
        }
        Ok(inputs)
    }
}

fn fleet(conn: &Connection, window: &Window, inputs: &mut JournalInputs) -> Result<()> {
    let run_ids: Vec<String> = conn
        .prepare("SELECT run_id FROM runs ORDER BY started_at, rowid")?
        .query_map([], |r| r.get(0))?
        .collect::<rusqlite::Result<_>>()?;
    inputs.runs = run_ids
        .iter()
        .map(|id| runs::get(conn, id))
        .collect::<Result<_>>()?;
    inputs.tasks = conn
        .prepare(&format!(
            "SELECT * FROM {} ORDER BY run_id, seq",
            tasks::task_rows()
        ))?
        .query_map([], Task::from_row)?
        .collect::<rusqlite::Result<_>>()?;
    inputs.workers = conn
        .prepare("SELECT * FROM workers ORDER BY spawned_at, rowid")?
        .query_map([], Worker::from_row)?
        .collect::<rusqlite::Result<_>>()?;
    inputs.progress = progress(conn, window)?;
    Ok(())
}

fn progress(conn: &Connection, window: &Window) -> Result<Vec<ProgressNote>> {
    let notes: Vec<ProgressNote> = conn
        .prepare(
            "SELECT task_id, at, text FROM events
             WHERE kind = ?1 AND task_id IS NOT NULL ORDER BY event_id",
        )?
        .query_map([EventKind::Progress.as_str()], |r| {
            Ok(ProgressNote {
                task_id: r.get(0)?,
                at: r.get(1)?,
                text: r.get(2)?,
            })
        })?
        .collect::<rusqlite::Result<_>>()?;
    let mut latest: HashMap<&str, usize> = HashMap::new();
    for (i, note) in notes.iter().enumerate() {
        latest.insert(&note.task_id, i);
    }
    let keep: Vec<bool> = notes
        .iter()
        .enumerate()
        .map(|(i, n)| {
            latest.get(n.task_id.as_str()) == Some(&i)
                || time(&n.at).is_some_and(|t| window.holds(t))
        })
        .collect();
    Ok(notes
        .into_iter()
        .zip(keep)
        .filter_map(|(n, k)| k.then_some(n))
        .collect())
}
