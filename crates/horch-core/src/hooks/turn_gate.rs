use std::collections::BTreeMap;
use std::time::Instant;

use anyhow::{Context, Result};
use rusqlite::{params, Connection};

use super::{Call, Ended};
use crate::messaging::mail::Mail;
use crate::prompts;
use crate::roster::Roster;
use crate::taskledger::model::{Actor, EventKind, WorkerKind, WorkerStatus};
use crate::taskledger::store::optional;
use crate::taskledger::workers::{self, Worker};
use crate::taskledger::{tasks, util, Store};

const HANDOFF_WINDOW_S: i64 = 900;

pub(super) fn run(call: &Call<'_>, deadline: Instant) -> Ended {
    judge(call, deadline).unwrap_or_else(|e| Ended::Broken(format!("{e:#}")))
}

fn judge(call: &Call<'_>, deadline: Instant) -> Result<Ended> {
    let spec = &call.session.spec;
    let Some(worker_id) = &spec.worker_id else {
        return Ok(Ended::Passed(None));
    };
    let store = Store::open_current_until(&spec.ledger, deadline)?;
    let Some(worker) = workers::find(store.conn(), worker_id)? else {
        return Ok(Ended::Passed(None));
    };
    let mail = worker
        .workspace_id
        .as_deref()
        .map(|workspace| Mail::under(&call.host.state_root, workspace));
    let facts = TurnFacts::read(store.conn(), &worker, mail.as_ref())?;
    match decide(&facts, call.input.already_refused_stop) {
        Decision::Allow => Ok(Ended::Passed(None)),
        Decision::Refuse => Ok(Ended::Found(text(store.conn(), "turn-refused", &worker)?)),
        Decision::AllowAndNotify => {
            let mail =
                mail.context("the worker has no workspace, so horch cannot send a notice")?;
            mail.enqueue("horch", &text(store.conn(), "turn-ended-open", &worker)?)?;
            Ok(Ended::Passed(None))
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Decision {
    Allow,
    AllowAndNotify,
    Refuse,
}

fn decide(facts: &TurnFacts, already_refused: bool) -> Decision {
    let hands_off = facts
        .handoff_age_s
        .is_some_and(|age| age <= HANDOFF_WINDOW_S);
    let may_end = facts.is_orchestrator
        || !facts.has_open_task
        || facts.has_live_wait
        || facts.has_open_question
        || hands_off;
    match (may_end, already_refused) {
        (true, _) => Decision::Allow,
        (false, true) => Decision::AllowAndNotify,
        (false, false) => Decision::Refuse,
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct TurnFacts {
    is_orchestrator: bool,
    has_open_task: bool,
    has_live_wait: bool,
    has_open_question: bool,
    handoff_age_s: Option<i64>,
}

impl TurnFacts {
    fn read(conn: &Connection, worker: &Worker, mail: Option<&Mail>) -> Result<TurnFacts> {
        let questions = mail.map(Mail::open_questions).transpose()?;
        Ok(TurnFacts {
            is_orchestrator: worker.kind == WorkerKind::Orchestrator.as_str(),
            has_open_task: worker.status()? == WorkerStatus::Working && worker.task_id.is_some(),
            has_live_wait: !workers::live_waits(conn, &worker.worker_id)?.is_empty(),
            has_open_question: questions
                .iter()
                .flatten()
                .any(|question| question.from == worker.label()),
            handoff_age_s: handoff_age_s(conn, &worker.worker_id)?,
        })
    }
}

fn handoff_age_s(conn: &Connection, worker_id: &str) -> Result<Option<i64>> {
    let at: Option<String> = optional(conn.query_row(
        "SELECT at FROM events AS handoff
         WHERE worker_id = ?1 AND actor = ?2 AND kind IN (?3, ?4) AND text LIKE 'handoff:%'
           AND NOT EXISTS (
             SELECT 1 FROM events WHERE worker_id = ?1 AND actor = ?2 AND kind = ?3
               AND event_id > handoff.event_id AND text NOT LIKE 'handoff:%')
         ORDER BY event_id DESC LIMIT 1",
        params![
            worker_id,
            Actor::Worker.as_str(),
            EventKind::Progress.as_str(),
            EventKind::Note.as_str()
        ],
        |row| row.get(0),
    ))?;
    Ok(at.and_then(|at| util::seconds_between(&at, &util::now())))
}

fn text(conn: &Connection, key: &str, worker: &Worker) -> Result<String> {
    let task_id = worker.task_id.as_deref().unwrap_or_default();
    let task = tasks::get(conn, task_id)?.short();
    let vars = BTreeMap::from([("role", worker.label()), ("task", &task)]);
    prompts::context_message(&Roster::builtin()?, key, &vars)
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use serde_json::json;

    use super::*;
    use crate::harness::HarnessKind;
    use crate::hooks::spec::{LaunchLevels, RunLimit, Session, Spec};
    use crate::hooks::{run_event, HookInput, Host, Verdict, NATIVE_EVENT_LIMIT};
    use crate::messaging::mail::Message;
    use crate::roster::hooks::HookEvent;
    use crate::taskledger::model::ProgressSource;
    use crate::taskledger::runs::{self, NewRun};
    use crate::taskledger::store::lock_out_readers;
    use crate::taskledger::tasks::NewTask;
    use crate::taskledger::workers::NewWorker;
    use crate::telemetry::hook_runs::{read_all, HookOutcome};

    const OPEN: TurnFacts = TurnFacts {
        is_orchestrator: false,
        has_open_task: true,
        has_live_wait: false,
        has_open_question: false,
        handoff_age_s: None,
    };

    #[test]
    fn an_open_task_with_no_wait_is_refused_1_time_and_then_reported() {
        assert_eq!(decide(&OPEN, false), Decision::Refuse);
        assert_eq!(decide(&OPEN, true), Decision::AllowAndNotify);
    }

    #[test]
    fn each_reason_to_stop_allows_the_end_with_no_notice() {
        let reasons = [
            TurnFacts {
                is_orchestrator: true,
                ..OPEN
            },
            TurnFacts {
                has_open_task: false,
                ..OPEN
            },
            TurnFacts {
                has_live_wait: true,
                ..OPEN
            },
            TurnFacts {
                has_open_question: true,
                ..OPEN
            },
            TurnFacts {
                handoff_age_s: Some(900),
                ..OPEN
            },
        ];
        for facts in reasons {
            for already_refused in [false, true] {
                assert_eq!(
                    decide(&facts, already_refused),
                    Decision::Allow,
                    "{facts:?}"
                );
            }
        }
    }

    #[test]
    fn a_handoff_older_than_900_s_does_not_allow_the_end() {
        let old = TurnFacts {
            handoff_age_s: Some(901),
            ..OPEN
        };
        assert_eq!(decide(&old, false), Decision::Refuse);
    }

    struct World {
        dir: tempfile::TempDir,
        store: Store,
        worker_id: String,
        review_id: String,
    }

    impl World {
        fn new() -> World {
            let dir = tempfile::tempdir().unwrap();
            let mut store = Store::open(&dir.path().join("ledger.sqlite3")).unwrap();
            let (worker_id, review_id) = store
                .immediate(|tx| {
                    let new = NewRun {
                        slug: "gate".into(),
                        workspace_id: Some("w1".into()),
                        ..NewRun::default()
                    };
                    let run = runs::create(tx, Path::new("/r"), &new)?;
                    let add = |title| {
                        let task = NewTask::work(title, "t.md", "opus");
                        tasks::add(tx, &run, &task, Actor::Orchestrator).map(|t| t.task_id)
                    };
                    let (task, review) = (add("work")?, add("review")?);
                    let new = NewWorker {
                        run_id: run.run_id.clone(),
                        persona: "opus".into(),
                        role: Some("opus-1".into()),
                        workspace_id: Some("w1".into()),
                        ..NewWorker::default()
                    };
                    let worker = workers::insert(tx, &new)?;
                    tx.execute(
                        "UPDATE workers SET status = ?2, task_id = ?3 WHERE worker_id = ?1",
                        params![worker, WorkerStatus::Working.as_str(), task],
                    )?;
                    Ok((worker, review))
                })
                .unwrap();
            World {
                dir,
                store,
                worker_id,
                review_id,
            }
        }

        fn mail(&self) -> Mail {
            Mail::under(&self.dir.path().join("state"), "w1")
        }

        fn progress(&self, text: &str) {
            let (id, agent) = (&self.worker_id, ProgressSource::Agent);
            workers::progress(self.store.conn(), id, agent, EventKind::Progress, text).unwrap();
        }

        fn set_worker(&self, column: &str, value: &str) {
            let sql = format!("UPDATE workers SET {column} = ?2 WHERE worker_id = ?1");
            let changed = self.store.conn().execute(&sql, [&self.worker_id, value]);
            assert_eq!(changed.unwrap(), 1);
        }

        fn wait_rows(&self) -> i64 {
            let sql = "SELECT count(*) FROM worker_waits";
            let count = self.store.conn().query_row(sql, [], |row| row.get(0));
            count.unwrap()
        }

        fn stop_as(&self, worker_id: Option<&str>, already_refused_stop: bool) -> Verdict {
            let gate = json!({"use": "turn-gate"});
            self.stop_with(gate, worker_id, already_refused_stop)
        }

        fn stop_with(
            &self,
            gate: serde_json::Value,
            worker_id: Option<&str>,
            already_refused_stop: bool,
        ) -> Verdict {
            let root = self.dir.path();
            let host = Host {
                data_root: root.join("data"),
                state_root: root.join("state"),
                config_root: root.join("config"),
                ledger: root.join("another.sqlite3"),
                workdir: root.to_path_buf(),
                codex: "codex".into(),
                git: "git".into(),
                rustfmt: "rustfmt".into(),
                pane_check: None,
            };
            let base = json!({ "turn_end": [gate] });
            let session = Session {
                spec: Spec {
                    version: 1,
                    harness: HarnessKind::Claude,
                    persona: "opus".into(),
                    role: "opus-1".into(),
                    record_id: "rec-1".into(),
                    worker_id: worker_id.map(str::to_string),
                    ledger: root.join("ledger.sqlite3"),
                    workdir: root.to_path_buf(),
                    run_limit: RunLimit::Unlimited,
                    levels: LaunchLevels {
                        base: serde_json::from_value(base).unwrap(),
                        ..LaunchLevels::default()
                    },
                },
                task: None,
            };
            let input = HookInput {
                already_refused_stop,
                ..HookInput::default()
            };
            run_event(&host, HookEvent::TurnEnd, &session, &input)
        }

        fn stop(&self) -> Verdict {
            self.stop_as(Some(&self.worker_id), false)
        }

        fn last_outcome(&self) -> HookOutcome {
            let runs = read_all(&self.dir.path().join("state")).unwrap();
            runs.last().unwrap().outcome
        }

        fn notices(&self) -> Vec<Message> {
            self.mail().pending().unwrap()
        }
    }

    #[test]
    fn the_refusal_names_the_task_and_the_3_actions() {
        let world = World::new();
        let reason = world.stop().block.unwrap().reason;
        for part in [
            "hook turn-gate: ",
            "Task T-1 ",
            "horch ledger finish",
            "horch ledger done",
            "horch ledger progress \"waiting: <what>\"",
            "[opus-1] QUESTION:",
        ] {
            assert!(reason.contains(part), "{part}: {reason}");
        }
        assert!(world.notices().is_empty());
    }

    #[test]
    fn the_second_stop_passes_and_queues_1_notice_with_the_role_and_the_task() {
        let world = World::new();
        let verdict = world.stop_as(Some(&world.worker_id), true);
        assert_eq!(verdict, Verdict::default());
        let notices = world.notices();
        assert_eq!(notices.len(), 1);
        assert!(notices[0].text.starts_with("[horch] NOTE: opus-1 "));
        assert!(notices[0].text.contains("task T-1 "));
    }

    #[test]
    fn a_recorded_wait_allows_the_end() {
        let world = World::new();
        world.progress("waiting: the job of CI");
        assert_eq!(world.stop(), Verdict::default());
        world.progress("the job of CI passed");
        assert!(world.stop().block.is_some());
    }

    #[test]
    fn an_expired_wait_refuses_and_its_row_stays() {
        let world = World::new();
        let (conn, id) = (world.store.conn(), &world.worker_id);
        workers::set_wait(conn, id, "background", "a job", &[], -1).unwrap();
        assert!(world.stop().block.is_some());
        assert_eq!(world.wait_rows(), 1);
    }

    #[test]
    fn a_wait_for_reviews_ends_when_each_review_is_done() {
        let world = World::new();
        let reviews = [world.review_id.clone()];
        let (conn, id) = (world.store.conn(), &world.worker_id);
        workers::set_wait(conn, id, workers::REVIEWS_WAIT, "reviews", &reviews, 60).unwrap();
        assert_eq!(world.stop(), Verdict::default());
        let done = "UPDATE tasks SET status = 'done' WHERE task_id = ?1";
        conn.execute(done, [&world.review_id]).unwrap();
        assert!(world.stop().block.is_some());
        assert_eq!(world.wait_rows(), 1);
    }

    #[test]
    fn only_an_open_question_of_this_role_allows_the_end() {
        let world = World::new();
        let mail = world.mail();
        mail.enqueue("opus-2", "QUESTION: which?").unwrap();
        assert!(world.stop().block.is_some());
        mail.enqueue("opus-1", "[opus-1] BLOCKED: no access")
            .unwrap();
        assert_eq!(world.wait_rows(), 0);
        assert_eq!(world.stop(), Verdict::default());
    }

    #[test]
    fn a_handoff_line_allows_the_end_until_newer_progress() {
        let world = World::new();
        world.progress("handoff: /state/next.md");
        assert_eq!(world.stop(), Verdict::default());
        world.progress("step 2 is done");
        assert!(world.stop().block.is_some());
    }

    #[test]
    fn a_pane_without_an_open_task_may_stop() {
        let world = World::new();
        assert_eq!(world.stop_as(None, false), Verdict::default());
        assert_eq!(
            world.stop_as(Some("no-such-worker"), false),
            Verdict::default()
        );
        world.set_worker("kind", WorkerKind::Orchestrator.as_str());
        assert_eq!(world.stop(), Verdict::default());
        world.set_worker("kind", WorkerKind::Worker.as_str());
        assert!(world.stop().block.is_some());
        world.set_worker("status", WorkerStatus::Done.as_str());
        assert_eq!(world.stop(), Verdict::default());
    }

    #[test]
    fn a_missing_ledger_allows_the_end_and_records_an_error() {
        let world = World::new();
        std::fs::remove_file(world.dir.path().join("ledger.sqlite3")).unwrap();
        let verdict = world.stop();
        assert_eq!(verdict.block, None);
        assert!(verdict.messages[0].starts_with("hook turn-gate: did not run: "));
        assert_eq!(world.last_outcome(), HookOutcome::Error);
    }

    #[test]
    fn a_ledger_that_stays_locked_allows_the_end_at_the_limit_and_records_an_error() {
        let mut world = World::new();
        let ledger = world.dir.path().join("ledger.sqlite3");
        world.store = Store::open(&world.dir.path().join("another.sqlite3")).unwrap();
        let _lock = lock_out_readers(&ledger);
        let gate = json!({"use": "turn-gate", "timeout_s": 1});
        let started = Instant::now();
        let verdict = world.stop_with(gate, Some(&world.worker_id), false);
        let waited = started.elapsed();
        assert!(waited < NATIVE_EVENT_LIMIT, "{waited:?}");
        assert_eq!(verdict.block, None);
        assert!(verdict.messages[0].contains("database is locked"));
        assert_eq!(world.last_outcome(), HookOutcome::Error);
    }

    #[cfg(unix)]
    #[test]
    fn a_denied_mail_folder_allows_the_end_and_records_an_error() {
        use std::os::unix::fs::PermissionsExt;
        let world = World::new();
        world.mail().enqueue("opus-1", "QUESTION: which?").unwrap();
        let questions = world.mail().dir().join("questions");
        let set_mode = |mode| {
            let mode = std::fs::Permissions::from_mode(mode);
            std::fs::set_permissions(&questions, mode).unwrap();
        };
        set_mode(0o000);
        let is_denied = std::fs::read_dir(&questions).is_err();
        let verdict = world.stop();
        set_mode(0o700);
        if is_denied {
            assert_eq!(verdict.block, None);
            assert_eq!(world.last_outcome(), HookOutcome::Error);
        }
    }
}
