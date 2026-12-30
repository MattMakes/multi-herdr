use std::path::Path;

use crate::digest::Digest;
use crate::execution::legacy::{HistoryEntry, Record, STATUS_DONE, STATUS_WORKING};
use crate::execution::store::ExecutionStore;
use crate::roster::Phase;
use crate::taskledger::Store;
use anyhow::{bail, Context, Result};
use rusqlite::Connection;

pub const IDLE_TASK: &str = "(idle - awaiting assignment)";

pub const ORCHESTRATING_TASK: &str = "(orchestrating)";

pub const EVENT_REPORT_FAILED: &str = "report-failed";

pub const EVENT_REPORT_QUEUED: &str = "report-queued";

fn now() -> String {
    crate::clock::now_stamp()
}

pub fn of_workspace(db: &Path, workspace: &str) -> Result<Vec<Record>> {
    if !db.is_file() {
        return Ok(Vec::new());
    }
    Store::open_read_only(db)
        .and_then(|store| rows_of_workspace(store.conn(), workspace))
        .with_context(|| format!("reading the session records in {}", db.display()))
}

fn rows_of_workspace(conn: &Connection, workspace: &str) -> Result<Vec<Record>> {
    let mut stmt = conn.prepare(
        "SELECT record_json FROM session_records
         WHERE instr(record_json, ?1) > 0 ORDER BY updated_at, rowid",
    )?;
    let rows = stmt
        .query_map([workspace], |row| row.get::<_, String>(0))?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(rows
        .iter()
        .filter_map(|json| serde_json::from_str::<Record>(json).ok())
        .filter(|r| r.workspace_id.as_deref() == Some(workspace))
        .collect())
}

pub fn place_orchestrator(
    db: &Path,
    workspace: &str,
    pane: &str,
    record_id: Option<&str>,
) -> Result<()> {
    let is_live = |r: &Record| r.is_orchestrator() && r.execution_status().is_live();
    if !of_workspace(db, workspace)?.iter().any(is_live) {
        return Ok(());
    }
    let at = now();
    Store::open(db)?
        .immediate(|tx| {
            let records = rows_of_workspace(tx, workspace)?;
            let of_the_pane = records
                .iter()
                .find(|r| is_live(r) && Some(r.record_id.as_str()) == record_id)
                .map(|r| r.record_id.clone());
            let owner = of_the_pane.or_else(|| newest_orchestrator(&records));
            for mut record in records.into_iter().filter(is_live) {
                if owner.as_ref() == Some(&record.record_id) {
                    record.pane_id = Some(pane.to_string());
                    record.updated_at = at.clone();
                } else {
                    supersede(&mut record, &at);
                }
                tx.execute(
                    "UPDATE session_records SET record_json = ?2, updated_at = ?3
                     WHERE record_id = ?1",
                    [&record.record_id, &serde_json::to_string(&record)?, &at],
                )?;
            }
            Ok(())
        })
        .with_context(|| format!("recording pane {pane} of the orchestrator"))
}

fn newest_orchestrator(records: &[Record]) -> Option<String> {
    records
        .iter()
        .filter(|r| r.is_orchestrator())
        .max_by(|a, b| a.created_at.cmp(&b.created_at))
        .map(|r| r.record_id.clone())
}

fn supersede(record: &mut Record, at: &str) {
    record.set_legacy_status(STATUS_DONE);
    push_event(record, at, "done", "superseded");
}

impl ExecutionStore {
    pub(crate) fn set_brief(&self, key: &str, brief: Digest) -> Result<()> {
        self.update_key(key, |r| r.brief = Some(brief))
    }

    pub fn start(&self, mut record: Record) -> Result<()> {
        let at = now();
        record.session_id = record.session_id.filter(|s| !s.is_empty());
        record.set_legacy_status(STATUS_WORKING);
        let spawned = if record.task.is_empty() {
            format!("spawned idle as {}", record.role)
        } else {
            record.task.clone()
        };
        if record.task.is_empty() {
            record.task = IDLE_TASK.to_string();
        }
        if record.plan.is_none() {
            record.plan = crate::telemetry::plan_slug(&record.task);
        }
        if record.project.is_none() {
            record.project = Some(self.project.clone());
        }
        if record.workspace_id.is_none() {
            record.workspace_id = self.workspace_id.clone();
        }
        record.history = Vec::new();
        push_event(&mut record, &at, "spawned", &spawned);
        record.created_at = at;
        self.insert(record)
    }

    pub fn supersede_orchestrators(&self, keep: impl Fn(&str) -> bool) -> Result<usize> {
        self.supersede_orchestrators_by_record(|r| r.workspace_id.as_deref().is_some_and(&keep))
    }

    pub fn supersede_orchestrators_by_record(
        &self,
        keep: impl Fn(&Record) -> bool,
    ) -> Result<usize> {
        let at = now();
        self.update(|records| {
            let mut n = 0;
            for r in records
                .iter_mut()
                .filter(|r| r.is_orchestrator() && r.execution_status().is_live() && !keep(r))
            {
                supersede(r, &at);
                n += 1;
            }
            Ok(n)
        })
    }

    pub fn set_session(&self, key: &str, session_id: &str) -> Result<()> {
        let at = now();
        self.update_key(key, |r| {
            r.session_id = Some(session_id.to_string());
            r.updated_at = at.clone();
        })
    }

    pub fn has_session(&self, session_id: &str) -> Result<bool> {
        Ok(self
            .read()?
            .iter()
            .any(|r| r.session_id.as_deref() == Some(session_id)))
    }

    pub fn resume(&self, key: &str, role: &str, task: &str, phase: Option<Phase>) -> Result<()> {
        let at = now();
        self.update_key(key, |r| {
            r.phase = phase.or(r.phase);
            r.set_legacy_status(STATUS_WORKING);
            r.role = role.to_string();
            if task.is_empty() {
                push_event(r, &at, "resumed", &format!("resumed as {role}"));
            } else {
                r.task = task.to_string();
                r.plan = crate::telemetry::plan_slug(task);
                push_event(r, &at, "resumed", task);
            }
        })
    }

    pub fn live_for_role(&self, role: &str, workspace: Option<&str>) -> Result<Option<Record>> {
        Ok(pick_live(&self.read()?, role, workspace).cloned())
    }

    pub fn assign(&self, role: &str, workspace: Option<&str>, task: &str) -> Result<()> {
        let at = now();
        self.update(|records| {
            let Some(key) = pick_live(records, role, workspace).map(|r| r.record_id.clone()) else {
                bail!("no working session for role '{role}'")
            };
            for r in records.iter_mut().filter(|r| r.record_id == key) {
                r.task = task.to_string();
                r.plan = crate::telemetry::plan_slug(task);
                push_event(r, &at, "assigned", task);
            }
            Ok(())
        })
    }

    pub fn finish(&self, key: &str, summary: &str) -> Result<()> {
        let at = now();
        self.update_key(key, |r| {
            r.set_legacy_status(STATUS_DONE);
            r.finished_at = Some(at.clone());
            push_event(r, &at, "done", summary);
        })
    }

    pub fn finish_recorded(&self, key: &str) -> Result<bool> {
        let stored = self.read_file()?;
        let record = stored
            .iter()
            .rfind(|r| r.matches(key))
            .with_context(|| format!("no record matches {key}"))?;
        Ok(record
            .history
            .iter()
            .rev()
            .find(|h| matches!(h.event.as_str(), "done" | "spawned" | "resumed"))
            .is_some_and(|h| h.event == "done"))
    }

    pub fn append(&self, key: &str, event: &str, text: &str) -> Result<()> {
        let at = now();
        self.update_key(key, |r| push_event(r, &at, event, text))
    }
}

pub(super) fn push_event(record: &mut Record, at: &str, event: &str, text: &str) {
    record.updated_at = at.to_string();
    record.history.push(HistoryEntry {
        at: at.to_string(),
        event: event.to_string(),
        text: text.to_string(),
    });
}

fn pick_live<'a>(records: &'a [Record], role: &str, workspace: Option<&str>) -> Option<&'a Record> {
    records
        .iter()
        .filter(|r| r.role == role && r.execution_status().is_live())
        .filter(|r| match (workspace, r.workspace_id.as_deref()) {
            (Some(ws), Some(own)) => own == ws,
            _ => true,
        })
        .max_by(|a, b| a.updated_at.cmp(&b.updated_at))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::execution::legacy::KIND_ORCHESTRATOR;
    use crate::execution::store::{slug, STATE_DB};

    fn ledger() -> (tempfile::TempDir, ExecutionStore) {
        let tmp = tempfile::tempdir().unwrap();
        let l = ExecutionStore::in_db(tmp.path(), &tmp.path().join(STATE_DB), "/Users/a/proj");
        (tmp, l)
    }

    #[test]
    fn phase_persists_and_resume_can_override_it() {
        let (_t, l) = ledger();
        l.start(Record {
            record_id: "r1".into(),
            agent: "codex".into(),
            tier: "codex-sol".into(),
            model: "sol".into(),
            role: "worker".into(),
            session_id: Some("s1".into()),
            task: "task".into(),
            phase: Some(Phase::Research),
            ..Default::default()
        })
        .unwrap();
        l.resume("r1", "worker-2", "", None).unwrap();
        assert_eq!(l.get("r1").unwrap().phase, Some(Phase::Research));
        l.resume("r1", "worker-3", "implement", Some(Phase::Implementation))
            .unwrap();
        assert_eq!(l.get("s1").unwrap().phase, Some(Phase::Implementation));
    }

    #[test]
    fn slug_matches_tr_semantics() {
        assert_eq!(slug("/Users/a/proj"), "-Users-a-proj");
        assert_eq!(slug("/tmp/a.b-c_d"), "-tmp-a-b-c-d");
        assert_eq!(slug(r"C:\Users\a b\p"), "C--Users-a-b-p");
        assert_eq!(slug("/é"), "---");
    }

    #[test]
    fn absent_ledger_reads_empty_and_renders_a_hint() {
        let (_t, l) = ledger();
        assert!(l.read().unwrap().is_empty());
        assert_eq!(
            ExecutionStore::render_text(&l.read().unwrap()),
            "no sessions recorded for this project yet\n"
        );
    }

    #[test]
    fn add_then_get_round_trips() {
        let (_t, l) = ledger();
        l.start(Record {
            record_id: "r1".into(),
            agent: "claude".into(),
            tier: "sonnet".into(),
            model: "sonnet".into(),
            role: "sonnet-1".into(),
            session_id: Some("s1".into()),
            task: "fix auth".into(),
            ..Default::default()
        })
        .unwrap();

        for key in ["r1", "s1"] {
            let r = l.get(key).unwrap();
            assert_eq!(r.record_id, "r1");
            assert_eq!(r.status, STATUS_WORKING);
            assert_eq!(r.task, "fix auth");
            assert_eq!(r.history.len(), 1);
            assert_eq!(r.history[0].event, "spawned");
            assert_eq!(r.history[0].text, "fix auth");
        }
    }

    #[test]
    fn idle_spawn_gets_the_placeholder_task() {
        let (_t, l) = ledger();
        l.start(Record {
            record_id: "r1".into(),
            agent: "claude".into(),
            tier: "opus".into(),
            model: "opus".into(),
            role: "opus-1".into(),
            task: "".into(),
            ..Default::default()
        })
        .unwrap();
        let r = l.get("r1").unwrap();
        assert_eq!(r.task, "(idle - awaiting assignment)");
        assert_eq!(r.history[0].text, "spawned idle as opus-1");
        assert_eq!(r.session_id, None);
    }

    #[test]
    fn empty_session_id_becomes_null() {
        let (_t, l) = ledger();
        l.start(Record {
            record_id: "r1".into(),
            agent: "codex".into(),
            tier: "codex-sol".into(),
            model: "gpt-6.2-sol".into(),
            role: "codex-sol-1".into(),
            session_id: Some("".into()),
            task: "".into(),
            ..Default::default()
        })
        .unwrap();
        assert_eq!(l.get("r1").unwrap().session_id, None);
        assert!(!l.has_session("").unwrap());
    }

    #[test]
    fn set_session_then_has_session() {
        let (_t, l) = ledger();
        l.start(Record {
            record_id: "r1".into(),
            agent: "codex".into(),
            tier: "codex-sol".into(),
            model: "gpt-6.2-sol".into(),
            role: "codex-sol-1".into(),
            task: "".into(),
            ..Default::default()
        })
        .unwrap();
        assert!(!l.has_session("s9").unwrap());
        l.set_session("r1", "s9").unwrap();
        assert!(l.has_session("s9").unwrap());
        assert_eq!(l.get("s9").unwrap().record_id, "r1");
    }

    #[test]
    fn note_and_done_build_history_and_flip_status() {
        let (_t, l) = ledger();
        l.start(Record {
            record_id: "r1".into(),
            agent: "claude".into(),
            tier: "sonnet".into(),
            model: "sonnet".into(),
            role: "sonnet-1".into(),
            session_id: Some("s1".into()),
            task: "t".into(),
            ..Default::default()
        })
        .unwrap();
        l.append("r1", "note", "halfway").unwrap();
        l.finish("s1", "all finished").unwrap();

        let r = l.get("r1").unwrap();
        assert_eq!(r.status, STATUS_DONE);
        let events: Vec<&str> = r.history.iter().map(|h| h.event.as_str()).collect();
        assert_eq!(events, vec!["spawned", "note", "done"]);
    }

    #[test]
    fn w2_done_recorded_only_after_the_newest_start() {
        let (_t, l) = ledger();
        l.start(Record {
            record_id: "r1".into(),
            agent: "claude".into(),
            tier: "sonnet".into(),
            model: "sonnet".into(),
            role: "sonnet-1".into(),
            session_id: Some("s1".into()),
            task: "t".into(),
            ..Default::default()
        })
        .unwrap();
        assert!(!l.finish_recorded("r1").unwrap());
        l.append("r1", EVENT_REPORT_FAILED, "relay refused")
            .unwrap();
        assert!(!l.finish_recorded("r1").unwrap());
        l.finish("r1", "all finished").unwrap();
        assert!(l.finish_recorded("r1").unwrap());
        l.resume("r1", "sonnet-1", "more", None).unwrap();
        assert!(!l.finish_recorded("r1").unwrap());
    }

    #[test]
    fn assign_targets_the_latest_working_record_for_the_role() {
        let (_t, l) = ledger();
        l.start(Record {
            record_id: "old".into(),
            agent: "claude".into(),
            tier: "sonnet".into(),
            model: "sonnet".into(),
            role: "sonnet-1".into(),
            session_id: Some("s1".into()),
            task: "first".into(),
            ..Default::default()
        })
        .unwrap();
        l.finish("old", "finished").unwrap();
        l.start(Record {
            record_id: "live".into(),
            agent: "claude".into(),
            tier: "sonnet".into(),
            model: "sonnet".into(),
            role: "sonnet-1".into(),
            session_id: Some("s2".into()),
            task: "second".into(),
            ..Default::default()
        })
        .unwrap();

        l.assign("sonnet-1", None, "third").unwrap();
        assert_eq!(l.get("live").unwrap().task, "third");
        assert_eq!(l.get("old").unwrap().task, "first");
    }

    #[test]
    fn assign_without_a_live_worker_is_an_error() {
        let (_t, l) = ledger();
        let err = l.assign("ghost", None, "task").unwrap_err().to_string();
        assert!(err.contains("no working session for role 'ghost'"), "{err}");
    }

    #[test]
    fn resume_reopens_under_a_new_role_and_keeps_the_old_task_when_none_given() {
        let (_t, l) = ledger();
        l.start(Record {
            record_id: "r1".into(),
            agent: "claude".into(),
            tier: "opus".into(),
            model: "opus".into(),
            role: "opus-1".into(),
            session_id: Some("s1".into()),
            task: "original".into(),
            ..Default::default()
        })
        .unwrap();
        l.finish("r1", "done for now").unwrap();

        l.resume("s1", "opus-7", "", None).unwrap();
        let r = l.get("r1").unwrap();
        assert_eq!(r.status, STATUS_WORKING);
        assert_eq!(r.role, "opus-7");
        assert_eq!(r.task, "original");
        assert_eq!(r.history.last().unwrap().text, "resumed as opus-7");

        l.resume("s1", "opus-8", "new work", None).unwrap();
        assert_eq!(l.get("r1").unwrap().task, "new work");
    }

    #[test]
    fn operations_on_unknown_keys_name_the_session_records_file() {
        let (_t, l) = ledger();
        for err in [
            l.append("nope", "note", "x").unwrap_err(),
            l.finish("nope", "x").unwrap_err(),
            l.set_session("nope", "s").unwrap_err(),
            l.resume("nope", "r", "", None).unwrap_err(),
        ] {
            let msg = err.to_string();
            assert!(msg.contains("no record matches 'nope'"), "{msg}");
            assert!(msg.contains("ledger.sqlite3"), "{msg}");
        }
    }

    #[test]
    fn render_lists_newest_first_and_caps_history_at_three_entries() {
        let (_t, l) = ledger();
        l.start(Record {
            record_id: "r1".into(),
            agent: "claude".into(),
            tier: "sonnet".into(),
            model: "sonnet".into(),
            role: "sonnet-1".into(),
            session_id: Some("s1".into()),
            task: "first".into(),
            ..Default::default()
        })
        .unwrap();
        for n in 1..=4 {
            l.append("r1", "note", &format!("note {n}")).unwrap();
        }
        l.start(Record {
            record_id: "r2".into(),
            agent: "codex".into(),
            tier: "codex-sol".into(),
            model: "gpt-6.2-sol".into(),
            role: "codex-sol-1".into(),
            task: "".into(),
            ..Default::default()
        })
        .unwrap();

        let out = ExecutionStore::render_text(&l.read().unwrap());
        let r2_at = out.find("record=r2").unwrap();
        let r1_at = out.find("record=r1").unwrap();
        assert!(r2_at < r1_at, "newest record must come first:\n{out}");

        assert!(out.contains("[working] sonnet (sonnet-1)  session=s1  record=r1"));
        assert!(out.contains("session=not-yet-known"));
        assert!(out.contains("  task: (idle - awaiting assignment)"));
        assert!(!out.contains("note 1"));
        for n in 2..=4 {
            assert!(
                out.contains(&format!("note {n}")),
                "missing note {n}:\n{out}"
            );
        }
    }

    #[test]
    fn tel_02_orchestrator_records_render_apart_and_are_superseded() {
        let (_t, l) = ledger();
        l.start(Record {
            record_id: "w1".into(),
            agent: "claude".into(),
            tier: "sonnet".into(),
            model: "sonnet".into(),
            role: "sonnet-1".into(),
            session_id: Some("s1".into()),
            task: "t".into(),
            ..Default::default()
        })
        .unwrap();
        l.start(Record {
            record_id: "o1".into(),
            session_id: Some("s-orch".into()),
            agent: "claude".into(),
            tier: "orchestrator".into(),
            model: "opus".into(),
            role: "orchestrator".into(),
            kind: KIND_ORCHESTRATOR.into(),
            task: ORCHESTRATING_TASK.into(),
            workspace_id: Some("w9".into()),
            ..Record::default()
        })
        .unwrap();
        let out = ExecutionStore::render_text(&l.read().unwrap());
        let orch = out.find("record=o1").unwrap();
        let workers = out.find("== workers ==").unwrap();
        assert!(
            orch < workers && workers < out.find("record=w1").unwrap(),
            "{out}"
        );
        assert!(l.get("o1").unwrap().is_orchestrator());

        assert_eq!(
            l.supersede_orchestrators(|ws| ws == "w9").unwrap(),
            0,
            "w9 is open"
        );
        assert_eq!(l.supersede_orchestrators(|ws| ws == "w8").unwrap(), 1);
        let o = l.get("o1").unwrap();
        assert_eq!(o.status, STATUS_DONE);
        assert_eq!(o.history.last().unwrap().text, "superseded");
        assert_eq!(
            l.get("w1").unwrap().status,
            STATUS_WORKING,
            "workers untouched"
        );
    }

    fn start_orchestrator(l: &ExecutionStore, id: &str, workspace: &str, created_at: &str) {
        l.start(Record {
            record_id: id.into(),
            agent: "claude".into(),
            role: "orchestrator".into(),
            kind: KIND_ORCHESTRATOR.into(),
            workspace_id: Some(workspace.into()),
            pane_id: Some(format!("pane-of-{id}")),
            ..Record::default()
        })
        .unwrap();
        l.update_key(id, |r| r.created_at = created_at.into())
            .unwrap();
    }

    fn in_another_project(l: &ExecutionStore) -> ExecutionStore {
        ExecutionStore::in_db(l.path().parent().unwrap(), l.db(), "/Users/a/other")
    }

    #[test]
    fn placing_an_orchestrator_ends_the_older_one_of_another_project_in_the_workspace() {
        let (_t, a) = ledger();
        let b = in_another_project(&a);
        start_orchestrator(&a, "a-1", "w1", "2026-12-01T00:00:00Z");
        start_orchestrator(&a, "a-2", "w2", "2026-12-01T00:00:00Z");
        start_orchestrator(&b, "b-1", "w1", "2026-12-02T00:00:00Z");
        a.append("a-1", "note", "the newest change is on the old record")
            .unwrap();

        place_orchestrator(a.db(), "w1", "p9", None).unwrap();

        let role = "orchestrator";
        assert_eq!(a.live_for_role(role, Some("w1")).unwrap(), None);
        let old = a.get("a-1").unwrap();
        assert_eq!(old.pane_id.as_deref(), Some("pane-of-a-1"));
        assert_eq!(old.history.last().unwrap().text, "superseded");
        let new = b.live_for_role(role, Some("w1")).unwrap().unwrap();
        assert_eq!(new.pane_id.as_deref(), Some("p9"));
        let elsewhere = a.live_for_role(role, Some("w2")).unwrap().unwrap();
        assert_eq!(elsewhere.pane_id.as_deref(), Some("pane-of-a-2"));
    }

    #[test]
    fn an_old_orchestrator_does_not_take_the_pane_of_a_newer_one_that_ended() {
        let (_t, a) = ledger();
        let b = in_another_project(&a);
        start_orchestrator(&a, "a-1", "w1", "2026-12-01T00:00:00Z");
        start_orchestrator(&b, "b-1", "w1", "2026-12-02T00:00:00Z");
        b.end_live("b-1", crate::execution::model::ExecutionStatus::Done)
            .unwrap();

        place_orchestrator(a.db(), "w1", "p9", None).unwrap();

        assert!(!a.get("a-1").unwrap().execution_status().is_live());
        let ended = b.get("b-1").unwrap();
        assert_eq!(ended.pane_id.as_deref(), Some("pane-of-b-1"));
    }

    #[test]
    fn ctx_11_live_for_role_filters_by_workspace() {
        let (_t, l) = ledger();
        let rec = |id: &str, ws: Option<&str>| Record {
            record_id: id.into(),
            agent: "claude".into(),
            role: "sonnet-1".into(),
            task: "t".into(),
            workspace_id: ws.map(Into::into),
            ..Record::default()
        };
        l.start(rec("in-w1", Some("w1"))).unwrap();
        l.start(rec("in-w2", Some("w2"))).unwrap();
        let stamp =
            |id: &str, at: &str| l.update_key(id, |r| r.updated_at = at.to_string()).unwrap();
        stamp("in-w1", "2026-10-06T10:00:00Z");
        stamp("in-w2", "2026-10-06T11:00:00Z");

        let id = |ws| {
            l.live_for_role("sonnet-1", ws)
                .unwrap()
                .map(|r| r.record_id)
        };
        assert_eq!(id(Some("w1")).as_deref(), Some("in-w1"), "w2 is newer");
        assert_eq!(id(None).as_deref(), Some("in-w2"), "no filter: newest");
        assert_eq!(id(Some("w3")), None);
        assert_eq!(
            l.live_for_role("ghost", None).unwrap().map(|r| r.record_id),
            None
        );

        l.start(rec("anywhere", None)).unwrap();
        stamp("anywhere", "2026-10-06T12:00:00Z");
        assert_eq!(id(Some("w1")).as_deref(), Some("anywhere"));
        assert_eq!(id(Some("w3")).as_deref(), Some("anywhere"));

        l.finish("anywhere", "finished").unwrap();
        l.assign("sonnet-1", Some("w1"), "next").unwrap();
        assert_eq!(l.get("in-w1").unwrap().task, "next");
        assert_eq!(l.get("in-w2").unwrap().task, "t");

        l.append("in-w2", "compact-requested", "tokens 1 threshold 2")
            .unwrap();
        let last = l.get("in-w2").unwrap().history.pop().unwrap();
        assert_eq!(
            (last.event.as_str(), last.text.as_str()),
            ("compact-requested", "tokens 1 threshold 2")
        );
    }
}
